# Can shared knowledge replace a manual handover?

[Open questions](questions.md) · Study design, not an implemented integration

A fresh session in a related repository could not discover the previous conversation through the project session list. Manually transferring two Markdown notes let the investigation continue. That observation suggests a baseline; it does not show that the full transcript was needed.

**Question:** When an engineer changes computers and repositories, can a fresh agent recover the relevant decision, rationale and unresolved question without the engineer repeating them?

## What the service reviews established

The `rho-brain` 0.7.0 assessment (`a3d406f`) described a human-editable Markdown store with UUIDs, soft deletion, tags, metadata, SQLite and ranked FTS5 excerpts. Keep records inspectable without an agent. Project-local session history is evidence of a conversation, not automatically an authoritative shared record.

The 0.8.0 review (`7e18fcc`) confirmed that the dependency refresh did not deliver the proposed durability milestone. It also found that search applied pagination before any-of tag filtering and that listing used page length as a total without stable ordering. An empty page therefore cannot establish that no matching decision exists. The [counts-only MCP pilot](brain-pilot.md) deliberately avoided these issues. It is parked; the recall comparison below has not run.

## Readiness checks, not release commitments

1. **Durability.** Upgrade a populated database using versioned migrations. Exercise concurrent appends and get-or-create, duplicate metadata keys and interrupted writes. Documents, relationships and FTS updates must commit together. Rebuild the index, restart, restore a backup separately and compare stored and searchable state.
2. **Retrieval.** Put an eligible result behind 20 higher-ranked distractors and require it on the first filtered page of 20. Verify stable tie-breaking, accurate totals and lookups for `rho-brain`, `Cargo.toml`, `get_or_create`, `std::collections::HashMap` and `E0502`. Prefer ranked excerpts and IDs before bounded reads of full documents.
3. **Meaning and history.** Distinguish confirmed decisions, inferred preferences, facts, procedures and temporary notes. Track source, scope, author, confirmation and supersession. Correct an inference, replace a decision and restore a revision. Default recall should prefer current guidance while history explains why it changed.
4. **Integration.** The service owns persistence; the agent owns context limits and capture decisions. Define related projects explicitly. A short handover records objective, completed work, evidence, decisions, open questions and next action. Exclude secrets and routine transcripts. Do not automatically capture or brief until selection and consent have been tested.
5. **Independent recovery.** Round-trip a versioned export on a clean installation, including relationships and history. Verify human correction, retention, deletion and backup policies without an agent. Defer embeddings, new storage engines and autonomous summarisation until measured failures justify them.

## First comparison

Prepare a reviewed case with a decision, its rationale, one unresolved question and an unrelated distractor. Keep the answer key out of the prompt. Use equivalent source material in both conditions:

- **A — manual handover:** the engineer supplies a short Markdown note.
- **B — selective recall:** the agent can search a shared, human-editable knowledge base and read individual records by ID. No transcript or automatic writes.

Use fresh sessions with the same target revision, task, model, tools other than retrieval, and token ceiling. Ask the agent to explain what was decided, what remains open and where the evidence came from. Ask the engineer whether they can inspect that evidence and choose a next step.

## What would count as success?

Recover all three items with traceable sources, without presenting proposals as decisions or disclosing unrelated material. Compare unsupported claims, time to a usable answer, token consumption and human corrections. Count the human effort of preparing the handover and maintaining the shared records separately.

Repeat B with the service offline. The agent should report that it could not check, not that no decision exists. Local work should remain possible. A successful search returning no matches is a separate case.

If the manual note works better, check whether the relevant record was missing, missed by search, omitted from context or misinterpreted. Each failure calls for a different experiment.
