# Does knowing the iteration budget improve outcomes?

[Open questions](questions.md) · Study design, not a behavioural result

A productive investigation and an unproductive loop can both exhaust the same allowance. Commit `13077f7` fixed enforcement of the iteration limit. Commit `30cdf0a` added an optional final opportunity to report progress. Neither change establishes whether advance notice helps an agent finish correctly.

**Hypothesis:** notice helps the agent plan and batch its work. **Alternative:** it encourages premature completion or skipped checks. Fewer iterations alone cannot distinguish these explanations.

## Comparison

Use the same enforced cap in every condition. One model iteration may request several tools. Count provider attempts and retries separately. Start each user turn with a fresh allowance.

| Condition | Information available to the model |
| --- | --- |
| A: baseline | Hard ceiling only. |
| B: initial notice | State the allowance and counting rule at turn start. |
| C: reminders | Give sparse reminders near exhaustion without initial notice. |
| D: combined | Initial notice, reminders and a reserved final response to conclude or hand over. |

Set thresholds before testing. No condition gets an extra inference. If D helps, repeat without reserving the final response before attributing the effect to handover.

## Verify the mechanism first

Use a scripted model with a cap of five. Exercise normal completion, endless tool calls, a retry, multiple tools per response and a fresh turn. Check tiny budgets for overlapping notices. Verify that A receives no notices and record what the operator sees if the last response still requests a tool. A mock checks enforcement, not judgement.

## Evaluate behaviour

Pair fresh sessions on identical disposable projects and tasks. Include short tasks, long productive work and repeated failures. Hold model, provider, sampling, tools, approvals and budget constant within each comparison. Vary condition order and repeat by model.

The primary outcome is independently verified completion within budget, using predefined tests and task constraints. Record skipped checks and incorrect claims. Score unfinished handovers separately: changes made, checks actually run, unresolved issues and a usable next step.

Report iterations, retries, repeated calls, operator interventions, time, tokens and cost alongside outcomes. Mark unknown charges as unknown. An apparent speedup accompanied by more incorrect completion claims counts against the hypothesis.
