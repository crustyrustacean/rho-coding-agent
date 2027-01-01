## [0.95.2] - 2027-01-01

### 🚀 Features

- *(site)* Add Rho Engineering blog component and inaugural post
- Let tools require confirmation regardless of automatic approval policy
- Add opt-in MCP discovery and managed remote tool execution
- Bound MCP responses and disable replay on session expiry
- *(ai)* Identify rho to OpenRouter via HTTP-Referer and X-Title headers
- *(site)* Replace placeholder favicon with the new app icon
- *(site)* Unify landing headings, fix double rule, SEO refinements
- *(core)* Import a session archive as a new local copy
- *(rpc)* ImportSession over stdio, advertised in getState; bound the frame reader
- *(core)* Export a session as its native JSONL, every branch
- *(rpc)* ExportSession over stdio, advertised in getState
- *(rpc)* GetState carries sessionId, for an export's file name

### 🐛 Bug Fixes

- *(ai)* Satisfy clippy pedantic gates missed before CI
- *(tools)* Search_files glob matched the absolute path, so a bare name never hit

### 💼 Other

- Conclude branch at end of 2027
- 1b export landed in both repos; what's not tested; next is 1c

### 📚 Documentation

- *(research)* Record first approved live MCP search and retrieval criteria
- Reflect 0.95.0 features in README
- *(site)* Clear deslop findings from Rho Engineering posts
- *(rpc)* Document importSession and the import rules
- HANDOFF-STATUS.md — where the jinn sessions/screenshots plan stands
- *(site)* Two draft posts — the Blood window, and the benchmark that was green

### 🧪 Testing

- Establish offline MCP client interoperability fixture
- *(core)* An imported unanswered tool call is stripped on resume, not executed
- *(core)* The export flush is proved on usage rows, not entries

### ⚙️ Miscellaneous Tasks

- Ignore Python bytecode from research fixtures
## [0.95.0] - 2026-12-29

### 🚀 Features

- Persist session-wide API usage across branches and restarts
- Expose branch history and preserve agent recovery attribution
- Reserve the final inference for an opt-in textual handover
- Add local Ollama launch, tagged models, bundled manual and live agent status

### 🐛 Bug Fixes

- *(deps)* Bump rustls, webpki, ctutils, tokio for RUSTSEC advisories
- *(catalog)* Validate and atomically regenerate model catalog
- *(ai)* Preserve mandatory reasoning for Astra models
- Persist active branch selection immediately on switch
- Restore branch-specific resolutions across switches and restarts
- Persist branch creation and naming before acknowledging success
- Keep live branch roster synchronised with cursor positions
- Recover session summaries from the active branch at tool execution
- Enforce the agent iteration limit before requesting inference
- Resolve preset names when merging provider configurations

### 🚜 Refactor

- *(memory)* Replace chrono with jiff

### 📚 Documentation

- Sync mdBook and README to the 0.93/0.94 codebase state
- Record post-consolidation assessment from inside rho
- Establish a public research notebook for rho
- *(research)* Record environmental awareness trials and follow-up studies
- *(research)* Study model selection and round-trip consistency

### 🧪 Testing

- Verify complete branch lifecycle across shutdown and resume

### ⚙️ Miscellaneous Tasks

- Deps update
- *(deps)* Remove unused dependencies and refresh lockfile
- Resolve Rust 1.101 clippy findings
- *(deps)* Refresh transitive dependencies and model catalog
## [0.94.0] - 2026-10-10

### 🚀 Features

- *(site)* Rebuild rho-code.dev on the taxus design
- *(site)* Restructure content around the four pillars
- *(site)* Landing page as four pillar cards
- *(site)* Features page now covers the actual tool inventory
- *(site)* Split tools onto their own page; cards link to features
- *(site)* Cards everywhere; Features before Tools in nav
- *(site)* Back-to-Features nav on pillar sub-pages

### 🐛 Bug Fixes

- *(site)* Drop the light highlight stylesheet breaking code blocks
- *(site)* Drop the section Pages list from section pages
- *(site)* Tighten vertical spacing so the landing page fits one screen
- *(site)* Card links rendered empty; features index was a stub
- *(site)* Features card links empty again; drop the intro sentence
- *(site)* Fourth pillar reworked after the extension system's removal
- *(changelog)* Stop skipping all chore(deps) commits

### 💼 Other

- Trunk (v0.93.0) — rho-ext deletion wins; Cargo.lock reconciled

### 🚜 Refactor

- [**breaking**] Remove the Deno-based TypeScript extension system

### 📚 Documentation

- *(site)* Point troubleshooting at session data and project logs

### ⚙️ Miscellaneous Tasks

- Drop the rho-ext serialised test step
- *(deps)* Cargo update; regenerate schema and model catalog
## [0.93.0] - 2026-09-29

### 🚀 Features

- *(session)* Persist the cursor roster so branches survive reopen
- *(rpc)* Expose fork / listBranches / switchBranch for branch management
- *(session)* Name branches so listBranches is readable
- *(tools)* Add wait_for so waiting on external state costs one iteration

### 🐛 Bug Fixes

- *(agent)* Re-snapshot context stats after auto-compaction
- *(session)* Use JSONL file order as the append order on reload
- *(ext)* Join worker threads on drop instead of detaching them
- *(ext)* Serialise rho-ext tests in CI; document the V8 concurrency model
- *(agent)* Notify observers on the tool-error and stuck-loop paths
- *(shell)* Bound run_command with a timeout and kill the process tree
- *(site)* Pin the deploy to --branch=trunk, matching the production branch

### 🚜 Refactor

- *(session)* Extract SessionLog and make Session Sync
- *(session)* Share the log behind Arc<Mutex>, make Session Clone
- *(session)* Give cursors identity and cursor-stamped resolutions
- *(core)* Rename Session to Cursor, keep Session as an alias

### 📚 Documentation

- Make rho-egui the official UI; retire rho-ui and rho-code

### ⚙️ Miscellaneous Tasks

- *(site)* Move the rho-code.dev landing page into this repo
## [0.92.2] - 2026-09-24

### 🐛 Bug Fixes

- *(session)* Persist resolution changes to JSONL
- *(deps)* Bump rustls to 0.23.45 for RUSTSEC-2026-0285

### 🚜 Refactor

- *(session)* Resolve resolution through a sparse overlay
- *(session)* Drop Entry.resolution; the overlay is the only store
## [0.92.1] - 2026-09-08
## [0.92.0] - 2026-08-21

### 🚀 Features

- Extract rho-protocol crate — wire types, Transport, client
- *(schema)* Derive OpenRPC schema from wire types; pin to dispatch
- *(tools)* Add search_files and find_files read-tier tools

### 🐛 Bug Fixes

- *(deps)* Bump h2 to 0.4.16 for RUSTSEC-2026-0258
- *(tools)* Replace useless format! with .to_string() in tool_tests
- *(tools)* Make search_files truncation notice order-independent
- *(protocol)* Gate JsonSchema derives behind the schema feature

### 🧪 Testing

- *(rpc)* De-flake repeated-aborts via ChannelTransport; add mid-turn abort e2e

### ⚙️ Miscellaneous Tasks

- *(xtask)* Wire cargo audit into ci pipeline
## [0.91.2] - 2026-08-19

### 🚀 Features

- *(core)* Suggest similar models on failed switch

### 🐛 Bug Fixes

- *(rho-ai)* Make catalog cost tests drift-proof

### 📚 Documentation

- Audit and consolidate into the mdBook as single source of truth
- Remove superseded model-resolution design note

### ⚙️ Miscellaneous Tasks

- *(schema)* Regenerate OpenRPC schema at 0.91.1
- *(rho-ai)* Regenerate model catalog from OpenRouter
## [0.91.1] - 2026-08-13

### 🚀 Features

- *(core)* Introduce Agent + AgentBuilder (embeddable orchestration core)
- *(xtask)* Guard against empty releases (--allow-empty to override)
- *(core)* Add providers/registry accessors to Agent
- *(core)* Add context_window override to AgentBuilder
- *(core)* Embedder hello-world example (Phase 4, final)

### 🐛 Bug Fixes

- *(release)* Correct git-cliff skip filter for release/bump commits
- *(rho)* Reset cancel slot after abort so later aborts reach the turn

### 🚜 Refactor

- *(rho)* App owns an Agent — equivalence-gate swap (Phase 2)

### 📚 Documentation

- *(core)* Document embeddable Agent API + public-API characterization (Phase 3)
## [0.91.0] - 2026-08-12

### 🚀 Features

- *(core)* Introduce Agent + AgentBuilder (embeddable orchestration core)
- *(xtask)* Guard against empty releases (--allow-empty to override)
- *(core)* Add providers/registry accessors to Agent
- *(core)* Add context_window override to AgentBuilder
- *(core)* Embedder hello-world example (Phase 4, final)

### 🐛 Bug Fixes

- *(release)* Correct git-cliff skip filter for release/bump commits

### 🚜 Refactor

- *(rho)* App owns an Agent — equivalence-gate swap (Phase 2)

### 📚 Documentation

- *(core)* Document embeddable Agent API + public-API characterization (Phase 3)
## [0.90.7] - 2026-08-06
## [0.90.6] - 2026-07-24
## [0.90.5] - 2026-07-23

### 🐛 Bug Fixes

- *(core)* Don't treat user-level ~/.rho/config.toml as a project marker
## [0.90.4] - 2026-07-23

### 🐛 Bug Fixes

- *(core)* Sanitize orphaned tool calls before sending to the model
- *(ai)* Make `name` optional in Responses `function_call_arguments.done`
## [0.90.3] - 2026-07-23

### 🐛 Bug Fixes

- *(core)* Don't persist empty assistant messages from truncated responses

### ⚙️ Miscellaneous Tasks

- *(ai)* Update built-in model catalog from OpenRouter (318 models)
## [0.90.2] - 2026-07-23

### 🐛 Bug Fixes

- *(rpc)* Replace unwrap() on cancel mutex with graceful error handling

### 📚 Documentation

- Align documentation with v0.90.1 codebase
## [0.90.1] - 2026-07-22

### 🚀 Features

- *(ai)* Add Responses API request adapters
- *(ai)* Stream OpenAI Responses text and usage
- *(ai)* Stream Responses tools and reasoning
- *(core)* Route providers to Responses API

### 🐛 Bug Fixes

- *(core)* Serialize FinishReason as a plain string (resume regression)
- *(rpc)* Reset cancel token after abort so next prompt recovers

### 📚 Documentation

- Explain Responses and Chat Completions routing
- *(docs)* Align documentation with v0.90.1 codebase: fix extension `execute`/hooks signatures to match `rho.d.ts`, correct `onToolCall` interception description (notification-only), fix `LlmUsage` → `StreamUsage` in provider trait docs, add missing `newSession` RPC method to tables, add `RHO_MODEL` env var and built-in default to model resolution docs, fix README config description (sandbox toggle removed)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.90.0
## [0.89.1] - 2026-07-20

### 🐛 Bug Fixes

- *(ai)* Force reasoning_effort=none for gpt-5 family with tools

### 📚 Documentation

- *(readme)* Add Frontends section linking to rho-code and rho-ui
## [0.89.0] - 2026-07-20

### 🚀 Features

- *(config)* Add zai-coding preset + guard preset models_endpoint
- *(rpc)* Include context-window stats in setModel response

### 🐛 Bug Fixes

- *(rho)* Add missing doc comment and fix formatting in app.rs
- *(core)* Resolve bare model ids for context window (find → resolve)
- *(ai)* Send max_completion_tokens for OpenAI reasoning models
- *(ai)* Suppress reasoning_effort for gpt-5 family when tools are present

### 🎨 Styling

- Cargo fmt config.rs after web merge
- Cargo fmt model.rs test
## [0.88.3] - 2026-07-15

### 🚀 Features

- *(cli)* Add optional subcommand support for extension management
- Resolve native-provider bare model ids for cost enrichment
- *(rpc)* Report message count in getState
- *(rpc)* Add newSession method
- *(core)* Concurrent provider model discovery
- *(core)* Parse [[models]] user-pricing config
- *(core)* Hold user-defined models on Session
- *(core)* Resolve user-defined model pricing in route_response
- *(rpc)* Wire [[models]] user pricing into App build/new/resume
- *(core)* Recalculate token budget on model switch

### 🐛 Bug Fixes

- *(core)* Clippy redundant closure in MockProvider

### 🚜 Refactor

- *(core)* Make Redactor Clone

### 🎨 Styling

- Cargo fmt fixes for concurrent discovery code
- Cargo fmt

### ⚙️ Miscellaneous Tasks

- *(schema)* Sync OpenRPC schema with wire-format types
- Bump 0.88.3
## [0.87.2] - 2026-07-13

### 📚 Documentation

- Update docs for mid-turn steering, redirect approval, Z.ai provider; bump 0.87.2
## [0.87.1] - 2026-07-12

### 🚀 Features

- Fix Z.ai provider support — endpoint, models discovery, and response parsing
## [0.86.0] - 2026-07-11

### 🚀 Features

- *(core)* Add SteeringSource plumbing for mid-turn steering
- *(core)* Drain steering messages at the tool-batch seam
- *(core)* Add SteeringQueue, a thread-safe SteeringSource backing store
- *(rpc)* Add steer flag to PromptParams for mid-turn steering
- *(rpc)* Concurrent reader demuxes steer/approval mid-turn

### 🐛 Bug Fixes

- *(xtask)* Collapse nested if to satisfy clippy collapsible_if lint; bump 0.85.2
## [0.85.1] - 2026-07-10

### 🐛 Bug Fixes

- *(xtask)* Unbreak release/ci tooling (toml 1.0, git-cliff, Windows lock)
## [0.85.0] - 2026-07-10

### 🚀 Features

- *(core)* Add stream timeouts that convert hung LLM streams into retryable errors
- *(core)* Persist finish_reason and terminal errors on the session

### 🐛 Bug Fixes

- *(ai)* Propagate mid-stream SSE errors so truncated responses retry

### 📚 Documentation

- Align documentation with codebase

### ⚙️ Miscellaneous Tasks

- Update README.md to hint at community
## [0.84.3] - 2026-07-01

### 🐛 Bug Fixes

- **(rpc)** Remove duplicate `/// Trigger context compaction.` doc comment on `handle_compact`
## [0.84.2] - 2026-06-22

### 📝 Documentation

- Update system prompt memory section: clarify that `memory` tool enables cross-session persistence, add "remember this" trigger phrase for `memory::store`


### 🚀 Features

- **(memory)** New `rho-memory` crate — persistent knowledge base backed by SQLite + FTS5. Provides structured document storage with full-text search, SHA-256 content deduplication, soft deletes, tag filtering, pagination, and excerpt extraction. Library-only (no HTTP server); designed for embedding in the agent loop, RPC layer, and extension host ops.

### 🧪 Testing

- **(memory)** 11 unit tests covering CRUD, dedup, soft delete, FTS5 search, tag filtering, pagination, metadata, stats, and excerpt extraction.

## [0.83.0] - 2026-06-18

### 🚀 Features

- **(rpc)** `getSessionStats` now serializes a `phaseTokens` breakdown (exploration / execution / verification / conclusion / unclassified) alongside the existing role and resolution distributions. `rho-core` already computed `ContextStats.phase_tokens` from phase-classified entries; the wire layer was dropping it. Same fix-class as the model/provider field — rich kernel data that stopped short of the surface. Also documents the previously-undocumented `apiUsage.totalCachedTokens` in the `OpenRPC` schema.
- **(rpc)** New `usage` notification, emitted after each model response (once per iteration that hit the model), carrying the per-iteration token/cost delta and a live context snapshot (`estimatedUsed`, `contextWindow`, `completionReserve`, `utilizationPercent`). Frontends can now render a live context/cost gauge during long multi-iteration turns without polling `getSessionStats`. The delta aggregates any retries within the iteration, and `cost` reflects catalog-derived or provider-reported pricing for that iteration.
- **(core)** `AgentObserver` gains `on_usage(iteration, &IterationUsage, &ContextStats)`, fired from `handle_thinking` after `route_response` accumulates usage. `IterationUsage` carries the per-iteration input/output/cached token deltas, cost, and request count. `CompositeObserver` forwards it to extensions.

### 🏗️ Internal

- Re-export `IterationUsage` from the `rho_core` root so downstream crates (and the `RpcObserver`) can name it.
- Extended `get_session_stats_returns_fields` test to assert the `phaseTokens` object is present with all five integer keys (structure, not seed-coupled values).
- Updated `docs/rpc-schema/openrpc.json`: added the `usage` notification and the `phaseTokens` result field, both to their `required` arrays.

## [0.82.0] - 2026-06-17

### 🚀 Features

- **(ai)** Compute token cost from the built-in catalog when the provider doesn't report one. `ModelCost::cost_for(&StreamUsage)` multiplies reported input/output token counts by the catalog's per-million pricing, with cache-hit input tokens priced at the discounted `cache_read` rate (falling back to the full input rate when a provider omits a cache-read price, so missing data doesn't silently zero-out cost). Negative prices are treated as unavailable: `OpenRouter`'s `-1` sentinel for router/alias models (e.g. `openrouter/auto`) yields `None` rather than negative cost. Added `Catalog::find_built_in()` backed by a `LazyLock` static so the per-iteration lookup never allocates.
- **(ai)** Capture cached input tokens from both `OpenRouter`'s flat `usage.cached_tokens` field and `OpenAI`'s nested `usage.prompt_tokens_details.cached_tokens`. `StreamUsage` gains a `cached_tokens` field (with `with_cached` builder) so cache reads can be priced at the discounted rate and surfaced as cache savings.
- **(core)** `route_response` enriches each response's usage with catalog-derived cost only when the provider didn't supply one (`OpenRouter`'s reported cost still wins). `ApiUsage` accumulates `total_cached_tokens` alongside input/output totals.
- **(rpc)** `getSessionStats` now serializes `totalCachedTokens` in its `apiUsage` object, so frontends can display cache-hit totals.

### 🏗️ Internal

- Added focused tests for catalog cost computation (`cost_for_known_model_matches_per_million_pricing`, `cost_for_prices_cached_reads_at_discount`, `cost_for_returns_none_for_sentinel_pricing`, `cost_for_missing_cache_read_falls_back_to_input_rate`, `find_built_in_does_not_allocate_catalog`) and for the enrichment path in `route_response` (catalog fallback applied when provider omits cost; provider-reported cost not overridden; unknown models left unpriced). Existing `SseUsage` test literals updated to `..Default::default()`.

## [0.81.4] - 2026-06-17

### 🐛 Bug Fixes

- **(rpc)** `setModel` now rejects unknown models and providers with a `JSON-RPC` `INVALID_PARAMS` error instead of accepting the model string verbatim and reporting a successful switch. Previously, `/model <invalid-id>` printed "switched" and left the session pointing at a model no provider could serve, surfacing only on the next prompt as an opaque `HTTP 400`. `App::set_model` returns a new `SetModelError` (`ModelNotFound` / `UnknownProvider`) and leaves the session untouched on rejection; `handle_set_model` maps it to a user-actionable error message pointing to `/models` or `/providers`. The `provider:model` syntax with a *known* provider still trusts the model id (discovery is intentionally skipped on that path).
- **(ai)** `max_tokens` is now sent explicitly on every chat completion request. `rho-core` set `LlmRequest.max_tokens` to the reserved `completion_reserve`, but `rho-ai`'s `OpenAI`-compatible wire struct dropped the field, so providers defaulted to the model's full advertised max. Via `OpenRouter` BYOK routing to `Vertex`/`Bedrock` this turned a healthy `input + 8192` into `input + 64000 > 200000`, causing `HTTP 400` rejections once a session grew. `ChatCompletionRequest` now carries an `Option<usize> max_tokens` (omitted when `None`).
- **(ai)** Cap the default model's catalog `context_window` to the standard 200,000. `OpenRouter` advertises a 1M beta window for `anthropic/claude-sonnet-4`, but BYOK routing to `Vertex`/`Bedrock` honors only the standard 200K, so the agent loop over-packed context and failed with `input + max_tokens > context_limit`. Added `context_window`/`max_tokens` cap keys to `model-overrides.json` (applied by the `generate-models` xtask, capped at the advertised value), corrected the generated entry, and added a regression test guarding the default model's window.

## [0.81.3] - 2026-06-17

### 🚀 Features

- **(ai)** Built-in model catalog with 306 models generated from `OpenRouter`'s public API via `cargo xtask generate-models`, with manual thinking/reasoning overrides in `rho-ai/model-overrides.json`. The catalog exposes `find()`, `by_provider()`, `search()`, and user-model overrides merged on top of built-ins.
- Model resolution enriched with catalog data: context window, max output tokens, cost, and thinking support are derived from the catalog instead of relying solely on user configuration. `completion_reserve` is capped at the model's `max_tokens`, and `reasoning_effort` is auto-enabled only for thinking-capable models (suppressed for non-thinking models to avoid invalid params).
- Default model selection ensures rho never errors with 'no model configured'. Resolution priority: `--model` CLI flag → `agent.model` config → `agent.provider` default_model → first provider's default_model → `RHO_MODEL` env → built-in default (`anthropic/claude-sonnet-4`). Startup presenter feedback (`model_catalog_info`) shows catalog enrichment.

### 🐛 Bug Fixes

- Route the built-in default model to a synthesized `OpenRouter` provider. The default (`anthropic/claude-sonnet-4`) is an `OpenRouter` model id, but the zero-config provider defaults to `localhost:1234`, so the first request failed with 'retry budget exhausted' after 4 attempts. When the built-in default is selected, app startup now registers an `OpenRouter` provider from the `openrouter` preset (picking up `OPENROUTER_API_KEY`); the external-provider consent gate still applies (`rho-code` passes `--accept-external-provider`; bare `rho` gets a clear consent error instead of a silent runtime failure).
- **(generator)** Fix doubled `//!` doc-comment markers in `catalog_generated.rs` caused by a Rust string-continuation bug in the `generate-models` xtask.

### 🚜 Refactor

- `resolve_model` no longer returns `Result` — it always succeeds after the built-in default fallback was added. Returns a `ResolvedModel` struct carrying catalog enrichment and an `is_builtin_default` flag used to synthesize the matching provider.
- Expose `rho_core::config::preset_endpoint` / `preset_api_key_env` to avoid duplicating the `OpenRouter` endpoint string when synthesizing the default provider.

### 🏗️ Internal

- Clean up pedantic clippy lints across the workspace (the generated catalog alone tripped 1594+ lints, leaving trunk red): add `#![allow(...)]` for generated-code lints in `catalog_generated.rs`, switch the generator's emit block to `writeln!`, fix redundant closures (`serde_json::Value::as_*`), `map_or_else`, `usize::try_from` for cast-truncation safety, add `Default for Catalog`, fill in missing field docs, and backtick `OpenRouter`/`LM Studio` in doc comments.

## [0.81.2] - 2026-06-15

### 📝 Documentation

- Remove context-pressure nudge feature from all documentation — the feature was deprecated in 0.58.0 and the config fields (`context_pressure_threshold`, `context_pressure_interval`) have been fully removed from the codebase
- Update `rho-ai` section in ARCHITECTURE.md with complete crate description
- Fix stray section header in ARCHITECTURE.md extensions type table
- Remove `context_pressure_threshold`/`context_pressure_interval` examples from configuration docs


### 🚀 Features

- **(rpc)** `agent/end` notification now includes full `AgentResult` fields: `iterations`, `usage` (token counts + cost), `toolCalls` (name, arguments, outcome, duration per call), `durationMs`, and `finishReason`. Frontends can display cost, timing, and tool history without a separate `getSessionStats` call.

### 📝 Documentation

- **(docs)** Updated all docs to reflect enriched `agent/end` notification: `ARCHITECTURE.md` (added missing `resumeSession`/`listTools` methods, updated notification table), `rpc-mode.md` (example sessions), `workspace-layout.md`, `crate-responsibilities.md`, `README.md`.

### 🏗️ Internal

- `TurnResult::Reply(String)` → `TurnResult::Done(Box<AgentResult>)` to carry the full result through the RPC layer.
- Added `Default` derive to `ContextStats`.
- Added wire-format types: `TokenUsageWire`, `ToolCallOutcomeWire`, `ToolCallRecordWire` with `From` impls from kernel types.

## [0.80.0] - 2026-06-15

### 🚀 Features

- **(rpc)** Typed wire-format layer (`rho/src/rpc_wire.rs`) — every JSON-RPC method param, result, and notification now has a typed Rust struct with `Serialize`/`Deserialize`. Dispatch deserializes inbound params early and serializes outbound results through structs, replacing hand-built `json!({...})` calls.
- **(rpc)** `OpenRPC 1.3.1` schema shipped at `docs/rpc-schema/openrpc.json`, documenting all 16 methods with param and result types for machine-readable client discovery.
- **(xtask)** New `cargo xtask schema` command injects the workspace version into the `OpenRPC` schema.

### 📝 Documentation

- Updated `README.md`, `ARCHITECTURE.md`, `docs/src/rpc-mode.md`, `crate-responsibilities.md`, and `workspace-layout.md` to reference the typed wire layer, `OpenRPC` schema, and `cargo xtask schema`.

## [0.79.0] - 2026-06-15

### 🚀 Features

- **(core)** `run_loop` now returns `Result<AgentResult>` instead of `Result<String>`, providing structured output with reply text, iteration count, token usage (`TokenUsage`), ordered tool call history (`Vec<ToolCallRecord>`), wall-clock duration, finish reason (`LoopFinishReason`), and context stats snapshot.
- **(core)** `CollectingObserver` always records tool call events into `AgentResult.tool_calls` — no custom observer needed by consumers.
- **(core)** `LoopFinishReason` enum classifies loop termination: `Stop`, `MaxIterations`, `Cancelled`, `RetryBudgetExhausted`, `ConsecutiveEmptyResponses`.
- **(core)** `LoopParams` bundles `run_loop` parameters (client, registry, config, cancel, gate, observer, compaction_client).

### 📚 Documentation

- **(docs)** Update ARCHITECTURE.md, README.md, and mdBook docs to reflect `AgentResult` return type, new key types, updated `run_loop` signature, and `CollectingObserver`.

## [0.78.0] - 2026-06-14

### 🚜 Refactor

- **Breaking:** Make `AgentObserver` trait async via `#[async_trait]`. All notification methods (`on_state_change`, `on_text_delta`, `on_tool_call`, etc.) now return boxed futures. `on_tool_call_intercept` remains sync — it's a pure policy decision.
- **Breaking:** Remove `Transport::write_sync()`. The async `AgentObserver` trait eliminates the need for a synchronous write path — `RpcObserver` now uses `Transport::write_message().await` directly.
- *(rpc)* `RpcObserver` writes JSON-RPC notifications via `write_message().await` instead of the removed `write_sync`.
- *(ext)* `DenoObserver` calls extension hooks via direct `.await` instead of `tokio::spawn` fire-and-forget, eliminating race conditions during shutdown.
- *(core)* `classify_call`/`advance_to_next_call`/`classify_first_call` are now async; restructured mutual recursion into a loop to avoid async recursion boxing.

### Migration

If you implement `AgentObserver`:
- Add `#[async_trait]` to your `impl AgentObserver` blocks
- Change `fn on_*` to `async fn on_*`
- Add `.await` at every call site (e.g., `observer.on_text_delta(delta).await`)

If you implement `Transport`:
- Remove the `write_sync` method (no longer required by the trait)

## [0.77.2] - 2026-06-14

### 🚀 Features

- *(rpc)* Extract pluggable `Transport` trait with `StdioTransport` implementation, decoupling the JSON-RPC loop from stdin/stdout. Enables future WebSocket, Unix socket, and TCP transports without modifying dispatch logic.

## [0.77.1] - 2026-06-13

### 🚀 Features

- *(rho-ai)* Request stream usage from providers via stream_options
## [0.77.0] - 2026-06-13

### 🚀 Features

- *(rpc)* Add resumeSession and listTools JSON-RPC methods

### 🐛 Bug Fixes

- *(tools)* Resolve 31 clippy warnings across hashline, edit, file_ops

### 🎨 Styling

- *(tools)* Run cargo fmt on new modules, suppress too_many_lines

### ⚙️ Miscellaneous Tasks

- Update dependencies and refactor rpc variable naming
- Remove outdated PLAN.md

# Changelog

## [0.76.0] - 2026-06-10

### 🚀 Features

- *(instrumentation)* Add structured tracing across rho-ai, rho-core, rho-tools, and rho RPC (~115 log points)
- *(app)* Extract `SessionConfig`/`SessionMode` from 10-param `build_session`
- *(tools)* Split `files.rs` god object (2022 lines) into `hashline.rs`, `edit.rs`, `file_ops.rs`

### 🐛 Bug Fixes

- *(tests)* Use epsilon comparison for float assertions in `ApiUsage` tests

### 🚜 Refactor

- Remove unused `client_factory` and `Default` impl from `RhoAiClient`
- Remove `rho-eval` and `rho-bench` crates

### 📚 Documentation

- Remove rho-eval and rho-bench references from all docs, clean Phase wording

### ⚙️ Miscellaneous Tasks

- Remove `.plans/` directory

## [0.75.0] - 2026-06-10

### 🚀 Features

- *(session)* Add ApiUsage tracking for cumulative token counts

## [0.74.0] - 2026-06-10

### 🚀 Features

- *(tools)* Add batch_read for multi-file reads in a single turn

### ⚙️ Miscellaneous Tasks

- *(release)* Prepare 0.74.0

## [0.73.0] - 2026-06-10

### 🚀 Features

- *(provider)* Config-as-truth model resolution, zero network at startup
- *(provider)* Add agent.provider for provider-first model selection
- *(reasoning)* Send reasoning_effort parameter to thinking-capable models

### 📚 Documentation

- Update model resolution docs for config-as-truth
- Final cleanup — remove stale REPL references, add reasoning_effort

### ⚙️ Miscellaneous Tasks

- *(release)* Prepare 0.73.0

## [0.72.0] - 2026-06-10

### 🐛 Bug Fixes

- *(tests)* Eliminate flaky persist tests with UUID-based isolation

### 🚜 Refactor

- *(repl)* Remove rho-repl crate
- *(prompts)* Slash system prompt by ~50% to reclaim context window
## [0.71.3] - 2026-06-08

### 🐛 Bug Fixes

- *(agent)* Teach cwd parameter instead of cd chaining for subdirectory work
## [0.71.2] - 2026-06-08

### 🐛 Bug Fixes

- Add backticks around provider names in doc comment
- *(client)* Add timeouts and logging to list_models for reliable /providers reachability
- *(client)* Make ModelInfo object field optional for OpenRouter compat
## [0.71.1] - 2026-06-08

### 🐛 Bug Fixes

- *(provider)* Fixed model listing for providers with non-standard base paths (OpenRouter `/api/v1/…`, Groq `/openai/v1/…`) — `list_models` now derives the models URL from the chat-completions endpoint instead of hardcoding `/v1/models`

## [0.69.1] - 2026-06-07

### 🐛 Bug Fixes

- *(provider)* `/model` now discovers and switches the correct provider when changing models at runtime — previously only updated the session model string, leaving requests routed to the startup provider
- *(rpc)* `setModel` response now includes the active provider name
- *(repl)* `/model` output now shows the active provider alongside the model name

## [0.68.1] - 2026-06-06

### 🚀 Features

- *(rpc)* [**breaking**] Switch to JSON-RPC 2.0 protocol

## [0.68.0] - 2026-06-06

### ⚙️ Miscellaneous Tasks

- *(release)* Prepare 0.67.0
## [0.67.0] - 2026-06-06

### 🐛 Bug Fixes

- Add missing backtick in doc comment, add .gitattributes for LF

### ⚙️ Miscellaneous Tasks

- *(release)* Prepare 0.66.0
## [0.66.0] - 2026-06-06

### 🛠️ Fixes

- Set extension sandbox cwd to project root instead of extension directory — user-level and project-level extensions can now read/write project files via relative paths
- Fix system prompt instructing model to write extensions to `~/.rho/extensions/` (outside sandbox) — changed to `<project>/.rho/extensions/`
- Add command denylist and cwd enforcement to extension `rho.runCommand()` — parity with built-in `RunCommand` tool
- Clarify network access in system prompt — no direct internet, but extensions may provide it when enabled via `network = true`
- Warn to stderr when no project marker is found and CWD becomes the sandbox root

### 🗑️ Removals

- Remove dead `SandboxConfig` struct and `sandbox.enabled` config field — the sandbox is always enabled and cannot be disabled

## [0.58.0] - 2026-05-31

### 🚀 Features

- Enhanced context management: phase-aware compaction summaries, selective turn-internal eviction, tool-specific structural outlines, session phase detection, model-aware token estimation, auto-compaction
- Add `session_summary` tool for context recovery
- Add priority pinning for eviction protection
- Structured JSON output for `CargoTest` via `--format json`
- Configurable `completion_reserve` in `config.toml`
- Add progress checkpointing instructions to system prompt
- System prompt teaches agents they can author TypeScript extensions

### 🛠️ Fixes

- Fix UTF-8 char boundary panics in compaction and REPL truncation
- Fix bare `/model` command (now lists models instead of erroring)
- Fix Windows test failures in rho-ext
- Fix extension config reload from disk on `/reload`
- Fix JSON handling in web-probe extension
- Fix loaded extensions not injected into system prompt
- Remove context-pressure nudge, superseded by structural mechanisms
- Relax hashline perf test threshold for CI runners

### 🏗️ Refactors

- Split `session.rs` into 9 submodules (builder, accessors, extensions, context, tree, truncation, append, header/stats)
- Reduce tool-result amplification with stricter truncation
- Fix all 69 rustdoc warnings across workspace

## [0.54.0] - 2026-05-29

### 🛠️ Fixes

- Fix `console.time`/`console.timeEnd` bug in extension host shim
- Add `network` risk level for `rho.fetchUrl()` tool
- Accept JSON Schema parameter definitions in extension tool manifests
- Collapse `HostState` fields for simpler initialization

## [0.53.0] - 2026-05-29

### 🚀 Features

- Replace one-off `HttpExecutor` with general-purpose `AsyncDispatcher` for safe async→sync bridging
- Add standard Web API shims for extensions: `console`, `fetch()`, `URL`, `URLSearchParams`, `Headers`, `Response`, `Request`, `btoa`/`atob`, `TextEncoder`/`TextDecoder`, `structuredClone`, `setTimeout`/`setInterval` (stubs)
- Add `op_rho_url_parse`, `op_rho_url_parse_search_params`, `op_rho_url_serialize_search_params` ops (backed by `url` crate)
- Add boilerplate-reduction macros: `err!`, `json!`, `require_perm!`, `require_field!`, `js_fn!`, `js_json_fn!`, `rho_js!`, `ops_list!`

### 🛠️ Internal

- Change extension JS loading from ESM to plain `js` scripts (deno_core 0.401.0 limitation)
- Block-scope `std_shim.js` to avoid `const` collisions with `host_shim.js`
- Refactor existing ops to use new macros (-76 lines boilerplate)

### 🧪 Tests

- Add 74 new tests (219 unit + 7 integration, all passing)

## [0.52.0] - 2026-05-29

### 🚀 Features

- Add `rho.fetchUrl()` host op for HTTP requests from extensions (requires `network = true` permission)
- Add `HttpExecutor` background thread for async I/O from synchronous V8 ops
- Add `allow_network` permission to extension `HostState`

### 🛠️ Fixes

- Switch extension thread backing tokio runtime from `current_thread` to multi-threaded, fixing flaky async I/O (hyper cancels requests on `current_thread`)
- Fix `web-fetch` extension calling `rho.fetchUrl()` which did not exist

## [0.51.0] - 2026-05-28

### 🚀 Features

- Wire rho-ext extension system into the rho binary — extensions are discovered, loaded, and registered at startup
- Add `/reload` REPL command for hot-reloading extensions at runtime
- Add `/extensions` REPL command to list loaded extension names
- Add `CompositeObserver` to fan out agent-loop events to REPL + extension observers (first Block wins for interception)
- Propagate model changes to extensions via `/model` and RPC `set_model`
- Fire extension `onLoad` hooks after app construction
- Add `loaded_names()` and `set_model_all()` to `ExtensionLoader`

### 🐛 Bug Fixes

- Fix tracing log output silently dropped — `WorkerGuard` is now stored in `App` to keep the non-blocking writer alive for the full application lifetime


## [0.50.0] - 2026-05-28

### 🚀 Features

- **(rho-ext)** Add `ExtensionLoader` with hot-reload support — mtime-based change detection, selective respawn, automatic tool registry update (12 tests)
- **(rho-core)** Add `ToolRegistry::unregister` and `unregister_by_prefix` for dynamic tool management during hot reload (5 tests)
- **(rho-ext)** Add `ExtensionConfig` and `ExtensionPermissions` in rho-core config — TOML `[extensions]` section with enabled/disabled allowlists, default and per-extension permission overrides (10 tests)
- **(rho-ext)** Add `filter_by_config` and `resolve_permissions` to discovery pipeline — config-driven extension filtering (7 tests)
- **(rho-ext)** Ship `rho.d.ts` type definitions for extension author IntelliSense — `ExtensionManifest`, `ToolDefinition`, `RhoGlobal`, and all supporting types

## [0.49.0] - 2026-05-28

### 🚀 Features

- **rho-ext**: Add TypeScript extension runtime with V8 isolate, manifest extraction, module loader, and host functions (50 tests)

## [0.47.1] - 2026-05-26

### 🚀 Features

- *(repl)* Add \paste command for multi-line input
- Add `-c`/`--continue` flag to resume the last session, `/sessions` REPL command
- Add context window status bar and `/status` REPL command
- Scaffold rho-ai crate with unified types, trait, SSE parser, and retry
- *(rho-ai)* Implement OpenAI-compatible provider
- *(rho-core)* Wire rho-ai into rho-core, replace LocalChatClient

### 🐛 Bug Fixes

- Write REPL observer output to stdout instead of stderr
- Set mtime on both files in find_latest test to prevent CI flake
- Move approval gate and REPL error output to stdout to prevent stderr colour leakage
- Strip ANSI escape codes from shell command output
- Make completions_url idempotent, clean up tests

### 💼 Other

- Rho-ai-openai-provider into trunk

### 🚜 Refactor

- Redesign agent loop as state machine, extract LoopParams
- Unify LLM types on rho-ai, replace ChatClient with LlmService (Phases 1-3)
- Extract send_streaming into three testable helpers
- Replace ToolSchema with rho_ai::ToolDefinition in Session and ToolRegistry
- Rewrite Session::send_current() to use LlmService
- Remove ChatClient trait and deprecated adapters (Phase 5)

### 📚 Documentation

- Add session discovery & context visibility phase plan, update roadmap
- Sync documentation with 0.45.0-0.46.0 features

### 🎨 Styling

- Collapse ShellOutput::new call to single line in test

### ⚙️ Miscellaneous Tasks

- *(rho-core)* Clean up LocalChatClient references
- Resolve clippy lints across rho-ai and rho-core
- Clean up stale comment in Provider::llm_service()

---

## [0.41.1] - 2026-05-21

### 🐛 Bug Fixes

- *(tools)* **Hashline collision saturation** — expanded hash from 2 characters (256 values, 22% collision rate on a 106-line file) to 4 characters (65,536 values, 1.9% collision rate). Birthday-problem 50% threshold moves from ~19 lines to ~302 lines.
- *(tools)* **Hashline retry spiral** — replaced hard-fail on hash mismatch with tiered fuzzy anchor matching: exact match → relax on high-information lines → neighborhood search ±5 lines → hard fail with fresh hashes. Eliminates the model round-trip penalty on stale anchors after chained edits.
- *(tools)* **Diff display bug** — `format_hashline_diff` was showing new content on both `-` and `+` lines of a modification. The `-` line now correctly shows old content.
- *(tools)* **Fresh anchors block** — successful edits now include a `<fresh-anchors>` block with ±5 lines of freshly-hashed context around changed regions, giving the model actionable anchors for chained edits without re-reading.

### 🧪 Evaluation

- Validated against deepseek-v4-flash via OpenRouter: 8/10 eval scenarios pass (consistent with pre-fix baseline). No hashline-related regressions or stuck loops observed.

---

## [0.41.0] - 2026-05-21

### ✨ New Features

- *(tools)* **Hashline editing** — `read_file` now outputs content with `LINE#HASH:` prefix by default, providing content-addressed line references for reliable editing.
- *(tools)* `edit_file` accepts hashline anchors (`{op, pos, lines}`) for replace, append, prepend, and delete operations. Hash mismatches fail with fresh hashes for the surrounding ±3 lines.
- *(tools)* Successful hashline edits return a `<diff>` block with hashline anchors for chained editing without re-reading.
- *(core)* System prompt updated with hashline editing workflow and examples.
- *(tools)* New module `rho-tools/src/hashline.rs` — custom 2-character hash computation (alphabet `ZPMQVRWSNKTXJBYH`, 256 combinations, zero dependencies).

### 🔄 Changed

- *(tools)* `read_file` default output format is now hashline (opt-out via `hashline: false`).
- *(tools)* `edit_file` description updated to document hashline operations.
- *(tools)* Legacy `old_text`/`new_text` format continues to work; mixed hashline+legacy edits supported.
- *(eval)* Scenario 06 verifier broadened to accept all valid Option-handling patterns (`match`, `if let`, `.copied()`, `.and_modify()`), not just entry-API shortcuts.

---

## [0.36.9] - 2026-05-17

### ✨ New Features

- *(tools)* Add `rustdoc_lookup` tool — resolves Rust stdlib queries to local
  rustdoc HTML, extracts documentation, and returns it to the model without
  network access. Supports bare names (Vec), qualified paths
  (std::collections::HashMap), method queries (Option::map), primitives,
  macros, and section filtering.
- *(eval)* Add scenario 06 — tests that the agent can use rustdoc_lookup to
  understand HashMap::get return type and fix a compilation error.

### 🔄 Changed

- *(core)* Send `max_tokens` in API requests (set to completion reserve) so
  thinking/reasoning models receive explicit output budget from the server.

## [0.36.5] - 2026-05-16

### 🐛 Bug Fixes

- *(repl)* Fix REPL hang using tokio::spawn_blocking for stdin reads
- *(repl)* Properly isolate blocking stdin operations from async runtime
- *(deps)* Remove unnecessary tracing dependency from rho binary
- *(deps)* Keep io-std feature in tokio for spawn_blocking compatibility

### 🧹 Cleanup

- Remove all temporary debugging code from REPL
- Clean up debug output from main function
- Remove test files created during debugging

---

## [0.36.4] - 2026-05-16

### 🐛 Bug Fixes

- *(repl)* Fix REPL hang caused by reqwest 'stream' feature interfering with blocking stdin
- *(repl)* Replace blocking stdin with async stdin (tokio::io::stdin()) to work with streaming
- *(deps)* Add 'io-util' feature to tokio for async stdin support

---

## [0.36.3] - 2026-05-16

### 🐛 Debug

- Add stderr debug output and tracing dependency to diagnose empty log files
- Add tracing test log on startup to verify logging system works

---

## [0.36.2] - 2026-05-15

### 🐛 Bug Fixes

- *(debug)* Add enhanced logging for SSE stream parsing to diagnose REPL output issues

---

## [0.36.1] - 2026-05-15

### 🐛 Bug Fixes

- *(core)* Fix streaming bug where `stream: false` was sent instead of `stream: true`, causing no model output

---

## [0.35.2] - 2026-05-12

### 🚜 Refactor

- Consolidate `single_text_turn` and `single_tool_turn` helpers into rho-test-helpers
- Rename `phase_2_5_tests.rs` to `session_integration_tests.rs` for clarity

### 🧪 Testing

- Update test documentation to reflect new helpers in rho-test-helpers

---

## [0.35.0] - 2026-05-11

### 🚀 Features

- *(cli)* Make model and system prompt configurable via CLI arguments
- *(core)* Implement Phase 1a agent loop and Phase 1b security surface
- Resolve Phase 1 review items
- *(core)* Add ShellExecutor trait and PowerShellExecutor implementation
- *(tools)* Add command denylist, path normalization, and working directory warning
- Add ListDir and EditFile tools, multi-tool-call support (v0.7.0)
- Implement minimal config loader (Phase 2, Task 6)
- Config-driven redaction (task 7) and PowerShell-aware prompt (task 8)
- Egress enforcement, provider consent warning, expanded deserialization tests (Phase 2 Tasks 10–12)
- Configurable token budget, raise default 8K → 32K (Phase 2 Task 13)
- Cross-platform support, auto-detect model/project, compact prompt, HTTP error retryability
- Add structured tracing instrumentation for data model assessment
- Add --prompt-file CLI flag and amnesia test scenarios
- *(core)* Add EntryId newtype and uuid dependency (Phase 2.5, tasks 1–2)
- *(core)* Add Entry, EntryPayload, EntryResolution, CompactionSummary types (Phase 2.5, task 3)
- *(core)* Add Session, SessionHeader, SessionId, TokenEstimator (Phase 2.5, task 4)
- *(core)* Fix context window amnesia bug, add Phase 2.5 session tree foundation
- *(core)* Add tree navigation and context building (Phase 2.5, tasks 7–8)
- *(session)* Add CompactionStrategy trait and MechanicalCompactionStrategy (Phase 2.5 Task 9)
- *(session)* Add ExtensionEntry and ExtensionMessageEntry traits (Phase 2.5 Task 10)
- Wire agent loop to Session, add JSONL persistence, update binary and docs (Phase 2.5 Tasks 11-15)
- Add working directory awareness (Phase 3 CWD tasks 1-3)
- Adaptive context fixes 1-2, details store, budget diagnostics, cleanup
- Stuck-loop detection, run_command cwd parameter, edit_file hint improvements
- Context:end sentinel, SessionEnded trailer, improved edit_file hints
- *(phase-3)* Add rho-highlight crate with tree-sitter Rust grammar
- Add CargoCheck tool with structured diagnostic parsing (Phase 3 Task 2)
- Add CargoClippy tool (Phase 3 Task 3)
- Add RustcExplain tool (Phase 3 Task 4)
- Add CargoTest tool (Phase 3 Task 5)
- Add CargoFix tool (Phase 3 Task 6)
- Add AST context for diagnostic spans (Phase 3 Tasks 7-8)
- Add tree-sitter node-splitting validation to EditFile (Phase 3 Task 9)
- Add Rust-aware system prompt extension (Phase 3 Task 10)
- Create rho-eval behavioural benchmark suite (Phase 3 Task 12)
- Surface reasoning content from reasoning models in agent output
- Add show_reasoning config flag (default: summary-only)
- Add rho-bench multi-model benchmark harness
- Add external model provider support and OpenRouter integration for rho-bench
- *(rho)* Add CLI flags for endpoint, api-key-env, and max-iterations

### 🐛 Bug Fixes

- *(test)* Pin base_prompt SHA-256 to LF hash for CI compatibility
- *(test)* Correct base_prompt SHA-256 hash in pinned test
- *(test)* Normalize line endings before hashing base_prompt SHA-256
- *(security)* Address H1–H6 from Phase 2 review
- Address M1, M3, M9, M10, M11, M12 from Phase 2 review
- Address L1, L4, L7, L9, L11, L12 from Phase 2 review
- Default tracing filter to info when RHO_LOG is unset
- Clean up tracing instrumentation
- *(edit_file)* Detect regex patterns in old_text and surface diagnostic hint
- Append tool result even when tool execution fails
- Detect finish_reason=length and recover instead of silently dropping response
- Handle empty stop responses and unblock context window eviction
- Resolve relative paths against sandbox root in file tools
- *(eval)* Correct E0308 verifier false negative
- Inline format args and isolate config test from user config
- *(rho)* Auto-allow egress host when --endpoint is set

### 💼 Other

- Program functions end to end, takes a chat message, send it to the model, returns the response and prints it to the console
- Add github workflow to build docs

### 🚜 Refactor

- Consolidate assert_no_orphan_tool_results into rho-test-helpers
- Remove egress enforcement

### 📚 Documentation

- Add AGENTS.md and fix trailing semicolon lint
- *(plans)* Add data model and tree-sitter goals to roadmap
- *(plans)* Add TDD discipline and test suite audits to all phases
- *(plans)* Add dependency philosophy and per-phase dependency analysis
- Split roadmap into phase files, scaffold mdbook docs
- *(plans)* Add Phase 2 pre-planning and ShellExecutor task plan
- *(plans)* Add combined summary for Phase 2 tasks 1 and 2
- *(plans)* Add token budget configurability and close context management gap
- Add Phase 2.5 adaptive-resolution context plan to .plans
- Mark Phase 2 complete, add Phase 2.5 to roadmap
- Add 5 prompt scenarios exercising Rust tooling
- Add bash scenario runners and mark Phase 3 complete in plan docs
- Add Phase 4 readiness assessment
- Fill in all TODO stubs, update book to reflect current state
- Add external provider guide and startup validation for non-OpenAI endpoints
- Remove egress references and add new CLI flags

### 🧪 Testing

- Add CargoCheck → EditFile → CargoCheck integration test (Phase 3 Task 11)
- Extract JSON fixtures and add fixture-based tests (Phase 3 Task 13)
- Add alternate prompt variants for Scenario 01

### ⚙️ Miscellaneous Tasks

- Initial project scaffold
- Bump version to 0.1.1
- Resolve clippy lints from CI
- *(release)* Prepare 0.2.2
- *(release)* Prepare 0.3.0
- Add CI and security audit GitHub workflows, bump version to 0.3.1
- *(release)* Prepare 0.4.0
- Update release.toml for cargo-release 1.x
- Update plan to reflect completed phases, clean up test arrtifacts
- *(release)* Prepare 0.6.0
- *(release)* Prepare 0.11.0
- Add logs/ to .gitignore
- Update plans to match status of code base
- *(release)* Prepare 0.23.0
- Cleanup of test suite
- *(release)* Bump version to 0.27.0
- *(release)* Bump version to 0.28.0 — Phase 3 complete
- Fix clippy pedantic warnings across rho-bench and rho-eval
- *(release)* Bump version to 0.34.0