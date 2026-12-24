---
drive_mode: autopilot
---

# Feature: paydown-2026-12-24 WP9 — session spawn and agent rules

**Workflow:** feature
**State:** Completed 2026-12-24
**Created:** 2026-12-24
**WBS:** `workflow-system/product/backlog-paydown-wbs.md` §WP9 (the sweep's last WP)

## Problem Statement

Several spawn and agent rules are written more than once and agree only by hand: the continue rule
(spawn vs the picker's announcement, each with its own home lookup), the hook line's agent tag (a raw
string every consumer must remember to validate), the drive mode's wire string (three conversions with
different failure handling), the env drive-mode lookup (two), and `SessionRegistry::spawn`'s target
matches and home/data-dir reads. Give each ONE home. No intended behaviour change. All eight findings
were re-checked against the code on 2026-12-24 and still hold.

Two decisions:
- **The Claude row's label still ignores transcripts.** The spawn also opens fresh when the `--continue`
  agent has no transcript; the announcement never checked that. Adding the check would change behaviour
  and add per-row IO, so it is out of scope; the shared rule's doc says so.
- **The agent tag keeps its raw text for the log.** `status-channel.log` prints ` agent=<tag>` for a
  tagged line, unknown tags included, and nothing for an untagged one.

No 3rd-party dependency (no probe needed).

## Work Tree

- [x] Phase 1: Spawn and announcement share one rule each
  **Observable outcomes:**
  - CLI: `cargo test --lib cc_session` and `cargo test --lib announce` exit 0; `claude_spawn_golden.txt` is byte-unchanged (`git diff --stat` empty for it).
  - CLI: a new test drives the announcement and the spawn's resume step over the same temp home for each agent × (key present, key absent) and they agree; it goes red when either side's rule is changed alone.
  - CLI: a new test shows the `.session.md` stat is never called for an OFF-gate row nor for an `agy` row; the mutant `project_gate || true` goes red.
  - CLI: `grep -c "serde_json::to_value\|serde_json::to_string(&mode)"` finds no drive-mode conversion outside `DriveMode::wire`.
  - Browser (dev app, `tauri` bridge): the picker lists its rows with no error, and opening a scratch workspace starts a CC session.
  **Alignment questions:** none
  - [x] P1.1 `DriveMode::wire()` in `config_store` (via serde, logs a failure); used by `cc_spawn_env`, `record_remote_spawn`, `announce`; pinned in `drive_mode_serializes_to_these_literal_strings`
  - [x] P1.2 `env_drive_mode(&[(String, String)])` used by `record_remote_spawn` and `RemoteCcSession::spawn_cc`; the record test asserts the two agree
  - [x] P1.3 `resume_target` in `cc_session`: the one "what this agent can resume" rule, called by `resolve_agent_resume` and the announcement; the announcement takes the caller's home (one source); rename `unclean` → `continue_signal`; agreement test
  - [x] P1.4 inject the `.session.md` stat into `announce_actions_with`; the no-stat test
  - [x] P1.5 `SessionRegistry::spawn`: `RemoteSpawn::exit_handle()`, one derivation of the remote facts, one `home` and one `data_dir`, the transcript closure lifted to a named helper; caller guards re-spelled
  - [x] P1.6 a property statement in front of each bare `"{code}"` / `"{dense}"` guard message
  - [x] verify-auto
    - evidence: every `pnpm verify:auto` step in two lanes, all exit 0 (74 s): vitest 4,628 passed; Rust 1,904 passed, 0 failed. After the added guard: fmt, clippy and the four touched modules' tests again, green.
    - evidence: `claude_spawn_golden.txt` unchanged; no drive-mode serde conversion in production outside `DriveMode::wire`.
  - [x] verify-self — orchestrator-driven (the bridge does not reach subagents); boundary = `picker_announce_actions` and `cc_spawn` on the running dev app
    - [x] CLI outcomes — evidence: golden unchanged; agreement and no-stat tests green, their mutants (`announce-rule`, `spawn-rule`, `stat-gate`) red
    - [x] picker — evidence: `picker_announce_actions` returned `continue` for exactly the five flagged local rows; the rows show it, no error
    - [x] open `scratch-c` (labelled `continue`) — evidence: `claude --permission-mode bypassPermissions --model opus --continue`, `CLAUDESK_DRIVE_MODE=autopilot` in its env, the earlier conversation back on screen, `cc_drive_mode` → `autopilot`
  - [x] verify-human — zero admissible leaves (F11)
  - [x] verify-codify — tests written with the build, mutation-proven; the boundary test is `the_continue_label_agrees_with_what_the_spawn_resumes`
    - Test scope: full — suite not long (vitest 27–43 s, cargo test 45–50 s): 4,628 + 1,904 passed

- [x] Phase 2: The hook line's agent tag is parsed once
  **Observable outcomes:**
  - CLI: `HookEvent.agent` is a typed `HookAgent`, parsed in the deserializer; `agent::event_agent` no longer exists (`grep -rn "event_agent" src-tauri/src` finds nothing).
  - CLI: the four per-consumer tests (state, resolve, turn markers, time store) pass with their assertions unchanged, and so do the log-line tests.
  - CLI: the full gate (every `pnpm verify:auto` step) exits 0.
  - CLI (state-changing, dev app only): one real hook-script line sent to the DEV socket moves the scratch workspace's dot, and a line tagged `codex` moves nothing but is logged with ` agent=codex`.
  **Alignment questions:** none
  - [x] P2.1 `HookAgent` (untagged / known / unknown) in `agent/`, with `agent()` and `tag()`; `HookEvent.agent` uses it; the four consumers and the log line move over
  - [x] P2.2 retracted wording swept (`event_agent` in docs, comments, `arch/agent-clis.md`)
  - [x] verify-auto
    - evidence: every `pnpm verify:auto` step in two lanes, all exit 0 (66 s): vitest 4,628 passed; Rust 1,904 passed, 0 failed
    - evidence: `grep -rn event_agent src-tauri/src` → nothing; `arch/` re-worded (3 docs)
  - [x] verify-self — orchestrator-driven; boundary = the DEV hook socket and the `scratch-c` workspace
    - [x] real hook script, `UserPromptSubmit` then `Stop` — evidence: `mapped=running resolved=ws-2 outcome=emitted`, header Running; then `mapped=idle … bg=0 bg_types=-`, header Idle
    - [x] `codex` line between the two — evidence: `mapped=none resolved=none outcome=dropped agent=codex fully_idle=-`, header stayed Running
  - [x] verify-human — the one look was WAIVED by the operator ("skip", 2026-12-24), not passed
    - [x] P2.verify-human.1 main happy path in the running dev app (feature floor) — WAIVED
  - [x] verify-codify — tests written with the build, mutation-proven; nothing to add
    - Test scope: full — last phase (the verify-auto run above, on the same code): 4,628 + 1,904 passed

## Current Node
- **Path:** Feature > finalize
- **Active scope:** finalize
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Evidence
- **Phase 1 mutants** (throwaway copies): 13 of 14 killed. `env-mode-remote` survived at first (a remote spawn could lose its drive mode with nothing red), so `a_reconnect_spawn_attaches_and_registers_its_running_mode` now pins it. `stat-cap` survives as an equivalent: `agy` lacks both the `workflow` and the `session_restore_signal` cap.
- **Phase 2 mutants:** 8 of 8 killed (unknown read as Claude, empty tag, log tag, deserializer, and each of the four consumers).

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Code-Quality Review
*(2026-12-24, reviewer subagent on ship commit `15824a5`: 0 CRITICAL, 0 MAJOR, 6 MINOR. All six FIXED before finalize, none backlogged. No behaviour change found beyond the documented decisions.)*

- [x] `resolve_agent_resume` round-tripped `ResumeArg` → `ResumeArm` → `ResumeArg`: now one conditional; `guard_continue_against_transcripts` and `resume_arg_for` are gone (the guard's own test moved into `the_resume_step_asks_each_agent_only_its_own_lookup`).
- [x] `the_gate_guards_every_session_md_stat` promised more than it checked: it now pins the exact statement, and a second gate check beside `arm_available` goes red.
- [x] `HookAgent`'s variants were public: the representation is private, so `agent()` really is the only way to an `Agent`.
- [x] "THE AGENT, resolved before anything else" sat above the wrong statement in `spawn`.
- [x] The picker command's `home` comment did not name its second use.
- [x] A fourth copy of the drive-mode strings in the vocabulary test: the per-variant assertions now go through `DriveMode::wire`.

Evidence: full gate exit 0 (vitest 4,628; Rust 1,903, one fewer for the folded test); mutants `transcript-guard`, `second-gate`, `fresh-first`, `unknown-is-claude` all killed.

## Retrospect
- **What changed in our understanding:** one gap was real, not structural: nothing failed when a remote start dropped its drive mode, although the local record would still have named one. The mutants found it, not the finding.
- **Assumptions that held:** all eight findings still held against today's code; the spawn golden stayed byte-identical.
- **Assumptions that were wrong:** that a public enum was enough for the agent tag. A consumer could still match past the check, so the representation is private.
- **Approach delta:** `guard_continue_against_transcripts` was removed at review rather than kept; its rule is one conditional in `resolve_agent_resume`.

**Closure:** Requester = operator; closure notice for self-record. The hands-on look was waived, not passed.
