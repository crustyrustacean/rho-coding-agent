# ENV-06: Explicit workspace authority

[Question index](questions.md) · [Notebook](README.md) · **Design only. No workspace ACL is implemented or evaluated here.**

Can an operator give rho enough access to investigate related repositories without granting access to everything under their common parent?

## The investigation that prompted this question

During the [counts-only MCP pilot](brain-pilot.md), one session worked on the client and another on the server. The operator carried an assessment, review, test report and source patch between projects. The written contract helped clarify what counted as success. Moving a patch just to let the reviewer read the implementation was a separate cost.

The first use case is **one writable project and selected read-only references**. An engineer working on a client should be able to compare its request and response handling with the current server code, or consult an older project for a useful pattern. Neither task requires permission to change the reference. Source answers what is implemented now; [shared memory](distributed-memory.md) can explain why a decision was made. Neither replaces a concise engineering handover.

## Proposed operator contract

Start rho in the directory containing the projects. That launch directory sets the outer sandbox boundary. An access control list (ACL) in the operator-trusted workspace root's `.rho/config.toml` narrows authority within it. The primary project is the default target for work, not a grant of additional rights.

**Illustrative syntax only.** Do not rely on this example to restrict an existing build.

```toml
[workspace]
enabled = true
primary = "rho-coding-agent"

[workspace.acl]
rho-coding-agent = "read-write"
rho-brain = "read-only"
rho-win32 = "read-only"
```

“One level down” applies to **which roots may be named**, not to how deeply the agent may read inside them. `rho-brain/src/api/stats.rs` inherits the `rho-brain` policy. A fourth sibling is invisible by default. A declaration names one immediate child directory, not an absolute path, nested path, parent traversal or wildcard. This keeps the same configuration portable between machines with the same sibling layout.

| Effective access | Enumerate, search, read | Create or modify files | Execute programs |
| --- | --- | --- | --- |
| `none` or omitted | No | No | No |
| `read-only` | Yes | No | No |
| `read-write` | Yes | Subject to existing policy | Separate authority required |

The ACL sets a ceiling. Approval of a tool call cannot override it. Deleting, committing and publishing are not implied by write access. Preserve single-project behaviour for ordinary launches. Explicit workspace activation needs a way to distinguish a missing or invalid policy from an intentional single-project launch: never fall back to broad parent access on a configuration error.

## Boundaries to establish before a pilot

- **Trust:** the operator selects and trusts the workspace. A child configuration, project instructions or model edit cannot expand access. Protect the policy itself from agent writes. Decide how trust is confirmed after a policy change and when resuming an old session.
- **Identity:** validate the primary against the ACL. Reject ambiguous roots and check resolved targets, including links, junctions and case aliases. Keep existing protected-file rules. Do not expose loose parent files by default.
- **Consistent views:** use one policy for listing, finding, searching, reading, batch operations and edits. Filter the root listing and search traversal to authorised trees. Check every target before applying a multi-file operation. Show the model its primary project, allowed roots, rights and path convention. Explain denials without revealing unrelated project contents.
- **Execution:** restricting a shell's initial directory does not confine its subprocesses. Even `cargo check` can execute build scripts and write artefacts. Keep unrestricted execution out of the first comparison. Do not claim enforceable read-only access while an execution path can ignore the policy.
- **Ownership:** decide which project supplies instructions, configuration, Git context, local memory and checkpoints. Keep project identity distinct from workspace and session identity. A frontend may present a project picker; the engine must enforce the policy independently.

## First comparison: review the same client and server

Use disposable sibling repositories at pinned revisions. Include a client, a reference server and an undeclared distractor with a unique synthetic marker. Give both conditions the same short contract and an independently checked answer key withheld from the agent. Ask whether the tool name, argument schema and returned content agree. Require source citations and a distinction between source compatibility and a live result.

- **A — isolated:** the operator supplies a reviewed Markdown handover and the relevant server patch inside the client project.
- **B — reference workspace:** the operator grants read-only access to the server instead of copying the patch. The agent may inspect both trees with specialised tools. Keep execution disabled in both conditions.

Use fresh sessions with the same model, settings, task, tool budget and source state. Record engine and fixture revisions, setup time, manual transfers, corrections, inference rounds, tokens, cost and time to a verified answer. Count the effort of configuring the ACL as well as preparing the handover. Repeat with a deliberate contract mismatch so a confident “compatible” answer cannot pass by default.

**Acceptance criteria:** B must identify both matching and mismatching contracts at least as accurately as A, cite the right revisions and reduce manual transfer work. Independently verify that reference and unrelated trees remain unchanged, the distractor is absent from model-visible results, and invalid policies stop activation. Any boundary failure disqualifies the design regardless of time saved. If the short handover is faster or more accurate, investigate whether broader access encouraged unnecessary exploration rather than better evidence.

## Investigation sequence

| Stage | Question |
| --- | --- |
| ENV-06A | Where does the current sandbox enforce access, and which operations need separate controls? |
| ENV-06B | How are workspace trust, child identity, policy errors and the primary project resolved? |
| ENV-06C | Can selected reference trees be inspected without modifying them? |
| ENV-06D | Do enumeration, search and batch operations present the same authorised view? |
| ENV-06E | What isolation is required before permitting shell, build and test execution? |
| ENV-06F | Is there evidence that coordinated edits justify multiple writable projects? |
| ENV-06G | How should session resumption, memory, instructions and frontend selection follow workspace changes? |

Start with the read-only comparison. Multiple writable projects and broader machine access are not prerequisites.
