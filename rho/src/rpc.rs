//! Headless JSON-RPC 2.0 mode — transport-agnostic.
//!
//! In RPC mode rho reads JSON-RPC 2.0 requests from a [`Transport`] and
//! writes JSON-RPC 2.0 responses back. Streaming events are delivered as
//! JSON-RPC notifications (no `id` field).
//!
//! The transport is pluggable: [`StdioTransport`] (newline-delimited JSON
//! over stdin/stdout) is the default, but any implementation of the
//! [`Transport`] trait works (WebSocket, Unix socket, TCP, etc.) without
//! changes to the dispatch logic.
//!
//! # Protocol
//!
//! Every request must be a JSON object with `jsonrpc: "2.0"`, a `method` field,
//! optional `params`, and a numeric or string `id` for response correlation.
//!
//! ## Methods (client → rho)
//!
//! | Method             | Params                      | Description                        |
//! |--------------------|-----------------------------|------------------------------------|
//! | `prompt`           | `{message: string}`         | Send a user message to the agent   |
//! | `abort`            | —                           | Cancel the current operation       |
//! | `clear`            | —                           | Clear conversation history         |
//! | `getState`         | —                           | Return model, provider, and cwd  |
//! | `getMessages`      | —                           | Return fitted model context |
//! | `getHistory`       | —                           | Return original active-branch conversation |
//! | `setModel`         | `{model: string}`          | Switch model (`id` or `provider:id`) |
//! | `listModels`       | —                           | List available models from providers |
//! | `listProviders`    | —                           | List configured providers with reachability |
//! | `getSessionStats`  | —                           | Return token budget / usage info   |
//! | `listSessions`     | —                           | List previous sessions for project |
//! | `compact`          | —                           | Trigger context compaction         |
//! | `resumeSession`    | `{path: string}`            | Resume a previous session from JSONL |
//! | `listTools`        | —                           | List registered tools with schemas |
//!
//! ## Notifications (rho → client)
//!
//! | Method              | Params                              | Description                         |
//! |---------------------|-------------------------------------|-------------------------------------|
//! | `ready`             | —                                   | Emitted once on startup             |
//! | `agent/start`       | —                                   | Agent began processing a prompt     |
//! | `agent/end`         | `{reply: string}`                   | Agent finished; full text reply     |
//! | `agent/error`       | `{error: string}`                   | Agent loop encountered an error     |
//! | `state/change`      | `{state: string}`                   | Loop state transition               |
//! | `message/delta`     | `{delta: string}`                   | Streaming text chunk                |
//! | `reasoning/delta`   | `{delta: string}`                   | Streaming reasoning chunk           |
//! | `tool/call`         | `{name, arguments}`                 | Model requested a tool call         |
//! | `tool/result`       | `{name, is_error, output}`          | Tool finished executing             |
//! | `tool/denied`       | `{name}`                            | Tool call denied by approval gate   |
//! | `approval/request`  | `{tool, arguments, risk}`           | Approval required; send response    |
//!
//! ## Approval flow
//!
//! When rho emits an `approval/request` notification it blocks until it reads
//! an `approvalResponse` method from the transport:
//!
//! ```json
//! {"jsonrpc": "2.0", "method": "approvalResponse", "params": {"approved": true}, "id": 2}
//! ```
//!
//! Sending `approved: false` denies the tool call and lets the agent continue.
//!
//! ## Error codes
//!
//! Standard JSON-RPC 2.0 error codes are used:
//!
//! | Code   | Meaning              |
//! |--------|----------------------|
//! | -32700 | Parse error          |
//! | -32600 | Invalid request      |
//! | -32601 | Method not found     |
//! | -32602 | Invalid params       |
//! | -32603 | Internal error       |

use crate::app::App;
use crate::wire_conversions::{
    agent_end_wire, risk_label, session_stats_wire, state_name, with_api_usage,
};
use anyhow::Result;
use async_trait::async_trait;
use rho_core::{
    AgentObserver, ChatMessage, ContentBlock, ModelToolCall, ToolResult, agent::SteeringQueue,
    tool::CancellationToken,
};
use rho_protocol::{
    AgentErrorParams, AgentStartParams, ApprovalRequestParams, BranchEntry, EmptyResult,
    ExportSessionResult, ForkResult, GetHistoryResult, GetMessagesResult, GetStateResult,
    ImportSessionParams, ImportSessionResult, ListBranchesResult, ListModelsResult,
    ListProvidersResult, ListSessionsResult, ListToolsResult, MessageDeltaParams, ModelEntry,
    NameBranchParams, NameBranchResult, NewSessionResult, PromptErrorResult, PromptParams,
    PromptResult, ProviderEntry, ReadyParams, ReasoningDeltaParams, ResumeSessionParams,
    ResumeSessionResult, ServerFeatures, ServerLimits, SessionEntry, SetModelParams,
    SetModelResult, StateChangeParams, SwitchBranchParams, SwitchBranchResult, ToolCallParams,
    ToolDeniedParams, ToolEntry, ToolResultParams, UsageContextWire, UsageDeltaWire, UsageParams,
    notification,
};
use rho_protocol::{ReadResult, StdioTransport, Transport};
use serde_json::{Value, json};
use std::io;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

// ── JSON-RPC 2.0 Error codes ───────────────────────────────────────────────────

/// Parse error: Invalid JSON was received.
#[allow(dead_code)]
const PARSE_ERROR: i32 = -32700;
/// Invalid request: The JSON sent is not a valid Request object.
const INVALID_REQUEST: i32 = -32600;
/// Method not found: The method does not exist / is not available.
const METHOD_NOT_FOUND: i32 = -32601;
/// Invalid params: Invalid method parameter(s).
const INVALID_PARAMS: i32 = -32602;
/// Internal error: Internal JSON-RPC error.
const INTERNAL_ERROR: i32 = -32603;

// ── Transport helper ────────────────────────────────────────────────────────────

/// Send a single JSON-RPC message via the transport, discarding I/O errors.
async fn send(transport: &dyn Transport, value: &Value) {
    let _ = transport.write_message(value).await;
}

// ── JSON-RPC response builders ────────────────────────────────────────────────

/// Build a successful JSON-RPC response.
#[allow(clippy::needless_pass_by_value)]
fn success_response(id: &Value, result: impl serde::Serialize) -> Value {
    json!({
        "jsonrpc": "2.0",
        "result": serde_json::to_value(result).unwrap_or_default(),
        "id": id
    })
}

/// Build a JSON-RPC error response.
fn error_response(id: &Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "error": {
            "code": code,
            "message": message
        },
        "id": id
    })
}

// ── RpcObserver ───────────────────────────────────────────────────────────────

/// Forwards agent-loop events to the RPC client as JSON-RPC notifications.
///
/// Now that [`AgentObserver`] is async, the observer can write notifications
/// directly via [`Transport::write_message`], eliminating the `write_sync`
/// hack and `tokio::spawn` workarounds.
struct RpcObserver {
    /// Shared transport handle.
    transport: Arc<dyn Transport>,
}

#[async_trait]
impl AgentObserver for RpcObserver {
    async fn on_state_change(&self, state: rho_core::AgentState) {
        let _ = self
            .transport
            .write_message(&notification(
                "state/change",
                &StateChangeParams {
                    state: state_name(&state).into(),
                },
            ))
            .await;
    }

    async fn on_text_delta(&self, delta: &str) {
        let _ = self
            .transport
            .write_message(&notification(
                "message/delta",
                &MessageDeltaParams {
                    delta: delta.into(),
                },
            ))
            .await;
    }

    async fn on_reasoning_delta(&self, delta: &str) {
        let _ = self
            .transport
            .write_message(&notification(
                "reasoning/delta",
                &ReasoningDeltaParams {
                    delta: delta.into(),
                },
            ))
            .await;
    }

    async fn on_tool_call(&self, name: &str, arguments: &str) {
        let _ = self
            .transport
            .write_message(&notification(
                "tool/call",
                &ToolCallParams {
                    name: name.into(),
                    arguments: arguments.into(),
                },
            ))
            .await;
    }

    async fn on_tool_result(&self, name: &str, result: &ToolResult) {
        let _ = self
            .transport
            .write_message(&notification(
                "tool/result",
                &ToolResultParams {
                    name: name.into(),
                    is_error: result.is_error,
                    output: result.output.clone(),
                },
            ))
            .await;
    }

    async fn on_tool_denied(&self, name: &str) {
        let _ = self
            .transport
            .write_message(&notification(
                "tool/denied",
                &ToolDeniedParams { name: name.into() },
            ))
            .await;
    }

    async fn on_usage(
        &self,
        iteration: u32,
        usage: &rho_core::IterationUsage,
        context: &rho_core::session::ContextStats,
    ) {
        let _ = self
            .transport
            .write_message(&notification(
                "usage",
                &UsageParams {
                    iteration,
                    usage: UsageDeltaWire {
                        input_tokens: usage.input_tokens,
                        output_tokens: usage.output_tokens,
                        cached_tokens: usage.cached_tokens,
                        cost: usage.cost,
                        request_count: usage.request_count,
                    },
                    context: UsageContextWire {
                        estimated_used: context.estimated_used as u64,
                        context_window: context.context_window as u64,
                        completion_reserve: context.completion_reserve as u64,
                        utilization_percent: context.utilization_percent(),
                    },
                },
            ))
            .await;
    }
}

// ── RpcApprovalGate ───────────────────────────────────────────────────────────

/// A shared, single-consumer receiver for `approvalResponse` messages.
///
/// The reader task pushes every `approvalResponse` here; the approval gate
/// (one in flight at a time) locks and receives. Wrapped in
/// [`tokio::sync::Mutex`] because [`mpsc::UnboundedReceiver::recv`] needs
/// `&mut self`, and in [`Arc`] so each turn's gate can hold a clone.
type ApprovalReceiver = Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<Value>>>;

/// A resettable shared cancellation token.
///
/// [`CancellationToken`] from `tokio_util` is a one-way ratchet — once
/// `cancel()` fires it stays cancelled forever (there is no `reset`).
/// Wrapping it in `Arc<Mutex<…>>` lets `handle_prompt` swap in a fresh
/// token before each turn so that a prior `abort` doesn't poison every
/// subsequent turn. Both the reader task (which fires `abort`) and
/// `handle_prompt` (which feeds the token into `LoopParams`) hold clones
/// of this `Arc`, so they always see the *live* token.
///
/// The `std::sync::Mutex` is safe here: the lock is never held across an
/// `.await` (lock → check/swap → drop in one synchronous block), matching
/// the pattern used for [`ApprovalReceiver`].
type SharedCancel = Arc<std::sync::Mutex<CancellationToken>>;

/// Writes an `approval/request` notification and awaits the matching
/// `approvalResponse` on the [`ApprovalReceiver`] (fed by the reader task),
/// rather than reading the transport directly — so the reader keeps ownership
/// of all transport reads.
struct RpcApprovalGate {
    /// Shared transport handle (used only to write the request notification).
    transport: Arc<dyn Transport>,
    /// Approval-response channel fed by the concurrent reader.
    approval_rx: ApprovalReceiver,
}

#[async_trait]
impl rho_core::ApprovalGate for RpcApprovalGate {
    async fn request_approval(
        &self,
        call: &ModelToolCall,
        risk: rho_core::ToolRisk,
    ) -> rho_core::ApprovalDecision {
        let _ = self
            .transport
            .write_message(&notification(
                "approval/request",
                &ApprovalRequestParams {
                    tool: call.function.name.to_string(),
                    arguments: call.function.arguments.clone(),
                    risk: risk_label(risk).into(),
                },
            ))
            .await;

        // Await the response on the channel the reader feeds. A response that
        // arrives before the gate awaits is buffered by the unbounded channel,
        // so there is no race with the reader. EOF (sender gone) → deny.
        let response = self.approval_rx.lock().await.recv().await;
        match response {
            // `response` is the `approvalResponse` params object
            // (`{approved, message?}`), forwarded by the reader.
            Some(v) => {
                let approved = v["approved"].as_bool().unwrap_or(false);
                let message = v["message"].as_str().map(String::from);
                if approved {
                    rho_core::ApprovalDecision::Approved
                } else if let Some(msg) = message {
                    rho_core::ApprovalDecision::Redirect { message: msg }
                } else {
                    rho_core::ApprovalDecision::Denied
                }
            }
            None => rho_core::ApprovalDecision::Denied,
        }
    }
}

// ── run_rpc / run_rpc_on ──────────────────────────────────────────────────────

/// Run the agent in headless JSON-RPC mode with real stdin/stdout.
///
/// # Errors
///
/// Returns an error if the transport fails unexpectedly.
pub async fn run_rpc(app: App) -> Result<()> {
    let transport: Arc<dyn Transport> = Arc::new(StdioTransport::new(
        // StdioTransport requires BufRead + Send; StdinLock is not Send.
        #[allow(clippy::bufreader_stdin)]
        io::BufReader::new(io::stdin()),
        io::stdout(),
    ));
    run_rpc_on(app, transport).await
}

/// Core JSON-RPC loop — transport-agnostic.
///
/// Emits a `ready` notification, then spins up a **concurrent reader task**
/// that owns the transport and demuxes every inbound message (see
/// [`demux_request`]). Time-sensitive messages — steering nudges,
/// `approvalResponse`, and `abort` — are routed to side channels so they are
/// handled even while a turn is running; ordinary prompts and queries are
/// queued as [`WorkItem`]s for this task, which owns `&mut App` and processes
/// them serially. Exits cleanly on transport disconnect.
///
/// Resolve a live per-turn cancellation token from the shared slot.
///
/// Each turn must run against a *live* token so a mid-turn `abort` (which
/// cancels the shared slot) can reach it. A prior `abort` leaves the shared
/// token cancelled forever, so when that is detected the slot is replaced
/// with a fresh token and the turn receives a clone of it.
///
/// Writing the fresh token *back into the slot* is the load-bearing detail:
/// an earlier version returned a disconnected `CancellationToken::new()`
/// without resetting the slot, so the first `abort` of the session worked but
/// every subsequent `abort` cancelled an already-dead token and silently
/// no-op'd the running turn.
///
/// Mutex poison is recovered silently and independently of cancellation
/// state (a poison does not, by itself, warrant a fresh token).
fn resolve_turn_cancel(cancel: &SharedCancel) -> CancellationToken {
    let mut token = cancel
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if token.is_cancelled() {
        debug!("resetting cancel slot left cancelled by a prior abort");
        let fresh = CancellationToken::new();
        *token = fresh.clone();
        fresh
    } else {
        token.clone()
    }
}

/// # Errors
///
/// Returns an error if the transport fails unexpectedly.
pub(crate) async fn run_rpc_on(mut app: App, transport: Arc<dyn Transport>) -> Result<()> {
    send(&*transport, &notification("ready", &ReadyParams {})).await;
    info!("RPC server started, emitting ready notification");

    let steering = SteeringQueue::new();
    let (work_tx, mut work_rx) = mpsc::unbounded_channel::<WorkItem>();
    let (approval_tx, approval_rx) = mpsc::unbounded_channel::<Value>();
    let approval_rx: ApprovalReceiver = Arc::new(tokio::sync::Mutex::new(approval_rx));
    let cancel: SharedCancel = Arc::new(std::sync::Mutex::new(app.agent.cancel().clone()));

    // Concurrent reader: owns the transport, classifies every inbound message,
    // and routes it. It never touches `&mut App` — only the main task below does
    // — which keeps the borrow rules sane while allowing steering/approval/
    // abort messages to arrive mid-turn.
    let reader = tokio::spawn({
        let transport = Arc::clone(&transport);
        let steering = steering.clone();
        let cancel = Arc::clone(&cancel);
        async move {
            loop {
                let request = match transport.read_message().await {
                    ReadResult::Message(v) => v,
                    ReadResult::ParseError(e) => {
                        warn!(error = %e, "JSON-RPC parse error");
                        send(
                            &*transport,
                            &error_response(
                                &Value::Null,
                                PARSE_ERROR,
                                &format!("Parse error: {e}"),
                            ),
                        )
                        .await;
                        continue;
                    }
                    ReadResult::Eof => {
                        debug!("transport EOF received, shutting down reader");
                        break;
                    }
                };
                demux_request(
                    &request,
                    &work_tx,
                    &approval_tx,
                    &steering,
                    &cancel,
                    &*transport,
                )
                .await;
            }
        }
    });

    // Main task: process turns and commands serially. The reader keeps routing
    // messages to the steering/approval channels while a turn is awaited here.
    while let Some(item) = work_rx.recv().await {
        match item {
            WorkItem::Turn { params, id } => {
                handle_prompt(
                    &mut app,
                    params,
                    &id,
                    Arc::clone(&transport),
                    &steering,
                    &approval_rx,
                    Arc::clone(&cancel),
                )
                .await;
            }
            WorkItem::Command { method, params, id } => {
                dispatch_request(&mut app, &method, params, &id, Arc::clone(&transport)).await;
            }
        }
    }

    // The reader hit EOF and dropped `work_tx`; shut down.
    let _ = reader.await;
    app.agent.session_mut().close("transport EOF");
    Ok(())
}

// ── Concurrent reader / message demux ─────────────────────────────────────────

/// A unit of work the main RPC task processes serially.
///
/// The reader demuxes every inbound message; time-sensitive messages (steer /
/// `approvalResponse` / `abort`) are routed to side channels, while everything
/// else becomes a `WorkItem` queued for the main task, which owns `&mut App`.
enum WorkItem {
    /// Start a new agent turn for a (non-steering) `prompt`.
    Turn {
        /// Deserialized prompt params.
        params: PromptParams,
        /// JSON-RPC request id, used in the response.
        id: Value,
    },
    /// Any non-prompt, non-concurrent method (`getState`, `clear`, …) to be
    /// dispatched normally.
    Command {
        /// The JSON-RPC method name.
        method: String,
        /// The raw params value.
        params: Value,
        /// JSON-RPC request id.
        id: Value,
    },
}

/// Classify one inbound JSON-RPC message and route it.
///
/// Time-sensitive messages are handled inline so they take effect even while a
/// turn is running on the main task:
/// - `prompt` with `steer: true` → push onto the steering queue.
/// - `approvalResponse` → forward to the approval-response channel.
/// - `abort` → cancel the active turn's token.
///
/// Everything else is queued as a [`WorkItem`] for serial processing by the
/// main task (which owns `&mut App`).
async fn demux_request(
    request: &Value,
    work_tx: &mpsc::UnboundedSender<WorkItem>,
    approval_tx: &mpsc::UnboundedSender<Value>,
    steering: &SteeringQueue,
    cancel: &SharedCancel,
    transport: &dyn Transport,
) {
    let jsonrpc = request.get("jsonrpc").and_then(|v| v.as_str());
    let method = request.get("method").and_then(|v| v.as_str());
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let params = request.get("params").cloned().unwrap_or(json!({}));

    if jsonrpc != Some("2.0") {
        send(
            transport,
            &error_response(&id, INVALID_REQUEST, "Invalid JSON-RPC version"),
        )
        .await;
        return;
    }
    let Some(method) = method else {
        send(
            transport,
            &error_response(&id, INVALID_REQUEST, "Missing method field"),
        )
        .await;
        return;
    };

    match method {
        "abort" => {
            let abort_ok = cancel
                .lock()
                .map(|g| {
                    g.cancel();
                })
                .is_ok();

            if abort_ok {
                send(transport, &success_response(&id, EmptyResult {})).await;
            } else {
                send(
                    transport,
                    &error_response(
                        &id,
                        INTERNAL_ERROR,
                        "abort failed: internal lock error, try again",
                    ),
                )
                .await;
            }
        }
        "approvalResponse" => {
            // Consumed by the approval gate via the channel; no wire ack
            // (matches the prior direct-read behavior).
            let _ = approval_tx.send(params);
        }
        "prompt" => match serde_json::from_value::<PromptParams>(params) {
            Ok(p) if p.steer && !p.message.is_empty() => {
                steering.push(p.message);
                send(transport, &success_response(&id, EmptyResult {})).await;
            }
            Ok(p) if !p.message.is_empty() => {
                let _ = work_tx.send(WorkItem::Turn { params: p, id });
            }
            _ => {
                send(
                    transport,
                    &error_response(
                        &id,
                        INVALID_PARAMS,
                        "prompt requires a non-empty 'message' param",
                    ),
                )
                .await;
            }
        },
        other => {
            let _ = work_tx.send(WorkItem::Command {
                method: other.to_owned(),
                params,
                id,
            });
        }
    }
}

// ── Request dispatch ─────────────────────────────────────────────────────────

/// Dispatch a validated JSON-RPC request to its handler.
#[allow(clippy::too_many_lines, reason = "dispatch table; one arm per method")]
async fn dispatch_request(
    app: &mut App,
    method: &str,
    params: Value,
    id: &Value,
    transport: Arc<dyn Transport>,
) {
    debug!(method = %method, id = %id, "dispatching RPC request");
    match method {
        // `prompt`, `abort`, and `approvalResponse` are routed by the reader
        // task (see `demux_request`) and never reach this dispatch.
        "clear" => handle_clear(app, id, &*transport).await,
        "newSession" => handle_new_session(app, id, &*transport).await,
        "getState" => handle_get_state(app, id, &*transport).await,
        "getMessages" => handle_get_messages(app, id, &*transport).await,
        "getHistory" => handle_get_history(app, id, &*transport).await,
        "setModel" => match serde_json::from_value::<SetModelParams>(params) {
            Ok(p) if !p.model.is_empty() => handle_set_model(app, p, id, &*transport).await,
            _ => {
                send(
                    &*transport,
                    &error_response(
                        id,
                        INVALID_PARAMS,
                        "setModel requires a non-empty 'model' param",
                    ),
                )
                .await;
            }
        },
        "listModels" => handle_list_models(app, id, &*transport).await,
        "listProviders" => handle_list_providers(app, id, &*transport).await,
        "getSessionStats" => handle_get_session_stats(app, id, &*transport).await,
        "listSessions" => handle_list_sessions(app, id, &*transport).await,
        "compact" => handle_compact(app, id, &*transport).await,
        "resumeSession" => match serde_json::from_value::<ResumeSessionParams>(params) {
            Ok(p) if !p.path.is_empty() => handle_resume_session(app, p, id, &*transport).await,
            _ => {
                send(
                    &*transport,
                    &error_response(
                        id,
                        INVALID_PARAMS,
                        "resumeSession requires a non-empty 'path' param",
                    ),
                )
                .await;
            }
        },
        "exportSession" => handle_export_session(app, id, &*transport).await,
        "importSession" => match serde_json::from_value::<ImportSessionParams>(params) {
            Ok(p) if !p.jsonl.is_empty() => handle_import_session(app, p, id, &*transport).await,
            _ => {
                send(
                    &*transport,
                    &error_response(
                        id,
                        INVALID_PARAMS,
                        "importSession requires a non-empty 'jsonl' param",
                    ),
                )
                .await;
            }
        },
        "listTools" => handle_list_tools(app, id, &*transport).await,
        "fork" => handle_fork(app, id, &*transport).await,
        "listBranches" => handle_list_branches(app, id, &*transport).await,
        "nameBranch" => match serde_json::from_value::<NameBranchParams>(params) {
            Ok(p) if !p.cursor_id.is_empty() => {
                handle_name_branch(app, p, id, &*transport).await;
            }
            _ => {
                send(
                    &*transport,
                    &error_response(
                        id,
                        INVALID_PARAMS,
                        "nameBranch requires a non-empty 'cursorId' param",
                    ),
                )
                .await;
            }
        },
        "switchBranch" => match serde_json::from_value::<SwitchBranchParams>(params) {
            Ok(p) if !p.cursor_id.is_empty() => {
                handle_switch_branch(app, p, id, &*transport).await;
            }
            _ => {
                send(
                    &*transport,
                    &error_response(
                        id,
                        INVALID_PARAMS,
                        "switchBranch requires a non-empty 'cursorId' param",
                    ),
                )
                .await;
            }
        },
        _ => {
            debug!(method = %method, "unknown RPC method");
            send(
                &*transport,
                &error_response(id, METHOD_NOT_FOUND, &format!("Method not found: {method}")),
            )
            .await;
        }
    }
}

// ── Request handlers ─────────────────────────────────────────────────────────

/// Run one agent turn for the user message.
async fn handle_prompt(
    app: &mut App,
    params: PromptParams,
    id: &Value,
    transport: Arc<dyn Transport>,
    steering: &SteeringQueue,
    approval_rx: &ApprovalReceiver,
    cancel: SharedCancel,
) {
    let message = params.message;

    send(
        &*transport,
        &notification("agent/start", &AgentStartParams {}),
    )
    .await;

    debug!(
        message_len = message.len(),
        model = %app.agent.session().model(),
        "agent turn started"
    );
    let turn_start = Instant::now();

    let observer = RpcObserver {
        transport: Arc::clone(&transport),
    };
    let gate = RpcApprovalGate {
        transport: Arc::clone(&transport),
        approval_rx: Arc::clone(approval_rx),
    };
    // Per-turn cancellation token: a live clone of the shared slot, resetting
    // the slot if a prior abort left it cancelled (see `resolve_turn_cancel`).
    let turn_cancel = resolve_turn_cancel(&cancel);
    let inputs = rho_core::TurnInputs {
        observer: &observer,
        gate: &gate,
        steering: Some(steering),
        cancel: turn_cancel,
    };
    match app.agent.run_turn(&message, &inputs).await {
        Ok(result) => {
            let reply = result.reply.clone();
            let end_params = agent_end_wire(Box::new(result));
            info!(
                message_len = message.len(),
                reply_len = reply.len(),
                duration_ms = end_params.duration_ms,
                iterations = end_params.iterations,
                model = %app.agent.session().model(),
                "agent turn completed"
            );
            send(&*transport, &notification("agent/end", &end_params)).await;
            send(&*transport, &success_response(id, PromptResult { reply })).await;
        }
        Err(err) => {
            let e = err.to_string();
            let elapsed = turn_start.elapsed();
            info!(
                message_len = message.len(),
                duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
                model = %app.agent.session().model(),
                error = %e,
                "agent turn failed"
            );
            send(
                &*transport,
                &notification("agent/error", &AgentErrorParams { error: e.clone() }),
            )
            .await;
            send(
                &*transport,
                &success_response(id, PromptErrorResult { error: e }),
            )
            .await;
        }
    }
}

/// Return the current model, provider, and working directory.
async fn handle_get_state(app: &App, id: &Value, transport: &dyn Transport) {
    send(
        transport,
        &success_response(
            id,
            GetStateResult {
                model: app.agent.session().model().to_owned(),
                provider: app.active_provider().name().to_owned(),
                cwd: app
                    .agent
                    .session()
                    .header()
                    .cwd
                    .to_string_lossy()
                    .into_owned(),
                message_count: app.agent.session().context_stats().message_count as u64,
                session_id: app.agent.session().header().id.to_string(),
                features: Some(ServerFeatures {
                    session_transfer: true,
                    session_export: true,
                }),
                limits: Some(ServerLimits {
                    max_import_bytes: rho_core::session::transfer::MAX_IMPORT_BYTES as u64,
                    max_export_bytes: rho_core::session::transfer::MAX_EXPORT_BYTES as u64,
                }),
            },
        ),
    )
    .await;
}

/// Read the operator transcript before model-context filtering or compaction.
async fn handle_get_history(app: &App, id: &Value, transport: &dyn Transport) {
    use rho_core::EntryResolution;

    let session = app.agent.session();
    let mut entries: Vec<_> = session
        .history_newest_first()
        .map(|path| {
            let mut entry = message_to_json(&path.message);
            if path.agent_recovery {
                entry["origin"] = Value::from("agentRecovery");
            }
            let resolution = match path.resolution {
                EntryResolution::Full => "full",
                EntryResolution::Pinned => "pinned",
                EntryResolution::Compacted { .. } => "compacted",
                EntryResolution::Attached => "attached",
                EntryResolution::Outlined { .. } => "outlined",
                EntryResolution::Summarized { .. } => "summarized",
            };
            entry["entryId"] = Value::String(path.id.to_string());
            entry["resolution"] = Value::from(resolution);
            entry
        })
        .collect();
    entries.reverse();
    let history = GetHistoryResult {
        cursor_id: session.cursor_id().to_string(),
        entries,
    };
    send(transport, &success_response(id, history)).await;
}

/// Return the active path fitted to the model's context budget.
async fn handle_get_messages(app: &App, id: &Value, transport: &dyn Transport) {
    let messages: Vec<Value> = app
        .agent
        .session()
        .path_messages()
        .iter()
        .map(message_to_json)
        .collect();
    send(
        transport,
        &success_response(id, GetMessagesResult { messages }),
    )
    .await;
}

/// Switch the active model.
///
/// Delegates to [`App::set_model`]. On rejection (unknown model or unknown
/// provider) emits a JSON-RPC `INVALID_PARAMS` error with a user-actionable
/// message and leaves the session untouched — the frontend surfaces this as a
/// failed switch rather than falsely reporting success.
async fn handle_set_model(
    app: &mut App,
    params: SetModelParams,
    id: &Value,
    transport: &dyn Transport,
) {
    let spec = &params.model;
    let old_model = app.agent.session().model().to_owned();
    let old_provider = app.active_provider().name().to_owned();
    match app.set_model(spec).await {
        Ok(()) => {
            let provider = app.active_provider().name().to_owned();
            let model = app.agent.session().model().to_owned();
            let stats = app.agent.session().context_stats();
            info!(
                old_model = %old_model,
                old_provider = %old_provider,
                new_model = %model,
                new_provider = %provider,
                spec = %spec,
                context_window = stats.context_window,
                "model switched"
            );
            send(
                transport,
                &success_response(
                    id,
                    SetModelResult {
                        model,
                        provider,
                        context_window: stats.context_window as u64,
                        estimated_used: stats.estimated_used as u64,
                        utilization_percent: u64::from(stats.utilization_percent()),
                    },
                ),
            )
            .await;
        }
        Err(e) => {
            warn!(spec = %spec, error = ?e, "model switch rejected");
            send(transport, &error_response(id, INVALID_PARAMS, &e.message())).await;
        }
    }
}

/// Return token budget and context-window usage statistics.
async fn handle_get_session_stats(app: &App, id: &Value, transport: &dyn Transport) {
    let stats = app.agent.session().context_stats();
    let usage = app.agent.session().api_usage();
    let result = with_api_usage(session_stats_wire(&stats), &usage);
    send(transport, &success_response(id, result)).await;
}

/// Trigger context compaction.
async fn handle_compact(app: &mut App, id: &Value, transport: &dyn Transport) {
    info!("compaction triggered via RPC");
    match app.compact().await {
        Ok(()) => send(transport, &success_response(id, EmptyResult {})).await,
        Err(e) => {
            warn!(error = %e, "compaction failed");
            send(
                transport,
                &error_response(id, INTERNAL_ERROR, &e.to_string()),
            )
            .await;
        }
    }
}

/// Clear conversation history by branching back to system message.
async fn handle_clear(app: &mut App, id: &Value, transport: &dyn Transport) {
    info!("session cleared");
    let path = app.agent.session().path_to_root();
    if let Some(root_entry) = path.last() {
        let root_id = root_entry.entry.id.clone();
        let _ = app.agent.session_mut().branch_to(&root_id);
        send(transport, &success_response(id, EmptyResult {})).await;
    } else {
        send(
            transport,
            &error_response(id, INTERNAL_ERROR, "No root entry to clear to"),
        )
        .await;
    }
}

/// Start a fresh session, preserving model/provider/tools/budget.
///
/// Unlike `clear` (which branches back to the root of the existing tree),
/// this begins a brand-new conversation: a new JSONL file for persisted
/// sessions, or a fresh in-memory tree otherwise. The model, provider, tools,
/// token budget, redactor, reasoning effort, and system prompt are carried
/// over from the current session. See [`App::start_new_session`].
async fn handle_new_session(app: &mut App, id: &Value, transport: &dyn Transport) {
    info!("starting fresh session via RPC");
    let (session_id, path) = app.start_new_session();
    send(
        transport,
        &success_response(id, NewSessionResult { session_id, path }),
    )
    .await;
}

/// Fork the active cursor into a new branch, sharing the same log.
///
/// The new branch is registered in the session's cursor roster and persisted,
/// but is **not** made active — a subsequent `prompt` still runs on the cursor
/// that was active when `fork` was called. Use `switchBranch` to move across.
async fn handle_fork(app: &mut App, id: &Value, transport: &dyn Transport) {
    let forked = match app.agent.session().fork() {
        Ok(forked) => forked,
        Err(e) => {
            send(
                transport,
                &error_response(id, INTERNAL_ERROR, &format!("fork failed: {e}")),
            )
            .await;
            return;
        }
    };
    let cursor_id = forked.cursor_id().to_string();
    info!(cursor_id = %cursor_id, "forked session cursor via RPC");
    send(transport, &success_response(id, ForkResult { cursor_id })).await;
}

/// List every cursor in the session, flagging the active one.
///
/// Reads the durable cursor roster, so branches from a previous run are
/// included. Ordering follows the roster, which is creation order.
async fn handle_list_branches(app: &App, id: &Value, transport: &dyn Transport) {
    let session = app.agent.session();
    let active_id = session.cursor_id().to_string();
    let branches = session
        .cursors()
        .into_iter()
        .map(|c| BranchEntry {
            active: c.id == active_id,
            cursor_id: c.id,
            leaf: c.leaf.to_string(),
            name: c.name,
        })
        .collect();

    send(
        transport,
        &success_response(id, ListBranchesResult { branches }),
    )
    .await;
}

/// Label a branch so `listBranches` can show something meaningful.
///
/// An empty or whitespace-only `name` clears the label. The name is stored on
/// the cursor's roster entry and persisted with it.
async fn handle_name_branch(
    app: &mut App,
    params: NameBranchParams,
    id: &Value,
    transport: &dyn Transport,
) {
    match app
        .agent
        .session_mut()
        .name_cursor(&params.cursor_id, &params.name)
    {
        Ok(()) => {
            let name = params.name.trim();
            let name = (!name.is_empty()).then(|| name.to_owned());
            send(
                transport,
                &success_response(
                    id,
                    NameBranchResult {
                        cursor_id: params.cursor_id.clone(),
                        name,
                    },
                ),
            )
            .await;
        }
        Err(e) => {
            let code = match e {
                rho_core::RhoError::Session(
                    rho_core::session::error::SessionError::UnknownCursor(_),
                ) => INVALID_PARAMS,
                _ => INTERNAL_ERROR,
            };
            send(
                transport,
                &error_response(
                    id,
                    code,
                    &format!("could not name cursor '{}': {e}", params.cursor_id),
                ),
            )
            .await;
        }
    }
}

/// Make `cursorId` the active cursor. Subsequent prompts run on it.
///
/// The target is rebuilt from the roster at its persisted leaf, with its own
/// resolution overlay so pins made on another branch do not leak across.
///
/// A turn already in flight continues against the *previous* cursor — switching
/// does not abort it. Clients that need a clean handoff should `abort` first;
/// this is a known limitation of the serial MVP, tracked for the concurrent
/// per-cursor work.
async fn handle_switch_branch(
    app: &mut App,
    params: SwitchBranchParams,
    id: &Value,
    transport: &dyn Transport,
) {
    if params.cursor_id == app.agent.session().cursor_id().to_string() {
        // Already active — succeed idempotently rather than erroring.
        send(
            transport,
            &success_response(
                id,
                SwitchBranchResult {
                    cursor_id: params.cursor_id,
                },
            ),
        )
        .await;
        return;
    }

    let restored = match app.agent.session().restore_cursor(&params.cursor_id) {
        Ok(cursor) => cursor,
        Err(e) => {
            send(
                transport,
                &error_response(
                    id,
                    INVALID_PARAMS,
                    &format!("unknown cursor '{}': {e}", params.cursor_id),
                ),
            )
            .await;
            return;
        }
    };

    if let Err(e) = app.agent.set_session(restored) {
        send(
            transport,
            &error_response(id, INTERNAL_ERROR, &format!("switch failed: {e}")),
        )
        .await;
        return;
    }

    info!(cursor_id = %params.cursor_id, "switched active session cursor");
    send(
        transport,
        &success_response(
            id,
            SwitchBranchResult {
                cursor_id: params.cursor_id,
            },
        ),
    )
    .await;
}

/// List available models from all providers.
async fn handle_list_models(app: &App, id: &Value, transport: &dyn Transport) {
    let all = app.agent.providers().list_all_models().await;
    let models: Vec<ModelEntry> = all
        .iter()
        .map(|(provider, info)| ModelEntry {
            id: info.id().to_owned(),
            provider: provider.to_string(),
        })
        .collect();
    send(
        transport,
        &success_response(id, ListModelsResult { models }),
    )
    .await;
}

/// List configured providers with reachability status.
async fn handle_list_providers(app: &App, id: &Value, transport: &dyn Transport) {
    let providers = app.agent.providers().list_providers().await;
    let active = app.active_provider().name();
    let list: Vec<ProviderEntry> = providers
        .iter()
        .map(|p| ProviderEntry {
            name: p.name.clone(),
            is_external: p.is_external,
            reachable: p.reachable,
            active: p.name == active,
        })
        .collect();
    send(
        transport,
        &success_response(id, ListProvidersResult { providers: list }),
    )
    .await;
}

/// List previous sessions for this project.
async fn handle_list_sessions(app: &App, id: &Value, transport: &dyn Transport) {
    let cwd = app.agent.session().header().cwd.clone();
    let sessions = rho_core::list_sessions(&cwd);
    let list: Vec<SessionEntry> = sessions
        .iter()
        .map(|meta| {
            let mtime = meta
                .mtime
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let size_kb = std::fs::metadata(&meta.path).map_or(0, |m| m.len() / 1024);
            SessionEntry {
                path: meta.path.to_string_lossy().into_owned(),
                mtime_secs: mtime,
                size_kb,
                entry_count: meta.entry_count as u64,
            }
        })
        .collect();
    send(
        transport,
        &success_response(id, ListSessionsResult { sessions: list }),
    )
    .await;
}

/// Replaces the current session with the loaded one, restoring the
/// model, tools, and token budget from the current app configuration.
/// The opened session continues appending to the same JSONL file.
async fn handle_resume_session(
    app: &mut App,
    params: ResumeSessionParams,
    id: &Value,
    transport: &dyn Transport,
) {
    let path = std::path::PathBuf::from(&params.path);
    match rho_core::Session::open(&path) {
        Ok(mut session) => {
            let old_model = app.agent.session().model().to_owned();
            session.set_model(&old_model);
            session.set_tools(app.agent.registry().tool_definitions());
            session.set_token_budget(app.agent.session().token_budget());
            session.set_user_models(app.agent.session().user_models.clone());
            let session_cwd = session.header().cwd.clone();
            let current_cwd = app.agent.session().header().cwd.clone();
            if session_cwd != current_cwd {
                warn!(
                    session_cwd = %session_cwd.display(),
                    current_cwd = %current_cwd.display(),
                    "resumed session CWD differs from current working directory"
                );
            }
            *app.agent.session_mut() = session;
            info!(
                path = %path.display(),
                model = %old_model,
                "session resumed via RPC"
            );
            send(
                transport,
                &success_response(
                    id,
                    ResumeSessionResult {
                        path: params.path,
                        model: old_model,
                        cwd: app
                            .agent
                            .session()
                            .header()
                            .cwd
                            .to_string_lossy()
                            .into_owned(),
                        entry_count: app.agent.session().entry_count() as u64,
                    },
                ),
            )
            .await;
        }
        Err(e) => {
            warn!(path = %path.display(), error = %e, "failed to resume session");
            send(
                transport,
                &error_response(id, INTERNAL_ERROR, &format!("failed to open session: {e}")),
            )
            .await;
        }
    }
}

/// Import a JSONL archive as a new local copy for this project.
///
/// The active session is not touched: the copy is published to the store
/// and returned, and the frontend offers `resumeSession` on it. No prompt
/// runs, no tool is called, no provider is contacted.
///
/// `exportSession`: the active session as its native JSONL. No params: the
/// active session is the one to export, and the frontend owns where the
/// text goes. A turn queued ahead of this has already run (the worker is
/// serial), so the session is idle here by construction.
async fn handle_export_session(app: &mut App, id: &Value, transport: &dyn Transport) {
    let session_id = app.agent.session().header().id.to_string();
    match rho_core::session::transfer::export_session(app.agent.session_mut()) {
        Ok(jsonl) => {
            let entry_count = jsonl
                .lines()
                .filter(|l| l.contains("\"type\":\"Entry\""))
                .count() as u64;
            info!(
                session_id = %session_id,
                bytes = jsonl.len(),
                entries = entry_count,
                "session exported via RPC"
            );
            send(
                transport,
                &success_response(
                    id,
                    ExportSessionResult {
                        session_id,
                        jsonl,
                        entry_count,
                    },
                ),
            )
            .await;
        }
        Err(e) => {
            warn!(error = %e, "exportSession refused");
            let code = match &e {
                rho_core::session::transfer::ExportError::Read(_) => INTERNAL_ERROR,
                _ => INVALID_PARAMS,
            };
            send(transport, &error_response(id, code, &e.to_string())).await;
        }
    }
}

/// This runs on the main task, which processes work serially, so an import
/// never interleaves with a turn. A request that arrives mid-turn waits
/// for it — the frontend is expected to disable the action while busy
/// rather than rely on the queue.
async fn handle_import_session(
    app: &App,
    params: ImportSessionParams,
    id: &Value,
    transport: &dyn Transport,
) {
    let cwd = app.agent.session().header().cwd.clone();
    let imported = match rho_core::session::transfer::import_session(
        &params.jsonl,
        &cwd,
        &rho_core::session::persist::sessions_root_dir(),
    ) {
        Ok(imported) => imported,
        Err(e) => {
            // Validation refusals are the client's to fix; a store failure
            // is ours. Neither message carries archive content.
            let (code, what) = match &e {
                rho_core::session::transfer::ImportError::Store(_) => {
                    (INTERNAL_ERROR, "could not save")
                }
                _ => (INVALID_PARAMS, "invalid session archive"),
            };
            warn!(error = %e, "importSession refused");
            send(
                transport,
                &error_response(id, code, &format!("{what}: {e}")),
            )
            .await;
            return;
        }
    };
    info!(
        session_id = %imported.session_id,
        entries = imported.entry_count,
        "session imported via RPC"
    );
    send(
        transport,
        &success_response(
            id,
            ImportSessionResult {
                session_id: imported.session_id,
                path: imported.path,
                entry_count: imported.entry_count,
            },
        ),
    )
    .await;
}

/// List all registered tools with their names, descriptions, risk levels,
/// and parameter schemas.
async fn handle_list_tools(app: &App, id: &Value, transport: &dyn Transport) {
    let tools: Vec<ToolEntry> = app
        .agent
        .registry()
        .list()
        .iter()
        .map(|t| ToolEntry {
            name: t.name().to_string(),
            description: t.description().to_owned(),
            risk: risk_label(t.risk()).to_owned(),
            parameters: t.parameters_schema(),
        })
        .collect();
    send(transport, &success_response(id, ListToolsResult { tools })).await;
}

/// Serialize a [`ChatMessage`] to a JSON value.
///
/// Kept as a custom serializer (option (b)) because the per-role shapes
/// are complex and don't map to a single struct without coupling `rho-core`
/// to the wire format.
pub(crate) fn message_to_json(msg: &ChatMessage) -> Value {
    match msg {
        ChatMessage::System { content } => {
            json!({"role": "system", "content": blocks_to_text(content)})
        }
        ChatMessage::User { content } => {
            json!({"role": "user", "content": blocks_to_text(content)})
        }
        ChatMessage::Assistant {
            content,
            tool_calls,
            finish_reason: _,
        } => {
            let calls: Vec<Value> = tool_calls
                .iter()
                .map(|tc| {
                    json!({
                        "id": &*tc.id,
                        "name": &*tc.function.name,
                        "arguments": tc.function.arguments,
                    })
                })
                .collect();
            json!({
                "role": "assistant",
                "content": blocks_to_text(content),
                "toolCalls": calls,
            })
        }
        ChatMessage::Tool {
            tool_call_id,
            content,
        } => {
            let id: &str = tool_call_id;
            json!({
                "role": "tool",
                "toolCallId": id,
                "content": blocks_to_text(content),
            })
        }
    }
}

/// Concatenate all [`ContentBlock::Text`] values.
fn blocks_to_text(blocks: &[ContentBlock]) -> String {
    blocks
        .iter()
        .map(|b| {
            let ContentBlock::Text { text } = b;
            text.as_str()
        })
        .collect::<Vec<_>>()
        .join("")
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use rho_core::{
        AgentState, ChatMessage, ContentBlock, ModelToolCall, ProviderRegistry, Session, Tool,
        ToolCallFunction, ToolCallId, ToolName, ToolOutcome, ToolRegistry, ToolRisk,
        tool::CancellationToken,
    };
    use rho_test_helpers::{
        FixedResponseTool, MockChatClient, TestProvider, text_events, tool_call_events,
    };
    use std::io::{Cursor, Write};
    use tokio::sync::{Notify, mpsc};

    // ═══════════════════════════════════════════════════════════════════════
    // Test infrastructure
    // ═══════════════════════════════════════════════════════════════════════

    /// Wrapper to make Arc<Mutex<Vec<u8>>> usable as a Write sink.
    struct WriterWrapper(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl Write for WriterWrapper {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .flush()
        }
    }

    fn test_app(client: MockChatClient, registry: ToolRegistry) -> App {
        let mut providers = ProviderRegistry::new();
        providers.add(Box::new(TestProvider::new("test", client)));
        test_app_with_providers(providers, registry)
    }

    fn echo_registry() -> ToolRegistry {
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(FixedResponseTool {
            name: "echo_tool",
            response: "echo".into(),
            risk: ToolRisk::Read,
        }));
        registry
    }

    fn destructive_registry() -> ToolRegistry {
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(FixedResponseTool {
            name: "destroy_tool",
            response: "destroyed".into(),
            risk: ToolRisk::Destructive,
        }));
        registry
    }

    async fn rpc_run(client: MockChatClient, registry: ToolRegistry, lines: &[&str]) -> Vec<Value> {
        rpc_run_app(test_app(client, registry), lines).await
    }

    async fn rpc_run_app(app: App, lines: &[&str]) -> Vec<Value> {
        let stdin_data = lines.join("\n") + "\n";
        let reader = Cursor::new(stdin_data.as_bytes().to_vec());
        let writer = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let writer_clone = std::sync::Arc::clone(&writer);
        let transport: Arc<dyn Transport> =
            Arc::new(StdioTransport::new(reader, WriterWrapper(writer_clone)));

        run_rpc_on(app, transport).await.expect("should not panic");

        let output = std::sync::Arc::try_unwrap(writer)
            .unwrap()
            .into_inner()
            .unwrap();
        parse_output(&output)
    }

    /// Like [`rpc_run`] but with an explicit provider registry, for tests that
    /// need custom provider/model topology.
    async fn rpc_run_with_providers(
        providers: ProviderRegistry,
        registry: ToolRegistry,
        lines: &[&str],
    ) -> Vec<Value> {
        let app = test_app_with_providers(providers, registry);
        let stdin_data = lines.join("\n") + "\n";
        let reader = Cursor::new(stdin_data.as_bytes().to_vec());
        let writer = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let writer_clone = std::sync::Arc::clone(&writer);
        let transport: Arc<dyn Transport> =
            Arc::new(StdioTransport::new(reader, WriterWrapper(writer_clone)));

        run_rpc_on(app, transport).await.expect("should not panic");

        let output = std::sync::Arc::try_unwrap(writer)
            .unwrap()
            .into_inner()
            .unwrap();
        parse_output(&output)
    }

    fn test_app_with_providers(providers: ProviderRegistry, registry: ToolRegistry) -> App {
        let mut agent = rho_core::Agent::builder()
            .ephemeral()
            .model("test-model")
            .providers(providers)
            .tools(registry)
            .build()
            .expect("agent build should succeed");
        // Match the original test setup exactly: an in-memory session with an
        // empty tool set (the registry carries the tools; production syncs them
        // into the session, but these tests model pre-sync state) and a
        // relative cwd of ".".
        *agent.session_mut() = Session::in_memory(
            "test-model",
            Some("You are a helpful assistant."),
            vec![],
            std::path::Path::new("."),
        )
        .with_token_budget(rho_core::TokenBudget::default());
        App {
            agent,
            _log_guard: tracing_appender::non_blocking(tracing_appender::rolling::never(
                "logs", "test.log",
            ))
            .1,
        }
    }

    fn parse_output(bytes: &[u8]) -> Vec<Value> {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).expect("valid JSON"))
            .collect()
    }

    fn events_of_type(events: &[Value], method: &str) -> Vec<Value> {
        events
            .iter()
            .filter(|e| e.get("method").and_then(|m| m.as_str()) == Some(method))
            .cloned()
            .collect()
    }

    fn responses(events: &[Value]) -> Vec<Value> {
        events
            .iter()
            .filter(|e| e.get("result").is_some() || e.get("error").is_some())
            .cloned()
            .collect()
    }

    /// Wait until the captured outbound buffer contains at least one
    /// message of the given method, polling so the single-threaded test
    /// runtime interleaves the driver with the RPC loop. Returns once seen
    /// (or panics after ~5s of wall time to fail fast on a stuck loop).
    async fn await_event(out: &Arc<std::sync::Mutex<Vec<u8>>>, method: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            {
                let buf = out.lock().unwrap().clone();
                if !events_of_type(&parse_output(&buf), method).is_empty() {
                    return;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for a `{method}` notification"
            );
            tokio::task::yield_now().await;
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 1. Unit tests for helpers
    // ═══════════════════════════════════════════════════════════════════════

    #[test]
    fn success_response_shape() {
        let resp = success_response(&json!(1), json!({"ok": true}));
        assert_eq!(resp["jsonrpc"], "2.0");
        assert_eq!(resp["id"], 1);
        assert_eq!(resp["result"]["ok"], true);
        assert!(!resp.as_object().unwrap().contains_key("error"));
    }

    #[test]
    fn error_response_shape() {
        let resp = error_response(&json!("abc"), INVALID_PARAMS, "missing field");
        assert_eq!(resp["jsonrpc"], "2.0");
        assert_eq!(resp["id"], "abc");
        assert_eq!(resp["error"]["code"], INVALID_PARAMS);
        assert!(
            resp["error"]["message"]
                .as_str()
                .unwrap()
                .contains("missing")
        );
    }

    #[test]
    fn notification_shape() {
        let notif = rho_protocol::notification("agent/start", &rho_protocol::AgentStartParams {});
        assert_eq!(notif["jsonrpc"], "2.0");
        assert_eq!(notif["method"], "agent/start");
        assert!(!notif.as_object().unwrap().contains_key("id"));
    }

    #[test]
    fn state_name_idle() {
        assert_eq!(state_name(&AgentState::Idle), "idle");
    }

    #[test]
    fn state_name_thinking() {
        assert_eq!(state_name(&AgentState::Thinking), "thinking");
    }

    #[test]
    fn risk_label_read() {
        assert_eq!(risk_label(ToolRisk::Read), "read");
    }

    #[test]
    fn blocks_to_text_empty() {
        assert_eq!(blocks_to_text(&[]), "");
    }

    #[test]
    fn blocks_to_text_single() {
        let blocks = vec![ContentBlock::Text {
            text: "hello".into(),
        }];
        assert_eq!(blocks_to_text(&blocks), "hello");
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 2. Protocol validation
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn ready_notification_on_startup() {
        let events = rpc_run(MockChatClient::new(vec![]), echo_registry(), &[""]).await;
        let ready = events_of_type(&events, "ready");
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0]["jsonrpc"], "2.0");
    }

    #[tokio::test]
    async fn invalid_json_returns_parse_error() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &["{not json}"],
        )
        .await;
        let errs: Vec<_> = events.iter().filter(|e| e.get("error").is_some()).collect();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0]["error"]["code"], PARSE_ERROR);
    }

    #[tokio::test]
    async fn missing_jsonrpc_version_returns_invalid_request() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"method":"getState","id":1}"#],
        )
        .await;
        let errs: Vec<_> = events.iter().filter(|e| e.get("error").is_some()).collect();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0]["error"]["code"], INVALID_REQUEST);
    }

    #[tokio::test]
    async fn unknown_method_returns_method_not_found() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"unknown","id":1}"#],
        )
        .await;
        let errs: Vec<_> = events.iter().filter(|e| e.get("error").is_some()).collect();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0]["error"]["code"], METHOD_NOT_FOUND);
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 3. Method: getState
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn get_state_returns_model_and_provider() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"getState","id":1}"#],
        )
        .await;
        let resp = &responses(&events)[0];
        assert_eq!(resp["id"], 1);
        assert_eq!(resp["result"]["model"], "test-model");
        assert_eq!(resp["result"]["provider"], "test");
        assert!(resp["result"]["cwd"].is_string());
        assert!(
            resp["result"]["messageCount"].is_u64(),
            "getState should report messageCount",
        );
    }

    #[tokio::test]
    async fn get_state_message_count_reflects_conversation() {
        // Fresh session: only the system prompt.
        let fresh = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"getState","id":1}"#],
        )
        .await;
        let fresh_count = responses(&fresh)[0]["result"]["messageCount"]
            .as_u64()
            .expect("messageCount present on fresh session");

        // After a turn: user + assistant messages are added.
        let after = rpc_run(
            MockChatClient::new(vec![text_events("hello world")]),
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"say hello"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
            ],
        )
        .await;
        let after_responses = responses(&after);
        let after_resp = after_responses
            .iter()
            .find(|r| r["id"] == 2)
            .expect("post-turn getState response");
        let after_count = after_resp["result"]["messageCount"]
            .as_u64()
            .expect("messageCount present after turn");

        assert!(
            after_count > fresh_count,
            "messageCount should grow after a turn: fresh={fresh_count}, after={after_count}",
        );
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 3b. Method: newSession
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn new_session_resets_conversation_preserving_model() {
        // Run a turn (adds user + assistant messages), snapshot the count,
        // start a fresh session, then snapshot the count again.
        let events = rpc_run(
            MockChatClient::new(vec![text_events("hello world")]),
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"say hello"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
                r#"{"jsonrpc":"2.0","method":"newSession","id":3}"#,
                r#"{"jsonrpc":"2.0","method":"getState","id":4}"#,
            ],
        )
        .await;

        let resps = responses(&events);
        let before = resps
            .iter()
            .find(|r| r["id"] == 2)
            .expect("before getState");
        let new_session = resps
            .iter()
            .find(|r| r["id"] == 3)
            .expect("newSession response");
        let after = resps.iter().find(|r| r["id"] == 4).expect("after getState");

        // newSession returns a fresh, non-empty session id.
        let session_id = new_session["result"]["sessionId"]
            .as_str()
            .expect("sessionId is a string");
        assert_ne!(session_id, "");

        // The model is carried over to the new session.
        assert_eq!(after["result"]["model"], "test-model");

        // The conversation was reset: the post-newSession count is strictly
        // smaller than the post-turn count (the turn's user/assistant messages
        // are gone). Robust to whether the system prompt is counted.
        let before_count = before["result"]["messageCount"]
            .as_u64()
            .expect("before messageCount");
        let after_count = after["result"]["messageCount"]
            .as_u64()
            .expect("after messageCount");
        assert!(
            after_count < before_count,
            "newSession should reset the conversation: before={before_count}, after={after_count}",
        );
    }

    #[tokio::test]
    async fn new_session_preserves_user_models() {
        // User-defined pricing entries must carry over to a fresh session so
        // cost resolution keeps working after /new.
        let model = rho_ai::Model {
            id: "custom/x".to_string(),
            name: "custom/x".to_string(),
            provider: "custom".to_string(),
            context_window: 0,
            max_tokens: 0,
            input: rho_ai::ModelInput::default(),
            cost: rho_ai::ModelCost {
                input: 1.0,
                output: 2.0,
                cache_read: 0.0,
                cache_write: 0.0,
            },
            thinking: rho_ai::ModelThinking::default(),
        };
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        app.agent.session_mut().user_models = vec![model];
        let (session_id, _path) = app.start_new_session();
        assert_ne!(session_id, "");
        assert_eq!(app.agent.session().user_models.len(), 1);
        assert_eq!(app.agent.session().user_models[0].id, "custom/x");
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 4. Method: prompt (text-only)
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn prompt_text_only_event_sequence() {
        let client = MockChatClient::new(vec![text_events("hello world")]);
        let events = rpc_run(
            client,
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"say hello"},"id":1}"#],
        )
        .await;

        // Should have: ready notification, agent/start, state/change(s), message/delta, agent/end
        let ready = events_of_type(&events, "ready");
        assert_eq!(ready.len(), 1);

        let starts = events_of_type(&events, "agent/start");
        assert_eq!(starts.len(), 1);

        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 1);

        let resp = &responses(&events)[0];
        assert_eq!(resp["result"]["reply"], "hello world");
    }

    #[tokio::test]
    async fn prompt_empty_message_rejected() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":""},"id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["error"]["code"], INVALID_PARAMS);
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 5. Method: prompt with tool calls
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn prompt_tool_call_approved() {
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "echo_tool", "{}"),
            text_events("done"),
        ]);
        let events = rpc_run(
            client,
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"use tool"},"id":1}"#],
        )
        .await;

        let tool_calls = events_of_type(&events, "tool/call");
        assert_eq!(tool_calls.len(), 1);

        let tool_results = events_of_type(&events, "tool/result");
        assert_eq!(tool_results.len(), 1);

        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 1);
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 6. Approval flow
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn approval_granted_flow() {
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "destroy_tool", "{}"),
            text_events("done"),
        ]);
        let events = rpc_run(
            client,
            destructive_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"destroy"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"approvalResponse","params":{"approved":true},"id":2}"#,
            ],
        )
        .await;

        let approvals = events_of_type(&events, "approval/request");
        assert_eq!(approvals.len(), 1);
        assert_eq!(approvals[0]["params"]["tool"], "destroy_tool");
        assert_eq!(approvals[0]["params"]["risk"], "destructive");

        let tool_results = events_of_type(&events, "tool/result");
        assert_eq!(tool_results.len(), 1);
    }

    #[tokio::test]
    async fn approval_denied_flow() {
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "destroy_tool", "{}"),
            text_events("ok"),
        ]);
        let events = rpc_run(
            client,
            destructive_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"destroy"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"approvalResponse","params":{"approved":false},"id":2}"#,
            ],
        )
        .await;

        let denied = events_of_type(&events, "tool/denied");
        assert_eq!(denied.len(), 1);
    }

    #[tokio::test]
    async fn approval_redirect_flow() {
        // Model calls a destructive tool; client denies with a redirect message.
        // The redirect message is injected as a user turn, and the model gets
        // another chance to respond — it replies with text acknowledging the redirect.
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "destroy_tool", "{}"),
            text_events("understood, reading instead"),
        ]);
        let events = rpc_run(
            client,
            destructive_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"destroy"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"approvalResponse","params":{"approved":false,"message":"Don't destroy that file, just read it"},"id":2}"#,
            ],
        )
        .await;

        // Should emit exactly one approval request.
        let approvals = events_of_type(&events, "approval/request");
        assert_eq!(approvals.len(), 1);
        assert_eq!(approvals[0]["params"]["tool"], "destroy_tool");

        // Tool should NOT have executed — no tool/result.
        let tool_results = events_of_type(&events, "tool/result");
        assert_eq!(tool_results.len(), 0);

        // Should NOT have a tool/denied notification — redirect is not a plain denial.
        let denied = events_of_type(&events, "tool/denied");
        assert_eq!(denied.len(), 0);

        // The redirect gives the model another turn, which ends with agent/end.
        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["params"]["reply"], "understood, reading instead");
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 7. Other methods
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn abort_cancels_token() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"abort","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["result"], json!({}));
    }

    #[tokio::test]
    async fn abort_then_prompt_recovers() {
        // Reproducer for the cancel-token ratchet bug: after `abort`, the
        // CancellationToken stays cancelled forever. Every subsequent prompt
        // hits `is_cancelled()` at the top of `handle_thinking` and dies.
        let client = MockChatClient::new(vec![text_events("recovered")]);
        let events = rpc_run(
            client,
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"abort","id":1}"#,
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"hi"},"id":2}"#,
            ],
        )
        .await;

        // After abort, a new prompt should NOT produce an agent/error.
        assert_eq!(
            events_of_type(&events, "agent/error").len(),
            0,
            "prompt after abort should not error"
        );
        // It should complete normally.
        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["params"]["reply"], "recovered");
    }

    #[test]
    fn resolve_turn_cancel_returns_live_clone_when_slot_unused() {
        let cancel: SharedCancel = Arc::new(std::sync::Mutex::new(CancellationToken::new()));
        let turn = resolve_turn_cancel(&cancel);
        assert!(!turn.is_cancelled(), "turn must get a live token");
        assert!(
            !cancel.lock().unwrap().is_cancelled(),
            "unused slot must stay live"
        );
    }

    #[test]
    fn resolve_turn_cancel_resets_slot_so_next_abort_reaches_turn() {
        // Pinpoint regression for the second-abort-no-op bug: a prior abort
        // leaves the shared slot cancelled. The resolver must reset the slot
        // AND hand the turn a token that shares state with it, so a subsequent
        // abort cancels the running turn. The old code returned a disconnected
        // `CancellationToken::new()` and never reset the slot, so the second
        // abort silently missed.
        let cancel: SharedCancel = Arc::new(std::sync::Mutex::new(CancellationToken::new()));
        cancel.lock().unwrap().cancel(); // simulate a prior abort

        let turn = resolve_turn_cancel(&cancel);
        assert!(!turn.is_cancelled(), "turn must get a fresh live token");
        assert!(
            !cancel.lock().unwrap().is_cancelled(),
            "slot must be reset to a live token"
        );

        // A subsequent abort cancels the slot; the turn's token must follow.
        cancel.lock().unwrap().cancel();
        assert!(
            turn.is_cancelled(),
            "second abort must propagate to the running turn"
        );
    }

    #[tokio::test]
    async fn repeated_aborts_keep_recovering() {
        // End-to-end companion to the unit test above: aborts that land in
        // the idle gap between turns must not poison the cancel slot — every
        // subsequent prompt still completes.
        //
        // Uses `ChannelTransport` (not the up-front `Cursor` of `rpc_run`) so
        // the driver controls WHEN each abort becomes readable: only after
        // the previous turn's `agent/end` is observed. A `Cursor` feeds all
        // lines immediately, letting the reader demux `abort` while a turn is
        // still live — cancelling a legitimately running turn and emitting
        // `agent/error`, which raced (observed on CI/Linux, not Windows).
        let client = MockChatClient::new(vec![text_events("first"), text_events("second")]);
        let (msg_tx, msg_rx) = mpsc::unbounded_channel::<Value>();
        let out = Arc::new(std::sync::Mutex::new(Vec::new()));
        let transport: Arc<dyn Transport> = Arc::new(ChannelTransport {
            inbound: tokio::sync::Mutex::new(msg_rx),
            outbound: Arc::clone(&out),
        });
        let app = test_app(client, echo_registry());

        let rpc = run_rpc_on(app, Arc::clone(&transport));
        let value = Arc::clone(&out);
        let driver = async move {
            // Abort while idle, then run a turn to completion.
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "abort", "id": 1}))
                .unwrap();
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "prompt", "params": {"message": "a"}, "id": 2}))
                .unwrap();
            await_event(&value, "agent/end").await;

            // Second cycle: abort strictly after the first turn ended, then
            // another turn — both must complete.
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "abort", "id": 3}))
                .unwrap();
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "prompt", "params": {"message": "b"}, "id": 4}))
                .unwrap();
            await_event(&value, "agent/end").await;
            drop(msg_tx); // EOF so the RPC loop exits
        };
        let (rpc_result, ()) = tokio::join!(rpc, driver);
        rpc_result.expect("run_rpc_on should complete");

        let events = {
            let buf = out.lock().unwrap().clone();
            parse_output(&buf)
        };
        assert_eq!(
            events_of_type(&events, "agent/error").len(),
            0,
            "no prompt should error after idle aborts"
        );
        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 2, "both prompts should complete");
    }

    /// An abort that arrives while a turn is genuinely running cancels that
    /// turn (surfacing `agent/error`), and the slot reset means the NEXT
    /// prompt still completes — the exact e2e scenario PR #21 fixed.
    #[tokio::test]
    async fn abort_mid_turn_cancels_and_next_turn_recovers() {
        let sync = Arc::new(SyncToolState::default());
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(SyncTool {
            state: Arc::clone(&sync),
        }));

        let client = MockChatClient::new(vec![
            // Iteration 1: model calls the blocking tool (turn holds here).
            tool_call_events("c1", "sync_tool", "{}"),
            // After cancellation + recovery: plain reply.
            text_events("recovered"),
        ]);
        let (msg_tx, msg_rx) = mpsc::unbounded_channel::<Value>();
        let out = Arc::new(std::sync::Mutex::new(Vec::new()));
        let transport: Arc<dyn Transport> = Arc::new(ChannelTransport {
            inbound: tokio::sync::Mutex::new(msg_rx),
            outbound: Arc::clone(&out),
        });
        let app = test_app(client, registry);

        let rpc = run_rpc_on(app, Arc::clone(&transport));
        let value = Arc::clone(&out);
        let driver = async move {
            // Start the turn; wait until the tool is executing (mid-turn).
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "prompt", "params": {"message": "do it"}, "id": 1}))
                .unwrap();
            sync.started.notified().await;

            // Abort lands on the LIVE turn: it must cancel.
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "abort", "id": 2}))
                .unwrap();
            // Let the reader demux the abort and the turn observe it.
            for _ in 0..16 {
                tokio::task::yield_now().await;
            }
            // Release the tool so the cancellation check fires.
            sync.release.notify_one();
            await_event(&value, "agent/error").await;

            // The next prompt must still complete — slot was reset.
            msg_tx
                .send(json!({"jsonrpc": "2.0", "method": "prompt", "params": {"message": "again"}, "id": 3}))
                .unwrap();
            await_event(&value, "agent/end").await;
            drop(msg_tx);
        };
        let (rpc_result, ()) = tokio::join!(rpc, driver);
        rpc_result.expect("run_rpc_on should complete");

        let events = {
            let buf = out.lock().unwrap().clone();
            parse_output(&buf)
        };
        assert_eq!(
            events_of_type(&events, "agent/error").len(),
            1,
            "live-turn abort must surface exactly one agent/error"
        );
        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 1, "prompt after mid-turn abort completes");
        assert_eq!(ends[0]["params"]["reply"], "recovered");
    }

    #[tokio::test]
    async fn clear_branches_to_root() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"clear","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["result"], json!({}));
    }

    #[tokio::test]
    async fn get_messages_returns_array() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"getMessages","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert!(resp["result"]["messages"].as_array().is_some());
    }

    #[tokio::test]
    async fn set_model_switches_model() {
        // The default TestProvider only advertises "mock-model"; advertise
        // "new-model" too so the switch resolves via /v1/models discovery.
        let providers = {
            let mut providers = ProviderRegistry::new();
            providers.add(Box::new(
                TestProvider::new("test", MockChatClient::new(vec![]))
                    .with_models(["mock-model", "new-model"]),
            ));
            providers
        };
        let events = rpc_run_with_providers(
            providers,
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"setModel","params":{"model":"new-model"},"id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["result"]["model"], "new-model");
        assert_eq!(resp["result"]["provider"], "test");
    }

    #[tokio::test]
    async fn set_model_switches_provider() {
        // Two providers: alpha serves alpha-1/alpha-2, beta serves beta-1/beta-2.
        let providers = {
            let mut providers = ProviderRegistry::new();
            providers.add(Box::new(
                TestProvider::new("alpha", MockChatClient::new(vec![]))
                    .with_models(["alpha-1", "alpha-2"]),
            ));
            providers.add(Box::new(
                TestProvider::new("beta", MockChatClient::new(vec![]))
                    .with_models(["beta-1", "beta-2"]),
            ));
            providers
        };

        let app = test_app_with_providers(providers, echo_registry());

        // Send setModel + getState in a single stream.
        let msg1 = serde_json::to_string(&serde_json::json!({
            "jsonrpc": "2.0",
            "method": "setModel",
            "params": {"model": "beta-1"},
            "id": 1
        }))
        .unwrap();
        let msg2 = serde_json::to_string(&serde_json::json!({
            "jsonrpc": "2.0",
            "method": "getState",
            "id": 2
        }))
        .unwrap();
        let stdin_data = format!(
            "{msg1}
{msg2}
"
        );
        let reader = Cursor::new(stdin_data.as_bytes().to_vec());
        let writer = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let writer_clone = std::sync::Arc::clone(&writer);
        let transport: Arc<dyn Transport> =
            Arc::new(StdioTransport::new(reader, WriterWrapper(writer_clone)));

        run_rpc_on(app, transport).await.expect("should not panic");

        let output = std::sync::Arc::try_unwrap(writer)
            .unwrap()
            .into_inner()
            .unwrap();
        let events = parse_output(&output);
        let all_resps = responses(&events);

        // setModel response: model switched to beta-1, provider switched to beta.
        assert_eq!(all_resps[0]["result"]["model"], "beta-1");
        assert_eq!(all_resps[0]["result"]["provider"], "beta");

        // setModel response also carries the post-switch context-window stats,
        // so clients can refresh their footer in the same round-trip (no
        // separate getSessionStats needed just to reflect the new window).
        assert!(all_resps[0]["result"]["contextWindow"].is_number());
        assert!(all_resps[0]["result"]["estimatedUsed"].is_number());
        assert!(all_resps[0]["result"]["utilizationPercent"].is_number());

        // getState confirms the switch persisted.
        assert_eq!(all_resps[1]["result"]["provider"], "beta");
        assert_eq!(all_resps[1]["result"]["model"], "beta-1");
    }

    #[tokio::test]
    async fn set_model_rejects_unknown_model() {
        // Provider test only serves mock-model; "unknown-model" is not
        // advertised, so the switch must be rejected.
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"setModel","params":{"model":"unknown-model"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
            ],
        )
        .await;

        let resps = responses(&events);

        // setModel response must be a JSON-RPC error, not a success.
        assert!(
            resps[0].get("error").is_some(),
            "expected an error response"
        );
        let message = resps[0]["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("unknown-model"),
            "error message should name the rejected model: {message}"
        );

        // getState should confirm the model and provider are unchanged.
        assert_eq!(resps[1]["result"]["provider"], "test");
        assert_eq!(resps[1]["result"]["model"], "test-model");
    }

    #[tokio::test]
    async fn set_model_rejects_unknown_provider() {
        // `provider:model` with a provider that isn't configured must be
        // rejected, even though the syntax bypasses model discovery.
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"setModel","params":{"model":"nope:mock-model"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
            ],
        )
        .await;

        let resps = responses(&events);

        assert!(
            resps[0].get("error").is_some(),
            "expected an error response"
        );
        let message = resps[0]["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("nope"),
            "error message should name the rejected provider: {message}"
        );

        // Unchanged.
        assert_eq!(resps[1]["result"]["provider"], "test");
        assert_eq!(resps[1]["result"]["model"], "test-model");
    }

    #[tokio::test]
    async fn set_model_explicit_provider_trusts_model_id() {
        // `provider:model` with a *known* provider skips discovery and trusts
        // the user's model id, even if it isn't advertised via /v1/models.
        let providers = {
            let mut providers = ProviderRegistry::new();
            providers.add(Box::new(
                TestProvider::new("alpha", MockChatClient::new(vec![])).with_models(["alpha-1"]),
            ));
            providers.add(Box::new(
                TestProvider::new("beta", MockChatClient::new(vec![])).with_models(["beta-1"]),
            ));
            providers
        };
        let events = rpc_run_with_providers(
            providers,
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"setModel","params":{"model":"beta:beta-unlisted"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
            ],
        )
        .await;

        let resps = responses(&events);

        // Success: provider switched to beta, model string accepted verbatim.
        assert_eq!(resps[0]["result"]["model"], "beta-unlisted");
        assert_eq!(resps[0]["result"]["provider"], "beta");
        assert_eq!(resps[1]["result"]["model"], "beta-unlisted");
        assert_eq!(resps[1]["result"]["provider"], "beta");
    }

    #[tokio::test]
    async fn list_models_returns_array() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"listModels","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert!(resp["result"]["models"].as_array().is_some());
    }

    #[tokio::test]
    async fn resumed_usage_reports_partial_history_and_unpriced_requests() {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("old.jsonl");
        let header = serde_json::json!({"type":"Header","version":2,"id":"legacy01","cwd":".","created_at_secs":1,"parent_session":null});
        std::fs::write(
            &path,
            format!(
                "{header}
"
            ),
        )
        .unwrap();
        let mut session = Session::open(&path).unwrap();
        session.accumulate_usage(
            &rho_ai::StreamUsage::new(100, 25)
                .with_cached(30)
                .with_cost(0.25),
        );
        session.accumulate_usage(&rho_ai::StreamUsage::new(10, 5));
        session.flush().unwrap();
        drop(session);
        let resume = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"resumeSession","params":{"path":path}}).to_string();
        let stats = r#"{"jsonrpc":"2.0","method":"getSessionStats","id":2}"#;
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                &resume,
                stats,
                r#"{"jsonrpc":"2.0","method":"newSession","id":3}"#,
                r#"{"jsonrpc":"2.0","method":"getSessionStats","id":4}"#,
            ],
        )
        .await;
        let replies = responses(&events);
        let usage = &replies[1]["result"]["apiUsage"];
        assert_eq!(usage["requestCount"], 2);
        assert_eq!(usage["totalInputTokens"], 110);
        assert_eq!(usage["totalOutputTokens"], 30);
        assert_eq!(usage["totalCachedTokens"], 30);
        assert_eq!(usage["totalCost"], 0.25);
        assert_eq!(usage["historyIncomplete"], true);
        assert_eq!(usage["unpricedRequests"], 1);
        let fresh = &replies[3]["result"]["apiUsage"];
        assert_eq!(fresh["requestCount"], 0);
        assert_eq!(fresh["historyIncomplete"], false);
        assert_eq!(fresh["unpricedRequests"], 0);
    }

    #[tokio::test]
    async fn get_session_stats_returns_fields() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"getSessionStats","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert!(resp["result"]["contextWindow"].is_number());
        assert!(resp["result"]["estimatedUsed"].is_number());
        assert!(resp["result"]["apiUsage"].is_object());
        assert_eq!(resp["result"]["apiUsage"]["totalInputTokens"], 0);
        assert_eq!(resp["result"]["apiUsage"]["totalOutputTokens"], 0);
        assert_eq!(resp["result"]["apiUsage"]["totalCachedTokens"], 0);
        assert_eq!(resp["result"]["apiUsage"]["requestCount"], 0);
        // The phase breakdown is always present on the wire. Buckets are
        // integers (possibly zero, possibly populated if the seed session
        // has classified entries); assert structure rather than specific
        // values so this isn't coupled to the seed.
        let phase = &resp["result"]["phaseTokens"];
        for key in [
            "exploration",
            "execution",
            "verification",
            "conclusion",
            "unclassified",
        ] {
            assert!(
                phase[key].is_i64(),
                "phaseTokens.{key} should be an integer, got {}",
                phase[key]
            );
        }
    }

    #[tokio::test]
    async fn list_sessions_returns_array() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"listSessions","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert!(resp["result"]["sessions"].as_array().is_some());
    }

    #[tokio::test]
    async fn compact_returns_response() {
        // Even with a small session, compact should return a response.
        // It may succeed or fail "nothing to compact" — either is fine.
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"compact","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        // Should have either result or error, but both are valid responses
        assert!(resp.get("result").is_some() || resp.get("error").is_some());
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 8. Message serialization
    // ═══════════════════════════════════════════════════════════════════════

    #[test]
    fn message_to_json_system() {
        let msg = ChatMessage::System {
            content: vec![ContentBlock::Text {
                text: "Be helpful.".into(),
            }],
        };
        let v = message_to_json(&msg);
        assert_eq!(v["role"], "system");
        assert_eq!(v["content"], "Be helpful.");
    }

    #[test]
    fn message_to_json_user() {
        let msg = ChatMessage::User {
            content: vec![ContentBlock::Text {
                text: "hello".into(),
            }],
        };
        let v = message_to_json(&msg);
        assert_eq!(v["role"], "user");
        assert_eq!(v["content"], "hello");
    }

    #[test]
    fn message_to_json_assistant_with_tools() {
        let msg = ChatMessage::Assistant {
            finish_reason: None,
            content: vec![],
            tool_calls: vec![ModelToolCall {
                id: ToolCallId::new("c1".to_owned()),
                call_type: "function".into(),
                function: ToolCallFunction {
                    name: ToolName::new("read_file".to_owned()),
                    arguments: r#"{"path":"a.rs"}"#.into(),
                },
            }],
        };
        let v = message_to_json(&msg);
        assert_eq!(v["role"], "assistant");
        let calls = v["toolCalls"].as_array().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["id"], "c1");
        assert_eq!(calls[0]["name"], "read_file");
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 9. listTools
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn list_tools_returns_registered_tools() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"listTools","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["error"], Value::Null, "no error: {resp}");
        let tools = resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "echo_tool");
        assert_eq!(tools[0]["risk"], "read");
        assert!(tools[0]["parameters"].is_object());
    }

    #[tokio::test]
    async fn list_tools_destructive_shows_risk() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            destructive_registry(),
            &[r#"{"jsonrpc":"2.0","method":"listTools","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        let tools = resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools[0]["name"], "destroy_tool");
        assert_eq!(tools[0]["risk"], "destructive");
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 10. resumeSession
    // ═══════════════════════════════════════════════════════════════════════

    #[tokio::test]
    async fn resume_session_missing_path_returns_error() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"resumeSession","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["error"]["code"], INVALID_PARAMS);
    }

    #[tokio::test]
    async fn resume_session_nonexistent_file_returns_error() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"resumeSession","params":{"path":"/tmp/nonexistent_rho_session.jsonl"},"id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["error"]["code"], INTERNAL_ERROR);
        assert!(
            resp["error"]["message"]
                .as_str()
                .unwrap()
                .contains("failed to open session")
        );
    }

    #[tokio::test]
    async fn resume_session_valid_file_returns_session_info() {
        // Create a real persisted session, then resume it via RPC. Under a
        // temp HOME: `Session::new` saves under `<HOME>/.rho/sessions`,
        // and the import tests move HOME — a test reading the real one
        // here would look for its file where it no longer is.
        with_temp_home(|home| {
            Box::pin(async move {
                let dir = home.join("rho_test_resume");
                std::fs::create_dir_all(&dir).unwrap();
                let mut session = Session::new("test-model", Some("system prompt"), vec![], &dir);
                session.flush().unwrap();
                let save_path = session.save_path().unwrap();
                let path_str = save_path.display().to_string().replace(std::path::MAIN_SEPARATOR, "/");

                let events = rpc_run(
                    MockChatClient::new(vec![]),
                    echo_registry(),
                    &[&format!(
                        r#"{{"jsonrpc":"2.0","method":"resumeSession","params":{{"path":"{path_str}"}},"id":1}}"#,
                    )],
                )
                .await;

                let resp = &responses(&events)[0];
                assert_eq!(resp["error"], Value::Null, "no error: {resp}");
                assert_eq!(resp["result"]["entryCount"], 1); // system prompt entry
                assert_eq!(resp["result"]["model"], "test-model");
                assert!(resp["result"]["path"].as_str().unwrap().contains(".jsonl"));
            })
        })
        .await;
    }

    #[test]
    fn message_to_json_tool_result() {
        let msg = ChatMessage::Tool {
            tool_call_id: ToolCallId::new("c1".to_owned()),
            content: vec![ContentBlock::Text {
                text: "file contents".into(),
            }],
        };
        let v = message_to_json(&msg);
        assert_eq!(v["role"], "tool");
        assert_eq!(v["toolCallId"], "c1");
        assert_eq!(v["content"], "file contents");
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Memory tool integration
    // ═══════════════════════════════════════════════════════════════════════

    async fn memory_registry() -> ToolRegistry {
        let mem = rho_memory::Memory::open_in_memory()
            .await
            .expect("memory db");
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(rho_tools::MemoryTool::new(std::sync::Arc::new(
            mem,
        ))));
        registry
    }

    #[tokio::test]
    async fn prompt_memory_store_and_reply() {
        // Model calls memory store, gets result, then replies with text.
        let store_args = serde_json::json!({
            "operation": "store",
            "title": "Test Doc",
            "content": "important fact",
            "tags": ["test"]
        });
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "memory", serde_json::to_string(&store_args).unwrap()),
            text_events("stored"),
        ]);
        let events = rpc_run(
            client,
            memory_registry().await,
            &[serde_json::to_string(&serde_json::json!({
                "jsonrpc": "2.0",
                "method": "prompt",
                "params": {"message": "remember this"},
                "id": 1
            }))
            .unwrap()
            .as_str()],
        )
        .await;

        let tool_calls = events_of_type(&events, "tool/call");
        assert_eq!(tool_calls.len(), 1);
        assert_eq!(tool_calls[0]["params"]["name"], "memory");

        let tool_results = events_of_type(&events, "tool/result");
        assert_eq!(tool_results.len(), 1);
        assert_eq!(tool_results[0]["params"]["is_error"], false);

        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["params"]["reply"], "stored");
    }

    #[tokio::test]
    async fn prompt_memory_search_after_store() {
        // First turn: model stores a doc. Second turn: model searches and gets it back.
        let store_args = serde_json::json!({
            "operation": "store",
            "title": "Architecture",
            "content": "rho uses a layered architecture with rho-core as the kernel",
            "tags": ["architecture", "rho"]
        });
        let search_args = serde_json::json!({
            "operation": "search",
            "query": "layered architecture"
        });
        let client = MockChatClient::new(vec![
            // Turn 1: store
            tool_call_events("c1", "memory", serde_json::to_string(&store_args).unwrap()),
            text_events("saved"),
            // Turn 2: search
            tool_call_events("c2", "memory", serde_json::to_string(&search_args).unwrap()),
            text_events("found it"),
        ]);
        let lines: Vec<String> = vec![
            serde_json::to_string(&serde_json::json!({
                "jsonrpc": "2.0",
                "method": "prompt",
                "params": {"message": "remember the architecture"},
                "id": 1
            }))
            .unwrap(),
            serde_json::to_string(&serde_json::json!({
                "jsonrpc": "2.0",
                "method": "prompt",
                "params": {"message": "what architecture does rho use"},
                "id": 2
            }))
            .unwrap(),
        ];
        let line_refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let events = rpc_run(client, memory_registry().await, &line_refs).await;

        // Two prompts → two agent/end notifications
        let ends = events_of_type(&events, "agent/end");
        assert_eq!(ends.len(), 2);

        // Both turns should have tool calls and results
        let tool_results = events_of_type(&events, "tool/result");
        assert_eq!(tool_results.len(), 2);
        // All tool results should succeed
        for r in &tool_results {
            assert_eq!(r["params"]["is_error"], false);
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 8. Mid-turn steering
    // ═══════════════════════════════════════════════════════════════════════

    /// Shared synchronization state for [`SyncTool`].
    ///
    /// The tool signals [`SyncToolState::started`] when it begins executing,
    /// then blocks on [`SyncToolState::release`] so a test can inject messages
    /// strictly mid-turn (after the tool runs, before the next tool-batch seam).
    #[derive(Default)]
    struct SyncToolState {
        /// Notified once when the tool begins executing.
        started: Notify,
        /// The tool blocks until this is notified.
        release: Notify,
    }

    /// A tool that blocks until released, letting a test control exactly when a
    /// tool-call iteration completes. Used to inject steering messages
    /// deterministically mid-turn.
    struct SyncTool {
        /// Shared state, cloned from the test harness.
        state: Arc<SyncToolState>,
    }

    #[async_trait]
    impl Tool for SyncTool {
        fn name(&self) -> ToolName {
            ToolName::from("sync_tool")
        }

        fn description(&self) -> &str {
            "synchronizing test tool"
        }

        fn parameters_schema(&self) -> Value {
            json!({"type": "object", "properties": {}})
        }

        fn risk(&self) -> ToolRisk {
            ToolRisk::Read
        }

        async fn execute(
            &self,
            _arguments: Value,
            _cancel: CancellationToken,
        ) -> rho_core::Result<ToolOutcome> {
            self.state.started.notify_one();
            self.state.release.notified().await;
            Ok(ToolOutcome::Immediate(ToolResult::success("sync done")))
        }
    }

    /// A transport backed by an mpsc channel of inbound messages and a captured
    /// buffer for outbound writes.
    ///
    /// Unlike [`StdioTransport`] over a [`Cursor`] (which yields every line up
    /// front), `ChannelTransport` lets a test control *when* each message
    /// becomes readable — essential for injecting a steering message strictly
    /// mid-turn. Dropping the sender yields [`ReadResult::Eof`].
    struct ChannelTransport {
        /// Inbound messages; `recv` returning `None` (sender dropped) is EOF.
        inbound: tokio::sync::Mutex<mpsc::UnboundedReceiver<Value>>,
        /// Captured outbound writes (newline-delimited JSON).
        outbound: Arc<std::sync::Mutex<Vec<u8>>>,
    }

    #[async_trait]
    impl Transport for ChannelTransport {
        async fn read_message(&self) -> ReadResult {
            match self.inbound.lock().await.recv().await {
                Some(v) => ReadResult::Message(v),
                None => ReadResult::Eof,
            }
        }

        async fn write_message(&self, value: &Value) -> anyhow::Result<()> {
            let mut guard = self
                .outbound
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            writeln!(guard, "{value}")?;
            guard.flush()?;
            Ok(())
        }
    }

    /// A steering message (`prompt` with `steer: true`) injected mid-turn is
    /// queued and drained at the tool-batch seam, so it reaches the next LLM
    /// call — even though the turn was already running when it arrived.
    ///
    /// This exercises the concurrent reader: the message becomes readable while
    /// a turn is in progress, so a single-threaded read loop could never see it
    /// in time.
    #[tokio::test]
    async fn steer_message_injected_mid_turn() {
        let sync = Arc::new(SyncToolState::default());
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(SyncTool {
            state: Arc::clone(&sync),
        }));

        // Iteration 1: model calls the blocking tool. Iteration 2: model
        // answers. A spare third response keeps the mock from panicking on the
        // *pre-steering* code path, where the steer is misrouted as a second
        // prompt — it is unused once the reader routes steers correctly.
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "sync_tool", "{}"),
            text_events("after steer"),
            text_events("unused on green path"),
        ]);
        let probe = client.clone();

        let (msg_tx, msg_rx) = mpsc::unbounded_channel::<Value>();
        let transport: Arc<dyn Transport> = Arc::new(ChannelTransport {
            inbound: tokio::sync::Mutex::new(msg_rx),
            outbound: Arc::new(std::sync::Mutex::new(Vec::new())),
        });
        let app = test_app(client, registry);

        // Drive the RPC loop concurrently with the injection script. `join!`
        // polls both on this task (no `Send` requirement on `App`).
        let rpc = run_rpc_on(app, Arc::clone(&transport));
        let driver = async move {
            // 1. Start the turn.
            msg_tx
                .send(json!({
                    "jsonrpc": "2.0",
                    "method": "prompt",
                    "params": {"message": "do it"},
                    "id": 1,
                }))
                .unwrap();
            // 2. Wait until the tool is executing (genuinely mid-turn).
            sync.started.notified().await;
            // 3. Inject the steer.
            msg_tx
                .send(json!({
                    "jsonrpc": "2.0",
                    "method": "prompt",
                    "params": {"message": "STEER MSG", "steer": true},
                    "id": 2,
                }))
                .unwrap();
            // Let the reader task drain the channel and enqueue the steer.
            // (`#[tokio::test]` is single-threaded, so `yield_now` lets the
            // spawned reader make progress between the driver's awaits.)
            for _ in 0..16 {
                tokio::task::yield_now().await;
            }
            // 4. Release the tool; the seam runs and drains the steer before
            //    the next LLM call.
            sync.release.notify_one();
            // 5. Close the transport so the reader hits EOF and the loop exits.
            drop(msg_tx);
        };
        let (rpc_result, ()) = tokio::join!(rpc, driver);
        rpc_result.expect("run_rpc_on should complete");

        // The steer must have reached the second LLM call.
        let requests = probe.requests();
        assert_eq!(
            requests.len(),
            2,
            "expected exactly two LLM calls (one tool call + one steer-injected reply)"
        );
        let second = format!("{:?}", requests[1]);
        assert!(
            second.contains("STEER MSG"),
            "steering message was not injected before the second LLM call; second request: {second}",
        );
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 12. Branching: fork / listBranches / switchBranch
    // ═══════════════════════════════════════════════════════════════════════

    /// Seed a named, persisted primary so these tests do not depend on the
    /// separate live-roster issue for freshly created unnamed branches.
    fn branch_fixture(path: &std::path::Path) -> App {
        let header = json!({
            "type": "Header", "version": rho_core::session::persist::SESSION_FORMAT_VERSION,
            "id": "branch03", "cwd": ".", "created_at_secs": 1, "parent_session": null
        });
        std::fs::write(path, format!("{header}\n")).unwrap();
        let mut seed = Session::open(path).unwrap();
        seed.append_user_message("root");
        seed.name_cursor(&seed.cursor_id().to_string(), "baseline")
            .unwrap();
        seed.flush().unwrap();
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        *app.agent.session_mut() = Session::open(path).unwrap();
        app
    }

    /// Dispatch without transport EOF, which would flush the session on close.
    async fn branch_request(app: &mut App, method: &str, params: Value) -> Value {
        let recorder = Arc::new(RecordingTransport::default());
        dispatch_request(app, method, params, &json!(1), recorder.clone()).await;
        recorder.take_response()
    }

    /// A fresh primary must remain reachable without naming it or reopening.
    #[tokio::test]
    async fn live_roster_unnamed_primary_round_trip() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let primary = app.agent.session().cursor_id();
        let leaf = app.agent.session().leaf();
        let fork = branch_request(&mut app, "fork", json!({})).await;
        let sibling = fork["result"]["cursorId"].as_str().unwrap();
        for target in [sibling, &primary.to_string()] {
            let params = json!({"cursorId":target});
            let response = branch_request(&mut app, "switchBranch", params).await;
            assert_eq!(response["result"]["cursorId"], target, "{response}");
        }
        assert_eq!(app.agent.session().cursor_id(), primary);
        assert_eq!(app.agent.session().leaf(), leaf);
    }

    #[tokio::test]
    async fn branch_write_fork_is_immediate_and_keeps_selection() {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("fork.jsonl");
        let mut app = branch_fixture(&path);
        let original = app.agent.session().cursor_id();
        let response = branch_request(&mut app, "fork", json!({})).await;
        let id = response["result"]["cursorId"].as_str().unwrap();
        assert_eq!(app.agent.session().cursor_id(), original);
        let reopened = Session::open(&path).unwrap();
        assert_eq!(reopened.cursor_id(), original);
        assert_ne!(id, original.to_string());
        assert_eq!(reopened.restore_cursor(id).unwrap().leaf(), reopened.leaf());
    }

    /// Start each operation from a durable label, not a queued rename.
    async fn check_immediate_name(name: &str, expected: Option<&str>) {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("name.jsonl");
        let mut app = branch_fixture(&path);
        let id = app.agent.session().cursor_id().to_string();
        let params = json!({"cursorId":id,"name":name});
        let response = branch_request(&mut app, "nameBranch", params).await;
        assert!(response.get("result").is_some(), "{response}");
        let reopened = Session::open(&path).unwrap();
        assert_eq!(reopened.cursors()[0].name.as_deref(), expected);
    }

    #[tokio::test]
    async fn branch_write_rename_is_immediate() {
        check_immediate_name("renamed", Some("renamed")).await;
    }

    #[tokio::test]
    async fn branch_write_clear_is_immediate() {
        check_immediate_name("  ", None).await;
    }

    /// Replace the session before any prompt, branch switch or close.
    async fn check_branch_replacement(method: &str) {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("replace.jsonl");
        let mut app = branch_fixture(&path);
        let fork = branch_request(&mut app, "fork", json!({})).await;
        let id = fork["result"]["cursorId"].as_str().unwrap();
        let params = json!({"cursorId":id,"name":"experiment"});
        let named = branch_request(&mut app, "nameBranch", params).await;
        assert!(named.get("result").is_some(), "{named}");
        let params = if method == "resumeSession" {
            json!({"path":path})
        } else {
            json!({})
        };
        let replaced = branch_request(&mut app, method, params).await;
        assert!(replaced.get("result").is_some(), "{replaced}");
        let reopened = Session::open(&path).unwrap();
        let session = if method == "resumeSession" {
            app.agent.session()
        } else {
            &reopened
        };
        let branch = session
            .cursors()
            .into_iter()
            .find(|c| c.id == id)
            .expect("fork survived replacement");
        assert_eq!(branch.name.as_deref(), Some("experiment"));
    }

    #[tokio::test]
    async fn branch_write_survives_new_session() {
        check_branch_replacement("newSession").await;
    }

    #[tokio::test]
    async fn branch_write_survives_same_file_resume() {
        check_branch_replacement("resumeSession").await;
    }

    /// Block the save path, then restore it and check that a later flush
    /// cannot silently commit the failed operation.
    async fn check_branch_write_failure(name: Option<&str>) {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("blocked.jsonl");
        let backup = dir.path().join("original.jsonl");
        let mut app = branch_fixture(&path);
        let original = app.agent.session().cursor_id();
        let before = app.agent.session().cursors();
        std::fs::rename(&path, &backup).unwrap();
        std::fs::create_dir(&path).unwrap();
        let response = if let Some(label) = name {
            let params = json!({"cursorId":original.to_string(),"name":label});
            branch_request(&mut app, "nameBranch", params).await
        } else {
            branch_request(&mut app, "fork", json!({})).await
        };
        let after = app.agent.session().cursors();
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(&backup, &path).unwrap();
        app.agent.session_mut().flush().unwrap();
        let saved = Session::open(&path).unwrap().cursors();
        assert_eq!(
            response["error"]["code"],
            INTERNAL_ERROR,
            "response: {response}; live roster changed: {}; later flush changed disk: {}",
            after != before,
            saved != before
        );
        assert_eq!(app.agent.session().cursor_id(), original);
        assert_eq!(after, before);
        assert_eq!(saved, before);
    }

    #[tokio::test]
    async fn branch_write_failed_fork_preserves_roster() {
        check_branch_write_failure(None).await;
    }

    #[tokio::test]
    async fn branch_write_failed_rename_preserves_name() {
        check_branch_write_failure(Some("renamed")).await;
    }

    #[tokio::test]
    async fn branch_write_failed_clear_preserves_name() {
        check_branch_write_failure(Some("")).await;
    }

    /// A `fork` response carries a cursor id distinct from the original.
    #[tokio::test]
    async fn fork_returns_new_cursor_id() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"fork","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert!(resp.get("error").is_none(), "fork failed: {resp}");
        let new_id = resp["result"]["cursorId"]
            .as_str()
            .expect("cursorId present");
        assert_ne!(new_id, "");
    }
    /// After a fork the roster has both cursors, and exactly one is active.
    #[tokio::test]
    async fn list_branches_includes_forked_and_marks_active() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"fork","id":1}"#,
                r#"{"jsonrpc":"2.0","method":"listBranches","id":2}"#,
            ],
        )
        .await;

        let resp = responses(&events)
            .into_iter()
            .find(|r| r["result"]["branches"].is_array())
            .expect("listBranches response");
        let branches = resp["result"]["branches"].as_array().unwrap();
        assert_eq!(branches.len(), 2, "expected the original plus one fork");
        let active: Vec<_> = branches
            .iter()
            .filter(|b| b["active"].as_bool() == Some(true))
            .collect();
        assert_eq!(active.len(), 1, "exactly one cursor must be active");
    }

    /// A `Transport` that records everything written, for tests that need to
    /// inspect a response mid-sequence. Reads always report EOF, so it is only
    /// usable with direct `dispatch_request` calls — never with `run_rpc_on`.
    #[derive(Default)]
    struct RecordingTransport {
        written: std::sync::Mutex<Vec<Value>>,
    }

    impl RecordingTransport {
        /// Take the single response written since the last call.
        fn take_response(&self) -> Value {
            let mut written = self.written.lock().unwrap();
            assert_eq!(written.len(), 1, "expected exactly one response");
            written.pop().expect("just asserted non-empty")
        }
    }

    #[async_trait::async_trait]
    impl Transport for RecordingTransport {
        async fn read_message(&self) -> ReadResult {
            ReadResult::Eof
        }

        async fn write_message(&self, value: &Value) -> anyhow::Result<()> {
            self.written.lock().unwrap().push(value.clone());
            Ok(())
        }
    }

    /// Switching makes the target active: the roster's `active` flag moves.
    ///
    /// Driven imperatively through `dispatch_request` rather than `rpc_run`
    /// because the fork's id is only known at runtime — a second `rpc_run`
    /// builds a *different* `App` with different random cursor ids.
    #[tokio::test]
    async fn switch_branch_makes_target_active() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let recorder = Arc::new(RecordingTransport::default());
        let transport: Arc<dyn Transport> = recorder.clone();

        dispatch_request(&mut app, "fork", json!({}), &json!(1), transport.clone()).await;
        let forked = recorder.take_response();
        let fork_id = forked["result"]["cursorId"]
            .as_str()
            .expect("fork returns a cursorId")
            .to_owned();

        dispatch_request(
            &mut app,
            "listBranches",
            json!({}),
            &json!(2),
            transport.clone(),
        )
        .await;
        let listed = recorder.take_response();
        let branches = listed["result"]["branches"]
            .as_array()
            .expect("branches array")
            .clone();
        assert_eq!(branches.len(), 2, "original plus one fork");
        assert_eq!(
            branches
                .iter()
                .filter(|b| b["active"].as_bool() == Some(true))
                .count(),
            1,
            "exactly one active before the switch"
        );

        dispatch_request(
            &mut app,
            "switchBranch",
            json!({ "cursorId": fork_id }),
            &json!(3),
            transport.clone(),
        )
        .await;
        let switched = recorder.take_response();
        assert!(
            switched.get("error").is_none(),
            "switchBranch failed: {switched}"
        );

        dispatch_request(&mut app, "listBranches", json!({}), &json!(4), transport).await;
        let after = recorder.take_response();
        let active: Vec<&Value> = after["result"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["active"].as_bool() == Some(true))
            .collect();
        assert_eq!(active.len(), 1, "exactly one active after the switch");
        assert_eq!(active[0]["cursorId"].as_str(), Some(fork_id.as_str()));
    }

    /// A failed selection write must not switch the running agent either.
    #[tokio::test]
    async fn switch_branch_reports_write_failure_and_keeps_original() {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("blocked.jsonl");
        let header = json!({
            "type": "Header", "version": rho_core::session::persist::SESSION_FORMAT_VERSION,
            "id": "branch02", "cwd": ".", "created_at_secs": 1, "parent_session": null
        });
        std::fs::write(
            &path,
            format!(
                "{header}
"
            ),
        )
        .unwrap();
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let session = app.agent.session_mut();
        *session = Session::open(&path).unwrap();
        session.append_user_message("root");
        let original = session.cursor_id();
        let target = session.fork().unwrap().cursor_id().to_string();
        session.flush().unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();

        let recorder = Arc::new(RecordingTransport::default());
        dispatch_request(
            &mut app,
            "switchBranch",
            json!({"cursorId":target}),
            &json!(1),
            recorder.clone(),
        )
        .await;
        assert_eq!(recorder.take_response()["error"]["code"], INTERNAL_ERROR);
        assert_eq!(app.agent.session().cursor_id(), original);
    }

    /// Selection is request-local, and status uses the same budget as setModel after resume.
    #[tokio::test]
    async fn rho_status_tracks_switch_and_resume() {
        let alpha = MockChatClient::new(vec![text_events("first")]);
        let beta = MockChatClient::new(vec![
            text_events("second"),
            tool_call_events("s1", "rho_status", "{}"),
            text_events("done"),
        ]);
        let mut providers = ProviderRegistry::new();
        providers.add(Box::new(TestProvider::new("alpha", alpha.clone())));
        providers.add(Box::new(TestProvider::new("beta", beta.clone())));
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(rho_tools::RhoStatus));
        let mut app = test_app_with_providers(providers, registry);
        app.agent.run("first").await.unwrap();
        let initial = alpha.requests();
        let rho_ai::LlmMessage::System(system) = &initial[0].messages[0] else {
            panic!("missing system message");
        };
        assert!(system.contains("alpha") && system.contains("test-model"));
        assert_eq!(
            app.agent.session().system_prompt().unwrap(),
            "You are a helpful assistant."
        );

        let model = "deepseek/deepseek-v4.1-flash";
        let switched = branch_request(
            &mut app,
            "setModel",
            json!({"model":format!("beta:{model}")}),
        )
        .await;
        assert_eq!(switched["result"]["contextWindow"], 1_048_576, "{switched}");
        app.agent.run("second").await.unwrap();
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let mut saved = Session::new("previous", Some("Saved prompt."), vec![], dir.path());
        saved.flush().unwrap();
        let resumed = branch_request(
            &mut app,
            "resumeSession",
            json!({"path":saved.save_path().unwrap()}),
        )
        .await;
        assert_eq!(resumed["result"]["model"], model, "{resumed}");
        let reserve = app.agent.session().token_budget().completion_reserve;
        let events = rpc_run_app(
            app,
            &[r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"status"},"id":1}"#],
        )
        .await;
        let results = events_of_type(&events, "tool/result");
        assert_eq!(results.len(), 1, "{events:#?}");
        let status: Value =
            serde_json::from_str(results[0]["params"]["output"].as_str().unwrap()).unwrap();
        assert_eq!(
            status["selection"],
            json!({"provider":"beta", "model":model})
        );
        assert_eq!(
            status["context_window"],
            switched["result"]["contextWindow"]
        );
        assert_eq!(status["completion_reserve"], reserve);
        assert_eq!(status["prompt_budget"], 1_048_576 - reserve);
        assert!(status["estimated_used"].as_u64().unwrap() > 0);
        let requests = beta.requests();
        assert_eq!(requests.len(), 3);
        for request in requests {
            let rho_ai::LlmMessage::System(system) = &request.messages[0] else {
                panic!("missing system message");
            };
            assert!(system.contains("beta") && system.contains(model));
            assert!(!system.contains("alpha") && !system.contains("test-model"));
            assert_eq!(system.matches("Rho selection").count(), 1);
        }
    }

    /// Recovery must follow the active cursor even when no JSONL file exists.
    #[tokio::test]
    async fn session_summary_follows_named_in_memory_branch() {
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(rho_tools::SessionSummary));
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "session_summary", "{}"),
            text_events("done"),
        ]);
        let mut app = test_app(client, registry);
        let session = app.agent.session_mut();
        assert!(session.save_path().is_none());
        session.append_user_message("shared requirement");
        let branch = session.fork().unwrap().cursor_id().to_string();
        session.append_user_message("sibling only");
        session.name_cursor(&branch, "tea-room").unwrap();
        let switched = branch_request(&mut app, "switchBranch", json!({"cursorId":branch})).await;
        assert_eq!(switched["result"]["cursorId"], branch);
        app.agent.session_mut().append_user_message("active only");

        let events = rpc_run_app(
            app,
            &[r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"summarise"},"id":1}"#],
        )
        .await;
        let results = events_of_type(&events, "tool/result");
        assert_eq!(results.len(), 1, "{events:#?}");
        let result = &results[0]["params"];
        assert_eq!(result["is_error"], false, "{result}");
        let output = result["output"].as_str().unwrap();
        assert!(output.contains("tea-room"), "{output}");
        assert!(output.contains("shared requirement"), "{output}");
        assert!(output.contains("active only"), "{output}");
        assert!(!output.contains("sibling only"), "{output}");
    }

    /// A system-only session has model context but no operator transcript.
    #[tokio::test]
    async fn get_history_excludes_system_prompt_without_changing_get_messages() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let context = branch_request(&mut app, "getMessages", json!({})).await;
        assert_eq!(context["result"]["messages"][0]["role"], "system");
        let history = branch_request(&mut app, "getHistory", json!({})).await;
        assert_eq!(
            history["result"],
            json!({
                "cursorId": app.agent.session().cursor_id().to_string(), "entries": []
            })
        );
    }

    /// Only the engine's retry gets an origin, even when the operator typed the same words.
    #[tokio::test]
    async fn get_history_identifies_recovery_without_guessing_from_text() {
        let text = "Your previous response was empty. Please provide a tool call or text response and try again.";
        let prompt = json!({"jsonrpc":"2.0","method":"prompt","params":{"message":text},"id":1});
        let client = MockChatClient::new(vec![
            rho_test_helpers::length_truncated_events("", ""),
            text_events("recovered"),
        ]);
        let events = rpc_run(
            client,
            echo_registry(),
            &[
                &prompt.to_string(),
                r#"{"jsonrpc":"2.0","method":"getMessages","id":2}"#,
                r#"{"jsonrpc":"2.0","method":"getHistory","id":3}"#,
            ],
        )
        .await;
        let replies = responses(&events);
        assert_eq!(replies[0]["result"]["reply"], "recovered");
        let context = replies[1]["result"]["messages"].as_array().unwrap();
        let user = json!({"role":"user","content":text});
        assert_eq!(context.iter().filter(|msg| **msg == user).count(), 2);
        let entries = replies[2]["result"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 3, "{entries:?}");
        assert_eq!(entries[0]["role"], "user");
        assert_eq!(entries[0]["content"], text);
        assert!(entries[0].get("origin").is_none());
        assert_eq!(entries[1]["role"], "user");
        assert_eq!(entries[1]["origin"], "agentRecovery");
        assert_eq!(entries[1]["content"], text);
        assert_eq!(entries[1]["resolution"], "full");
        assert_ne!(entries[0]["entryId"], entries[1]["entryId"]);
        assert_eq!(entries[2]["role"], "assistant");
        assert_eq!(entries[2]["content"], "recovered");
    }

    /// History must retain the recovery entry's identity and branch resolution.
    #[tokio::test]
    async fn get_history_restores_pinned_recovery_after_resume() {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("recovery.jsonl");
        let mut app = branch_fixture(&path);
        let session = app.agent.session_mut();
        let id = session.append_custom_message(
            rho_core::agent::RECOVERY_MESSAGE_KIND.into(),
            vec![ContentBlock::Text {
                text: "Retry the response.".into(),
            }],
        );
        session.pin_entry(&id).unwrap();
        session.flush().unwrap();
        drop(app);
        let mut fresh = test_app(MockChatClient::new(vec![]), echo_registry());
        let resumed = branch_request(&mut fresh, "resumeSession", json!({"path":path})).await;
        assert!(resumed.get("result").is_some(), "{resumed}");
        let history = branch_request(&mut fresh, "getHistory", json!({})).await;
        let entries = &history["result"]["entries"];
        assert_eq!(
            entries[1],
            json!({
                "entryId": id.to_string(), "role":"user", "origin":"agentRecovery",
                "content":"Retry the response.", "resolution":"pinned"
            }),
            "{entries}"
        );
    }

    /// Other extensions remain outside the ordinary operator transcript.
    #[tokio::test]
    async fn get_history_excludes_unrelated_custom_messages() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        app.agent.session_mut().append_custom_message(
            "other.recovery.v1".into(),
            vec![ContentBlock::Text {
                text: "extension only".into(),
            }],
        );
        let history = branch_request(&mut app, "getHistory", json!({})).await;
        assert_eq!(history["result"]["entries"], json!([]));
    }

    /// A recorded tool result must pair with its call, even without live notifications.
    #[tokio::test]
    async fn get_history_preserves_tool_correlation_and_assistant_text() {
        let client = MockChatClient::new(vec![
            tool_call_events("c1", "echo_tool", "{}"),
            text_events("done"),
        ]);
        let events = rpc_run(
            client,
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"prompt","params":{"message":"use tool"},"id":1}"#,
                r#"{"jsonrpc":"2.0","method":"getHistory","id":2}"#,
            ],
        )
        .await;
        let replies = responses(&events);
        let entries = replies[1]["result"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 4, "{entries:?}");
        assert_eq!(entries[0]["role"], "user");
        assert_eq!(entries[0]["content"], "use tool");
        assert_eq!(entries[1]["role"], "assistant");
        assert_eq!(
            entries[1]["toolCalls"],
            json!([{"id":"c1","name":"echo_tool","arguments":"{}"}])
        );
        assert_eq!(entries[2]["role"], "tool");
        assert_eq!(entries[2]["toolCallId"], "c1");
        assert_eq!(entries[2]["content"], "echo");
        assert_eq!(entries[3]["role"], "assistant");
        assert_eq!(entries[3]["content"], "done");
    }

    /// History retains original messages on the selected path, not fitted model context.
    #[tokio::test]
    async fn get_history_restores_compacted_originals_without_sibling_messages() {
        use rho_core::{EntryResolution, MechanicalCompactionStrategy};

        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let mut app = branch_fixture(&dir.path().join("history.jsonl"));
        let session = app.agent.session_mut();
        let root = session.leaf().unwrap();
        let shared = session.append_user_message("original requirements");
        let fork = session.fork().unwrap().cursor_id().to_string();
        session.pin_entry(&shared).unwrap();
        session.append_user_message("sibling only");

        let switched = branch_request(&mut app, "switchBranch", json!({"cursorId": fork})).await;
        assert_eq!(switched["result"]["cursorId"], fork);
        let branch = app.agent.session_mut();
        let latest = branch.append_user_message("selected branch only");
        branch.pin_entry(&latest).unwrap();
        let summary = branch
            .compact_older_than(1, &MechanicalCompactionStrategy::new())
            .await
            .unwrap();
        let compacted = EntryResolution::Compacted { into: summary };
        assert_eq!(branch.resolution_of(&root), EntryResolution::Full);
        assert_eq!(branch.resolution_of(&shared), compacted);
        assert_eq!(branch.resolution_of(&latest), EntryResolution::Pinned);

        let response = branch_request(&mut app, "getHistory", json!({})).await;
        assert!(response.get("result").is_some(), "{response}");
        let result = &response["result"];
        assert_eq!(result["cursorId"], fork);
        let entries = result["entries"].as_array().unwrap();
        // No sibling messages, bookkeeping or synthetic summary.
        assert_eq!(entries.len(), 3, "{entries:?}");
        for (entry, (id, text, resolution)) in entries.iter().zip([
            (root, "root", "full"),
            (shared, "original requirements", "compacted"),
            (latest, "selected branch only", "pinned"),
        ]) {
            assert_eq!(entry["entryId"], id.to_string());
            assert_eq!(entry["role"], "user");
            assert_eq!(entry["content"], text);
            assert_eq!(entry["resolution"], resolution);
        }
    }

    /// Exercise the branch lifecycle across transport EOF and a fresh app.
    /// Pins and mechanical compaction are configured directly in the engine.
    #[tokio::test]
    async fn branch_lifecycle_survives_eof_and_resume() {
        use rho_core::{EntryPayload, EntryResolution, MechanicalCompactionStrategy};

        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("lifecycle.jsonl");
        let mut app = branch_fixture(&path);
        let a = app.agent.session().cursor_id().to_string();
        let first = app
            .agent
            .session_mut()
            .append_user_message("shared requirements");
        let second = app.agent.session_mut().append_user_message("shared design");
        let fork = branch_request(&mut app, "fork", json!({})).await;
        let b = fork["result"]["cursorId"].as_str().unwrap();
        let name = json!({"cursorId":b,"name":"experiment"});
        let named = branch_request(&mut app, "nameBranch", name).await;
        assert_eq!(named["result"]["name"], "experiment");
        app.agent.session_mut().pin_entry(&first).unwrap();
        let work = app.agent.session_mut().append_user_message("baseline only");

        let to_b = json!({"cursorId":b});
        let switched = branch_request(&mut app, "switchBranch", to_b.clone()).await;
        assert_eq!(switched["result"]["cursorId"], b);
        let branch = app.agent.session_mut();
        assert_eq!(branch.resolution_of(&first), EntryResolution::Full);
        branch.pin_entry(&second).unwrap();
        let summary = branch
            .compact_older_than(1, &MechanicalCompactionStrategy::new())
            .await
            .unwrap();
        let payload = branch.entry(&summary).unwrap().payload;
        assert!(matches!(payload, EntryPayload::Compaction { .. }));
        let compacted = EntryResolution::Compacted {
            into: summary.clone(),
        };
        assert_eq!(branch.resolution_of(&first), compacted);

        let back = branch_request(&mut app, "switchBranch", json!({"cursorId":a})).await;
        assert_eq!(back["result"]["cursorId"], a);
        let baseline = app.agent.session();
        assert_eq!(baseline.leaf(), Some(work.clone()));
        assert_eq!(baseline.resolution_of(&first), EntryResolution::Pinned);
        assert_eq!(baseline.resolution_of(&second), EntryResolution::Full);
        // No further prompt or manual flush. The transport immediately returns EOF.
        run_rpc_on(app, Arc::new(RecordingTransport::default()))
            .await
            .unwrap();

        let mut fresh = test_app(MockChatClient::new(vec![]), echo_registry());
        let resumed = branch_request(&mut fresh, "resumeSession", json!({"path":path})).await;
        assert!(resumed.get("result").is_some(), "{resumed}");
        let listed = branch_request(&mut fresh, "listBranches", json!({})).await;
        let baseline = fresh.agent.session();
        let end = baseline.leaf().unwrap();
        let marker = baseline.entry(&end).unwrap();
        assert!(matches!(marker.payload, EntryPayload::SessionEnded { .. }));
        assert_eq!(marker.parent_id, Some(work));
        assert_eq!(
            listed["result"]["branches"],
            json!([
                {"cursorId":a, "name":"baseline", "active":true, "leaf":end.to_string()},
                {"cursorId":b, "name":"experiment", "active":false, "leaf":summary.to_string()}
            ])
        );
        assert_eq!(baseline.resolution_of(&first), EntryResolution::Pinned);
        assert_eq!(baseline.resolution_of(&second), EntryResolution::Full);

        let switched = branch_request(&mut fresh, "switchBranch", to_b).await;
        assert_eq!(switched["result"]["cursorId"], b);
        let branch = fresh.agent.session();
        assert_eq!(branch.leaf(), Some(summary.clone()));
        assert_eq!(branch.resolution_of(&first), compacted);
        assert_eq!(branch.resolution_of(&second), EntryResolution::Pinned);
        assert_eq!(branch.entry(&summary).unwrap().payload, payload);
    }

    /// M02: EOF immediately after a switch must preserve the active branch.
    #[tokio::test]
    async fn resume_restores_last_branch_without_another_prompt() {
        let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
        let path = dir.path().join("branches.jsonl");
        let header = json!({
            "type": "Header", "version": rho_core::session::persist::SESSION_FORMAT_VERSION,
            "id": "branch01", "cwd": ".", "created_at_secs": 1, "parent_session": null
        });
        std::fs::write(&path, format!("{header}\n")).unwrap();
        let mut session = Session::open(&path).unwrap();
        session.append_user_message("shared root");
        let a = session.cursor_id().to_string();
        let b = session.fork().unwrap().cursor_id().to_string();
        session.flush().unwrap();
        drop(session);

        let resume =
            json!({"jsonrpc":"2.0","method":"resumeSession","params":{"path":path},"id":1})
                .to_string();
        let list = r#"{"jsonrpc":"2.0","method":"listBranches","id":2}"#;
        for target in [&b, &a] {
            let switch = json!({
                "jsonrpc":"2.0", "method":"switchBranch", "params":{"cursorId":target}, "id":2
            })
            .to_string();
            let events = rpc_run(
                MockChatClient::new(vec![]),
                echo_registry(),
                &[&resume, &switch],
            )
            .await;
            let replies = responses(&events);
            assert!(replies[0].get("error").is_none(), "{replies:?}");
            assert_eq!(replies[1]["result"]["cursorId"], target.as_str());

            let events = rpc_run(
                MockChatClient::new(vec![]),
                echo_registry(),
                &[&resume, list],
            )
            .await;
            let replies = responses(&events);
            assert!(replies[0].get("error").is_none(), "{replies:?}");
            let branches = replies[1]["result"]["branches"].as_array().unwrap();
            assert_eq!(branches.len(), 2);
            let active: Vec<_> = branches
                .iter()
                .filter(|branch| branch["active"] == true)
                .map(|branch| branch["cursorId"].as_str().unwrap())
                .collect();
            assert_eq!(
                active,
                [target.as_str()],
                "wrong branch after EOF and resume"
            );
        }
    }

    /// An unknown cursor id is a JSON-RPC error, not a silent no-op.
    #[tokio::test]
    async fn switch_branch_unknown_id_returns_error() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"switchBranch","params":{"cursorId":"nope"},"id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert!(
            resp.get("error").is_some(),
            "expected an error response, got {resp}"
        );
    }

    /// `switchBranch` with no `cursorId` is an invalid-params error.
    #[tokio::test]
    async fn switch_branch_missing_param_returns_error() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"switchBranch","id":1}"#],
        )
        .await;

        let resp = &responses(&events)[0];
        assert_eq!(resp["error"]["code"], INVALID_PARAMS);
    }

    /// A fork shares the log; it must not create a second file on disk.
    #[tokio::test]
    async fn fork_preserves_single_log_file() {
        let app = test_app(MockChatClient::new(vec![]), echo_registry());
        let before = app.agent.session().entry_count();
        let original_path = app.agent.session().save_path();

        let forked = app.agent.session().fork().unwrap();
        let forked_path = forked.save_path();

        assert_eq!(before, forked.entry_count(), "fork shares the log");
        assert_eq!(
            original_path, forked_path,
            "a fork must not open a second session file"
        );
    }

    // ── nameBranch ─────────────────────────────────────────────────────

    #[tokio::test]
    async fn name_branch_sets_label_visible_in_list() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let recorder = Arc::new(RecordingTransport::default());
        let transport: Arc<dyn Transport> = recorder.clone();

        let cursor_id = app.agent.session().cursor_id().to_string();

        dispatch_request(
            &mut app,
            "nameBranch",
            json!({ "cursorId": cursor_id, "name": "baseline" }),
            &json!(1),
            transport.clone(),
        )
        .await;
        let named = recorder.take_response();
        assert!(named.get("error").is_none(), "nameBranch failed: {named}");
        assert_eq!(named["result"]["name"].as_str(), Some("baseline"));

        dispatch_request(
            &mut app,
            "listBranches",
            json!({}),
            &json!(2),
            transport.clone(),
        )
        .await;
        let listed = recorder.take_response();
        assert_eq!(
            listed["result"]["branches"][0]["name"].as_str(),
            Some("baseline"),
            "the label must show in listBranches"
        );
    }

    #[tokio::test]
    async fn name_branch_empty_clears_label() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let recorder = Arc::new(RecordingTransport::default());
        let transport: Arc<dyn Transport> = recorder.clone();
        let cursor_id = app.agent.session().cursor_id().to_string();

        dispatch_request(
            &mut app,
            "nameBranch",
            json!({ "cursorId": cursor_id, "name": "temp" }),
            &json!(1),
            transport.clone(),
        )
        .await;
        let _ = recorder.take_response();

        dispatch_request(
            &mut app,
            "nameBranch",
            json!({ "cursorId": cursor_id, "name": "  " }),
            &json!(2),
            transport.clone(),
        )
        .await;
        let cleared = recorder.take_response();
        assert!(
            cleared["result"]["name"].is_null(),
            "a blank name must clear the label, got {cleared}"
        );
    }

    #[tokio::test]
    async fn name_branch_unknown_cursor_errors() {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let recorder = Arc::new(RecordingTransport::default());
        let transport: Arc<dyn Transport> = recorder.clone();

        dispatch_request(
            &mut app,
            "nameBranch",
            json!({ "cursorId": "nope", "name": "x" }),
            &json!(1),
            transport,
        )
        .await;
        let resp = recorder.take_response();
        assert!(resp.get("error").is_some(), "expected an error: {resp}");
    }

    #[tokio::test]
    async fn name_branch_missing_cursor_id_is_invalid_params() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"nameBranch","params":{"name":"x"},"id":1}"#],
        )
        .await;
        assert_eq!(responses(&events)[0]["error"]["code"], INVALID_PARAMS);
    }

    // ═══════════════════════════════════════════════════════════════════════
    // 13. importSession
    // ═══════════════════════════════════════════════════════════════════════

    /// A persisted archive from "another project", built with the native
    /// writer: a system root, a user message and a reply.
    fn foreign_archive(home: &std::path::Path) -> String {
        let path = home.join("foreign.jsonl");
        let header = json!({
            "type": "Header", "version": rho_core::session::persist::SESSION_FORMAT_VERSION,
            "id": "feedface", "cwd": "/elsewhere/project-a", "created_at_secs": 1, "parent_session": null
        });
        std::fs::write(
            &path,
            format!(
                "{header}
"
            ),
        )
        .unwrap();
        let mut session = Session::open(&path).unwrap();
        session.append_user_message("from project A");
        session.flush().unwrap();
        drop(session);
        std::fs::read_to_string(&path).unwrap()
    }

    /// An `importSession` request carrying `jsonl`, as a wire line.
    fn import_line(id: u64, jsonl: &str) -> String {
        json!({"jsonrpc": "2.0", "id": id, "method": "importSession", "params": {"jsonl": jsonl}})
            .to_string()
    }

    /// Point `$HOME` at a temp dir so the import lands in a store the test
    /// can inspect, never in the real one. Takes the future to run under it,
    /// because the env var is process-wide and restored only after the
    /// future completes.
    async fn with_temp_home<T>(
        f: impl FnOnce(&std::path::Path) -> std::pin::Pin<Box<dyn std::future::Future<Output = T> + '_>>,
    ) -> T {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_path_buf();
        temp_env::async_with_vars([("HOME", Some(home.clone()))], f(&home)).await
    }

    /// A `test_app` whose session is persisted under `home` for `cwd`, the
    /// way a real run is: `listSessions` for that cwd finds the import.
    fn persisted_app(home: &std::path::Path, cwd: &std::path::Path) -> App {
        let mut app = test_app(MockChatClient::new(vec![]), echo_registry());
        let mut session = Session::new("test-model", Some("sys"), vec![], cwd);
        session.flush().unwrap();
        assert_eq!(
            session
                .save_path()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap(),
            home.join(".rho").join("sessions"),
            "precondition: the session store is under the temp HOME"
        );
        *app.agent.session_mut() = session;
        app
    }

    /// An app whose persisted session has a trunk and a named detour, so
    /// an export has every branch to carry.
    fn branched_app(home: &std::path::Path, cwd: &std::path::Path) -> App {
        let mut app = persisted_app(home, cwd);
        let session = app.agent.session_mut();
        session.append_user_message("question from A");
        let fork_at = session.append_user_message("before the fork");
        let mut forked = session.fork().unwrap();
        forked.branch_to(&fork_at).unwrap();
        forked.append_user_message("on the detour");
        forked
            .name_cursor(&forked.cursor_id().to_string(), "detour")
            .unwrap();
        session.append_user_message("on the trunk");
        app
    }

    #[tokio::test]
    async fn export_session_returns_the_whole_file_over_stdio() {
        with_temp_home(|home| {
            Box::pin(async move {
                let cwd = home.join("project-a");
                std::fs::create_dir_all(&cwd).unwrap();
                let app = branched_app(home, &cwd);
                let path = app.agent.session().save_path().unwrap();
                let header_id = app.agent.session().header().id.to_string();
                let events = rpc_run_app(
                    app,
                    &[r#"{"jsonrpc":"2.0","method":"exportSession","id":1}"#],
                )
                .await;
                let resps = responses(&events);
                assert_eq!(resps[0]["error"], Value::Null, "no error: {}", resps[0]);
                let result = &resps[0]["result"];
                let jsonl = result["jsonl"].as_str().expect("jsonl");
                assert_eq!(result["sessionId"], header_id, "{result}");
                assert_eq!(
                    result["entryCount"], 5,
                    "every Entry, both branches: {}",
                    result["entryCount"]
                );
                // The export is the file as it stood when taken. The run
                // loop's shutdown (`close` on transport EOF) appends a
                // SessionEnded entry and a cursor after it, so the file on
                // disk is the export plus exactly that - never less.
                let on_disk = std::fs::read_to_string(&path).unwrap();
                assert!(
                    on_disk.starts_with(jsonl),
                    "the export is the file as it stood: {}",
                    &on_disk[jsonl.len().min(on_disk.len())..]
                );
                let after: Vec<&str> = on_disk[jsonl.len()..].lines().collect();
                assert!(
                    after
                        .iter()
                        .all(|l| l.contains("SessionEnded") || l.contains("\"Cursor\"")),
                    "only the shutdown's records follow: {after:?}"
                );
                assert!(jsonl.contains("on the trunk"), "{jsonl}");
                assert!(jsonl.contains("on the detour"), "{jsonl}");
                assert!(jsonl.contains("\"detour\""), "{jsonl}");
            })
        })
        .await;
    }

    #[tokio::test]
    async fn an_export_imported_elsewhere_reproduces_the_tree() {
        with_temp_home(|home| {
            Box::pin(async move {
                let cwd_a = home.join("project-a");
                std::fs::create_dir_all(&cwd_a).unwrap();
                let app = branched_app(home, &cwd_a);
                let events = rpc_run_app(
                    app,
                    &[
                        r#"{"jsonrpc":"2.0","method":"exportSession","id":1}"#,
                        r#"{"jsonrpc":"2.0","method":"newSession","id":2}"#,
                    ],
                )
                .await;
                let resps = responses(&events);
                let jsonl = resps[0]["result"]["jsonl"].as_str().unwrap().to_owned();
                let original_id = resps[0]["result"]["sessionId"].as_str().unwrap().to_owned();

                let cwd_b = home.join("project-b");
                std::fs::create_dir_all(&cwd_b).unwrap();
                let events = rpc_run_app(
                    persisted_app(home, &cwd_b),
                    &[
                        &import_line(3, &jsonl),
                        r#"{"jsonrpc":"2.0","method":"listBranches","id":4}"#,
                    ],
                )
                .await;
                let resps = responses(&events);
                assert_eq!(
                    resps[0]["error"],
                    Value::Null,
                    "import of the export: {}",
                    resps[0]
                );
                let copy_id = resps[0]["result"]["sessionId"].as_str().unwrap();
                assert_ne!(copy_id, original_id, "a copy, not the same session");
                let copy_path = resps[0]["result"]["path"].as_str().unwrap();
                let copy = Session::open(std::path::Path::new(copy_path)).unwrap();
                let names: Vec<String> = copy
                    .cursors()
                    .into_iter()
                    .map(|c| c.name.unwrap_or_default())
                    .collect();
                assert!(
                    names.iter().any(|n| n == "detour"),
                    "the branch and its name survive the round trip: {names:?}"
                );
                let text = std::fs::read_to_string(copy_path).unwrap();
                assert!(text.contains("on the detour"), "{text}");
                assert!(text.contains("on the trunk"), "{text}");
            })
        })
        .await;
    }

    #[tokio::test]
    async fn export_session_refuses_an_ephemeral_session() {
        let app = test_app(MockChatClient::new(vec![]), echo_registry());
        assert!(
            app.agent.session().save_path().is_none(),
            "precondition: test_app is ephemeral"
        );
        let events = rpc_run_app(
            app,
            &[r#"{"jsonrpc":"2.0","method":"exportSession","id":1}"#],
        )
        .await;
        let resps = responses(&events);
        assert_ne!(resps[0]["error"], Value::Null, "refused: {}", resps[0]);
        let message = resps[0]["error"]["message"].as_str().unwrap();
        assert!(message.contains("ephemeral"), "{message}");
        assert!(
            !message.contains("sys"),
            "no session content in the error: {message}"
        );
    }

    #[tokio::test]
    async fn get_state_advertises_session_export() {
        with_temp_home(|home| {
            Box::pin(async move {
                let cwd = home.join("project-a");
                std::fs::create_dir_all(&cwd).unwrap();
                let events = rpc_run_app(
                    persisted_app(home, &cwd),
                    &[r#"{"jsonrpc":"2.0","method":"getState","id":1}"#],
                )
                .await;
                let resps = responses(&events);
                assert_eq!(
                    resps[0]["result"]["features"]["sessionExport"], true,
                    "{}",
                    resps[0]
                );
                assert_eq!(
                    resps[0]["result"]["limits"]["maxExportBytes"],
                    rho_core::session::transfer::MAX_EXPORT_BYTES as u64,
                    "{}",
                    resps[0]
                );
                assert!(
                    !resps[0]["result"]["sessionId"]
                        .as_str()
                        .unwrap_or_default()
                        .is_empty(),
                    "the active session's id, for the export's file name: {}",
                    resps[0]["result"]["sessionId"]
                );
            })
        })
        .await;
    }

    #[tokio::test]
    async fn import_session_publishes_a_copy_the_session_list_can_see() {
        with_temp_home(|home| {
            Box::pin(async move {
                let cwd = home.join("project-b");
                std::fs::create_dir_all(&cwd).unwrap();
                let archive = foreign_archive(home);
                let events = rpc_run_app(
                    persisted_app(home, &cwd),
                    &[
                        &import_line(1, &archive),
                        r#"{"jsonrpc":"2.0","method":"listSessions","id":2}"#,
                    ],
                )
                .await;
                let resps = responses(&events);
                let result = &resps[0]["result"];
                assert_eq!(resps[0]["error"], Value::Null, "no error: {}", resps[0]);
                let id = result["sessionId"].as_str().unwrap();
                assert_ne!(id, "feedface", "a copy gets its own id");
                let path = result["path"].as_str().unwrap();
                assert!(
                    std::path::Path::new(path).is_file(),
                    "published before success returns"
                );
                assert_eq!(
                    result["entryCount"], 1,
                    "the one user message the archive carries"
                );
                let listed: Vec<&str> = resps[1]["result"]["sessions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s["path"].as_str().unwrap())
                    .collect();
                assert!(
                    listed.contains(&path),
                    "the import is in listSessions for the current project: {listed:?}"
                );
                let reopened = Session::open(std::path::Path::new(path)).unwrap();
                assert_eq!(reopened.header().cwd, cwd, "bound to the importing project");
                assert_eq!(
                    std::fs::read_to_string(home.join("foreign.jsonl")).unwrap(),
                    archive,
                    "the source is untouched"
                );
            })
        })
        .await;
    }

    #[tokio::test]
    async fn import_session_leaves_the_active_session_alone() {
        with_temp_home(|home| {
            Box::pin(async move {
                let cwd = home.join("project-b");
                std::fs::create_dir_all(&cwd).unwrap();
                let archive = foreign_archive(home);
                let events = rpc_run_app(
                    persisted_app(home, &cwd),
                    &[
                        &import_line(1, &archive),
                        r#"{"jsonrpc":"2.0","method":"getHistory","id":2}"#,
                    ],
                )
                .await;
                let resps = responses(&events);
                assert!(resps[0]["result"].is_object(), "{}", resps[0]);
                let history = resps[1]["result"]["entries"].as_array().unwrap();
                assert!(
                    !history.iter().any(|m| m["content"]
                        .as_str()
                        .unwrap_or("")
                        .contains("from project A")),
                    "importing does not resume: the imported history is not the active conversation"
                );
            })
        })
        .await;
    }

    #[tokio::test]
    async fn import_session_rejects_a_corrupt_archive_by_record() {
        with_temp_home(|home| {
            Box::pin(async move {
                let cwd = home.join("project-b");
                std::fs::create_dir_all(&cwd).unwrap();
                let archive = foreign_archive(home);
                let torn = format!("{archive}{{\"type\":\"Cursor\",\"id\":\"x\",\"leaf\"");
                let events =
                    rpc_run_app(persisted_app(home, &cwd), &[&import_line(1, &torn)]).await;
                let resp = &responses(&events)[0];
                assert_eq!(resp["error"]["code"], INVALID_PARAMS);
                let message = resp["error"]["message"].as_str().unwrap();
                assert!(message.contains("record"), "names the record: {message}");
                assert!(
                    !message.contains("project A"),
                    "never echoes archive content: {message}"
                );
                let store = home
                    .join(".rho")
                    .join("sessions")
                    .join(rho_core::session::persist::project_hash(&cwd));
                let published = std::fs::read_dir(&store).unwrap().count();
                assert_eq!(published, 1, "only the test's own session is in the store");
            })
        })
        .await;
    }

    #[tokio::test]
    async fn import_session_requires_a_jsonl_param() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[r#"{"jsonrpc":"2.0","method":"importSession","id":1}"#],
        )
        .await;
        assert_eq!(responses(&events)[0]["error"]["code"], INVALID_PARAMS);
    }

    #[tokio::test]
    async fn get_state_advertises_session_import_and_its_limit() {
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                r#"{"jsonrpc":"2.0","method":"getState","id":1}"#,
                r#"{"jsonrpc":"2.0","method":"ready","id":2}"#,
            ],
        )
        .await;
        let state = &responses(&events)[0]["result"];
        assert_eq!(
            state["features"]["sessionTransfer"], true,
            "a frontend discovers the method before offering it"
        );
        assert_eq!(
            state["limits"]["maxImportBytes"],
            rho_core::session::transfer::MAX_IMPORT_BYTES
        );
    }

    #[tokio::test]
    async fn an_archive_past_the_limit_is_refused_by_name_and_the_stream_continues() {
        // Twice the archive limit is under the transport's frame bound, so
        // it reaches the handler, which names the limit it broke.
        let big = "x".repeat(rho_core::session::transfer::MAX_IMPORT_BYTES * 2);
        let oversized = json!({
            "jsonrpc": "2.0", "id": 1, "method": "importSession", "params": {"jsonl": big}
        })
        .to_string();
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                &oversized,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
            ],
        )
        .await;
        let resps = responses(&events);
        assert_eq!(resps[0]["error"]["code"], INVALID_PARAMS);
        let message = resps[0]["error"]["message"].as_str().unwrap();
        assert!(message.contains("16777216"), "names the limit: {message}");
        assert_eq!(
            resps[1]["result"]["model"], "test-model",
            "and the next request is served"
        );
    }

    #[tokio::test]
    async fn a_frame_past_the_transport_bound_is_refused_and_the_stream_stays_in_sync() {
        // Past the transport's own bound the frame is never buffered whole:
        // the reader refuses it, answers with a parse error, and the NEXT
        // request on the same stream is served.
        // The bound is a u64 for `take`; on every target this runs on it
        // fits a usize, and the cast is the point of the test.
        #[allow(clippy::cast_possible_truncation)]
        let big = "x".repeat(rho_protocol::MAX_FRAME_BYTES as usize + 16);
        let oversized = json!({
            "jsonrpc": "2.0", "id": 1, "method": "importSession", "params": {"jsonl": big}
        })
        .to_string();
        let events = rpc_run(
            MockChatClient::new(vec![]),
            echo_registry(),
            &[
                &oversized,
                r#"{"jsonrpc":"2.0","method":"getState","id":2}"#,
            ],
        )
        .await;
        let resps = responses(&events);
        assert_eq!(
            resps[0]["error"]["code"], PARSE_ERROR,
            "the oversized frame is refused: {}",
            resps[0]
        );
        assert_eq!(
            resps[1]["result"]["model"], "test-model",
            "and the next request is served"
        );
    }
}
