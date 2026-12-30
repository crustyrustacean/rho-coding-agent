//! Opt-in MCP tools with a shared client per server and per-call approval.

mod adapter;
pub use adapter::register_configured;

mod config;
mod discovery;
#[cfg(test)]
mod tests;

pub use config::{Server, configured_servers};
pub use discovery::{Descriptor, discover};

/// Safe diagnostics: never echo raw TOML, remote content or request URLs.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// Invalid or unreadable user settings.
    #[error("invalid or unreadable user MCP configuration")]
    Configuration,
    /// Server connection or protocol failure.
    #[error("MCP discovery failed")]
    Discovery,
    /// The discovery deadline expired.
    #[error("MCP discovery timed out")]
    Timeout,
    /// The server did not supply an unambiguous, bounded set of selected tools.
    #[error("invalid or incomplete MCP tool list")]
    InvalidTools,
}
