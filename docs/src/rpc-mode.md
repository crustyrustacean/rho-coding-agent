# RPC Mode

`rho` runs as a headless agent communicating via **JSON-RPC 2.0** over stdin/stdout. All requests must include `"jsonrpc": "2.0"`, a `method` field, optional `params`, and a numeric or string `id` for response correlation. Streaming events are delivered as JSON-RPC notifications (no `id` field).

Diagnostic output (warnings, budget info, session status) is written to **stderr**, keeping **stdout** exclusively for the protocol.

> **Machine-readable schema.** An [`OpenRPC 1.3.1` schema](../rpc-schema/openrpc.json) documents every method, its params, and result types. Use it with any `OpenRPC`-compatible code generator to produce type-safe client stubs in your language of choice.

## Usage

```sh
echo '{"jsonrpc":"2.0","method":"prompt","params":{"message":"fix the bug"},"id":1}' | \
  rho --model my-model
```

Or with an external provider:

```sh
echo '{"jsonrpc":"2.0","method":"prompt","params":{"message":"explain this function"},"id":1}' | \
  rho --endpoint https://openrouter.ai/api/v1/chat/completions \
    --api-key-env OPENROUTER_API_KEY \
    --model deepseek/deepseek-v4-flash \
    --accept-external-provider
```

## Protocol

### Methods (stdin → rho)

| Method | Params | Description |
|---|---|---|
| `prompt` | `{message: string, steer?: boolean}` | Send a user message to the agent (or a mid-turn steering nudge when `steer` is true) |
| `abort` | — | Cancel the current operation |
| `clear` | — | Clear conversation history |
| `getState` | — | Return model, provider, and cwd |
| `getMessages` | — | Return fitted model context, including the system prompt |
| `getHistory` | — | Return original conversation messages on the active branch |
| `setModel` | `{model: string}` | Switch model (`id` or `provider:id`) |
| `listModels` | — | List available models from providers |
| `listProviders` | — | List configured providers with reachability |
| `getSessionStats` | — | Return token budget / usage info |
| `listSessions` | — | List previous sessions for project |
| `compact` | — | Trigger context compaction |
| `resumeSession` | `{path: string}` | Resume a previous session from JSONL |
| `importSession` | `{jsonl: string}` | Import a session archive as a NEW local copy for this project; returns `{sessionId, entryCount, path}`. Only on a rho that reports `features.sessionTransfer` in `getState` |
| `exportSession` | — | Export the active session as its native JSONL, every branch; returns `{sessionId, jsonl, entryCount}`. Idle only; refused for an ephemeral session, a torn file or one past `limits.maxExportBytes`. Only on a rho that reports `features.sessionExport` in `getState` |
| `newSession` | — | Start a fresh session (preserves model, provider, tools) |
| `listTools` | — | List registered tools with schemas and risk levels |
| `fork` | — | Fork the session: create a new branch cursor (the previously active cursor stays active) |
| `listBranches` | — | List every cursor in the session, flagging the active one (reads the durable roster) |
| `switchBranch` | `{cursorId: string}` | For file-backed sessions, save the selection before reporting success — subsequent `prompt`s run on it |
| `nameBranch` | `{cursorId: string, name: string}` | Label a branch; empty/whitespace `name` clears the label |
| `approvalResponse` | `{approved: boolean, message?: string}` | Respond to an `approval/request`; when `approved` is false and `message` is set, the agent treats it as a redirect |

### Restoring a transcript

Use `getHistory` after a successful resume or branch switch. The result contains
`cursorId` and `entries` in chronological order from the root through that cursor's
current position. A system-only session returns an empty array. System prompts,
bookkeeping, and synthetic summaries are not conversation entries.

Each entry has `entryId`, `role` (`user`, `assistant`, or `tool`), `content` and
`resolution` (`full`, `pinned`, `compacted`, `attached`, `outlined`, or `summarized`).
Resolution describes this branch's view; it does not replace the stored text.
Assistant entries include `toolCalls` with `id`, `name` and JSON-encoded `arguments`.
Match tool results by `toolCallId`; a result does not establish execution status.
Tool output retains any redaction or truncation applied when recorded.

Engine recovery instructions retain `role: "user"` (their model-facing role)
with `origin: "agentRecovery"`. Display them as agent recovery events, not
operator instructions. Only `rho.recovery.v1` custom messages are included.
Ordinary messages and older records omit `origin`; do not infer it from text.

Use `getMessages` instead to inspect model context. It applies resolutions and the
context budget, so it can omit or shorten messages present in `getHistory`.

### Notifications (rho → stdout, no `id`)

| Method | Params | Description |
|---|---|---|
| `ready` | — | Emitted once on startup |
| `agent/start` | — | Agent began processing a prompt |
| `agent/end` | `{reply, iterations, usage, toolCalls, durationMs, finishReason}` | Agent finished with full result |
| `agent/error` | `{error: string}` | Agent loop encountered an error |
| `state/change` | `{state: string}` | Loop state transition (`thinking`, `executing_tool`, `awaiting_approval`, `idle`) |
| `message/delta` | `{delta: string}` | Streaming text chunk |
| `reasoning/delta` | `{delta: string}` | Streaming reasoning chunk |
| `tool/call` | `{name, arguments}` | Model requested a tool call |
| `tool/result` | `{name, is_error, output}` | Tool finished executing |
| `tool/denied` | `{name}` | Tool call denied by approval gate |
| `approval/request` | `{tool, arguments, risk}` | Approval required — send `approvalResponse` |
| `usage` | `{iteration, usage, context}` | Per-iteration token/cost delta and live context snapshot |

### Error codes

| Code | Meaning |
|---|---|
| `-32700` | Parse error |
| `-32600` | Invalid request |
| `-32601` | Method not found |
| `-32602` | Invalid params |
| `-32603` | Internal error |

## Approval flow

When rho emits an `approval/request` notification, it blocks until it reads an `approvalResponse` method from stdin:

```json
{"jsonrpc": "2.0", "method": "approvalResponse", "params": {"approved": true}, "id": 2}
```

Sending `approved: false` denies the tool call and lets the agent continue.

When `approved: false` and `message` is provided, the agent treats it as a **redirect**: the user's alternative instructions are injected as a new conversation turn and the model returns to thinking to re-plan. No `tool/denied` notification is emitted for a redirect — the tool batch is abandoned and the model gets another turn.


Example interaction with a destructive tool:

```json
→ {"jsonrpc":"2.0","method":"prompt","params":{"message":"delete the temp files"},"id":1}
← {"jsonrpc":"2.0","method":"agent/start"}
← {"jsonrpc":"2.0","method":"state/change","params":{"state":"thinking"}}
← {"jsonrpc":"2.0","method":"tool/call","params":{"name":"run_command","arguments":"{\"command\":\"Remove-Item temp/*\"}"}}
← {"jsonrpc":"2.0","method":"approval/request","params":{"tool":"run_command","arguments":"{\"command\":\"Remove-Item temp/*\"}","risk":"destructive"}}
→ {"jsonrpc":"2.0","method":"approvalResponse","params":{"approved":true},"id":2}
← {"jsonrpc":"2.0","method":"tool/result","params":{"name":"run_command","is_error":false,"output":""}}
← {"jsonrpc":"2.0","method":"state/change","params":{"state":"idle"}}
← {"jsonrpc":"2.0","method":"agent/end","params":{"reply":"Done — the temp files have been removed.","iterations":1,"usage":{"inputTokens":420,"outputTokens":28,"totalTokens":448,"totalCost":0.0,"requestCount":1},"toolCalls":[{"name":"run_command","arguments":"{\"command\":\"Remove-Item temp/*\"}","outcome":{"kind":"success"},"durationMs":45}],"durationMs":1200,"finishReason":"stop"}}
← {"jsonrpc":"2.0","result":{"reply":"Done..."},"id":1}
```

## Headless startup policy

In RPC mode there is no interactive terminal, so the startup phases that normally prompt the user use safe defaults instead:

| Phase | Headless behavior |
|---|---|
| Provider consent | Requires `--accept-external-provider` flag (returns an error if missing) |
| Context file trust | Already-trusted files load silently; new or changed files are auto-denied |
| Model picker | Resolves from config (`agent.model`, `agent.provider`, provider `default_model`) or CLI `--model`. Falls back to built-in default. No network calls at startup |

## Session management

RPC mode supports the same session options:

- `--ephemeral` — in-memory session, no disk I/O (recommended for scripts)
- `--continue` / `-c` — resume the most recent session
- `--session <path>` — resume a specific session file

`getSessionStats.apiUsage` counts recorded requests once across all branches, not just the active context. `totalCost` is the known USD subtotal (provider charges or estimates at request time). `historyIncomplete` warns of missing history, including sessions started before format v3. `unpricedRequests` counts recorded requests without a price; free requests do not increment it. A new session starts from zero. Older clients may not display these indicators.

New session files use JSONL v3. Resuming a v1/v2 file preserves its original header and appends `Usage` records as requests complete. Older builds may not read files containing those records; back up sessions before downgrading.

Use `getSessionStats` to monitor context usage and `compact` to free space when the context fills up.

### Importing a session

`importSession` takes a whole JSONL archive as one string and publishes it as a
new session in this project's store: a fresh session id and file name, the
current working directory, no link back to the archive's origin. The records,
their order, the branch tree, cursors, resolutions and usage history are kept
as they were; nothing in them is re-executed, and no provider is called. The
original archive is not modified. Importing the same archive twice makes two
independent copies.

The archive is validated whole before anything is written: UTF-8 JSONL, one
header of a supported format version, unique entry ids, a tree whose links
resolve and whose order is the native one, cursors and resolutions that point
at real entries. Unlike loading a local session after a crash, import does not
recover from a damaged record - a bad archive is refused naming the record
(`invalid session archive: record N ...`) and nothing is published. Records
the current build cannot represent, and a pending tool call at the end, are
refused the same way. Importing is refused while a turn is running.

`getState` advertises the feature (`features.sessionTransfer`) and the largest
archive it takes (`limits.maxImportBytes`, 16 MiB); an archive past it is
refused without being read whole. The path returned is the one `listSessions`
reports, so a client can select the copy by it.

### Exporting a session

`exportSession` takes no params: the active session is the one to export, and
the client owns where the text goes (the common Save dialog, in rho-win32).
The result's `jsonl` is the session's file whole - every record in the order
written, trunk and every detour, resolutions, cursors and usage - not the
active context, and nothing regenerated, so an `importSession` of it
reproduces the tree. The session itself is not modified beyond a flush it
needed anyway.

A turn queued ahead of an export runs first (the RPC worker is serial), so
the session is idle by the time the export reads it. Refused, without
content: an ephemeral session (`--ephemeral`; no file), a file past
`limits.maxExportBytes` (16 MiB, the same figure as import), and a torn file
- a last record cut mid-write names the record and is never exported as if
whole. `getState` advertises `features.sessionExport`.

## Branch management

A session file hosts a **roster of cursors** — one per branch. `fork` creates a new cursor at the current leaf; the previously active cursor remains active, so forking creates a branch but does not switch to it. Cursors persist as `Cursor` lines in the session JSONL, so `listBranches` reports branches from previous runs too, in creation order.

| Method | Params | Result |
|---|---|---|
| `fork` | — | `{cursorId}` — id of the newly created cursor |
| `listBranches` | — | `{branches: [{cursorId, leaf, name?, active}]}` — `active` marks the cursor a subsequent `prompt` runs on |
| `switchBranch` | `{cursorId}` | `{cursorId}` — the cursor that is now active |
| `nameBranch` | `{cursorId, name}` | `{cursorId, name}` — the label now on the cursor (`null` when cleared) |

```json
→ {"jsonrpc":"2.0","method":"fork","id":10}
← {"jsonrpc":"2.0","result":{"cursorId":"c4f0a21b"},"id":10}
→ {"jsonrpc":"2.0","method":"nameBranch","params":{"cursorId":"c4f0a21b","name":"experimental"},"id":11}
← {"jsonrpc":"2.0","result":{"cursorId":"c4f0a21b","name":"experimental"},"id":11}
→ {"jsonrpc":"2.0","method":"switchBranch","params":{"cursorId":"c4f0a21b"},"id":12}
← {"jsonrpc":"2.0","result":{"cursorId":"c4f0a21b"},"id":12}
```

## Mid-turn steering

A `prompt` with `steer: true` is a **steering nudge** — it is queued and injected at the next tool-batch seam (between the last tool execution and the next LLM call), rather than starting a new turn. This lets the user provide course corrections while the agent is mid-turn without interrupting the active execution.

```json
→ {"jsonrpc":"2.0","method":"prompt","params":{"message":"also check the tests","steer":true},"id":3}
← {"jsonrpc":"2.0","result":{},"id":3}
```

The steering message is drained at the tool-batch seam and appended as a user message before the next LLM call, so the model re-plans with the user's mid-turn input. If no tool batch is in flight, the message is still queued and will be drained at the next seam.

Steering is backed by a concurrent reader architecture: a spawned reader task owns the transport and demuxes every inbound message. Time-sensitive messages (steering prompts, `approvalResponse`, `abort`) are routed inline so they arrive even while a turn is running on the main task. Ordinary prompts and all other methods are queued for serial processing.

## Testing

The RPC dispatch loop uses a concurrent reader architecture decoupled from I/O via the `Transport` trait (`rho-protocol/src/transport.rs`). `StdioTransport` (newline-delimited JSON over stdin/stdout) is the default; in-process integration tests use `ChannelTransport` (mpsc-backed, controls when each message becomes readable) and `SyncTool` (a tool that blocks until released) to inject messages deterministically mid-turn. Tests use `TestProvider` (from `rho-test-helpers`) to wrap a `MockChatClient` as a `Provider` and construct `App` directly, bypassing CLI startup. See [Testing](./development/testing.md) for details.

Run `cargo xtask schema` to update the version in the `OpenRPC` schema after a release.

### Example test session

```text
stdin:  {"jsonrpc":"2.0","method":"prompt","params":{"message":"say hello"},"id":1}
stdout: {"jsonrpc":"2.0","method":"ready"}
stdout: {"jsonrpc":"2.0","method":"agent/start"}
stdout: {"jsonrpc":"2.0","method":"state/change","params":{"state":"thinking"}}
stdout: {"jsonrpc":"2.0","method":"message/delta","params":{"delta":"hello"}}
stdout: {"jsonrpc":"2.0","method":"state/change","params":{"state":"idle"}}
stdout: {"jsonrpc":"2.0","method":"agent/end","params":{"reply":"hello","iterations":1,"usage":{"inputTokens":32,"outputTokens":5,"totalTokens":37,"totalCost":0.0,"requestCount":1},"toolCalls":[],"durationMs":800,"finishReason":"stop"}}
stdout: {"jsonrpc":"2.0","result":{"reply":"hello"},"id":1}
```

## Wire-format types

All wire-format structs live in the `rho-protocol` crate (`rho-protocol/src/types.rs`), alongside the `Transport` trait and the OpenRPC schema derivation; `rho` converts between them and `rho-core`'s domain types in `rho/src/wire_conversions.rs`. Every method param, result, and notification has a typed Rust struct with `Serialize` and (where applicable) `Deserialize`, so the dispatch layer catches malformed requests early and produces well-formed responses. The mdBook source for this page (`docs/src/rpc-mode.md`) duplicates the information in prose form; the single source of truth is the `OpenRPC` schema.