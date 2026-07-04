//! Adoption of existing local `SKILL.md` files from configured export targets.
//!
//! Adoption imports unmanaged local skill files into the registry and records
//! ownership in the sync manifest so future syncs can update them safely.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{Package, PackageScope, PackageStatus, PackageType};
use crate::settings::{self, read_settings, Settings};
use crate::{create_package, db_path, CreatePackageError};

const EXPORTS_DIR: &str = "exports";
const MANIFEST_FILE: &str = "sync-manifest.json";
const SKILL_FILE: &str = "SKILL.md";

#[derive(Debug)]
pub enum AdoptError {
    Uninitialized,
    NoConfiguredTargets,
    Settings(settings::SettingsError),
    Io(std::io::Error),
    ManifestJson(serde_json::Error),
    Create(CreatePackageError),
    Internal(anyhow::Error),
}

impl std::fmt::Display for AdoptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AdoptError::Uninitialized => {
                write!(f, "registry is not initialized; run `skillmgr init` first")
            }
            AdoptError::NoConfiguredTargets => {
                write!(
                    f,
                    "no export targets configured; run `skillmgr settings set-target <codex|claude> <path>` first"
                )
            }
            AdoptError::Settings(e) => write!(f, "settings error: {e}"),
            AdoptError::Io(e) => write!(f, "i/o error: {e}"),
            AdoptError::ManifestJson(e) => write!(f, "sync manifest error: {e}"),
            AdoptError::Create(e) => write!(f, "{e}"),
            AdoptError::Internal(e) => write!(f, "internal error: {e}"),
        }
    }
}

impl std::error::Error for AdoptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AdoptError::Settings(e) => Some(e),
            AdoptError::Io(e) => Some(e),
            AdoptError::ManifestJson(e) => Some(e),
            AdoptError::Create(e) => Some(e),
            AdoptError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

impl From<settings::SettingsError> for AdoptError {
    fn from(e: settings::SettingsError) -> Self {
        AdoptError::Settings(e)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoptReport {
    pub adopted: Vec<AdoptedSkill>,
    pub skipped: Vec<AdoptSkipped>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoptedSkill {
    pub target: String,
    pub package_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoptSkipped {
    pub target: String,
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct ManifestEntry {
    target: String,
    target_root: String,
    package_id: String,
    version: String,
    relative_path: String,
    content_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Manifest {
    entries: Vec<ManifestEntry>,
}

impl Manifest {
    fn contains_path(&self, target: &str, target_root: &str, relative_path: &str) -> bool {
        self.entries.iter().any(|e| {
            e.target == target && e.target_root == target_root && e.relative_path == relative_path
        })
    }
}

/// Imports unmanaged `SKILL.md` files from configured export targets.
pub async fn adopt_skills(data_dir: &Path) -> Result<AdoptReport, AdoptError> {
    if !db_path(data_dir).exists() {
        return Err(AdoptError::Uninitialized);
    }

    let settings = read_settings(data_dir)?;
    let targets = configured_targets(&settings);
    if targets.is_empty() {
        return Err(AdoptError::NoConfiguredTargets);
    }

    let mut manifest = read_manifest(data_dir)?;
    let mut report = AdoptReport {
        adopted: Vec::new(),
        skipped: Vec::new(),
    };

    for (target_name, target_root) in targets {
        let root = Path::new(target_root);
        if !root.exists() {
            continue;
        }
        let entries = std::fs::read_dir(root).map_err(AdoptError::Io)?;
        for entry in entries {
            let entry = entry.map_err(AdoptError::Io)?;
            let package_dir = entry.path();
            if !package_dir.is_dir() {
                continue;
            }
            let skill_file = package_dir.join(SKILL_FILE);
            if !skill_file.exists() {
                continue;
            }
            let package_id = match package_dir.file_name().and_then(|n| n.to_str()) {
                Some(name) => name.to_string(),
                None => continue,
            };
            let relative_path = format!("{package_id}/{SKILL_FILE}");
            if manifest.contains_path(target_name, target_root, &relative_path) {
                report.skipped.push(AdoptSkipped {
                    target: target_name.to_string(),
                    path: skill_file.display().to_string(),
                    reason: "already managed".to_string(),
                });
                continue;
            }
            if crate::get_package(data_dir, &package_id)
                .await
                .map_err(AdoptError::Internal)?
                .is_some()
            {
                report.skipped.push(AdoptSkipped {
                    target: target_name.to_string(),
                    path: skill_file.display().to_string(),
                    reason: "package id already exists".to_string(),
                });
                continue;
            }

            let content = std::fs::read_to_string(&skill_file).map_err(AdoptError::Io)?;
            let mut pkg = Package {
                id: package_id.clone(),
                name: package_id.replace(['-', '_'], " "),
                description: format!("Adopted from {target_name}"),
                package_type: PackageType::Skill,
                category: "adopted".to_string(),
                tags: vec!["adopted".to_string()],
                scope: PackageScope::User,
                compatibility: target_name.to_string(),
                version: "0.1.0".to_string(),
                content,
                status: PackageStatus::Draft,
                published_at: None,
                upstream: None,
            };
            create_package(data_dir, &mut pkg)
                .await
                .map_err(AdoptError::Create)?;

            manifest.entries.push(ManifestEntry {
                target: target_name.to_string(),
                target_root: target_root.to_string(),
                package_id: pkg.id.clone(),
                version: pkg.version.clone(),
                relative_path,
                content_hash: hash_content(&pkg.content),
            });
            report.adopted.push(AdoptedSkill {
                target: target_name.to_string(),
                package_id: pkg.id,
                path: skill_file.display().to_string(),
            });
        }
    }

    write_manifest(data_dir, &manifest)?;
    Ok(report)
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

fn manifest_path(data_dir: &Path) -> PathBuf {
    data_dir.join(EXPORTS_DIR).join(MANIFEST_FILE)
}

fn read_manifest(data_dir: &Path) -> Result<Manifest, AdoptError> {
    let path = manifest_path(data_dir);
    if !path.exists() {
        return Ok(Manifest::default());
    }
    let contents = std::fs::read_to_string(path).map_err(AdoptError::Io)?;
    serde_json::from_str(&contents).map_err(AdoptError::ManifestJson)
}

fn write_manifest(data_dir: &Path, manifest: &Manifest) -> Result<(), AdoptError> {
    let path = manifest_path(data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(AdoptError::Io)?;
    }
    let json = serde_json::to_string_pretty(manifest).map_err(AdoptError::ManifestJson)?;
    std::fs::write(path, json).map_err(AdoptError::Io)
}

fn hash_content(content: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{write_settings, ExportTargets};
    use crate::{get_package, init};

    async fn init_with_codex(data_dir: &Path, codex: &Path) {
        init(data_dir).await.unwrap();
        write_settings(
            data_dir,
            &Settings {
                export_targets: ExportTargets {
                    codex: Some(codex.display().to_string()),
                    claude: None,
                },
            },
        )
        .unwrap();
    }

    #[tokio::test]
    async fn adopt_imports_unmanaged_skill_and_manifest_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let codex = tmp.path().join("codex");
        let skill_dir = codex.join("local-skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(skill_dir.join(SKILL_FILE), "# Local Skill").unwrap();
        init_with_codex(tmp.path(), &codex).await;

        let report = adopt_skills(tmp.path()).await.unwrap();

        assert_eq!(report.adopted.len(), 1);
        assert_eq!(report.adopted[0].package_id, "local-skill");
        assert!(report.skipped.is_empty());
        let pkg = get_package(tmp.path(), "local-skill")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pkg.name, "local skill");
        assert_eq!(pkg.category, "adopted");
        assert_eq!(pkg.status, PackageStatus::Draft);
        assert_eq!(pkg.content, "# Local Skill");

        let manifest = read_manifest(tmp.path()).unwrap();
        assert_eq!(manifest.entries.len(), 1);
        assert_eq!(manifest.entries[0].target, "codex");
        assert_eq!(manifest.entries[0].relative_path, "local-skill/SKILL.md");
    }

    #[tokio::test]
    async fn adopt_skips_existing_package_id() {
        let tmp = tempfile::tempdir().unwrap();
        let codex = tmp.path().join("codex");
        let skill_dir = codex.join("same-id");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(skill_dir.join(SKILL_FILE), "# Existing").unwrap();
        init_with_codex(tmp.path(), &codex).await;

        let mut existing = Package {
            id: "same-id".to_string(),
            name: "Existing".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "coding".to_string(),
            tags: vec!["existing".to_string()],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "# Registry".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        create_package(tmp.path(), &mut existing).await.unwrap();

        let report = adopt_skills(tmp.path()).await.unwrap();

        assert!(report.adopted.is_empty());
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].reason, "package id already exists");
        let pkg = get_package(tmp.path(), "same-id").await.unwrap().unwrap();
        assert_eq!(pkg.content, "# Registry");
    }

    #[tokio::test]
    async fn adopt_skips_already_managed_manifest_path() {
        let tmp = tempfile::tempdir().unwrap();
        let codex = tmp.path().join("codex");
        let skill_dir = codex.join("managed");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(skill_dir.join(SKILL_FILE), "# Managed").unwrap();
        init_with_codex(tmp.path(), &codex).await;
        write_manifest(
            tmp.path(),
            &Manifest {
                entries: vec![ManifestEntry {
                    target: "codex".to_string(),
                    target_root: codex.display().to_string(),
                    package_id: "managed".to_string(),
                    version: "1.0.0".to_string(),
                    relative_path: "managed/SKILL.md".to_string(),
                    content_hash: hash_content("# Managed"),
                }],
            },
        )
        .unwrap();

        let report = adopt_skills(tmp.path()).await.unwrap();

        assert!(report.adopted.is_empty());
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].reason, "already managed");
    }

    #[tokio::test]
    async fn adopt_requires_init_and_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let err = adopt_skills(tmp.path()).await.unwrap_err();
        assert!(matches!(err, AdoptError::Uninitialized));

        init(tmp.path()).await.unwrap();
        let err = adopt_skills(tmp.path()).await.unwrap_err();
        assert!(matches!(err, AdoptError::NoConfiguredTargets));
    }
}
