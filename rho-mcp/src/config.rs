//! Read only the user's configuration, never the merged project configuration.
use crate::Error;
use reqwest::Url;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

/// A validated, explicitly enabled remote server. No credential support yet.
pub struct Server {
    /// User-selected namespace.
    pub(crate) name: String,
    /// Exact HTTPS endpoint, including any tool-selection query.
    pub(crate) url: Url,
    /// Exact remote names, not patterns.
    pub(crate) allowed: BTreeSet<String>,
    /// Bound the entire initialization and discovery exchange.
    pub(crate) deadline: Duration,
}

impl Server {
    /// Local label suitable for reporting which server failed.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Only deserialize the MCP subtree of the user file.
#[derive(Deserialize)]
struct File {
    /// Absent means no connections.
    mcp: Option<Settings>,
    /// Preserve explicit user denials even if project settings override approval.
    #[serde(default)]
    approval: rho_core::ApprovalConfig,
}

/// Global opt-in and connection defaults.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Require explicit opt-in at both levels.
    #[serde(default)]
    enabled: bool,
    /// Total deadline per server.
    startup_timeout_secs: Option<u64>,
    /// Deterministic server ordering.
    #[serde(default)]
    servers: BTreeMap<String, Entry>,
}

/// Supported fields for the anonymous HTTP pilot.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    /// Disabled unless explicitly enabled.
    #[serde(default)]
    enabled: bool,
    /// Remote endpoint.
    url: String,
    /// Reject duplicates rather than silently coalescing names.
    allowed_tools: Vec<String>,
}

/// Load enabled servers from `~/.rho/config.toml`. Never fall back to the CWD.
/// Missing home or missing file disables MCP. This performs no network I/O.
///
/// # Errors
/// Returns a redacted error for invalid settings or unreadable files.
pub fn configured_servers() -> Result<Vec<Server>, Error> {
    let Some(home) = std::env::home_dir().filter(|p| p.is_absolute()) else {
        return Ok(vec![]);
    };
    load(&home)
}

/// Keep the location injectable for tests without changing process state.
pub(crate) fn load(home: &Path) -> Result<Vec<Server>, Error> {
    let text = match std::fs::read_to_string(home.join(".rho/config.toml")) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(Error::Configuration),
    };
    parse(&text)
}

/// Reserve double underscores for the namespace separator.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("__")
        && !name.starts_with('_')
        && !name.ends_with('_')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

/// Fail closed on ambiguous configuration, even when the host otherwise loads.
pub(crate) fn parse(text: &str) -> Result<Vec<Server>, Error> {
    let file: File = toml::from_str(text).map_err(|_| Error::Configuration)?;
    let Some(settings) = file.mcp.filter(|s| s.enabled) else {
        return Ok(vec![]);
    };
    let seconds = settings.startup_timeout_secs.unwrap_or(10);
    if !(1..=60).contains(&seconds) || settings.servers.len() > 16 {
        return Err(Error::Configuration);
    }
    let mut servers = Vec::new();
    for (name, entry) in settings.servers {
        if !entry.enabled {
            continue;
        }
        let url = Url::parse(&entry.url).map_err(|_| Error::Configuration)?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || !valid_name(&name)
            || !(1..=16).contains(&entry.allowed_tools.len())
        {
            return Err(Error::Configuration);
        }
        let mut allowed = BTreeSet::new();
        for tool in entry.allowed_tools {
            if file.approval.per_tool.get(&format!("mcp_{name}__{tool}"))
                == Some(&rho_core::ApprovalAction::Deny)
            {
                continue;
            }
            if !valid_name(&tool) || name.len() + tool.len() + 6 > 64 || !allowed.insert(tool) {
                return Err(Error::Configuration);
            }
        }
        if allowed.is_empty() {
            continue;
        }
        servers.push(Server {
            name,
            url,
            allowed,
            deadline: Duration::from_secs(seconds),
        });
    }
    Ok(servers)
}
