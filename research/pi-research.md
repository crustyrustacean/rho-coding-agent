# What the model can see in Pi

[Question index](questions.md) · [Rho comparison and findings](rho-research.md)

**Scope:** Pi coding agent 1.12.0 (`@earendil-works/pi-coding-agent`), checked against the installed package and this session in the Rho repository. “At startup” means **before the model's first tool call**, not everything the Pi process has loaded by then.

**Short answer:** Pi gives the model a working directory, the selected model's identity, instructions, and a set of callable tools. It does not send a snapshot of the machine or repository. The model learns about the actual environment when it asks a tool and receives the result. What Pi knows, what a tool can access, and what the model has seen are three different things.

## Before the first tool call

| The model receives | What that tells it |
| --- | --- |
| **Session working directory and model identity** | The standard prompt includes `<cwd>` and, when a model is set, `<model>` with Pi's selected provider and model name/ID. The session directory is the starting point for default tools; on resume it can differ from the directory that launched Pi. Neither the path nor the model label tells the model the OS, filesystem contents, or a provider's internal routing decision. |
| **Harness instructions and tool declarations** | The default prompt describes Pi, tool-use guidelines, and paths to the installed docs and examples. The request separately carries schemas for tools declared to the model. The default built-in set is `read`, `bash`, `edit`, and `write`, but launch options, settings, extensions, and SDK integrations can change it. A schema tells the model how to call a tool, not what it will find or whether a particular operation will succeed. |
| **Discovered context files** | Pi puts the path and full text of each selected file into the prompt. The default loader checks the agent directory (normally `~/.pi/agent`), then the working directory and its ancestors, presenting ancestor instructions from outermost to innermost. It selects at most one file per directory, in this order: `AGENTS.override.md`, `AGENTS.md`, `AGENTS.MD`, `CLAUDE.md`, `CLAUDE.MD`. It does not recursively preload instructions from subdirectories. Context file loading is independent of project trust and can be disabled with `--no-context-files`. |
| **Skill and integration hints, when enabled** | Model-invocable skills can be advertised by name, description, and path; their full `SKILL.md` text is not preloaded. Configured integrations can advertise server or tool summaries. Some tools are declared immediately; others are discoverable only through another tool. |
| **The user message and relevant conversation history** | Pi can include explicitly attached text or images (for example, CLI `@path`) and expand prompt templates into the user message. On resume it supplies the active branch and any applicable compaction or branch summaries, not the full session tree or every old tool result. |

These are defaults, not guarantees for every invocation. `SYSTEM.md` or `--system-prompt` can replace the default instruction text; `APPEND_SYSTEM.md` or `--append-system-prompt` can add to it. The normal custom prompt still gets structured additions such as the working directory; an extension can force a complete replacement or modify the context before a request. Settings, credential stores, session IDs and paths, Git state, OS details, the shell environment, and terminal diagnostics are **not** dumped into the standard startup prompt. They can still show up if a user, extension, or context file supplies them.

## What a tool call can reveal

| Question | How to find out |
| --- | --- |
| Where are tools actually running? | `pwd`, `uname -srm`, `date`, and targeted environment or executable checks can reveal the shell tool's directory, platform, clock, and available commands. That describes the tool's environment: a custom backend can run in a container or on another machine. `$SHELL` is a preference, not proof of which executable ran the command. |
| What's in the repository right now? | Use `git rev-parse --show-toplevel`, `git status --short`, directory listings, and targeted searches or reads. This reveals the actual Git root, working-tree changes, source, tests, and configuration. Read relevant nested instructions and manifests when entering a new area; knowing the session directory doesn't imply knowing its contents. |
| Which Pi session and model are active? | The standard model-callable `bash` and `powershell` tools inject `PI_SESSION_ID`, `PI_SESSION_FILE` (unset for ephemeral sessions), `PI_PROVIDER`, `PI_MODEL`, and `PI_REASONING_LEVEL`. They resolve these when each command starts, so model or reasoning changes need no restart. They're not injected into user-entered `!` or `!!` commands, and custom shell tools can opt out. The provider/model values report Pi's selection, not a router's internal backend choice. |
| Is more history available than the model was given? | If `PI_SESSION_FILE` is set and readable, the persistent JSONL file can contain older messages, branches, tool calls and results, model changes, and compaction records. The file is not the same as the current request. Inspect only the entries needed; don't dump a transcript into context just to get metadata. |
| Can the model load more capabilities or reference material? | It can read an advertised `SKILL.md` or other accessible files. When configured, `tool_search` can expose matching deferred tools on the next model call; `codemode` can inspect and call tools not declared directly. Connected MCP servers may also expose resources through list/read tools. Availability can change as servers connect, extensions activate tools, or a prompt loads new context. |

A small, read-only check from the model-callable shell on a Unix-like system:

```sh
pwd
uname -srm
git rev-parse --show-toplevel
git status --short
printf 'agent=%s model=%s/%s reasoning=%s\n' \
  "${AI_AGENT:-unset}" "${PI_PROVIDER:-unset}" \
  "${PI_MODEL:-unset}" "${PI_REASONING_LEVEL:-unset}"
if [ -n "${PI_SESSION_FILE:-}" ] && [ -r "$PI_SESSION_FILE" ]; then
  printf 'Persistent session file is readable\n'
fi
```

Tool access is not the same as authorization. Pi's project trust controls which project resources load; it does not sandbox tool calls. Local tools generally act with the Pi process's OS permissions unless a sandbox, container, or custom backend restricts them. Network and connected-service access depend on the actual tool and deployment. Prefer narrow checks over dumping `env`, auth files, or raw transcripts: tool results become model input and may be persisted.

## What this session confirmed

Before any tool call, the prompt identified the Rho working directory and `openai/gpt-6.2-sol`, included the root [`AGENTS.md`](../AGENTS.md), and advertised the default four Pi tools. Shell calls then confirmed that the tool directory was also the Git root, the working tree already had changes, and the tool ran on Darwin/arm64. The shell reported `AI_AGENT=pi`, the same provider/model, and a reasoning level of `high`. A session ID was present and the session file was readable; neither its ID nor its path is reproduced here. This was a check of one session, not a test of all Pi configurations or provider payloads.

## Sources

The version-matched references are in the installed `@earendil-works/pi-coding-agent` package: `docs/how-pi-works.md`, `docs/configuration.md`, `docs/cli.md`, `docs/skills.md`, `docs/environment-variables.md`, `docs/sessions.md`, `docs/session-format.md`, `docs/extensions.md`, `docs/mcp.md`, and `docs/security.md`. For implementation details, see `dist/core/system-prompt.js` (`buildSystemPromptSections`, `buildSystemPromptState`), `dist/core/resource-loader.js` (`loadProjectContextFiles`), and `dist/core/tools/bash.js` (`resolveSpawnContext`). The [upstream documentation](https://github.com/earendil-works/pi/tree/main/packages/coding-agent/docs) may describe a newer release.

## How Pi delivers its own documentation

Pi 1.12.0 ships its reference material with the harness. The default prompt contains **a map to local files, not the manual**. The model follows that map with the normal file-reading tools when a task calls for it. No documentation server, web request, or specialized docs tool is required for this path.

### Packaging and path resolution

| Installation | Where the documentation lives |
| --- | --- |
| **npm package, including the managed Node install used here** | The root of `@earendil-works/pi-coding-agent` contains `README.md`, `docs/`, and `examples/` alongside `package.json`, `CHANGELOG.md`, and `dist/`. The `files` list in `package.json` includes `docs` and `examples`; npm always includes the package README. The CLI entry is `dist/bundle/cli.js`, but the Markdown and TypeScript examples are sibling assets of `dist/`, not contents of the JavaScript bundle. |
| **Source checkout** | The same layout is relative to the coding-agent package root (`packages/coding-agent`), rather than the current project or the top of the Pi monorepo. |
| **Compiled Bun binary** | The package's `build:binary` script runs `copy-binary-assets`, which copies `package.json`, `README.md`, `CHANGELOG.md`, `docs/`, and `examples/` into the binary's output directory. The resolver looks for these as filesystem assets next to the executable, not in Bun's embedded filesystem. This is from the build recipe and resolver; the Bun artifact was not run for this check. |

In `dist/config.js`, `getPackageDir()` first honors `PI_PACKAGE_DIR`, an override intended in part for packaged environments such as Nix or Guix. Otherwise, a compiled Bun binary uses `dirname(process.execPath)`. On the normal Node path, `findNodePackageDir()` walks up from the running module's directory to `package.json`; it skips `dist/package.json` in favor of the parent package root when both are present, so copied Bun build metadata does not redirect Node to `dist/`. `getReadmePath()`, `getDocsPath()`, and `getExamplesPath()` produce absolute paths from that base. This is separate from the workspace `<cwd>` and the `--agent-dir`/`PI_CODING_AGENT_DIR` configuration location.

### What the model is told to read

`buildSystemPromptSections()` in `dist/core/system-prompt.js` builds the default `<docs>` section. It advertises the resolved `README.md` as **Main documentation**, `docs/` as **Additional docs**, and `examples/` as **Examples** for extensions, custom tools, and the SDK. The README is an overview; `docs/index.md`, linked from it, is the human-readable entry point for topics outside the prompt's shortlist.

The instruction is to consult Pi's docs only when the user asks about the harness or its features (such as its SDK, extensions, themes, skills, or TUI), not for unrelated coding work. References like `docs/extensions.md` or `examples/extensions/` mean files below the advertised **Additional docs** or **Examples** directories, not files in the project. Before implementing a harness change, the prompt asks the model to read the **relevant docs and examples in full** and follow related cross-references. It does not ask for the whole documentation tree on every task.

| Topic in the default prompt | Starting point in the installation |
| --- | --- |
| Extensions | `docs/extensions.md` and `examples/extensions/` |
| Themes, skills, and prompt templates | `docs/themes.md`, `docs/skills.md`, and `docs/prompt-templates.md`, respectively |
| TUI components and keybindings | `docs/tui.md` and `docs/keybindings.md`, respectively |
| SDK integrations | `docs/sdk.md`; it links to `examples/sdk/` |
| Custom providers and adding models | `docs/custom-provider.md` for provider implementation; `docs/models.md` for model setup |
| Packages, environment variables, and MCP servers | `docs/packages.md`, `docs/environment-variables.md`, and `docs/mcp.md`, respectively |
| Codemode scripts and non-LLM models (classifiers and image models) | `docs/codemode.md` |

The map is part of the **default** prompt branch, not a guaranteed runtime capability. A nonempty custom base prompt (`SYSTEM.md`, `--system-prompt`, or an SDK override) skips the default `<docs>` section; an addendum does not remove it. Extensions can replace a section or force a different effective prompt. Conversely, turning tools off does not by itself hide the map: advertising a path and being able to read it are independent. If codemode is declared, its tool description has a separate pointer to `codemode.md` for script troubleshooting (`dist/extensions/codemode/tool.js`, `CODEMODE_DOCS_PATH` and `describeScripts()`).

### Access during a task

1. Use the absolute path advertised in the prompt. For a directory, list files or search headings with the available shell/search tools, then use `read` for the file contents. Follow a Markdown link relative to the file that contains it: for instance, a link from `docs/sdk.md` to `../examples/sdk/11-sessions.ts` crosses from docs to the packaged example tree.
2. The normal `read` tool accepts absolute paths outside the workspace when the backend can access them. `createReadToolDefinition()` in `dist/core/tools/read.js` uses `readCandidates()` from `path-utils.js` and the active file backend; it has no special documentation lookup. Text comes back in a tool result. A single response is capped at 2,000 lines or 50 KiB, so use the reported next `offset` (and optionally `limit`) to finish a long page. The interactive read renderer can label the call `read docs docs/extensions.md` and collapse its display; that is presentation, not a different tool or a smaller result sent to the model (`dist/core/tools/renderers/read.js`, `getPiDocsClassification()`).
3. If a sandbox or remote tool backend cannot see the host's install, the advertised path still points to where **Pi** found its package. Use an available local reader, expose a read-only copy of the matching docs to the backend, or have the user attach the relevant file. There is no automatic fallback to the latest website. Likewise, examples are code to inspect and adapt, not instructions to launch them merely to answer a question.

**Examples:**

- **“What does `PI_MODEL` identify?”** Read `<Additional docs>/environment-variables.md` (the actual path ends in `docs/environment-variables.md`, not `docs/docs/environment-variables.md`). Its shell-session section distinguishes Pi's selected model from a router's upstream choice. A targeted `printf '%s/%s\n' "$PI_PROVIDER" "$PI_MODEL"` answers which selection is active now.
- **“Write an extension that registers a tool.”** Start at `docs/extensions.md`; follow the examples reference to `examples/extensions/hello.ts` for minimal `registerTool` usage or `examples/extensions/todo.ts` for state across branches. If the tool has a custom interface, follow the TUI cross-reference before implementing it.
- **“Keep an embedded SDK session in memory.”** Read `docs/sdk.md` under *Session storage*, then its linked `examples/sdk/11-sessions.ts` for `SessionManager.inMemory()`. For a host that wants a separate Pi process instead, the same SDK page points to `docs/cli-integration.md`. When a doc points into `src/` and only the npm artifact is installed, use the matching `dist/*.d.ts` declarations (including its subdirectories) for exact API types rather than assuming `src/` shipped.

An SDK host can resolve the same paths without starting an agent or contacting a provider. Run this where `@earendil-works/pi-coding-agent` is installed and importable:

```js
import { VERSION, getReadmePath, getDocsPath, getExamplesPath }
  from '@earendil-works/pi-coding-agent';
import { join } from 'node:path';

console.log(VERSION);
console.log(getReadmePath());
console.log(join(getDocsPath(), 'sdk.md'));
console.log(join(getExamplesPath(), 'sdk', '11-sessions.ts'));
```

### Why the docs normally match the installed version

The key is **co-distribution and lookup from the running package**. The release contains the code, Markdown, examples, and version metadata together; `VERSION` in `dist/config.js` is read from that package's `package.json`, using the same asset root. Docs aren't refreshed separately from a website. Shipped examples are concrete companions to the documentation; `docs/sdk.md` says its examples are typechecked in the repository. This reduces drift, but isn't a per-file version check or a guarantee that every prose claim is correct.

In the managed install observed here, the launcher reads `install/current-version` and executes the CLI under `install/releases/<version>/node_modules/`. The in-process paths referred directly to the 1.12.0 package in that tree. `runManagedSelfUpdate()` in `dist/package-manager-cli.js` stages the new release, verifies the CLI version, and switches `current-version`; `pruneManagedReleases()` keeps the new release and the one running that update. A running process usually continues to point to its own release after the switch, not whatever a new `pi --version` subprocess launches. A later cleanup can remove older releases, and a package-manager update can replace files in place. `detectInstallChange()` in `dist/config.js` checks the startup manifest on Node, and interactive mode can warn and suggest a restart after an error; ordinary `read` calls don't validate doc versions. `PI_PACKAGE_DIR` can also deliberately point somewhere else. If in doubt, check the manifest beside the advertised docs, prefer a matching release tag over upstream `main` if the bundle is missing, and restart after an in-place update.

**Local verification (no model request):** `pi --version` returned `1.12.0`. From the Rho workspace, the installed path helpers resolved to the separate 1.12.0 release package; the README, a reference page, and an SDK example were readable there. Calling the installed prompt builder confirmed that the default, append-only, and empty-tool variants retain the map while custom-base and forced prompts omit it. Calling the built-in reader on the resolved `environment-variables.md` returned the Markdown heading and a pagination notice. The public SDK exports in `dist/index.js` returned the same paths and version.
