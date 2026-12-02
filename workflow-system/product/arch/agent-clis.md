---
updated: 2026-12-02  # M19 WP4 as-built: §A unknown→Claude + profile reset, §B RegisteredSession.agent + cc_inject purpose, §E/§F/§G as built; was: WP1 probe outcomes
---

# Agent CLIs: the agent axis (M19)

⏳ **DESIGNED at `/product-arch` (2026-12-01), NOT BUILT.** This file covers what lets a local workspace run a CLI other than `claude` in its left half. The first such CLI is Google's Antigravity CLI, `agy`, at the **basic tier** (vision → "A second agent CLI"; prior `cc-first-other-agents-basic`). Inputs: `research.md` (2026-12-01; findings Q1–Q6, risks R-1–R-8). Each section names its probe dependency. ⚠️ Where a WP's as-built note disagrees with the design text, the as-built note wins.

**Scope (YAGNI):** one extra agent (`agy`), **local** workspaces only. Nothing CC-specific is generalized. The axis is shaped so that a third basic-tier CLI is one more enum arm, but **no third CLI is designed here**.

## §A. The agent axis and the row field

- **One enum, two mirrors.** Rust has `Agent { Claude, Agy }` (a new `agent` module, or inside `config_store`; the WBS decides). TS has `type Agent = "claude" | "agy"`. Like `workflow_applicable`, the two are documented mirrors that change together.
- **`projects.json`** gets `agent?: String` on `Project`, with `#[serde(default, skip_serializing_if = "Option::is_none")]`. It is stored as an **unvalidated string** (the `profile` precedent), so an unknown value can never fail serde and take the whole list down. ⚠️ Do **not** copy the drive mode's closed-set `<select>`-at-the-type rule into the *storage* type. **Read rule:** absent → `Claude`. A present but unknown value → **refuse the open and say which value** (the profile rule: never silently run a different agent than the row names). This makes the row-level behavior for existing projects byte-identical: no field means Claude Code, exactly as today.
- **Invariants** (extend `check_remote_invariants`, and enforce them in the setter): `agy` ∧ `remote` → rejected. `agy` ∧ a non-default `profile` → rejected, because profiles are `CLAUDE_CONFIG_DIR`, which only CC reads. The picker never offers the combination.
- **The capability table is the ONE funnel for "does this agent get X".** `agentCaps(agent)` in TS, `agent_caps(agent)` in Rust: `{ workflow, modelOverride, sessionRestoreSignal, turnMarkers, timeAnalytics, supervisor, remote, profiles }`. All are true for Claude and false for `agy`. Every call site asks the table and never matches on the agent value directly; a caller-side guard (§F) pins this. *Why a table and not ad-hoc `agent === "agy"` checks:* the recurring defect shape here is "a correct mechanism behind a caller that does not honor it" (arch.md → Verification method). One funnel is the structural fix.
- **⚙️ As built (WP2, 2026-12-02):** Rust lives in a new top-level `src-tauri/src/agent/` module (not under `config_store`, because spawn, status, time analytics and surfaces all ask it); TS in `src/state/agentCaps.ts`. The caps are two struct literals, `CLAUDE_CAPS` / `AGY_CAPS`, which `agentCaps.test.ts` parses and compares to the TS table (a tripwire, not codegen). The typed refusal is `ConfigError::UnknownAgent(value)`, returned by `Project::agent()` / `read_project_agent` (no record or no key → Claude). The invariants live in `check_agent_invariants` and go **through the caps** (`!caps.remote` on a remote row, `!caps.profiles` with a non-default profile), never a match on the agent. They are called from `check_remote_invariants` (which also rejects an **unknown** agent on a remote row: fail closed) and from both setters, before the write. `set_project_agent` stores Claude as an **absent key** (through `Agent::to_stored`; the read side is `Agent::from_stored`, WP3 Phase 1), so switching back restores the pre-M19 row byte for byte. `project_set_agent` (IPC) **clears the row's unclean-exit flag on a change** (the F-b A.11 profile rule): the flag belongs to the previous agent's session.

- **⚙️ REVERSED at WP4 (operator, Phase 2 verify-human, 2026-12-02):** (1) **an UNKNOWN stored agent reads as Claude Code** everywhere (Rust `Agent::from_stored(..) -> Agent`, `Project::agent() -> Agent`, TS `readAgent(..): Agent`); the open is no longer refused and `UnknownAgentWire` is gone. `ConfigError::UnknownAgent` survives only as the SETTER's input refusal (`project_set_agent` still parses strictly). (2) **The agent is the row's root choice:** `set_project_agent` with an agent lacking the `profiles` cap RESETS the row's profile to the default in the same write instead of refusing it (the remote invariant still refuses). Priors: `a-choice-that-decides-relevance-leads-and-resets-its-dependents`. `Agent::for_absent_key()` gives the remote paths (no row) the funnel's agent input; it is only correct where §A already guarantees a `remote`-capable agent.

## §B. Spawn (`cc_session/`): a parameter, not a second `CcSession` impl

**Decision (from research Q2):** the `CcSession` impls stay **"where the process runs"** (`PtyCcSession` local, `RemoteCcSession` ssh+tmux). **"What runs" is a parameter.** No `AgyCcSession`.

- **`SessionRegistry::spawn`** reads the row's agent first. For `agy` it skips the profile, the model and the drive-mode env resolution. Those caps are false, so no flag or env can reach `agy` by accident. `SpawnTarget::Remote` with `agy` is unreachable by the invariant in §A, and is asserted.
- **`build_cc_argv` becomes `build_agent_argv(agent, mode, model, resume: ResumeArg)`**, where `ResumeArg` is `None | Continue | Conversation(id)`. Claude uses `Continue`, `agy` uses `Conversation(id)` (§D), and the type makes `agy` + `Continue` unrepresentable at the call site. `CC_CMD` is joined by the `agy` binary name. ⚠️ **As built at WP2:** the caller guard (§F) confines the `agy` value to the `agent/` module, so the binary name and the exit command are **methods on `Agent`** there (e.g. `Agent::binary()`), not an `AGY_CMD` const in `cc_session/`.
  - Claude: unchanged, `claude [--permission-mode <m>] [--model <m>] [--continue]`. A characterization test pins the Claude argv **byte-identical** before and after the refactor.
  - Agy: `agy [--dangerously-skip-permissions] [--conversation=<id>]`. ⚠️ **Never `--continue` / `-c`** (WP1 P3, §D). The flag appears **iff** the app-global `CcPermissionMode` is `BypassPermissions` (the yolo default). Any other mode adds no flag, which leaves `agy`'s own default `--mode auto`. `model` is ignored by construction (`modelOverride` cap false).
- **Per-agent spawn constants:** the `exit_command` typed before the SIGHUP→SIGKILL teardown (Claude `/exit`; **`agy` `/exit` too**, ✅ WP1 P2: `/exit` + `\r` exits 0); the not-found message (`classify_spawn_error`); and the env-removal list (reuse `CC_SPAWN_ENV_REMOVE`).
- **Spawn env for `agy`:** `color_tty_env()` plus the §C marker `CLAUDESK_AGY_SOCK=<this app's hook.sock>`. Never `CLAUDESK_DRIVE_MODE` (the workflow cap is false) and never `CLAUDE_CONFIG_DIR`.
- **PATH:** nothing new. `env_path::apply_login_path_to_process` already puts `agy` on the process PATH. ⚠️ An installed-`.app` Finder-launch smoke test is mandatory (foundations: GUI-PATH).
- **`RegisteredSession`** gains `agent`, so per-session commands (`cc_kill`, `cc_inject`) can consult the caps.
- **Missing binary:** an `agy` row whose `agy` is not on PATH **refuses the open with the not-found message**. It never falls back to `claude`.
- **⚙️ As built (WP3 Phase 2, 2026-12-02):** per-agent spawn data is an `AgentCli` descriptor in `agent/` (`Agent::cli()`): `binary`, `exit_command`, `not_found`, `permission: PermissionFlag::{ModeValue, BypassOnly(flag)}`, `resume: ResumeFlag::{Continue, ConversationId { flag_prefix, cache_from_home }}`, `hook_socket_env`. `cc_session` reads those **properties** and never compares agents (the funnel guard). `build_agent_argv(agent, mode, model, &ResumeArg)` drops the model unless `caps.model_override`, and a resume the agent does not speak spawns fresh (so `Continue` can never reach `agy`). `resolve_agent_spawn_env` applies the `workflow` cap itself: the gate and mode reads are closures, never called for `agy`. `SessionRegistry::spawn` runs `resolve_spawn_agent` (an unreadable list → the absent-key agent, like the profile read; an unknown value → `CcError::Agent` naming it) and `check_agent_target` (no `remote` cap on a remote target → `CcError::Agent`) **before** the remote cap count, the profile and the unclean consume. An agent with `PermissionFlag::BypassOnly` records `SpawnPermission::NoStart`, so `bypass_prompt`'s CC-only logic never applies to it. The login shell got its own not-found message (it used to say "Claude Code was not found"). Claude's spawn is pinned by `cc_session/claude_spawn_golden.{rs,txt}` (864 input combinations, blessed before the refactor, byte-identical after). **Teardown timing is per agent** (O7 back-loop): `AgentCli.exit_window` / `hup_grace` feed an `ExitSpec` and each `PtyCcSession`'s `kill_timing`. Claude keeps 500/300 ms; `agy` gets 1500/1000 ms, because its measured shutdowns (`/exit` 303–589 ms standalone, up to 1112 ms in-app; SIGHUP 352–563 ms) outlast Claude's windows. ✅ `RegisteredSession.agent` landed at WP4 (see the WP4 note below).
- **⚙️ As built (WP4, 2026-12-02):** `RegisteredSession.agent: Option<Agent>` — the spawn's resolved agent, `None` for the login-shell pane (no agent, so no caps apply); `SessionRegistry::agent_of`. **`cc_inject(session_id, data, purpose)`** with `InjectPurpose { Core, Workflow }` (wire `"core"` / `"workflow"`): `inject_bytes` refuses a `Workflow` injection into a session whose agent lacks the `workflow` cap BEFORE any prepare or write ("This agent has no workflow commands, so nothing was sent."). `core` is reserved for stock input every agent accepts: the Prompt panel and the `clear` button (`injectionFunnelGuard` pins both; the frontend default is `"workflow"`, so a forgotten caller fails closed). `resolve_spawn_agent` is infallible since the §A reversal. `transcript_tail` withholds the transcript of a session whose agent lacks the `supervisor` cap (`transcript::commands::session_supervisable`).

## §C. Status: `agy` hooks into the existing socket

**Channel (research Q1):** `agy`'s official command hooks, registered in the **global** `~/.gemini/config/hooks.json`. ⚠️ Not `.agents/hooks.json` (a per-repo file, Core Principle 5), and not `antigravity-cli/settings.json` (hooks there are not loaded).

**Registration (`hook_install/`, new `agy` target).**
- Claudesk owns exactly **one named entry**, `claudesk` for prod and `claudesk-dev` for dev. The name derives from the running identifier, like `script_basename`, so it is one source of truth.
- Events: `PreInvocation`; `PreToolUse` and `PostToolUse` with matcher `^ask_question$`; and `Stop`. Each runs `CLAUDESK_HOOK_SOCK=<sock> /usr/bin/perl <claudesk-agy-hook[-dev].pl>` with a short `timeout` (5 s).
- **The merge is non-destructive.** Read the file, replace or insert only Claudesk's own named entry, and write atomically (tmp + rename). If the file exists but is **not valid JSON**, refuse the install and log it; never clobber it. Uninstall removes only Claudesk's own name (arch.md: "Never delete a hook you did not install").
- Install runs at launch **only when `agy` is on PATH**, and is idempotent. A missing `~/.gemini/config/` is created.

**The script (`resources/claudesk-agy-hook.pl`, Perl like the CC hook; no new runtime).**
1. Read the stdin JSON.
2. **Ownership filter (R-1).** Forward only if `$ENV{CLAUDESK_AGY_SOCK}` equals `$ENV{CLAUDESK_HOOK_SOCK}`. The first comes from the spawn env (§B), the second from the hook command line. This drops events from the Antigravity App and IDE (which share the global file), from an `agy` the operator ran in an outside terminal, and from the *other* identity (a dev-spawned session never reaches prod, and vice versa). ✅ **WP1 P1 CONFIRMED:** the spawn env reaches every hook command (all six event types). The `transcriptPath` fallback is not needed.
3. Write one NDJSON line to the socket: `{ agent: "agy", hook_event_name: <raw agy name>, cwd, session_id: conversationId, tool_name?, fully_idle?, timestamp }`.
4. **Print the no-op FIRST, flush, then forward (R-3, R-9), and always exit 0.**
   - `PreToolUse`: `{"decision":"allow"}`. ⚠️ **WP1 P1 REFUTED the earlier `{}`**: `{}` *denies* the tool call. Empty stdout allows, but `allow` is explicit.
   - `Stop`: `{"decision":""}`, because `"continue"` would re-enter the loop. Stop fails open anyway.
   - Everything else: `{}` (the documented `PostToolUse` contract).
   - The socket write uses a short send timeout, and a failure is swallowed.

   **⚠️ R-9 (NEW, WP1): a `PreToolUse` hook fails CLOSED.** Exit ≠ 0 and timeout both **deny** the tool call. The hook is **global**, so it runs for every `agy` session on the machine, inside Claudesk or not. Mitigations:
   - **the matcher stays `^ask_question$`** (never `.*`), so the blast radius is one tool;
   - print `allow` before any other work;
   - `perl` startup only, with no module loads beyond core;
   - the script stays at its app-data path (it survives app deletion, so a leftover entry still prints `allow`);
   - Uninstall removes the entry.

   **WP6 must probe** whether `agy` runs hook commands through a shell. If it does, wrap the command as `… || true`, so a missing or crashing script yields empty stdout + exit 0 = allow. **Decision rule:** if WP6 cannot make the `PreToolUse` path fail-open for a missing or crashing script, drop the `PreToolUse`/`PostToolUse` entries. AwaitingInput is then unreported (the partial dot accepted at grilling); never ship a fail-closed machine-wide dependency silently. **Operator ruling (WP1 verify-human, 2026-12-01): KEEP for now; may pivot at WP6 once it is proven or rejected.** The operator's **floor** if it is dropped: at least **two states**. Idle (the idle color) covers *"returned to user input"*. Running (amber, the existing running color unless an `agy`-matching hue is chosen at WP4/WP6) covers *"busy / reasoning / waiting for a tool call to return"*. Both come from `PreInvocation` / `Stop` alone, with no `PreToolUse` dependency.
5. **`hooks.json` is read at `agy` SESSION START only** (✅ WP1: a session started before the file existed loaded 0 hooks and never reloaded). The installer runs at Claudesk launch, before any `agy` spawn. An `agy` session started before the install has no dot until it restarts.

**Backend.**
- `HookEvent` gains `agent: Option<String>` and `fully_idle: Option<bool>`. A line without `agent` is a CC event, so every existing path is unchanged.
- **`status_broadcaster::event_to_state` gets an agy arm, keyed on `agent == "agy"` and checked FIRST:**

| raw `agy` event | state |
|---|---|
| `PreInvocation` | Running |
| `PreToolUse` (`ask_question`) | AwaitingInput |
| `PostToolUse` (`ask_question`) | Running |
| `Stop`, `fully_idle: true` | Idle |
| `Stop`, `fully_idle: false` | BackgroundWork |
| anything else | no update |

  ⚠️ An `agy` line must **never** fall through to the CC arms. CC's `Notification` fallback ("unlisted → AwaitingInput") is exactly the wrong default for a foreign vocabulary. The CC arms are untouched.
- **Routing is agent-matched.** `WorkspaceRegistry::resolve` keeps its `(origin, cwd)` key **and** requires that the workspace's registered agent equals the event's agent (`None` means Claude). That stops a CC event at the same `cwd` from driving an `agy` dot, and vice versa. `workspace_register` therefore takes the agent.
- **Turn markers:** `event_is_turn_start` and `event_is_turn_end` return **false** for any `agy` event (the `turnMarkers` cap is false).
- **What stays partial (accepted, grilling 2026-12-01):** a permission prompt has no hook event. With the no-yolo setting, an `agy` permission wait reads as **Running**. The attention overlay is workflow-only and absent.
- ✅ **WP1 P1 (R-2) CONFIRMED:** background completion fires `PostToolUse(run_command)`, the agent **wakes** (`PreInvocation` … `PostInvocation`), and then `Stop{fully_idle:true}`. So BackgroundWork → a brief Running → Idle. Note that an async command's `PostToolUse` arrives at **completion**, not at turn time, and a **denied** tool fires no `PostToolUse`.

## §D. Resume: the unclean flag is reused; the guard is per agent

- **The unclean-exit flag** (`session_state`, `key_for()`, `resolve_resume_arm`, `markSessionClean`) is agent-neutral and is **reused unchanged**. "Every read/write goes through `key_for()`" still holds.
- **Resume for `agy` uses `--conversation=<id>`, never `-c`** (⚠️ **WP1 P3 REFUTED** research Q5's "`-c` is directory-scoped"). In a directory with **no** cache key, `agy -c` resumed the conversation of the **nearest ancestor directory that has one** (`$HOME` in the probe), and it then **wrote a cache key** binding the project to that unrelated conversation.
  - Claude: unchanged (`transcript::has_any_transcript` + `--continue`).
  - Agy: read `~/.gemini/antigravity-cli/cache/last_conversations.json`. **Only an EXACT key for the project directory itself** counts (its real path, or its path as the row writes it: see below): never an ancestor match, never a prefix. Its value becomes `--conversation=<id>`. No exact key, or an unreadable file, means **no resume flag** (a fresh session). ⚠️ **What this does and does not guarantee:** Claudesk never *introduces* an ancestor's conversation. But an exact key written by an `agy -c` the operator ran **outside** Claudesk in the project dir may already be bound to an ancestor's conversation (P3 showed `-c` writes that key), and Claudesk trusts it. That is accepted as the operator's own action. ✅ **Checked live at WP3 Phase 3:** `agy` (a Go binary) keys the cache by Go's `os.Getwd`: **`$PWD` when it names the cwd, else the physical path.** A Claudesk spawn sets the cwd, never `PWD`, so the child inherits the app's own `$PWD` (another directory) and keys the REAL path; a spawn with `PWD=<symlink to the dir>` (what `cd <symlink> && agy` does) keyed the SYMLINK path. So the lookup tries both exact keys for the directory itself, the real path (`canonicalize`) first, then the row's path as written. Never an ancestor. (The first reading, "agy keys by `getcwd()`", was overstated: the verify-self runner caught it, and a PWD-symlink probe confirmed it.) ⚙️ **As built (WP3 Phase 3):** `cc_session::exact_conversation_id` / `agent_conversation_id` (the cache path is `ResumeFlag::ConversationId { cache_from_home }` in `agent/`), `resolve_agent_resume` after `resolve_resume_arm`, and `announce::announce_actions_with` (the continue arm needs the flag AND the exact key, so the label never promises a resume the click would not perform). Live: crash → relaunch → `↻ continue` → `agy … --conversation=<the exact-key id>`, the prior conversation restored.
  - This makes the argv carry the id explicitly. There is no check-then-`-c` race, and `-c`'s ancestor fallback is unreachable from Claudesk.
- **The second signal (`.session.md` → `/session-restore`) does not exist for `agy`** (cap `sessionRestoreSignal` false). `announce::announce_actions` consults the caps: an `agy` row announces only the resume arm (`--conversation=<id>`), or nothing.

## §E. Surfaces: `workspaceSurfaces` and the workflow funnel learn the agent

- **`workspaceSurfaces(projectPath, agent)`**, in TS and in its Rust mirror `workspace_surfaces/`, gains an `agent` input and a third frozen object, **`AGY`**. It is LOCAL with `supervisor: false` and `turnJump: false`. Editor, diff, terminal, file tree, finder, project search, the Sublime buttons, Reveal in Finder, default-app and `fsWatch` stay **in**. The open workspace carries its agent from the row at open time, so no IPC per render.
- **The Prompt panel (F-a) is IN for `agy`** (✅ WP1 P2: `agy` enables `?2004h`, and a two-line bracketed paste then `\r` arrives as ONE prompt). `cc_inject`'s bracketed-paste path is reused. ⚠️ Slash-command buttons stay absent (workflow cap false).
- **`workflow_applicable` gets the agent as its FOURTH input:** `isWorkflowApplicable(gate, profile, host, agent)` and Rust `workflow_applicable(gate, profile_ref, HostInput, agent)`, with `agent_caps(agent).workflow` ANDed in. This follows M18's precedent ("a host's presence enters through the funnel's input, never a per-site flag"). Every gated workflow surface (docs, drive mode, the skill row, Recycle, the supervisor, the absent-host note) then disappears for `agy` **through the existing funnel**, with no per-site change. `workflowApplicableGuard.test.ts` keeps requiring the wrapper.
- **The model override** is hidden on `agy` rows via `agentCaps(agent).modelOverride` in `ProjectModelCell`.
- **⚙️ As built (WP4, 2026-12-02):** the open workspace carries its agent as **`Workspace.agent`**, set from the row at open time and threaded through the picker's `onOpen` chain (`pickerOnOpenArity.test.ts` pins `agent` at every link). A per-workspace IPC read was tried and reverted: it cost a CC workspace its turn jump on first paint. `workspaceSurfaces(path, agent)` takes the agent as a REQUIRED argument; `undefined` (a site holding no agent: launchers, `fsWatch` reads) closes only the CC-tier fields. The Rust side has no `workspace_surfaces` object: its mirror of `supervisor: false` is the `transcript_tail` withhold, and the workflow side is `cc_inject`'s gate (§B). `isWorkflowHostBlocked` takes the agent too; the remote Rust callers pass `Agent::for_absent_key()`.

## §F. Guards (new and amended)

- **The OFF-invariant guard is unchanged: 6 arms / 11 subjects.** M19 adds **no workflow surface**, so it owns **no seventh arm**. ⚠️ Do not count M19's guard as an arm.
- **NEW `agentTierGuard`** (complementary, gate **ON**). For an `agy` row or workspace with the workflow gate on: `isWorkflowApplicable` is false; the picker row's `cellLines` contain no model or drive-mode line; `showSkillButtons` / `showRecycleButton` / the supervisor readout are false; and `workspaceSurfaces(…,"agy")` has `supervisor` and `turnJump` false. **Mutation-prove each subject individually** (flip each cap alone; arch.md: probe each arm individually).
- **Caller guard for the caps table** (`src/state/__tests__/agentCapsFunnelGuard.test.ts`). ⚙️ **As built it is CONFINEMENT, not "no comparison"**, because a comparison-form predicate can never be complete (`===`, `switch`, `includes`, a keyed lookup; in Rust `==`, `matches!`, a match arm, `if let`). **Both agents are confined** (WP3 Phase 1; WP2 banned only the `agy` side and called that complete, but with two agents `!= Agent::Claude` means "is agy", and `config_store` already used that shape). Outside `src/state/agentCaps.ts` no production TS file may contain either wire value as a string, template or JSX-text literal, or reference `AGENT_AGY` / `AGENT_CLAUDE` (TypeScript parser, so comments never count). Outside `src-tauri/src/agent/` no production Rust may contain the `agy` literal (plain or raw) or the identifiers `Agy` / `Claude` / `AGENT_AGY` / `AGENT_CLAUDE` / `AGY_CAPS` / `CLAUDE_CAPS` (identifiers searched with literal contents blanked; a small lexer strips comments; `#[cfg(test)]` items removed by brace matching). The absent-means-Claude storage rule therefore lives in the funnel: `Agent::from_stored` / `Agent::to_stored`. Test code is exempt. Every subject is mutation-proven in the test file and was planted once in a real file. ⚠️ **It is NOT a complete predicate**, and the guard header lists what it cannot see: comparing two `Agent` values, indexing or iterating `Agent::ALL` / `AGENTS`, and the Rust `"claude"` literal (left unbanned on purpose: the adjudicator and the remote preflight use it for non-agent reasons). **Consequence:** per-agent data that is not a capability (the binary name, the exit command, a display label, the `<select>` options) lives in the funnel modules too.
- **The Claude argv characterization test** (§B) and **the CC-unchanged positive control:** every existing test passes with no `agent` field present.
- **Time analytics exclusion (R-6, NEW SCOPE):** `time_store`'s ingest drops any event with `agent` set (`timeAnalytics` cap false), so `agy` turns are never recorded as CC sessions. A test feeds an `agy` line and asserts that no row is written. (Its record is in [time-analytics](time-analytics.md).)
- **⚙️ As built (WP4):** `agentTierGuard` lives at `src/components/workspace/__tests__/agentTierGuard.test.tsx` (beside the live-workspace harness), with pure, live-Workspace and live-picker-cell subjects and an assertion that the OFF-invariant is still 6 arms / 11 subjects. `workflowApplicableGuard` requires 4 arguments, the agent from a seam (`readAgent(…)`, a binding from it, `workspace.agent`, or the typed `workspaceAgent` prop).
- **Supervisor:** headless and keyed on turn-end. `agy` events never produce a turn-end (§C), and `workspaceSurfaces` gives `supervisor: false`. Both closures are asserted.

## §G. The picker cell

- **An agent line in `ProjectModelCell`** shows `agy` for `agy` rows. It is editable as a native `<select>` (closed set: claude / agy), shown **only when `agy` is available**.
- **Availability** is resolved once at launch (`which agy` on the captured login PATH, plus **minimum `agy` 1.5.4**, ✅ WP1 R-7: the release that added `hookEventName` / `cwd` / `toolCall.id` to hook input. ⚠️ All live evidence is from **1.5.21**: whether `Stop.fullyIdle` and the `ask_question` tool name exist at 1.5.4 was not checked, so WP6 confirms against the changelog or raises the minimum) and delivered **with the project list payload**. ⚠️ Never a per-row IPC (pinned by `driveModeIpc.test.ts`).
- A Claude row in a Claudesk without `agy` shows nothing new. An `agy` row whose `agy` disappeared still shows its agent line (read-only) so the refusal in §B is explainable.
- **⚙️ As built (WP4, 2026-12-02; operator rulings at Phase 2 verify-human):**
  - **Availability** is NOT on the `list_projects` payload: `agent/availability.rs` resolves it once per app run (`Availability::{Assumed, VersionAtLeast(1,5,4)}` on `AgentCli`; `<binary> --version` via `subprocess::run_captured`, 5 s, warmed on a worker after `env_path`), and the picker reads `agent_availability` ONCE per mount (the `listProfiles` precedent; operator-accepted deviation).
  - The agent line is the **FIRST** line of the cell (it decides which others exist), read-only while the project is open, absent on remote rows. Every offered agent is selectable (no disabled option); picking one without the `profiles` cap resets the profile (§A).
  - A switch that would **lose** something irreversible (a non-default profile, or the pending `↻ continue` the backend clears) asks first: `agentSwitchLosses` / `agentSwitchSpec` in `components/picker/agentLine.ts`, a `ConfirmModal` PORTALED to `<body>` in a fixed `.picker-dialog-layer`, Cancel focused and on Esc. A loss-free switch does not ask. Prior: `confirm-before-an-irreversible-loss`.
  - A committed switch folds into `recents` (`applyCommittedAgent`; the open path reads it) and drops the row's announcement. ⚠️ Backlogged MAJOR: it drops a `restore` announcement too (`SURFACE-2026-12-02-QUALITY-AGENT-SWITCH-DROPS-RESTORE-ANNOUNCEMENT`).

## §H. Probes (first WP) and what each one gates

| Probe | Question | Gates |
|---|---|---|
| **P1** | Live hook capture on a scratch dir (`../claudesk-scratch/`), using a disposable named entry in `~/.gemini/config/hooks.json`, removed afterwards and the file restored byte-identical: event order across a turn, an `ask_question`, a background task and its completion; **env inheritance** into hook commands; the payload field names on 1.5.21 | §C ownership filter (or its fallback), R-2 behavior, minimum version |
| **P2** | `agy`'s exit command; bracketed-paste acceptance | §B `exit_command` (✅ `/exit`); Prompt panel (✅ IN, §E) |
| **P3** | `agy -c` in a directory with no cache entry | whether the §D guard is load-bearing |

A probe that refutes a design line is a **P6 back-loop**: record it here and revise. It is never patched by scraping.

**✅ WP1 outcomes (2026-12-01, `agy` 1.5.21; evidence in `workflow-system/state/archive/m19-wp1-agy-probe.md` → "Probe results"):**
- P1 CONFIRMED: env inheritance (§C filter); the event order; `ask_question` → AwaitingInput; BackgroundWork clears (R-2).
- P1 REFUTED: `{}` as a `PreToolUse` no-op (it denies) → `{"decision":"allow"}`. NEW **R-9**: `PreToolUse` fails closed → §C point 4. NEW: `hooks.json` loads at session start only → §C point 5.
- P2 CONFIRMED: `/exit` and bracketed paste (Prompt panel IN).
- P3 REFUTED: `-c` falls back to an ancestor's conversation → §D uses `--conversation=<id>` from the exact key.
- R-7: minimum 1.5.4.
- Revised in place by the probe WP (each a technical correction within the designed shape; no product decision changed). The R-9 keep-or-drop rule was **ruled KEEP for now** at WP1 verify-human (§C point 4).
- **Still open for WP6:** whether hook commands run through a shell (decides the `|| true` wrapper).

## Data flow (M19)

```
picker row (agent: agy) ──open──▶ SessionRegistry::spawn
   └─ agent_caps(agy): no profile/model/drive-mode env
   └─ build_agent_argv → agy [--dangerously-skip-permissions] [--conversation=<exact-key id>?]
   └─ env + CLAUDESK_AGY_SOCK ──▶ PtyCcSession (PTY in project dir)
agy ──hook (global ~/.gemini/config/hooks.json, entry "claudesk[-dev]")──▶ claudesk-agy-hook.pl
   └─ owner filter (spawn env == command env) ──▶ hook.sock {agent:"agy", raw event}
hook_socket ─▶ status_broadcaster: agy arm FIRST → state ─▶ resolve(origin,cwd,agent) ─▶ 3 surfaces
          └─▶ time_store ingest: agent set → DROPPED
```
