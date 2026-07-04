//! Package validation and local canonical directory loading.
//!
//! `validate_package` is the shared validation used by local directory loading
//! and by JSON-based package creation over the HTTP API. `load_package_from_dir`
//! reads a canonical package directory containing `skill.toml` and `content.md`.

use std::path::Path;

use serde::Deserialize;

use crate::model::{Package, PackageScope, PackageStatus, PackageType};

/// Errors returned by `load_package_from_dir`.
#[derive(Debug)]
pub enum LoadPackageError {
    /// The supplied path is not a directory.
    NotADirectory,
    /// The directory does not contain `skill.toml`.
    MissingSkillToml,
    /// The directory does not contain `content.md`.
    MissingContentMd,
    /// An I/O error occurred while reading.
    Io(std::io::Error),
    /// Failed to parse `skill.toml`.
    TomlParse(String),
    /// Unknown manifest key(s) in `skill.toml`.
    UnknownFields(Vec<String>),
    /// The manifest `type` is not `skill` (only `skill` is supported for local
    /// directory loading in this slice).
    UnsupportedType(String),
    /// The manifest `scope` is not recognized.
    UnsupportedScope(String),
    /// Package validation failed.
    Validation(Vec<String>),
}

impl std::fmt::Display for LoadPackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadPackageError::NotADirectory => write!(f, "path is not a directory"),
            LoadPackageError::MissingSkillToml => write!(f, "missing skill.toml"),
            LoadPackageError::MissingContentMd => write!(f, "missing content.md"),
            LoadPackageError::Io(e) => write!(f, "i/o error: {e}"),
            LoadPackageError::TomlParse(msg) => write!(f, "invalid skill.toml: {msg}"),
            LoadPackageError::UnknownFields(fields) => {
                write!(f, "unknown fields in skill.toml: {}", fields.join(", "))
            }
            LoadPackageError::UnsupportedType(t) => {
                write!(f, "unsupported package type '{t}'; only 'skill' is supported for local directory loading")
            }
            LoadPackageError::UnsupportedScope(s) => {
                write!(f, "unknown package scope: {s}")
            }
            LoadPackageError::Validation(errors) => {
                write!(f, "validation errors: {}", errors.join("; "))
            }
        }
    }
}

impl std::error::Error for LoadPackageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoadPackageError::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// Errors returned by `create_package`.
#[derive(Debug)]
pub enum CreatePackageError {
    /// The registry has not been initialized yet.
    Uninitialized,
    /// A package with this id already exists; creation is insert-only.
    DuplicateId { id: String },
    /// Package field validation failed.
    Validation(Vec<String>),
    /// An unexpected internal error.
    Internal(anyhow::Error),
}

impl std::fmt::Display for CreatePackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CreatePackageError::Uninitialized => {
                write!(f, "registry is not initialized; run `skillmgr init` first")
            }
            CreatePackageError::DuplicateId { id } => {
                write!(
                    f,
                    "package '{id}' already exists; creation is insert-only in this slice"
                )
            }
            CreatePackageError::Validation(errors) => {
                write!(f, "validation errors: {}", errors.join("; "))
            }
            CreatePackageError::Internal(e) => {
                write!(f, "internal error: {e}")
            }
        }
    }
}

impl std::error::Error for CreatePackageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CreatePackageError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

impl From<anyhow::Error> for CreatePackageError {
    fn from(e: anyhow::Error) -> Self {
        CreatePackageError::Internal(e)
    }
}

/// Errors returned by `publish_package`.
#[derive(Debug)]
pub enum PublishPackageError {
    /// The registry has not been initialized yet.
    Uninitialized,
    /// No package with the given id exists.
    NotFound { id: String },
    /// The package exists but its type is not `skill`.
    UnsupportedType { id: String, package_type: String },
    /// An unexpected internal error.
    Internal(anyhow::Error),
}

impl std::fmt::Display for PublishPackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PublishPackageError::Uninitialized => {
                write!(f, "registry is not initialized; run `skillmgr init` first")
            }
            PublishPackageError::NotFound { id } => {
                write!(f, "package '{id}' not found")
            }
            PublishPackageError::UnsupportedType { id, package_type } => {
                write!(
                    f,
                    "cannot publish package '{id}' of type '{package_type}'; only 'skill' packages can be published"
                )
            }
            PublishPackageError::Internal(e) => {
                write!(f, "internal error: {e}")
            }
        }
    }
}

impl std::error::Error for PublishPackageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PublishPackageError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

/// Errors returned by `rollback_package`.
#[derive(Debug)]
pub enum RollbackPackageError {
    /// The registry has not been initialized yet.
    Uninitialized,
    /// No package with the given id exists.
    NotFound { id: String },
    /// No published snapshot exists for the requested version.
    VersionNotFound { id: String, version: String },
    /// An unexpected internal error.
    Internal(anyhow::Error),
}

impl std::fmt::Display for RollbackPackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RollbackPackageError::Uninitialized => {
                write!(f, "registry is not initialized; run `skillmgr init` first")
            }
            RollbackPackageError::NotFound { id } => {
                write!(f, "package '{id}' not found")
            }
            RollbackPackageError::VersionNotFound { id, version } => {
                write!(
                    f,
                    "published version '{version}' for package '{id}' not found"
                )
            }
            RollbackPackageError::Internal(e) => {
                write!(f, "internal error: {e}")
            }
        }
    }
}

impl std::error::Error for RollbackPackageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RollbackPackageError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

/// Errors returned by `search_packages`.
#[derive(Debug)]
pub enum SearchError {
    /// The search query is empty or whitespace-only.
    InvalidQuery,
    /// An unexpected internal error.
    Internal(anyhow::Error),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchError::InvalidQuery => write!(f, "search query must not be empty"),
            SearchError::Internal(e) => write!(f, "internal error: {e}"),
        }
    }
}

impl std::error::Error for SearchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SearchError::Internal(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

/// TOML manifest representation used only for deserializing `skill.toml`.
/// Unknown fields are rejected; optional fields default appropriately.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillManifest {
    id: String,
    name: String,
    #[serde(rename = "type")]
    package_type: String,
    category: String,
    scope: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    compatibility: String,
}

/// Loads a `Package` from a local canonical package directory.
///
/// The directory must contain `skill.toml` and `content.md`. Only `type = "skill"`
/// is supported for local directory loading in this slice.
pub fn load_package_from_dir(path: &Path) -> Result<Package, LoadPackageError> {
    if !path.is_dir() {
        return Err(LoadPackageError::NotADirectory);
    }

    let skill_toml_path = path.join("skill.toml");
    if !skill_toml_path.exists() {
        return Err(LoadPackageError::MissingSkillToml);
    }

    let toml_content = std::fs::read_to_string(&skill_toml_path).map_err(LoadPackageError::Io)?;

    // Parse with a two-phase approach: first try to parse normally, then check
    // the error to see if it's about unknown fields.
    let manifest: SkillManifest = match toml::from_str(&toml_content) {
        Ok(m) => m,
        Err(e) => {
            let msg = e.message().to_string();
            // If the error mentions "unknown field", extract field names.
            if let Some(fields) = extract_unknown_fields(&msg) {
                return Err(LoadPackageError::UnknownFields(fields));
            }
            return Err(LoadPackageError::TomlParse(format!("{e}")));
        }
    };

    // Only "skill" type is supported for local directory loading.
    if manifest.package_type != "skill" {
        return Err(LoadPackageError::UnsupportedType(manifest.package_type));
    }

    let scope: PackageScope = manifest
        .scope
        .parse()
        .map_err(|_| LoadPackageError::UnsupportedScope(manifest.scope.clone()))?;

    let content_md_path = path.join("content.md");
    if !content_md_path.exists() {
        return Err(LoadPackageError::MissingContentMd);
    }
    let content = std::fs::read_to_string(&content_md_path).map_err(LoadPackageError::Io)?;

    // content.md must be non-empty after trimming.
    if content.trim().is_empty() {
        return Err(LoadPackageError::Validation(vec![
            "content is empty after trimming".to_string(),
        ]));
    }

    let mut pkg = Package {
        id: manifest.id,
        name: manifest.name,
        description: manifest.description,
        package_type: PackageType::Skill, // guaranteed by the check above
        category: manifest.category,
        tags: manifest.tags,
        scope,
        compatibility: manifest.compatibility,
        version: manifest.version,
        content,
        status: PackageStatus::Draft,
        published_at: None,
        upstream: None,
    };

    if let Err(errors) = validate_package(&mut pkg) {
        return Err(LoadPackageError::Validation(errors));
    }

    Ok(pkg)
}

/// Validates a `Package` in place, trimming string fields and normalizing tags.
///
/// Returns `Ok(())` when all rules pass. Returns `Err(Vec<String>)` with one or
/// more human-readable messages when validation fails.
pub fn validate_package(pkg: &mut Package) -> Result<(), Vec<String>> {
    let mut errors: Vec<String> = Vec::new();

    // Trim string fields.
    pkg.id = pkg.id.trim().to_string();
    pkg.name = pkg.name.trim().to_string();
    pkg.description = pkg.description.trim().to_string();
    pkg.category = pkg.category.trim().to_string();
    pkg.compatibility = pkg.compatibility.trim().to_string();
    pkg.version = pkg.version.trim().to_string();

    // --- id ----------------------------------------------------------------
    if pkg.id.is_empty() {
        errors.push("id must not be empty".to_string());
    } else if !is_valid_id(&pkg.id) {
        errors.push(format!(
            "invalid id '{}': must be a non-empty ASCII lowercase slug matching [a-z0-9][a-z0-9._-]*",
            pkg.id
        ));
    }

    // --- name --------------------------------------------------------------
    if pkg.name.is_empty() {
        errors.push("name must not be empty".to_string());
    }

    // --- category ----------------------------------------------------------
    if pkg.category.is_empty() {
        errors.push("category must not be empty".to_string());
    }

    // --- tags --------------------------------------------------------------
    // Trim, reject empty, validate lowercase slug, dedupe preserving order.
    let mut seen = std::collections::HashSet::new();
    let mut deduped: Vec<String> = Vec::new();
    for tag in &pkg.tags {
        let trimmed = tag.trim().to_string();
        if trimmed.is_empty() {
            errors.push("tags must not contain empty values".to_string());
            continue;
        }
        if !is_valid_id(&trimmed) {
            errors.push(format!(
                "invalid tag '{}': must be a non-empty ASCII lowercase slug",
                trimmed
            ));
            continue;
        }
        if seen.insert(trimmed.clone()) {
            deduped.push(trimmed);
        }
    }
    pkg.tags = deduped;

    // --- version -----------------------------------------------------------
    if semver::Version::parse(&pkg.version).is_err() {
        errors.push(format!(
            "invalid version '{}': must be valid SemVer",
            pkg.version
        ));
    }

    // content is not trimmed (stored as written), but check non-empty.
    if pkg.content.trim().is_empty() {
        errors.push("content must not be empty".to_string());
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// True when `s` is a non-empty ASCII lowercase slug: starts with `[a-z0-9]`,
/// followed by any combination of `[a-z0-9._-]`.
fn is_valid_id(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '.' | '_' | '-'))
}

/// Attempts to extract unknown field names from a TOML parse error message.
fn extract_unknown_fields(msg: &str) -> Option<Vec<String>> {
    // toml 0.8 error messages for unknown fields look like:
    //   "unknown field `foo`, expected one of ..."
    // We extract field names between backticks that follow "unknown field".
    if !msg.contains("unknown field") {
        return None;
    }
    let mut fields: Vec<String> = Vec::new();
    let parts: Vec<&str> = msg.split('`').collect();
    // After "unknown field " comes a backtick-quoted field name. Grab every
    // other part starting from the one after "unknown field".
    let mut capture = false;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 && parts[i - 1].ends_with("unknown field") {
            capture = true;
        } else if i > 0 && parts[i - 1].ends_with("unknown field ") {
            capture = true;
        }
        if capture && i % 2 == 1 {
            fields.push(part.to_string());
        }
        if i > 0 && i % 2 == 0 {
            capture = false;
        }
    }
    if fields.is_empty() {
        // Fallback: look for backtick-quoted strings after "unknown field"
        let mut iter = msg.split("unknown field");
        iter.next(); // skip before first match
        for segment in iter {
            if let Some(start) = segment.find('`') {
                let after_backtick = &segment[start + 1..];
                if let Some(end) = after_backtick.find('`') {
                    fields.push(after_backtick[..end].to_string());
                }
            }
        }
    }
    if fields.is_empty() {
        None
    } else {
        Some(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill_toml(dir: &Path, content: &str) {
        std::fs::write(dir.join("skill.toml"), content).unwrap();
    }

    fn write_content_md(dir: &Path, content: &str) {
        std::fs::write(dir.join("content.md"), content).unwrap();
    }

    #[test]
    fn valid_local_package_loading() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "my-skill"
name = "My Skill"
type = "skill"
category = "coding"
scope = "user"
version = "0.1.0"
description = "A description"
tags = ["rust", "cli"]
compatibility = "claude"
"#,
        );
        write_content_md(tmp.path(), "# My Skill Content");

        let pkg = load_package_from_dir(tmp.path()).unwrap();
        assert_eq!(pkg.id, "my-skill");
        assert_eq!(pkg.name, "My Skill");
        assert_eq!(pkg.package_type, PackageType::Skill);
        assert_eq!(pkg.category, "coding");
        assert_eq!(pkg.scope, PackageScope::User);
        assert_eq!(pkg.version, "0.1.0");
        assert_eq!(pkg.description, "A description");
        assert_eq!(pkg.tags, vec!["rust", "cli"]);
        assert_eq!(pkg.compatibility, "claude");
        assert_eq!(pkg.content, "# My Skill Content");
    }

    #[test]
    fn loading_with_minimal_optional_fields() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "min-skill"
name = "Min Skill"
type = "skill"
category = "tools"
scope = "both"
version = "2.0.0"
"#,
        );
        write_content_md(tmp.path(), "Some content");

        let pkg = load_package_from_dir(tmp.path()).unwrap();
        assert_eq!(pkg.id, "min-skill");
        assert_eq!(pkg.description, "");
        assert_eq!(pkg.tags, Vec::<String>::new());
        assert_eq!(pkg.compatibility, "");
        assert_eq!(pkg.scope, PackageScope::Both);
    }

    #[test]
    fn missing_skill_toml() {
        let tmp = tempfile::tempdir().unwrap();
        write_content_md(tmp.path(), "content");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::MissingSkillToml));
    }

    #[test]
    fn missing_content_md() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "t"
name = "T"
type = "skill"
category = "c"
scope = "user"
version = "0.1.0"
"#,
        );
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::MissingContentMd));
    }

    #[test]
    fn not_a_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("not-a-dir");
        std::fs::write(&file_path, "hello").unwrap();
        let err = load_package_from_dir(&file_path).unwrap_err();
        assert!(matches!(err, LoadPackageError::NotADirectory));
    }

    #[test]
    fn unsupported_type_for_local_loader() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "my-mcp"
name = "My MCP"
type = "mcp-server"
category = "tools"
scope = "user"
version = "0.1.0"
"#,
        );
        write_content_md(tmp.path(), "content");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::UnsupportedType(_)));
    }

    #[test]
    fn unsupported_scope() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "bad-scope"
name = "Bad"
type = "skill"
category = "c"
scope = "global"
version = "0.1.0"
"#,
        );
        write_content_md(tmp.path(), "content");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::UnsupportedScope(_)));
    }

    #[test]
    fn unknown_manifest_fields() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "extra"
name = "Extra"
type = "skill"
category = "c"
scope = "user"
version = "0.1.0"
unknown_key = "oops"
"#,
        );
        write_content_md(tmp.path(), "content");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::UnknownFields(_)));
        if let LoadPackageError::UnknownFields(fields) = &err {
            assert!(fields.iter().any(|f| f == "unknown_key"));
        }
    }

    #[test]
    fn invalid_id_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "Invalid-ID"
name = "Bad Id"
type = "skill"
category = "c"
scope = "user"
version = "0.1.0"
"#,
        );
        write_content_md(tmp.path(), "content");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::Validation(_)));
        if let LoadPackageError::Validation(errors) = &err {
            assert!(errors.iter().any(|e| e.contains("invalid id")));
        }
    }

    #[test]
    fn invalid_semver_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "badv"
name = "Bad Ver"
type = "skill"
category = "c"
scope = "user"
version = "not-semver"
"#,
        );
        write_content_md(tmp.path(), "content");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::Validation(_)));
        if let LoadPackageError::Validation(errors) = &err {
            assert!(errors.iter().any(|e| e.contains("invalid version")));
        }
    }

    #[test]
    fn empty_content_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        write_skill_toml(
            tmp.path(),
            r#"
id = "emptyc"
name = "Empty Content"
type = "skill"
category = "c"
scope = "user"
version = "0.1.0"
"#,
        );
        write_content_md(tmp.path(), "   \n  \n  ");
        let err = load_package_from_dir(tmp.path()).unwrap_err();
        assert!(matches!(err, LoadPackageError::Validation(_)));
        if let LoadPackageError::Validation(errors) = &err {
            assert!(errors.iter().any(|e| e.contains("content")));
        }
    }

    #[test]
    fn tag_trimming() {
        let mut pkg = Package {
            id: "test".to_string(),
            name: "test".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec!["  leading".to_string(), "trailing  ".to_string()],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "# Test".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        validate_package(&mut pkg).unwrap();
        assert_eq!(pkg.tags, vec!["leading", "trailing"]);
    }

    #[test]
    fn tag_deduplication() {
        let mut pkg = Package {
            id: "test".to_string(),
            name: "test".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec![
                "alpha".to_string(),
                "beta".to_string(),
                "alpha".to_string(),
                "gamma".to_string(),
                "beta".to_string(),
            ],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "# Test".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        validate_package(&mut pkg).unwrap();
        assert_eq!(pkg.tags, vec!["alpha", "beta", "gamma"]);
    }

    #[test]
    fn empty_tags_rejected() {
        let mut pkg = Package {
            id: "test".to_string(),
            name: "test".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec!["ok".to_string(), "   ".to_string()],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "# Test".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("empty")));
        // The valid tag should survive.
        assert_eq!(pkg.tags, vec!["ok"]);
    }

    #[test]
    fn empty_name_rejected() {
        let mut pkg = Package {
            id: "test".to_string(),
            name: "   ".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "content".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("name")));
    }

    #[test]
    fn empty_category_rejected() {
        let mut pkg = Package {
            id: "test".to_string(),
            name: "test".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "  ".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "content".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("category")));
    }

    #[test]
    fn validation_accepts_trimmed_and_normalized_package() {
        let mut pkg = Package {
            id: "  my-pkg  ".to_string(),
            name: "  My Pkg  ".to_string(),
            description: "  ".to_string(),
            package_type: PackageType::Skill,
            category: "  tools  ".to_string(),
            tags: vec!["  rust  ".to_string()],
            scope: PackageScope::Both,
            compatibility: "  >=0.1  ".to_string(),
            version: "1.2.3".to_string(),
            content: "# My Content".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        validate_package(&mut pkg).unwrap();
        assert_eq!(pkg.id, "my-pkg");
        assert_eq!(pkg.name, "My Pkg");
        assert_eq!(pkg.description, "");
        assert_eq!(pkg.category, "tools");
        assert_eq!(pkg.compatibility, ">=0.1");
        assert_eq!(pkg.tags, vec!["rust"]);
    }

    #[test]
    fn empty_id_rejected() {
        let mut pkg = Package {
            id: "  ".to_string(),
            name: "x".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "c".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("id")));
    }

    #[test]
    fn leading_dot_in_id_rejected() {
        let mut pkg = Package {
            id: ".bad".to_string(),
            name: "x".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "c".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("invalid id")));
    }

    #[test]
    fn uppercase_in_id_rejected() {
        let mut pkg = Package {
            id: "MyPkg".to_string(),
            name: "x".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "1.0.0".to_string(),
            content: "c".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("invalid id")));
    }

    #[test]
    fn version_trimmed_before_semver_validation() {
        let mut pkg = Package {
            id: "test".to_string(),
            name: "test".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec![],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "  1.2.3  ".to_string(),
            content: "# Test".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        validate_package(&mut pkg).unwrap();
        assert_eq!(pkg.version, "1.2.3");
    }

    #[test]
    fn shared_validation_catches_invalid_package_json_shape() {
        // Simulate what would come from a POST /api/packages with bad data.
        let mut pkg = Package {
            id: "test".to_string(),
            name: "test".to_string(),
            description: "".to_string(),
            package_type: PackageType::Skill,
            category: "c".to_string(),
            tags: vec!["".to_string()],
            scope: PackageScope::User,
            compatibility: "".to_string(),
            version: "abc".to_string(), // invalid SemVer
            content: "ok".to_string(),
            status: PackageStatus::Draft,
            published_at: None,
            upstream: None,
        };
        let err = validate_package(&mut pkg).unwrap_err();
        assert!(err.iter().any(|e| e.contains("version")));
    }
}
