# Backlog — Code-Quality Findings

This file collects findings surfaced by `feature-review-quality` between ship and finalize. Each entry is grouped under a `# <feature-name> — <YYYY-MM-DD>` header. A single pointer per feature is added to `workflow-system/state/backlog.md`.

To pick up: read the entries below, then run `/feature-refactor` to address them. To dismiss: edit the originating WIP file's `## Code-Quality Review` section and mark the line `[DISMISSED]`.

# paydown-2026-11-27-wp9-cc-session-shape — 2026-11-27

*(feature-review-quality on ship commit `ee37ae3`, window `ee37ae3^..ee37ae3`; drive_mode=autopilot. 0 CRITICAL, 0 MAJOR, 5 MINOR, all auto-backlogged.)*

## SURFACE-2026-11-27-QUALITY-WP9-DRIVE-MODE-WIRE-THIRD-COPY
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** duplication + inconsistent failure handling
- **Summary:** `cc_session::drive_mode_wire` is the third `DriveMode` → wire-string conversion, beside the inline `serde_json::to_string` in `cc_spawn_env` and the inline `to_value` chain in `announce` (`remote_cmd::drive_mode_of` is the inverse). They fail differently: `cc_spawn_env` logs a serialize failure (the WP8 M2.2 "say so, never drop silently" ruling), while `drive_mode_wire` returns `None` silently, which would record `Attach(Mode(m))` as "no mode".
- **Suggested action:** one `DriveMode::wire()` in `config_store` (via serde, so the set still has one copy), used by all three; keep the logging on failure. Pin it against `drive_mode_serializes_to_these_literal_strings`.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-ENV-DRIVE-MODE-LOOKUP-TWICE
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** duplication of two values that must agree
- **Summary:** `env.iter().find(|(k, _)| k == DRIVE_MODE_ENV)` is written in `record_remote_spawn` (the mode the start records locally) and in `RemoteCcSession::spawn_cc` (the mode put on the remote command line). The record must equal what the session runs under, but only identical code ties them together.
- **Suggested action:** one `env_drive_mode(&[(String, String)]) -> Option<&str>` helper used by both; extend the record test to assert the two agree.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-SPAWN-PARALLEL-TARGET-MATCHES
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** parallel derivation
- **Summary:** `SessionRegistry::spawn` opens with four sibling `match &target` blocks (admit, `remote_open`, `remote_transcript`, `remote_handle`) before the dispatch match. `RemoteExit` is also built from `RemoteSpawn` fields in two places (`SessionRegistry::spawn` and `remote.rs`).
- **Suggested action:** one `if let SpawnTarget::Remote(r)` that yields a small struct, or a `RemoteSpawn::exit_handle()`. Re-spell the caller guards that pin these `let` lines (`a_reconnect_spawn_attaches_…`, `remote_spawn_caller_admits_first_…`) in the same change.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-GUARD-FAILURE-MESSAGES-DUMP-BODY
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** guard precision (diagnostics)
- **Summary:** Several asserts re-spelled at WP9 in `profile_spawn_caller_orders_its_profile_decisions` and `remote_spawn_caller_admits_first_and_never_continues_from_local_transcripts` use `"{code}"` as their only message, so a red guard dumps the whole `SessionRegistry::spawn` body without naming the property that broke.
- **Suggested action:** a one-line property statement in front of each dump, as their neighbouring asserts already have.
- **Priority:** low

# m19-wp3-agy-session — 2026-12-02

*(feature-review-quality on ship commit `92aea81`, window `92aea81^..92aea81`; drive_mode=autopilot. 0 CRITICAL, 1 MAJOR, 5 MINOR, all auto-backlogged; the WIP-tree MINOR was fixed in place before finalize.)*

## SURFACE-2026-12-02-QUALITY-CONTINUE-RULE-DUPLICATED-IN-ANNOUNCE
- **Source:** feature-review-quality (M19 WP3, MAJOR)
- **Type:** tech-debt (duplicated rule; unenforced label/argv agreement)
- **Summary:** "A conversation-id agent's continue arm needs an exact key" is decided twice: in `cc_session::resolve_agent_resume` (spawn) and as a separate `match agent.cli().resume` in `announce::announce_actions_with`. The two read home from different sources (`app.path().home_dir()` vs `std::env::var_os("HOME")`), and the agy announce tests inject `has_conversation`, so nothing ties the label to what the click decides. The binding `unclean` there now means "the continue arm is earned", not "the flag is set".
- **Context:** arch §D promises "the label never promises a resume the click would not perform"; today that rests on two hand-synced copies. A third agent or any change to the resume rule must edit both, and nothing fails if only one is edited.
- **Suggested action:** One shared predicate in `cc_session` (e.g. `continue_arm_available(agent, flag_set, home, project)`) that both `spawn`'s resume step and `announce_actions_with` call, with ONE home source; rename the announce binding (`continue_signal`). Pair with `SURFACE-2026-12-02-ANNOUNCE-NO-STAT-PROPERTY-UNTESTED` (same function).
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-SPAWN-RE-RESOLVES-HOME-AND-DATA-DIR
- **Source:** feature-review-quality (M19 WP3, MINOR)
- **Type:** tech-debt (duplication in a long function)
- **Summary:** `SessionRegistry::spawn` resolves `home` once for the conversation lookup but the adjacent transcript closure calls `app.path().home_dir()` again; `app_data_dir()` is read twice (agent resolution, then `data_dir`). `spawn` is ~260 lines with a 25-line inline closure.
- **Suggested action:** Reuse `home` / `data_dir`; lift the transcript closure into a named helper. Mind the dense-text caller guards that pin `spawn`'s call text.
- **Priority:** low
- **Status:** pending

# m19-wp5-agy-status-backend — 2026-12-02

## SURFACE-2026-12-02-QUALITY-AGENT-TAG-VALIDATED-PER-CONSUMER
- **Source:** feature-review-quality (M19 WP5, MAJOR)
- **Type:** tech-debt (structural)
- **Summary:** `HookEvent.agent` stays a raw `Option<String>`, and "an unknown tag is dropped everywhere" is re-enforced at four consumers: `event_to_state` (the `?`), `status_broadcaster::resolve_event`, `has_turn_markers`, and `TimeStore::write_gated`. A doc comment ("read ONLY through `agent::event_agent`") is the only link between them, so a fifth `HookEvent` consumer gets the unvalidated string and must remember the check.
- **Context:** The exact "correct mechanism behind a caller that does not honor it" shape the `agent/` module header names as this repo's recurring defect. Behaviour today is correct and tested per consumer (mutation-proven each); this is future-reader cost.
- **Suggested action:** parse the tag once at the wire boundary (a typed tri-state, e.g. `HookAgent::{Known(Agent), Unknown}` via a custom deserializer, or a single `HookEvent::agent()` accessor with the field private), so a forgotten check is a type error. Keep the four existing tests as the regression net.
- **Priority:** medium
- **Status:** pending
