---
drive_mode: autopilot
---

# Feature: M19 WP5: `agy` status, backend half

**Workflow:** feature
**State:** finalize (complete)
**Completed:** 2026-12-02 (shipped `8ab2cb9`)
**Created:** 2026-12-02

## Problem Statement

An `agy` workspace (WP3/WP4) runs and takes input, but its status dot is not wired. The backend has no idea a hook line can come from a CLI other than Claude Code. Three things are missing:
- **The `agy` arm.** `event_to_state` maps only CC's vocabulary. A line from another agent would fall into CC's arms, and CC's `Notification` fallback ("unlisted → AwaitingInput") is the wrong default for a foreign vocabulary.
- **Agent-matched routing.** Routing is by `(origin, cwd)` only, so a CC session at an `agy` workspace's directory would drive its dot, and the reverse.
- **The exclusions.** `time_store` would record an `agy` turn as a CC session, and an `agy` `Stop` would read as a CC turn end, which the supervisor keys on.

WP5 builds this backend half against **synthetic socket lines** in the shape `arch/agent-clis.md` §C fixes for WP6's script: `{agent:"agy", hook_event_name, cwd, session_id, tool_name?, fully_idle?, timestamp}`. Nothing is installed into `~/.gemini/`; that is WP6.

**Probe:** the 3rd-party dependency (`agy` hooks) is covered by the completed WP1 probe (`workflow-system/state/archive/m19-wp1-agy-probe.md`). Payload names: `hookEventName`, `toolCall.name` (`ask_question`), `Stop.fullyIdle`. The recorded fixtures are `src-tauri/tests/fixtures/agy-hooks-1.5.21/*.jsonl`.

**Design constraint (the funnel guard).** `agentCapsFunnelGuard.test.ts` bans the `agy` literal and the `Agy`/`Claude` identifiers in production Rust outside `src-tauri/src/agent/`. So the arch's "agy arm keyed on `agent == "agy"`, checked FIRST" is built as follows:
- **Tag parse.** A funnel function in `agent/` parses the event's tag. Absent or empty → Claude; a known value → that agent; an unknown value → `None`, and the line is dropped everywhere.
- **Vocabulary.** Each agent has per-agent data, its hook vocabulary: `Native` (CC's arms, unchanged) or `Table(rows)`, where `agy`'s rows are the §C table.
- **Dispatch.** `event_to_state` dispatches on the vocabulary before any CC arm. A `Table` miss is **no update**: it never falls through.
- **Comparisons.** Routing compares two `Agent` values, which the guard allows. The exclusions ask the caps (`turn_markers`, `time_analytics`).

## Work Tree

- [x] Phase 1: The `agy` event arm (WBS 5.1)
  **Observable outcomes:**
  - CLI: `cargo test --lib status_broadcaster` passes. For each row of §C's table, a synthetic `agy` line maps to its state: `PreInvocation`→Running; `PreToolUse`+`ask_question`→AwaitingInput; `PostToolUse`+`ask_question`→Running; `Stop` with `fully_idle:true`→Idle; `Stop` with `fully_idle:false`→BackgroundWork.
  - CLI: in the same run, these `agy` lines map to `None` (no update): `PostInvocation`, `SessionStart`, `PreToolUse`/`PostToolUse` for `run_command`, `Notification`, `UserPromptSubmit`. ⚠️ **Mutation-proven:** make a `Table` miss fall through to the CC arms, and the test must FAIL. `PostToolUse(run_command)` and `Notification` are the discriminating inputs, because the CC arms map both to a state.
  - CLI: a line tagged with an unknown agent (`"agent":"codex"`) maps to `None`. A line with no `agent` key maps exactly as before: every existing `event_to_state` test passes unchanged, which is the CC-unchanged positive control.
  - CLI: `parse_line` on a socket line carrying `agent` and `fully_idle` fills the two new `HookEvent` fields. The same line without those keys parses to `None`/`None`.
  - CLI: a replay test. It translates each record of the three WP1 fixture files into the §C socket-line shape (a test-only mirror of WP6's mapping) and folds `event_to_state` over them:
    - `ask-question.jsonl` passes through Running → AwaitingInput → Running → Idle.
    - `background-task.jsonl` reaches BackgroundWork, then Running on wake, then ends Idle.
    - `plain-turn.jsonl` goes Running → Idle.
  - CLI: `agentCapsFunnelGuard.test.ts` passes. No `agy` literal or `Agy`/`Claude` identifier is outside `src-tauri/src/agent/`.
  - CLI (consuming surface, added at verify-self 2026-12-02): the hook-socket drain thread's body `status_broadcaster::drain_step` and the tests that run the REAL bundled CC hook script (`real_hook_line`) pass unchanged under `cargo test --lib status_broadcaster`. Untagged CC lines through the consumer are unchanged. (The `agy` path through the consumer is Phase 2's live socket outcome: until routing is agent-matched, an `agy` line would still route by cwd alone.)
  **Alignment questions:**
  - (decision) Two behaviours §C does not state, filled from the existing CC precedents:
    - An `agy` `Stop` **without** `fully_idle` reads **Idle**, like CC's missing `background_task_count`.
    - A line tagged with an **unknown** agent is **dropped everywhere**: no dot change, no time row, no turn marker. It is never treated as CC.
    Keep both?
  - [x] P1.1 `HookEvent` gains `agent: Option<String>` (`""` reads as `None`, the `origin` precedent) and `fully_idle: Option<bool>`. Add both fields to every `HookEvent { … }` literal (status_broadcaster, time_store, export tests, hook_socket).  <!-- status: done -->
  - [x] P1.2 `agent/`: `event_agent(tag: Option<&str>) -> Option<Agent>`, plus per-agent `hook_vocabulary()` (`Native` | `Table(&[HookRow])`, a row being `{ event, tool: Option<&str>, signal }` and the signal one of Running / AwaitingInput / Stop-by-`fully_idle`). `agy`'s rows are the §C table. Unit tests in `agent/` cover the tag parse and the table's shape.  <!-- status: done -->
  - [x] P1.3 `status_broadcaster::event_to_state` dispatches on the event's vocabulary FIRST: an unknown tag is `None`; `Table` is a row lookup, and a miss is `None`; `Native` runs the existing CC body, moved verbatim into a private fn. Write the table test, the unlisted test, the unknown-tag test, the parse test and the fixture replay test.  <!-- status: done -->
  - [x] P1.4 Mutation-prove the fall-through (Table miss → CC arms) and each table row individually, then restore by `cp` + `shasum` (`[[git-checkout-no-ops-on-untracked-file]]`, `[[verify-the-mutation-landed]]`).  <!-- status: done — 9 mutants, each 1 line landed, each killed: Table-miss fall-through, unknown-tag-as-Claude, tool unchecked, fully_idle inverted, each of the 4 rows, agy→Native; restored, shasum-matched -->
  - [x] verify-auto  <!-- status: done -->
    - evidence: `pnpm verify:auto` → EXIT=0 (58s): eslint 0 errors (1 pre-existing warning, `XtermPane.tsx:1003`, untouched); prettier, `tsc --noEmit`, `check:link` clean; vitest 340 files / 4386 pass (incl. `agentCapsFunnelGuard` + `agentCaps` tripwire); `cargo fmt --check` clean; `cargo clippy --all-targets -D warnings` clean; `cargo test` lib 1612 pass / 0 fail.
    - evidence: first two runs failed on gate hygiene only and were fixed in place: `cargo fmt` reflowed 2 new test lines; clippy `unnecessary_map_or` → `r.tool.is_none_or(..)` (same logic). The tool-check mutant was re-proven on the new form: 1 line landed, 2 tests FAIL, restored shasum-matched.
  - [x] verify-self  <!-- status: done — runner (feature-verify-self-runner), 7/7 PASS + extra check PASS, 1 CAPTURED -->
    - [x] table rows — evidence: `cargo test --lib status_broadcaster` → exit 0, 110 pass; `agy_arm_maps_each_table_row` asserts all 5 §C rows (+ absent `fully_idle` → Idle); `hook_vocabularies_match_the_design` pins `AGY_HOOK_ROWS` to §C
    - [x] unlisted → None — evidence: `an_unlisted_agy_event_gives_no_update_and_never_reaches_the_cc_arms` (7 inputs; asserts the premise that the CC arms map `PostToolUse(run_command)` / `Notification` to a state, so a fall-through fails it)
    - [x] unknown tag → None; CC unchanged — evidence: `a_line_tagged_with_an_unknown_agent_gives_no_update` ok; `git diff --numstat HEAD -- src-tauri/src` all `N 0` (insertion-only; no existing assertion touched)
    - [x] parse_line — evidence: `parse_line_reads_agent_and_fully_idle_and_their_absence` ok (tagged → `Some("agy")`/`Some(false)`; untagged → None/None; `""` → None)
    - [x] fixture replay — evidence: `agy_fixture_replays_give_the_designed_dot_sequences` ok over the real WP1 files: [Running, Idle] / [Running, AwaitingInput, Running, Idle] / [Running, BackgroundWork, Running, Idle]
    - [x] funnel guard — evidence: `vitest run agentCapsFunnelGuard.test.ts` → 38 pass
    - [x] consuming surface (drain) — evidence: `drain_step`/`to_update` have no diff lines; `the_real_hook_line_routes_local_and_remote_events_apart` ran the real bundled CC hook (`/usr/bin/perl` present) → ok; drain_step tests ok
    - [x] native body verbatim — evidence: status_broadcaster diff 190+/0-; `native_event_to_state` is a new header above the untouched HEAD body
    - [x] align: (decision) absent `fully_idle` → Idle; unknown tag dropped everywhere — evidence: (1) `table_event_to_state` `TurnStop` arm (`fully_idle == Some(false)` → BackgroundWork else Idle), pinned by `agy_arm_maps_each_table_row` row `(Stop, None, None) → Idle`; (2) `agent::event_agent` (unknown → `None`), `?` in `event_to_state`, pinned by `event_agent_absent_is_claude_known_is_itself_unknown_is_dropped` + `a_line_tagged_with_an_unknown_agent_gives_no_update`; the dot + turn markers drop today via `to_update`'s `event_to_state(event)?`; the "no time row" half lands in P3.1 (Phase 3)
  - [x] verify-human  <!-- status: done (F13) -->
    - [x] P1.verify-human.1: (decision) absent `fully_idle` → Idle; an unknown agent tag is dropped everywhere — keep both?  <!-- status: done — operator 2026-12-02: "keep both" -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (runtimes.md `pnpm verify:auto` Last 58s < 300s)
    - evidence: NEW `the_drain_emits_and_records_nothing_for_a_dropped_agent_line` (consuming surface `drain_step`): positive control (untagged CC line → Running update + recorded view) then an unknown-tag `UserPromptSubmit`/`Notification` and an `agy` `PostToolUse(run_command)`/`Notification` at the registered cwd → mapped None, update None, no recorded view. Mutation-proven: Table-miss fall-through → FAIL; unknown-tag-as-Claude → FAIL (1 line landed each, restored shasum-matched). Every other P1 behaviour already had a build-time test (not duplicated).
    - evidence: `pnpm verify:auto` → EXIT=0 (57s); vitest 4386 pass; cargo lib 1613 pass / 0 fail; fmt + clippy clean.

- [x] Phase 2: Agent-matched routing (WBS 5.2)
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — routing is what keeps a CC session from driving an `agy` dot (WBS 5.2).
  - Requirements unchanged: yes — §C unchanged; P1 rulings (unknown tag dropped) only reinforce it.
  - Solution still feasible: yes — the registry already filters by scope before ranking; the agent is one more filter.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: `cargo test --lib status_broadcaster` passes the routing tests:
    - (a) An `agy` workspace at path P plus a CC event at P resolves to `None`, and an `agy` event at P resolves to it.
    - (b) The reverse for a CC workspace.
    - (c) Nested: an `agy` workspace at `/x` and a CC workspace at `/x/y`. An `agy` event at `/x/y/z` resolves to the OUTER `agy` workspace (the agent filter runs before longest-prefix), and a CC event there resolves to the inner one.
    - (d) An event with an unknown agent tag resolves to nothing.
    - (e) Every existing `(origin, cwd)` routing test passes with a Claude registration.
    ⚠️ **Mutation-proven in both directions:** drop the agent filter, and (a) and (b) each FAIL.
  - CLI: `workspace_register` takes a required `agent` argument, parsed strictly (`Agent::from_wire`). An unknown value is refused with an error that names it, and the workspace is not registered. Tested at the command's pure seam.
  - CLI: `pnpm vitest run src/state` passes. `useWorkspaceStatus` passes `agent: ws.agent` to `workspace_register` (asserted in `remoteWatcherSkip.test.tsx` or a sibling), and `agentCapsFunnelGuard` and `workflowApplicableGuard` stay green.
  - CLI (state-changing, dev app + scratch, declared):
    - Setup: launch the dev app (`pnpm tauri:dev`, the `env -u` strip). Open `scratch-a` as a CC row and `scratch-b` as an `agy` row; the picker switch is the declared change to the dev `projects.json`, restored afterwards and compared by row set (`[[projects-json-resorted-on-every-launch]]`).
    - Write synthetic lines into the DEV `hook.sock` with `nc -U`.
    - An `agy` `PreInvocation` line at `scratch-b` turns `scratch-b`'s dot Running (read via the bridge's status map) and leaves `scratch-a`'s unchanged.
    - A CC `UserPromptSubmit` line at `scratch-b`'s path does not move `scratch-b`. The dev `status-channel.log` records it as unresolved.
    ⚠️ Never the prod socket or app (`[[never-touch-the-prod-app-or-its-listener]]`).
  **Alignment questions:**
  - none
  - [x] P2.1 `Registered` gains `agent: Agent`. `register(path, id, agent)`, and `resolve(origin, cwd, agent)` keeps only same-agent entries before ranking. `to_update` and `drain_step` resolve with `event_agent(...)`, and a `None` agent resolves nothing.  <!-- status: done — `Registered.agent`; `register(path, id, agent)`; `resolve(origin, cwd, agent)` filters same-agent BEFORE the rank; `to_update` / `drain_step` go through a new private `resolve_event` (unknown tag → None) -->
  - [x] P2.2 `workspace_register` takes `agent: String` (strict parse, error names the value). Update `log_registry_mutation` if it is cheap to include the agent.  <!-- status: done — `agent: String`, parsed by a private `register_agent` BEFORE the registry is touched (error names the value + `known_agents()`). `log_registry_mutation` left as is (not needed: the register log already names the workspace id) -->
  - [x] P2.3 TS: `useWorkspaceStatus` passes `agent: ws.agent`. Update the invoke-arg tests.  <!-- status: done — `agent: ws.agent`; new `remoteWatcherSkip.test.tsx` case "registers each workspace with its own agent" (an agy + a CC workspace); no other test inspects the register args -->
  - [x] P2.4 Routing tests (a)–(e) and the command-seam refusal test. Mutation-prove each direction alone.  <!-- status: done — tests `an_event_routes_only_to_a_workspace_of_its_own_agent` (a+b, at resolve AND to_update), `the_agent_filter_runs_before_the_nearest_workspace_rank` (c), `an_unknown_agent_tag_resolves_to_no_workspace` (d, incl. drain_step), `register_agent_parses_strictly_and_names_a_refused_value`; (e) = 94 existing call sites given `Agent::Claude`, all pass. 6 mutants each killed: CC-reaches-any (fails with "Claude event must not move a Agy workspace"), agy-reaches-any ("Agy event must not move a Claude workspace"), filter-after-rank, unknown-routes-as-default, lenient register parse, TS constant agent; restored shasum-matched -->
  - [x] verify-auto  <!-- status: done -->
    - evidence: `pnpm verify:auto` → EXIT=0 (57s): eslint 0 errors (the same pre-existing `XtermPane.tsx` warning); prettier, `tsc --noEmit`, `check:link` clean; vitest 340 files / 4387 pass (+1: the register-agent case; `agentCapsFunnelGuard`, `workflowApplicableGuard` green); `cargo fmt --check`, `cargo clippy --all-targets -D warnings` clean; cargo lib 1617 pass / 0 fail (+4 routing / parse tests).
  - [x] verify-self  <!-- status: done — runner 3/3 CLI PASS; live dev-app socket check driven by the orchestrator (the tauri bridge is not exposed to subagents) PASS -->
    - [x] routing (a)–(e) — evidence: runner: `cargo test --lib status_broadcaster` → exit 0, 115 pass; each test body read: (a)+(b) both directions at resolve AND `to_update`; (c) outer agy / inner CC; (d) unknown tag → `resolve_event` None, `drain_step` (None,None); (e) normalized diff vs HEAD: pre-existing tests changed only by the appended `Agent::Claude` arg + the two new struct fields, no assertion changed; production callers: drain → `drain_step` → `resolve_event` (from `event_agent`), `to_update` same, `workspace_register` its parsed arg
    - [x] strict register — evidence: `workspace_register` body opens with `let agent = register_agent(&agent)?;` before log, lock and `register`; `register_agent_parses_strictly_and_names_a_refused_value` ok
    - [x] TS register — evidence: `vitest run src/state` → 60 files / 1066 pass; "registers each workspace with its own agent" asserts `{ws-agy: agy, ws-cc: claude}`; `agentCapsFunnelGuard` 38 + `workflowApplicableGuard` 10 pass
    - [x] LIVE consuming surface (dev app PID 36232, `tauri:dev`, `env -u` strip; prod PID 1359 untouched) — evidence: picker switched scratch-c → agy (WP4 confirm "Switch to agy"; dev `projects.json` row `agent: agy`); opened scratch-a via ⊘ (ws-1, agent claude, cc-1) and scratch-c (ws-3, agent agy, `agy --dangerously-skip-permissions` spawned); both `REGISTRY op=register` lines logged (register carried the agent). Lines into the DEV `hook.sock` (python AF_UNIX), dots read over the bridge (`filmstrip-tile-ws-N` `.status-dot`):
      - agy `PreInvocation` @scratch-c → `mapped=running resolved=ws-3 outcome=emitted`; ws-3 running, ws-1 unknown (unchanged)
      - CC `UserPromptSubmit` @scratch-c → `resolved=none outcome=dropped`; ws-3 stayed running
      - agy `PreInvocation` @scratch-a → `resolved=none outcome=dropped`; ws-1 stayed unknown
      - CC `UserPromptSubmit` @scratch-a (positive control) → `resolved=ws-1 emitted`; ws-1 running
      - agy `Stop fully_idle:false` @scratch-c → `mapped=background_work resolved=ws-3`; dot `status-dot-background`; then `fully_idle:true` → `mapped=idle`; dot `status-dot-idle`
      - teardown: CC `Stop` @scratch-a → idle, then `quit-requested` over the bridge; dev PIDs 36232/36064 and agy 38236 gone; dev `projects.json` + `session-state.json` restored from backup, shasum-matched (b86533…, 7c8c60…); agy cache holds no scratch key
    - [x] SURFACED telemetry — the `STATUS` line for an agy `Stop` prints CC's `bg=0 bg_types=-` beside `mapped=background_work` (no `fully_idle`, no agent) → `SURFACE-2026-12-02-STATUS-LOG-AGY-STOP-SHOWS-CC-BG-COUNT` (low)
  - [x] verify-human  <!-- status: done — zero admissible leaves (F11); Alignment questions: none; no spec default first visible here; not the last phase -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (runtimes.md `pnpm verify:auto` Last 57s < 300s)
    - evidence: NEW `the_drain_routes_a_two_agent_sequence_like_the_live_check` (consuming surface `drain_step`, both workspaces registered together, the live check's exact 6-line sequence, both recorded views asserted after every step). Mutation-proven: CC-reaches-any → FAIL at step 1, agy-reaches-any → FAIL at step 2, `fully_idle` inverted → FAIL at step 4 (1 line landed each, restored shasum-matched). One clippy `type_complexity` on the new test fixed by a local `struct Step` (see `## Test Triage`). Every other P2 behaviour already had a build-time test (not duplicated).
    - evidence: `pnpm verify:auto` → EXIT=0 (60s); vitest 4387 pass; cargo lib 1618 pass / 0 fail; fmt + clippy clean.

- [x] Phase 3: The exclusions: time analytics, turn markers and the supervisor (WBS 5.3)
  **Relevance check (before Phase 3):**
  - Requester still needs this: yes — R-6 (no agy row in time analytics) and the supervisor closure are WBS 5.3.
  - Requirements unchanged: yes — §F unchanged; the P1 unknown-tag ruling extends to the time row.
  - Solution still feasible: yes — both are one cap check at an existing funnel point.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: `cargo test --lib time_store` passes:
    - With the gate ON, `write_gated` on an `agy` line writes NO row.
    - It writes no row for an unknown-tag line either.
    - It writes a row for the same line with no `agent` (positive control).
    ⚠️ **Mutation-proven:** remove the cap check, and the `agy` case FAILS.
  - CLI: `cargo test --lib status_broadcaster` passes:
    - `event_is_turn_end` is false for an `agy` `Stop`, and `event_is_turn_start` is false for an `agy`-tagged `UserPromptSubmit`.
    - Both stay true for the untagged CC lines.
    - `to_update` for an `agy` `Stop` at a registered `agy` workspace carries `is_turn_end: Some(false)`, which closes the supervisor's input.
    ⚠️ Each predicate is mutation-proven alone.
  - CLI: `pnpm verify:auto` exits 0 (the whole WP's gate).
  - CLI (state-changing, dev app, declared): with time tracking ON in the dev app, feed one `agy` `Stop` line and then one CC `Stop` line (a scratch cwd) into the dev `hook.sock`. The dev time-analytics SQLite gains exactly ONE row, the CC one. Record the toggle's prior value and restore it afterwards. ⚠️ The time capture is machine-global (`[[time-tracking-capture-is-machine-global]]`), so count rows by the synthetic `session_id`, not the table total.
  **Alignment questions:**
  - none
  - [x] P3.1 `time_store::write_gated` refuses any event whose `event_agent` is `None` or lacks the `time_analytics` cap, beside the existing `origin` refusal.  <!-- status: done — after the `origin` refusal: `event_agent(..).is_some_and(|a| agent_caps(a).time_analytics)` else `Ok(())`; test `an_agent_without_time_analytics_is_refused_at_ingestion` (agy + `codex` × 4 names → 0 rows; untagged + explicit `claude` → recorded) -->
  - [x] P3.2 `event_is_turn_start` and `event_is_turn_end` require the event's agent to have the `turn_markers` cap. Update their docs: the supervisor never sees an `agy` turn end, and `workspaceSurfaces` gives `supervisor: false` (WP4) as the second closure.  <!-- status: done — private `has_turn_markers` (cap `turn_markers`, unknown tag → false) ANDed into both predicates; docs name the second supervisor closure (`workspaceSurfaces` WP4). No Rust reader of the predicates outside `status_broadcaster`; TS readers (`turnEnd.ts`, `recycleSession.ts`, `workspaceStatus.ts`) consume `is_turn_end` from the update -->
  - [x] P3.3 Tests and mutation proofs for P3.1 and P3.2.  <!-- status: done — tests `an_agy_line_never_starts_or_ends_a_turn` (+ untagged positive control), `an_agy_stop_through_the_drain_is_never_a_turn_end` (drain_step, both Stop states → `is_turn_end: Some(false)`). 6 mutants each killed: ts cap check removed, ts unknown→Claude, `has_turn_markers` → true, turn unknown→Claude, turn-end alone uncapped, turn-start alone uncapped; restored shasum-matched -->
  - [x] P3.4 `arch/agent-clis.md` §C/§F as-built notes: the funnel-shaped arm, the absent-`fully_idle` and unknown-tag rules, and the required `agent` on `workspace_register`.  <!-- status: done — `arch/agent-clis.md` §C "As built (WP5)" + §F time-analytics note; `arch/time-analytics.md` M19 heading built + the cap rule (corrects "drops every line with an `agent` field": an explicit `claude` tag IS recorded); `arch/status-channel-and-surfaces.md` M19 heading backend-built + the vocabulary note -->
  - [x] verify-auto  <!-- status: done -->
    - evidence: `pnpm verify:auto` → EXIT=0 (61s): eslint 0 errors (the pre-existing `XtermPane.tsx` warning); prettier, `tsc --noEmit`, `check:link` clean; vitest 4387 pass; `cargo fmt --check`, `cargo clippy --all-targets -D warnings` clean; cargo lib 1621 pass / 0 fail (+3: the time_store refusal + two turn-marker tests).
  - [x] verify-self  <!-- status: done — runner 3/3 + 2 extra PASS; live dev-app time-analytics check driven by the orchestrator PASS -->
    - [x] time_store refusal — evidence: runner: `cargo test --lib time_store` → 130 pass; `an_agent_without_time_analytics_is_refused_at_ingestion` body: agy + `codex` × 4 names → 0 rows, untagged → 1, explicit `claude` → 2; `drain_loop` → `write_gated` (production goes through the gate)
    - [x] turn markers — evidence: runner: `cargo test --lib status_broadcaster` → 118 pass; `an_agy_line_never_starts_or_ends_a_turn` (agy + codex false, untagged true), `an_agy_stop_through_the_drain_is_never_a_turn_end` (drain_step → `is_turn_end: Some(false)` in both Stop states)
    - [x] supervisor closure — evidence: `src/state/supervisor/turnEnd.ts` `shouldHandleTurnEnd` requires `payload.is_turn_end === true` and never reads `state`, so an agy update (`false`) cannot trigger it
    - [x] gate unchanged since verify-auto — evidence: same 14-file `git diff --stat`; `cargo clippy --all-targets -D warnings` + `cargo fmt --check` exit 0
    - [x] arch notes vs code — evidence: runner checked all six as-built claims against the code: match. It flagged the two older DESIGN lines ("drops any line with `agent` set") as contradicting the as-built cap rule; marked them superseded in `agent-clis.md` §F and `time-analytics.md` (doc-only)
    - [x] LIVE consuming surface: the `time_store` drain (dev app PID 82452, `tauri:dev`, `env -u` strip; prod PID 1359 untouched) — evidence: `time_set_tracking_enabled(true)` via the bridge (dev `settings.json` → `true`); into the DEV `hook.sock`: agy `Stop{fully_idle:true}` + agy `PreInvocation` (session `wp5-p3-agy`), then an untagged CC `Stop` (session `wp5-p3-cc`) → `sqlite3` on the dev `time-analytics.sqlite`: `count_agy=0 count_cc=1` (`wp5-p3-cc|Stop|cc-hook`). Machine-global capture also recorded 6 rows of THIS CC session (`0524a774…`) in the window, a second positive control. Teardown: tracking OFF via the bridge, `quit-requested`, then the 7 window rows deleted (`ts >= 1796236332932`; the prior newest row is Nov 6), `settings.json` + `projects.json` + `session-state.json` restored, shasum-matched (72bfef…, b86533…)
  - [x] verify-human  <!-- status: done — zero admissible leaves (F11); Alignment questions: none; last phase, but the 5a floor is met (Phase 1's verify-human had an operator leaf: P1.verify-human.1 "keep both") -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    - evidence: NEW `an_agy_line_on_the_socket_reaches_status_but_never_the_time_store` (consuming surface: a REAL socket stream through `spawn_listener_fanout` into both drains; the time drain is `drain_loop`'s body). The time store records only the untagged CC line (`s1`); the status drain routes the agy `Stop` to its agy workspace as Idle with `is_turn_end: Some(false)` and drops the CC line there. Mutation-proven: ts cap removed, turn-end uncapped, routing filter removed, each FAILS with its own assertion message (1 line landed each, restored shasum-matched). Every other P3 behaviour already had a build-time test (not duplicated).
    - evidence: `pnpm verify:auto` → EXIT=0 (60s); vitest 340 files / 4387 pass; cargo lib 1622 pass / 0 fail, 11 test binaries ok; fmt + clippy clean.

## Current Node
- **Path:** Feature > done (finalized 2026-12-02; archived)
- **Active scope:** review-quality (ship complete; full suite reused from the P3 codify run: `Test scope: full — last phase`, EXIT=0, 4387 vitest / 1622 cargo lib)
- **Blocked:** none
- **Unvisited:** none (Phase 3 is the last)
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
- [PLAN-AMEND-2026-12-02] P1 verify-self — integration-boundary rule: `event_to_state` is consumed by the hook drain thread, and no outcome named it. Added a consuming-surface outcome (`drain_step` + real-CC-hook-script tests, CC unchanged); the `agy`-through-consumer check stays Phase 2's live socket outcome.
- [SURFACED-2026-12-02] P2.verify-self — the dev `status-channel.log` `STATUS` line for an `agy` `Stop` prints CC's `bg=0 bg_types=-` beside `mapped=background_work` (the state came from `fully_idle`, which is not printed) → backlog `SURFACE-2026-12-02-STATUS-LOG-AGY-STOP-SHOWS-CC-BG-COUNT`.
- [DEVIATION-2026-12-02] P2.verify-self — the live check used scratch-c (no profile) as the agy row instead of the planned scratch-b (profile `test-test`), so the WP4 profile reset did not add a second state change.

## Retrospect
- **What changed in our understanding:**
  - The funnel guard turns arch §C's "agy arm keyed on `agent == \"agy\"`, checked FIRST" into a per-agent DATA vocabulary (`HookVocabulary::Table`). That reads better than a literal arm: fall-through is impossible by construction, and the CC arms moved byte for byte.
  - "Unknown agent" needs two different rules in this codebase: a stored row's unknown value runs Claude Code (WP4 ruling), while a hook line's unknown tag is dropped everywhere (P1 ruling). The review then showed that the second rule lives at four consumers, not one type.
  - The live time-analytics check confirmed capture is truly machine-global: this CC session's own hooks wrote rows into the DEV DB the moment tracking was on. That made the CC positive control free, but it also means a live check has to clean up rows it never sent.
- **Assumptions that held:**
  - WP1's payload names and fixtures were enough to build the whole backend without WP6's installer. Synthetic socket lines drove every live check.
  - The registry could take the agent as one more filter before the rank.
  - The caps table already had `turn_markers` and `time_analytics`, so both exclusions were one cap check each.
- **Assumptions that were wrong:**
  - The plan's live check named `scratch-b` for the `agy` row. Its profile meant WP4's profile reset would have been a second state change, so `scratch-c` was used.
  - Switching a row's agent also clears its unclean flag behind a confirm dialog (WP4), which the plan did not foresee. The dev `session-state.json` backup covered it.
  - Phase 1's outcomes did not name the hook drain as the consuming surface; it was added at verify-self.
- **Approach delta:**
  - `register`/`resolve` take a REQUIRED agent instead of defaulting to Claude, so ~94 test call sites changed mechanically (the review's churn MINOR).
  - `is_none_or` replaced `map_or(true, …)` for clippy.
  - Codify added three consumer-level tests beyond the plan: drain drops, the two-agent drain sequence, and the socket-to-both-drains `agy` test.
  - Otherwise the build matched the plan: 3 phases, each mutation-proven (9 + 6 + 6 mutants).
- **Closure:** **Feature complete:** M19 WP5 (`agy` status, backend half) has shipped. Claudesk's backend now maps `agy` hook lines to a dot state, routes them only to `agy` workspaces, and keeps them out of time analytics and the supervisor. Proven with synthetic socket lines on the dev build; the dot goes live once WP6 installs the hook script. Requester = operator: closure notice for self-record.

## Code-Quality Review

Review of `8ab2cb9` (code-quality-reviewer, 2026-12-02): **0 CRITICAL, 1 MAJOR, 5 MINOR**, all auto-backlogged per drive_mode=autopilot → `backlog-quality-findings.md` `# m19-wp5-agy-status-backend — 2026-12-02` + one pointer in `backlog.md`.

### Strengths
- The `agy` vocabulary is data (`HookVocabulary::Table(AGY_HOOK_ROWS)`) inside the funnel: the funnel guard holds with no exemption, `status_broadcaster` asks the vocabulary, and a table miss is `None` by construction (no fall-through to CC's `Notification` arm).
- `event_agent`'s unknown → `None` is deliberate and documented against `from_stored`'s unknown → Claude; `workspace_register` parses strictly before touching the registry.
- The agent filter runs before the longest-prefix rank, pinned by the nested-workspace test.
- Tests: positive controls beside every negative, the fall-through test asserts its own premise, fixture replays use the WP1 captures, a real-socket fan-out test exercises both drains.
- The time-store exclusion asks the caps, so an explicit `claude` tag is still recorded; arch as-built notes updated in the same commit.

### Issues
**CRITICAL**
- (none)

**MAJOR**
- [`hook_socket::HookEvent.agent`] The unknown-tag drop is enforced separately at four consumers (`event_to_state`, `resolve_event`, `has_turn_markers`, `write_gated`), linked only by a doc comment; parse the tag once at the wire boundary so a forgotten check is a type error. → `SURFACE-2026-12-02-QUALITY-AGENT-TAG-VALIDATED-PER-CONSUMER`

**MINOR**
- [`status_broadcaster` tests] 84 call sites spell `crate::agent::Agent::Claude` (~800 lines of churn). → `…-WP5-TEST-CALLSITE-CHURN`
- [`log_registry_mutation`] the `REGISTRY` line lacks the agent; a mismatch drop is indistinguishable from a cwd miss. → `…-REGISTRY-LOG-LACKS-AGENT`
- [`agy_fixture_line`] a test copy of WP6's script mapping. → `…-AGY-FIXTURE-MAPPING-IS-A-TEST-COPY`
- [`table_event_to_state`] `is_none_or` needs Rust 1.82; CLAUDE.md says ≥1.77. → `…-IS-NONE-OR-RAISES-MSRV`
- [`arch/time-analytics.md`, `arch/agent-clis.md` §F] superseded design sentence kept with a note instead of rewritten. → `…-ARCH-SUPERSEDED-LINE-KEPT`

### Assessment
Well-built; leaves the codebase better than it found it. The per-agent vocabulary keeps the CC arms byte-identical and makes fall-through structurally impossible; routing, turn markers and the time-store exclusion each go through the caps or the funnel, and the tests are among the strongest in the repo. The one real debt is the unknown-tag drop being a convention at four consumers rather than a type at parse time.

### If you disagree
Edit this section and mark a finding `[DISMISSED]` before `feature-finalize` archives the WIP.

## Test Triage — the_drain_routes_a_two_agent_sequence_like_the_live_check (P2 verify-codify)
Classification: Code defect in the newly written test itself (a clippy `type_complexity` lint under `-D warnings`, not a behaviour failure; no existing test involved)
Confidence: high
Evidence: `cargo clippy --all-targets -D warnings` → "very complex type used" on the test's `Vec<(HookEvent, Option<&str>, Option<WorkspaceState>, Option<WorkspaceState>)>`.
Action: replaced the 4-tuple with a small local `struct Step`; same assertions, same mutation proofs re-run.
