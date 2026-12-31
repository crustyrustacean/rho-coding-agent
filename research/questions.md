# Open questions

[Notebook and publication guidelines](README.md)

## Observations and open comparisons

- [MCP-06–07: Live search and targeted retrieval](mcp-search.md) — Search located a paper and a separate fetch recovered evidence beyond the abstract. Full-document retrieval remains untested.

- [ENV-01–03: Environmental awareness](rho-research.md) — Can the model distinguish what the manual says from what is true of this session? Operator trials and offline checks recorded. Does live status improve answers beyond corrected documentation alone?
- [Pi 1.12.0 reference report](pi-research.md) — What does Pi supply at startup, and what can the model discover later? Descriptive reference, not a parity benchmark.

## Model handling — proposed studies

- [MH-01: Round-trip a model selection](model-handling.md) — If we switch A → B → A, do we get our original output and reasoning settings back?
- [MH-02–04: Follow-up questions](model-handling.md#later-questions-not-part-of-mh-01) — Provider ambiguity, session continuity, failed switches and a comparison with Pi.

## Designed, not yet evaluated

- [Iteration awareness](iteration-awareness.md) — Does advance notice of an inference limit improve verified completion, or encourage the agent to stop checking its work?
- [Distributed memory](distributed-memory.md) — Can a fresh session on another machine recover a decision and an open question as well as it can from a manual handover?
- [ENV-04: Resuming work](resuming-work.md) — Can the agent recover a constraint missing from a message preview without asking the engineer to repeat it?
- [ENV-05: Capability discovery](capability-discovery.md) — Does the agent learn when tools become available, change or disappear?

- [ENV-06: Explicit workspace authority](workspace-authority.md) — Can one writable project and selected read-only siblings reduce manual handovers without exposing unrelated projects?

## Parked

- [RB-MCP-01: A second MCP service](brain-pilot.md) — The counts-only server passed reported offline SDK tests. Live interoperability with the unchanged rho executable and cross-machine recall remain untested.

- **Tool choice.** At equal permissions, do specialised tools reduce unnecessary work compared with a smaller set of general tools? Measure verified completion and wrong-tool calls, not tool count alone.

- **Adaptive resolution.** When a topic returns, can selective retrieval recover its original constraints more reliably than a sliding window at the same token budget? Check branch isolation and tool-call pairing separately from task success.
- **Model capability.** Can a repetition warning distinguish a stalled loop from a useful recheck? Start with two offline traces that revisit an unchanged file for different reasons.