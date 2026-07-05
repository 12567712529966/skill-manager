//! Shared registry core: platform data directory, initialization, and status.
//!
//! The CLI and the local HTTP server both go through this module so that
//! registry rules live in one place.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    SqlitePool,
};

mod adopt;
mod cloud_pull;
mod install;
mod model;
mod project;
mod settings;
mod sync;
mod validate;
pub use adopt::*;
pub use cloud_pull::*;
pub use install::*;
pub use model::*;
pub use project::*;
pub use settings::*;
pub use sync::*;
pub use validate::*;

/// Subdirectory name used under the platform application data directory.
const APP_DIR_NAME: &str = "skillmgr";
/// SQLite database file name within the data directory.
const DB_FILE_NAME: &str = "registry.sqlite";

/// Returns the platform-appropriate application data directory for skillmgr.
///
/// - macOS: `~/Library/Application Support/skillmgr`
/// - Linux: `~/.local/share/skillmgr`
/// - Windows: `%APPDATA%/skillmgr`
pub fn app_data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(APP_DIR_NAME))
}

/// Returns the path to `registry.sqlite` within a data directory.
pub fn db_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DB_FILE_NAME)
}

/// Status of the local registry, returned by both the CLI and the API.
#[derive(Debug, Serialize)]
pub struct Status {
    /// Whether `registry.sqlite` exists and is queryable.
    pub initialized: bool,
    /// Absolute path of the data directory.
    pub data_dir: String,
    /// Number of packages currently in the registry.
    pub package_count: i64,
    /// Whether `exports/sync-manifest.json` exists.
    pub sync_manifest_exists: bool,
    /// Number of entries in the sync manifest.
    pub managed_file_count: usize,
    /// Number of `<pkg>/SKILL.md` files under configured
    /// export targets that are not in the sync manifest.
    pub unmanaged_conflict_count: usize,
}

/// Creates the data directory and initializes `registry.sqlite` with migrations.
///
/// Idempotent: safe to run repeatedly.
pub async fn init(data_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("failed to create data directory {}", data_dir.display()))?;
    let pool = connect(data_dir).await?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("failed to run registry migrations")?;
    pool.close().await;
    Ok(())
}

/// Reports the current state of the local registry.
///
/// Returns `initialized: false` when the database has not been created yet.
/// Errors are propagated only when the database exists but cannot be queried.
pub async fn status(data_dir: &Path) -> Result<Status> {
    let db = db_path(data_dir);
    if !db.exists() {
        return Ok(Status {
            initialized: false,
            data_dir: data_dir.display().to_string(),
            package_count: 0,
            sync_manifest_exists: false,
            managed_file_count: 0,
            unmanaged_conflict_count: 0,
        });
    }
    let pool = connect(data_dir).await?;
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM packages")
        .fetch_one(&pool)
        .await
        .context("failed to query package count")?;
    pool.close().await;
    let sync_summary = sync::sync_status(data_dir);
    Ok(Status {
        initialized: true,
        data_dir: data_dir.display().to_string(),
        package_count: count,
        sync_manifest_exists: sync_summary.sync_manifest_exists,
        managed_file_count: sync_summary.managed_file_count,
        unmanaged_conflict_count: sync_summary.unmanaged_conflict_count,
    })
}

async fn connect(data_dir: &Path) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(db_path(data_dir))
        .create_if_missing(true);
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .context("failed to open registry database")
}

#[derive(sqlx::FromRow)]
struct PackageRow {
    id: String,
    name: String,
    description: String,
    package_type: String,
    category: String,
    tags: String,
    scope: String,
    compatibility: String,
    version: String,
    content: String,
    status: String,
    published_at: Option<String>,
    upstream: Option<String>,
}

#[derive(sqlx::FromRow)]
struct PackageVersionRow {
    package_id: String,
    version: String,
    package_json: String,
    published_at: String,
}

impl Package {
    fn from_row(row: PackageRow) -> Result<Package> {
        let package_type = row
            .package_type
            .parse::<PackageType>()
            .with_context(|| format!("invalid package_type '{}'", row.package_type))?;
        let scope = row
            .scope
            .parse::<PackageScope>()
            .with_context(|| format!("invalid scope '{}'", row.scope))?;
        let status = row
            .status
            .parse::<PackageStatus>()
            .with_context(|| format!("invalid status '{}'", row.status))?;
        let tags: Vec<String> =
            serde_json::from_str(&row.tags).context("failed to decode package tags")?;
        let upstream = row
            .upstream
            .map(|raw| serde_json::from_str(&raw).context("failed to decode upstream metadata"))
            .transpose()?;
        Ok(Package {
            id: row.id,
            name: row.name,
            description: row.description,
            package_type,
            category: row.category,
            tags,
            scope,
            compatibility: row.compatibility,
            version: row.version,
            content: row.content,
            status,
            published_at: row.published_at,
            upstream,
        })
    }
}

impl PackageVersion {
    fn from_row(row: PackageVersionRow) -> Result<PackageVersion> {
        let package = serde_json::from_str(&row.package_json)
            .context("failed to decode published package snapshot")?;
        Ok(PackageVersion {
            package_id: row.package_id,
            version: row.version,
            package,
            published_at: row.published_at,
        })
    }
}

/// Inserts a package into the local registry. Local-only; no external install.
///
/// Validates the package and rejects duplicates (creation is insert-only).
pub async fn create_package(data_dir: &Path, pkg: &mut Package) -> Result<(), CreatePackageError> {
    if let Err(errors) = validate_package(pkg) {
        return Err(CreatePackageError::Validation(errors));
    }
    if !db_path(data_dir).exists() {
        return Err(CreatePackageError::Uninitialized);
    }
    let pool = connect(data_dir)
        .await
        .map_err(CreatePackageError::Internal)?;

    // Check for duplicate id.
    let existing: Option<(String,)> = sqlx::query_as("SELECT id FROM packages WHERE id = ?")
        .bind(&pkg.id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| CreatePackageError::Internal(e.into()))?;
    if existing.is_some() {
        pool.close().await;
        return Err(CreatePackageError::DuplicateId { id: pkg.id.clone() });
    }

    // Packages always start as draft regardless of what the caller supplied.
    pkg.status = PackageStatus::Draft;
    pkg.published_at = None;

    let tags_json =
        serde_json::to_string(&pkg.tags).map_err(|e| CreatePackageError::Internal(e.into()))?;
    let upstream_json = pkg
        .upstream
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| CreatePackageError::Internal(e.into()))?;
    let created_at = current_timestamp();
    sqlx::query(
        r#"INSERT INTO packages
           (id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream, created_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'draft', NULL, ?, ?)"#,
    )
    .bind(&pkg.id)
    .bind(&pkg.name)
    .bind(&pkg.description)
    .bind(pkg.package_type.to_string())
    .bind(&pkg.category)
    .bind(&tags_json)
    .bind(pkg.scope.to_string())
    .bind(&pkg.compatibility)
    .bind(&pkg.version)
    .bind(&pkg.content)
    .bind(&upstream_json)
    .bind(&created_at)
    .execute(&pool)
    .await
    .map_err(|e| CreatePackageError::Internal(e.into()))?;
    pool.close().await;
    Ok(())
}

/// Returns a package by id, or `None` if it is not present or the registry is
/// not initialized.
pub async fn get_package(data_dir: &Path, id: &str) -> Result<Option<Package>> {
    if !db_path(data_dir).exists() {
        return Ok(None);
    }
    let pool = connect(data_dir).await?;
    let row: Option<PackageRow> = sqlx::query_as::<_, PackageRow>(
        r#"SELECT id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream
           FROM packages WHERE id = ?"#,
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?;
    pool.close().await;
    row.map(Package::from_row).transpose()
}

/// Lists all packages, ordered by name then id. Returns an empty list when the
/// registry is not initialized.
pub async fn list_packages(data_dir: &Path) -> Result<Vec<Package>> {
    if !db_path(data_dir).exists() {
        return Ok(Vec::new());
    }
    let pool = connect(data_dir).await?;
    let rows: Vec<PackageRow> = sqlx::query_as::<_, PackageRow>(
        r#"SELECT id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream
           FROM packages ORDER BY name, id"#,
    )
    .fetch_all(&pool)
    .await?;
    pool.close().await;
    rows.into_iter().map(Package::from_row).collect()
}

/// Lists immutable published snapshots for a package, newest insertion order
/// first by published timestamp.
pub async fn list_package_versions(data_dir: &Path, id: &str) -> Result<Vec<PackageVersion>> {
    if !db_path(data_dir).exists() {
        return Ok(Vec::new());
    }
    let pool = connect(data_dir).await?;
    let rows: Vec<PackageVersionRow> = sqlx::query_as::<_, PackageVersionRow>(
        r#"SELECT package_id, version, package_json, published_at
           FROM package_versions
           WHERE package_id = ?
           ORDER BY CAST(published_at AS INTEGER) DESC, version DESC"#,
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;
    pool.close().await;
    rows.into_iter().map(PackageVersion::from_row).collect()
}

/// Restores the current package read model from an immutable published
/// snapshot. The snapshot itself is not modified.
pub async fn rollback_package(
    data_dir: &Path,
    id: &str,
    version: &str,
) -> Result<Package, RollbackPackageError> {
    if !db_path(data_dir).exists() {
        return Err(RollbackPackageError::Uninitialized);
    }

    let pool = connect(data_dir)
        .await
        .map_err(RollbackPackageError::Internal)?;

    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM packages WHERE id = ?")
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| RollbackPackageError::Internal(e.into()))?;
    if exists.is_none() {
        pool.close().await;
        return Err(RollbackPackageError::NotFound { id: id.to_string() });
    }

    let row: Option<PackageVersionRow> = sqlx::query_as::<_, PackageVersionRow>(
        r#"SELECT package_id, version, package_json, published_at
           FROM package_versions
           WHERE package_id = ? AND version = ?"#,
    )
    .bind(id)
    .bind(version)
    .fetch_optional(&pool)
    .await
    .map_err(|e| RollbackPackageError::Internal(e.into()))?;

    let version_row = match row {
        Some(row) => row,
        None => {
            pool.close().await;
            return Err(RollbackPackageError::VersionNotFound {
                id: id.to_string(),
                version: version.to_string(),
            });
        }
    };

    let mut package = serde_json::from_str::<Package>(&version_row.package_json)
        .context("failed to decode published package snapshot")
        .map_err(RollbackPackageError::Internal)?;
    // Row-level columns are authoritative, not the embedded JSON.
    package.version = version_row.version;
    package.published_at = Some(version_row.published_at);
    package.status = PackageStatus::Published;

    let tags_json = serde_json::to_string(&package.tags)
        .map_err(|e| RollbackPackageError::Internal(e.into()))?;
    let upstream_json = package
        .upstream
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| RollbackPackageError::Internal(e.into()))?;

    sqlx::query(
        r#"UPDATE packages
           SET name = ?, description = ?, package_type = ?, category = ?, tags = ?,
               scope = ?, compatibility = ?, version = ?, content = ?, status = ?,
               published_at = ?, upstream = ?
           WHERE id = ?"#,
    )
    .bind(&package.name)
    .bind(&package.description)
    .bind(package.package_type.to_string())
    .bind(&package.category)
    .bind(&tags_json)
    .bind(package.scope.to_string())
    .bind(&package.compatibility)
    .bind(&package.version)
    .bind(&package.content)
    .bind(package.status.to_string())
    .bind(&package.published_at)
    .bind(&upstream_json)
    .bind(id)
    .execute(&pool)
    .await
    .map_err(|e| RollbackPackageError::Internal(e.into()))?;
    pool.close().await;

    Ok(package)
}

/// Searches published packages with a case-insensitive keyword match across
/// id, name, description, category, tags, compatibility, and content.
///
/// Draft packages are excluded. An uninitialized registry returns an empty
/// result set. Returns `SearchError::InvalidQuery` for empty/whitespace input.
///
/// Results are ordered:
/// 1. exact id match
/// 2. exact name match
/// 3. prefix match in id or name
/// 4. substring match anywhere
/// 5. tie-break by name, then id
pub async fn search_packages(data_dir: &Path, query: &str) -> Result<Vec<Package>, SearchError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(SearchError::InvalidQuery);
    }
    if !db_path(data_dir).exists() {
        return Ok(Vec::new());
    }
    let pool = connect(data_dir)
        .await
        .map_err(|e| SearchError::Internal(e))?;

    let escaped = escape_like(trimmed);
    let pattern = format!("%{}%", escaped);
    let prefix_pat = format!("{}%", escaped);
    let fts_query = fts_query(trimmed);

    let rows: Vec<PackageRow> = sqlx::query_as::<_, PackageRow>(
        r#"WITH fts_matches AS (
             SELECT rowid, rank
             FROM packages_fts
             WHERE packages_fts MATCH ?4
           )
           SELECT p.id, p.name, p.description, p.package_type, p.category, p.tags, p.scope, p.compatibility, p.version, p.content, p.status, p.published_at, p.upstream
           FROM packages p
           LEFT JOIN fts_matches f ON f.rowid = p.rowid
           WHERE p.status = 'published'
             AND (f.rowid IS NOT NULL
               OR LOWER(p.id) LIKE LOWER(?1) ESCAPE '\'
               OR LOWER(p.name) LIKE LOWER(?1) ESCAPE '\'
               OR LOWER(p.description) LIKE LOWER(?1) ESCAPE '\'
               OR LOWER(p.category) LIKE LOWER(?1) ESCAPE '\'
               OR LOWER(p.tags) LIKE LOWER(?1) ESCAPE '\'
               OR LOWER(p.compatibility) LIKE LOWER(?1) ESCAPE '\'
               OR LOWER(p.content) LIKE LOWER(?1) ESCAPE '\')
           ORDER BY
             CASE
               WHEN LOWER(p.id) = LOWER(?2) THEN 0
               WHEN LOWER(p.name) = LOWER(?2) THEN 1
               WHEN LOWER(p.id) LIKE LOWER(?3) ESCAPE '\' OR LOWER(p.name) LIKE LOWER(?3) ESCAPE '\' THEN 2
               WHEN f.rowid IS NOT NULL THEN 3
               ELSE 3
             END,
             f.rank,
             p.name, p.id"#,
    )
    .bind(&pattern)
    .bind(trimmed)
    .bind(&prefix_pat)
    .bind(&fts_query)
    .fetch_all(&pool)
    .await
    .map_err(|e| SearchError::Internal(e.into()))?;
    pool.close().await;
    rows.into_iter()
        .map(Package::from_row)
        .collect::<Result<Vec<_>>>()
        .map_err(SearchError::Internal)
}

/// Publishes a draft package by id, marking it immutable in place.
///
/// Only `type = "skill"` packages can be published in this slice.
/// Re-publishing an already-published package is idempotent: success is
/// returned without changing `published_at`.
pub async fn publish_package(
    data_dir: &Path,
    id: &str,
) -> Result<Option<Package>, PublishPackageError> {
    if !db_path(data_dir).exists() {
        return Err(PublishPackageError::Uninitialized);
    }
    let pool = connect(data_dir)
        .await
        .map_err(PublishPackageError::Internal)?;

    let row: Option<PackageRow> = sqlx::query_as::<_, PackageRow>(
        r#"SELECT id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream
           FROM packages WHERE id = ?"#,
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| PublishPackageError::Internal(e.into()))?;

    let pkg_row = match row {
        Some(r) => r,
        None => {
            pool.close().await;
            return Err(PublishPackageError::NotFound { id: id.to_string() });
        }
    };

    // Only skill packages can be published.
    if pkg_row.package_type != "skill" {
        pool.close().await;
        return Err(PublishPackageError::UnsupportedType {
            id: id.to_string(),
            package_type: pkg_row.package_type,
        });
    }

    // Already published: idempotent success.
    if pkg_row.status == "published" {
        pool.close().await;
        return Package::from_row(pkg_row)
            .map(Some)
            .map_err(PublishPackageError::Internal);
    }

    let published_at = current_timestamp();
    sqlx::query("UPDATE packages SET status = 'published', published_at = ? WHERE id = ?")
        .bind(&published_at)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| PublishPackageError::Internal(e.into()))?;
    pool.close().await;

    // Re-read the updated package.
    let pool2 = connect(data_dir)
        .await
        .map_err(PublishPackageError::Internal)?;
    let updated: PackageRow = sqlx::query_as::<_, PackageRow>(
        r#"SELECT id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream
           FROM packages WHERE id = ?"#,
    )
    .bind(id)
    .fetch_one(&pool2)
    .await
    .map_err(|e| PublishPackageError::Internal(e.into()))?;
    pool2.close().await;
    let package = Package::from_row(updated).map_err(PublishPackageError::Internal)?;
    insert_published_version(data_dir, &package).await?;
    Ok(Some(package))
}

async fn insert_published_version(
    data_dir: &Path,
    package: &Package,
) -> Result<(), PublishPackageError> {
    let published_at = package
        .published_at
        .clone()
        .unwrap_or_else(current_timestamp);
    let package_json =
        serde_json::to_string(package).map_err(|e| PublishPackageError::Internal(e.into()))?;
    let pool = connect(data_dir)
        .await
        .map_err(PublishPackageError::Internal)?;
    sqlx::query(
        r#"INSERT OR IGNORE INTO package_versions
           (package_id, version, package_json, published_at)
           VALUES (?, ?, ?, ?)"#,
    )
    .bind(&package.id)
    .bind(&package.version)
    .bind(&package_json)
    .bind(&published_at)
    .execute(&pool)
    .await
    .map_err(|e| PublishPackageError::Internal(e.into()))?;
    pool.close().await;
    Ok(())
}

/// Marks a published package back as draft, preserving `package_versions`
/// snapshots for rollback and project pin integrity.
///
/// Only published skill packages can be marked draft. The `package_versions`
/// rows are left intact; only the current `packages` row `status` is set to
/// `draft` and `published_at` is cleared.
pub async fn mark_draft_package(
    data_dir: &Path,
    id: &str,
) -> Result<Option<Package>, MarkDraftError> {
    if !db_path(data_dir).exists() {
        return Err(MarkDraftError::Uninitialized);
    }
    let pool = connect(data_dir).await.map_err(MarkDraftError::Internal)?;

    let row: Option<PackageRow> = sqlx::query_as::<_, PackageRow>(
        r#"SELECT id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream
           FROM packages WHERE id = ?"#,
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| MarkDraftError::Internal(e.into()))?;

    let pkg_row = match row {
        Some(r) => r,
        None => {
            pool.close().await;
            return Err(MarkDraftError::NotFound { id: id.to_string() });
        }
    };

    if pkg_row.status != "published" {
        pool.close().await;
        return Err(MarkDraftError::NotPublished {
            id: id.to_string(),
            status: pkg_row.status,
        });
    }

    sqlx::query("UPDATE packages SET status = 'draft', published_at = NULL WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| MarkDraftError::Internal(e.into()))?;
    pool.close().await;

    let pool2 = connect(data_dir).await.map_err(MarkDraftError::Internal)?;
    let updated: PackageRow = sqlx::query_as::<_, PackageRow>(
        r#"SELECT id, name, description, package_type, category, tags, scope, compatibility, version, content, status, published_at, upstream
           FROM packages WHERE id = ?"#,
    )
    .bind(id)
    .fetch_one(&pool2)
    .await
    .map_err(|e| MarkDraftError::Internal(e.into()))?;
    pool2.close().await;
    Package::from_row(updated)
        .map(Some)
        .map_err(MarkDraftError::Internal)
}

/// Errors returned by `mark_draft_package`.
#[derive(Debug)]
pub enum MarkDraftError {
    Uninitialized,
    NotFound { id: String },
    NotPublished { id: String, status: String },
    Internal(anyhow::Error),
}

impl std::fmt::Display for MarkDraftError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MarkDraftError::Uninitialized => {
                write!(f, "registry is not initialized; run `skillmgr init` first")
            }
            MarkDraftError::NotFound { id } => write!(f, "package '{id}' not found"),
            MarkDraftError::NotPublished { id, status } => write!(
                f, "package '{id}' has status '{status}', not 'published'; only published packages can be marked draft"
            ),
            MarkDraftError::Internal(e) => write!(f, "internal error: {e}"),
        }
    }
}

impl std::error::Error for MarkDraftError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MarkDraftError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

/// Escapes SQLite LIKE wildcard characters so they are treated as literals.
/// Escapes backslash first, then `%` and `_`.
fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '%' => out.push_str("\\%"),
            '_' => out.push_str("\\_"),
            other => out.push(other),
        }
    }
    out
}

fn fts_query(s: &str) -> String {
    s.split_whitespace()
        .map(|token| format!("\"{}\"", token.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn current_timestamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn init_creates_database_and_reports_empty() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        assert!(db_path(tmp.path()).exists());

        let status = status(tmp.path()).await.unwrap();
        assert!(status.initialized);
        assert_eq!(status.package_count, 0);
        assert!(!status.sync_manifest_exists);
        assert_eq!(status.managed_file_count, 0);
        assert_eq!(status.unmanaged_conflict_count, 0);
    }

    #[tokio::test]
    async fn status_reports_uninitialized_before_init() {
        let tmp = tempfile::tempdir().unwrap();
        let status = status(tmp.path()).await.unwrap();
        assert!(!status.initialized);
        assert_eq!(status.package_count, 0);
        assert!(!status.sync_manifest_exists);
        assert_eq!(status.managed_file_count, 0);
        assert_eq!(status.unmanaged_conflict_count, 0);
    }

    #[tokio::test]
    async fn init_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        init(tmp.path()).await.unwrap();

        let status = status(tmp.path()).await.unwrap();
        assert!(status.initialized);
        assert_eq!(status.package_count, 0);
        assert!(!status.sync_manifest_exists);
        assert_eq!(status.managed_file_count, 0);
    }

    #[tokio::test]
    async fn status_reports_sync_manifest_when_present() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let exports = tmp.path().join("exports");
        std::fs::create_dir_all(&exports).unwrap();
        let manifest = serde_json::json!({
            "entries": [
                {"target":"codex","target_root":"/t/codex","package_id":"a","version":"1.0.0","relative_path":"a/SKILL.md","content_hash":"abc"},
                {"target":"claude","target_root":"/t/claude","package_id":"b","version":"1.0.0","relative_path":"b/SKILL.md","content_hash":"def"}
            ]
        });
        std::fs::write(exports.join("sync-manifest.json"), manifest.to_string()).unwrap();

        let st = status(tmp.path()).await.unwrap();
        assert!(st.initialized);
        assert!(st.sync_manifest_exists);
        assert_eq!(st.managed_file_count, 2);
        assert_eq!(st.unmanaged_conflict_count, 0);
    }

    #[tokio::test]
    async fn status_flags_unmanaged_target_skill_files() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        // Configure a codex export target.
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();
        crate::write_settings(
            tmp.path(),
            &crate::Settings {
                export_targets: crate::ExportTargets {
                    codex: Some(codex_dir.display().to_string()),
                    claude: None,
                },
            },
        )
        .unwrap();

        // Create an unmanaged SKILL.md under the target (no manifest at all).
        let pkg_dir = codex_dir.join("orphan-skill");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("SKILL.md"), "# orphan").unwrap();

        let st = status(tmp.path()).await.unwrap();
        assert!(st.initialized);
        assert!(!st.sync_manifest_exists);
        assert_eq!(st.managed_file_count, 0);
        assert_eq!(st.unmanaged_conflict_count, 1);
    }

    #[tokio::test]
    async fn status_no_settings_returns_zero_conflicts() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        // No settings written → no targets to scan.

        let st = status(tmp.path()).await.unwrap();
        assert!(st.initialized);
        assert!(!st.sync_manifest_exists);
        assert_eq!(st.managed_file_count, 0);
        assert_eq!(st.unmanaged_conflict_count, 0);
    }

    #[test]
    fn app_data_dir_is_named_skillmgr() {
        if let Some(dir) = app_data_dir() {
            assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some(APP_DIR_NAME));
        }
    }

    fn sample_package(id: &str) -> Package {
        Package {
            id: id.to_string(),
            name: format!("{id} name"),
            description: format!("{id} description"),
            package_type: PackageType::McpServer,
            category: "coding".to_string(),
            tags: vec!["t1".to_string(), "t2".to_string()],
            scope: PackageScope::Project,
            compatibility: ">=0.1".to_string(),
            version: "0.2.0".to_string(),
            content: format!("# {id} content"),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        }
    }

    #[tokio::test]
    async fn create_get_list_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut sample_package("a"))
            .await
            .unwrap();
        create_package(tmp.path(), &mut sample_package("b"))
            .await
            .unwrap();

        let got = get_package(tmp.path(), "a").await.unwrap().unwrap();
        assert_eq!(got.id, "a");
        assert_eq!(got.package_type, PackageType::McpServer);
        assert_eq!(got.scope, PackageScope::Project);
        assert_eq!(got.tags, vec!["t1".to_string(), "t2".to_string()]);
        assert_eq!(got.compatibility, ">=0.1");
        assert_eq!(got.content, "# a content");

        assert!(get_package(tmp.path(), "missing").await.unwrap().is_none());

        let list = list_packages(tmp.path()).await.unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "a");
        assert_eq!(list[1].id, "b");
    }

    #[tokio::test]
    async fn tags_compatibility_content_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = Package {
            id: "x".to_string(),
            name: "x".to_string(),
            description: String::new(),
            package_type: PackageType::Skill,
            category: "cat".to_string(),
            tags: Vec::new(),
            scope: PackageScope::Both,
            compatibility: String::new(),
            version: "1.0.0".to_string(),
            content: "multi\nline\ncontent".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        create_package(tmp.path(), &mut pkg).await.unwrap();

        let got = get_package(tmp.path(), "x").await.unwrap().unwrap();
        assert_eq!(got.tags, Vec::<String>::new());
        assert_eq!(got.compatibility, "");
        assert_eq!(got.content, "multi\nline\ncontent");
        assert_eq!(got.scope, PackageScope::Both);
        assert_eq!(got.package_type, PackageType::Skill);
    }

    #[tokio::test]
    async fn reads_before_init_are_empty() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(list_packages(tmp.path()).await.unwrap().is_empty());
        assert!(get_package(tmp.path(), "any").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn create_package_rejects_duplicate_id() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut sample_package("dup"))
            .await
            .unwrap();

        let err = create_package(tmp.path(), &mut sample_package("dup"))
            .await
            .unwrap_err();
        assert!(matches!(err, CreatePackageError::DuplicateId { .. }));
    }

    #[tokio::test]
    async fn create_package_rejects_uninitialized_registry() {
        let tmp = tempfile::tempdir().unwrap();
        // No init call — registry is not initialized.

        let err = create_package(tmp.path(), &mut sample_package("pkg"))
            .await
            .unwrap_err();
        assert!(matches!(err, CreatePackageError::Uninitialized));
    }

    #[tokio::test]
    async fn create_package_rejects_validation_errors() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = Package {
            id: "  ".to_string(), // empty id after trim
            name: "name".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "cat".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "0.1.0".to_string(),
            content: "content".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = create_package(tmp.path(), &mut pkg).await.unwrap_err();
        assert!(matches!(err, CreatePackageError::Validation(_)));
    }

    fn skill_package(id: &str) -> Package {
        Package {
            id: id.to_string(),
            name: format!("{id} skill"),
            description: format!("{id} desc"),
            package_type: PackageType::Skill,
            category: "coding".to_string(),
            tags: vec!["t1".to_string()],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: format!("# {id}"),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        }
    }

    #[tokio::test]
    async fn default_draft_status_on_create() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut skill_package("draft-test"))
            .await
            .unwrap();

        let pkg = get_package(tmp.path(), "draft-test")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pkg.status, PackageStatus::Draft);
        assert!(pkg.published_at.is_none());
    }

    #[tokio::test]
    async fn publish_draft_skill() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut skill_package("pub-me"))
            .await
            .unwrap();

        let published = publish_package(tmp.path(), "pub-me")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(published.status, PackageStatus::Published);
        assert!(published.published_at.is_some());
        assert_eq!(published.version, "1.0.0");
    }

    #[tokio::test]
    async fn publish_creates_immutable_version_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = skill_package("versioned");
        pkg.content = "# Original".to_string();
        create_package(tmp.path(), &mut pkg).await.unwrap();

        publish_package(tmp.path(), "versioned").await.unwrap();
        publish_package(tmp.path(), "versioned").await.unwrap();

        let versions = list_package_versions(tmp.path(), "versioned")
            .await
            .unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].package_id, "versioned");
        assert_eq!(versions[0].version, "1.0.0");
        assert_eq!(versions[0].package.content, "# Original");
        assert_eq!(versions[0].package.status, PackageStatus::Published);
    }

    #[tokio::test]
    async fn rollback_restores_published_version_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut current = skill_package("rollback-me");
        current.version = "2.0.0".to_string();
        current.content = "# Current".to_string();
        create_package(tmp.path(), &mut current).await.unwrap();
        publish_package(tmp.path(), "rollback-me").await.unwrap();

        // Deliberately make package_json internals inconsistent with row columns.
        let mut bad_json_pkg = skill_package("rollback-me");
        bad_json_pkg.version = "WRONG-VERSION".to_string();
        bad_json_pkg.published_at = Some("99999".to_string());
        bad_json_pkg.status = PackageStatus::Draft;
        bad_json_pkg.content = "# Old".to_string();
        let old_json = serde_json::to_string(&bad_json_pkg).unwrap();
        let pool = connect(tmp.path()).await.unwrap();
        sqlx::query(
            r#"INSERT INTO package_versions
               (package_id, version, package_json, published_at)
               VALUES (?, ?, ?, ?)"#,
        )
        .bind("rollback-me")
        .bind("1.0.0")
        .bind(old_json)
        .bind("1")
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        let rolled_back = rollback_package(tmp.path(), "rollback-me", "1.0.0")
            .await
            .unwrap();
        // Row-level columns are authoritative, not the JSON internals.
        assert_eq!(rolled_back.version, "1.0.0");
        assert_eq!(rolled_back.published_at, Some("1".to_string()));
        assert_eq!(rolled_back.status, PackageStatus::Published);
        assert_eq!(rolled_back.content, "# Old");

        let current = get_package(tmp.path(), "rollback-me")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(current.version, "1.0.0");
        assert_eq!(current.published_at, Some("1".to_string()));
        assert_eq!(current.status, PackageStatus::Published);
        assert_eq!(current.content, "# Old");

        let versions = list_package_versions(tmp.path(), "rollback-me")
            .await
            .unwrap();
        assert_eq!(versions.len(), 2);
    }

    #[tokio::test]
    async fn rollback_uses_row_columns_not_json_when_inconsistent() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut current = skill_package("incon-snap");
        current.version = "2.0.0".to_string();
        current.content = "# Current".to_string();
        create_package(tmp.path(), &mut current).await.unwrap();
        publish_package(tmp.path(), "incon-snap").await.unwrap();

        // Build a package JSON where version and published_at are deliberately wrong.
        let mut bad_json_pkg = skill_package("incon-snap");
        bad_json_pkg.version = "WRONG-VERSION".to_string();
        bad_json_pkg.published_at = Some("99999".to_string());
        bad_json_pkg.status = PackageStatus::Draft;
        bad_json_pkg.content = "# Old content".to_string();
        let bad_json = serde_json::to_string(&bad_json_pkg).unwrap();

        // Insert with row-level columns as the truth.
        let pool = connect(tmp.path()).await.unwrap();
        sqlx::query(
            r#"INSERT INTO package_versions
               (package_id, version, package_json, published_at)
               VALUES (?, ?, ?, ?)"#,
        )
        .bind("incon-snap")
        .bind("1.0.0")
        .bind(&bad_json)
        .bind("42")
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        let rolled_back = rollback_package(tmp.path(), "incon-snap", "1.0.0")
            .await
            .unwrap();

        // Row-level columns win over the JSON internals.
        assert_eq!(rolled_back.version, "1.0.0");
        assert_eq!(rolled_back.published_at, Some("42".to_string()));
        assert_eq!(rolled_back.status, PackageStatus::Published);
        // Content still comes from JSON (that part is not duplicated in columns).
        assert_eq!(rolled_back.content, "# Old content");

        // Verify persistence.
        let persisted = get_package(tmp.path(), "incon-snap")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(persisted.version, "1.0.0");
        assert_eq!(persisted.published_at, Some("42".to_string()));
        assert_eq!(persisted.status, PackageStatus::Published);
    }

    #[tokio::test]
    async fn publish_idempotent_preserves_published_at() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut skill_package("idem"))
            .await
            .unwrap();

        let first = publish_package(tmp.path(), "idem").await.unwrap().unwrap();
        let first_at = first.published_at.clone().unwrap();

        // Second publish is idempotent: same published_at.
        let second = publish_package(tmp.path(), "idem").await.unwrap().unwrap();
        assert_eq!(second.status, PackageStatus::Published);
        assert_eq!(second.published_at.unwrap(), first_at);
    }

    #[tokio::test]
    async fn publish_missing_package() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let err = publish_package(tmp.path(), "missing").await.unwrap_err();
        assert!(matches!(err, PublishPackageError::NotFound { .. }));
    }

    #[tokio::test]
    async fn publish_uninitialized_registry() {
        let tmp = tempfile::tempdir().unwrap();

        let err = publish_package(tmp.path(), "any").await.unwrap_err();
        assert!(matches!(err, PublishPackageError::Uninitialized));
    }

    #[tokio::test]
    async fn publish_unsupported_package_type() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut sample_package("mcp"))
            .await
            .unwrap();

        let err = publish_package(tmp.path(), "mcp").await.unwrap_err();
        assert!(matches!(err, PublishPackageError::UnsupportedType { .. }));
    }

    #[tokio::test]
    async fn lifecycle_fields_persisted_in_get_and_list() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        create_package(tmp.path(), &mut skill_package("life"))
            .await
            .unwrap();

        let pkg = get_package(tmp.path(), "life").await.unwrap().unwrap();
        assert_eq!(pkg.status, PackageStatus::Draft);
        assert!(pkg.published_at.is_none());

        publish_package(tmp.path(), "life").await.unwrap();

        let pkg = get_package(tmp.path(), "life").await.unwrap().unwrap();
        assert_eq!(pkg.status, PackageStatus::Published);
        assert!(pkg.published_at.is_some());

        let list = list_packages(tmp.path()).await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, PackageStatus::Published);
    }

    // --- Mark draft tests ---

    #[tokio::test]
    async fn mark_draft_published_skill_sets_draft_status() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = skill_package("mark-me");
        create_package(tmp.path(), &mut pkg).await.unwrap();
        publish_package(tmp.path(), "mark-me").await.unwrap();

        let result = mark_draft_package(tmp.path(), "mark-me")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.status, PackageStatus::Draft);
        assert!(result.published_at.is_none());

        let persisted = get_package(tmp.path(), "mark-me").await.unwrap().unwrap();
        assert_eq!(persisted.status, PackageStatus::Draft);
        assert!(persisted.published_at.is_none());
    }

    #[tokio::test]
    async fn mark_draft_preserves_package_versions_for_rollback() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = skill_package("keep-snap");
        pkg.version = "1.0.0".to_string();
        pkg.content = "# v1".to_string();
        create_package(tmp.path(), &mut pkg).await.unwrap();
        publish_package(tmp.path(), "keep-snap").await.unwrap();

        mark_draft_package(tmp.path(), "keep-snap").await.unwrap();

        let versions = list_package_versions(tmp.path(), "keep-snap")
            .await
            .unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].version, "1.0.0");

        // Rollback to the old published snapshot should still work.
        let rolled = rollback_package(tmp.path(), "keep-snap", "1.0.0")
            .await
            .unwrap();
        assert_eq!(rolled.status, PackageStatus::Published);
        assert_eq!(rolled.version, "1.0.0");
        assert_eq!(rolled.content, "# v1");
    }

    #[tokio::test]
    async fn mark_draft_non_published_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = skill_package("draft-only");
        create_package(tmp.path(), &mut pkg).await.unwrap();

        let err = mark_draft_package(tmp.path(), "draft-only")
            .await
            .unwrap_err();
        assert!(matches!(err, MarkDraftError::NotPublished { .. }));
    }

    #[tokio::test]
    async fn mark_draft_missing_package_returns_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let err = mark_draft_package(tmp.path(), "missing").await.unwrap_err();
        assert!(matches!(err, MarkDraftError::NotFound { .. }));
    }

    // --- Search tests ---

    #[tokio::test]
    async fn search_empty_query_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let err = search_packages(tmp.path(), "").await.unwrap_err();
        assert!(matches!(err, SearchError::InvalidQuery));
        let err = search_packages(tmp.path(), "   ").await.unwrap_err();
        assert!(matches!(err, SearchError::InvalidQuery));
    }

    #[tokio::test]
    async fn search_uninitialized_returns_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let results = search_packages(tmp.path(), "any").await.unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn search_excludes_draft() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        create_package(tmp.path(), &mut skill_package("draft-only"))
            .await
            .unwrap();
        let results = search_packages(tmp.path(), "draft-only").await.unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn search_includes_published() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        create_package(tmp.path(), &mut skill_package("pub-one"))
            .await
            .unwrap();
        publish_package(tmp.path(), "pub-one").await.unwrap();
        let results = search_packages(tmp.path(), "pub-one").await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "pub-one");
    }

    #[tokio::test]
    async fn search_index_populated_by_package_triggers() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let mut pkg = skill_package("fts-one");
        pkg.content = "needleword appears only in indexed content".to_string();
        create_package(tmp.path(), &mut pkg).await.unwrap();

        let pool = connect(tmp.path()).await.unwrap();
        let (count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM packages_fts WHERE packages_fts MATCH ?")
                .bind("\"needleword\"")
                .fetch_one(&pool)
                .await
                .unwrap();
        pool.close().await;

        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn search_case_insensitive() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut pkg = skill_package("case-test");
        pkg.name = "Case Test Name".to_string();
        pkg.description = "Case Description".to_string();
        pkg.content = "# Case Content".to_string();
        pkg.tags = vec!["casetag".to_string()];
        pkg.category = "coding".to_string();
        pkg.compatibility = "CaseCompat".to_string();
        create_package(tmp.path(), &mut pkg).await.unwrap();
        publish_package(tmp.path(), "case-test").await.unwrap();

        // Match by various-case queries against mixed-case stored fields.
        assert_eq!(search_packages(tmp.path(), "case").await.unwrap().len(), 1);
        assert_eq!(search_packages(tmp.path(), "CASE").await.unwrap().len(), 1);
        // Match by id (case-insensitive).
        assert_eq!(
            search_packages(tmp.path(), "CASE-TEST")
                .await
                .unwrap()
                .len(),
            1
        );
        // Match by name substring.
        assert_eq!(
            search_packages(tmp.path(), "TEST name")
                .await
                .unwrap()
                .len(),
            1
        );
        // Match by description.
        assert_eq!(
            search_packages(tmp.path(), "description")
                .await
                .unwrap()
                .len(),
            1
        );
        // Match by content.
        assert_eq!(
            search_packages(tmp.path(), "content").await.unwrap().len(),
            1
        );
        // Match by tag (case-insensitive).
        assert_eq!(
            search_packages(tmp.path(), "CASETAG").await.unwrap().len(),
            1
        );
        // Match by compatibility.
        assert_eq!(
            search_packages(tmp.path(), "casecompat")
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn search_deterministic_ranking() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        // Create packages with various match types for "rust".
        let mut exact_id = skill_package("rust");
        exact_id.name = "zzz".to_string();
        create_package(tmp.path(), &mut exact_id).await.unwrap();
        publish_package(tmp.path(), "rust").await.unwrap();

        let mut exact_name = skill_package("zzz-name");
        exact_name.name = "rust".to_string();
        create_package(tmp.path(), &mut exact_name).await.unwrap();
        publish_package(tmp.path(), "zzz-name").await.unwrap();

        let mut prefix_id = skill_package("rust-tools");
        prefix_id.name = "yyy".to_string();
        create_package(tmp.path(), &mut prefix_id).await.unwrap();
        publish_package(tmp.path(), "rust-tools").await.unwrap();

        let mut content_match = skill_package("zzz-content");
        content_match.name = "yyy".to_string();
        content_match.content = "use rust for everything".to_string();
        create_package(tmp.path(), &mut content_match)
            .await
            .unwrap();
        publish_package(tmp.path(), "zzz-content").await.unwrap();

        let results = search_packages(tmp.path(), "rust").await.unwrap();
        assert_eq!(results.len(), 4);
        // 1. exact id match
        assert_eq!(results[0].id, "rust");
        // 2. exact name match
        assert_eq!(results[1].id, "zzz-name");
        // 3. prefix id match
        assert_eq!(results[2].id, "rust-tools");
        // 4. substring content match
        assert_eq!(results[3].id, "zzz-content");
    }

    #[tokio::test]
    async fn search_tie_break_by_name_then_id() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        let mut b = skill_package("b-pkg");
        b.name = "alpha".to_string();
        create_package(tmp.path(), &mut b).await.unwrap();
        publish_package(tmp.path(), "b-pkg").await.unwrap();

        let mut a = skill_package("a-pkg");
        a.name = "alpha".to_string();
        create_package(tmp.path(), &mut a).await.unwrap();
        publish_package(tmp.path(), "a-pkg").await.unwrap();

        let mut c = skill_package("c-pkg");
        c.name = "beta".to_string();
        create_package(tmp.path(), &mut c).await.unwrap();
        publish_package(tmp.path(), "c-pkg").await.unwrap();

        let results = search_packages(tmp.path(), "pkg").await.unwrap();
        assert_eq!(results.len(), 3);
        // Same name "alpha" → tie-break by id
        assert_eq!(results[0].id, "a-pkg");
        assert_eq!(results[1].id, "b-pkg");
        // "beta" after both "alpha"
        assert_eq!(results[2].id, "c-pkg");
    }

    #[tokio::test]
    async fn search_like_wildcards_escaped() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        // Package with no special chars.
        let mut ordinary = skill_package("ordinary");
        ordinary.name = "ordinary coverage tool".to_string();
        ordinary.content = "# ordinary".to_string();
        create_package(tmp.path(), &mut ordinary).await.unwrap();
        publish_package(tmp.path(), "ordinary").await.unwrap();

        // Package with literal % and _ in name and content.
        let mut special = skill_package("special-chars");
        special.name = "100%_coverage".to_string();
        special.content = "# 100% coverage test".to_string();
        create_package(tmp.path(), &mut special).await.unwrap();
        publish_package(tmp.path(), "special-chars").await.unwrap();

        // Query "%" should not match the ordinary package.
        let results = search_packages(tmp.path(), "%").await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "special-chars");

        // Query "_" should not match the ordinary package.
        let results = search_packages(tmp.path(), "_").await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "special-chars");

        // Query "coverage" should match both.
        let results = search_packages(tmp.path(), "coverage").await.unwrap();
        assert_eq!(results.len(), 2);
    }

    fn write_skill_source(root: &Path, id: &str) -> std::path::PathBuf {
        let source = root.join(format!("{id}-source"));
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(
            source.join("skill.toml"),
            format!(
                r#"id = "{id}"
name = "{id} skill"
type = "skill"
category = "coding"
scope = "user"
version = "1.0.0"
tags = ["install"]
"#
            ),
        )
        .unwrap();
        std::fs::write(
            source.join("content.md"),
            format!("# {id}\nInstalled content."),
        )
        .unwrap();
        source
    }

    #[tokio::test]
    async fn install_local_source_creates_snapshot_and_upstream() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let source = write_skill_source(tmp.path(), "install-me");

        let result = install_package(tmp.path(), &source.display().to_string())
            .await
            .unwrap();

        assert_eq!(result.package.as_ref().unwrap().id, "install-me");
        assert_eq!(
            result.package.as_ref().unwrap().status,
            PackageStatus::Draft
        );
        assert!(result
            .snapshot_path
            .as_ref()
            .unwrap()
            .ends_with("packages/install-me/1.0.0"));
        assert!(!tmp
            .path()
            .join("packages/install-me/1.0.0/SKILL.md")
            .exists());
        assert!(tmp
            .path()
            .join("packages/install-me/1.0.0/skill.toml")
            .exists());
        assert!(tmp
            .path()
            .join("packages/install-me/1.0.0/content.md")
            .exists());

        let persisted = get_package(tmp.path(), "install-me")
            .await
            .unwrap()
            .unwrap();
        let upstream = persisted.upstream.unwrap();
        assert_eq!(upstream.kind, "local-dir");
        assert_eq!(upstream.source, source.display().to_string());
        assert!(upstream.commit.is_none());
        assert_eq!(upstream.path, Some(source.display().to_string()));
        assert!(!upstream.imported_at.is_empty());
    }

    #[tokio::test]
    async fn install_rejects_duplicate_id_and_leaves_original_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let source = write_skill_source(tmp.path(), "dup-install");

        install_package(tmp.path(), &source.display().to_string())
            .await
            .unwrap();
        let err = install_package(tmp.path(), &source.display().to_string())
            .await
            .unwrap_err();

        assert!(matches!(err, InstallError::DuplicateId { .. }));
        assert!(tmp
            .path()
            .join("packages/dup-install/1.0.0/content.md")
            .exists());
    }

    #[tokio::test]
    async fn install_uninitialized_registry_errors_before_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let source = write_skill_source(tmp.path(), "no-init");

        let err = install_package(tmp.path(), &source.display().to_string())
            .await
            .unwrap_err();

        assert!(matches!(err, InstallError::Uninitialized));
        assert!(!tmp.path().join("packages/no-init/1.0.0").exists());
    }

    #[tokio::test]
    async fn install_git_source_records_commit_and_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let repo = tmp.path().join("source-repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(
            repo.join("skill.toml"),
            r#"id = "git-install"
name = "git install skill"
type = "skill"
category = "coding"
scope = "user"
version = "1.0.0"
tags = ["install"]
"#,
        )
        .unwrap();
        std::fs::write(repo.join("content.md"), "# git-install\nInstalled content.").unwrap();

        std::process::Command::new("git")
            .arg("init")
            .arg(&repo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.email", "test@example.com"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.name", "Test User"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "."])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["commit", "-m", "add skill"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();

        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let source_url = format!("file://{}", repo.display());

        let result = install_package(tmp.path(), &source_url).await.unwrap();

        assert_eq!(result.package.as_ref().unwrap().id, "git-install");
        assert!(tmp
            .path()
            .join("packages/git-install/1.0.0/content.md")
            .exists());
        let upstream = result.package.as_ref().unwrap().upstream.clone().unwrap();
        assert_eq!(upstream.kind, "git");
        assert_eq!(upstream.source, source_url);
        assert_eq!(upstream.commit, Some(commit));
        assert_eq!(upstream.path, Some("".to_string()));
    }

    #[tokio::test]
    async fn install_git_subdirectory_with_package() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let repo = tmp.path().join("source-repo");
        std::fs::create_dir_all(repo.join("sub-pkg")).unwrap();
        std::fs::write(
            repo.join("sub-pkg").join("skill.toml"),
            r#"id = "sub-install"
name = "sub package"
type = "skill"
category = "coding"
scope = "user"
version = "2.0.0"
tags = ["install"]
"#,
        )
        .unwrap();
        std::fs::write(
            repo.join("sub-pkg").join("content.md"),
            "# sub-install\nSubdir content.",
        )
        .unwrap();

        // Init git repo so file:// git-source path triggers clone.
        std::process::Command::new("git")
            .arg("init")
            .arg(&repo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.email", "test@example.com"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.name", "Test User"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "."])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["commit", "-m", "add sub-pkg"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();

        // Install using a local path directly pointing at the subdirectory.
        let sub_path = repo.join("sub-pkg");
        let result = install_package(tmp.path(), &sub_path.display().to_string())
            .await
            .unwrap();

        assert_eq!(result.package.as_ref().unwrap().id, "sub-install");
        assert_eq!(result.package.as_ref().unwrap().version, "2.0.0");
    }

    #[tokio::test]
    async fn install_not_a_package_dir_missing_skill_toml() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let empty_dir = tmp.path().join("not-a-pkg");
        std::fs::create_dir_all(&empty_dir).unwrap();

        let err = install_package(tmp.path(), &empty_dir.display().to_string())
            .await
            .unwrap_err();
        match err {
            InstallError::NotAPackage { path, reason } => {
                assert!(
                    path.contains("not-a-pkg"),
                    "path should include the resolved dir"
                );
                assert!(
                    reason.contains("skill.toml"),
                    "reason should mention skill.toml"
                );
            }
            other => panic!("expected NotAPackage, got {other}"),
        }
    }

    #[tokio::test]
    async fn install_not_a_package_dir_missing_content_md() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let dir = tmp.path().join("half-pkg");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("skill.toml"),
            r#"id = "half"
name = "Half Package"
type = "skill"
category = "coding"
scope = "user"
version = "1.0.0"
tags = ["test"]
"#,
        )
        .unwrap();

        let err = install_package(tmp.path(), &dir.display().to_string())
            .await
            .unwrap_err();
        match err {
            InstallError::NotAPackage { path, reason } => {
                assert!(
                    path.contains("half-pkg"),
                    "path should include the resolved dir"
                );
                assert!(
                    reason.contains("content.md"),
                    "reason should mention content.md"
                );
            }
            other => panic!("expected NotAPackage, got {other}"),
        }
    }

    #[tokio::test]
    async fn install_git_source_missing_skill_toml_cleans_up_temp_clone() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        // Build a git repo whose root has NO skill.toml — only a
        // subdirectory README.
        let repo = tmp.path().join("empty-repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("README.md"), "# Just a README").unwrap();

        std::process::Command::new("git")
            .arg("init")
            .arg(&repo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.email", "test@example.com"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.name", "Test User"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "."])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["commit", "-m", "init"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();

        let source_url = format!("file://{}", repo.display());
        let err = install_package(tmp.path(), &source_url).await.unwrap_err();
        match err {
            InstallError::NotAPackage { path, reason } => {
                assert!(
                    reason.contains("skill.toml"),
                    "reason should mention skill.toml"
                );
                // The path is a temp clone dir — verify it no longer exists.
                let p = std::path::Path::new(&path);
                assert!(
                    !p.exists(),
                    "temp clone at '{path}' should have been cleaned up"
                );
            }
            other => panic!("expected NotAPackage, got {other}"),
        }
    }

    #[tokio::test]
    async fn install_compatibility_import_from_git_repo_with_skills_dir() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        // Build a git repo with skills/ subdirs (Claude/Codex style).
        let repo = tmp.path().join("compat-repo");
        std::fs::create_dir_all(repo.join("skills/alpha")).unwrap();
        std::fs::write(repo.join("skills/alpha/SKILL.md"), "# Alpha Skill").unwrap();
        std::fs::create_dir_all(repo.join("skills/beta")).unwrap();
        std::fs::write(
            repo.join("skills/beta/SKILL.md"),
            "---\nname: Beta Name\ndescription: Beta desc\n---\n# Beta content",
        )
        .unwrap();
        // Extra non-skill dir should be ignored.
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/README.md"), "# Docs").unwrap();

        std::process::Command::new("git")
            .arg("init")
            .arg(&repo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.email", "test@example.com"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.name", "Test User"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "."])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["commit", "-m", "init"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();

        let source_url = format!("file://{}", repo.display());
        let result = install_package(tmp.path(), &source_url).await.unwrap();

        assert!(
            result.package.is_none(),
            "batch import should not have a single package"
        );
        assert_eq!(result.packages.len(), 2);
        let ids: Vec<&str> = result.packages.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"alpha"));
        assert!(ids.contains(&"beta"));
        assert!(result.skipped.is_empty());

        // Verify alpha: no frontmatter, fallback name.
        let alpha = result.packages.iter().find(|p| p.id == "alpha").unwrap();
        assert_eq!(alpha.name, "alpha");
        assert_eq!(alpha.description, "");
        assert_eq!(alpha.content, "# Alpha Skill");
        assert_eq!(
            alpha.upstream.as_ref().unwrap().path.as_deref(),
            Some("skills/alpha")
        );

        // Verify beta: frontmatter parsed.
        let beta = result.packages.iter().find(|p| p.id == "beta").unwrap();
        assert_eq!(beta.name, "Beta Name");
        assert_eq!(beta.description, "Beta desc");
        assert_eq!(
            beta.content,
            "---\nname: Beta Name\ndescription: Beta desc\n---\n# Beta content"
        );

        // Verify snapshots exist and persisted packages in DB.
        for id in &["alpha", "beta"] {
            let pkg = get_package(tmp.path(), id).await.unwrap().unwrap();
            assert_eq!(pkg.status, PackageStatus::Draft);
            assert_eq!(pkg.category, "imported");
            assert!(pkg.tags.contains(&"imported".to_string()));
        }
    }

    #[tokio::test]
    async fn install_compatibility_import_handles_duplicate_ids() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();

        // Pre-create a package with id "alpha" in the registry.
        let mut existing = skill_package("alpha");
        create_package(tmp.path(), &mut existing).await.unwrap();

        let repo = tmp.path().join("compat-repo");
        std::fs::create_dir_all(repo.join("skills/alpha")).unwrap();
        std::fs::write(repo.join("skills/alpha/SKILL.md"), "# Alpha").unwrap();
        std::fs::create_dir_all(repo.join("skills/beta")).unwrap();
        std::fs::write(repo.join("skills/beta/SKILL.md"), "# Beta").unwrap();

        std::process::Command::new("git")
            .arg("init")
            .arg(&repo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.email", "test@example.com"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.name", "Test User"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "."])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["commit", "-m", "init"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();

        let source_url = format!("file://{}", repo.display());
        let result = install_package(tmp.path(), &source_url).await.unwrap();

        assert_eq!(result.packages.len(), 1);
        assert_eq!(result.packages[0].id, "beta");
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(result.skipped[0].id, "alpha");
        assert!(result.skipped[0].reason.contains("duplicate"));
    }

    #[tokio::test]
    async fn install_compatibility_import_preserves_single_package_path() {
        // A repo with skill.toml + content.md at root must still work as
        // a single-package install (no compatibility fallback).
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path()).await.unwrap();
        let dir = tmp.path().join("canonical-pkg");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("skill.toml"),
            r#"id = "canonical-pkg"
name = "Canonical"
type = "skill"
category = "coding"
scope = "user"
version = "1.0.0"
tags = ["test"]
"#,
        )
        .unwrap();
        std::fs::write(dir.join("content.md"), "# Canonical").unwrap();

        let result = install_package(tmp.path(), &dir.display().to_string())
            .await
            .unwrap();
        assert!(result.package.is_some(), "single-package mode");
        assert_eq!(result.package.as_ref().unwrap().id, "canonical-pkg");
        assert!(result.packages.is_empty());
        assert!(result.skipped.is_empty());
    }
}
