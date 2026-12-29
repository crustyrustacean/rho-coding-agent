+++
title = "Welcome to Rho Engineering"
date = 2026-12-29
description = "Introducing the Rho Engineering blog and the research questions we are studying: environmental awareness, model handling, iteration budgets, context recovery, and distributed memory."
tags = ["research", "engineering", "agents"]
categories = ["engineering"]
+++

How can a coding agent actually help an engineer understand a problem and make better decisions?

That is the central question behind **Rho Engineering** — and the reason this blog exists alongside the [rho research notebook](https://github.com/crustyrustacean/rho-coding-agent/tree/trunk/research). It is easy to ship a new prompt, tool, or heuristic and assume it helped because a session finished in fewer turns. A shorter session might mean the agent worked efficiently, or it might mean it skipped verification and guessed. Without disciplined comparisons, we cannot tell the difference.

Going forward, this space will document what we are testing, what we build, what works, and — just as importantly — what turns out to be inconclusive or wrong. A study design is not a feature announcement, and an informal observation is not a benchmark.

Here is an overview of the areas I will be exploring first.

## 1. Environmental awareness: the manual vs. the live session

An agent working inside a harness needs to answer two different kinds of questions: *how does rho work in general?* and *what is actually true of this session right now?*

In an early trial, giving rho access to its own bundled manual (`rho_docs`) let the model answer questions about configuration, branch history, and context-file trust accurately. Yet when asked for its active context window, it read a fallback value out of `config.toml` rather than the larger window resolved from the model catalog. Exposing live session identity and runtime state (`rho_status`) alongside clearer documentation resolved the mismatch in follow-up checks — though because those changes landed together, we still need a matched comparison to isolate how much came from live status versus better prose.

## 2. Model handling and round-trip consistency

Suppose you start a session on model **A**, switch to model **B** for a quick task, and then switch back to **A**. Should you have to reset your output reserve or reasoning settings?

In practice, startup and mid-session model switching often follow different code paths. A smaller model might cap the completion reserve or drop unsupported reasoning flags; if the harness carries that reduced state forward instead of recomputing from your explicit preferences, returning to **A** silently leaves you with different settings than starting on **A** directly.

The first study here (`MH-01`) tests round-trip consistency completely offline against mock providers and fixed catalog fixtures before moving on to harder questions: provider ambiguity when two providers advertise the same model ID, what survives a restart or failed switch, and how other harnesses handle the same transitions.

## 3. Iteration awareness and budgets

Every agent loop needs an iteration ceiling to stop runaway loops, and rho enforces that cap before requesting inference and offers an opt-in final handover turn. What we do *not* yet know is whether telling the model about its remaining budget improves outcomes.

There are two competing hypotheses:

- **Advance notice helps** the agent plan, batch tool calls, and conclude cleanly.
- **Advance notice hurts** by nudging the model toward premature completion or skipped checks just to beat the clock.

We will compare four conditions under the same hard cap — hard ceiling only, initial notice, sparse reminders near exhaustion, and a combined setup with a reserved handover — scoring independently verified completion, skipped checks, and false completion claims rather than turn count alone.

## 4. Resuming work without repeating constraints

Long sessions get compacted, truncated, and branched. Right now, rho's `session_summary` tool exposes bounded previews of recent messages on the active branch, without a way to expand a specific entry by ID.

The `ENV-04` study asks a concrete question: if an important constraint sits outside a preview — or survives compaction and branch switching — can the agent recover the exact constraint, rationale, and pending verification step with traceable evidence, without asking the engineer to repeat it and without leaking content from a sibling branch? And if the original truly is missing, does the agent acknowledge the gap instead of inventing an answer?

## 5. Distributed memory vs. manual handovers

Session logs live with a repository on one machine. Move to another computer or a related repository and a fresh session starts blind; a short manual Markdown handover note often gets the investigation moving again without needing the full transcript.

We want to test whether selective recall from a shared, human-editable knowledge base — searching and reading individual records by ID, with no automatic writes — can recover a decision, its rationale, and an open question as reliably as a manual handover. Just as important is the failure mode: when the service is offline, the agent should say it could not check rather than claiming no decision exists, while keeping local work unobstructed.

## 6. Capability discovery and parked questions

Beyond those active designs, a few deeper questions are lined up in the notebook:

- **Capability discovery (`ENV-05`)**: When tools are added, changed, or removed while a conversation is open, does the agent pick up the change from updated schemas alone, or does a short change notice reduce stale calls?
- **Specialized vs. general tools**: At equal permissions, do specialized tools reduce unnecessary work and wrong-tool calls compared to a smaller general toolset?
- **Adaptive resolution**: When an earlier topic returns, can selective history retrieval preserve original constraints better than a sliding window at the same token budget?
- **Loop detection**: Can a repetition warning distinguish a genuinely stalled loop from a useful recheck of an unchanged file?

## How these studies will be run

Every study starts with disposable offline fixtures to verify the mechanism before any live model calls are made. Each write-up will state its baseline, alternative explanations, and pass criteria up front — and report the engine revision, settings, costs, and negative or inconclusive results alongside anything that works.

If you want to follow along or challenge an experiment design, the full notebook is public in the [research directory](https://github.com/crustyrustacean/rho-coding-agent/tree/trunk/research) of the rho repository.
