# Getting Started

## Ask rho about rho

The `rho` executable includes this manual. In any project, ask “Which flag overrides the context window? Check the bundled manual.” The agent can call `rho_docs` with `{}` for the index or `{"chapter":"configuration.md"}` for a chapter. The lookup works offline and never reads project files. It describes the build, not your active settings. Rebuild and restart rho to pick up manual changes.

## Prerequisites

- Rust toolchain (edition 2024)
- [PowerShell 7+](https://learn.microsoft.com/en-us/powershell/scripting/install/installing-powershell) (`pwsh`) — required for shell command execution
- A local LLM server (Ollama on `localhost:11434` or LM Studio on `localhost:1234`), **or** an API key for an external provider (OpenAI, Groq, OpenRouter, DeepInfra, etc.)

### Ollama

Start Ollama if needed (`ollama serve`) and check `ollama list`. Choose a downloaded model that supports tools. With exactly one installed model, run `rho --ollama`. Otherwise copy the name including the tag, for example `rho --ollama --model qwen3.6:35b-a3b`.

`--ollama` uses only the local Ollama server for inference and model discovery. It ignores configured provider lists and model defaults, requires no API key and never downloads models. Use `ollama pull NAME:TAG` to install one yourself. With an explicit name, rho skips discovery at startup.

For a frontend that launches rho without flags, set the following in `~/.rho/config.toml` (merge existing sections, and remove any conflicting `agent.model`):

```toml
[agent]
provider = "ollama"

[[providers]]
preset = "ollama"
default_model = "qwen3.6:35b-a3b"
```

Ollama's actual context size depends on the server. For models outside rho's catalog, set `agent.token_budget` to match it and keep `agent.completion_reserve` below that window. RPC `setModel` accepts the advertised name or `ollama:qwen3.6:35b-a3b` to select the provider explicitly.

### LM Studio

No configuration needed — just start a local server on `localhost:1234` and run rho. Set the model explicitly with `--model`:

```sh
rho --model qwen3-8b
```

Or configure a default model in `~/.rho/config.toml`:

```toml
[[providers]]
preset = "lm-studio"
default_model = "qwen3-8b"
```

### External provider

Create `~/.rho/config.toml` with a provider preset and default model. See [External Providers](./providers.md) for worked examples.

```toml
[[providers]]
preset = "openrouter"
api_key_env = "OPENROUTER_API_KEY"
default_model = "deepseek-v4-flash"

[agent]
provider = "openrouter"
```

### No configuration?

If you run rho with no local server and no configured provider, rho falls back to a built-in default model (`anthropic/claude-sonnet-4.6` via OpenRouter). This requires an OpenRouter API key — set `OPENROUTER_API_KEY` in your environment or configure a provider explicitly. Set the model in config or pass `--endpoint <url> --model <id>` on the command line.

## Build

```sh
cargo build --release -p rho        # headless RPC agent
```

## Run

```sh
rho                      # persist session to disk (headless RPC)
rho -m my-model          # specify a model
rho -c                   # resume the most recent session for this project
rho --session <path>     # resume a specific session
rho --ephemeral          # in-memory mode, no session file
```

rho runs as a headless JSON-RPC 2.0 agent over stdin/stdout. Send prompts and receive streaming responses via the protocol. See [RPC Mode](./rpc-mode.md) for the full protocol reference.

Example scripted use:

```sh
echo '{"jsonrpc":"2.0","method":"prompt","params":{"message":"fix the bug"},"id":1}' | rho --model <id>
```

On startup, rho:

1. Auto-detects the project root by walking up from the current directory looking for markers.
2. Loads configuration from `~/.rho/config.toml` and `.rho/config.toml`.
3. Scans for project context files (`AGENTS.md`, etc.) and auto-denies untrusted files in headless mode.
4. Checks provider consent for external endpoints.
5. Resolves the model from config (`agent.model`, `agent.provider`, or a provider's `default_model`) or CLI `--model`. Falls back to a built-in default model if none configured. Only `--ollama` without `--model` queries the local model list at startup.
6. Creates a session (persisted to `~/.rho/sessions/` by default, or in-memory with `--ephemeral`). If previous sessions exist, a hint is printed.
7. Enters the RPC loop and waits for commands.

## CLI flags (`rho`)

The `rho` binary runs in headless JSON-RPC 2.0 mode.

| Flag | Description |
|---|---|
| `-m, --model <MODEL>` | Model identifier (uses config default if omitted) |
| `-s, --system <SYSTEM>` | Override the system prompt |
| `--ollama` | Use local Ollama only, optionally with `--model NAME:TAG` |
| `--compact` | Use a minimal system prompt for small-context models |
| `--root <ROOT>` | Project root / sandbox root |
| `--token-budget <N>` | Context window token budget (default: 32768) |
| `--endpoint <URL>` | API endpoint URL (overrides config) |
| `--api-key-env <VAR>` | Environment variable holding the API key |
| `--max-iterations <N>` | Maximum agent loop iterations |
| `--accept-external-provider` | Skip consent prompt for non-local providers |
| `-c, --continue` | Resume the most recent session for this project |
| `--session <PATH>` | Resume a specific session from a JSONL file |
| `--ephemeral` | Run without disk persistence |
## Session persistence

By default, every rho invocation creates a new JSONL session file under `~/.rho/sessions/<project-hash>/`. Sessions survive process restarts — use `rho -c` to resume the latest session or `--session <path>` to resume a specific one.

The `listSessions` RPC method returns all saved sessions for the project, most recent first, with path, modification time, size, and entry counts. `rho -c` resumes whichever was modified last.

See [Sessions](./core-concepts/sessions.md) for details.

## RPC methods

rho communicates via JSON-RPC 2.0 over stdin/stdout. See [RPC Mode](./rpc-mode.md) for the full protocol reference, including all methods, notifications, and the approval flow.

## Next Steps

- [Architecture](./architecture.md) — how the crates fit together
- [Core Concepts](./core-concepts.md) — sessions, agent loop, context management
- [Security](./security.md) — the threat model and defenses
- [Configuration](./configuration.md) — customizing behavior
- [RPC Mode](./rpc-mode.md) — headless JSONL integration