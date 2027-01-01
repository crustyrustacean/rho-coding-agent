# jinn handoff — status

Where the work in `.plans/jinn/` stands, for whoever picks it up next.
Written 2027-01-01 after Stage 1a (session import). Read `.plans/jinn/README.md`
first for the demo that defines done; this file says how far we are toward it.

Nothing described here is pushed. Every commit is local to its checkout.

## The map

```
Work order (.plans/jinn/README.md)          Status
-----------------------------------------------------------------------
0  Inspect both checkouts, trace one       DONE. Findings in
   prompt and one resume end to end        rho-win32/.plans/session-import/plan.md
                                            (frame limit 64 MiB; store layout;
                                            resume tolerates, import must not)
1  Sessions (sessions.md)
   1a  Import as a trusted copy ........... DONE, both repos, gates green.
                                            See "What landed" below.
   1b  Export as native JSONL ............. DONE, both repos, gates green.
                                            See "What landed — 1b" below.
   1c  Attach transcript for review ........ NOT STARTED. previewTranscript +
                                            a composer attachment. The
                                            strict validator from 1a is the
                                            right starting point for parsing;
                                            the *rendering* (active path only,
                                            quoted, 32 KiB bound) is new.
2  Screenshots (screenshots.md) ........... NOT STARTED. Nothing in either
                                            repo yet; ContentBlock is text-only.
3  Windows and acceptance (acceptance.md) .. NOT STARTED. The two-window
                                            demo in README.md has never been
                                            run end to end.
```

"Stage 1" in the handoff's own numbering is the whole **Sessions** row (import
+ export + review). Only its first third, import, is done.

## What landed — 1a, session import

### rho-coding-agent (3 commits on `eaf015c`)

| Commit | What |
|---|---|
| `595c20b` | `rho-core/src/session/transfer.rs`: `import_session(jsonl, cwd, store)`. Strict whole-archive validation naming the record, isolated replay, fresh id + cwd rebinding, `parent_session: None`, atomic private publish with no overwrite, zero provider/tool calls. |
| `c629ddb` | `importSession({jsonl}) -> {sessionId, entryCount, path}` over stdio. `getState` advertises `features.sessionTransfer` + `limits.maxImportBytes`. Busy rejection. Frame reader bounded. Schema regenerated; `schema_consistency` test covers it. |
| `142e941` | `docs/src/rpc-mode.md`: method-table row + "Importing a session" section. |

### rho-win32 (2 commits on `3caeae7`)

| Commit | What |
|---|---|
| `f9e2b04` | **File > Import session...**: gates (busy / old rho / over limit) each with their words; native Open dialog; one Yes/No trusted-copy box; bounded read (`win/import.rs`); reply refreshes the list and the picker opens with the copy selected; a refusal from rho is a box with its record number. `fake-rho` understands import under `RHO_FAKE_IMPORT=1`. 11 unit + 2 e2e scenarios, red-first, sabotaged S1–S6 each by name. |
| `8315221` | README feature bullet; `[PAIN] #64` (a menu id is a position, never a literal). |

### Gates at the time of writing

- `cargo xtask ci` — fmt, catalog, pedantic lint, RustSec audit, build, **1526 tests**, exit 0.
- `powershell -File tools/gate.ps1` — fmt, clippy `-D warnings`, **328** windowless, release build, **36** e2e — PASSED, 676 KiB.

### What the import allows (the actual rules, from `transfer.rs`)

- Format: native JSONL **v1, v2 or v3**. A newer version is `UnsupportedVersion`; an unknown record *kind* from a newer build fails as "not a session record" rather than half-importing.
- Size: **16 MiB** raw, refused whole before parsing. **500,000** records. (Transport frame is 64 MiB; 16 MiB escaped fits with room.)
- Kept verbatim: every non-header line — entries, cursors, active cursor, resolutions, leaf-moves, compaction, usage. Usage is replayed through the real ledger so contradictory rows are refused and historical cost survives.
- Rewritten: only the header (fresh id, new filename, `cwd` = current project, no parent link).
- Refused, unlike the crash-recovery reader which `warn!`s and skips: bad line, second header, empty id, repeated entry id, parent after child (also rules out cycles), any dangling reference, contradictory usage, over-limit, turn in flight.
- Never: a provider call, a tool execution, a policy/model/permission inheritance, a write to the original, an effect beyond one new file. Twice → two copies.

## What landed — 1b, session export

**rho-coding-agent** (on top of 1a's commits; NOT pushed)

- `01853b4` + `9cb63ac` — `rho-core::session::transfer::export_session`: idle
  only (the worker is serial, so "idle" is structural), flushes the usage
  ledger first (the only unflushed state), then reads the whole file and
  returns it verbatim - every branch, every record, inline image data
  included. A torn file (a partial trailing line) is refused, never
  truncated. 16 MiB limit, same as import.
- `f4cb446` — `exportSession` over stdio (no params; the active session is
  the one) → `{ jsonl, entryCount }`; `getState` advertises
  `features.sessionExport` + `limits.maxExportBytes`; busy rejection. Red
  over real stdio, round-trips through `importSession`, schema regenerated,
  `specs()` deduplicated. 1537 tests.
- `8b84332` — `getState.sessionId` (additive), so the window can suggest
  `rho-<id>.jsonl`. Red first by name.

**rho-win32** (on top of 1a's commits; NOT pushed)

- `c0a66c1` — **File > Export session...**: gates (busy / no feature) with
  their own words → the common Save dialog with `rho-<sessionId>.jsonl`
  suggested → `exportSession` → the archive goes straight from the reply to
  the file (never kept in state across a dialog) → "Exported the session (N
  entries) to <path>" in the transcript. The floor's `write_archive` writes
  a sibling temp and renames into place, refusing an existing file outright.
  8 app tests + 3 `write_archive` + 2 e2e; sabotages S1–S5 each fail by name.
- `d758a52` — docs + `[PAIN] #65`.

Gates: backend `cargo xtask ci` (1537 tests), window `tools/gate.ps1`
(339 windowless, 38 e2e, 688 KiB).

**Not tested** — the real Save dialog's own Save button with a real archive
against the real rho (the harness closes the dialog with `WM_CLOSE`; the
write path is `write_archive`'s unit tests and the backend's own). Same
try-by-hand gap as 1a: the window ↔ real-rho join has never been run by an
agent; it is yours.

**Next: 1c, attach transcript for review.** Read `previewTranscript` in
`sessions.md`. The strict validator from 1a parses the archive; the
rendering is new (active path only, roles labelled, system/base64 excluded,
32 KiB bound with a visible omission marker), and the composer attachment
composes ONE quoted user message, works alongside an image, and preserves
the draft on failure.


## The pending-tool question — settled, no import check

`sessions.md` says: *"If a pending tool sequence cannot be resumed safely,
reject continuation clearly."* Import does **not** refuse a trailing
unanswered tool call, deliberately: the normal startup policy already
handles it. `sanitize_tool_pairing` (`rho-core/src/agent.rs`) runs on every
request and strips an assistant tool call with no matching `Tool` result
before the context reaches the wire, so the model never sees the dangling
call and nothing re-executes. Pinned for imports by
`an_imported_unanswered_tool_call_is_stripped_on_resume_not_executed`
(`transfer.rs`; red-first, sabotaged). A tool call is also not an entry of
its own — it lives inside `ChatMessage::Assistant { tool_calls }` — so a
per-cursor "tip" check would have been real work to add a second, stricter
rule than the runtime's own.

What this means for export: an export taken while a turn is running is
refused (idle only), so a well-formed export never carries a dangling call;
only a crashed or hand-made archive would, and import + resume handle it.

## Not tested — the honest list

A posted message cannot make these claims. They are try-by-hand:

1. The **real common file dialog's own buttons** and a typed path (the e2e harness closes it with `WM_CLOSE`).
2. **Yes on the trusted-copy box with a real archive against the real rho**: read → `importSession` → listed → Resume shows the imported history → File > Stats shows the imported usage. The backend half is proven over real stdio; the window half by `fake-rho`. **The join has never been run.**
3. A non-UTF-8 file (`read_archive`'s `Err` path is unit-tested only).
4. Two windows importing at once (independent by construction; not exercised).
5. The **real Save dialog's Save button** with a real archive against the real rho (1b): File > Export session... → Save → the file appears, `fc` against a backend-side export shows the same bytes. The backend's export is proven over real stdio and the window's write path by unit test; **the join has never been run.**
6. The **round trip through the real rho**: export in window A, import in window B, Resume in B. Each half is proven; the pair is the handoff's headline scenario and is yours.

Try-by-hand scripts: `rho-win32/.plans/session-import/plan.md` (1a); the 1b one is the paragraph above.

## Facts the next slice will want

- Session store: `~/.rho/sessions/<project-hash>/<timestamp>_<id>.jsonl`; the filename is derived from the fresh id, so `listSessions` for `cwd` finds it with no index.
- `listSessions` identifies a session by **path**, not id. That is why `importSession` returns `path` (a small extension to the handoff's proposed `{sessionId, entryCount}`); the window selects the copy by it.
- The window's feature gate is **additive and re-read on every `getState`**: `features.sessionTransfer` must be `true` *and* `limits.maxImportBytes` present. Export and review should add `sessionExport` / `transcriptReview` the same way — missing means unavailable, and an old rho keeps working.
- The window has **no modal confirmation primitive** other than `MessageBoxW` via `message::ask` (Yes/No/YesNoCancel). `Notice::warning` exists now; it was added for import.
- The e2e harness resolves menu ids through `id_of(Command::…)`; never write an id as a literal (`[PAIN] #64`).
- `fake-rho` is stateless except for an approval pause and the imported-copies list. It answers `exportSession` with a two-line archive and, under `RHO_FAKE_IMPORT=1`, advertises `sessionTransfer`, `sessionExport` and `sessionId`. **It is a second binary**: `cargo build --workspace --release` or it is stale (`[PAIN] #65`).
- The Save dialog's file-name box is a `ComboBox` with control id **0** and an `Edit` child with id **1001** on this Windows; read it by class (`win::child_by_class`), not by id.
- `getState.sessionId` is additive (`#[serde(default)]`); an old rho gives `""`, and the window falls back to `rho-.jsonl` — ugly but not wrong. A fallback to "session" if that bothers you is a one-line change in `handle_export_command`.

## Housekeeping

- Jeff's untracked `1798752839_903f6f2f.jsonl` at this repo's root is a real session file. Left alone; keep leaving it alone.
- `.plans/` is gitignored in both repos. This file is at the root on purpose: it is the only tracked pointer to the plan. Keep it current at the end of each slice.
