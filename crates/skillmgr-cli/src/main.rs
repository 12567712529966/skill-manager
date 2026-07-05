use std::path::PathBuf;

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use skillmgr_core as core;
use skillmgr_server as server;

#[derive(Parser)]
#[command(name = "skillmgr", version, about = "Agent Skill Registry")]
struct Cli {
    /// Override the skillmgr data directory (defaults to the platform app data dir).
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize the local registry data directory and database.
    Init,
    /// Report the current state of the local registry.
    Status,
    /// Start the HTTP API server on a loopback address.
    Serve {
        /// Address to bind, e.g. `127.0.0.1:8080`.
        #[arg(long, default_value = "127.0.0.1:8080")]
        addr: String,
        /// Serving mode: 'local' (default) or 'cloud'.
        /// In cloud mode the auth token is read from the SKILLMGR_TOKEN
        /// environment variable.
        #[arg(long, default_value = "local")]
        mode: String,
    },
    /// List packages in the local registry.
    List,
    /// Show details for a package by id.
    Show { id: String },
    /// Add a local canonical package directory.
    Add {
        /// Path to a directory containing skill.toml and content.md.
        path: PathBuf,
    },
    /// Install a package source into the local registry.
    Install {
        /// Source path or GitHub/Git URL containing skill.toml and content.md.
        source: PathBuf,
    },
    /// Publish a draft package by id.
    Publish {
        /// Package id to publish.
        id: String,
    },
    /// Search published packages by keyword.
    Search {
        /// Search query.
        query: String,
    },
    /// Sync published skills to configured export targets.
    Sync,
    /// Adopt existing local SKILL.md files from configured export targets.
    Adopt,
    /// Show or update settings.
    Settings {
        #[command(subcommand)]
        action: Option<SettingsAction>,
    },
    /// Manage cloud registry pull configuration and pull published skills.
    Cloud {
        #[command(subcommand)]
        action: CloudAction,
    },
}

#[derive(Subcommand)]
enum CloudAction {
    /// Pull published skills from the authoritative registry.
    Pull {
        /// Override the server URL from pull config.
        #[arg(long)]
        server_url: Option<String>,
        /// API token for authentication (overrides pull config and SKILLMGR_TOKEN env var).
        #[arg(long)]
        token: Option<String>,
        /// Limit pull to a single export target (codex or claude).
        #[arg(long)]
        target: Option<String>,
        /// Report what would change without writing files or updating manifest.
        #[arg(long)]
        dry_run: bool,
        /// Output machine-readable JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },
    /// Manage machine-local pull configuration.
    Config {
        #[command(subcommand)]
        action: Option<CloudConfigAction>,
    },
}

#[derive(Subcommand)]
enum CloudConfigAction {
    /// Set the cloud registry server URL.
    SetServer { url: String },
    /// Set the API token for authentication.
    SetToken { token: String },
    /// Clear the stored API token.
    ClearToken,
    /// Set an export target path for cloud pull.
    SetTarget {
        /// Target name: codex or claude.
        target: String,
        /// Path to the export directory.
        path: PathBuf,
    },
    /// Clear an export target path for cloud pull.
    ClearTarget {
        /// Target name: codex or claude.
        target: String,
    },
}

#[derive(Subcommand)]
enum SettingsAction {
    /// Set an export target path.
    SetTarget {
        /// Target name: codex or claude.
        target: String,
        /// Path to the export directory.
        path: PathBuf,
    },
    /// Clear an export target path.
    ClearTarget {
        /// Target name: codex or claude.
        target: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let data_dir = cli
        .data_dir
        .clone()
        .or_else(core::app_data_dir)
        .ok_or_else(|| {
            anyhow!("could not determine platform application data directory; pass --data-dir")
        })?;

    match cli.command {
        Command::Init => {
            core::init(&data_dir).await?;
            println!("Initialized skillmgr registry at {}", data_dir.display());
        }
        Command::Status => {
            let status = core::status(&data_dir).await?;
            println!("data_dir:                {}", status.data_dir);
            println!("initialized:             {}", status.initialized);
            println!("package_count:           {}", status.package_count);
            println!("sync_manifest_exists:    {}", status.sync_manifest_exists);
            println!("managed_file_count:      {}", status.managed_file_count);
            println!(
                "unmanaged_conflict_count:{}",
                status.unmanaged_conflict_count
            );
        }
        Command::Serve { addr, mode } => match mode.to_lowercase().as_str() {
            "cloud" => {
                let token = std::env::var("SKILLMGR_TOKEN").ok();
                if token.is_none() {
                    eprintln!(
                        "warning: SKILLMGR_TOKEN not set; cloud mode will start without auth"
                    );
                }
                server::serve_with_config(
                    server::ServerConfig {
                        data_dir,
                        mode: server::ServerMode::Cloud,
                        token,
                    },
                    &addr,
                )
                .await?;
            }
            "local" => {
                server::serve(&data_dir, &addr).await?;
            }
            other => anyhow::bail!("unknown serve mode '{other}'; expected 'local' or 'cloud'"),
        },
        Command::List => {
            let packages = core::list_packages(&data_dir).await?;
            println!("{}", serde_json::to_string_pretty(&packages)?);
        }
        Command::Show { id } => {
            let package = core::get_package(&data_dir, &id)
                .await?
                .ok_or_else(|| anyhow!("package '{id}' not found"))?;
            println!("{}", serde_json::to_string_pretty(&package)?);
        }
        Command::Add { path } => {
            let mut pkg = core::load_package_from_dir(&path).map_err(|e| anyhow!("{e}"))?;
            core::create_package(&data_dir, &mut pkg)
                .await
                .map_err(|e| anyhow!("{e}"))?;
            println!("Added draft package {} ({})", pkg.id, pkg.version);
        }
        Command::Install { source } => {
            let source = source.display().to_string();
            let result = core::install_package(&data_dir, &source)
                .await
                .map_err(|e| anyhow!("{e}"))?;
            if !result.packages.is_empty() {
                println!(
                    "Imported {} package(s) from compatibility source {}",
                    result.packages.len(),
                    source
                );
                for pkg in &result.packages {
                    println!("  {} ({})", pkg.id, pkg.version);
                }
                for skip in &result.skipped {
                    println!("  skipped {}: {}", skip.id, skip.reason);
                }
            } else if let Some(pkg) = &result.package {
                println!(
                    "Installed draft package {} ({}) from {}",
                    pkg.id, pkg.version, source
                );
                if let Some(ref snap) = result.snapshot_path {
                    println!("snapshot: {}", snap);
                }
            }
        }
        Command::Publish { id } => {
            let pkg = core::publish_package(&data_dir, &id)
                .await
                .map_err(|e| anyhow!("{e}"))?
                .ok_or_else(|| anyhow!("package '{id}' not found"))?;
            println!("Published package {} ({})", pkg.id, pkg.version);
        }
        Command::Search { query } => {
            let results = core::search_packages(&data_dir, &query)
                .await
                .map_err(|e| anyhow!("{e}"))?;
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        Command::Sync => {
            let report = core::sync_packages(&data_dir)
                .await
                .map_err(|e| anyhow!("{e}"))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Adopt => {
            let report = core::adopt_skills(&data_dir)
                .await
                .map_err(|e| anyhow!("{e}"))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Settings { action } => {
            if let Some(cmd) = action {
                match cmd {
                    SettingsAction::SetTarget { target, path } => {
                        let target_lower = target.to_lowercase();
                        let mut settings =
                            core::read_settings(&data_dir).map_err(|e| anyhow!("{e}"))?;
                        match target_lower.as_str() {
                            "codex" => {
                                settings.export_targets.codex = Some(path.display().to_string())
                            }
                            "claude" => {
                                settings.export_targets.claude = Some(path.display().to_string())
                            }
                            other => anyhow::bail!(
                                "unknown target '{other}'; expected 'codex' or 'claude'"
                            ),
                        }
                        core::validate_settings(&mut settings).map_err(|e| anyhow!("{e}"))?;
                        core::write_settings(&data_dir, &settings).map_err(|e| anyhow!("{e}"))?;
                        println!("{}", serde_json::to_string_pretty(&settings)?);
                    }
                    SettingsAction::ClearTarget { target } => {
                        let target_lower = target.to_lowercase();
                        let mut settings =
                            core::read_settings(&data_dir).map_err(|e| anyhow!("{e}"))?;
                        match target_lower.as_str() {
                            "codex" => settings.export_targets.codex = None,
                            "claude" => settings.export_targets.claude = None,
                            other => anyhow::bail!(
                                "unknown target '{other}'; expected 'codex' or 'claude'"
                            ),
                        }
                        core::write_settings(&data_dir, &settings).map_err(|e| anyhow!("{e}"))?;
                        println!("{}", serde_json::to_string_pretty(&settings)?);
                    }
                }
            } else {
                let settings = core::read_settings(&data_dir).map_err(|e| anyhow!("{e}"))?;
                println!("{}", serde_json::to_string_pretty(&settings)?);
            }
        }
        Command::Cloud { action } => match action {
            CloudAction::Pull {
                server_url,
                token,
                target,
                dry_run,
                json,
            } => {
                // Resolve config: start from pull-config.toml, then apply CLI overrides.
                let mut config = core::read_pull_config(&data_dir).map_err(|e| anyhow!("{e}"))?;

                if let Some(url) = server_url {
                    config.server_url = url;
                }

                // Token resolution: CLI flag > SKILLMGR_TOKEN env var > pull config.
                if let Some(t) = token {
                    config.token = Some(t);
                } else if config.token.is_none() {
                    config.token = std::env::var("SKILLMGR_TOKEN").ok();
                }

                // Validate target limit.
                let limit_target: Option<&str> = match target.as_deref() {
                    Some("codex") | Some("claude") => target.as_deref(),
                    Some(other) => {
                        anyhow::bail!("unknown target '{other}'; expected 'codex' or 'claude'")
                    }
                    None => None,
                };

                let report = core::cloud_pull(&data_dir, &config, limit_target, dry_run)
                    .await
                    .map_err(|e| anyhow!("{e}"))?;

                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    print_pull_report(&report, &config.server_url, dry_run);
                }
            }
            CloudAction::Config { action } => {
                // Read existing config or start with defaults.
                let mut config =
                    core::read_pull_config(&data_dir).unwrap_or_else(|_| core::PullConfig {
                        server_url: String::new(),
                        token: None,
                        export_targets: core::ExportTargets::default(),
                    });

                if let Some(cmd) = action {
                    match cmd {
                        CloudConfigAction::SetServer { url } => {
                            config.server_url = url.trim().to_string();
                            if config.server_url.is_empty() {
                                anyhow::bail!("server URL must not be empty");
                            }
                            core::write_pull_config(&data_dir, &config)
                                .map_err(|e| anyhow!("{e}"))?;
                            println!("{}", serde_json::to_string_pretty(&config)?);
                        }
                        CloudConfigAction::SetToken { token } => {
                            let trimmed = token.trim().to_string();
                            config.token = if trimmed.is_empty() {
                                None
                            } else {
                                Some(trimmed)
                            };
                            core::write_pull_config(&data_dir, &config)
                                .map_err(|e| anyhow!("{e}"))?;
                            println!("{}", serde_json::to_string_pretty(&config)?);
                        }
                        CloudConfigAction::ClearToken => {
                            config.token = None;
                            core::write_pull_config(&data_dir, &config)
                                .map_err(|e| anyhow!("{e}"))?;
                            println!("{}", serde_json::to_string_pretty(&config)?);
                        }
                        CloudConfigAction::SetTarget { target, path } => {
                            let target_lower = target.to_lowercase();
                            match target_lower.as_str() {
                                "codex" => {
                                    config.export_targets.codex = Some(path.display().to_string())
                                }
                                "claude" => {
                                    config.export_targets.claude = Some(path.display().to_string())
                                }
                                other => anyhow::bail!(
                                    "unknown target '{other}'; expected 'codex' or 'claude'"
                                ),
                            }
                            core::write_pull_config(&data_dir, &config)
                                .map_err(|e| anyhow!("{e}"))?;
                            println!("{}", serde_json::to_string_pretty(&config)?);
                        }
                        CloudConfigAction::ClearTarget { target } => {
                            let target_lower = target.to_lowercase();
                            match target_lower.as_str() {
                                "codex" => config.export_targets.codex = None,
                                "claude" => config.export_targets.claude = None,
                                other => anyhow::bail!(
                                    "unknown target '{other}'; expected 'codex' or 'claude'"
                                ),
                            }
                            core::write_pull_config(&data_dir, &config)
                                .map_err(|e| anyhow!("{e}"))?;
                            println!("{}", serde_json::to_string_pretty(&config)?);
                        }
                    }
                } else {
                    // Show current config.
                    match core::read_pull_config(&data_dir) {
                        Ok(config) => {
                            println!("{}", serde_json::to_string_pretty(&config)?);
                        }
                        Err(core::PullConfigError::MissingConfig { .. }) => {
                            println!("No pull configuration found. Configure with:");
                            println!("  skillmgr cloud config set-server <url>");
                            println!("  skillmgr cloud config set-token <token>");
                            println!("  skillmgr cloud config set-target <codex|claude> <path>");
                        }
                        Err(e) => return Err(anyhow!("{e}")),
                    }
                }
            }
        },
    }
    Ok(())
}

fn print_pull_report(report: &core::PullReport, server_url: &str, dry_run: bool) {
    let label = if dry_run {
        "Cloud pull (dry-run)"
    } else {
        "Cloud pull"
    };
    println!("{label} from {server_url}");
    if report.is_empty() {
        println!("  No changes.");
        return;
    }
    if !report.added.is_empty() {
        println!("  Added: {}", report.added.len());
        for entry in &report.added {
            println!(
                "    [{target}] {id} ({version}) -> {path}",
                target = entry.target,
                id = entry.package_id,
                version = entry.version,
                path = entry.path
            );
        }
    }
    if !report.updated.is_empty() {
        println!("  Updated: {}", report.updated.len());
        for entry in &report.updated {
            println!(
                "    [{target}] {id} ({version}) -> {path}",
                target = entry.target,
                id = entry.package_id,
                version = entry.version,
                path = entry.path
            );
        }
    }
    if !report.unchanged.is_empty() {
        println!("  Unchanged: {}", report.unchanged.len());
    }
    if !report.removed.is_empty() {
        println!("  Removed: {}", report.removed.len());
        for entry in &report.removed {
            println!(
                "    [{target}] {id} -> {path}",
                target = entry.target,
                id = entry.package_id,
                path = entry.path
            );
        }
    }
    if !report.skipped_conflicts.is_empty() {
        println!("  Skipped (conflict): {}", report.skipped_conflicts.len());
        for conflict in &report.skipped_conflicts {
            println!(
                "    [{target}] {id}: {reason}",
                target = conflict.target,
                id = conflict.package_id,
                reason = conflict.reason
            );
        }
    }
    if !report.errors.is_empty() {
        println!("  Errors: {}", report.errors.len());
        for err in &report.errors {
            if let Some(ref id) = err.package_id {
                println!("    [{id}]: {msg}", msg = err.message);
            } else {
                println!("    {msg}", msg = err.message);
            }
        }
    }
}
