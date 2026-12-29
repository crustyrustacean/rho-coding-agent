//! CLI argument parsing for `rho`.

use clap::Parser;
use std::path::PathBuf;

/// rho — a local coding agent (headless RPC mode).
#[derive(Debug, Parser)]
#[command(version, about)]
#[allow(clippy::struct_excessive_bools)]
pub struct Cli {
    /// Model identifier.
    ///
    /// If omitted, rho checks configuration, then `RHO_MODEL`, then the
    /// built-in `OpenRouter` default.
    #[arg(short, long)]
    pub model: Option<String>,

    /// Use only local Ollama on localhost:11434. With one installed model,
    /// select it automatically; otherwise pass --model NAME:TAG.
    #[arg(long, conflicts_with_all = ["endpoint", "api_key_env"])]
    pub ollama: bool,

    /// System prompt (overrides the bundled base prompt and context files).
    #[arg(short, long)]
    pub system: Option<String>,

    /// Use a compact system prompt suitable for models with small context
    /// windows (e.g. 4K tokens). The full prompt (~2,000 tokens) plus tool
    /// schemas and context files may exceed the context length of smaller
    /// models. This flag swaps the full prompt for a minimal version (~100
    /// tokens) that preserves core identity and safety rules.
    #[arg(long)]
    pub compact: bool,

    /// Project root / sandbox root (defaults to auto-detected project root).
    ///
    /// When omitted, rho walks up from the current directory looking for
    /// project markers (`.rho/config.toml`, `.git/`, `Cargo.toml`, etc.).
    /// Falls back to the current directory if no marker is found.
    #[arg(long)]
    pub root: Option<PathBuf>,

    /// Model API endpoint URL.
    ///
    /// Overrides the `[provider] endpoint` config value.
    /// When set to a non-local host, the external provider consent
    /// warning is automatically skipped (equivalent to
    /// `--accept-external-provider`).
    #[arg(long)]
    pub endpoint: Option<String>,

    /// Skip the provider consent warning for external endpoints.
    ///
    /// By default, rho displays a consent prompt before connecting to a
    /// non-local model provider. Use this flag to skip the prompt in
    /// automated workflows where consent has been pre-authorized.
    #[arg(long)]
    pub accept_external_provider: bool,

    /// Environment variable containing the API key for bearer authentication.
    ///
    /// Overrides the `[provider] api_key_env` config value.
    /// Ignored for local endpoints.
    #[arg(long)]
    pub api_key_env: Option<String>,

    /// Maximum agent loop iterations before terminating.
    ///
    /// Overrides the `[agent] max_iterations` config value.
    /// Defaults to 32.
    #[arg(long)]
    pub max_iterations: Option<u32>,

    /// Context window token budget.
    ///
    /// Controls how many tokens the sliding window retains before evicting
    /// older turns. Overrides the `[agent] token_budget` config value.
    /// Defaults to 32,768.
    #[arg(long)]
    pub token_budget: Option<u32>,

    /// Resume the most recent session for this project.
    ///
    /// Scans `~/.rho/sessions/` for the latest JSONL file matching the
    /// current project directory and resumes it. Equivalent to `--session
    /// <path>` but finds the path automatically.
    ///
    /// Exits with an error if no previous sessions exist.
    #[arg(short, long, conflicts_with_all = ["session", "ephemeral"])]
    pub r#continue: bool,

    /// Resume a previous session from a JSONL file.
    ///
    /// When specified, rho loads the session from the given path instead of
    /// creating a new one. Use this to continue a conversation that was
    /// interrupted or to inspect a session's history.
    #[arg(long, conflicts_with_all = ["continue", "ephemeral"])]
    pub session: Option<PathBuf>,

    /// Run in ephemeral mode — no session file is written to disk.
    ///
    /// All conversation state lives only in memory and is lost when rho
    /// exits. Useful for one-shot commands, CI pipelines, or when you
    /// don't want `.rho/sessions/` clutter.
    #[arg(long, conflicts_with_all = ["continue", "session"])]
    pub ephemeral: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("rho").chain(args.iter().copied()))
    }

    #[test]
    fn default_parse() {
        let cli = parse(&[]).expect("default parse");
        assert!(cli.model.is_none());
        assert!(!cli.ephemeral);
    }

    #[test]
    fn ephemeral_flag() {
        let cli = parse(&["--ephemeral"]).expect("--ephemeral");
        assert!(cli.ephemeral);
    }

    #[test]
    fn ollama_flag() {
        assert!(parse(&["--ollama"]).unwrap().ollama);
        let cli = parse(&["--ollama", "--model", "qwen3.6:35b-a3b"]).unwrap();
        assert_eq!(cli.model.as_deref(), Some("qwen3.6:35b-a3b"));
        assert!(parse(&["--ollama", "--endpoint", "http://example.org"]).is_err());
        assert!(parse(&["--ollama", "--api-key-env", "TOKEN"]).is_err());
    }

    #[test]
    fn model_flag() {
        let cli = parse(&["--model", "gpt-4o"]).expect("--model");
        assert_eq!(cli.model.as_deref(), Some("gpt-4o"));
    }
}
