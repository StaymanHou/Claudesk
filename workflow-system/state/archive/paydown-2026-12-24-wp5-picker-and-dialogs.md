---
workflow: feature
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
---

# Feature: Paydown 2026-12-24 WP5 — Picker and dialogs

**Workflow:** feature
**State:** Completed 2026-12-24
**Created:** 2026-12-24
**Source:** `workflow-system/product/backlog-paydown-wbs.md` §WP5 (defaults D5, D6)

## Problem Statement
Switching a picker row's agent drops the row's whole announcement, so Claude → agy → Claude within one
picker mount silently skips the next `/session-restore`. The profile switch has the opposite defect: it
leaves an untrue `↻ continue` on screen. The backend clears only the unclean-exit flag in both cases.
Five smaller findings share the surface: the overlay's focus fallback depends on a test hook, Open
Folder… can route on a list that has not loaded, two dialogs let Tab escape, and two bits of duplication.

**Design decisions**
- **Announcement rule:** both commit handlers call ONE function. It drops the row's entry only when it is
  `continue`, then re-reads `picker_announce_actions`. ⚠️ The re-read goes beyond the WBS wording and is
  needed: the flag BEATS `.session.md`, so a row showing `continue` can have a restore pointer underneath,
  and dropping alone would still miss that restore. A failed re-read keeps the dropped map. Only the
  newest re-read applies (an agent switch can fire both handlers). The `invoke` stays a single call site
  (`announceRow.test.ts` counts it).
- **Focus fallback:** `restoreFocus` uses the existing registry (`companionTargets`): the center-stage
  id's `focusTerminal()`, i.e. `ccPaneRef.focus()`. No DOM selector and no new seam.
- **Focus trap (D5):** one helper that moves focus itself on every Tab / ⇧Tab. ⚠️ Wrapping only at the
  ends is not enough: WKWebView's native Tab skips buttons by default. It acts only on keys from inside
  the dialog: `ConfirmModal` is often scoped to one panel, and Tab in the CC terminal beside it must
  stay the terminal's. Clicks inside the dialog or on its backdrop must not move focus to `<body>`.
- **Open Folder… (D6):** disabled until the first load settles, success or failure.

## Work Tree

- [x] Phase 1: Picker rows, Open Folder… and shared options
  **Observable outcomes:**
  - CLI: live picker vitest: a `restore` row switched Claude → agy → Claude opens with the `/session-restore` inject; the same test fails on today's code
  - CLI: live picker vitest: after an agent switch AND after a profile switch, a `continue` row whose re-read returns `restore` shows restore; one whose re-read returns nothing shows no announcement; other rows are unchanged
  - CLI: live picker vitest: with `list_projects` held back, `picker-open-folder` is disabled; it is enabled after the list resolves and after it rejects
  - CLI: the agent-switch dialog's text comes from the losses that opened it (`agentSwitchLosses` has one call site in `ProjectModelCell`)
  - Browser (state-changing, dev app + scratch projects): via the tauri bridge on `pnpm tauri:dev`, a scratch row with a `.session.md` still shows `↻ /session-restore` after Claude → agy → Claude; Open Folder… is enabled once rows are listed
  - Browser: the drive-mode and profile selects list the same options in the same order as before in the row, workspace header and new-project sheet
  **Alignment questions:**
  - none
  - [x] P1.1 Failing live tests for the announcement rule (agent and profile switch)
  - [x] P1.2 One announcement rule + re-read, used by both handlers
  - [x] P1.3 Hold `{ to, losses }` in `pendingSwitch`
  - [x] P1.4 Open Folder… disabled until the first load settles
  - [x] P1.5 `<DriveModeOptions />` (3 sites) and `<ProfileOptions />` (2 sites)
  - [x] verify-auto — evidence:
    - every `pnpm verify:auto` step as two lanes → 9/9 exit 0, 36 s; vitest 4600 passed, cargo 1877 passed
    - the 5 new live tests failed on the pre-change code (P1.1), pass now
  - [x] verify-self — orchestrator-driven over the tauri bridge (not exposed to subagents); boundary = the picker page in the dev app
    - [x] restore survives an agent round trip — evidence: `scratch-c` with the unclean flag AND a `.session.md`: `↻ continue` → agy (dialog named the lost ↻ continue; label gone) → claude → `↻ /session-restore`; a second round trip → `↻ /session-restore` again
    - [x] Open Folder… enabled once rows are listed — evidence: `disabled=false`, 10 rows; the held-load and failed-load cases are live vitest
    - [x] option lists unchanged in the row — evidence: profile `default, original-dev, test-test, New profile…`; drive mode `None (skills will ask), stepping, orchestrated, autopilot, fsd`. Header + sheet lists: pinned at verify-codify
    - [x] cleanup — evidence: probe pointer removed; `projects.json` unchanged; the `scratch-c` flag is to be restored after Phase 2
  - [x] verify-human — zero admissible leaves (F11)
  - [x] verify-codify — header + sheet option lists and the newest-re-read rule pinned; 6 mutants each killed individually (drop every entry; no re-read; profile handler not retiring; no newest check; never settled; options reversed)
    Test scope: full — suite not long (36 s two-lane gate)

- [x] Phase 2: Focus: overlay fallback and dialog trap
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — both findings are in the WBS
  - Requirements unchanged: yes
  - Solution still feasible: yes — `focusTerminal` is registered per workspace
  - No superior alternative discovered: yes
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: a vitest mounting the REAL `XtermPane` (xterm faked) through the real `App` shows a dismiss after a ⌘⇧digit switch focuses the new center-stage terminal; no `data-testid` or xterm class remains in `PickerOverlay.tsx`
  - CLI: vitest: in the sheet and in `ConfirmModal`, Tab and ⇧Tab cycle through every enabled control and never leave; a Tab pressed outside the dialog is not intercepted
  - Browser (dev app): via the bridge, `+` → ⌘⇧digit → Esc leaves `document.activeElement` inside the visible workspace's CC pane
  - Browser (dev app): via the bridge, repeated Tab keydowns in the new-project sheet and in a confirm dialog keep `document.activeElement` inside the dialog, also after a click on its text and on a non-dismissing backdrop
  **Alignment questions:**
  - none
  - [x] P2.1 `restoreFocus` fallback through the target registry; tests on the real pane
  - [x] P2.2 Shared focus-trap helper + unit tests
  - [x] P2.3 Use it in `NewProjectSheet` and `ConfirmModal`
  - [x] verify-auto — evidence:
    - every `pnpm verify:auto` step as two lanes → 9/9 exit 0, 35 s; vitest 4609 passed, cargo 1877 passed
    - 11 focus mutants each killed; "fallback gone" first SURVIVED (the switch itself focuses the pane), so the real-pane test now puts focus back in the overlay before Esc
  - [x] verify-self — orchestrator-driven over the tauri bridge; boundary = the picker page and the "+" overlay in the dev app
    - [x] overlay fallback — evidence: two real workspaces, `+` → ⌘⇧digit → filter refocused → Esc: focus in the VISIBLE workspace's CC pane (`xterm-helper-textarea`, not inert), overlay closed
    - [x] agent-switch confirm — evidence: Tab ×3, ⇧Tab: switch, cancel, switch, cancel; from the dialog's own text Tab → cancel; no outline; Cancel left the row on claude
    - [x] new-project sheet — evidence: Tab ×7: agent, profile, model, drive mode, cancel, open, agent; ⇧Tab ×2: open, cancel; opened through the picker's state (the native folder dialog is not drivable), so no row was written
    - [x] header + sheet option lists — evidence: both `None (skills will ask), stepping, orchestrated, autopilot, fsd`; sheet profiles `default, original-dev, test-test`
    - [x] cleanup — evidence: dev app stopped by PID; `session-state.json` restored from the backup, the other store files unchanged
  - [x] verify-human — operator: "all good" (2026-12-24)
    - [x] P2.verify-human.1 main path in the dev app: switch `scratch-c` Claude → agy → Claude; Tab in the switch dialog (feature-level look; both phases otherwise had zero leaves)
    - After the check the `scratch-c` unclean flag was still set, so the switch itself was probably not clicked through; the verdict is recorded as given. Dev app stopped, probe pointer removed, dev store equal to its backup
  - [x] verify-codify — no test missing: `focusTrapLive` (both real dialogs), `pickerFocusRealPane` (real App + Workspace + XtermPane), each mutation-proven
    Test scope: full — last phase

## Current Node
- **Path:** Feature > closed
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** two load-sensitive tests

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
- [SURFACED-2026-12-24] Phase 1 verify-auto — two tests fail when every gate step runs at once (6 lanes) and pass in the two-lane form: `print_first_and_the_alarm_bounds_a_stdin_that_never_closes` and `remoteRightPanelLive` "⌘P opens the finder and ⌘⇧F opens search"

## Code-Quality Review — 2026-12-24 (`7250efb..87c1dd4`)
0 CRITICAL, 0 MAJOR, 4 MINOR. All four FIXED in the finalize commit instead of backlogged (a paydown WP; each was a few lines):
- **MINOR (fixed)** `NewProjectSheet.submit`: after a refused open, focus never returned to Open. Now it does, only when Open was the control used; 2 tests, 2 mutants killed.
- **MINOR (fixed)** "one call per picker open" was stale in `arch/session-resumption.md` and three Rust comments.
- **MINOR (fixed)** `companionTargets.ts` did not say that desktop focus restore also uses it.
- **MINOR (fixed)** three spliced comments were not re-wrapped.

## Retrospect
- **What changed in our understanding:** the unclean flag HIDES a restore pointer, so the WBS rule (drop only `continue`) was not enough by itself; the picker must re-read after a switch.
- **Assumptions that held:** the backend clears only the flag on both switches; the companion registry already had the focus handle the fallback needed.
- **Assumptions that were wrong:** the inherited ⌘⇧digit test proved the fallback. It did not: the switch itself focuses the new pane, so the fallback could be deleted with the test green.
- **Approach delta:** the review's four MINOR findings were fixed instead of backlogged; a refused open now returns focus to Open.

**Closure:** Requester = operator; closure notice for self-record.
