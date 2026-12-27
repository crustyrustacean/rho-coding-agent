# Open questions

[Notebook and publication guidelines](README.md)

## Designed, not yet evaluated

- [Iteration awareness](iteration-awareness.md) — Does advance notice of an inference limit improve verified completion, or encourage the agent to stop checking its work?
- [Distributed memory](distributed-memory.md) — Can a fresh session on another machine recover a decision and an open question as well as it can from a manual handover?

## Parked

- **Adaptive resolution.** When a topic returns, can selective retrieval recover its original constraints more reliably than a sliding window at the same token budget? Check branch isolation and tool-call pairing separately from task success.
- **Model capability.** Can a repetition warning distinguish a stalled loop from a useful recheck? Start with two offline traces that revisit an unchanged file for different reasons.
