---
stage: wbs
state: complete
updated: 2026-12-03
---

# WBS — Milestone 19: a second agent CLI, basic tier (`agy`)

**Scope:** Milestone 19 only (`roadmap.md` → "Milestone 19"). Design: [`arch/agent-clis.md`](arch/agent-clis.md) §A–§H. Evidence: `research.md` (2026-12-01). Later milestones are tracked in `roadmap.md`.

**Priors consulted:** `[PRIOR: cc-first-other-agents-basic]` (every WP adds a core-shell surface or makes a CC-only surface absent; none generalizes a CC feature). `[PRIOR: set-a-spawn-time-choice-where-the-spawn-is-chosen]` (WP4's picker agent line). Both agree with the common-sense default, so neither is a tie-break. `[PRIOR: a-workspace-is-its-cc-session]` (as amended 2026-12-01): the session path (WP3) ships before status (WP5–WP6), and status is never what holds the kind back.

**Standing rules for every WP here:** `pnpm verify:auto` is the gate. A guard is mutation-proven per subject. Any check that spawns or answers an `agy` session runs in `../claudesk-scratch/`. Anything touching PATH, env or spawn gets an installed-build check at WP7. Never touch the prod app or its listener.

---

### WP1: Probe — `agy` 1.5.21 behavior the design depends on ✅ SHIPPED 2026-12-01 (commit d797cd7; review refactor a411e36)
**Type:** probe
**Milestone:** M19 (before every build WP)
**Dependencies:** none
**Size:** S
**Learning objective:** confirm or refute the four probe-dependent design lines in `arch/agent-clis.md` §H.
**Timebox:** half a day
**Success criterion:** a results table in the WP's WIP, one row per probe, each with its raw evidence (captured stdin/env lines, pane reads). Each design line is marked CONFIRMED or REFUTED. A REFUTED line goes back to `/product-arch` (P6/P8 back-loop) before WP3.
**Tasks:**
- [x] 1.1 **P1 hook capture.**
  - Back up `~/.gemini/config/hooks.json`. Today it does not exist, so "restore" means delete it and confirm its absence.
  - Add a disposable named entry (`claudesk-probe`) on `PreInvocation`, `PostInvocation`, `PreToolUse`, `PostToolUse` and `Stop` that appends stdin plus `env` to a scratch log.
  - In `../claudesk-scratch/scratch-a`, drive one plain turn, one turn that makes `agy` call `ask_question`, and one turn that starts a background `run_command` and lets it finish.
  - Record: the event order; the field names on 1.5.21 (`hookEventName`, `cwd`, `conversationId`, `fullyIdle`, the tool-name field); **whether a spawn-env var reaches the hook (R-1)**; and **whether a second `Stop{fullyIdle:true}` fires when the background work ends (R-2)**.
  - Remove the entry and restore the file to its original state (absent).
- [x] 1.2 **P2 TUI behavior.** Find `agy`'s exit command (try `/exit`, then `/quit`; read the pane), and check whether a bracketed-paste payload (`\e[200~…\e[201~` + `\r`) lands as one prompt. Use the scratch dir.
- [x] 1.3 **P3** `agy -c` in a scratch dir with **no** `last_conversations.json` entry: does it start fresh, error, or pick another conversation?
- [x] 1.4 Record the minimum `agy` version (R-7): the version whose payload carries `hookEventName` + `cwd`, from `agy changelog`. Update `arch/agent-clis.md` §C/§E/§H with the outcomes.

**WP1 → WP2 rationale:** P1 decides the ownership-filter mechanism (env vs. the `transcriptPath` fallback) and whether BackgroundWork can clear. P2 decides `exit_command` and whether the Prompt panel is in. Learning these before any build WP means no data shape is built on an assumed payload.

---

### WP2: The agent axis: row field, invariants, and the `agent_caps` funnel ✅ SHIPPED 2026-12-02 (commit ae37719)
**Description:** `arch/agent-clis.md` §A, with no UI and no spawn change.
- `Agent { Claude, Agy }` in Rust and TS.
- `Project.agent?: String` (unvalidated storage string, with `serde(default, skip_serializing_if)`). The read rule: absent → Claude; unknown → a typed "unknown agent" refusal value.
- The `agy` ∧ remote and `agy` ∧ non-default-profile invariants in `check_remote_invariants` and the setter.
- `project_set_agent` / `read_agent`.
- `agent_caps` / `agentCaps`, all true for Claude and all false for `agy`.
- The TS `RecentProject` mirror.
**Milestone:** M19
**Dependencies:** WP1 (field names only if P1 changes them; otherwise independent)
**Size:** S
**Tasks:**
- [x] 2.1 The Rust enum, the field, the read rule, the invariants and the setter command, with unit tests including "a row with no `agent` round-trips byte-identical".
- [x] 2.2 The `agent_caps` / `agentCaps` tables, with TS↔Rust mirror tests.
- [x] 2.3 The **caller guard:** no source outside the caps modules compares an agent to the literal `"agy"`. Mutation-proven by planting one comparison.

**WP2 → WP3 rationale:** every later WP reads the caps. Building the funnel first means no call site is ever written with an ad-hoc agent check (the "correct mechanism, caller doesn't honor it" defect shape).

---

### WP3: The `agy` session: parameterized spawn, teardown, and resume ✅ SHIPPED 2026-12-02 (commit 92aea81)
**Description:** `arch/agent-clis.md` §B + §D.
- ⚠️ **First, from WP2's review (MAJOR, backlog `SURFACE-2026-12-02-QUALITY-AGENT-GUARD-BANS-ONLY-THE-NON-CLAUDE-SIDE`):** the caller guard bans only the `agy` side, so `!= Agent::Claude` slips past it. Before writing spawn call sites, move the absent-means-Claude encoding into `agent/` (`Agent::from_stored` / `to_stored`) and ban `Agent::Claude` / `AGENT_CLAUDE` comparisons outside the funnel (mutation-proven). Per-agent spawn data (binary name, exit command) are `Agent` methods (WP2 ruling: confinement).
- `build_cc_argv` → `build_agent_argv(agent, mode, model, resume: ResumeArg)`. Agy: `[--dangerously-skip-permissions iff BypassPermissions] [--conversation=<id>]`, **never `--continue`** (arch §B/§D).
- Per-agent `exit_command` (`/exit` for both, WP1 P2), not-found message and env-removal list. The spawn env carries `CLAUDESK_AGY_SOCK` (env inheritance confirmed, WP1 P1).
- `RegisteredSession.agent`. ⏳ **Moved to WP4** at WP3 build: it has no reader until WP4's `cc_inject` caps gate, and an unread field fails `clippy -D warnings`.
- Refuse the open on an unknown agent, a missing `agy` or a forbidden combination. Never fall back to `claude`.
- The per-agent resume: ⚠️ for `agy`, `--conversation=<id>` from the **exact** canonical-path key in `last_conversations.json`, **never `-c`** (WP1 P3: `-c` falls back to an ancestor dir's conversation). `announce_actions` consults the caps.
**Milestone:** M19
**Dependencies:** WP1, WP2
**Size:** M
**Tasks:**
- [x] 3.1 A **characterization test first:** pin the Claude argv and env for every existing combination (each mode × model × resume × profile) **before** the refactor, so the refactor provably changes nothing for Claude.
- [x] 3.2 `build_agent_argv`, the per-agent constants, the `SessionRegistry::spawn` agent resolution (skip profile, model and drive-mode env for `agy`), and the refusal paths.
- [x] 3.3 The `agy` exact-key `--conversation=<id>` resume (tests: exact key → id; ancestor-only key → no flag; unreadable file → no flag), plus `announce_actions` for `agy` rows (the resume arm only). The unclean flag stays reused through `key_for()`.
- [x] 3.4 Live check on the dev build (scratch project with `agent: "agy"` hand-set in the **dev** `projects.json`): the open spawns `agy` in the project dir; close sends `/exit` and leaves the flag clean; a killed session reopens with `--conversation=<the exact-key id>` (read the spawned argv) and **never `--continue`**. Also check whether `agy` keys `last_conversations.json` by realpath or by `$PWD` (a symlinked scratch path), and that the guard matches it.

**WP3 → WP4 rationale:** the session path is the kind's irreducible core (the amended prior). Prove it before building the surfaces that present it.

---

### WP4: Surfaces and the picker: `AGY` surfaces, the fourth funnel input, the agent line ✅ SHIPPED 2026-12-02 (commit df43da8)
**Description:** `arch/agent-clis.md` §E + §F (the `agentTierGuard`) + §G.
- `workspaceSurfaces(path, agent)` with an `AGY` frozen object (TS + the Rust mirror). The open workspace carries its agent.
- `workflow_applicable` / `isWorkflowApplicable` take the agent as their fourth input.
- The model line is hidden on `agy` rows.
- The Prompt panel is IN (WP1 P2: bracketed paste works); `cc_inject` refuses when the caps say no.
- The picker agent line: a native `<select>`, shown only when `agy` is available, with availability resolved once at launch and delivered with the list payload.
- Operator note (WP2 verify-human, 2026-12-02): *"I don't expect myself to change the agent mid project."* The agent is effectively chosen when the project is added, so the edit affordance can stay low-prominence. `project_set_agent` already exists; WP4 adds its first `invoke` (then `invokedCommandsAreRegistered.test.ts` covers its registration).
- ⚙️ **As shipped (operator rulings at Phase 2 verify-human):** the agent line is FIRST in the cell; picking `agy` on a profile row RESETS the profile (no disabled option); an UNKNOWN stored agent runs Claude Code (reverses WP2's refusal); a switch that loses a profile or a pending resume confirms first; availability is read once per picker mount, not on the list payload. `cc_inject` purpose is `core` (Prompt panel, `clear`) / `workflow`. Details: `arch/agent-clis.md` §A/§B/§E/§G as-built notes; WIP `workflow-system/state/archive/m19-wp4-agy-surfaces-picker.md`.
**Milestone:** M19
**Dependencies:** WP2, WP3
**Size:** M
**Tasks:**
- [x] 4.1 `workspaceSurfaces` `AGY` + the Rust mirror; the funnel's fourth input in both mirrors; the model-line hide.
- [x] 4.2 The **`agentTierGuard`** (gate ON, `agy` row): no workflow surface, no model or drive-mode line, no skill row, Recycle or supervisor readout, and `supervisor` / `turnJump` false. Mutation-prove each subject alone. Assert that the **OFF-invariant stays 6 arms / 11 subjects** (M19 owns no arm).
- [x] 4.3 `agy` availability at launch (PATH + the minimum version from WP1) in the list payload; the picker agent `<select>`, with no per-row IPC (`driveModeIpc.test.ts` keeps holding).
- [x] 4.4 The Prompt panel IN for `agy` (bracketed paste, per WP1 P2), with `cc_inject` gated by the caps. Adds `RegisteredSession.agent` (moved from WP3; its first reader).
- [x] 4.5 Live check: switch a scratch row to `agy` in the picker, then open it. The IDE half is present; every listed absent surface is absent (hidden, not greyed out); and a CC row next to it is unchanged.

**WP4 → WP5 rationale:** after WP4, an `agy` workspace is usable end to end without a dot. Status is additive, so it comes last: if it slipped, the milestone would still deliver metric 8's open-and-type half.

---

### WP5: Status, backend half: the `agy` event arm, agent-matched routing, and the exclusions ✅ SHIPPED 2026-12-02 (commit 8ab2cb9)
**Description:** `arch/agent-clis.md` §C (backend) + §F (time analytics, supervisor). It is driven by **synthetic socket lines**, so it does not depend on WP6's installer.
- `HookEvent.agent` / `fully_idle`.
- `event_to_state`'s **agy arm FIRST** (`PreInvocation`→Running; `ask_question` Pre/Post→AwaitingInput/Running; `Stop` `fully_idle`→Idle/BackgroundWork; anything else → no update). An `agy` line must never reach the CC arms.
- `resolve(origin, cwd, agent)`, with `workspace_register` taking the agent.
- Turn markers false for `agy`.
- `time_store` ingest drops agent-tagged lines; the supervisor never sees an `agy` turn-end.
**Milestone:** M19
**Dependencies:** WP1 (payload field names), WP2
**Size:** M
**Tasks:**
- [x] 5.1 The agy arm with a table test per row, plus "an unlisted `agy` event gives no update" (mutation: make it fall through to the CC arms, and the test must fail).
- [x] 5.2 Agent-matched routing: a CC line at an `agy` workspace's `cwd` does not move its dot, and vice versa. Both directions are mutation-proven.
- [x] 5.3 The `time_store` exclusion (an `agy` line writes no row) and the turn-marker and supervisor closures.

**WP5 → WP6 rationale:** the synchronous, testable half (classification + routing) comes before the half that touches another tool's global config, so WP6's live check has a proven receiver.

---

### WP6: Status, install half: the `agy` hook script and the `~/.gemini/config/hooks.json` registration ✅ SHIPPED 2026-12-03 (commit c36f54a)
**Description:** `arch/agent-clis.md` §C (registration + script).
- `resources/claudesk-agy-hook[-dev].pl`: the ownership filter (per P1); one NDJSON line to the socket; **always a no-op stdout** (`{"decision":""}` for `Stop`); always exit 0 fast; socket failures swallowed.
- A `hook_install` `agy` target: one named entry `claudesk[-dev]` (from the running identifier), a non-destructive merge with an atomic write, a refusal on invalid JSON, and uninstall removing only Claudesk's own entry. It runs at launch only when `agy` is available.
**Milestone:** M19
**Dependencies:** WP1, WP5
**Size:** M
**Tasks:**
- [x] 6.0 **Probe (sandboxed `$HOME`):** confirm `Stop.fullyIdle` and the `ask_question` name exist at the minimum version (or raise it). Does `agy` run hook commands through a shell? If so, use the `… || true` wrapper. Apply the R-9 decision rule (`arch/agent-clis.md` §C point 4): the `PreToolUse` path must fail OPEN for a missing or crashing script, or the `ask_question` entries are dropped.
- [x] 6.1 The script (`PreToolUse` prints `{"decision":"allow"}` FIRST; `{}` denies, per WP1), with tests driven by piping recorded P1 payloads into it at a test socket: the forward shape, the filter dropping a foreign session, the `Stop` stdout no-op, and the exit code on a dead socket.
- [x] 6.2 The installer's merge tests: absent file, a file with the user's own hooks (byte-preserved), a stale Claudesk entry (replaced), invalid JSON (refused, untouched), and a dev install that leaves the prod entry alone (and vice versa).
- [x] 6.3 Verify in a **sandboxed `$HOME`** (`docs/lessons/sandboxed-home-verification.md`); the real `~/.gemini/config/hooks.json` is touched only in 6.4.
- [x] 6.4 Live check on the dev build in a scratch project. The dot goes Running on a prompt, AwaitingInput on an `ask_question`, back to Running on the answer, and Idle on finish; plus BackgroundWork → a brief Running on wake → Idle (WP1 P1 confirmed it clears). An Antigravity App or outside-terminal `agy` in another dir does not move it. The time-analytics DB gains no row.

**WP6 → WP7 rationale:** the exit criteria require an installed build, which needs a release containing the feature.

---

### WP7: Milestone exit: installed-build acceptance ✅ SHIPPED 2026-12-03 (commit f78c60f)
**Description:** the M19 exit criteria on an **installed build launched from Finder**, after a `/release` containing WP2–WP6 (a release is a verification prerequisite).
**Milestone:** M19
**Dependencies:** WP2–WP6, plus a release
**Size:** S
**Tasks:**
- [x] 7.1 Metric 8: picking an `agy` project gives a ready `agy` prompt in the project dir in <10s, in the same filmstrip as CC workspaces. This includes the GUI-PATH spawn and the hooks registration written by the installed identity.
- [x] 7.2 CC unchanged: open existing CC projects and check spawn, dot, auto-resume and drive mode (positive control).
- [x] 7.3 Absent surfaces absent; the dot reflects only `agy`'s reported states; and a status a hook cannot report is never shown.

- ⚙️ **As accepted (operator, 2026-12-03):** on the installed `v0.11.0`, the registration, the GUI-PATH spawn (spawn-to-ready under 3 s), clean close, the outside-`agy` drop, no hook-path time row, and CC unchanged were verified. The operator accepted the `agy` workspace ("all good") and WAIVED the rest to dogfooding: the dot on a real `agy` turn (no turn ran during acceptance), the surfaces screenshot, and the CC auto-resume round. WIP: `workflow-system/state/archive/m19-wp7-installed-acceptance.md`.
---

## Dependency map

```
WP1 (probe) ──▶ WP2 (axis + caps) ──▶ WP3 (session) ──▶ WP4 (surfaces + picker) ──┐
                       └──────────────▶ WP5 (status backend) ──▶ WP6 (hooks install) ┴─▶ [release] ─▶ WP7 (acceptance)
```

- **Critical path:** WP1 → WP2 → WP3 → WP4 → WP7.
- **Parallel track:** WP5 → WP6 can run beside WP3/WP4 once WP2 lands. In this single-operator flow they run sequentially in the listed order.
- **No 3rd-party integration lacks a probe:** `agy`'s hooks, TUI and resume are all covered by WP1. No async or orchestration layer is added.
