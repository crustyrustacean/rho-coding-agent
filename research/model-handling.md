# Model handling: does the route to a model matter?

[Question index](questions.md) · Study design, not a confirmed defect or a refactoring plan

An engineer selects model A, tries B for one task and returns to A. What should they have to reset? Can they tell which settings they chose, which came from the catalog and which the harness carried forward?

[Environmental awareness](rho-research.md) asked whether the agent could report the active window. Here we ask whether rho chose the intended settings in the first place. Two displays can agree on the same unintended value.

## MH-01 — Round-trip a model selection

**Source observation.** At `ea5dbe1`, [startup and switching](../rho-core/src/builder.rs) have different inputs. `resolve_budget` starts from the configured reserve. `budget_for_model` starts from the current reserve and caps it against the next model. Startup also checks reasoning support. [Setting the session model](../rho-core/src/session/builder.rs) alone changes its identifier. This suggests a test, not a conclusion about what a provider receives.

**Proposed rule:** with the same explicit preferences and provider, selecting A should yield the same effective model settings regardless of the previous model. Conversation length may differ. A deliberately sticky session setting is a competing policy: document which values persist and why before scoring it as an exception.

### First offline comparison

Use a mock provider, fixed catalog fixtures and no credentials. Set the preferred completion reserve to 16,384 and request a supported reasoning level. Give both models a 131,072-token window so context pressure cannot explain a difference.

| Fixture | Output limit | Reasoning |
|---|---:|---|
| A | 32,768 | Supported |
| B | 4,096 | Unsupported |

1. Baseline: start directly on A and capture the first request. Do the same for B.
2. In a fresh session, start on A, switch to B, then back to A without changing preferences. Capture the first request after each selection. Repeat B → A to check reasoning in the other direction.
3. Compare provider, model ID, resolved window, reserve, request output limit and reasoning setting against the direct starts. Check the operator response and agent status where they expose those fields. Inspect the mock request independently; do not infer its contents from status. Exclude usage and transcript length from equality.

**Pass under the proposed rule:** B caps output at 4,096 and omits unsupported reasoning. Returning to A restores 16,384 and the requested reasoning level. If both routes agree, keep that evidence against a rewrite. If a mismatch appears, identify the first point where the preference, resolved value and outgoing request diverge. Change one thing and rerun.

Record engine and fixture revisions, inputs, actual values at each step and any unobservable fields. No live inference is needed. A mock verifies harness decisions, not provider acceptance.

## Later questions, not part of MH-01

- **MH-02 — Discovery and identity.** When two providers advertise the same model ID, can the operator predict which one wins? Compare explicit selection, defaults, aliases and missing catalog entries. What explains the choice without exposing credentials?
- **MH-03 — Continuity and failure.** Which preferences survive a restart, resume or new session? Does a rejected switch leave the prior selection usable? What happens to history when the next window is smaller?
- **MH-04 — Pi comparison.** Trace the same round trip in Pi. Separate operator choices, saved preferences, catalog metadata, agent-visible values and actual request fields. Which differences reduce the number of decisions or corrections an engineer must make? Record unsupported cases rather than assuming parity.
