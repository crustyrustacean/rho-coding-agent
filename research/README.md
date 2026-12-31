# Rho research notebook

[Open questions](questions.md) · [Project overview](../README.md)

How can a coding agent help an engineer understand a problem and make better decisions? We study that question using rho itself. For example, a shorter session might mean the agent worked efficiently, or it might mean it skipped verification. We need a way to tell the difference.

The [product documentation](../docs/src/SUMMARY.md) describes implemented behaviour. This notebook records questions, study designs and findings. A proposed experiment is neither a feature announcement nor a release commitment.

## Start here

- [Explicit workspace authority](workspace-authority.md) — a proposed comparison of manual handovers and read-only access to related projects.

- [Environmental awareness: the manual and the live session](rho-research.md) — what failed in the first trial, what changed and what the follow-up established.
- [Pi 1.12.0 reference report](pi-research.md) — the comparison that motivated the work.
- [Model handling](model-handling.md) — can an engineer try another model and return without having to reset preferences?
- [Question index](questions.md) — proposed comparisons and parked questions, including selective history retrieval and changing tool availability.

## How to add a study

1. Describe an observation and what it does **not** establish. Ask a question that a comparison could answer.
2. Identify a baseline, an alternative explanation and a result that would change your mind. Define success before running the comparison.
3. Start with disposable offline fixtures. Agree on a budget and obtain approval before live runs.
4. Record the engine and fixture revisions, task, model and settings, measures, costs and limitations. Separate observations from interpretations. Report negative and inconclusive results too.
5. Link the study from [the question index](questions.md) and update its status when evidence changes.

## What goes in Git?

Publish reviewed study designs, reusable examples and findings here. Keep scratch work, raw traces, personal handovers and machine-specific settings out of the public record. Write a self-contained account rather than copying a session log. Check examples and links for private details before staging individual files.

A reader should be able to understand the claim, inspect the evidence and challenge the interpretation without access to a private conversation or service.
