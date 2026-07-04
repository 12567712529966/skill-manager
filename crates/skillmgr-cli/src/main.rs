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
    /// Start the local HTTP API server on a loopback address.
    Serve {
        /// Address to bind, e.g. `127.0.0.1:8080`.
        #[arg(long, default_value = "127.0.0.1:8080")]
        addr: String,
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
        Command::Serve { addr } => {
            server::serve(&data_dir, &addr).await?;
        }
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
    }
    Ok(())
}
