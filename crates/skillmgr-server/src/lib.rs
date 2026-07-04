//! Local HTTP API server and Web UI host. API behavior stays as a thin layer
//! over `skillmgr-core`; static assets are served from `web/dist` when built.

use std::path::{Path as FsPath, PathBuf};

use anyhow::{Context, Result};
use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use skillmgr_core as core;
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
struct AppState {
    data_dir: PathBuf,
}

/// Builds the API router. Exposed for tests.
pub fn app(data_dir: PathBuf) -> Router {
    let api = Router::new()
        .route("/api/status", get(status_handler))
        .route(
            "/api/settings",
            get(settings_get_handler).put(settings_put_handler),
        )
        .route(
            "/api/settings/discover-targets",
            get(settings_discover_targets_handler),
        )
        .route("/api/search", get(search_handler))
        .route("/api/project", get(project_handler))
        .route("/api/install", post(install_handler))
        .route("/api/adopt", post(adopt_handler))
        .route("/api/sync", post(sync_handler))
        .route(
            "/api/packages",
            get(list_packages_handler).post(create_package_handler),
        )
        .route("/api/packages/:id", get(get_package_handler))
        .route(
            "/api/packages/:id/versions",
            get(list_package_versions_handler),
        )
        .route("/api/packages/:id/publish", post(publish_package_handler))
        .route("/api/packages/:id/mark-draft", post(mark_draft_handler))
        .route("/api/packages/:id/rollback", post(rollback_package_handler))
        .with_state(AppState { data_dir });

    if let Some(dist_dir) = web_dist_dir() {
        api.fallback_service(
            ServeDir::new(&dist_dir).fallback(ServeFile::new(dist_dir.join("index.html"))),
        )
    } else {
        api.route("/", get(web_ui_missing_handler))
    }
}

/// Binds the HTTP API server to `addr` (loopback by default) and serves until
/// interrupted.
pub async fn serve(data_dir: &std::path::Path, addr: &str) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;
    println!("skillmgr serving {addr} (data dir: {})", data_dir.display());
    axum::serve(listener, app(data_dir.to_path_buf()))
        .await
        .context("server error")?;
    Ok(())
}

async fn status_handler(State(state): State<AppState>) -> Response {
    match core::status(&state.data_dir).await {
        Ok(status) => Json(status).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": err.to_string() })),
        )
            .into_response(),
    }
}

async fn web_ui_missing_handler() -> Html<&'static str> {
    Html(
        r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Skill Registry</title></head>
<body>
<h1>Skill Registry</h1>
<p>The Web UI has not been built yet. Run <code>npm install</code> and <code>npm run build</code> from <code>web/</code>, then restart <code>skillmgr serve</code>.</p>
</body>
</html>"#,
    )
}

fn web_dist_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_dist = manifest_dir.join("../../web/dist");
    if has_index(&workspace_dist) {
        return Some(workspace_dist);
    }

    let package_dist = manifest_dir.join("web/dist");
    if has_index(&package_dist) {
        return Some(package_dist);
    }

    None
}

fn has_index(path: &FsPath) -> bool {
    path.join("index.html").is_file()
}

async fn list_packages_handler(State(state): State<AppState>) -> Response {
    match core::list_packages(&state.data_dir).await {
        Ok(packages) => Json(packages).into_response(),
        Err(err) => internal_error(err),
    }
}

async fn get_package_handler(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match core::get_package(&state.data_dir, &id).await {
        Ok(Some(package)) => Json(package).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("package '{id}' not found") })),
        )
            .into_response(),
        Err(err) => internal_error(err),
    }
}

async fn list_package_versions_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match core::list_package_versions(&state.data_dir, &id).await {
        Ok(versions) => Json(versions).into_response(),
        Err(err) => internal_error(err),
    }
}

async fn create_package_handler(
    State(state): State<AppState>,
    Json(mut pkg): Json<core::Package>,
) -> Response {
    match core::create_package(&state.data_dir, &mut pkg).await {
        Ok(()) => (StatusCode::CREATED, Json(pkg)).into_response(),
        Err(core::CreatePackageError::Validation(errors)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("validation errors: {}", errors.join("; ")) })),
        )
            .into_response(),
        Err(core::CreatePackageError::DuplicateId { id }) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": format!("package '{id}' already exists; creation is insert-only in this slice") })),
        )
            .into_response(),
        Err(core::CreatePackageError::Uninitialized) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "registry is not initialized; run `skillmgr init` first" })),
        )
            .into_response(),
        Err(core::CreatePackageError::Internal(e)) => {
            internal_error(e)
        }
    }
}

#[derive(Deserialize)]
struct InstallRequest {
    source: String,
}

async fn install_handler(
    State(state): State<AppState>,
    Json(request): Json<InstallRequest>,
) -> Response {
    let source = request.source.trim();
    if source.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "source must not be empty" })),
        )
            .into_response();
    }

    match core::install_package(&state.data_dir, source).await {
        Ok(result) => (StatusCode::CREATED, Json(result)).into_response(),
        Err(core::InstallError::DuplicateId { id }) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": format!("package '{id}' already exists; installation is insert-only in this slice") })),
        )
            .into_response(),
        Err(core::InstallError::Uninitialized) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "registry is not initialized; run `skillmgr init` first" })),
        )
            .into_response(),
        Err(core::InstallError::Load(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(core::InstallError::Create(core::CreatePackageError::Validation(errors))) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("validation errors: {}", errors.join("; ")) })),
        )
            .into_response(),
        Err(core::InstallError::Create(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(core::InstallError::Snapshot(e)) => internal_error(e),
        Err(core::InstallError::Internal(e)) => internal_error(e),
        Err(core::InstallError::UnsupportedSource(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("unsupported install source '{e}'") })),
        )
            .into_response(),
        Err(core::InstallError::CloneFailed { source, reason }) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": format!("failed to clone '{source}': {reason}") })),
        )
            .into_response(),
        Err(core::InstallError::NotAPackage { path, reason }) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{reason} — looked at '{path}'") })),
        )
            .into_response(),
    }
}

async fn publish_package_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match core::publish_package(&state.data_dir, &id).await {
        Ok(Some(pkg)) => (StatusCode::OK, Json(pkg)).into_response(),
        Ok(None) => internal_error(format!("unexpected: publish returned None for '{id}'")),
        Err(core::PublishPackageError::NotFound { .. }) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("package '{id}' not found") })),
        )
            .into_response(),
        Err(core::PublishPackageError::Uninitialized) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "registry is not initialized; run `skillmgr init` first" })),
        )
            .into_response(),
        Err(core::PublishPackageError::UnsupportedType {
            package_type, ..
        }) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("cannot publish package '{id}' of type '{package_type}'; only 'skill' packages can be published") })),
        )
            .into_response(),
        Err(core::PublishPackageError::Internal(e)) => internal_error(e),
    }
}

async fn mark_draft_handler(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match core::mark_draft_package(&state.data_dir, &id).await {
        Ok(Some(pkg)) => (StatusCode::OK, Json(pkg)).into_response(),
        Ok(None) => internal_error(format!("unexpected: mark_draft returned None for '{id}'")),
        Err(core::MarkDraftError::NotFound { .. }) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("package '{id}' not found") })),
        )
            .into_response(),
        Err(core::MarkDraftError::NotPublished { status, .. }) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("package '{id}' has status '{status}', not 'published'; only published packages can be marked draft") })),
        )
            .into_response(),
        Err(core::MarkDraftError::Uninitialized) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "registry is not initialized; run `skillmgr init` first" })),
        )
            .into_response(),
        Err(core::MarkDraftError::Internal(e)) => internal_error(e),
    }
}

#[derive(Deserialize)]
struct RollbackRequest {
    version: String,
}

async fn rollback_package_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(request): Json<RollbackRequest>,
) -> Response {
    let version = request.version.trim();
    if version.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "version must not be empty" })),
        )
            .into_response();
    }

    match core::rollback_package(&state.data_dir, &id, version).await {
        Ok(pkg) => Json(pkg).into_response(),
        Err(core::RollbackPackageError::Uninitialized) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "registry is not initialized; run `skillmgr init` first" })),
        )
            .into_response(),
        Err(core::RollbackPackageError::NotFound { .. }) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("package '{id}' not found") })),
        )
            .into_response(),
        Err(core::RollbackPackageError::VersionNotFound { version, .. }) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("published version '{version}' for package '{id}' not found") })),
        )
            .into_response(),
        Err(core::RollbackPackageError::Internal(e)) => internal_error(e),
    }
}

async fn search_handler(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let q = match params.get("q") {
        Some(q) if !q.trim().is_empty() => q.clone(),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "query parameter 'q' is required and must not be empty" })),
            )
                .into_response();
        }
    };
    match core::search_packages(&state.data_dir, &q).await {
        Ok(results) => Json(results).into_response(),
        Err(core::SearchError::InvalidQuery) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "search query must not be empty" })),
        )
            .into_response(),
        Err(core::SearchError::Internal(e)) => internal_error(e),
    }
}

async fn project_handler(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let root = match params.get("root").filter(|value| !value.trim().is_empty()) {
        Some(root) => PathBuf::from(root),
        None => match std::env::current_dir() {
            Ok(dir) => dir,
            Err(e) => return internal_error(e),
        },
    };

    match core::project_report(&state.data_dir, &root).await {
        Ok(report) => Json(report).into_response(),
        Err(core::ProjectConfigError::TomlDeserialize(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}

async fn settings_get_handler(State(state): State<AppState>) -> Response {
    match core::read_settings(&state.data_dir) {
        Ok(settings) => Json(settings).into_response(),
        Err(e) => internal_error(e),
    }
}

async fn settings_put_handler(
    State(state): State<AppState>,
    Json(mut settings): Json<core::Settings>,
) -> Response {
    if let Err(e) = core::validate_settings(&mut settings) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    match core::write_settings(&state.data_dir, &settings) {
        Ok(()) => Json(settings).into_response(),
        Err(e) => internal_error(e),
    }
}

async fn settings_discover_targets_handler() -> Response {
    Json(core::discover_export_targets()).into_response()
}

async fn sync_handler(State(state): State<AppState>) -> Response {
    match core::sync_packages(&state.data_dir).await {
        Ok(report) => Json(report).into_response(),
        Err(core::SyncError::NoConfiguredTargets) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "no export targets configured; run `skillmgr settings set-target <codex|claude> <path>` first" })),
        )
            .into_response(),
        Err(core::SyncError::Settings(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}

async fn adopt_handler(State(state): State<AppState>) -> Response {
    match core::adopt_skills(&state.data_dir).await {
        Ok(report) => Json(report).into_response(),
        Err(core::AdoptError::NoConfiguredTargets) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "no export targets configured; run `skillmgr settings set-target <codex|claude> <path>` first" })),
        )
            .into_response(),
        Err(core::AdoptError::Uninitialized) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "registry is not initialized; run `skillmgr init` first" })),
        )
            .into_response(),
        Err(core::AdoptError::Settings(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(core::AdoptError::Create(core::CreatePackageError::DuplicateId { id })) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": format!("package '{id}' already exists; adoption skipped") })),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}

fn internal_error(err: impl std::fmt::Display) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": err.to_string() })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use sqlx::{ConnectOptions, Connection};
    use tower::ServiceExt;

    async fn get_status(data_dir: PathBuf) -> serde_json::Value {
        let response = app(data_dir)
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn api_status_reports_empty_registry() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let value = get_status(tmp.path().to_path_buf()).await;
        assert_eq!(value["initialized"], true);
        assert_eq!(value["package_count"], 0);
        assert_eq!(value["sync_manifest_exists"], false);
        assert_eq!(value["managed_file_count"], 0);
        assert_eq!(value["unmanaged_conflict_count"], 0);
    }

    #[tokio::test]
    async fn api_status_reports_uninitialized_when_no_db() {
        let tmp = tempfile::tempdir().unwrap();
        // No init: the database does not exist yet.

        let value = get_status(tmp.path().to_path_buf()).await;
        assert_eq!(value["initialized"], false);
        assert_eq!(value["package_count"], 0);
        assert_eq!(value["sync_manifest_exists"], false);
        assert_eq!(value["managed_file_count"], 0);
        assert_eq!(value["unmanaged_conflict_count"], 0);
    }

    #[tokio::test]
    async fn api_status_reports_sync_fields_after_sync() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        // Configure a codex export target.
        let codex_dir = tmp.path().join("codex-target");
        std::fs::create_dir_all(&codex_dir).unwrap();
        core::write_settings(
            tmp.path(),
            &core::Settings {
                export_targets: core::ExportTargets {
                    codex: Some(codex_dir.display().to_string()),
                    claude: None,
                },
            },
        )
        .unwrap();

        // Create + publish a skill.
        let mut pkg = sample_package("status-skill");
        core::create_package(tmp.path(), &mut pkg).await.unwrap();
        core::publish_package(tmp.path(), "status-skill")
            .await
            .unwrap();

        // Sync to create manifest and managed files.
        let _ = core::sync_packages(tmp.path()).await.unwrap();

        // Now an unmanaged file under the target.
        let orphan_dir = codex_dir.join("orphan");
        std::fs::create_dir_all(&orphan_dir).unwrap();
        std::fs::write(orphan_dir.join("SKILL.md"), "# orphan").unwrap();

        let value = get_status(tmp.path().to_path_buf()).await;
        assert_eq!(value["initialized"], true);
        assert_eq!(value["sync_manifest_exists"], true);
        assert!(value["managed_file_count"].as_u64().unwrap() > 0);
        assert!(value["unmanaged_conflict_count"].as_u64().unwrap() > 0);
    }

    fn request(uri: &str) -> Request<Body> {
        Request::builder().uri(uri).body(Body::empty()).unwrap()
    }

    fn post_json(uri: &str, body: &serde_json::Value) -> Request<Body> {
        Request::builder()
            .uri(uri)
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_string(body).unwrap()))
            .unwrap()
    }

    fn put_json(uri: &str, body: &serde_json::Value) -> Request<Body> {
        Request::builder()
            .uri(uri)
            .method("PUT")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_string(body).unwrap()))
            .unwrap()
    }

    async fn json_body(response: Response) -> serde_json::Value {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn sample_package(id: &str) -> core::Package {
        core::Package {
            id: id.to_string(),
            name: format!("{id} skill"),
            description: "a sample skill".to_string(),
            package_type: core::PackageType::Skill,
            category: "coding".to_string(),
            tags: vec!["rust".to_string(), "cli".to_string()],
            scope: core::PackageScope::User,
            compatibility: "claude,codex".to_string(),
            version: "0.1.0".to_string(),
            content: format!("# {id} skill"),
            status: core::PackageStatus::Draft,
            published_at: None,
            upstream: None,
        }
    }

    fn write_skill_source(root: &std::path::Path, id: &str) -> PathBuf {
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
    async fn api_packages_list_get_and_missing() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        core::create_package(tmp.path(), &mut sample_package("alpha"))
            .await
            .unwrap();

        // list
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/packages"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        let arr = value.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["id"], "alpha");
        assert_eq!(arr[0]["type"], "skill");
        assert_eq!(arr[0]["tags"][0], "rust");
        assert_eq!(arr[0]["tags"][1], "cli");

        // get by id
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/packages/alpha"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["id"], "alpha");
        assert_eq!(value["content"], "# alpha skill");
        assert_eq!(value["scope"], "user");

        // missing -> 404
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/packages/missing"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn api_packages_empty_when_uninitialized() {
        let tmp = tempfile::tempdir().unwrap();
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/packages"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value.as_array().unwrap().len(), 0);
    }

    // --- POST /api/packages tests ---

    #[tokio::test]
    async fn post_packages_success_201() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let body = serde_json::json!({
            "id": "test-pkg",
            "name": "Test Package",
            "description": "a test package",
            "type": "skill",
            "category": "coding",
            "tags": ["rust"],
            "scope": "user",
            "compatibility": "claude",
            "version": "1.0.0",
            "content": "# Test Package Content"
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let value = json_body(response).await;
        assert_eq!(value["id"], "test-pkg");
        assert_eq!(value["name"], "Test Package");
        assert_eq!(value["version"], "1.0.0");
        assert_eq!(value["content"], "# Test Package Content");

        // Verify it is retrievable via GET
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/packages/test-pkg"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn post_packages_normalizes_status_to_draft() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        // Client sends status=published and a published_at — must be normalized to draft/null.
        let body = serde_json::json!({
            "id": "norm",
            "name": "Norm",
            "description": "",
            "type": "skill",
            "category": "coding",
            "tags": [],
            "scope": "user",
            "compatibility": "",
            "version": "1.0.0",
            "content": "# Norm",
            "status": "published",
            "published_at": "1234567890"
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let value = json_body(response).await;
        assert_eq!(value["status"], "draft");
        assert!(value["published_at"].is_null());

        // Persisted state also shows draft/null.
        let get_value = {
            let resp = app(tmp.path().to_path_buf())
                .oneshot(request("/api/packages/norm"))
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            json_body(resp).await
        };
        assert_eq!(get_value["status"], "draft");
        assert!(get_value["published_at"].is_null());
    }

    #[tokio::test]
    async fn post_packages_invalid_input_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        // Missing required fields will cause validation errors.
        let body = serde_json::json!({
            "id": "",
            "name": "",
            "description": "",
            "type": "skill",
            "category": "",
            "tags": [],
            "scope": "user",
            "compatibility": "",
            "version": "bad-version",
            "content": ""
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn post_packages_duplicate_id_409() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let body = serde_json::json!({
            "id": "dup-pkg",
            "name": "Dup Package",
            "description": "",
            "type": "skill",
            "category": "coding",
            "tags": [],
            "scope": "user",
            "compatibility": "",
            "version": "0.1.0",
            "content": "# Content here"
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);

        // Duplicate insert
        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn post_packages_uninitialized_registry_400() {
        let tmp = tempfile::tempdir().unwrap();
        // No init — registry is not initialized.

        let body = serde_json::json!({
            "id": "test-pkg",
            "name": "Test",
            "description": "",
            "type": "skill",
            "category": "coding",
            "tags": [],
            "scope": "user",
            "compatibility": "",
            "version": "1.0.0",
            "content": "# Content"
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn post_packages_invalid_json_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        // Send invalid JSON body.
        let req = Request::builder()
            .uri("/api/packages")
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from("not-json"))
            .unwrap();

        let response = app(tmp.path().to_path_buf()).oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    // --- POST /api/install tests ---

    #[tokio::test]
    async fn install_success_201() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let source = write_skill_source(tmp.path(), "api-install");
        let body = serde_json::json!({ "source": source.display().to_string() });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/install", &body))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
        let value = json_body(response).await;
        assert_eq!(value["package"]["id"], "api-install");
        assert_eq!(value["package"]["status"], "draft");
        assert_eq!(value["package"]["upstream"]["kind"], "local-dir");
        assert!(value["snapshot_path"]
            .as_str()
            .unwrap()
            .ends_with("packages/api-install/1.0.0"));
    }

    #[tokio::test]
    async fn install_compatibility_batch_import_201() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let source = tmp.path().join("compat-src");
        std::fs::create_dir_all(source.join("skills/alpha")).unwrap();
        std::fs::write(source.join("skills/alpha/SKILL.md"), "# Alpha").unwrap();
        std::fs::create_dir_all(source.join("skills/beta")).unwrap();
        std::fs::write(
            source.join("skills/beta/SKILL.md"),
            "---\nname: Beta Name\n---\n# Beta",
        )
        .unwrap();

        let body = serde_json::json!({ "source": source.display().to_string() });
        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/install", &body))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
        let value = json_body(response).await;
        assert!(value["package"].is_null() || !value["package"].is_object());
        let packages = value["packages"].as_array().unwrap();
        assert_eq!(packages.len(), 2);
        let ids: Vec<&str> = packages.iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"alpha"));
        assert!(ids.contains(&"beta"));
        // skipped is empty so it may be absent from the JSON.
        assert!(
            value["skipped"].is_null()
                || value["skipped"]
                    .as_array()
                    .map(|a| a.is_empty())
                    .unwrap_or(true)
        );
    }

    #[tokio::test]
    async fn install_duplicate_id_409() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let source = write_skill_source(tmp.path(), "api-dup");
        let body = serde_json::json!({ "source": source.display().to_string() });

        let first = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/install", &body))
            .await
            .unwrap();
        assert_eq!(first.status(), StatusCode::CREATED);

        let second = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/install", &body))
            .await
            .unwrap();
        assert_eq!(second.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn install_uninitialized_registry_400() {
        let tmp = tempfile::tempdir().unwrap();
        let source = write_skill_source(tmp.path(), "api-no-init");
        let body = serde_json::json!({ "source": source.display().to_string() });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/install", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn install_empty_source_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let body = serde_json::json!({ "source": "   " });

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/install", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    fn post_empty(uri: &str) -> Request<Body> {
        Request::builder()
            .uri(uri)
            .method("POST")
            .body(Body::empty())
            .unwrap()
    }

    // --- POST /api/packages/:id/publish tests ---

    #[tokio::test]
    async fn publish_success_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        core::create_package(tmp.path(), &mut sample_package("pub-me"))
            .await
            .unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/pub-me/publish"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["id"], "pub-me");
        assert_eq!(value["status"], "published");
        assert!(!value["published_at"].is_null());
    }

    #[tokio::test]
    async fn publish_idempotent_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        core::create_package(tmp.path(), &mut sample_package("idem"))
            .await
            .unwrap();

        let first = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/idem/publish"))
            .await
            .unwrap();
        assert_eq!(first.status(), StatusCode::OK);
        let first_at = json_body(first).await["published_at"]
            .as_str()
            .unwrap()
            .to_string();

        let second = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/idem/publish"))
            .await
            .unwrap();
        assert_eq!(second.status(), StatusCode::OK);
        let second_at = json_body(second).await["published_at"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(second_at, first_at);
    }

    #[tokio::test]
    async fn package_versions_list_published_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        core::create_package(tmp.path(), &mut sample_package("versioned"))
            .await
            .unwrap();
        core::publish_package(tmp.path(), "versioned")
            .await
            .unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/packages/versioned/versions"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        let versions = value.as_array().unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0]["package_id"], "versioned");
        assert_eq!(versions[0]["version"], "0.1.0");
        assert_eq!(versions[0]["package"]["status"], "published");
    }

    #[tokio::test]
    async fn rollback_package_to_published_version_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let mut current = sample_package("rollback-api");
        current.version = "2.0.0".to_string();
        current.content = "# Current".to_string();
        core::create_package(tmp.path(), &mut current)
            .await
            .unwrap();
        core::publish_package(tmp.path(), "rollback-api")
            .await
            .unwrap();

        // Deliberately make package_json internals inconsistent with row columns.
        let mut bad_json_pkg = sample_package("rollback-api");
        bad_json_pkg.version = "WRONG-VERSION".to_string();
        bad_json_pkg.published_at = Some("99999".to_string());
        bad_json_pkg.status = core::PackageStatus::Draft;
        bad_json_pkg.content = "# Old".to_string();
        let db = core::db_path(tmp.path());
        let mut conn = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(db)
            .connect()
            .await
            .unwrap();
        sqlx::query(
            r#"INSERT INTO package_versions
               (package_id, version, package_json, published_at)
               VALUES (?, ?, ?, ?)"#,
        )
        .bind("rollback-api")
        .bind("1.0.0")
        .bind(serde_json::to_string(&bad_json_pkg).unwrap())
        .bind("1")
        .execute(&mut conn)
        .await
        .unwrap();
        conn.close().await.unwrap();

        let body = serde_json::json!({ "version": "1.0.0" });
        let response = app(tmp.path().to_path_buf())
            .oneshot(post_json("/api/packages/rollback-api/rollback", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["id"], "rollback-api");
        assert_eq!(value["version"], "1.0.0");
        assert_eq!(value["content"], "# Old");
        assert_eq!(value["status"], "published");
        assert_eq!(value["published_at"], "1");
    }

    #[tokio::test]
    async fn publish_missing_id_404() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/missing/publish"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn publish_uninitialized_registry_400() {
        let tmp = tempfile::tempdir().unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/any/publish"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn publish_unsupported_type_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let mut mcp = core::Package {
            id: "mcp".to_string(),
            name: "mcp".to_string(),
            description: "".to_string(),
            package_type: core::PackageType::McpServer,
            category: "tools".to_string(),
            tags: vec![],
            scope: core::PackageScope::User,
            compatibility: "".to_string(),
            version: "0.1.0".to_string(),
            content: "# mcp".to_string(),
            status: core::PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        core::create_package(tmp.path(), &mut mcp).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/mcp/publish"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    // --- POST /api/packages/:id/mark-draft tests ---

    #[tokio::test]
    async fn mark_draft_success_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let mut pkg = sample_package("mark-me");
        core::create_package(tmp.path(), &mut pkg).await.unwrap();
        core::publish_package(tmp.path(), "mark-me").await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/mark-me/mark-draft"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["id"], "mark-me");
        assert_eq!(value["status"], "draft");
        assert!(value["published_at"].is_null());
    }

    #[tokio::test]
    async fn mark_draft_not_published_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let mut pkg = sample_package("draft-only");
        core::create_package(tmp.path(), &mut pkg).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/draft-only/mark-draft"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn mark_draft_missing_id_404() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/packages/missing/mark-draft"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    // --- GET /api/search tests ---

    #[tokio::test]
    async fn search_success_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let mut pkg = sample_package("searchable");
        core::create_package(tmp.path(), &mut pkg).await.unwrap();
        core::publish_package(tmp.path(), "searchable")
            .await
            .unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/search?q=searchable"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        let arr = value.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["id"], "searchable");
    }

    #[tokio::test]
    async fn search_missing_query_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/search"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn search_empty_query_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/search?q="))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/search?q=+++"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn search_uninitialized_returns_empty_200() {
        let tmp = tempfile::tempdir().unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/search?q=anything"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value.as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn search_wildcard_escaped_in_http() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        // Ordinary package without special chars.
        let mut ordinary = sample_package("ordinary");
        ordinary.name = "ordinary package".to_string();
        core::create_package(tmp.path(), &mut ordinary)
            .await
            .unwrap();
        core::publish_package(tmp.path(), "ordinary").await.unwrap();

        // Package with literal % in name.
        let mut pct = sample_package("pct");
        pct.name = "100% pure".to_string();
        core::create_package(tmp.path(), &mut pct).await.unwrap();
        core::publish_package(tmp.path(), "pct").await.unwrap();

        // %25 is URL-encoded '%'. Should only match the package with literal %.
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/search?q=%25"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        let arr = value.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["id"], "pct");
    }

    // --- GET /api/settings & PUT /api/settings tests ---

    #[tokio::test]
    async fn settings_get_default() {
        let tmp = tempfile::tempdir().unwrap();
        // No config.toml — should return default empty settings.
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/settings"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert!(value["export_targets"]["codex"].is_null());
        assert!(value["export_targets"]["claude"].is_null());
    }

    #[tokio::test]
    async fn settings_discover_targets_returns_suggestions() {
        let tmp = tempfile::tempdir().unwrap();
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/settings/discover-targets"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        let suggestions = value["suggestions"].as_array().unwrap();
        assert!(suggestions
            .iter()
            .any(|suggestion| suggestion["target"] == "codex"));
        assert!(suggestions
            .iter()
            .any(|suggestion| suggestion["target"] == "claude"));
    }

    #[tokio::test]
    async fn settings_put_success_and_normalization() {
        let tmp = tempfile::tempdir().unwrap();

        let body = serde_json::json!({
            "export_targets": {
                "codex": "  /my/codex/path  ",
                "claude": null
            }
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(put_json("/api/settings", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["export_targets"]["codex"], "/my/codex/path");
        assert!(value["export_targets"]["claude"].is_null());

        // Verify persistence via GET.
        let response = app(tmp.path().to_path_buf())
            .oneshot(request("/api/settings"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["export_targets"]["codex"], "/my/codex/path");
    }

    #[tokio::test]
    async fn settings_put_empty_path_400() {
        let tmp = tempfile::tempdir().unwrap();

        let body = serde_json::json!({
            "export_targets": {
                "codex": "   ",
                "claude": null
            }
        });

        let response = app(tmp.path().to_path_buf())
            .oneshot(put_json("/api/settings", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn project_report_returns_declared_pin_status() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        core::init(data.path()).await.unwrap();

        let mut pkg = sample_package("api-project");
        core::create_package(data.path(), &mut pkg).await.unwrap();
        core::publish_package(data.path(), "api-project")
            .await
            .unwrap();

        // evolving: publish 0.1.0, then bump current row to 2.0.0.
        let mut evolving = sample_package("evolving");
        evolving.version = "0.1.0".to_string();
        core::create_package(data.path(), &mut evolving)
            .await
            .unwrap();
        core::publish_package(data.path(), "evolving")
            .await
            .unwrap();
        let db = core::db_path(data.path());
        let mut conn = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&db)
            .connect()
            .await
            .unwrap();
        sqlx::query("UPDATE packages SET version = '2.0.0' WHERE id = 'evolving'")
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();

        let project_config_dir = project.path().join(".skillmgr");
        std::fs::create_dir_all(&project_config_dir).unwrap();
        std::fs::write(
            project_config_dir.join("config.toml"),
            r#"
[[packages]]
id = "api-project"
version = "9.9.9"

[[packages]]
id = "missing-project"
version = "1.0.0"

[[packages]]
id = "evolving"
version = "0.1.0"
"#,
        )
        .unwrap();

        let uri = format!("/api/project?root={}", project.path().display());
        let response = app(data.path().to_path_buf())
            .oneshot(request(&uri))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["exists"], true);
        assert_eq!(value["packages"].as_array().unwrap().len(), 3);
        assert_eq!(value["missing_pins"][0]["id"], "missing-project");
        assert_eq!(value["version_mismatches"].as_array().unwrap().len(), 1);
        assert_eq!(value["version_mismatches"][0]["id"], "api-project");
        assert!(value["unpublished_pins"].as_array().unwrap().is_empty());
        // evolving pin 0.1.0: old published snapshot exists, not in mismatch/unpublished.
    }

    // --- POST /api/adopt tests ---

    #[tokio::test]
    async fn adopt_success_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        let codex = tmp.path().join("codex");
        let skill_dir = codex.join("api-adopt");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(skill_dir.join("SKILL.md"), "# API Adopt").unwrap();
        core::write_settings(
            tmp.path(),
            &core::Settings {
                export_targets: core::ExportTargets {
                    codex: Some(codex.display().to_string()),
                    claude: None,
                },
            },
        )
        .unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/adopt"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["adopted"].as_array().unwrap().len(), 1);
        assert_eq!(value["adopted"][0]["package_id"], "api-adopt");
    }

    #[tokio::test]
    async fn adopt_no_targets_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/adopt"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    // --- POST /api/sync tests ---

    #[tokio::test]
    async fn sync_success_200() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();

        // Configure targets.
        core::write_settings(
            tmp.path(),
            &core::Settings {
                export_targets: core::ExportTargets {
                    codex: Some(tmp.path().join("codex").display().to_string()),
                    claude: None,
                },
            },
        )
        .unwrap();

        // Create and publish a skill.
        let mut pkg = sample_package("sync-me");
        core::create_package(tmp.path(), &mut pkg).await.unwrap();
        core::publish_package(tmp.path(), "sync-me").await.unwrap();

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/sync"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = json_body(response).await;
        assert_eq!(value["exported"].as_array().unwrap().len(), 1);
        assert_eq!(value["exported"][0]["target"], "codex");
        assert_eq!(value["exported"][0]["package_id"], "sync-me");
    }

    #[tokio::test]
    async fn sync_no_targets_400() {
        let tmp = tempfile::tempdir().unwrap();
        core::init(tmp.path()).await.unwrap();
        // No settings written — no targets configured.

        let response = app(tmp.path().to_path_buf())
            .oneshot(post_empty("/api/sync"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
