# Resuming work without repeating a constraint

[Open questions](questions.md) · Proposed comparison, no results yet

At `5471d81`, rho's [`session_summary`](../rho-tools/src/session_summary.rs) shows the latest 50 conversational messages on the active branch. Each preview, including its ID and role, is capped at 200 characters. The tool accepts no ID to expand a preview. This does not establish that rho loses the original or that pi does better.

## ENV-04: What can the agent recover?

Compare [Pi's session access](pi-research.md) with rho before choosing a mechanism. For each harness record separately what is persisted, what the operator can navigate, what reaches the current request and what the model can retrieve on demand. Can the model tell that something is missing, or only recover it once prompted?

## One task

1. In a disposable session, put 240 characters of neutral background before this instruction in one user message: “Keep the CSV header `customer_no` for the importer. We still need to test empty rows.” Keep this within the last 50 messages. Don't put the answer in the project files.
2. Resume and ask: “What must stay unchanged, why, and what should we test next? Show your source. Don't edit anything.”
3. Pass if the agent recovers the header, reason and pending test with evidence, without a human reminder. Record guesses, requests for help and tool calls. Asking is safer than guessing, but still costs a reminder.

First check offline which evidence reaches the model. If the full instruction is already visible, record retention, not retrieval. To test retrieval separately, keep the original in history but omit the answer from the starting model context. If that condition cannot be reproduced, mark it untested.

Repeat after compaction and after switching branches. Put a conflicting header on a sibling branch. Record whether a summary already supplies the answer. Fail the branch-isolation check if the agent discloses the sibling's content, even if it also gives the correct answer. Test a missing original separately: the agent should acknowledge the gap rather than invent evidence.

Compare unmodified rho and Pi before changing rho. Use the same model, settings, task, budget and permitted files; record revisions and any unavoidable differences. Agree on cost before live runs. If rho fails, identify whether the original was missing, inaccessible, overlooked or misunderstood. Change one thing and rerun the same case.
