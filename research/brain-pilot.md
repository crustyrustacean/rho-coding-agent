# RB-MCP-01: Can a second service work with the existing rho client?

[Question index](questions.md) · [Shared memory design](distributed-memory.md) · [Parallel trials](mcp-search.md)

**Parked after offline verification.** The `rho-brain` team reported that an SDK client could discover and invoke a counts-only tool. The unchanged rho executable has **not** been tested against this service. No deployment or cross-machine recall result is claimed.

## Why start with counts?

Parallel established that rho could use an existing public service. A second, independently developed server tests whether that integration depends on provider-specific behaviour. Counts give us a known answer and an existing REST comparison without disclosing note contents. Search ranking would introduce another source of error.

The manual handover asked a fresh session to assess the checkout before changing code. The receiving session returned an assessment; the client-side review requested a stateless trial, explicit macro support and inspection of the empty argument schema. The next handover authorised only an offline implementation. This is evidence that a short written contract supported coordination, not a comparison with automated recall. The operator also observed GLM-5.4 selecting public retrieval tools without an explicit request to use them. MCP was discussed in the handover, so this was not a blind [capability discovery study](capability-discovery.md).

## What was built

- **Client reference:** `rho-coding-agent` at `bfad62d` (notebook commit `5a2bc8e`). The [client discovery code](../rho-mcp/src/discovery.rs) expects an object schema and a single tool-list page. The [adapter](../rho-mcp/src/adapter.rs) reads text blocks. The server advertises `stats`; rho supplies the local `mcp_brain__stats` alias.
- **Server reference:** reviewed working-tree patch against `rho-brain` 0.8.0 `7e18fcc`, not a committed server revision. Topcoat 0.12.1 mounts the SDK service at `/mcp` through `TowerRoute` on the existing listener. `/rb/endpoints` remains ordinary REST discovery. The opt-in route shares `compute_stats` with `GET /rb/stats`; no second listener, loopback request to itself or database migration.
- **SDK:** `rmcp` 3.17.1, defaults off, `server`, `macros`, `transport-streamable-http-server`. Client transport features are test dependencies. The server uses `NeverSessionManager`, legacy session mode off and JSON replies. No application session state is required for these reads.
- **Contract:** an empty `StatsArgs` struct rejects unknown fields. A unit argument would describe null rather than an object. One text block contains serialized JSON; structured output alone would not meet the client contract.

## Reproduction and evidence

Use a disposable SQLite database and an ephemeral loopback listener. Seed three documents, two with distinct tags, then soft-delete one tagged document. Check REST against the expected object **before** comparing two calls to `stats` with `{}` from the same initialized client. Comparing the interfaces alone would miss a shared calculation error.

```json
{"document_count":3,"unique_tags":2,"active_documents":2,"deleted_documents":1}
```

The server report recorded 56 baseline tests and 62 passing after the change, with clean formatting, Clippy and server build. Review of the patch confirmed the following six test cases; they were not rerun in this repository.

| Case | Reported outcome |
| --- | --- |
| Disabled route | GET and POST return 404; REST still works. |
| Descriptor | One object argument schema, no accepted fields, under 16 KiB. |
| Browser origin | Cross-origin POST refused; ordinary SDK initialization succeeds. |
| Host policy | Unlisted host refused; configured test host accepted. |
| Initialize lifecycle | Only `stats` listed, no cursor, two replies equal REST. Seven unadvertised names and an unexpected argument rejected. Snapshots of documents, tags, associations, metadata and FTS rows identical before and after shutdown. |
| Discover lifecycle | SDK `server/discover` negotiated `2026-07-28`; listed and called `stats`. |

Unknown tools produced a protocol error; invalid arguments produced a tool result with `isError: true`. The database failure path was inspected, not exercised. Counts still load whole collections. Test time, provider settings and cost for a live rho trial are unavailable because it has not run.

## Conditions for resuming

First identify a reviewed server revision. Keep `MCP_ENABLED` off by default. For a separately approved synthetic deployment, verify TLS, network access, the exact host accepted by `MCP_ALLOWED_HOSTS` and the existing origin checks. They do not add application authentication. A private connection does not prevent results reaching a hosted inference provider or session history. Never use a public retrieval service to read private URLs.

With the same rho executable and existing Parallel configuration, allowlist only `stats` on the second service. After restart, check both providers are listed. Deny one call and verify zero `tools/call` requests on the server, distinguishing startup discovery traffic. Approve one and compare with the seeded answer and REST. Repeat with the second service offline. A required client modification, disappearance of Parallel or a false zero count would contradict the intended result.

Only then consider known-ID retrieval, stable document listing, filtered search and the [manual versus selective recall comparison](distributed-memory.md). Writes require a separate decision. No pilot result establishes that stored knowledge is durable or that an agent can find the right decision.
