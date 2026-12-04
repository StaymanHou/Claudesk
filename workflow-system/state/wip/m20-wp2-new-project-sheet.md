---
drive_mode: autopilot
---

# Feature: M20 WP2 — the new-project sheet

**Workflow:** feature
**State:** plan (complete)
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

- [ ] Phase 1: The new-project sheet, end to end  <!-- status: in-progress -->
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
  - [ ] P1.1 Backend folds: the `InitialSettings` rustdoc sentence (refuse-not-reset is deliberate; a draft sends only what it shows) and the `let mut project` rebind in `add_or_touch_with`. Both backlog entries deleted with their CHANGELOG lines at finalize.  <!-- status: NOT-STARTED -->
  - [ ] P1.2 `src/components/picker/newProjectSheet.ts`: `SheetDraft`, `freshSheetDraft()`, `newProjectSheetLines(draft, ctx)` (ctx = availability, profiles, gateOn, host), `applySheetAgentSwitch(draft, to)`, `sheetToInitial(draft, lines)`. Unit tests in `__tests__/newProjectSheet.test.ts` per the outcomes above. (WBS 2.1)  <!-- status: NOT-STARTED -->
  - [ ] P1.3 `NewProjectSheet.tsx`: modal portaled to `<body>` inside a fixed `.picker-dialog-layer`; native `<select>`s for agent, profile (profiles without `NEW_PROFILE_OPTION`) and drive mode (unset + `DRIVE_MODES`); free text model input (`normalizeModelValue`, hints from the shared datalist, not validated); initial focus on Open; Enter submits (form submit, including from the model field); Esc and backdrop = Cancel; renders only the lines `newProjectSheetLines` returns. Dark only, literals copied from `.confirm-dialog` / `.profile-wizard`. (WBS 2.2)  <!-- status: NOT-STARTED -->
  - [ ] P1.4 `handleOpenFolder` routing in `ProjectPicker.tsx`: listed (exact `project_path` equality against `recents`) → today's path, unchanged; unlisted → `pendingNewProject` state shows the sheet. Cancel → clear it, write nothing. Open → `addProject(path, sheetToInitial(…))`, fold into `recents`, clear, `onOpen(path, null, "no-fire", readAgent(added.agent))`; on IPC error → error toast, sheet stays open. Host input for the sheet via `hostSubstrateFor(path, hostMap)`. (WBS 2.3)  <!-- status: NOT-STARTED -->
  - [ ] P1.5 Gate guard: `"4 ROW-CELL/newProjectSheetLines"` in `armSubjects` (gate OFF → no drive-mode line; anti-vacuity gate ON + default profile + Claude → present), the subject-count text 11 → 12 in the guard's header and assertion message, and `arch.md`'s load-bearing line 11 → 12 (plus `arch/workflow-gate.md` if it carries the count) in the same commit. Render test of the real sheet with the gate OFF/ON. Mutation-prove both individually. (WBS 2.4)  <!-- status: NOT-STARTED -->
  - [ ] P1.6 Live-mount tests in `__tests__/pickerNewProjectSheetLive.test.tsx` (unlisted → sheet, Cancel/Esc, Open payload + `onOpen`, Enter from the model field, IPC error keeps the sheet); update `pickerOpenFolderLive.test.tsx`'s header comment (the unlisted path is now the sheet's file).  <!-- status: NOT-STARTED -->
  - [ ] P1.7 CSS both directions test for the sheet's classes (copy the picker-cell precedent's shape; read `App.css` via `node:fs`, never `?raw`). (WBS 2.5)  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

## Current Node
- **Path:** Feature > Phase 1 > P1.1
- **Active scope:** P1.1 (backend folds), then P1.2–P1.7 in order
- **Blocked:** none
- **Unvisited:** Phase 1 verify-auto → verify-self (WBS 2.6, live) → verify-human → verify-codify → ship → review-quality → finalize (milestone exit → product-finalize)
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
