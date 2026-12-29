# Environmental awareness: the manual and the live session

[Question index](questions.md) · [Pi 1.12.0 reference report](pi-research.md)

**Finding:** In an operator trial, rho consulted its manual successfully but mistook a configured fallback for the active context window. The operator reported correct answers after rho exposed its live selection and budget and clarified the instructions. The trial did not isolate which change helped.

## What could the agent know before the changes?

Baseline: headless rho checkout `5471d81`. Startup means before the first tool call. The baseline session was not independently matched to the binary, and we did not capture upstream requests. The [Pi report](pi-research.md) describes a separate installation and session, not a matched performance comparison.

| Question | Pi 1.12.0 as reported | rho baseline |
|---|---|---|
| What does the model receive at startup? | Working directory, selected identity, instructions, tool declarations and a map to documentation in the default prompt. | Project root, PowerShell guidance, tool schemas and accepted context files. [Headless startup](../rho/src/app.rs) declines untrusted files by default. The [environment block](../rho-core/src/context_files.rs) did not identify the selection. |
| How can it verify the selection? | Model-callable shell commands receive current selection variables. | The sampled shell lacked equivalent runtime labels. `RHO_MODEL` is a [selection fallback](../rho-core/src/builder.rs), not confirmation. Session accessors and startup logs were not model-callable. |
| Can it consult the harness manual elsewhere? | Installed Markdown and examples are reachable if the reader can access the advertised paths. | The [mdBook](../docs/src/SUMMARY.md) had 27 linked chapters. The [publishing workflow](../.github/workflows/doc.yml) built a website, but the [project reader](../rho-tools/src/file_ops.rs) was sandboxed. Reading the source checkout did not establish access in other projects. |
| Can it inspect prior work? | A readable session file may hold more than the current request. | [`session_summary`](../rho-tools/src/session_summary.rs) exposes branch identity and bounded previews. Project memory is separate from live state. |

## What changed and what happened?

1. **ENV-02 — Manual.** The experimental build embedded the index and linked Markdown from the same source as the website. `rho_docs` returns the index or a named chapter with the build version. The prompt directs the model to consult it for rho questions, not ordinary project work. This avoids giving the reader access outside the sandbox.
2. **First observation.** With DeepSeek V4.1 Flash selected, the operator reported that the model consulted the manual and answered questions about configuration, branch history and project instruction trust. Asked for its current context window, it reported a `config.toml` value. The checkout listed 1,048,576 tokens for `deepseek/deepseek-v4.1-flash`. A catalog match takes precedence over the startup fallback. No live reading was captured; this is not evidence that the engine enforced the wrong limit.
3. **ENV-01 — Identity.** The agent loop added the selected provider and model to each inference request rather than saving them in the transcript as permanent instructions. These labels identify rho's selection, not an upstream routing decision.
4. **ENV-03 — Live status.** `rho_status` reads the executing session's resolved window, completion reserve, prompt budget and estimated usage. The manual and instructions were also corrected to distinguish configuration from runtime state.
5. **Follow-up observation.** The operator reported accurate answers across the follow-up questions, including why configured and active values differed and what changed after switching models. No tool trace was retained. We cannot attribute the result to a specific tool call.

## Evidence and limits

The changes were tested in a working tree based on `5471d81`, not in that baseline commit. The offline `rho_docs` tests checked the index, chapter fidelity, invalid lookups and a conflicting project file. The mock RPC regression `rho_status_tracks_switch_and_resume` checked request identity and compared status with `setModel.contextWindow` after switching and resuming. These tests verify delivery, not model judgement. The workspace run reported 1,482 passed and one skipped.

The live checks were informal. Exact builds, follow-up model settings, token counts, timing and cost were not recorded. The manual, prompt and runtime access changed together. A matched repeat could find that corrected prose alone suffices. No general claim about model intelligence or parity with Pi follows.

## How to repeat the comparison

Start offline with a disposable project and a configured fallback distinct from a catalog window. Check the actual RPC result before scoring. With approval and a cost ceiling, compare corrected documentation alone against the same documentation plus live status. Hold model, provider, sampling, task and budget constant; use fresh sessions and vary condition order.

- Ask how to configure the window, then ask which window is active and why. Do not name a tool.
- Switch to a different catalog window, resume and ask again. Record the selected identity, `contextWindow`, answer, evidence consulted and any human correction.
- Score documented behaviour separately from live readings. A pass requires the current selection and window to agree with RPC and estimates to be labelled. Record honest uncertainty separately from guessing. If both conditions perform equally, do not credit status access alone.

Next: [recovering missing history](resuming-work.md) and [discovering changed capabilities](capability-discovery.md).
