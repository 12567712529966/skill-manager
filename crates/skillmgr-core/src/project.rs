//! Project-level registry declaration.
//!
//! A project may declare pinned package versions and explicit overrides in
//! `.skillmgr/config.toml`. This module reads that declaration and reports how
//! it relates to the local registry without changing sync behavior.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{PackageScope, PackageStatus};

const PROJECT_DIR: &str = ".skillmgr";
const PROJECT_CONFIG: &str = "config.toml";

#[derive(Debug)]
pub enum ProjectConfigError {
    Io(std::io::Error),
    TomlDeserialize(String),
    Registry(anyhow::Error),
}

impl std::fmt::Display for ProjectConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectConfigError::Io(e) => write!(f, "i/o error: {e}"),
            ProjectConfigError::TomlDeserialize(msg) => {
                write!(f, "failed to deserialize project config: {msg}")
            }
            ProjectConfigError::Registry(e) => write!(f, "registry error: {e}"),
        }
    }
}

impl std::error::Error for ProjectConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProjectConfigError::Io(e) => Some(e),
            ProjectConfigError::Registry(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ProjectConfig {
    #[serde(default)]
    pub packages: Vec<ProjectPackagePin>,
    #[serde(default)]
    pub overrides: Vec<ProjectOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectPackagePin {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub scope: Option<PackageScope>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectOverride {
    pub id: String,
    pub replaces: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ProjectReport {
    pub project_root: String,
    pub config_path: String,
    pub exists: bool,
    pub packages: Vec<ProjectPackagePin>,
    pub overrides: Vec<ProjectOverride>,
    pub missing_pins: Vec<ProjectPackagePin>,
    pub unpublished_pins: Vec<ProjectPackagePin>,
    pub version_mismatches: Vec<ProjectVersionMismatch>,
    pub conflicts: Vec<ProjectConflict>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ProjectVersionMismatch {
    pub id: String,
    pub declared_version: String,
    pub registry_version: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ProjectConflict {
    pub id: String,
    pub reason: String,
}

pub fn project_config_path(project_root: &Path) -> PathBuf {
    project_root.join(PROJECT_DIR).join(PROJECT_CONFIG)
}

pub fn read_project_config(
    project_root: &Path,
) -> Result<Option<ProjectConfig>, ProjectConfigError> {
    let path = project_config_path(project_root);
    if !path.exists() {
        return Ok(None);
    }
    let contents = std::fs::read_to_string(&path).map_err(ProjectConfigError::Io)?;
    toml::from_str(&contents)
        .map(Some)
        .map_err(|e| ProjectConfigError::TomlDeserialize(e.to_string()))
}

pub async fn project_report(
    data_dir: &Path,
    project_root: &Path,
) -> Result<ProjectReport, ProjectConfigError> {
    let config_path = project_config_path(project_root);
    let config = read_project_config(project_root)?.unwrap_or_default();
    let packages = crate::list_packages(data_dir)
        .await
        .map_err(ProjectConfigError::Registry)?;

    let mut missing_pins = Vec::new();
    let mut unpublished_pins = Vec::new();
    let mut version_mismatches = Vec::new();

    for pin in &config.packages {
        let pkg = match packages.iter().find(|pkg| pkg.id == pin.id) {
            Some(pkg) => pkg,
            None => {
                missing_pins.push(pin.clone());
                continue;
            }
        };

        // If the pinned version exists in package_versions it is a valid
        // published snapshot, regardless of the current package version.
        let published_versions = crate::list_package_versions(data_dir, &pin.id)
            .await
            .map_err(ProjectConfigError::Registry)?;
        let pin_version_exists = published_versions.iter().any(|v| v.version == pin.version);

        if pin_version_exists {
            // Pin matches a published snapshot — no mismatch or unpublished flag.
            continue;
        }

        // Pin version not found in any published snapshot.
        if pkg.version != pin.version {
            version_mismatches.push(ProjectVersionMismatch {
                id: pin.id.clone(),
                declared_version: pin.version.clone(),
                registry_version: pkg.version.clone(),
            });
        }
        if pkg.status != PackageStatus::Published {
            unpublished_pins.push(pin.clone());
        }
    }

    let mut conflicts = Vec::new();
    for project_pkg in packages
        .iter()
        .filter(|pkg| matches!(pkg.scope, PackageScope::Project | PackageScope::Both))
    {
        let has_user_package = packages.iter().any(|candidate| {
            candidate.id == project_pkg.id
                && matches!(candidate.scope, PackageScope::User | PackageScope::Both)
        });
        let has_override = config
            .overrides
            .iter()
            .any(|override_rule| override_rule.id == project_pkg.id);

        if has_user_package && !has_override {
            conflicts.push(ProjectConflict {
                id: project_pkg.id.clone(),
                reason: "project package id also exists at user level without explicit override"
                    .to_string(),
            });
        }
    }

    Ok(ProjectReport {
        project_root: project_root.display().to_string(),
        config_path: config_path.display().to_string(),
        exists: config_path.exists(),
        packages: config.packages,
        overrides: config.overrides,
        missing_pins,
        unpublished_pins,
        version_mismatches,
        conflicts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{create_package, init, publish_package, Package, PackageType};
    use sqlx::{ConnectOptions, Connection};

    fn package(id: &str, version: &str, scope: PackageScope) -> Package {
        Package {
            id: id.to_string(),
            name: id.to_string(),
            description: String::new(),
            package_type: PackageType::Skill,
            category: "coding".to_string(),
            tags: Vec::new(),
            scope,
            compatibility: String::new(),
            version: version.to_string(),
            content: "# Skill".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        }
    }

    #[test]
    fn read_project_config_returns_none_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(read_project_config(tmp.path()).unwrap().is_none());
    }

    #[test]
    fn read_project_config_parses_pins_and_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(PROJECT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(PROJECT_CONFIG),
            r#"
[[packages]]
id = "code-review"
version = "1.2.3"
scope = "project"

[[overrides]]
id = "code-review"
replaces = "code-review"
"#,
        )
        .unwrap();

        let config = read_project_config(tmp.path()).unwrap().unwrap();
        assert_eq!(config.packages[0].id, "code-review");
        assert_eq!(config.packages[0].scope, Some(PackageScope::Project));
        assert_eq!(config.overrides[0].replaces, "code-review");
    }

    #[tokio::test]
    async fn project_report_flags_pin_problems() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        init(data.path()).await.unwrap();

        let mut draft = package("draft-pkg", "1.0.0", PackageScope::Project);
        create_package(data.path(), &mut draft).await.unwrap();
        let mut published = package("published-pkg", "2.0.0", PackageScope::Project);
        create_package(data.path(), &mut published).await.unwrap();
        publish_package(data.path(), "published-pkg").await.unwrap();

        // evolving: publish 1.0.0, then bump current row to 2.0.0 so the
        // current version no longer matches the published snapshot.
        let mut evolving = package("evolving", "1.0.0", PackageScope::User);
        create_package(data.path(), &mut evolving).await.unwrap();
        publish_package(data.path(), "evolving").await.unwrap();
        let db_path = crate::db_path(data.path());
        let mut conn = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&db_path)
            .connect()
            .await
            .unwrap();
        sqlx::query("UPDATE packages SET version = '2.0.0' WHERE id = 'evolving'")
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();

        let dir = project.path().join(PROJECT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(PROJECT_CONFIG),
            r#"
[[packages]]
id = "missing-pkg"
version = "1.0.0"

[[packages]]
id = "draft-pkg"
version = "1.0.0"

[[packages]]
id = "published-pkg"
version = "9.9.9"

[[packages]]
id = "evolving"
version = "1.0.0"
"#,
        )
        .unwrap();

        let report = project_report(data.path(), project.path()).await.unwrap();
        assert_eq!(report.missing_pins.len(), 1);
        assert_eq!(report.missing_pins[0].id, "missing-pkg");
        assert_eq!(report.unpublished_pins.len(), 1);
        assert_eq!(report.unpublished_pins[0].id, "draft-pkg");
        assert_eq!(report.version_mismatches.len(), 1);
        assert_eq!(report.version_mismatches[0].id, "published-pkg");
        // evolving pin 1.0.0 is valid because the published snapshot exists,
        // even though the current package is at 2.0.0.
    }

    #[tokio::test]
    async fn project_report_respects_explicit_override() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        init(data.path()).await.unwrap();
        let mut both = package("same-id", "1.0.0", PackageScope::Both);
        create_package(data.path(), &mut both).await.unwrap();

        let no_override = project_report(data.path(), project.path()).await.unwrap();
        assert_eq!(no_override.conflicts.len(), 1);

        let dir = project.path().join(PROJECT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(PROJECT_CONFIG),
            r#"
[[overrides]]
id = "same-id"
replaces = "same-id"
"#,
        )
        .unwrap();

        let with_override = project_report(data.path(), project.path()).await.unwrap();
        assert!(with_override.conflicts.is_empty());
    }

    #[tokio::test]
    async fn project_report_old_published_snapshot_pin_is_valid() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        crate::init(data.path()).await.unwrap();

        // Create and publish version 1.0.0 of a package.
        let mut pkg = package("evolving", "1.0.0", PackageScope::User);
        pkg.content = "# v1 content".to_string();
        crate::create_package(data.path(), &mut pkg).await.unwrap();
        crate::publish_package(data.path(), "evolving")
            .await
            .unwrap();

        // Simulate an upgrade: bump current package to 2.0.0 so the current row
        // no longer matches the 1.0.0 published snapshot.
        let db_path = crate::db_path(data.path());
        let mut conn = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&db_path)
            .connect()
            .await
            .unwrap();
        sqlx::query("UPDATE packages SET version = '2.0.0' WHERE id = 'evolving'")
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();

        // Project pins the old published version 1.0.0.
        let dir = project.path().join(PROJECT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(PROJECT_CONFIG),
            r#"
[[packages]]
id = "evolving"
version = "1.0.0"
"#,
        )
        .unwrap();

        let report = project_report(data.path(), project.path()).await.unwrap();
        assert!(
            report.missing_pins.is_empty(),
            "old published snapshot should not be missing"
        );
        assert!(
            report.unpublished_pins.is_empty(),
            "old published snapshot should not be unpublished"
        );
        assert!(
            report.version_mismatches.is_empty(),
            "old published snapshot should not be a version mismatch"
        );
        assert_eq!(report.packages.len(), 1);
    }
}
