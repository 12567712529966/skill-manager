//! Canonical package model shared by storage, CLI, and server.

use std::fmt;
use std::str::FromStr;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

/// The kind of installable package. Only `Skill` has full MVP behavior;
/// `McpServer` is representable so metadata/search can use it in a later slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PackageType {
    Skill,
    McpServer,
}

impl fmt::Display for PackageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageType::Skill => write!(f, "skill"),
            PackageType::McpServer => write!(f, "mcp-server"),
        }
    }
}

impl FromStr for PackageType {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "skill" => Ok(PackageType::Skill),
            "mcp-server" => Ok(PackageType::McpServer),
            other => Err(anyhow!("unknown package type: {other}")),
        }
    }
}

/// Where a package is available: user-level, project-level, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageScope {
    User,
    Project,
    Both,
}

impl fmt::Display for PackageScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageScope::User => write!(f, "user"),
            PackageScope::Project => write!(f, "project"),
            PackageScope::Both => write!(f, "both"),
        }
    }
}

impl FromStr for PackageScope {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "user" => Ok(PackageScope::User),
            "project" => Ok(PackageScope::Project),
            "both" => Ok(PackageScope::Both),
            other => Err(anyhow!("unknown package scope: {other}")),
        }
    }
}

/// Package lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PackageStatus {
    #[default]
    Draft,
    Published,
}

impl fmt::Display for PackageStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageStatus::Draft => write!(f, "draft"),
            PackageStatus::Published => write!(f, "published"),
        }
    }
}

impl FromStr for PackageStatus {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "draft" => Ok(PackageStatus::Draft),
            "published" => Ok(PackageStatus::Published),
            other => Err(anyhow!("unknown package status: {other}")),
        }
    }
}

/// A canonical installable package. Stored in the local registry and served to
/// the CLI and HTTP API. Fields align with the MVP required package fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(rename = "type")]
    pub package_type: PackageType,
    pub category: String,
    pub tags: Vec<String>,
    pub scope: PackageScope,
    pub compatibility: String,
    pub version: String,
    pub content: String,
    #[serde(default)]
    pub status: PackageStatus,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub upstream: Option<Upstream>,
}

/// Immutable snapshot created when a package version is published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageVersion {
    pub package_id: String,
    pub version: String,
    pub package: Package,
    pub published_at: String,
}

/// Metadata about the source used to install a package into the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upstream {
    pub source: String,
    pub kind: String,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    pub imported_at: String,
}
