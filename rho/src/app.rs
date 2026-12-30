//! Application assembly and startup orchestration.
//!
//! [`App`] is a thin host shell around a [`rho_core::Agent`]: it owns the
//! agent plus the host-only concerns the kernel stays ignorant of — the
//! tracing guard. [`App::build`] runs the host setup (sandbox, config,
//! memory, tools, context files, system prompt) and then maps the CLI into
//! an [`rho_core::AgentBuilder`] to assemble the kernel [`rho_core::Agent`].

use crate::cli::Cli;
use crate::presenter::RpcPresenter as P;
use anyhow::{Context, Result};
use rho_core::{
    Agent, ConfigLoader, Provider, RhoConfig, SandboxRoot, Session, SwitchModelError, ToolRegistry,
    compose_full_system_prompt,
    context_files::{ContextFile, ContextScanner, TrustStore},
    find_project_root,
};
use rho_memory::Memory;
use rho_tools::register_all;
use std::io;
use std::sync::Arc;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

// ── App ───────────────────────────────────────────────────────────────────────

/// Long-lived runtime state for the `rho` agent.
///
/// A thin host shell: the kernel state lives in [`Agent`]; this struct adds
/// only the tracing guard. Constructed by [`App::build`]; call [`App::run`]
/// to start the RPC loop.
pub struct App {
    /// The kernel agent (session, providers, tools, config, cancel).
    pub(crate) agent: Agent,
    /// Keeps the tracing non-blocking writer alive until `App` is dropped.
    pub(crate) _log_guard: WorkerGuard,
}

impl App {
    /// Build the application from CLI arguments.
    ///
    /// Runs the host setup (tracing, sandbox, config, memory, tools,
    /// context files, system prompt) and then maps the CLI into an
    /// [`AgentBuilder`] to assemble the kernel [`Agent`]. Host-only concerns
    /// (tracing, consent diagnostics, banners) stay here; the
    /// kernel owns providers/model/budget/session.
    ///
    /// # Errors
    ///
    /// Returns an error if any setup phase fails (bad sandbox path, external
    /// provider consent required, malformed session file).
    #[allow(clippy::too_many_lines)]
    pub async fn build(cli: Cli) -> Result<Self> {
        // ── Host: tracing ───────────────────────────────────────────────
        let log_guard = Self::init_tracing();

        // ── Host: sandbox + config ──────────────────────────────────────
        let sandbox = resolve_sandbox(&cli)?;
        let config = load_config(&sandbox);

        // ── Host: memory + built-in tools ───────────────────────────────
        let mut tool_registry = ToolRegistry::new();
        let memory = open_memory(&sandbox, &config).await;
        register_all(&mut tool_registry, sandbox.clone(), &config, memory.clone())
            .context("no PowerShell found on PATH — install PowerShell 7+ (pwsh) or ensure Windows PowerShell (powershell) is available")?;

        // Local-only launches must not contact configured external tool servers.
        if !cli.ollama {
            rho_mcp::register_configured(&mut tool_registry, &config.approval).await;
        }

        // ── Host: context files (headless: auto-deny untrusted) + prompt ──
        let context_files = scan_context_files(&sandbox);
        let system_prompt = compose_full_system_prompt(
            &sandbox,
            &context_files,
            &config,
            cli.system.as_deref(),
            cli.compact,
        );

        // ── Map CLI → AgentBuilder; build the kernel Agent ───────────────
        let mut builder = Agent::builder()
            .config(config)
            .sandbox(sandbox)
            .system_prompt(system_prompt)
            .tools(tool_registry);
        if cli.ollama {
            // Isolate this launch from configured providers, keys and hosted defaults.
            let provider = rho_core::OpenAiCompatibleProvider::new(
                "ollama",
                rho_core::config::preset_endpoint("ollama").context("missing Ollama preset")?,
                None,
            );
            let model = ollama_model(&provider, cli.model.as_deref()).await?;
            let mut providers = rho_core::ProviderRegistry::new();
            providers.add(Box::new(provider));
            builder = builder.providers(providers).model(model);
        } else if let Some(model) = cli.model.as_deref() {
            builder = builder.model(model);
        }
        if let Some(endpoint) = cli.endpoint.as_deref() {
            builder = builder.endpoint(endpoint);
        }
        if let Some(var) = cli.api_key_env.as_deref() {
            builder = builder.api_key_env(var);
        }
        if let Some(n) = cli.max_iterations {
            builder = builder.max_iterations(n);
        }
        if let Some(tb) = cli.token_budget {
            builder = builder.context_window(tb);
        }
        builder = match (cli.r#continue, &cli.session, cli.ephemeral) {
            (true, _, _) => builder.continue_last(),
            (_, Some(path), _) => builder.resume(path),
            (_, _, true) => builder.ephemeral(),
            _ => builder.persisted(),
        };
        if cli.accept_external_provider || cli.endpoint.is_some() {
            builder = builder.accept_external_consent();
        }

        let agent = builder.build().map_err(|e| anyhow::anyhow!("{e}"))?;

        // ── Host: post-build wiring (banners + extension model propagation) ──
        let resumed = cli.r#continue || cli.session.is_some();
        if resumed {
            if let Some(path) = agent.session().save_path() {
                P::session_resumed(&path);
            }
        } else if let Some(path) = agent.session().save_path() {
            P::session_created(&path);
            let previous = rho_core::list_sessions(&agent.session().header().cwd);
            if !previous.is_empty() {
                P::previous_sessions_hint(previous.len());
            }
        }
        // Budget diagnostics.
        log_budget_diagnostics(agent.session());

        Ok(Self {
            agent,
            _log_guard: log_guard,
        })
    }

    /// The currently active provider.
    #[must_use]
    pub fn active_provider(&self) -> &dyn Provider {
        self.agent.active_provider()
    }

    /// Start a fresh session, preserving model/provider, tools, token budget,
    /// redactor, reasoning effort, system prompt, and user-defined models.
    ///
    /// Returns the new `(session_id, path)`; `path` is empty for in-memory
    /// sessions.
    pub(crate) fn start_new_session(&mut self) -> (String, String) {
        self.agent.new_session()
    }

    /// Switch the active model at runtime, optionally targeting a provider via
    /// `provider:model` syntax. Delegates the core switch to the agent.
    ///
    /// # Errors
    ///
    /// Returns [`SwitchModelError::ModelNotFound`] if a bare id is not
    /// advertised by any provider, or [`SwitchModelError::UnknownProvider`] if
    /// the `provider:` prefix names a provider that isn't configured.
    pub(crate) async fn set_model(&mut self, spec: &str) -> Result<(), SwitchModelError> {
        self.agent.switch_model(spec).await
    }

    /// Trigger context compaction on the active session (mechanical strategy,
    /// threshold = one-quarter of the message budget).
    ///
    /// # Errors
    ///
    /// Propagates [`rho_core::RhoError`] if compaction fails.
    pub(crate) async fn compact(&mut self) -> rho_core::Result<()> {
        self.agent.compact().await
    }

    /// Run the agent in headless RPC mode.
    ///
    /// # Errors
    ///
    /// Returns an error if the RPC loop encounters a fatal I/O failure.
    pub async fn run(self) -> Result<()> {
        crate::rpc::run_rpc(self).await
    }

    // ── Private: tracing ────────────────────────────────────────────────

    /// Initialise the tracing subscriber.
    ///
    /// Writes structured logs to `logs/rho.log` at `INFO` level, suppressing
    /// noisy crates (`rustls`, `hyper`, `reqwest`). The log level can be
    /// overridden via the `RHO_LOG` environment variable.
    fn init_tracing() -> WorkerGuard {
        let file_appender = tracing_appender::rolling::never("logs", "rho.log");
        let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

        let env_filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info,rustls=warn,hyper=warn,reqwest=warn"));

        tracing_subscriber::fmt()
            .with_writer(non_blocking)
            .with_env_filter(env_filter)
            .init();

        guard
    }
}

// ── Private host setup helpers ──────────────────────────────────────────────

/// Open the project-local memory database if memory is enabled.
///
/// Returns `None` when `[memory] enabled` is `false` or the database
/// fails to open (in which case a warning is printed to stderr).
async fn open_memory(sandbox: &SandboxRoot, config: &RhoConfig) -> Option<Arc<Memory>> {
    if !config.memory.enabled {
        return None;
    }

    let db_path = sandbox.path().join(".rho").join("memory.db");
    match Memory::open(&db_path).await {
        Ok(mem) => {
            tracing::info!(path = %db_path.display(), "memory database opened");
            Some(Arc::new(mem))
        }
        Err(e) => {
            P::config_warning(&format!(
                "failed to open memory database at {}: {e}",
                db_path.display()
            ));
            None
        }
    }
}

/// Resolve the sandbox root from CLI `--root` or auto-detection.
fn resolve_sandbox(cli: &Cli) -> Result<SandboxRoot> {
    if let Some(ref p) = cli.root {
        SandboxRoot::new(p)
            .map_err(|e| anyhow::anyhow!("cannot establish sandbox root at `{}`: {e}", p.display()))
    } else {
        let (root, found_marker) = find_project_root()
            .map_err(|e| anyhow::anyhow!("cannot auto-detect project root: {e}"))?;
        if !found_marker {
            P::config_warning(&format!(
                "no project marker found in {} or any parent directory -- using current directory as sandbox root",
                root.path().display()
            ));
        }
        Ok(root)
    }
}

/// Load configuration from user-level and project-level TOML files.
///
/// Falls back to [`RhoConfig::default`] on error, printing a warning to stderr.
fn load_config(sandbox: &SandboxRoot) -> RhoConfig {
    ConfigLoader::load(sandbox.path()).unwrap_or_else(|e| {
        P::config_warning(&e.to_string());
        RhoConfig::default()
    })
}

/// Scan the sandbox root for project context files.
///
/// Silently includes already-trusted files; auto-denies new or changed
/// files without blocking on stdin. This is the safe policy for headless
/// mode: the client cannot answer trust prompts, and untrusted project
/// instructions must not be injected unattended.
fn scan_context_files(sandbox: &SandboxRoot) -> Vec<ContextFile> {
    let mut trust_store = TrustStore::load_default();
    let scanner = ContextScanner::new(sandbox);

    // Empty reader → prompt_yn always returns false (auto-deny).
    // Sink writer  → trust prompts and file contents are discarded.
    // Already-trusted files (hash match) load silently without any I/O.
    let mut empty = io::Cursor::new(&b""[..]);
    let mut null = io::sink();
    scanner.run(&mut trust_store, &mut empty, &mut null)
}

/// Avoid guessing which local model to load or starting inference during discovery.
async fn ollama_model(provider: &dyn Provider, explicit: Option<&str>) -> Result<String> {
    if let Some(id) = explicit {
        anyhow::ensure!(!id.trim().is_empty(), "Expected --model NAME:TAG");
        return Ok(id.to_owned());
    }
    let models = provider.list_models().await.context(
        "Cannot list local Ollama models. Start Ollama (`ollama serve`) and check `ollama list`.",
    )?;
    match models.data() {
        [] => anyhow::bail!("No Ollama models installed. Run `ollama pull NAME:TAG` first."),
        [model] => Ok(model.id().to_owned()),
        many => anyhow::bail!(
            "Choose a model from `ollama list`, e.g. `rho --ollama --model {}`",
            many[0].id()
        ),
    }
}

/// Log token budget diagnostics at startup.
fn log_budget_diagnostics(session: &Session) {
    let budget = session.token_budget();
    let system = session.system_overhead();
    let schema = session.schema_overhead();
    let total_overhead = system + schema;
    let prompt = budget.prompt_budget();
    let available = session.message_budget();

    P::budget_summary(
        budget.context_window,
        budget.completion_reserve,
        prompt,
        system,
        schema,
        total_overhead,
        available,
    );

    if total_overhead > prompt / 2 {
        #[allow(clippy::cast_possible_truncation)]
        let pct = (100_usize.saturating_mul(total_overhead) / prompt.max(1)) as u32;
        P::budget_overhead_warning(pct);
    }
}

#[cfg(test)]
mod tests {
    use super::ollama_model;
    use rho_test_helpers::{MockChatClient, TestProvider};

    #[tokio::test]
    async fn ollama_only_auto_selects_a_single_model() {
        let provider = TestProvider::new("ollama", MockChatClient::new(vec![]));
        let empty = provider.with_models(Vec::<String>::new());
        assert!(
            ollama_model(&empty, None)
                .await
                .unwrap_err()
                .to_string()
                .contains("ollama pull")
        );
        let one = empty.with_models(["qwen3.6:35b-a3b"]);
        assert_eq!(ollama_model(&one, None).await.unwrap(), "qwen3.6:35b-a3b");
        let many = one.with_models(["a:latest", "b:7b"]);
        assert!(
            ollama_model(&many, None)
                .await
                .unwrap_err()
                .to_string()
                .contains("--model")
        );
        assert_eq!(ollama_model(&many, Some("b:7b")).await.unwrap(), "b:7b");
    }
}
