---
drive_mode: autopilot
---

# Feature: M20 WP1 — `add_project(path, initial)`, one atomic insert

**Workflow:** feature
**State:** finalize (complete)
**Completed:** 2026-12-04
**Created:** 2026-12-04

## Problem Statement

M20's new-project sheet (`workflow-system/product/arch/session-resumption.md` §S) lets the operator choose an unlisted folder's agent, profile, model and drive mode before the first spawn. Its only write must be **one atomic insert**. If WP2 had to call `add_project` and then four per-field setters, a failure halfway would leave a row with some defaults and some choices, and nothing would say which. This WP adds an optional `initial: InitialSettings` to `add_project`. It is applied **only on insert**, in the same `update_projects` closure, through the same normalizations the per-field setters use, and the candidate row is checked by `check_agent_invariants` before anything is written. With no `initial`, the command behaves exactly as today. With `initial` on a path that is already listed (a stale `recents`), the row is only touched, never overwritten. WP2 (the sheet) is the first caller that passes `initial`. No 3rd-party dependency.

## Work Tree

- [x] Phase 1: The atomic insert + its typed frontend wrapper
  **Observable outcomes:**
  - CLI: `cargo test --manifest-path src-tauri/Cargo.toml config_store` passes, including new tests showing:
    - an insert with `initial` stores each value, normalized: profile `" default "` → absent, model `"  "` → absent, agent `claude` → absent key, `agy` → `"agy"`, the drive mode as its wire string;
    - `initial` on an already-listed path changes only `last_opened_at`;
    - `agy` + a non-default profile returns `Err` and leaves `projects.json` byte-identical;
    - `initial: None` writes exactly what today's `add_or_touch` writes.
  - CLI: each of two mutants, applied alone, turns at least one of those tests red: (a) apply `initial` on the existing-row branch too; (b) skip `check_agent_invariants` on insert. The run is green again after the file is restored (`shasum` matches the aside copy).
  - CLI: `pnpm verify:auto` exits 0.
  - Bridge (state-changing, DEV app data only: `com.claudesk.app.dev`, a scratch path under `../claudesk-scratch/`): on a running `pnpm tauri:dev`, `invoke("add_project", {path: <scratch>, initial: {agent: null, profile: null, model: "opus", driveMode: "autopilot"}})` returns a record with `default_model: "opus"` and `default_drive_mode: "autopilot"`, and the dev `projects.json` row shows both. A second call on the same path with a different `initial` returns the row unchanged apart from `last_opened_at`. Clean up with `remove_project` on the scratch path; the dev row set then equals the set before the check.
  - Bridge: Open Folder… still works on a listed folder (it now goes through the typed wrapper): `add_project` is called with no `initial` (or `initial: null`), and the picker shows no error toast.
  **Alignment questions:**
  - none (backend-only; no operator-visible change until WP2)
  - [x] P1.1 Extract `normalize_profile(Option<String>) -> Option<String>` (trim; blank or `"default"` → `None`) from `set_project_profile`, which then calls it. `normalize_model` already exists. Existing tests stay green, unchanged.
  - [x] P1.2 `InitialSettings { agent: Option<String>, profile: Option<String>, model: Option<String>, drive_mode: Option<DriveMode> }` (serde, camelCase wire), with a `fn apply_to(&self, &mut Project) -> Result<(), ConfigError>` that sets `agent` via `Agent::from_wire` (unknown → `UnknownAgent` error; Claude → absent key via `to_stored`), `profile` via `normalize_profile`, `default_model` via `normalize_model`, and `default_drive_mode`.
  - [x] P1.3 `add_or_touch_with(data_dir, path, now_ms, initial: Option<&InitialSettings>)`: in the insert branch only, apply `initial` to the new `Project`, run `check_agent_invariants`, then push. `add_or_touch` delegates with `None`, so `record_open` and every existing caller are unchanged.
  - [x] P1.4 `commands::add_project` gains `initial: Option<InitialSettings>` and calls `add_or_touch_with`. Update the doc comment calling `record_open` a byte-identical alias (it is now the alias with no `initial`).
  - [x] P1.5 Rust tests for the four behaviors in the first CLI outcome (TempDir; byte-identical checks read the file bytes).
  - [x] P1.6 Frontend: `addProject(path, initial?)` typed wrapper (`src/components/picker/addProjectIpc.ts`, exporting the `InitialSettings` TS type), and `handleOpenFolder` uses it instead of the raw `invoke("add_project", …)`, so the wrapper has a live caller from this WP on. A vitest checks the wrapper sends `{ path, initial: null }` when `initial` is omitted and passes it through when given (`mockIPC`).
  - [x] verify-auto
    — evidence: `pnpm verify:auto` → EXIT=0 (72 s): eslint 0 errors (1 pre-existing warning, `XtermPane.tsx`, untouched), prettier, tsc, check:link, vitest `Tests 4389 passed (4389)`, cargo fmt (first run caught a formatting diff in the new test; `cargo fmt` applied, re-run green), clippy `-D warnings`, cargo test `1655 passed; 0 failed` (lib).
    — evidence: `cargo test --lib config_store::tests::initial` → 7 passed; plus `no_initial_writes_exactly_what_add_or_touch_writes` (8 new tests total); `vitest addProjectIpc.test.ts` → 2 passed.
    — evidence (mutation, each alone, restored by `cp` from an aside copy + `shasum` match): (b) invariant check made a no-op (`let _ = check_agent_invariants(..)`) → `initial_that_breaks_an_agent_invariant_is_refused_and_writes_nothing` FAILED; (a) `initial.apply_to(existing)` added to the existing-row branch → `initial_on_an_already_listed_path_only_touches_the_row` FAILED. Restored → 7/7 green.
  - [x] verify-self
    - [x] CLI outcomes 1–3 (tests, two mutants, `pnpm verify:auto`) — evidence: the verify-auto evidence above (same commands; not re-run).
    - [x] Bridge: insert with `initial` (state-changing, dev app data only, declared) — evidence: `driver_session status` → `identifier: com.claudesk.app.dev` (not prod); `__TAURI_INTERNALS__.invoke("add_project", {path: <claudesk-scratch>/m20-wp1-probe, initial: {agent:null, profile:null, model:"opus", driveMode:"autopilot"}})` → record `default_model: "opus"`, `default_drive_mode: "autopilot"`, no `agent`/`profile` key; dev `projects.json` row identical.
    - [x] Bridge: `initial` on the now-listed path is ignored — evidence: second call with `{agent:"agy", model:"sonnet", driveMode:"fsd"}` → same record, only `last_opened_at` changed (1796392667273 → 1796392676507), still Claude/opus/autopilot.
    - [x] Cleanup — evidence: `remove_project` → ok; dev row set before vs after (`sorted(project_path)`) `diff` → equal; scratch dir removed.
    - [x] Consuming surface (integration boundary: "Open Folder…" in `ProjectPicker`) — evidence: NEW live jsdom test `pickerOpenFolderLive.test.tsx` drives the real picker: click `picker-open-folder` → `plugin:dialog|open` answered with a listed path → `add_project` called with `{path, initial: null}` → `onOpen(path, null, "no-fire", "agy")` (1 passed). Mutation: reverting the call site to the raw `invoke("add_project", {path})` → the test FAILED; restored (shasum match). Live app after the reload: `#root` has children, `picker-open-folder` present, no toast.
    - [x] Native folder dialog itself  <!-- status: UNVERIFIED: undrivable — NSOpenPanel is outside the webview (the bridge cannot reach it), and osascript targeting by app name would hit the PROD app (memory `verify-self-dev-vs-prod-process-name-collision`); the chain behind it is covered by the jsdom test above, and the call site is unchanged apart from the wrapper -->
  - [x] verify-human
    - [x] P1.verify-human.1: Open Folder… → pick the listed `claudesk-scratch/scratch-a` in the native dialog on the running dev app → it opens as before (workspace appears, no error toast) — operator, 2026-12-04: "all good"
  - [x] verify-codify
    Test scope: full — last phase
    — evidence: no new tests needed beyond those already written and mutation-proven: Rust `config_store::tests::initial_*` + `no_initial_writes_exactly_what_add_or_touch_writes` (8), `addProjectIpc.test.ts` (2), and the consuming-surface test `pickerOpenFolderLive.test.tsx` (1; Open Folder… → `add_project {path, initial: null}` → `onOpen(.., "no-fire", row agent)`). First full run failed `prettier --check` on the new test file (formatting only, no test failure); `prettier --write` on the three new files, re-run: `pnpm verify:auto` → EXIT=0 (59 s), vitest `Test Files 342 passed`, `Tests 4390 passed`, cargo test 1726 passed / 0 failed.

## Ship
- Full suite: reused the last-phase codify run (`Test scope: full — last phase`, `pnpm verify:auto` EXIT=0: 4390 vitest, 1726 cargo). Lint + format re-run at ship: clean (1 pre-existing ESLint warning in `XtermPane.tsx`).
- Committed to `main`, not pushed (pushes go with the next `/release`).

## Code-Quality Review — m20-wp1-atomic-insert

*(ship commit `94c21e5`, window `94c21e5^..94c21e5`; reviewer subagent; drive_mode=autopilot → 2 MINOR auto-backlogged)*

### Strengths
- The insert really is atomic: apply → `check_agent_invariants` on the candidate → push, all inside one `update_projects` closure. "Refused writes nothing" holds by construction (the single-funnel guard).
- `normalize_profile` was extracted and is shared with `set_project_profile`, so the two paths cannot drift on what "default" means (arch §S.2).
- The insert-only rule carries its reason in the rustdoc (a stale `recents` must not become a silent settings reset), is pinned by a test, and both mutants were caught.
- The byte-identical "no initial" contract is tested on the file bytes, for `None` and for an all-`None` default.
- The typed wrapper has a live caller from this WP on, and the consuming surface has a real-picker jsdom test.

### Issues
**CRITICAL**
- (none)

**MAJOR**
- (none)

**MINOR**
- [`config_store/mod.rs`: `InitialSettings` rustdoc] It claims setter parity, but the insert REFUSES `agy` + profile where `set_project_agent` RESETS the profile; the null-for-hidden-lines contract is written only in `addProjectIpc.ts`. → `SURFACE-2026-12-04-QUALITY-INITIAL-SETTINGS-DOC-OVERSTATES-SETTER-PARITY`
- [`config_store/mod.rs`: `add_or_touch_with` insert branch] A redundant `let mut project = project;` rebind. → `SURFACE-2026-12-04-QUALITY-ADD-OR-TOUCH-WITH-REDUNDANT-REBIND`

### Assessment
A small, well-built backend seam that does exactly what arch §S.2 asks for, with behavior-level tests (byte-level where the contract is bytes) and mutation evidence for both failure modes that matter. The only gap is one doc sentence about the refuse-vs-reset asymmetry for an `agy` + profile combination.

### If you disagree
Mark a finding `[DISMISSED]` here before `feature-finalize` archives this file.

## Retrospect
- **What changed in our understanding:** the insert and the per-field agent setter answer an `agy` + profile combination differently by design (refuse vs. reset); that asymmetry is now written down in arch §S.2's as-built note rather than only on the TS side.
- **Assumptions that held:** every normalization the insert needed already existed or extracted cleanly (`normalize_model`, the inline profile rule → `normalize_profile`, `Agent::from_wire`/`to_stored`, `check_agent_invariants` on a candidate row); one closure was enough for atomicity.
- **Assumptions that were wrong:** the bridge's `ipc_execute_command` refuses app commands ("Unsupported Tauri command"), so the live check went through `__TAURI_INTERNALS__.invoke` in `webview_execute_js` (fire-and-forget, read back from `window`).
- **Approach delta:** the consuming-surface test (`pickerOpenFolderLive.test.tsx`) was written at verify-self rather than codify, because the native folder dialog is undrivable live and a jsdom mount of the real picker was the strongest reachable check; codify then had nothing to add.

**Closure:** Requester = operator — closure notice for self-record. **Feature complete:** M20 WP1 has shipped. `add_project` now accepts the new-project sheet's settings as one atomic, insert-only write. Nothing is visible yet; WP2's sheet is the first caller that passes settings.

## Current Node
- **Path:** Feature > done (archived)
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none (single phase); then M20 WP2 (the new-project sheet) as its own feature
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
[NOTE-2026-12-04] P1.verify-self — the `feature-verify-self-runner` subagent was NOT spawned: the only outcomes left to drive were the `tauri` MCP bridge ones, and the bridge tools are not exposed to subagents (memory `mcp-bridge-tools-not-exposed-to-subagents`); the CLI outcomes were already evidenced at verify-auto. Driven from the orchestrator instead.
