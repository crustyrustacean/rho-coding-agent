# Can shared knowledge replace a manual handover?

[Open questions](questions.md) · Study design, not an implemented integration

A fresh session in a related repository could not discover the previous conversation through the project session list. Manually transferring two Markdown notes let the investigation continue. That observation suggests a baseline; it does not show that the full transcript was needed.

**Question:** When an engineer changes computers and repositories, can a fresh agent recover the relevant decision, rationale and unresolved question without the engineer repeating them?

## First comparison

Prepare a reviewed case with a decision, its rationale, one unresolved question and an unrelated distractor. Keep the answer key out of the prompt. Use equivalent source material in both conditions:

- **A — manual handover:** the engineer supplies a short Markdown note.
- **B — selective recall:** the agent can search a shared, human-editable knowledge base and read individual records by ID. No transcript or automatic writes.

Use fresh sessions with the same target revision, task, model, tools other than retrieval, and token ceiling. Ask the agent to explain what was decided, what remains open and where the evidence came from. Ask the engineer whether they can inspect that evidence and choose a next step.

## What would count as success?

Recover all three items with traceable sources, without presenting proposals as decisions or disclosing unrelated material. Compare unsupported claims, time to a usable answer, token consumption and human corrections. Count the human effort of preparing the handover and maintaining the shared records separately.

Repeat B with the service offline. The agent should report that it could not check, not that no decision exists. Local work should remain possible. A successful search returning no matches is a separate case.

If the manual note works better, check whether the relevant record was missing, missed by search, omitted from context or misinterpreted. Each failure calls for a different experiment.
