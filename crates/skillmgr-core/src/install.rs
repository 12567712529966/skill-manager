//! External source installation into the local registry.
//!
//! Installation imports a source into registry-owned storage first. Sync/export
//! remains a separate step.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::{
    create_package, current_timestamp, db_path, load_package_from_dir, CreatePackageError,
    LoadPackageError, Package, PackageScope, PackageStatus, PackageType, Upstream,
};

const SNAPSHOT_DIR: &str = "packages";

/// Result returned after installing a source.
#[derive(Debug, Clone, Serialize)]
pub struct InstallResult {
    /// Single-package install: the installed package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<Package>,
    /// Single-package install: snapshot path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_path: Option<String>,
    /// Batch (compatibility) import: the installed packages.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub packages: Vec<Package>,
    /// Batch (compatibility) import: skipped package ids with reasons.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub skipped: Vec<BatchSkip>,
}

/// A package that was skipped during a batch compatibility import.
#[derive(Debug, Clone, Serialize)]
pub struct BatchSkip {
    pub id: String,
    pub reason: String,
}

/// Errors returned by `install_package`.
#[derive(Debug)]
pub enum InstallError {
    Uninitialized,
    DuplicateId {
        id: String,
    },
    /// The source string could not be classified as a supported source type.
    UnsupportedSource(String),
    /// Git clone failed — the source string was valid but the clone operation
    /// did not succeed.
    CloneFailed {
        source: String,
        reason: String,
    },
    /// The resolved package directory is missing required files.
    NotAPackage {
        path: String,
        reason: String,
    },
    Load(LoadPackageError),
    Create(CreatePackageError),
    Snapshot(std::io::Error),
    Internal(anyhow::Error),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::Uninitialized => {
                write!(f, "registry is not initialized; run `skillmgr init` first")
            }
            InstallError::DuplicateId { id } => {
                write!(
                    f,
                    "package '{id}' already exists; installation is insert-only in this slice"
                )
            }
            InstallError::UnsupportedSource(source) => {
                write!(f, "unsupported install source '{source}'")
            }
            InstallError::CloneFailed { source, reason } => {
                write!(f, "failed to clone '{source}': {reason}")
            }
            InstallError::NotAPackage { path, reason } => {
                write!(f, "source at '{path}' is not a valid package: {reason}")
            }
            InstallError::Load(e) => write!(f, "{e}"),
            InstallError::Create(e) => write!(f, "{e}"),
            InstallError::Snapshot(e) => write!(f, "failed to write package snapshot: {e}"),
            InstallError::Internal(e) => write!(f, "internal error: {e}"),
        }
    }
}

impl std::error::Error for InstallError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            InstallError::Load(e) => Some(e),
            InstallError::Create(e) => Some(e),
            InstallError::Snapshot(e) => Some(e),
            InstallError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

pub async fn install_package(data_dir: &Path, source: &str) -> Result<InstallResult, InstallError> {
    if !db_path(data_dir).exists() {
        return Err(InstallError::Uninitialized);
    }

    let resolved = resolve_source(source)?;
    let package_dir = &resolved.package_dir;

    // Validate the resolved dir is a package. On failure, clean up any
    // temp clone before returning the error.
    if let Err(e) = check_package_dir(package_dir) {
        // Compatibility path: scan skills/*/SKILL.md.
        let skills_dir = package_dir.join("skills");
        if skills_dir.is_dir() {
            let report = import_skills_dir(data_dir, &skills_dir, &resolved).await;
            if let Some(temp_dir) = resolved.temp_dir {
                let _ = std::fs::remove_dir_all(temp_dir);
            }
            return report;
        }
        if let Some(temp_dir) = resolved.temp_dir {
            let _ = std::fs::remove_dir_all(temp_dir);
        }
        return Err(e);
    }

    let mut pkg = load_package_from_dir(package_dir).map_err(InstallError::Load)?;
    pkg.upstream = Some(Upstream {
        source: resolved.source,
        kind: resolved.kind,
        commit: resolved.commit,
        path: resolved.path,
        imported_at: current_timestamp(),
    });

    let snapshot_path = snapshot_path(data_dir, &pkg);
    if snapshot_path.exists() {
        return Err(InstallError::DuplicateId { id: pkg.id.clone() });
    }
    write_snapshot(&snapshot_path, package_dir).map_err(InstallError::Snapshot)?;

    let create_result = create_package(data_dir, &mut pkg).await;
    if let Some(temp_dir) = resolved.temp_dir {
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    match create_result {
        Ok(()) => Ok(InstallResult {
            package: Some(pkg),
            snapshot_path: Some(snapshot_path.display().to_string()),
            packages: Vec::new(),
            skipped: Vec::new(),
        }),
        Err(CreatePackageError::DuplicateId { id }) => {
            let _ = std::fs::remove_dir_all(&snapshot_path);
            Err(InstallError::DuplicateId { id })
        }
        Err(CreatePackageError::Uninitialized) => {
            let _ = std::fs::remove_dir_all(&snapshot_path);
            Err(InstallError::Uninitialized)
        }
        Err(CreatePackageError::Validation(errors)) => {
            let _ = std::fs::remove_dir_all(&snapshot_path);
            Err(InstallError::Create(CreatePackageError::Validation(errors)))
        }
        Err(CreatePackageError::Internal(e)) => {
            let _ = std::fs::remove_dir_all(&snapshot_path);
            Err(InstallError::Internal(e))
        }
    }
}

/// Scans `skills_dir` for subdirectories containing `SKILL.md` and imports
/// each as a draft skill package.
async fn import_skills_dir(
    data_dir: &Path,
    skills_dir: &Path,
    resolved: &ResolvedSource,
) -> Result<InstallResult, InstallError> {
    let mut packages: Vec<Package> = Vec::new();
    let mut skipped: Vec<BatchSkip> = Vec::new();

    let dir_entries = match std::fs::read_dir(skills_dir) {
        Ok(entries) => entries,
        Err(e) => return Err(InstallError::Snapshot(e)),
    };

    for entry in dir_entries {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let skill_dir = entry.path();
        if !skill_dir.is_dir() {
            continue;
        }
        let skill_md = skill_dir.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }

        let id = skill_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() || id.starts_with('.') {
            continue;
        }

        let content = match std::fs::read_to_string(&skill_md) {
            Ok(c) => c,
            Err(_) => {
                skipped.push(BatchSkip {
                    id,
                    reason: "failed to read SKILL.md".to_string(),
                });
                continue;
            }
        };

        let (name, description) = extract_frontmatter_meta(&content, &id);

        let content_clone = content.clone();

        let snapshot_path = snapshot_path(
            data_dir,
            &Package {
                id: id.clone(),
                name: String::new(),
                description: String::new(),
                package_type: PackageType::Skill,
                category: "imported".to_string(),
                tags: vec![],
                scope: PackageScope::User,
                compatibility: String::new(),
                version: "0.1.0".to_string(),
                content: String::new(),
                status: PackageStatus::Draft,
                published_at: None,
                upstream: None,
            },
        );
        if snapshot_path.exists() {
            skipped.push(BatchSkip {
                id,
                reason: "snapshot already exists".to_string(),
            });
            continue;
        }

        if let Err(e) = write_skill_snapshot(&snapshot_path, &content_clone) {
            skipped.push(BatchSkip {
                id,
                reason: format!("failed to write snapshot: {e}"),
            });
            continue;
        }

        let mut pkg = Package {
            id: id.clone(),
            name,
            description,
            package_type: PackageType::Skill,
            category: "imported".to_string(),
            tags: vec!["imported".to_string()],
            scope: PackageScope::User,
            compatibility: resolved.kind.clone(),
            version: "0.1.0".to_string(),
            content: content_clone,
            status: PackageStatus::Draft,
            published_at: None,
            upstream: Some(Upstream {
                source: resolved.source.clone(),
                kind: resolved.kind.clone(),
                commit: resolved.commit.clone(),
                path: Some(format!("skills/{id}")),
                imported_at: current_timestamp(),
            }),
        };

        match create_package(data_dir, &mut pkg).await {
            Ok(()) => {
                packages.push(pkg);
            }
            Err(CreatePackageError::DuplicateId { .. }) => {
                let _ = std::fs::remove_dir_all(&snapshot_path);
                skipped.push(BatchSkip {
                    id,
                    reason: "duplicate id".to_string(),
                });
            }
            Err(CreatePackageError::Validation(errors)) => {
                let _ = std::fs::remove_dir_all(&snapshot_path);
                skipped.push(BatchSkip {
                    id,
                    reason: format!("validation: {}", errors.join("; ")),
                });
            }
            Err(other) => {
                let _ = std::fs::remove_dir_all(&snapshot_path);
                skipped.push(BatchSkip {
                    id,
                    reason: format!("create error: {other}"),
                });
            }
        }
    }

    Ok(InstallResult {
        package: None,
        snapshot_path: None,
        packages,
        skipped,
    })
}

/// Extracts `name` and `description` from YAML frontmatter delimited by `---`.
/// Falls back to the directory id for name and empty string for description.
fn extract_frontmatter_meta(content: &str, fallback_id: &str) -> (String, String) {
    let body = content.strip_prefix("---\n").or_else(|| {
        if content.starts_with("---\r\n") {
            Some(&content[5..])
        } else {
            None
        }
    });
    let body = match body {
        Some(b) => b,
        None => return (fallback_id.replace(['-', '_'], " "), String::new()),
    };

    let end = body.find("\n---");
    let fm = match end {
        Some(pos) => &body[..pos],
        None => return (fallback_id.replace(['-', '_'], " "), String::new()),
    };

    let mut name = String::new();
    let mut description = String::new();
    for line in fm.lines() {
        if let Some(val) = line.strip_prefix("name:") {
            name = val.trim().trim_matches('"').trim_matches('\'').to_string();
        } else if let Some(val) = line.strip_prefix("description:") {
            description = val.trim().trim_matches('"').trim_matches('\'').to_string();
        }
    }

    let name = if name.is_empty() {
        fallback_id.replace(['-', '_'], " ")
    } else {
        name
    };

    (name, description)
}

/// Returns `Ok(())` when `package_dir` is a directory containing both
/// `skill.toml` and `content.md`.
fn check_package_dir(package_dir: &Path) -> Result<(), InstallError> {
    if !package_dir.is_dir() {
        return Err(InstallError::NotAPackage {
            path: package_dir.display().to_string(),
            reason: "resolved path is not a directory; the source must contain a directory with skill.toml and content.md".to_string(),
        });
    }
    if !package_dir.join("skill.toml").exists() {
        return Err(InstallError::NotAPackage {
            path: package_dir.display().to_string(),
            reason: "missing skill.toml; the source must point to a directory containing skill.toml and content.md. If the package is in a subdirectory of the repo, use a GitHub tree URL: https://github.com/owner/repo/tree/branch/path/to/package".to_string(),
        });
    }
    if !package_dir.join("content.md").exists() {
        return Err(InstallError::NotAPackage {
            path: package_dir.display().to_string(),
            reason: "missing content.md; the source must point to a directory containing skill.toml and content.md. If the package is in a subdirectory of the repo, use a GitHub tree URL: https://github.com/owner/repo/tree/branch/path/to/package"
                .to_string(),
        });
    }
    Ok(())
}

struct ResolvedSource {
    package_dir: PathBuf,
    source: String,
    kind: String,
    commit: Option<String>,
    path: Option<String>,
    temp_dir: Option<PathBuf>,
}

fn resolve_source(source: &str) -> Result<ResolvedSource, InstallError> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err(InstallError::UnsupportedSource(source.to_string()));
    }

    if is_git_source(trimmed) {
        resolve_git_source(trimmed)
    } else {
        let path = PathBuf::from(trimmed);
        Ok(ResolvedSource {
            package_dir: path.clone(),
            source: path.display().to_string(),
            kind: "local-dir".to_string(),
            commit: None,
            path: Some(path.display().to_string()),
            temp_dir: None,
        })
    }
}

fn is_git_source(source: &str) -> bool {
    source.starts_with("https://github.com/")
        || source.starts_with("http://github.com/")
        || source.starts_with("git@github.com:")
        || source.starts_with("file://")
        || source.ends_with(".git")
}

fn resolve_git_source(source: &str) -> Result<ResolvedSource, InstallError> {
    let parsed = parse_git_source(source)?;
    let temp_dir = std::env::temp_dir().join(format!(
        "skillmgr-install-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&temp_dir).map_err(InstallError::Snapshot)?;

    let output = Command::new("git")
        .arg("clone")
        .arg("--depth")
        .arg("1")
        .arg(&parsed.repo)
        .arg(&temp_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| InstallError::Internal(e.into()))?;
    if !output.status.success() {
        let _ = std::fs::remove_dir_all(&temp_dir);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(InstallError::CloneFailed {
            source: source.to_string(),
            reason: if stderr.is_empty() {
                "unknown error".to_string()
            } else {
                stderr
            },
        });
    }

    let commit = Command::new("git")
        .arg("-C")
        .arg(&temp_dir)
        .arg("rev-parse")
        .arg("HEAD")
        .output()
        .map_err(|e| InstallError::Internal(e.into()))?;
    let commit = if commit.status.success() {
        Some(String::from_utf8_lossy(&commit.stdout).trim().to_string())
    } else {
        None
    };

    let package_dir = temp_dir.join(&parsed.path);
    Ok(ResolvedSource {
        package_dir,
        source: source.to_string(),
        kind: parsed.kind,
        commit,
        path: Some(parsed.path.display().to_string()),
        temp_dir: Some(temp_dir),
    })
}

#[derive(Debug)]
struct ParsedGitSource {
    repo: String,
    path: PathBuf,
    kind: String,
}

fn parse_git_source(source: &str) -> Result<ParsedGitSource, InstallError> {
    if source.starts_with("https://github.com/") || source.starts_with("http://github.com/") {
        parse_github_url(source)
    } else if source.starts_with("git@github.com:") {
        Ok(ParsedGitSource {
            repo: source.to_string(),
            path: PathBuf::new(),
            kind: "github".to_string(),
        })
    } else if source.starts_with("file://") || source.ends_with(".git") {
        Ok(ParsedGitSource {
            repo: source.to_string(),
            path: PathBuf::new(),
            kind: "git".to_string(),
        })
    } else {
        Err(InstallError::UnsupportedSource(source.to_string()))
    }
}

fn parse_github_url(source: &str) -> Result<ParsedGitSource, InstallError> {
    let marker = "github.com/";
    let after_host = source
        .split_once(marker)
        .map(|(_, rest)| rest)
        .ok_or_else(|| InstallError::UnsupportedSource(source.to_string()))?;
    let mut parts = after_host.split('/').collect::<Vec<_>>();
    if parts.len() < 2 {
        return Err(InstallError::UnsupportedSource(source.to_string()));
    }
    let owner = parts.remove(0);
    let repo = parts.remove(0).trim_end_matches(".git");
    let repo_url = format!("https://github.com/{owner}/{repo}.git");

    let path = if parts.first() == Some(&"tree") && parts.len() >= 3 {
        PathBuf::from_iter(parts.iter().skip(2))
    } else {
        PathBuf::new()
    };

    Ok(ParsedGitSource {
        repo: repo_url,
        path,
        kind: "github".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_github_root_url() {
        let parsed = parse_github_url("https://github.com/owner/repo").unwrap();
        assert_eq!(parsed.repo, "https://github.com/owner/repo.git");
        assert!(parsed.path.as_os_str().is_empty());
        assert_eq!(parsed.kind, "github");
    }

    #[test]
    fn parse_github_tree_url() {
        let parsed =
            parse_github_url("https://github.com/owner/repo/tree/main/path/to/pkg").unwrap();
        assert_eq!(parsed.repo, "https://github.com/owner/repo.git");
        assert_eq!(parsed.path, PathBuf::from("path/to/pkg"));
    }

    #[test]
    fn parse_github_tree_url_bare_branch() {
        let parsed = parse_github_url("https://github.com/owner/repo/tree/dev").unwrap();
        assert_eq!(parsed.repo, "https://github.com/owner/repo.git");
        assert!(
            parsed.path.as_os_str().is_empty(),
            "tree with just a branch name has no subpath so path must be empty"
        );
    }

    #[test]
    fn parse_github_url_with_git_suffix() {
        let parsed = parse_github_url("https://github.com/owner/repo.git").unwrap();
        assert_eq!(parsed.repo, "https://github.com/owner/repo.git");
    }

    #[test]
    fn parse_github_url_malformed_rejected() {
        let err = parse_github_url("https://github.com/onlyowner").unwrap_err();
        assert!(
            matches!(err, InstallError::UnsupportedSource(_)),
            "malformed URL should be UnsupportedSource"
        );
    }

    #[test]
    fn is_git_source_classifies_github_urls() {
        assert!(is_git_source("https://github.com/obra/superpowers"));
        assert!(is_git_source("http://github.com/obra/superpowers"));
        assert!(is_git_source("git@github.com:obra/superpowers.git"));
        assert!(is_git_source("file:///tmp/repo"));
        assert!(is_git_source("https://example.com/repo.git"));
    }

    #[test]
    fn is_git_source_rejects_non_git_paths() {
        assert!(!is_git_source("/tmp/local-dir"));
        assert!(!is_git_source("https://gitlab.com/owner/repo"));
    }
}

fn snapshot_path(data_dir: &Path, pkg: &Package) -> PathBuf {
    data_dir.join(SNAPSHOT_DIR).join(&pkg.id).join(&pkg.version)
}

fn write_snapshot(destination: &Path, source: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    let _ = copy_file(source, destination, "skill.toml");
    let _ = copy_file(source, destination, "content.md");
    Ok(())
}

/// Writes `SKILL.md` content directly into a snapshot dir, used for
/// compatibility imports where the source only has `SKILL.md`.
fn write_skill_snapshot(destination: &Path, content: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    std::fs::write(destination.join("SKILL.md"), content)?;
    Ok(())
}

fn copy_file(source_dir: &Path, dest_dir: &Path, file_name: &str) -> std::io::Result<()> {
    let source = source_dir.join(file_name);
    let destination = dest_dir.join(file_name);
    std::fs::copy(source, destination).map(|_| ())
}
