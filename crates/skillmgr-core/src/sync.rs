//! Local sync / export to configured targets.
//!
//! Sync writes exported skill files (`SKILL.md`) to configured Codex and Claude
//! export target directories. Only published skill packages are exported; draft
//! packages are skipped. A sync manifest tracks managed files so that unmanaged
//! files are never overwritten or deleted.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{PackageStatus, PackageType};
use crate::settings::{self, read_settings, Settings};
use crate::Package;

/// Subdirectory under the data dir where the sync manifest lives.
const EXPORTS_DIR: &str = "exports";
/// File name of the sync manifest.
const MANIFEST_FILE: &str = "sync-manifest.json";
/// File written into each package export directory.
const SKILL_FILE: &str = "SKILL.md";

// ── error type ──────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum SyncError {
    /// No export targets are configured.
    NoConfiguredTargets,
    /// Failed to read settings.
    Settings(settings::SettingsError),
    /// I/O error.
    Io(std::io::Error),
    /// Manifest serialization/deserialization error.
    ManifestJson(serde_json::Error),
    /// Unexpected internal error from the registry.
    Internal(anyhow::Error),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SyncError::NoConfiguredTargets => {
                write!(f, "no export targets configured; run `skillmgr settings set-target <codex|claude> <path>` first")
            }
            SyncError::Settings(e) => write!(f, "settings error: {e}"),
            SyncError::Io(e) => write!(f, "i/o error: {e}"),
            SyncError::ManifestJson(e) => write!(f, "sync manifest error: {e}"),
            SyncError::Internal(e) => write!(f, "internal error: {e}"),
        }
    }
}

impl std::error::Error for SyncError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SyncError::Settings(e) => Some(e),
            SyncError::Io(e) => Some(e),
            SyncError::ManifestJson(e) => Some(e),
            SyncError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

impl From<settings::SettingsError> for SyncError {
    fn from(e: settings::SettingsError) -> Self {
        SyncError::Settings(e)
    }
}

// ── report ──────────────────────────────────────────────────────────────

/// Result of a sync operation, designed for JSON serialization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub exported: Vec<ExportedFile>,
    pub removed: Vec<RemovedFile>,
    pub skipped: Vec<SkippedPackage>,
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedFile {
    pub target: String,
    pub package_id: String,
    pub version: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemovedFile {
    pub target: String,
    pub package_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkippedPackage {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub target: String,
    pub package_id: String,
    pub path: String,
    pub reason: String,
}

// ── manifest ────────────────────────────────────────────────────────────

/// A sync manifest entry tracking one exported file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct ManifestEntry {
    target: String,
    target_root: String,
    package_id: String,
    version: String,
    relative_path: String,
    /// Content hash for change detection.
    content_hash: String,
}

/// Ordered collection of manifest entries.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Manifest {
    entries: Vec<ManifestEntry>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct ManagedFileIdentity<'a> {
    target: &'a str,
    target_root: &'a str,
    package_id: &'a str,
    relative_path: &'a str,
}

impl ManifestEntry {
    fn identity(&self) -> ManagedFileIdentity<'_> {
        ManagedFileIdentity {
            target: &self.target,
            target_root: &self.target_root,
            package_id: &self.package_id,
            relative_path: &self.relative_path,
        }
    }
}

impl Manifest {
    fn contains(&self, target: &str, target_root: &str, pkg_id: &str, rel: &str) -> bool {
        self.entries.iter().any(|e| {
            e.target == target
                && e.target_root == target_root
                && e.package_id == pkg_id
                && e.relative_path == rel
        })
    }
}

// ── paths ───────────────────────────────────────────────────────────────

fn exports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(EXPORTS_DIR)
}

fn manifest_path(data_dir: &Path) -> PathBuf {
    exports_dir(data_dir).join(MANIFEST_FILE)
}

// ── helpers ─────────────────────────────────────────────────────────────

fn hash_content(content: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn configured_targets(settings: &Settings) -> Vec<(&'static str, &str)> {
    let mut targets = Vec::new();
    if let Some(ref path) = settings.export_targets.codex {
        targets.push(("codex", path.as_str()));
    }
    if let Some(ref path) = settings.export_targets.claude {
        targets.push(("claude", path.as_str()));
    }
    targets
}

// ── public API ──────────────────────────────────────────────────────────

/// Snapshot of sync state for use by `status()`. Read-only; never mutates
/// the manifest or any target files.
pub fn sync_status(data_dir: &Path) -> SyncStatusSummary {
    let manifest_exists = manifest_path(data_dir).exists();
    let manifest = read_manifest(data_dir);
    let managed_file_count = manifest.entries.len();

    let mut unmanaged_conflict_count: usize = 0;
    if let Ok(settings) = read_settings(data_dir) {
        for (target_name, target_root) in configured_targets(&settings) {
            // Directories directly under target_root corresponding to known
            // package-style subdirs (any name): check if they contain SKILL.md
            // and are not managed.
            let root = Path::new(target_root);
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let dir = entry.path();
                    if !dir.is_dir() {
                        continue;
                    }
                    let skill_file = dir.join(SKILL_FILE);
                    if !skill_file.is_file() {
                        continue;
                    }
                    let pkg_id = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    let rel = format!("{}/{}", pkg_id, SKILL_FILE);
                    if !manifest.contains(target_name, target_root, pkg_id, &rel) {
                        unmanaged_conflict_count += 1;
                    }
                }
            }
        }
    }

    SyncStatusSummary {
        sync_manifest_exists: manifest_exists,
        managed_file_count,
        unmanaged_conflict_count,
    }
}

/// Read-only summary for `Status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusSummary {
    pub sync_manifest_exists: bool,
    pub managed_file_count: usize,
    pub unmanaged_conflict_count: usize,
}

/// Runs a full sync: exports published skills to every configured target,
/// cleans up previously-managed files that are no longer needed, and reports
/// skipped packages and unmanaged-file conflicts.
///
/// Requires `data_dir` to point to an initialized registry with at least one
/// configured export target.
pub async fn sync_packages(data_dir: &Path) -> Result<SyncReport, SyncError> {
    let settings = read_settings(data_dir)?;
    let targets = configured_targets(&settings);

    if targets.is_empty() {
        return Err(SyncError::NoConfiguredTargets);
    }

    // Load published skill packages.
    let packages = crate::list_packages(data_dir)
        .await
        .map_err(SyncError::Internal)?;
    let published_skills: Vec<&Package> = packages
        .iter()
        .filter(|p| p.status == PackageStatus::Published && p.package_type == PackageType::Skill)
        .collect();

    let old_manifest = read_manifest(data_dir);

    let mut report = SyncReport {
        exported: Vec::new(),
        removed: Vec::new(),
        skipped: Vec::new(),
        conflicts: Vec::new(),
    };

    // Track which packages are skipped (draft or non-skill published).
    for pkg in &packages {
        if pkg.status != PackageStatus::Published {
            report.skipped.push(SkippedPackage {
                id: pkg.id.clone(),
                reason: "draft".to_string(),
            });
        } else if pkg.package_type != PackageType::Skill {
            report.skipped.push(SkippedPackage {
                id: pkg.id.clone(),
                reason: format!("unsupported type '{}'", pkg.package_type),
            });
        }
    }

    let mut new_entries: Vec<ManifestEntry> = Vec::new();

    for (target_name, target_root) in &targets {
        for pkg in &published_skills {
            let rel = format!("{}/{}", pkg.id, SKILL_FILE);
            let abs = Path::new(target_root).join(&rel);

            // Conflict check: file exists but is not managed.
            if abs.exists() && !old_manifest.contains(target_name, target_root, &pkg.id, &rel) {
                report.conflicts.push(Conflict {
                    target: target_name.to_string(),
                    package_id: pkg.id.clone(),
                    path: abs.display().to_string(),
                    reason: "unmanaged file exists; not overwriting".to_string(),
                });
                continue;
            }

            // Write the file.
            if let Some(parent) = abs.parent() {
                // create_dir_all fails with AlreadyExists when a path
                // component is a non-directory. If it's a previously-managed
                // symlink or file we can safely replace it; otherwise treat
                // it as a conflict.
                if let Err(e) = std::fs::create_dir_all(parent) {
                    if e.kind() == std::io::ErrorKind::AlreadyExists && !parent.is_dir() {
                        if old_manifest.contains(target_name, target_root, &pkg.id, &rel) {
                            std::fs::remove_file(parent).map_err(SyncError::Io)?;
                            std::fs::create_dir_all(parent).map_err(SyncError::Io)?;
                        } else {
                            report.conflicts.push(Conflict {
                                target: target_name.to_string(),
                                package_id: pkg.id.clone(),
                                path: parent.display().to_string(),
                                reason: "unmanaged non-directory exists at package path; not overwriting"
                                    .to_string(),
                            });
                            continue;
                        }
                    } else {
                        return Err(SyncError::Io(e));
                    }
                }
            }
            std::fs::write(&abs, &pkg.content).map_err(SyncError::Io)?;

            let content_hash = hash_content(&pkg.content);
            new_entries.push(ManifestEntry {
                target: target_name.to_string(),
                target_root: target_root.to_string(),
                package_id: pkg.id.clone(),
                version: pkg.version.clone(),
                relative_path: rel.clone(),
                content_hash,
            });

            report.exported.push(ExportedFile {
                target: target_name.to_string(),
                package_id: pkg.id.clone(),
                version: pkg.version.clone(),
                path: abs.display().to_string(),
            });
        }
    }

    // Build a quick-lookup of managed file identities. Version and content hash
    // are metadata; they must not make a still-current path look stale.
    let new_set: HashSet<ManagedFileIdentity<'_>> =
        new_entries.iter().map(ManifestEntry::identity).collect();

    // Clean up old managed files that are no longer needed.
    for old in &old_manifest.entries {
        if !new_set.contains(&old.identity()) {
            let abs = Path::new(&old.target_root).join(&old.relative_path);
            if abs.exists() {
                std::fs::remove_file(&abs).map_err(SyncError::Io)?;
            }
            report.removed.push(RemovedFile {
                target: old.target.clone(),
                package_id: old.package_id.clone(),
                path: abs.display().to_string(),
            });
        }
    }

    // Clean up empty package dirs under each target.
    // Only remove dirs that directly correspond to a once-exported package id
    // and are now empty.
    for (target_name, target_root) in &targets {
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
                // Only remove if empty (the SKILL.md was already removed above).
                let _ = std::fs::remove_dir(&dir);
            }
        }
    }

    write_manifest(
        data_dir,
        &Manifest {
            entries: new_entries,
        },
    )?;

    Ok(report)
}

// ── manifest disk I/O ───────────────────────────────────────────────────

fn read_manifest(data_dir: &Path) -> Manifest {
    let path = manifest_path(data_dir);
    match std::fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
        Err(_) => Manifest::default(),
    }
}

fn write_manifest(data_dir: &Path, manifest: &Manifest) -> Result<(), SyncError> {
    let dir = exports_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(SyncError::Io)?;
    let json = serde_json::to_string_pretty(manifest).map_err(SyncError::ManifestJson)?;
    std::fs::write(manifest_path(data_dir), json).map_err(SyncError::Io)?;
    Ok(())
}

// ── tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{create_package, init, publish_package, PackageScope, PackageStatus, PackageType};
    use settings::ExportTargets;
    use tempfile::tempdir;

    fn skill(id: &str, version: &str, content: &str) -> Package {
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
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        }
    }

    async fn create_and_publish(data_dir: &Path, pkg: &mut Package) {
        create_package(data_dir, pkg).await.unwrap();
        publish_package(data_dir, &pkg.id).await.unwrap();
    }

    async fn init_with_targets(data_dir: &Path, codex: &str, claude: &str) {
        init(data_dir).await.unwrap();
        settings::write_settings(
            data_dir,
            &Settings {
                export_targets: ExportTargets {
                    codex: Some(codex.to_string()),
                    claude: Some(claude.to_string()),
                },
            },
        )
        .unwrap();
    }

    #[tokio::test]
    async fn sync_no_configured_targets_error() {
        let tmp = tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        // No settings written — no targets configured.
        let err = sync_packages(tmp.path()).await.unwrap_err();
        assert!(matches!(err, SyncError::NoConfiguredTargets));
    }

    #[tokio::test]
    async fn sync_export_published_skills() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        let claude_dir = tmp.path().join("claude-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            claude_dir.to_str().unwrap(),
        )
        .await;

        let mut pkg = skill("my-skill", "1.0.0", "# Hello");
        create_and_publish(tmp.path(), &mut pkg).await;

        let report = sync_packages(tmp.path()).await.unwrap();
        assert_eq!(report.exported.len(), 2); // codex + claude
        assert!(report.removed.is_empty());
        assert!(report.conflicts.is_empty());

        // Verify files were written.
        let codex_file = codex_dir.join("my-skill").join("SKILL.md");
        let claude_file = claude_dir.join("my-skill").join("SKILL.md");
        assert!(codex_file.exists());
        assert!(claude_file.exists());
        assert_eq!(std::fs::read_to_string(&codex_file).unwrap(), "# Hello");
    }

    #[tokio::test]
    async fn sync_skips_draft_packages() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            tmp.path().join("claude-target").to_str().unwrap(),
        )
        .await;

        // Create draft (not published).
        let mut draft = skill("draft-one", "0.1.0", "# Draft");
        create_package(tmp.path(), &mut draft).await.unwrap();
        // NOT published.

        let report = sync_packages(tmp.path()).await.unwrap();
        assert!(report.exported.is_empty());
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].id, "draft-one");
        assert_eq!(report.skipped[0].reason, "draft");
    }

    #[tokio::test]
    async fn sync_unmanaged_file_conflict() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        let claude_dir = tmp.path().join("claude-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            claude_dir.to_str().unwrap(),
        )
        .await;

        // Pre-create an unmanaged file at the codex export path.
        let pkg_dir = codex_dir.join("my-skill");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("SKILL.md"), "existing content").unwrap();

        let mut pkg = skill("my-skill", "1.0.0", "# New");
        create_and_publish(tmp.path(), &mut pkg).await;

        let report = sync_packages(tmp.path()).await.unwrap();
        // codex has a conflict; claude exports normally.
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.conflicts[0].target, "codex");
        assert_eq!(report.conflicts[0].package_id, "my-skill");
        assert_eq!(report.exported.len(), 1); // only claude

        // The unmanaged file should be untouched.
        assert_eq!(
            std::fs::read_to_string(pkg_dir.join("SKILL.md")).unwrap(),
            "existing content"
        );
    }

    #[tokio::test]
    async fn sync_updates_previously_managed_file() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            tmp.path().join("claude-target").to_str().unwrap(),
        )
        .await;

        // First sync — create managed file at codex.
        let mut pkg = skill("my-skill", "1.0.0", "# Version 1");
        create_and_publish(tmp.path(), &mut pkg).await;
        sync_packages(tmp.path()).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(codex_dir.join("my-skill/SKILL.md")).unwrap(),
            "# Version 1"
        );

        // Overwrite the managed file to simulate external change.
        let file = codex_dir.join("my-skill/SKILL.md");
        std::fs::write(&file, "# Version 2").unwrap();

        let report = sync_packages(tmp.path()).await.unwrap();
        // Two targets, both export — managed file updated at codex.
        assert_eq!(report.exported.len(), 2);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "# Version 1" // back to canonical content
        );
    }

    #[tokio::test]
    async fn sync_keeps_current_file_when_manifest_metadata_changes() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            tmp.path().join("claude-target").to_str().unwrap(),
        )
        .await;

        let mut pkg = skill("my-skill", "2.0.0", "# Current");
        create_and_publish(tmp.path(), &mut pkg).await;

        write_manifest(
            tmp.path(),
            &Manifest {
                entries: vec![ManifestEntry {
                    target: "codex".to_string(),
                    target_root: codex_dir.display().to_string(),
                    package_id: "my-skill".to_string(),
                    version: "1.0.0".to_string(),
                    relative_path: "my-skill/SKILL.md".to_string(),
                    content_hash: "old-hash".to_string(),
                }],
            },
        )
        .unwrap();

        let report = sync_packages(tmp.path()).await.unwrap();
        let file = codex_dir.join("my-skill/SKILL.md");
        assert!(file.exists());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "# Current");
        assert!(!report
            .removed
            .iter()
            .any(|r| r.target == "codex" && r.package_id == "my-skill"));
    }

    #[tokio::test]
    async fn sync_removes_stale_managed_file() {
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        let claude_dir = tmp.path().join("claude-target");
        let claude_str = claude_dir.to_str().unwrap().to_string();
        init_with_targets(tmp.path(), codex_dir.to_str().unwrap(), &claude_str).await;

        // Export one package.
        let mut pkg = skill("old-pkg", "1.0.0", "# Old");
        create_and_publish(tmp.path(), &mut pkg).await;
        sync_packages(tmp.path()).await.unwrap();
        assert!(codex_dir.join("old-pkg/SKILL.md").exists());

        // Change codex target path; keep claude the same.
        let new_codex = tmp.path().join("codex-v2");
        settings::write_settings(
            tmp.path(),
            &Settings {
                export_targets: ExportTargets {
                    codex: Some(new_codex.to_str().unwrap().to_string()),
                    claude: Some(claude_str),
                },
            },
        )
        .unwrap();

        let report = sync_packages(tmp.path()).await.unwrap();
        // Only the old codex file removed; claude path unchanged so its file stays.
        assert_eq!(report.removed.len(), 1);
        assert_eq!(report.removed[0].package_id, "old-pkg");
        assert_eq!(report.removed[0].target, "codex");
        assert!(!codex_dir.join("old-pkg/SKILL.md").exists());
        assert!(claude_dir.join("old-pkg/SKILL.md").exists());
    }

    #[tokio::test]
    async fn sync_replaces_managed_broken_symlink_at_package_dir() {
        // When a previously-managed package path was replaced by a broken
        // symlink, sync should replace the symlink with a real directory.
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            tmp.path().join("claude-target").to_str().unwrap(),
        )
        .await;

        let mut pkg = skill("my-skill", "1.0.0", "# Content");
        create_and_publish(tmp.path(), &mut pkg).await;

        // First sync establishes a managed path.
        sync_packages(tmp.path()).await.unwrap();
        assert!(codex_dir.join("my-skill/SKILL.md").exists());

        // Replace the managed directory with a broken symlink.
        std::fs::remove_dir_all(codex_dir.join("my-skill")).unwrap();
        std::os::unix::fs::symlink("/nonexistent/path", codex_dir.join("my-skill")).unwrap();

        // Second sync: the broken symlink is managed, so it is replaced.
        let report = sync_packages(tmp.path()).await.unwrap();
        assert!(
            report.conflicts.is_empty(),
            "managed broken symlink should be replaced, not conflicted"
        );
        assert!(
            !codex_dir.join("my-skill").is_symlink(),
            "broken symlink should be replaced with a directory"
        );
        assert!(codex_dir.join("my-skill/SKILL.md").exists());
    }

    #[tokio::test]
    async fn sync_conflicts_on_unmanaged_non_directory_at_package_path() {
        // An unmanaged file or broken symlink at the package dir path should
        // produce a conflict rather than being silently removed.
        for scenario in ["unmanaged-file", "unmanaged-broken-symlink"] {
            let tmp = tempdir().unwrap();
            let codex_dir = tmp.path().join("codex-target");
            init_with_targets(
                tmp.path(),
                codex_dir.to_str().unwrap(),
                tmp.path().join("claude-target").to_str().unwrap(),
            )
            .await;

            let mut pkg = skill("my-skill", "1.0.0", "# Content");
            create_and_publish(tmp.path(), &mut pkg).await;

            // Place an unmanaged non-directory at the package path *before* any sync.
            // The target root may not exist yet, so ensure it does.
            std::fs::create_dir_all(&codex_dir).unwrap();
            match scenario {
                "unmanaged-file" => {
                    std::fs::write(codex_dir.join("my-skill"), "rogue file").unwrap();
                }
                "unmanaged-broken-symlink" => {
                    std::os::unix::fs::symlink("/nonexistent/path", codex_dir.join("my-skill"))
                        .unwrap();
                }
                _ => unreachable!(),
            }

            let report = sync_packages(tmp.path()).await.unwrap();
            assert_eq!(
                report.conflicts.len(),
                1,
                "scenario '{scenario}': unmanaged non-directory must be a conflict"
            );
            assert_eq!(report.conflicts[0].package_id, "my-skill");
            assert!(
                report.conflicts[0].reason.contains("unmanaged"),
                "scenario '{scenario}': conflict reason must mention unmanaged"
            );
            // The rogue file/symlink must still exist — not deleted.
            if scenario == "unmanaged-file" {
                assert!(codex_dir.join("my-skill").is_file());
            } else {
                assert!(codex_dir.join("my-skill").is_symlink());
            }
            // And SKILL.md must not be inside it.
            assert!(!codex_dir.join("my-skill").join("SKILL.md").exists());
        }
    }

    #[tokio::test]
    async fn sync_follows_managed_symlink_to_directory() {
        // A managed symlink pointing to a real directory is a valid
        // export target; sync should write into the target directory.
        let tmp = tempdir().unwrap();
        let codex_dir = tmp.path().join("codex-target");
        init_with_targets(
            tmp.path(),
            codex_dir.to_str().unwrap(),
            tmp.path().join("claude-target").to_str().unwrap(),
        )
        .await;

        let mut pkg = skill("my-skill", "1.0.0", "# Content");
        create_and_publish(tmp.path(), &mut pkg).await;

        // First sync — creates the directory normally.
        sync_packages(tmp.path()).await.unwrap();
        let orig_file = codex_dir.join("my-skill/SKILL.md");
        assert!(orig_file.exists());

        // Replace the managed dir with a symlink to a real directory.
        let real_dir = tmp.path().join("real-my-skill");
        std::fs::create_dir_all(&real_dir).unwrap();
        std::fs::remove_dir_all(codex_dir.join("my-skill")).unwrap();
        std::os::unix::fs::symlink(&real_dir, codex_dir.join("my-skill")).unwrap();

        // Second sync: symlink to a real dir is valid; writes through it.
        let report = sync_packages(tmp.path()).await.unwrap();
        assert!(
            report.conflicts.is_empty(),
            "managed symlink to real dir should not conflict"
        );
        assert!(real_dir.join("SKILL.md").exists());
        assert_eq!(
            std::fs::read_to_string(real_dir.join("SKILL.md")).unwrap(),
            "# Content"
        );
    }
}
