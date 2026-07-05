//! Cloud pull from an authoritative registry server.
//!
//! Fetches published skill packages from a remote skillmgr server and exports
//! them to configured local export targets. Maintains a machine-local pull
//! manifest so repeated pulls can update managed files while preserving
//! unmanaged local files.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{Package, PackageStatus, PackageType};
use crate::settings::ExportTargets;

// ── paths ────────────────────────────────────────────────────────────────

const PULL_CONFIG_FILE: &str = "pull-config.toml";
const EXPORTS_DIR: &str = "exports";
const PULL_MANIFEST_FILE: &str = "pull-manifest.json";
const SKILL_FILE: &str = "SKILL.md";

pub fn pull_config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(PULL_CONFIG_FILE)
}

fn exports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(EXPORTS_DIR)
}

fn pull_manifest_path(data_dir: &Path) -> PathBuf {
    exports_dir(data_dir).join(PULL_MANIFEST_FILE)
}

// ── pull config ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullConfig {
    /// URL of the authoritative registry server, e.g. `https://skills.example.com`.
    pub server_url: String,
    /// Bearer token for API authentication.
    #[serde(default)]
    pub token: Option<String>,
    /// Local export targets for agent clients.
    #[serde(default)]
    pub export_targets: ExportTargets,
}

#[derive(Debug)]
pub enum PullConfigError {
    /// `pull-config.toml` does not exist.
    MissingConfig { path: String },
    /// I/O error reading or writing config.
    Io(std::io::Error),
    /// TOML deserialization failed.
    TomlDeserialize(String),
    /// TOML serialization failed.
    TomlSerialize(String),
}

impl std::fmt::Display for PullConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PullConfigError::MissingConfig { path } => {
                write!(f, "pull config not found at '{path}'; run `skillmgr cloud config set-server <url>` to configure")
            }
            PullConfigError::Io(e) => write!(f, "i/o error: {e}"),
            PullConfigError::TomlDeserialize(msg) => {
                write!(f, "failed to parse pull config: {msg}")
            }
            PullConfigError::TomlSerialize(msg) => {
                write!(f, "failed to serialize pull config: {msg}")
            }
        }
    }
}

impl std::error::Error for PullConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PullConfigError::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// Reads pull configuration from `pull-config.toml` in `data_dir`.
pub fn read_pull_config(data_dir: &Path) -> Result<PullConfig, PullConfigError> {
    let path = pull_config_path(data_dir);
    if !path.exists() {
        return Err(PullConfigError::MissingConfig {
            path: path.display().to_string(),
        });
    }
    let contents = std::fs::read_to_string(&path).map_err(PullConfigError::Io)?;
    toml::from_str(&contents).map_err(|e| PullConfigError::TomlDeserialize(e.to_string()))
}

/// Writes pull configuration to `pull-config.toml`. Creates the data directory
/// if needed. Does not initialize SQLite.
pub fn write_pull_config(data_dir: &Path, config: &PullConfig) -> Result<(), PullConfigError> {
    std::fs::create_dir_all(data_dir).map_err(PullConfigError::Io)?;
    let contents = toml::to_string_pretty(config)
        .map_err(|e| PullConfigError::TomlSerialize(e.to_string()))?;
    std::fs::write(pull_config_path(data_dir), contents).map_err(PullConfigError::Io)?;
    Ok(())
}

// ── pull report ──────────────────────────────────────────────────────────

/// Result of a cloud pull operation.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PullReport {
    /// Skills newly exported (not previously in the pull manifest).
    pub added: Vec<PullEntry>,
    /// Skills whose exported content changed from the last pull.
    pub updated: Vec<PullEntry>,
    /// Previously-managed files whose package is no longer published.
    pub removed: Vec<PullEntry>,
    /// Skills re-exported with no content change.
    pub unchanged: Vec<PullEntry>,
    /// Files that exist at the target path but are not managed by pull.
    pub skipped_conflicts: Vec<PullConflict>,
    /// Errors encountered during the pull (per-package or general).
    pub errors: Vec<PullErrorItem>,
    /// Whether this was a dry run (no files or manifest mutated).
    #[serde(default)]
    pub dry_run: bool,
}

impl PullReport {
    /// True when the report contains no entries of any kind.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.updated.is_empty()
            && self.removed.is_empty()
            && self.unchanged.is_empty()
            && self.skipped_conflicts.is_empty()
            && self.errors.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullEntry {
    pub target: String,
    pub package_id: String,
    pub version: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullConflict {
    pub target: String,
    pub package_id: String,
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullErrorItem {
    /// The package id this error relates to, if applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_id: Option<String>,
    pub message: String,
}

// ── errors ───────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum PullError {
    /// Failed to read pull configuration.
    Config(PullConfigError),
    /// No export targets are configured for pull.
    NoConfiguredTargets,
    /// Failed to fetch packages from the server.
    FetchFailed { url: String, reason: String },
    /// Server returned an unexpected status.
    ServerError {
        url: String,
        status: u16,
        body: String,
    },
    /// I/O error during export.
    Io(std::io::Error),
    /// Manifest serialization error.
    ManifestJson(serde_json::Error),
}

impl std::fmt::Display for PullError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PullError::Config(e) => write!(f, "pull config error: {e}"),
            PullError::NoConfiguredTargets => write!(
                f,
                "no export targets configured for pull; run `skillmgr cloud config set-target <codex|claude> <path>`"
            ),
            PullError::FetchFailed { url, reason } => {
                write!(f, "failed to fetch packages from '{url}': {reason}")
            }
            PullError::ServerError { url, status, body } => {
                write!(f, "server at '{url}' returned {status}: {body}")
            }
            PullError::Io(e) => write!(f, "i/o error: {e}"),
            PullError::ManifestJson(e) => write!(f, "pull manifest error: {e}"),
        }
    }
}

impl std::error::Error for PullError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PullError::Config(e) => Some(e),
            PullError::Io(e) => Some(e),
            PullError::ManifestJson(e) => Some(e),
            _ => None,
        }
    }
}

impl From<PullConfigError> for PullError {
    fn from(e: PullConfigError) -> Self {
        PullError::Config(e)
    }
}

// ── pull manifest ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct PullManifestEntry {
    target: String,
    target_root: String,
    package_id: String,
    version: String,
    relative_path: String,
    content_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PullManifest {
    entries: Vec<PullManifestEntry>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct ManagedFileId<'a> {
    target: &'a str,
    target_root: &'a str,
    package_id: &'a str,
    relative_path: &'a str,
}

impl PullManifestEntry {
    fn identity(&self) -> ManagedFileId<'_> {
        ManagedFileId {
            target: &self.target,
            target_root: &self.target_root,
            package_id: &self.package_id,
            relative_path: &self.relative_path,
        }
    }
}

impl PullManifest {
    fn contains(&self, target: &str, target_root: &str, pkg_id: &str, rel: &str) -> bool {
        self.entries.iter().any(|e| {
            e.target == target
                && e.target_root == target_root
                && e.package_id == pkg_id
                && e.relative_path == rel
        })
    }

    fn find(
        &self,
        target: &str,
        target_root: &str,
        pkg_id: &str,
        rel: &str,
    ) -> Option<&PullManifestEntry> {
        self.entries.iter().find(|e| {
            e.target == target
                && e.target_root == target_root
                && e.package_id == pkg_id
                && e.relative_path == rel
        })
    }
}

// ── helpers ──────────────────────────────────────────────────────────────

fn hash_content(content: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn configured_targets<'a>(
    export_targets: &'a ExportTargets,
    limit: Option<&str>,
) -> Vec<(&'static str, &'a str)> {
    let mut targets = Vec::new();
    if let Some(ref path) = export_targets.codex {
        if limit.is_none() || limit == Some("codex") {
            targets.push(("codex", path.as_str()));
        }
    }
    if let Some(ref path) = export_targets.claude {
        if limit.is_none() || limit == Some("claude") {
            targets.push(("claude", path.as_str()));
        }
    }
    targets
}

// ── HTTP fetch ───────────────────────────────────────────────────────────

/// Fetches published skill packages from the authoritative registry server
/// at `GET {server_url}/api/published`. The server already returns only
/// published packages; this function additionally filters to skill-type
/// packages since the endpoint may return other package types.
pub async fn fetch_published_packages(
    server_url: &str,
    token: Option<&str>,
) -> Result<Vec<Package>, PullError> {
    let base = server_url.trim_end_matches('/');
    let url = format!("{base}/api/published");

    let mut req = reqwest::Client::new().get(&url);
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }

    let resp = req.send().await.map_err(|e| PullError::FetchFailed {
        url: url.clone(),
        reason: e.to_string(),
    })?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(PullError::ServerError {
            url: url.clone(),
            status,
            body,
        });
    }

    let all_packages: Vec<Package> = resp.json().await.map_err(|e| PullError::FetchFailed {
        url: url.clone(),
        reason: format!("failed to parse response: {e}"),
    })?;

    Ok(all_packages
        .into_iter()
        .filter(|p| p.package_type == PackageType::Skill)
        .collect())
}

// ── public pull API ──────────────────────────────────────────────────────

/// Pure behavior: materialize published skill packages into local export
/// targets and manage the machine-local pull manifest.
///
/// Filters `published_packages` to only published skill-type packages.
/// Draft and non-skill packages are silently excluded. Conflict detection
/// protects unmanaged local files from being overwritten.
///
/// When `dry_run` is true, no files or manifest are mutated. Callers that
/// need HTTP fetching or config loading should use [`cloud_pull`].
pub fn execute_pull(
    data_dir: &Path,
    published_packages: &[Package],
    target_names_and_roots: &[(&str, &str)],
    dry_run: bool,
) -> Result<PullReport, PullError> {
    if target_names_and_roots.is_empty() {
        return Err(PullError::NoConfiguredTargets);
    }

    // Only published skills are exported.
    let published_skills: Vec<&Package> = published_packages
        .iter()
        .filter(|p| p.status == PackageStatus::Published && p.package_type == PackageType::Skill)
        .collect();

    let old_manifest = read_pull_manifest(data_dir);

    let mut report = PullReport {
        dry_run,
        ..PullReport::default()
    };
    let mut new_entries: Vec<PullManifestEntry> = Vec::new();

    for (target_name, target_root) in target_names_and_roots {
        for pkg in &published_skills {
            let rel = format!("{}/{}", pkg.id, SKILL_FILE);
            let abs = Path::new(target_root).join(&rel);
            let content_hash = hash_content(&pkg.content);
            let abs_str = abs.display().to_string();

            // Conflict check: file exists but is not in pull manifest.
            if abs.exists() && !old_manifest.contains(target_name, target_root, &pkg.id, &rel) {
                report.skipped_conflicts.push(PullConflict {
                    target: target_name.to_string(),
                    package_id: pkg.id.clone(),
                    path: abs_str,
                    reason: "unmanaged file exists; not overwriting".to_string(),
                });
                continue;
            }

            // Determine whether this is add / update / unchanged.
            if let Some(old_entry) = old_manifest.find(target_name, target_root, &pkg.id, &rel) {
                if old_entry.content_hash == content_hash {
                    // Unchanged — keep old entry, report.
                    new_entries.push(old_entry.clone());
                    report.unchanged.push(PullEntry {
                        target: target_name.to_string(),
                        package_id: pkg.id.clone(),
                        version: pkg.version.clone(),
                        path: abs_str,
                    });
                    continue;
                }
                // Content changed — will update.
                if !dry_run {
                    write_export_file(&abs, &pkg.content)?;
                }
                report.updated.push(PullEntry {
                    target: target_name.to_string(),
                    package_id: pkg.id.clone(),
                    version: pkg.version.clone(),
                    path: abs_str,
                });
            } else {
                // New file.
                if !dry_run {
                    write_export_file(&abs, &pkg.content)?;
                }
                report.added.push(PullEntry {
                    target: target_name.to_string(),
                    package_id: pkg.id.clone(),
                    version: pkg.version.clone(),
                    path: abs_str,
                });
            }

            new_entries.push(PullManifestEntry {
                target: target_name.to_string(),
                target_root: target_root.to_string(),
                package_id: pkg.id.clone(),
                version: pkg.version.clone(),
                relative_path: rel,
                content_hash,
            });
        }
    }

    // Remove stale managed files (packages no longer published, or target removed).
    let new_set: HashSet<ManagedFileId<'_>> = new_entries.iter().map(|e| e.identity()).collect();

    for old in &old_manifest.entries {
        if !new_set.contains(&old.identity()) {
            let abs = Path::new(&old.target_root).join(&old.relative_path);
            let abs_str = abs.display().to_string();
            if abs.exists() && !dry_run {
                std::fs::remove_file(&abs).map_err(PullError::Io)?;
            }
            report.removed.push(PullEntry {
                target: old.target.clone(),
                package_id: old.package_id.clone(),
                version: old.version.clone(),
                path: abs_str,
            });
        }
    }

    // Clean up empty package dirs under each target.
    if !dry_run {
        for (target_name, target_root) in target_names_and_roots {
            let managed_ids: HashSet<&str> = new_entries
                .iter()
                .filter(|e| e.target == *target_name)
                .map(|e| e.package_id.as_str())
                .collect();
            let old_ids: HashSet<&str> = old_manifest
                .entries
                .iter()
                .filter(|e| e.target == *target_name)
                .map(|e| e.package_id.as_str())
                .collect();
            for id in old_ids.difference(&managed_ids) {
                let dir = Path::new(target_root).join(id);
                if dir.exists() {
                    let _ = std::fs::remove_dir(&dir);
                }
            }
        }
    }

    // Persist new manifest.
    if !dry_run {
        write_pull_manifest(
            data_dir,
            &PullManifest {
                entries: new_entries,
            },
        )?;
    }

    Ok(report)
}

/// Runs a full cloud pull: fetches published skills from the server and
/// exports them to configured local export targets.
///
/// When `limit_target` is `Some("codex")` or `Some("claude")`, only that
/// target is used even if both are configured. `dry_run` reports what would
/// change without writing files or updating the manifest.
pub async fn cloud_pull(
    data_dir: &Path,
    config: &PullConfig,
    limit_target: Option<&str>,
    dry_run: bool,
) -> Result<PullReport, PullError> {
    let targets = configured_targets(&config.export_targets, limit_target);
    if targets.is_empty() {
        return Err(PullError::NoConfiguredTargets);
    }

    let packages = fetch_published_packages(&config.server_url, config.token.as_deref()).await?;

    execute_pull(data_dir, &packages, &targets, dry_run)
}

// ── file I/O ─────────────────────────────────────────────────────────────

fn write_export_file(abs: &Path, content: &str) -> Result<(), PullError> {
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(PullError::Io)?;
    }
    std::fs::write(abs, content).map_err(PullError::Io)?;
    Ok(())
}

// ── manifest disk I/O ────────────────────────────────────────────────────

fn read_pull_manifest(data_dir: &Path) -> PullManifest {
    let path = pull_manifest_path(data_dir);
    match std::fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
        Err(_) => PullManifest::default(),
    }
}

fn write_pull_manifest(data_dir: &Path, manifest: &PullManifest) -> Result<(), PullError> {
    let dir = exports_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(PullError::Io)?;
    let json = serde_json::to_string_pretty(manifest).map_err(PullError::ManifestJson)?;
    std::fs::write(pull_manifest_path(data_dir), json).map_err(PullError::Io)?;
    Ok(())
}

// ── tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PackageScope, PackageStatus, PackageType};
    use tempfile::tempdir;

    fn published_skill(id: &str, version: &str, content: &str) -> Package {
        Package {
            id: id.to_string(),
            name: format!("{id} skill"),
            description: String::new(),
            package_type: PackageType::Skill,
            category: "coding".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: String::new(),
            version: version.to_string(),
            content: content.to_string(),
            status: PackageStatus::Published,
            published_at: Some("1000".to_string()),
            upstream: None,
        }
    }

    fn draft_skill(id: &str) -> Package {
        Package {
            id: id.to_string(),
            name: format!("{id} skill"),
            description: String::new(),
            package_type: PackageType::Skill,
            category: "coding".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: String::new(),
            version: "1.0.0".to_string(),
            content: "# Draft".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        }
    }

    fn mcp_published(id: &str) -> Package {
        Package {
            id: id.to_string(),
            name: format!("{id} mcp"),
            description: String::new(),
            package_type: PackageType::McpServer,
            category: "tools".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: String::new(),
            version: "1.0.0".to_string(),
            content: "# MCP".to_string(),
            status: PackageStatus::Published,
            published_at: Some("1000".to_string()),
            upstream: None,
        }
    }

    #[test]
    fn pull_config_read_write_round_trip() {
        let tmp = tempdir().unwrap();
        let config = PullConfig {
            server_url: "https://skills.example.com".to_string(),
            token: Some("secret123".to_string()),
            export_targets: ExportTargets {
                codex: Some("/tmp/codex".to_string()),
                claude: None,
            },
        };
        write_pull_config(tmp.path(), &config).unwrap();

        let read = read_pull_config(tmp.path()).unwrap();
        assert_eq!(read.server_url, "https://skills.example.com");
        assert_eq!(read.token.as_deref(), Some("secret123"));
        assert_eq!(read.export_targets.codex.as_deref(), Some("/tmp/codex"));
        assert!(read.export_targets.claude.is_none());
    }

    #[test]
    fn missing_pull_config_is_error() {
        let tmp = tempdir().unwrap();
        let err = read_pull_config(tmp.path()).unwrap_err();
        assert!(matches!(err, PullConfigError::MissingConfig { .. }));
    }

    #[test]
    fn pull_config_not_sqlite_config() {
        // pull-config.toml is separate from config.toml.
        let tmp = tempdir().unwrap();
        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets::default(),
        };
        write_pull_config(tmp.path(), &config).unwrap();
        assert!(pull_config_path(tmp.path()).exists());
        assert!(!tmp.path().join("config.toml").exists());
    }

    #[tokio::test]
    async fn cloud_pull_no_targets_is_error() {
        let tmp = tempdir().unwrap();
        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets::default(),
        };
        let err = cloud_pull(tmp.path(), &config, None, false)
            .await
            .unwrap_err();
        assert!(matches!(err, PullError::NoConfiguredTargets));
    }

    #[tokio::test]
    async fn cloud_pull_basic_export() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        let claude_dir = tmp.path().join("claude-target");
        std::fs::create_dir_all(&codex_dir).unwrap();
        std::fs::create_dir_all(&claude_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: Some(claude_dir.display().to_string()),
            },
        };

        let packages = vec![published_skill("my-skill", "1.0.0", "# Hello")];

        let report = cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();

        assert_eq!(report.added.len(), 2); // codex + claude
        assert!(report.updated.is_empty());
        assert!(report.unchanged.is_empty());
        assert!(report.removed.is_empty());

        let codex_file = codex_dir.join("my-skill/SKILL.md");
        let claude_file = claude_dir.join("my-skill/SKILL.md");
        assert!(codex_file.exists());
        assert!(claude_file.exists());
        assert_eq!(std::fs::read_to_string(&codex_file).unwrap(), "# Hello");

        // Verify entries in report.
        assert_eq!(report.added[0].package_id, "my-skill");
        assert_eq!(report.added[0].version, "1.0.0");
    }

    #[tokio::test]
    async fn cloud_pull_limit_target() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        let claude_dir = tmp.path().join("claude-target");
        std::fs::create_dir_all(&codex_dir).unwrap();
        std::fs::create_dir_all(&claude_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: Some(claude_dir.display().to_string()),
            },
        };

        let packages = vec![published_skill("my-skill", "1.0.0", "# Hello")];

        let report = cloud_pull_with_packages(tmp.path(), &config, &packages, Some("codex"), false)
            .await
            .unwrap();

        assert_eq!(report.added.len(), 1);
        assert_eq!(report.added[0].target, "codex");
        assert!(codex_dir.join("my-skill/SKILL.md").exists());
        assert!(!claude_dir.join("my-skill/SKILL.md").exists());
    }

    #[tokio::test]
    async fn cloud_pull_dry_run_does_not_write() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        let packages = vec![published_skill("my-skill", "1.0.0", "# Hello")];

        let report = cloud_pull_with_packages(tmp.path(), &config, &packages, None, true)
            .await
            .unwrap();

        assert_eq!(report.added.len(), 1);
        assert!(!codex_dir.join("my-skill/SKILL.md").exists());
        // Manifest should not be written.
        assert!(!pull_manifest_path(tmp.path()).exists());
    }

    #[tokio::test]
    async fn cloud_pull_skips_unmanaged_conflict() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        // Pre-create an unmanaged file.
        let pkg_dir = codex_dir.join("my-skill");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("SKILL.md"), "existing").unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        let packages = vec![published_skill("my-skill", "1.0.0", "# Hello")];

        let report = cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();

        assert_eq!(report.skipped_conflicts.len(), 1);
        assert_eq!(report.skipped_conflicts[0].package_id, "my-skill");
        assert!(report.added.is_empty());
        assert_eq!(
            std::fs::read_to_string(pkg_dir.join("SKILL.md")).unwrap(),
            "existing"
        );
    }

    #[tokio::test]
    async fn cloud_pull_updates_managed_file() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        // First pull.
        let packages_v1 = vec![published_skill("my-skill", "1.0.0", "# Version 1")];
        let report1 = cloud_pull_with_packages(tmp.path(), &config, &packages_v1, None, false)
            .await
            .unwrap();
        assert_eq!(report1.added.len(), 1);

        // Second pull with updated content.
        let packages_v2 = vec![published_skill("my-skill", "2.0.0", "# Version 2")];
        let report2 = cloud_pull_with_packages(tmp.path(), &config, &packages_v2, None, false)
            .await
            .unwrap();

        assert_eq!(report2.updated.len(), 1);
        assert_eq!(report2.updated[0].version, "2.0.0");
        assert_eq!(
            std::fs::read_to_string(codex_dir.join("my-skill/SKILL.md")).unwrap(),
            "# Version 2"
        );
    }

    #[tokio::test]
    async fn cloud_pull_unchanged_managed_file() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        let packages = vec![published_skill("my-skill", "1.0.0", "# Same")];

        // First pull.
        cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();

        // Second pull with same content.
        let report = cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();

        assert_eq!(report.unchanged.len(), 1);
        assert!(report.added.is_empty());
        assert!(report.updated.is_empty());
    }

    #[tokio::test]
    async fn cloud_pull_removes_stale_file() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        // Pull package A.
        let packages = vec![published_skill("pkg-a", "1.0.0", "# A")];
        cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();
        assert!(codex_dir.join("pkg-a/SKILL.md").exists());

        // Pull with empty list — pkg-a should be removed.
        let report = cloud_pull_with_packages(tmp.path(), &config, &[], None, false)
            .await
            .unwrap();

        assert_eq!(report.removed.len(), 1);
        assert_eq!(report.removed[0].package_id, "pkg-a");
        assert!(!codex_dir.join("pkg-a/SKILL.md").exists());
    }

    #[tokio::test]
    async fn cloud_pull_dry_run_does_not_remove() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        let packages = vec![published_skill("pkg-a", "1.0.0", "# A")];
        cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();

        let report = cloud_pull_with_packages(tmp.path(), &config, &[], None, true)
            .await
            .unwrap();

        assert_eq!(report.removed.len(), 1);
        assert!(codex_dir.join("pkg-a/SKILL.md").exists()); // still there
    }

    #[tokio::test]
    async fn cloud_pull_fetches_only_published_skills() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();

        let config = PullConfig {
            server_url: "https://s.example.com".to_string(),
            token: None,
            export_targets: ExportTargets {
                codex: Some(codex_dir.display().to_string()),
                claude: None,
            },
        };

        // Mix of published, draft, and non-skill.
        let packages = vec![
            published_skill("good-skill", "1.0.0", "# Good"),
            draft_skill("draft-skill"),
            mcp_published("mcp-pkg"),
        ];

        let report = cloud_pull_with_packages(tmp.path(), &config, &packages, None, false)
            .await
            .unwrap();

        // Only the published skill should be exported.
        assert_eq!(report.added.len(), 1);
        assert_eq!(report.added[0].package_id, "good-skill");
    }

    // ── test helper: bypass HTTP by passing packages directly ────────────

    async fn cloud_pull_with_packages(
        data_dir: &Path,
        config: &PullConfig,
        packages: &[Package],
        limit_target: Option<&str>,
        dry_run: bool,
    ) -> Result<PullReport, PullError> {
        let targets = configured_targets(&config.export_targets, limit_target);
        execute_pull(data_dir, packages, &targets, dry_run)
    }
}
