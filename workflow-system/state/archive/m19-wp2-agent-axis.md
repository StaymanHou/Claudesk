---
drive_mode: autopilot
---

# Feature: M19 WP2 — the agent axis (row field, invariants, `agent_caps` funnel)

**Workflow:** feature
**State:** Completed 2026-12-02 (finalize)
**Created:** 2026-12-02
**Source:** `workflow-system/product/wbs.md` → WP2; design `workflow-system/product/arch/agent-clis.md` §A + §F (caller guard). WP1 probe closed (`workflow-system/state/archive/m19-wp1-agy-probe.md`); WP2 touches no `agy` I/O, so no probe gap.

## Problem Statement

Every later M19 WP has to ask "does this row's agent get X?". If WP3–WP6 answer that with ad-hoc `agent === "agy"` checks, the repo's recurring defect shape returns: a correct mechanism behind a caller that does not honor it. WP2 builds the axis and its one funnel first, with **no UI and no spawn change**: an `Agent { Claude, Agy }` enum mirrored in TS; a `Project.agent` field stored as an **unvalidated string** (absent → Claude; unknown → a typed refusal, never a serde failure that takes the list down); the `agy` ∧ remote and `agy` ∧ non-default-profile invariants enforced at the store and in **both** setters; a `project_set_agent` command; the `agent_caps` / `agentCaps` capability tables with a cross-language mirror tripwire; and a caller guard that confines the `agy` value to the caps modules. A row with no `agent` key must behave byte-identically to today.

## Design decisions taken at plan time (not given by the WBS)

1. **Module home:** Rust `src-tauri/src/agent/mod.rs` (new top-level module, not inside `config_store`), TS `src/state/agentCaps.ts`. The caps table is consulted by spawn, status, time-analytics and surfaces, so it should not live under the store.
2. **Typed refusal = a new `ConfigError::UnknownAgent(String)` variant.** `read_project_agent(data_dir, path) -> Result<Agent, ConfigError>`: no record or absent key → `Claude`; an unknown string → `UnknownAgent(value)` whose message names the value. WP3's spawn matches on it to refuse the open.
3. **The invariants go through the caps, never a match on `Agy`:** remote ∧ `!agent_caps(a).remote` → rejected; non-default profile ∧ `!agent_caps(a).profiles` → rejected. An **unknown** agent on a remote row is also rejected by `check_remote_invariants` (fail closed: this build cannot vouch for it).
4. **`set_project_agent` stores Claude as ABSENT** (key removed), so switching a row back to Claude restores the byte-identical pre-M19 row. Only `agy` is written.
5. **(decision) An agent CHANGE clears the row's unclean-exit flag**, like the F-b A.11 profile change. Otherwise a Claude crash flag would drive the first `agy` open's resume arm (or the reverse) against a conversation store the new agent does not own. Setting the same agent again leaves the flag alone.
6. **(decision) The caller guard is CONFINEMENT, which is stricter than "no comparison".** Outside the caps modules, production code may not contain the `agy` value at all: TS, no string or no-substitution-template literal `"agy"` (found with the TypeScript parser, so comments never count); Rust, no `"agy"` literal and no `Agy` identifier in non-test code (comments stripped, `#[cfg(test)] mod` blocks removed by brace-matching). A predicate of "comparison forms" is never complete (`==`, `matches!`, match arms, `if let`, `includes`, `switch`…), and an incomplete one makes "0 findings" meaningless. **Consequence for WP3:** per-agent spawn constants (the binary name `agy`, the exit command) live in the agent module as `Agent` methods, not as an `AGY_CMD` const in `cc_session/`. That reverses one line of arch §B (`AGY_CMD = "agy"` beside `CC_CMD`) and gets recorded there.
7. **Mirror tripwire, not codegen.** The Rust caps are two `const` literals (`CLAUDE_CAPS`, `AGY_CAPS`) and the wire strings are `pub const`s. A vitest reads `agent/mod.rs`, extracts them, and asserts equality with the TS table (snake_case ↔ camelCase), using the `announceWireVocabulary.test.ts` precedent: a non-vacuity check, a loud failure on a reshape, and the 8 field names checked in both directions.
8. ~~Dead-code ledger re-opened per item.~~ **Revised at verify-auto:** no `#[allow(dead_code)]` is needed. `read_project_agent` has a production reader in `apply_project_agent`, and the derived `PartialEq` on `AgentCaps` reads every field, so rustc never reports one unread. `tests/stale_dead_code_allows.rs` proved the planned struct-level allow stale, and it was removed.

## Work Tree

- [x] Phase 1: The agent axis, its invariants and the caps funnel
  **Observable outcomes:**
  - CLI: `cargo test --manifest-path src-tauri/Cargo.toml agent` passes, including: (a) a `projects.json` row with no `agent` key round-trips **byte-identical** through read → write; (b) a row with `"agent":"codex"` beside a normal row → `read_projects` returns BOTH rows, and `read_project_agent` on it → `Err(ConfigError::UnknownAgent("codex"))` whose message contains `codex`; (c) absent key and no record → `Agent::Claude`; (d) `set_project_agent(Claude)` removes the key from disk; (e) `set_project_agent(Agy)` on a remote row and on a non-default-profile row → `ConfigError::Invalid`, and the file is unchanged; (f) `set_project_profile(Some("neo"))` on an `agy` row → `Invalid`, and clearing is still allowed; (g) `check_remote_invariants` rejects a remote row carrying `agy` or an unknown agent; (h) an agent change clears the unclean flag, and a same-value set leaves it.
  - CLI: `agent_caps(Claude)` has all 8 fields true and `agent_caps(Agy)` all 8 false (a Rust truth-table test); `Agent::from_wire`/`as_wire` round-trip both values and reject `""`, `"Agy"`, `" agy"`.
  - CLI: `./node_modules/.bin/vitest run src/state/__tests__/agentCaps` passes: the TS truth table; the mirror tripwire (Rust wire consts == TS `Agent` values; Rust `CLAUDE_CAPS`/`AGY_CAPS` == TS `agentCaps()` field by field, 8 fields both ways; non-vacuity: Rust source > 500 chars and both consts found).
  - CLI: the **caller guard** passes on the clean tree and is **mutation-proven per subject**, each subject in its own run and restored by `cp` aside + `shasum`: (1) plant `if (agent === "agy")` in a production `.ts` file → FAIL naming the file; (2) plant `` agent === `agy` `` (template) → FAIL; (3) plant `if agent == "agy"` in a production `.rs` fn → FAIL; (4) plant `Agent::Agy =>` in a production `.rs` match → FAIL; (5) negative controls: the same plants inside a TS `//` comment, a Rust `//` comment, and a Rust `#[cfg(test)] mod tests` block → PASS. Each run prints a `Tests N` line.
  - CLI: `pnpm verify:auto` exits 0 (lint → format → tsc → check:link → vitest → cargo fmt → clippy `--all-targets -D warnings` → cargo test), including `stale_dead_code_allows` with the new per-item allows.
  - CLI (state-changing, **dev** app-data only, a scratch row under `../claudesk-scratch/`): with `pnpm tauri:dev` running, `ipc_execute_command project_set_agent {path:<scratch row>, agent:"agy"}` → ok; `list_projects` shows that row with `agent: "agy"` and every other row unchanged; `{agent:"bogus"}` → an error string naming `bogus`; `{agent:"claude"}` → the row's `agent` key is gone again. The dev picker still renders its full list after a relaunch. (Restore: set back to `claude`; never the prod app or its `projects.json`.)
  **Alignment questions:**
  - (decision) An agent change clears the row's unclean-exit flag (decision 5). Is that what you want, or should the flag survive an agent switch?
  - (decision) The caller guard confines the `agy` value to the caps modules (decision 6), which moves WP3's `AGY_CMD` into the agent module as an `Agent` method. Is a stricter guard worth that one arch-line reversal?
  - [x] P1.1 Rust `agent` module: `Agent { Claude, Agy }`; `AGENT_CLAUDE` / `AGENT_AGY` wire consts; `as_wire` / `from_wire`; `AgentCaps` (8 bools) with `CLAUDE_CAPS` / `AGY_CAPS` consts and `agent_caps()`; unit tests; `mod agent;` in `lib.rs`
  - [x] P1.2 `config_store`: `Project.agent: Option<String>` (`serde(default, skip_serializing_if)`) set to `None` at every constructor; `ConfigError::UnknownAgent`; `Project::agent()` read rule; `read_project_agent`; `set_project_agent` (Claude → absent); the agent arms of `check_remote_invariants`; the agy ∧ profile refusal in `set_project_profile`; tests (a)–(g)
  - [x] P1.3 `config_store::commands::project_set_agent` (parse via `from_wire`, clear the unclean flag on change via `session_state::clear_and_persist`) + register it in `generate_handler!`; test (h)
  - [x] P1.4 TS `src/state/agentCaps.ts`: `type Agent`, `AGENTS`, `AgentCaps`, `agentCaps()`, `readAgent(stored)` (absent → `claude`, unknown → `{ unknown: value }`); `RecentProject.agent?: string | null`; the truth-table and mirror-tripwire tests
  - [x] P1.5 The caller guard `src/state/__tests__/agentCapsFunnelGuard.test.ts` (TS via the `typescript` parser; Rust via comment-strip + test-mod removal); mutation-prove subjects (1)–(5)
  - [x] P1.6 Doc sync: arch `agent-clis.md` §A/§B/§F (module home, typed refusal, confinement guard, `AGY_CMD` → an `Agent` method) + WBS WP2 tasks
  - [x] verify-auto
    — evidence: `pnpm verify:auto` → EXIT=0, 61s (vitest `Tests 4261 passed (4261)`, 336 files; cargo lib `1564 passed; 0 failed`, every integration test ok). The one ESLint warning is pre-existing (`XtermPane.tsx:1003`, untouched). The first run failed on Prettier (my two new test files) and was fixed with `prettier --write` + `cargo fmt`.
    — evidence: `cargo test --test stale_dead_code_allows -- --ignored` → first FAILED (`src/agent/mod.rs:80` stale), then the allow was removed → `1 passed`. `cargo clippy --all-targets -- -D warnings` → clean. `cargo fmt --check` → ok.
    — evidence: `vitest run src/state/__tests__/agentCaps` → 2 files, 36 passed; `cargo test --lib agent` → 29 passed.
  - [x] verify-self
    Integration boundary: YES. Existing `set_project_profile` IPC now refuses a profile on an `agy` row, and the existing `list_projects` payload gains `agent`. Both consuming surfaces were driven live below.
    - [x] O1 store tests (a)–(h) — evidence (runner): `cargo test --manifest-path src-tauri/Cargo.toml agent` → `29 passed; 0 failed`; each letter's test body was read and asserts what it claims.
    - [x] O2 caps truth table + wire parsing — evidence (runner): `agent::tests::agent_caps_truth_table ... ok`, `agent_wire_round_trips_and_parses_exactly ... ok`.
    - [x] O3 TS caps + mirror tripwire — evidence (runner): `vitest run src/state/__tests__/agentCaps` → `Test Files 2 passed`, `Tests 36 passed`.
    - [x] O4 caller guard mutation proof — evidence (runner, independent re-run of the build-time proof): m1 TS `===`, m2 TS template, m3 Rust literal, m4 Rust `Agent::Agy =>` → each `Tests 1 failed | 24 passed (25)` naming file:line; n1/n2/n3 (TS comment, Rust comment, Rust `#[cfg(test)] mod`) → `Tests 25 passed (25)`; shasums restored; mirror flip of `AGY_CAPS.workflow` → `1 failed | 10 passed (11)`.
    - [x] O5 gate — evidence (runner): `pnpm verify:auto` → exit 0, 53s, `Tests 4261 passed`, cargo lib `1564 passed`; `stale_dead_code_allows -- --ignored` → ok.
    - [x] O6 live IPC on the dev app (orchestrator; the bridge is not exposed to subagents) — evidence: bridge port 9223 owned by the agent-launched dev binary (PID 51789, built 08:25 from the restored tree; prod PID 1359 untouched). `project_set_agent{scratch-c, agy}` → ok, and `list_projects` showed `agent:"agy"` on that row with every other row unchanged; `{bogus}` → `unknown agent "bogus" — this Claudesk runs "claude" or "agy"`; `{scratch-a (profile original-dev), agy}` → `this agent cannot use a profile…`; `{remote row, agy}` → `this agent runs only in a local project…`; existing `set_project_profile{scratch-c(agy), original-dev}` → refused, same message; `{claude}` → the list equals the baseline with no `agent` key. **Relaunch** with `agent:"agy"` on disk (PID 54798): the picker rendered and showed every row name checked, and `list_projects` → 8 rows with scratch-c `agy`. Restored to Claude; dev `projects.json` row set + timestamps equal to the pre-check snapshot.
    - [x] O6 side observation (live evidence for (h)): scratch-c carried a stale unclean flag in dev `session-state.json`, and the first agent change cleared it (the designed behavior). Restored from the snapshot afterwards (`cmp` equal).
    - [x] align: (decision) agent change clears the unclean flag — evidence: `apply_project_agent` body (`if before != Some(next) { clear_and_persist }`; an unknown stored value counts as a change); the test passes; plus the live clear seen above.
    - [x] align: (decision) confinement guard moves WP3's `AGY_CMD` into the agent module — evidence: the guard header "WHAT IT ENFORCES: CONFINEMENT, NOT 'NO COMPARISON'" (`agentCapsFunnelGuard.test.ts` lines 7–37); the arch line in `agent-clis.md` §B naming `Agent::binary()`.
  - [x] verify-human — operator approved both decisions 2026-12-02 (F13)
    - [x] P1.verify-human.1 (decision) Does an agent change clear the row's unclean-exit flag? → **Clear it** (as built). Operator aside: "I don't expect myself to change the agent mid project tho": input for WP4's picker agent line (an edit is rare; set it at add time).
    - [x] P1.verify-human.2 (decision) Confinement guard vs a narrower "no comparison" guard → **Keep confinement** (as built; WP3 puts the binary name and exit command on `Agent`).
  - [x] verify-codify
    Test scope: full — last phase
    Integration boundary: YES. New consuming-surface test `config_store::commands::tests::profile_apply_refuses_a_listed_profile_on_a_capless_agent_row` (the existing `set_project_profile` IPC body, with a LISTED profile on an `agy` row → refused, the flag kept, a Claude positive control). Plus `the_agent_is_serialized_onto_the_list_projects_wire` (the `list_projects` payload carries `agent`; a Claude row sends no key). Every other verified behavior already had a test from build (tests (a)–(h), the truth tables, the mirror tripwire, the guard and its fixtures). `project_set_agent`'s registration has no frontend `invoke` yet, so `invokedCommandsAreRegistered.test.ts` picks it up when WP4 adds the call.
    — evidence: mutant (the agent check removed from `set_project_profile`, 1 line confirmed changed) → `profile_apply_refuses_a_listed_profile_on_a_capless_agent_row` and `agent_row_refuses_a_profile_but_allows_clearing` both FAILED; restored (`shasum` equal).
    — evidence: `pnpm verify:auto` → EXIT=0, 53s; vitest `Tests 4261 passed (4261)`; cargo lib `1566 passed; 0 failed`; `stale_dead_code_allows -- --ignored` → `1 passed`.

## Current Node
- **Path:** Feature > complete (archived)
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Build notes (Phase 1)
- The caller guard caught a real violation on its first tree run: the `UnknownAgent` message in `config_store` named `AGENT_AGY`. The fix moved the text into `agent::known_agents()`.
- Real-tree mutation proof, 2026-12-02 (restored by `cp` + `shasum`): M1 TS `===` plant, M2 TS template plant, M3 Rust literal plant (placed AFTER the file's test mod), M4 Rust `Agent::Agy =>` arm → each FAILED, naming its file:line (`Tests 1 failed | 24 passed (25)`). N1 TS comment, N2 Rust comment, N3 Rust `#[cfg(test)] mod` with a `"}"` string → PASS (`Tests 25 passed`). Mirror tripwire: flipping `AGY_CAPS.workflow` → 1 failed; changing `AGENT_AGY` → 2 failed.

## Code-Quality Review

*(feature-review-quality on ship commit `ae37719`, window `ae37719^..ae37719`; drive_mode=autopilot. 0 CRITICAL, 1 MAJOR, 2 MINOR — all auto-backlogged to `backlog-quality-findings.md` → `# m19-wp2-agent-axis — 2026-12-02`.)*

### Strengths
- Safe storage design. The unvalidated `Option<String>` plus `skip_serializing_if` keeps the key off disk for Claude rows. An unknown value refuses only its own row through the typed `UnknownAgent`. Byte-identical round-trip and switch-back are proven.
- The invariants go through the caps on a cloned candidate before any write. They are checked in `check_remote_invariants` and in both setters, and an unknown agent on a remote row fails closed.
- The caller guard bans the value, not comparison shapes. It uses the real TS parser and a Rust lexer (nested comments, raw strings, lifetimes), with in-file mutation proofs, negative controls and a positive control.
- The mirror tripwire fails loudly on a reshape and checks the field names in both directions. The `..`-free destructure makes a ninth field a compile error.
- The consuming-surface test drives the existing `set_project_profile` body with a LISTED profile. The arch §B reversal landed in the same commit that forced it.

### Issues
**CRITICAL**
- (none)

**MAJOR**
- [`agentCapsFunnelGuard.test.ts` header; arch `agent-clis.md` §F] **The "complete predicate" claim is false with two agents.** `agent != Agent::Claude` / `agent !== AGENT_CLAUDE` means the same as "is agy", and the guard does not ban it. Production already uses that shape outside the funnel: `set_project_agent`'s `Agent::Claude => None, other => …` and `Project::agent`'s absent-means-Claude arm. WP3–WP5 are where such call sites get written, and a "skip X unless Claude" check passes green. Fix: move the absent-means-Claude storage encoding into `agent/` (`Agent::from_stored` / `to_stored`), then ban `Agent::Claude` / `AGENT_CLAUDE` comparisons outside the funnel too. At minimum, correct the "complete" wording.

**MINOR**
- [`agent::Agent::ALL`, `Agent::from_wire`] Nothing ties `ALL` or `from_wire`'s arms to the enum, and the round-trip test loops over a hand-written list (the TS `AGENTS` has the same gap). A third agent that forgets either compiles green and reads as unknown. One exhaustive-`match` helper asserted against `ALL.len()` would close it.
- [`agent::AgentCaps` comment] The per-field "read by WP3/WP4/WP5" schedule in the comment will go stale; keep only the durable `PartialEq` / no-`dead_code` reason.

### Assessment
The implementation is well built and moves the codebase forward. It is one small module with an obvious funnel, storage that follows the `profile` precedent, invariants checked before any write, and tests on the cases that matter. The real debt is the guard's one-sided ban, which should be closed (or stated honestly) before WP3 writes agent-dependent call sites. Otherwise a green guard claims more coverage than it gives, in exactly the WPs it was built for.

### If you disagree
Dismiss any finding by editing this section and marking the line `[DISMISSED]` before `feature-finalize` archives the WIP.

## Retrospect
- **What changed in our understanding:** A derived `PartialEq` reads every field, so rustc never reports an unread `AgentCaps` field. The planned per-field `#[allow(dead_code)]` ledger was unnecessary, and `stale_dead_code_allows` proved the one I wrote stale on its first run. Also, "ban the non-Claude value" is not a complete funnel guard with two agents: `!= Claude` is the same test (review MAJOR, backlogged before WP3).
- **Assumptions that held:** The `profile` storage precedent transferred exactly (unvalidated string, absent = default, refuse per row). The caps-table funnel was cheap to build first. The F-b "a change clears the unclean flag" rule transferred, and the operator kept it. The live IPC check found nothing the unit tests missed.
- **Assumptions that were wrong:** That the guard's predicate was complete: I said so in the guard header, in arch §F, and in the verify-human option the operator chose. That `AgentCaps` would need a dead-code allow until WP5.
- **Approach delta:** The guard caught a real violation on its first tree run (the `UnknownAgent` message named `AGENT_AGY` in `config_store`), which moved the text into `agent::known_agents()`. The dead-code ledger (plan decision 8) was dropped at verify-auto. Codify added one consuming-surface test (the existing `set_project_profile` body with a listed profile on an `agy` row) and one wire test. Otherwise as planned: one phase, no back-loops.

**Closure:** Requester = operator — closure notice for self-record. **Feature complete:** M19 WP2 (the agent axis) has shipped. Every project row can now name its agent CLI (`claude` by default, or `agy`), with the remote/profile invariants enforced and one `agent_caps`/`agentCaps` funnel that every later M19 WP asks. No UI yet: it is reachable through the `project_set_agent` IPC and visible on `list_projects` (WP4 adds the picker line).

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
- [NOTE-2026-12-02] WP4 (picker agent line) — operator at WP2 verify-human: "I don't expect myself to change the agent mid project". The agent is effectively chosen at add time, so WP4 can keep the edit affordance low-prominence. Carried into the WBS WP4 entry at finalize; not a backlog item.
