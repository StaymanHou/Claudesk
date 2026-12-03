---
stage: research
state: complete
updated: 2026-12-01
---

# Research

**Milestone Focus:** M19 — a second agent CLI, basic tier (`agy`, Google Antigravity CLI). Answers the six "Left for research and arch" questions in `vision.md` → "A second agent CLI". Inputs: the official Antigravity docs (fetched 2026-12-01), the installed `agy` 1.5.21 (`agy --help`, `agy changelog`, `~/.gemini/` on this machine), and a read-only survey of the Claudesk codebase.

**Verdict: the roadmap holds (P5 → arch).** No finding invalidates M19's deliverables. One result is better than the roadmap assumed: `agy`'s official hooks can report **all four states** (the partial-dot ruling becomes a fallback, not the expected outcome). One scope item is new: time analytics must actively *exclude* `agy` events (see R-6).

## Findings by question

### Q1. `agy`'s official state channel → hooks, and they map onto all four states

**Fact (official docs, `antigravity.google/docs/hooks`, HIGH):** `agy` runs command hooks declared in `hooks.json`. Six events: `SessionStart`, `PreInvocation` (before each model call), `PostInvocation`, `PreToolUse`, `PostToolUse` (tool-level, with a regex `matcher` on the tool name), and `Stop` (the execution loop ended). Each hook gets a JSON payload on **stdin**, with these common fields: `hookEventName`, `cwd`, `conversationId`, `workspacePaths`, `transcriptPath`, `modelName`, `lastUserInput`. `Stop` adds `terminationReason` and **`fullyIdle`** (`false` while background tasks are still running). The default handler timeout is 30 s.

**Config locations (HIGH):**
- Global: `~/.gemini/config/hooks.json`. ⚠️ The CLI does **not** load hooks from `~/.gemini/antigravity-cli/settings.json`.
- Workspace: `.agents/hooks.json` at the project root. **Rejected:** it would be a per-repo file (Core Principle 5).
- The file is a **map of named hooks** (`{ "<name>": { "<Event>": [ { matcher?, hooks: [ {type:"command", command, timeout} ] } ] } }`), so Claudesk can own a single named entry (`claudesk` / `claudesk-dev`). That entry is the dev/prod split and the registration marker in one, without touching the user's other hooks.
- `~/.gemini/config/hooks.json` does **not exist** on this machine today, so the installer must create it.

**Proposed mapping (MED; the payloads are documented, but the firing order is unprobed):**

| `agy` event | Claudesk state | Note |
|---|---|---|
| `PreInvocation` | Running | Fires before every model call. It is the turn-start analogue of CC's `UserPromptSubmit`. |
| `PreToolUse`, matcher `ask_question` | AwaitingInput | `ask_question` is `agy`'s multiple-choice question tool (CC's `AskUserQuestion` analogue). |
| `PostToolUse`, matcher `ask_question` | Running | The answer-resume signal, mirroring CC's `PostToolUse` rule. |
| `Stop`, `fullyIdle: true` | Idle | |
| `Stop`, `fullyIdle: false` | BackgroundWork | The direct analogue of CC's `stop_leaves_background_work`. |

**What stays partial (accepted by the 2026-12-01 grilling):** a **permission prompt** has no hook event. With yolo (the default) there are none. With the no-yolo setting, a permission wait reads as Running, not AwaitingInput.

**Rejected alternatives:**
- `agy acp`: the Agent Client Protocol is stdio JSON-RPC for *driving* the agent as an editor. It would replace the interactive TUI, which contradicts "the left half is a real PTY terminal".
- `--log-file` / `cli.log`: unstructured, so reading it is scraping (Core Principle 2).
- `transcript.jsonl`: a persistence format, not a state channel.

### Q2. The seam → parameterize the spawn; do NOT add a second `CcSession` impl

**Fact (codebase survey, HIGH):** `CcSession` is used polymorphically (`Box<dyn CcSession>` in `RegisteredSession`). Its two impls answer **where the process runs**: `PtyCcSession` (a local PTY) and `RemoteCcSession` (`ssh -tt` + tmux). **What runs** is decided by parameters: `build_cc_argv(mode, model, resume)` over `const CC_CMD = "claude"`, the spawn env from `cc_spawn_env` + `resolve_profile_spawn_env`, and the env-removal list `CC_SPAWN_ENV_REMOVE`. F-b profiles vary the spawn through parameters alone (`CLAUDE_CONFIG_DIR`).

**Recommendation (HIGH):** add an **agent axis as a parameter**, not an impl:
- an `Agent { Claude, Agy }` enum resolved in `SessionRegistry::spawn`;
- a per-agent argv builder (`claude [--permission-mode …] [--model …] [--continue]` vs. `agy [--dangerously-skip-permissions] [--continue]`; ⚠️ superseded: `agy` uses `--conversation=<id>`, see Q5);
- a per-agent `exit_command` (`PtyCcSession` types it before the SIGHUP→SIGKILL teardown), not-found message (`CC_NOT_FOUND_MSG` / `classify_spawn_error`) and env-removal list.

A second impl would duplicate the PTY/teardown machinery to vary three strings. The existing seam already says impl = *where*, parameters = *what*. Remote stays an impl and is out of scope for `agy`.

**Permission mapping:** the app-global yolo is now `CcPermissionMode::BypassPermissions` (`--permission-mode bypassPermissions`), read via `read_cc_permission_mode`. For `agy`, BypassPermissions → `--dangerously-skip-permissions`. Any other mode → no flag (`agy`'s own default `--mode auto`). Arch confirms the exact map.

### Q3. Close / quit / respawn guards → unchanged code; correct as long as the hook is installed

**Fact (HIGH):** all three guards key on `isActiveState` (running / awaiting_input / background_work) or `readyToRespawn`. Once `agy` events arrive they work unchanged. **Risk:** if the `agy` hook is missing or broken, the workspace stays `unknown`. Close and quit then never confirm, which is consistent with "act only on reported states" but silent. `readyToRespawn` only matters for drive mode, which is absent on `agy`.

### Q4. GUI-PATH and env

**Fact (HIGH):** `env_path::apply_login_path_to_process` sets the process-wide `PATH` from the login shell at `.setup()`. `agy` resolves on the login PATH here (`~/.local/bin/agy`), so no per-spawn PATH hack is needed. `CC_SPAWN_ENV_REMOVE` (`CLAUDE_CONFIG_DIR`, `CLAUDESK_DRIVE_MODE`) is harmless for `agy` and can be reused. ⚠️ This must still be smoke-tested from an installed `.app` launched from Finder (the standing `verify-self-tiers` rule).

### Q5. `--continue` → scoped per directory (confirmed); the transcript guard needs an `agy` variant

> ⚠️ **REFUTED by M19 WP1 P3 (2026-12-01).** In a directory with **no** cache key, `agy -c` resumed the conversation of an **ancestor** directory (`$HOME`) and then wrote a key binding the project to it. The docs' "repository or subdirectory" scoping is an ancestor match, not an exact one. **As designed now:** `--conversation=<id>` from the EXACT key only, never `-c` → `arch/agent-clis.md` §D. The text below is kept as the pre-probe record.

**Fact (official docs, `antigravity.google/docs/cli/conversations`, HIGH; confirmed locally):** `agy` scopes conversation history to the launch directory. `agy -c` resumes the most recent conversation **for the current directory**, from `~/.gemini/antigravity-cli/cache/last_conversations.json`, a map from absolute workspace path to conversation ID. The file on this machine is keyed exactly that way. A third-party guide claiming that `-c` is global contradicts the docs and the local file, so it was disregarded. `--conversation <id>` is not needed.

**Gap:** `build_cc_argv`'s `--continue` path runs `guard_continue_against_transcripts` (`transcript::has_any_transcript` under `~/.claude`), which is Claude-specific. The `agy` equivalent checks `last_conversations.json` for the project's absolute path. The unclean-exit flag (`session_state`, `resolve_resume_arm`, `markSessionClean`) is agent-neutral and reusable.

### Q6. Standing guards that must learn the agent axis

- **`workspaceSurfaces(projectPath)`** takes only the path key (`ssh://` → REMOTE, else LOCAL) and has no row data. It needs an agent input and an `AGY` frozen object: LOCAL minus `supervisor` and `turnJump`. The Rust mirror is `src-tauri/src/workspace_surfaces/`.
- **`isWorkflowApplicable(gate, profile, host)`** and its Rust mirror `workflow_applicable` must return false for an `agy` row, whatever the gate says. That is a fourth input, or a fold into the existing inputs; arch decides.
- **The OFF-invariant guard** (`offInvariantGuard.test.ts`, 6 arms / 11 subjects) proves that no workflow surface registers with the gate OFF. M19 needs the complementary proof: **no workflow surface on an `agy` row with the gate ON**. The picker row's `cellLines` (the model line, the drive-mode line) is the main subject.
- **Picker row:** the per-project values are stacked lines in `ProjectModelCell.tsx`, fed from `recents` props (per-row IPC is banned, as `driveModeIpc.test.ts` pins). The model line is hidden on `agy` rows.
- **`projects.json`:** a new `agent?: String` field, stored as an unvalidated string (the `profile` precedent), with `#[serde(default, skip_serializing_if = "Option::is_none")]`. An invariant in `check_remote_invariants` makes `agy` and `remote` mutually exclusive, and arch decides about `agy` and a non-default profile. ⚠️ The drive-mode `<select>` exception does not carry over: an unknown agent value should read as Claude (fail safe), never fail serde.

## Recommended Stack

- **No new dependency.** `agy`'s hooks fire a shell command. Claudesk deploys a second hook script, `claudesk-agy-hook.pl` / `claudesk-agy-hook-dev.pl` (Perl, like the existing `claudesk-hook.pl`, so no new runtime), which reads `agy`'s stdin JSON and writes **one newline-delimited JSON line** to the existing `hook.sock`.
- **Translation lives in Rust, not in the script.** The script forwards the raw `agy` event name plus `cwd`, `conversationId`, `fullyIdle`, the tool name, and an **`agent: "agy"` discriminator**. `status_broadcaster::event_to_state` gets an `agy` arm. Mapping `agy` events onto CC's names inside the script would be simpler on the socket, but it would make `agy` events indistinguishable from CC's downstream (see R-6).
- **The hook installer** gets an `agy` target: merge a named `claudesk` / `claudesk-dev` entry into `~/.gemini/config/hooks.json`, creating the file if absent. It runs only when `agy` is on PATH.

## Trade-offs

- **Parameterized spawn vs. a second `CcSession` impl:** reuses the PTY, teardown, unclean flag and registry, vs. an `Agent` match in a few places in `cc_session`. The impl boundary stays "where it runs".
- **Raw `agy` events + an `agent` field vs. translating to CC names in the script:** the type tells `agy` and CC events apart (time analytics, turn markers), vs. one more `event_to_state` arm.
- **A global `~/.gemini/config/hooks.json` entry vs. a per-launch `--settings` JSON:** `--settings` is never saved, but the docs say hooks are not loaded from settings, so the global file is the only official path. The cost: Claudesk writes into another tool's config, as it already does with `~/.claude/settings.json`.

## Risks

- **R-1 — The global hooks file is shared with the Antigravity App and IDE** (all read `~/.gemini/config/hooks.json`). Without a filter, an App session in the same directory would drive the workspace's dot. Mitigation: the spawn sets a marker env var and the script exits silently without it. **Known-unknown:** does `agy` pass its environment to hook commands? Probe it; the fallback is filtering on `transcriptPath` under `~/.gemini/antigravity-cli/`.
- **R-2 — A stuck purple.** If a background task finishes after `Stop{fullyIdle:false}`, does `agy` fire a second `Stop{fullyIdle:true}`? The docs don't say. Probe it; if not, BackgroundWork may stay lit until the next turn.
- **R-3 — The `Stop` hook's output contract.** `decision` is documented as **required**, and `"continue"` re-enters the loop. The script must always print a no-op (`{"decision":""}`) and must never block. It must exit fast (well under the 30 s default; set a short `timeout`).
- **R-4 — `agy`'s exit command for `PtyCcSession::kill` is unknown.** CC uses `/exit`; `agy` may use `/exit` or `/quit`. Probe it. A wrong string only degrades to the SIGHUP path, but it could leave the unclean flag set.
- **R-5 — The hook file is a protected path.** `agy` treats `hooks.json` as sensitive (`agy` itself won't edit it without approval). Claudesk writes it from outside `agy`, so this is not a blocker, but the installer must merge and must never clobber the user's own named hooks.
- **R-6 — ⚠️ Time analytics would ingest `agy` events.** `time_store` captures every hook event machine-wide (`time-tracking-capture-is-machine-global`). Without the `agent` discriminator and an explicit exclusion, `agy` turns would be logged as CC sessions. This is new scope; it belongs under "Guards learn the agent axis".
- **R-7 — `agy` version drift.** The hook schema has changed recently (`hookEventName` and `cwd` were added to payloads only in a recent release). Gate on a minimum version, or tolerate missing fields.
- **R-8 — The Prompt panel (F-a) sends with bracketed paste.** Whether `agy`'s TUI accepts bracketed paste is unprobed. Arch decides whether the Prompt panel is IN for `agy` (the vision lists the right-half IDE as IN).

## Probe list for the first WP (feeds arch)

1. A sandbox-safe hook capture: a throwaway `hooks.json` entry that logs stdin plus `env` to a file, against a scratch dir (`../claudesk-scratch/`). Confirm the event order across a turn, an `ask_question`, a background task and its completion (R-2), and env inheritance (R-1). ⚠️ This writes `~/.gemini/config/hooks.json`: back it up and restore it, or use a disposable named entry that is removed afterwards.
2. The `agy` exit command (R-4) and bracketed-paste acceptance (R-8).
3. `agy -c` in a directory with no cache entry: does it start fresh or error?

## References

- Antigravity docs, Hooks: https://antigravity.google/docs/hooks (fetched as `hooks.md`; events, schema, payloads, `Stop.fullyIdle`, config paths)
- Antigravity docs, Hooks (CLI tab): https://antigravity.google/docs/hooks?tab=cli
- Gemini API docs, Agent hooks: https://ai.google.dev/gemini-api/docs/agent-hooks
- Antigravity docs, Managing conversations: https://antigravity.google/docs/cli/conversations (directory scoping)
- Antigravity docs, Resume command: https://antigravity.google/docs/cli/commands/resume
- Community guide (path disagreement, disregarded on paths): https://medium.com/google-cloud/a-developers-guide-to-agent-hooks-in-antigravity-cli-4c1440febd11
- Third-party claim that `-c` is global (contradicted by the docs and local data): https://www.codeagentswarm.com/en/guides/antigravity-cli-conversation-history
- Forum, hooks CLI-only on some builds: https://discuss.ai.google.dev/t/do-antigravity-ide-2-0-actually-execute-plugin-hooks-pretooluse-posttooluse-or-is-that-cli-only-right-now/176814
- Local: `agy --help`, `agy changelog` (1.5.21), `~/.gemini/antigravity-cli/cache/last_conversations.json`
- Codebase: `cc_session/` (`build_cc_argv`, `PtyCcSession`, `SessionRegistry::spawn`), `config_store/` (`Project`), `src/state/workspaceSurfaces.ts`, `src/state/workflowApplicable.ts`, `offInvariantGuard.test.ts`, `status_broadcaster::event_to_state`, `hook_install::commands`
