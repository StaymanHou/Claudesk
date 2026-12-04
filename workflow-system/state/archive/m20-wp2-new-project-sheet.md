---
drive_mode: autopilot
---

# Feature: M20 WP2 — the new-project sheet

**Workflow:** feature
**State:** Completed 2026-12-04 (finalized)
**Created:** 2026-12-04

## Problem Statement

Picking an **unlisted** folder in Open Folder… today inserts a row with every spawn-time setting at its default and spawns at once, so a project that should run `agy`, a named profile, a model override or a drive mode spawns wrong the first time, and the operator fixes the row afterwards. M20 (operator ruling at the 2026-12-04 grilling) puts a small **settings sheet** in front of that first spawn: agent, profile, model, drive mode; Cancel / Open; Enter = Open on the defaults. The sheet holds a **draft** and writes once, through WP1's atomic `add_project(path, initial)` (`94c21e5`), which applies `initial` on insert only. A listed folder, Add Remote Project… and row opens are unchanged. Design: `arch/session-resumption.md` §S.1, §S.3, §S.4 and the WP1 ⚙️ as-built note under §S.2. WBS: `wbs.md` → WP2 (2.1–2.6). This WP is the M20 milestone exit.

**Inherited decisions (from the grilling, the arch and WP1; not re-decided here):**
- The sheet's lines derive ONLY from the row's funnels: `agentLineFor`, `agentCaps`, `isWorkflowApplicable`. Agent first; a switch in the draft resets the dependents the new agent hides and asks no confirmation (`[PRIOR: a-choice-that-decides-relevance-leads-and-resets-its-dependents]`; `[PRIOR: confirm-before-an-irreversible-loss]` does not fire, as nothing is stored before Open).
- **It sends only what it shows.** A hidden line goes as `null`. The backend REFUSES `agy` + a non-default profile on insert (it does not reset), so a mismatch is a caller bug.
- The host input comes from `hostSubstrateFor(path, hostMap)` (a local path → `"local"`), never a `"local"` literal at the call site (`workflowApplicableGuard.test.ts`).
- Inputs come from the picker's once-per-mount reads (agent availability, profile list without `NEW_PROFILE_OPTION`, the gate). No new IPC.
- The drive-mode line is arm 4's 12th subject (`"4 ROW-CELL/newProjectSheetLines"`), not a seventh arm.
- No installed-build WP: M20 changes no PATH, env or spawn mechanics. ⚠️ If a change here touches spawn or env after all, flag it: that brings the installed-build WP back.

**Defaults this plan takes (operator did not specify; each is an Alignment question below):**
- The draft starts as a fresh row: Claude, default profile, no model, drive mode unset ("None (skills will ask)"). So Enter-on-defaults writes what today's Open Folder… writes.
- The profile line shows whenever the agent has the `profiles` cap, even when only `default` is listed (the row's own rule: its profile line is always present for such an agent).
- The sheet's title names the folder's basename, and its path is shown under the title.

**Backlog folded in (same seam, delete on resolve with a `**Backlog resolved:**` CHANGELOG line each):**
- `SURFACE-2026-12-04-QUALITY-INITIAL-SETTINGS-DOC-OVERSTATES-SETTER-PARITY`: one sentence in `config_store::InitialSettings`'s rustdoc saying the agent's reset-the-profile rule is deliberately NOT applied on insert.
- `SURFACE-2026-12-04-QUALITY-ADD-OR-TOUCH-WITH-REDUNDANT-REBIND`: `let mut project = Project { … };` directly in `add_or_touch_with`.

## Work Tree

- [x] Phase 1: The new-project sheet, end to end
  **Observable outcomes:**
  - CLI: `pnpm verify:auto` exits 0 (lint, format, tsc, check:link, vitest, cargo fmt/clippy/test).
  - CLI: `newProjectSheetLines` unit tests pass: `agy` → no profile/model/drive-mode lines; a non-default profile → no drive-mode line; gate OFF → no drive-mode line; only Claude available → no agent line; gate ON + default profile + Claude → all four lines (agent only if `agy` available) in agent → profile → model → drive-mode order. `sheetToInitial` sends `null` for every hidden line, and `applySheetAgentSwitch` to `agy` clears profile, model and drive mode in the draft.
  - CLI: `offInvariantGuard.test.ts` reports 12 subjects, including `"4 ROW-CELL/newProjectSheetLines"`; each of (a) dropping the gate from the derivation's drive-mode presence and (b) dropping the gate from the sheet's render path turns a test red (mutation-proven individually, mutation landing in executable code, a GREEN run before each mutant).
  - CLI: a jsdom live mount of the real picker (`livePicker`, `plugin:dialog|open` answered via `mockIPC`): an UNLISTED pick shows `[data-testid="new-project-sheet"]` portaled under a `.picker-dialog-layer` and sends NO `add_project`; Cancel and Esc send none and add no row; Open sends exactly one `add_project` with `{path, initial}` matching the draft (hidden lines `null`) and calls `onOpen(path, null, "no-fire", <draft agent>)`; Enter in the model field submits; a rejected `add_project` shows the error toast and leaves the sheet open. A LISTED pick still sends `initial: null` with no sheet (the existing `pickerOpenFolderLive.test.tsx` stays green).
  - CLI: a render test of the real sheet with the gate OFF has no drive-mode control in the DOM; with the gate ON + Claude + default profile it has one (anti-vacuity).
  - CLI: the CSS test passes both directions: every class the sheet emits has a rule in `src/App.css`, and every `.new-project-sheet*` rule names a class the sheet emits.
  - Browser (live, `pnpm tauri:dev`, dev identity, via the tauri bridge): with the dialog answered by calling the picker's flow through the bridge (or by `__TAURI_INTERNALS__.invoke("add_project", …)` fire-and-forget for the write check), an unlisted scratch folder (`../claudesk-scratch/scratch-*`) shows the sheet, a listed one does not; the app boots with `#root` populated.
  - CLI (state-changing, dev `projects.json` only): after Open on a scratch folder with a chosen model and drive mode, the dev `projects.json` row carries `default_model` and `default_drive_mode` as chosen (compare ROW SETS, never a shasum across a launch); after Cancel, the row set is unchanged; the spawned CC's argv (`ps`) carries `--model <chosen>`. An `agy` pick (if `agy` is available on this machine) spawns `agy` with no `--model` and the row has no `profile`/`default_model`/`default_drive_mode`. Remove the scratch rows afterwards.
  **Alignment questions:**
  - The sheet in action (screenshot, plus try it yourself: Open Folder… on a scratch folder that is not in the list): is this the sheet you meant?
  - (decision) The draft starts as a fresh row (Claude, default profile, no model, drive mode "None (skills will ask)"), so Enter on the defaults writes exactly what Open Folder… writes today. Right defaults, or should the drive mode pre-select something?
  - (decision) The profile line shows even when `default` is the only profile listed (matches the row). Keep it, or hide a one-option line?
  - (decision) Title = the folder's name, with the full path under it. Right wording?
  - Real keystrokes (the agent cannot send them): in the native dialog, pick an unlisted folder; press Enter on the sheet without touching anything → it opens on the defaults; repeat with Esc → nothing is added.
  - [x] P1.1 Backend folds: the `InitialSettings` rustdoc sentence (refuse-not-reset is deliberate; a draft sends only what it shows) and the `let mut project` rebind in `add_or_touch_with`. Both backlog entries deleted with their CHANGELOG lines at finalize.  <!-- status: done -->
  - [x] P1.2 `src/components/picker/newProjectSheet.ts`: `SheetDraft`, `freshSheetDraft()`, `newProjectSheetLines(draft, ctx)` (ctx = availability, profiles, gateOn, host), `applySheetAgentSwitch(draft, to)`, `sheetToInitial(draft, lines)`. Unit tests in `__tests__/newProjectSheet.test.ts` per the outcomes above. (WBS 2.1)  <!-- status: done -->
  - [x] P1.3 `NewProjectSheet.tsx`: modal portaled to `<body>` inside a fixed `.picker-dialog-layer`; native `<select>`s for agent, profile (profiles without `NEW_PROFILE_OPTION`) and drive mode (unset + `DRIVE_MODES`); free text model input (`normalizeModelValue`, hints from the shared datalist, not validated); initial focus on Open; Enter submits (form submit, including from the model field); Esc and backdrop = Cancel; renders only the lines `newProjectSheetLines` returns. Dark only, literals copied from `.confirm-dialog` / `.profile-wizard`. (WBS 2.2)  <!-- status: done -->
  - [x] P1.4 `handleOpenFolder` routing in `ProjectPicker.tsx`: listed (exact `project_path` equality against `recents`) → today's path, unchanged; unlisted → `pendingNewProject` state shows the sheet. Cancel → clear it, write nothing. Open → `addProject(path, sheetToInitial(…))`, fold into `recents`, clear, `onOpen(path, null, "no-fire", readAgent(added.agent))`; on IPC error → error toast, sheet stays open. Host input for the sheet via `hostSubstrateFor(path, hostMap)`. (WBS 2.3)  <!-- status: done -->
  - [x] P1.5 Gate guard: `"4 ROW-CELL/newProjectSheetLines"` in `armSubjects` (gate OFF → no drive-mode line; anti-vacuity gate ON + default profile + Claude → present), the subject-count text 11 → 12 in the guard's header and assertion message, and `arch.md`'s load-bearing line 11 → 12 (plus `arch/workflow-gate.md` if it carries the count) in the same commit. Render test of the real sheet with the gate OFF/ON. Mutation-prove both individually. (WBS 2.4)  <!-- status: done -->
  - [x] P1.6 Live-mount tests in `__tests__/pickerNewProjectSheetLive.test.tsx` (unlisted → sheet, Cancel/Esc, Open payload + `onOpen`, Enter from the model field, IPC error keeps the sheet); update `pickerOpenFolderLive.test.tsx`'s header comment (the unlisted path is now the sheet's file).  <!-- status: done -->
  - [x] P1.7 CSS both directions test for the sheet's classes (copy the picker-cell precedent's shape; read `App.css` via `node:fs`, never `?raw`). (WBS 2.5)  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (64s): eslint 0 errors (1 warning, pre-existing in the untouched `XtermPane.tsx`), prettier clean, `tsc --noEmit` clean, `check:link` clean, vitest `345 files / 4418 tests passed`, `cargo fmt --check` clean, `cargo clippy --all-targets -D warnings` clean, `cargo test` all `ok` (lib 1655 passed).
    — evidence: the 1st run failed ONE test, `agentTierGuard.test.tsx` "still 6 arms / 11 subjects", a second pin of the OFF-guard's subject count (M19's "no new arm" check), not named in the plan. Moved to 12 with its reason (arm 4's new subject); the stale count in `workspaceSurfaces.ts`'s header was corrected with it.
    — evidence: targeted: `newProjectSheetLines.test.ts` 13/13, `pickerNewProjectSheetLive.test.tsx` 11/11, `newProjectSheetCss.test.ts` 2/2, `offInvariantGuard.test.ts` 44/44 (12 subjects), `pickerOpenFolderLive.test.tsx` 1/1; mutation proofs M1–M8 in the build log.
  - [x] verify-self  <!-- status: done -->
    — runner: driven from the ORCHESTRATOR, not the `feature-verify-self-runner` subagent: the `mcp__tauri__*` bridge is not exposed to subagents (memory `mcp-bridge-tools-not-exposed-to-subagents`), and every live outcome here is a WKWebView surface. Dev app = `pnpm tauri:dev` (dev identity, Claude-marker `env -u` strip), PID 74309; prod (PID 2464) untouched. Integration boundary: Open Folder… (`ProjectPicker.handleOpenFolder`) → `add_project` → the workspace spawn, all driven below.
    — how the sheet was reached: the native folder dialog is undrivable and `__TAURI_INTERNALS__` has no `invoke` to patch (bridge caveat (l)), so the picker's `pendingNewProject` state (hook 3, located by its neighbours: filter `""` at 1, toast at 2) was dispatched with the scratch path via the ProjectPicker fiber: the state the UNLISTED branch sets. Everything after it ran on the real code. The listed/unlisted ROUTING decision itself is proven in jsdom (`pickerOpenFolderLive` + `pickerNewProjectSheetLive`, mutants M4/M5); the native-dialog pick is the operator's check.
    - [x] Boot: `#root` children 1, picker + 8 rows rendered.  <!-- status: done -->
    - [x] Gate OFF (the dev app's setting): sheet shows Agent / Profile / Model + Cancel / Open, NO drive-mode control; title "Open m20-sheet-a" + path; portaled (layer's parent = `<body>`, `position: fixed`); focus on `new-project-open`; agent options `[claude, agy]`, profile options `[default, original-dev, test-test]` (no "New profile…").  <!-- status: done -->
      — evidence: screenshot `<scratchpad>/m20-sheet-gate-off.png` (session scratchpad, not kept)
    - [x] Cancel: sheet + layer gone, `projects.json` row set unchanged (8 rows, no `m20-*`), no workspace opened.  <!-- status: done -->
    - [x] Draft resets: model `opus` + profile `test-test`, then agent → `agy` leaves only `[agent, cancel, open]`; back to `claude` → profile `""` (default), model `""` (cleared, nothing restored).  <!-- status: done -->
    - [x] Esc (synthetic keydown on the model field): sheet closed, a document-level keydown spy saw NO Escape (the overlay's listener would not fire), nothing opened.  <!-- status: done -->
    - [x] Gate ON (dev setting flipped through `workflow_set_features_enabled`, restored to OFF after): drive-mode line present, options `[None (skills will ask), stepping, orchestrated, autopilot, fsd]`; profile `test-test` removes it.  <!-- status: done -->
      — evidence: screenshot `<scratchpad>/m20-sheet-gate-on.png` (model `sonnet`, drive mode `autopilot` chosen)
    - [x] Open (CLI, state-changing, dev `projects.json`): new row `{"project_path": ".../m20-sheet-a", "display_name": "m20-sheet-a", "default_model": "sonnet", "default_drive_mode": "autopilot", "supervisor_enabled": true}`, no `agent`/`profile` key (9 rows); spawn PID 76448 (parent 74309) `claude --permission-mode bypassPermissions --model sonnet`, env `CLAUDESK_DRIVE_MODE=autopilot`, cwd the scratch folder; header reads `⇅ autopilot`; sheet gone.  <!-- status: done -->
    - [x] `agy` via the "+" overlay picker: sheet lines `[agent]` only; Open → row `{"agent": "agy", "supervisor_enabled": true, …}` with no profile / model / drive mode; spawn PID 76798 `agy --dangerously-skip-permissions`, NO `CLAUDESK_DRIVE_MODE`, NO `CLAUDE_CONFIG_DIR`, cwd `m20-sheet-b`; overlay closed, 2 workspaces.  <!-- status: done -->
    - [x] Cleanup: both rows removed (`remove_project`), gate back OFF (`settings.json` `false`), dev stack (74309, 74139, 74271, 74277) SIGTERMed by PID, its `claude`/`agy` children gone, scratch folders (empty) removed. Dev `projects.json` back to 8 rows.  <!-- status: done -->
    — align (captured, not judged): the two screenshots above are the evidence for "is this the sheet you meant?" and the title/path wording; the defaults question is shown by the gate-ON shot's untouched state in the gate-OFF shot (claude / default / empty model).
    — note (not blocking): the sheet's `.picker-dialog-layer` dims the picker only slightly against its already-dark background (rgba(0,0,0,0.5), the existing layer's value).
  - [x] verify-human  <!-- status: done — VH1–5 approved ("all good"); VH6 WAIVED by the operator -->
    - [x] P1.verify-human.1 (a) Happy path in the running app: Open Folder… on a folder NOT in the list → the sheet; pick settings → Open; "is this the sheet you meant?"  <!-- status: done; operator 2026-12-04: \"all good\" -->
    - [x] P1.verify-human.2 (c, decision) Defaults: the draft starts as a fresh row (claude / default / empty model / drive mode None), so Enter on the defaults = today's Open Folder…  <!-- status: done; operator 2026-12-04: \"all good\" -->
    - [x] P1.verify-human.3 (c, decision) The profile line shows even when `default` is the only profile listed (the row's rule)  <!-- status: done; operator 2026-12-04: \"all good\" -->
    - [x] P1.verify-human.4 (c, decision) Wording: title "Open <folder name>" with the full path under it  <!-- status: done; operator 2026-12-04: \"all good\" -->
    - [x] P1.verify-human.5 (c, decision) An `add_project` error shows INSIDE the sheet (which stays open), not as the picker toast (the plan said toast)  <!-- status: done; operator 2026-12-04: \"all good\" -->
    - [x] P1.verify-human.6 (d) Real keystrokes + the native dialog: Enter on an untouched sheet opens on the defaults; Esc adds nothing, and leaves the "+" overlay open  <!-- status: WAIVED by the operator 2026-12-04 (\"skip vh6\"); NOT verified: real Enter/Esc keystrokes and the native-dialog pick were not exercised by anyone. jsdom covers the form submit + Esc handler, live covers the synthetic Esc -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    — evidence: `pnpm verify:auto` → EXIT=0 (58s): vitest 345 files / 4419 tests passed, cargo test lib 1655 passed, clippy/fmt/tsc/check:link clean (eslint: the 1 pre-existing `XtermPane.tsx` warning).
    — coverage map (approved behaviour → test that fails if it breaks): unlisted → sheet, Cancel/Esc write nothing, Open payload + `onOpen`, agy hides + sends null, only-Claude no agent line, implicit submit, error stays in the sheet (VH5), gate OFF/ON + profile hides drive mode → `pickerNewProjectSheetLive.test.tsx` (the consuming surface: Open Folder… → `add_project` → `onOpen`); listed → no sheet → `pickerOpenFolderLive.test.tsx`; defaults (VH2) → "Open on the defaults sends a fresh row's settings"; profile line with no listed profile (VH3) → `newProjectSheetLines.test.ts`; draft resets + hidden-never-sent → `newProjectSheetLines.test.ts`; arm 4 subject → `offInvariantGuard.test.ts`; CSS both ways → `newProjectSheetCss.test.ts`; backend insert-only/refuse → WP1's `config_store::tests::initial_*` (unchanged).
    — NEW at codify: (1) the approved wording (VH4) pinned exactly: title `Open brand-new`, path line = the full path; (2) because VH6 (real keystrokes) was WAIVED, "Esc in the sheet closes only the sheet; the overlay stays open" on the REAL `PickerOverlay` + `ProjectPicker`, with a positive control (the same Esc on `<body>` after the sheet closes DOES dismiss the overlay). Mutation-proven: removing the sheet's key `stopPropagation` turns both Esc tests red; restored by `cp` + shasum.

## Current Node
- **Path:** Feature > done (finalized 2026-12-04)
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** product-finalize (M20 milestone close)
- **Open discoveries:** none

## Code-Quality Review — m20-wp2-new-project-sheet (ship `50fd93f`, reviewed 2026-12-04)

### Strengths
- `newProjectSheetLines.ts` turns every rule into a pure value derived from the row's own funnels (the workflow funnel handed in as a callback), so the sheet and the row it creates cannot disagree, and the component decides nothing.
- Two layers keep a hidden value from being sent (`applySheetChange` clears it, `sheetToInitial` nulls it anyway), matching the backend's refuse-not-reset; the "hidden line is NEVER sent" test exercises the second layer on its own.
- `addAndOpen` gives the listed re-pick and the sheet's Open one path, carrying the `"no-fire"` door and record-agent rule over unchanged.
- The gate-guard work is careful: the sheet is a subject of arm 4 with anti-vacuity, its caller half is tested on a live mount, and the 11 → 12 count moved across every current-truth site in one commit.
- The live tests drive the real IPC chain; Esc-in-overlay uses the real `PickerOverlay` with a positive control; the CSS pin checks both directions.

### Issues
**CRITICAL**
- (none)

**MAJOR**
- (none)

**MINOR** (all auto-backlogged per drive_mode=autopilot → `backlog-quality-findings.md` `# m20-wp2-new-project-sheet — 2026-12-04`)
- [`ProjectPicker.handleOpenFolder`] "Listed?" reads `recents` before the first list load; a listed folder picked then shows the sheet and its choices are silently dropped (`SURFACE-2026-12-04-QUALITY-SHEET-ROUTES-ON-PRE-LOAD-RECENTS`).
- [`agentTierGuard.test.tsx`] re-pins the OFF-guard's subject total (`SURFACE-2026-12-04-QUALITY-AGENT-TIER-GUARD-REPINS-SUBJECT-TOTAL`).
- [`announceRow.test.ts`] Open Folder… source guards keyed on the local name `picked` (`SURFACE-2026-12-04-QUALITY-OPEN-FOLDER-GUARDS-KEYED-ON-LOCAL-NAME`).
- [`arch/workflow-gate.md` M19 section, `arch/agent-clis.md`] "6 arms / 11 subjects" reads as current (`SURFACE-2026-12-04-QUALITY-M19-SUBJECT-COUNT-READS-CURRENT`).
- [`NewProjectSheet.tsx`] `aria-modal` without a focus trap, shared with `ConfirmModal` (`SURFACE-2026-12-04-QUALITY-SHEET-ARIA-MODAL-WITHOUT-FOCUS-TRAP`).
- [`NewProjectSheet.tsx`] drive-mode / profile option markup copied across surfaces (`SURFACE-2026-12-04-QUALITY-DRIVE-MODE-SELECT-OPTIONS-TRIPLICATED`).

### Assessment
Well built and a net improvement. A pure line-derivation module taking the funnel as a picker-built callback keeps every gating rule behind its existing funnel without special-casing the funnel guard; the guard was extended as a subject, not an arm; the two Open Folder… paths share one add-and-open path. Tests are pitched at the right levels and mutation-proven. What remains is small: an acknowledged race window, duplicated/name-coupled guards, as-of drift in two arch lines, and copied option markup.

### If you disagree
Mark a finding `[DISMISSED]` here before `feature-finalize` archives the WIP.

## Build log (Phase 1, 2026-12-04)

- **As built, deviations from the plan text (none change behavior the plan promised):**
  - The pure module is `newProjectSheetLines.ts`, not `newProjectSheet.ts`: the latter collides case-insensitively with `NewProjectSheet.tsx` on macOS (`tsc` TS1149; memory `macos-case-collision-module-naming`).
  - The derivation takes the funnel as a CALLBACK (`ctx.workflowApplicable(profile, storedAgent)`), not the raw gate + host. `workflowApplicableGuard.test.ts` requires every `isWorkflowApplicable` call to take its host from `hostSubstrateFor(`/… and its agent from `readAgent(`, and forbids reading the picker's `gateOn` binding anywhere but as the funnel's first argument. So the picker builds the closure (the `cellLines` precedent: the derivation takes the funnel's output). The draft holds the agent in its STORED form (`null` = Claude Code) so the closure's agent arg is `readAgent(agent)`.
  - `applySheetAgentSwitch` became `applySheetChange(draft, change, ctx)`: every edit (agent OR profile) clears what it hides, so a non-default profile clears the drive mode too.
  - An `add_project` error shows INSIDE the sheet (`new-project-sheet-error`), not as the picker toast: the toast would sit behind the sheet's backdrop. The sheet stays open and Open re-enables.
  - `addAndOpen(picked, initial)` is shared by the listed re-pick and the sheet's Open; the parameter keeps the name `picked` so `announceRow.test.ts`'s two source guards still pin the one Open Folder… `onOpen` call.
  - `MODEL_HINTS_ID` exported from `ProjectModelCell.tsx` so the sheet's model field uses the shared datalist.
- **Mutation proofs (each alone, landed in executable code, GREEN before, restored by `cp` + shasum):** M1 derivation `if (true)` for the drive-mode line → 9 red incl. both arm-4 sheet tests; M2 picker closure gate `true` → the live gate-OFF test red, `offInvariantGuard` green (the machine/caller split, as designed); M3 `sheetToInitial` sends a hidden profile → red; M4 listed pick shows the sheet → `pickerOpenFolderLive` red; M5 unlisted skips the sheet → 11 red; M6 sheet renders all four lines regardless → 4 red; M7 sheet's key `stopPropagation` removed → the Esc-reaches-document test red; M8 a renamed class → both CSS directions red.

## Retrospect
- **What changed in our understanding:** the design's "the derivation calls `isWorkflowApplicable` with the host from the host funnel" could not be written as stated: the funnel guard pins every call site's host and agent to seam calls and forbids passing the picker's raw `gateOn` anywhere. The workable shape is the `cellLines` one, the derivation takes the funnel's output, here as a picker-built callback because the draft's profile and agent change it. Also, the OFF-guard's subject total is pinned TWICE (`offInvariantGuard` and M19's `agentTierGuard`); the plan knew only the first.
- **Assumptions that held:** WP1's atomic insert-only write was enough for the sheet to need no other backend change; the sheet could derive every line from the row's existing funnels; the arm-4 subject + live caller test split the MACHINE/CALLER proof exactly (the always-ON-gate mutant turned only the live test red); no spawn/env mechanics changed, so no installed-build WP.
- **Assumptions that were wrong:** the module name `newProjectSheet.ts` (case-collides with `NewProjectSheet.tsx` on macOS: the trap was already in memory and still hit); a picker toast for an add error (it would sit behind the sheet's backdrop); that `applySheetAgentSwitch` alone covers the reset (a profile change hides the drive mode too).
- **Approach delta:** one phase as planned. Deviations, all recorded in the build log and arch §S.3's as-built note: the renamed module, the callback funnel with a stored-form agent in the draft, `applySheetChange` for every edit, the in-sheet error, `addAndOpen` shared with the re-pick. Live verify-self ran from the orchestrator (the bridge is not exposed to subagents) and reached the sheet by setting the picker's state, the native dialog being undrivable. VH6 (real keystrokes) was WAIVED by the operator; verify-codify added the real-`PickerOverlay` Esc test in its place.

**Closure (requester = operator, closure notice for self-record):**
> **Feature complete:** M20 WP2, the new-project sheet, has shipped. Open Folder… on a folder not yet in the list now asks for its agent, profile, model and drive mode (Enter = the defaults) before the first spawn, and writes them once with the insert. See it with `pnpm tauri:dev` → Open Folder… → any unlisted folder.

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
