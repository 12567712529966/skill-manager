//! Settings model and read/write for `config.toml`.
//!
//! Settings are independent from SQLite init. Missing `config.toml`
//! returns default empty settings, not an error. Writing settings
//! creates the data dir if needed but does not initialize the database.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Path to `config.toml` within the data directory.
pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("config.toml")
}

/// Export target paths for agent clients.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportTargets {
    pub codex: Option<String>,
    pub claude: Option<String>,
}

impl Default for ExportTargets {
    fn default() -> Self {
        ExportTargets {
            codex: None,
            claude: None,
        }
    }
}

/// Registry settings persisted to `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    #[serde(default)]
    pub export_targets: ExportTargets,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            export_targets: ExportTargets::default(),
        }
    }
}

/// A suggested export target path discovered on the local machine.
///
/// Discovery is advisory only: sync still writes only to paths explicitly saved
/// in settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetSuggestion {
    pub target: String,
    pub path: String,
    pub exists: bool,
}

/// Suggested export target paths grouped by supported agent client.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TargetDiscovery {
    pub suggestions: Vec<TargetSuggestion>,
}

/// Errors returned by `validate_settings` and `write_settings`.
#[derive(Debug)]
pub enum SettingsError {
    /// A target path is empty or whitespace-only.
    EmptyTargetPath { target: String },
    /// I/O error.
    Io(std::io::Error),
    /// TOML serialization failed.
    TomlSerialize(String),
    /// TOML deserialization failed.
    TomlDeserialize(String),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsError::EmptyTargetPath { target } => {
                write!(f, "export target '{target}' path must not be empty")
            }
            SettingsError::Io(e) => write!(f, "i/o error: {e}"),
            SettingsError::TomlSerialize(msg) => write!(f, "failed to serialize settings: {msg}"),
            SettingsError::TomlDeserialize(msg) => {
                write!(f, "failed to deserialize settings: {msg}")
            }
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SettingsError::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// Reads settings from `config.toml` in `data_dir`. Returns defaults when the
/// file does not exist.
pub fn read_settings(data_dir: &Path) -> Result<Settings, SettingsError> {
    let path = config_path(data_dir);
    if !path.exists() {
        return Ok(Settings::default());
    }
    let contents = std::fs::read_to_string(&path).map_err(SettingsError::Io)?;
    toml::from_str(&contents).map_err(|e| SettingsError::TomlDeserialize(e.to_string()))
}

/// Validates and trims settings. Rejects empty/whitespace target paths.
pub fn validate_settings(settings: &mut Settings) -> Result<(), SettingsError> {
    if let Some(ref codex) = settings.export_targets.codex {
        let trimmed = codex.trim().to_string();
        if trimmed.is_empty() {
            return Err(SettingsError::EmptyTargetPath {
                target: "codex".to_string(),
            });
        }
        settings.export_targets.codex = Some(trimmed);
    }
    if let Some(ref claude) = settings.export_targets.claude {
        let trimmed = claude.trim().to_string();
        if trimmed.is_empty() {
            return Err(SettingsError::EmptyTargetPath {
                target: "claude".to_string(),
            });
        }
        settings.export_targets.claude = Some(trimmed);
    }
    Ok(())
}

/// Writes settings to `config.toml`. Creates the data directory if it does not
/// exist. Does not initialize SQLite.
///
/// Validates the settings before persisting so that every write path enforces
/// the same validation rules.
pub fn write_settings(data_dir: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let mut normalized = settings.clone();
    validate_settings(&mut normalized)?;
    std::fs::create_dir_all(data_dir).map_err(SettingsError::Io)?;
    let contents = toml::to_string_pretty(&normalized)
        .map_err(|e| SettingsError::TomlSerialize(e.to_string()))?;
    std::fs::write(config_path(data_dir), contents).map_err(SettingsError::Io)?;
    Ok(())
}

/// Discovers likely Codex and Claude skill export directories.
///
/// This does not mutate settings and deliberately returns suggestions only.
/// Callers must explicitly persist a path before sync/adopt can write to it.
pub fn discover_export_targets() -> TargetDiscovery {
    discover_export_targets_from_env(
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
    )
}

fn discover_export_targets_from_env(
    home: Option<PathBuf>,
    xdg_config_home: Option<PathBuf>,
) -> TargetDiscovery {
    let mut suggestions = Vec::new();
    let mut seen = HashSet::new();

    if let Some(home) = home {
        add_suggestion(
            &mut suggestions,
            &mut seen,
            "codex",
            home.join(".codex").join("skills"),
        );
        add_suggestion(
            &mut suggestions,
            &mut seen,
            "claude",
            home.join(".claude").join("skills"),
        );
        add_suggestion(
            &mut suggestions,
            &mut seen,
            "claude",
            home.join("Library")
                .join("Application Support")
                .join("Claude")
                .join("skills"),
        );

        if xdg_config_home.is_none() {
            add_suggestion(
                &mut suggestions,
                &mut seen,
                "codex",
                home.join(".config").join("codex").join("skills"),
            );
            add_suggestion(
                &mut suggestions,
                &mut seen,
                "claude",
                home.join(".config").join("claude").join("skills"),
            );
        }
    }

    if let Some(xdg) = xdg_config_home {
        add_suggestion(
            &mut suggestions,
            &mut seen,
            "codex",
            xdg.join("codex").join("skills"),
        );
        add_suggestion(
            &mut suggestions,
            &mut seen,
            "claude",
            xdg.join("claude").join("skills"),
        );
    }

    TargetDiscovery { suggestions }
}

fn add_suggestion(
    suggestions: &mut Vec<TargetSuggestion>,
    seen: &mut HashSet<(String, String)>,
    target: &str,
    path: PathBuf,
) {
    let path_string = path.display().to_string();
    let key = (target.to_string(), path_string.clone());
    if seen.insert(key) {
        suggestions.push(TargetSuggestion {
            target: target.to_string(),
            exists: path.is_dir(),
            path: path_string,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_config_returns_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = read_settings(tmp.path()).unwrap();
        assert_eq!(settings.export_targets.codex, None);
        assert_eq!(settings.export_targets.claude, None);
    }

    #[test]
    fn write_read_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings {
            export_targets: ExportTargets {
                codex: Some("/tmp/codex".to_string()),
                claude: Some("/tmp/claude".to_string()),
            },
        };
        write_settings(tmp.path(), &settings).unwrap();
        let read = read_settings(tmp.path()).unwrap();
        assert_eq!(read.export_targets.codex.as_deref(), Some("/tmp/codex"));
        assert_eq!(read.export_targets.claude.as_deref(), Some("/tmp/claude"));
    }

    #[test]
    fn write_creates_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("nested").join("sub");
        assert!(!dir.exists());

        write_settings(&dir, &Settings::default()).unwrap();
        assert!(dir.exists());
        assert!(config_path(&dir).exists());
    }

    #[test]
    fn partial_target_update() {
        let tmp = tempfile::tempdir().unwrap();
        write_settings(
            tmp.path(),
            &Settings {
                export_targets: ExportTargets {
                    codex: Some("/c".to_string()),
                    claude: None,
                },
            },
        )
        .unwrap();

        // Update only claude.
        write_settings(
            tmp.path(),
            &Settings {
                export_targets: ExportTargets {
                    codex: Some("/c".to_string()),
                    claude: Some("/d".to_string()),
                },
            },
        )
        .unwrap();

        let read = read_settings(tmp.path()).unwrap();
        assert_eq!(read.export_targets.codex.as_deref(), Some("/c"));
        assert_eq!(read.export_targets.claude.as_deref(), Some("/d"));
    }

    #[test]
    fn clear_target() {
        let tmp = tempfile::tempdir().unwrap();
        write_settings(
            tmp.path(),
            &Settings {
                export_targets: ExportTargets {
                    codex: Some("/c".to_string()),
                    claude: Some("/d".to_string()),
                },
            },
        )
        .unwrap();

        write_settings(
            tmp.path(),
            &Settings {
                export_targets: ExportTargets {
                    codex: None,
                    claude: Some("/d".to_string()),
                },
            },
        )
        .unwrap();

        let read = read_settings(tmp.path()).unwrap();
        assert_eq!(read.export_targets.codex, None);
        assert_eq!(read.export_targets.claude.as_deref(), Some("/d"));
    }

    #[test]
    fn empty_target_path_rejected() {
        let mut settings = Settings {
            export_targets: ExportTargets {
                codex: Some("   ".to_string()),
                claude: None,
            },
        };
        let err = validate_settings(&mut settings).unwrap_err();
        assert!(matches!(err, SettingsError::EmptyTargetPath { .. }));
    }

    #[test]
    fn whitespace_around_path_trimmed() {
        let mut settings = Settings {
            export_targets: ExportTargets {
                codex: Some("  /padded/path  ".to_string()),
                claude: None,
            },
        };
        validate_settings(&mut settings).unwrap();
        assert_eq!(
            settings.export_targets.codex.as_deref(),
            Some("/padded/path")
        );
    }

    #[test]
    fn write_settings_does_not_create_sqlite() {
        let tmp = tempfile::tempdir().unwrap();
        write_settings(tmp.path(), &Settings::default()).unwrap();
        // config.toml exists but registry.sqlite should not.
        assert!(config_path(tmp.path()).exists());
        assert!(!tmp.path().join("registry.sqlite").exists());
    }

    #[test]
    fn write_settings_rejects_empty_target_path() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings {
            export_targets: ExportTargets {
                codex: Some("   ".to_string()),
                claude: None,
            },
        };
        let err = write_settings(tmp.path(), &settings).unwrap_err();
        assert!(matches!(err, SettingsError::EmptyTargetPath { .. }));
        // No config.toml should have been written.
        assert!(!config_path(tmp.path()).exists());
    }

    #[test]
    fn write_settings_trims_before_persisting() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings {
            export_targets: ExportTargets {
                codex: None,
                claude: Some("  /my/path  ".to_string()),
            },
        };
        write_settings(tmp.path(), &settings).unwrap();

        let read = read_settings(tmp.path()).unwrap();
        assert_eq!(read.export_targets.claude.as_deref(), Some("/my/path"));
    }

    #[test]
    fn discover_export_targets_marks_existing_candidates() {
        let tmp = tempfile::tempdir().unwrap();
        let codex = tmp.path().join(".codex").join("skills");
        std::fs::create_dir_all(&codex).unwrap();

        let discovery = discover_export_targets_from_env(Some(tmp.path().to_path_buf()), None);

        assert!(discovery.suggestions.iter().any(|suggestion| {
            suggestion.target == "codex"
                && suggestion.path == codex.display().to_string()
                && suggestion.exists
        }));
        assert!(discovery
            .suggestions
            .iter()
            .any(|suggestion| suggestion.target == "claude"));
    }

    #[test]
    fn discover_export_targets_uses_xdg_config_home_when_present() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let xdg = tmp.path().join("xdg");
        let codex = xdg.join("codex").join("skills");
        std::fs::create_dir_all(&codex).unwrap();

        let discovery = discover_export_targets_from_env(Some(home), Some(xdg.clone()));

        assert!(discovery.suggestions.iter().any(|suggestion| {
            suggestion.target == "codex"
                && suggestion.path == codex.display().to_string()
                && suggestion.exists
        }));
        assert!(!discovery
            .suggestions
            .iter()
            .any(|suggestion| suggestion.path.ends_with(".config/codex/skills")));
    }
}
