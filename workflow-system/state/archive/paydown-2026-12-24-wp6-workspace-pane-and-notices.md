---
workflow: feature
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
---

# Feature: Paydown 2026-12-24 WP6 — Workspace pane, prompt and notices

**Workflow:** feature
**State:** Completed 2026-12-24
**Created:** 2026-12-24
**Source:** `workflow-system/product/backlog-paydown-wbs.md` §WP6 (ruling R4)

## Problem Statement
With Claude Code's `tui: "fullscreen"` a CC pane draws in xterm's alternate screen, which has no
scrollback, so the header's ↑/↓ turn buttons are enabled and do nothing. The docs disagree about it: some
say CC always uses the alternate screen, `XtermPane.tsx` says it never does. Nine smaller findings share
the pane, the Prompt panel and the notices: a sent prompt's text can linger ~200 ms in the editor and
swallow a quick edit, the notice stack blocks clicks between rows, and several types and mappings are
looser than they should be.

**Design decisions**
- **R4:** the pane reports `buffer.active.type` through the EXISTING `TurnNavView` (one builder for push
  and pull), pushed on xterm's `onBufferChange`. Never read the `tui` setting. In the alternate screen both
  buttons are disabled with a tooltip reason and the `n/m` readout is empty.
- **Prompt:** `send` empties the CM6 view itself; the `value` prop then has nothing to defer.
- **OSC 52:** `onFailure` is required and `registerOsc52` builds the Mac sink itself.

## Work Tree

- [x] Phase 1: Turn buttons in a fullscreen pane (R4)
  **Observable outcomes:**
  - Browser (BEFORE any change; state-changing, dev app + scratch projects, one short turn each): in a `tui: default` pane a turn button moves `viewportY`; in a `tui: fullscreen` pane (`original-dev` profile) it moves nothing
  - Browser (dev app, after): the fullscreen pane's `workspace-turn-prev` / `-next` are disabled, their title says why, the readout is empty; the default pane's still move
  - CLI: vitest on the real `XtermPane` (faked xterm): a buffer change pushes the new state both ways; live `Workspace` test for the disabled state and title
  - CLI: `grep` finds no claim that CC always, or never, uses the alternate screen in `CLAUDE.md`, `docs/lessons/closed-cycles-m21.md`, `arch/`, `terminalScroll.ts`, `XtermPane.tsx`
  **Alignment questions:**
  - R4 in action: the disabled buttons and their tooltip wording in a fullscreen pane; now that you see it, still what you want?
  - [x] P1.1 Live confirmation in both modes, before the change — CC 2.1.358, the same two turns in each pane, ↑ then ↓:
    - `scratch-c` (`tui: default`): buffer `normal`, `viewportY` 242 → 19 → 225, readout 1/2 → 2/2
    - `scratch-a` (`original-dev`, `tui: fullscreen`): buffer `alternate`, mouse `any`, `viewportY` 0 → 0 → 0 while the readout went 1/2 → 2/2
  - [x] P1.2 The pane reports the alternate screen; the header disables with a reason
  - [x] P1.3 Correct the docs/comments (six: `arch/process-and-pty.md` also said "never")
  - [x] verify-auto — evidence: every `pnpm verify:auto` step as two lanes → 9/9 exit 0, 39 s; vitest 4614, cargo 1877; 5 mutants each killed
  - [x] verify-self — orchestrator-driven over the tauri bridge; boundary = the workspace header in the dev app
    - [x] fullscreen pane (`scratch-a`) — evidence: buffer `alternate`; both buttons disabled, both titles give the reason, readout empty after two turns; clicks change nothing
    - [x] default pane (`scratch-c`) — evidence: buffer `normal`; ↑ moved `viewportY` 422 → 309 (1/2), ↓ → 405 (2/2); usual titles
    - [x] docs — evidence: grep finds no "always" or "never" claim left; six places corrected
    - [x] align: R4 in action — evidence: screenshot of `scratch-a` + the tooltip text
  - [x] verify-human — operator: "all good" (2026-12-24)
    - [x] P1.verify-human.1 R4 in action: disabled turn buttons and tooltip wording in a fullscreen pane
  - [x] verify-codify — no test missing: `turnNavFullscreenLive` (real pane) and `turnNavControls` (real `Workspace`), mutation-proven
    Test scope: full — suite not long (39 s; the verify-auto run, no code changed since)

- [x] Phase 2: Prompt clear, notices and typings
  **Relevance check (before Phase 2):** requester still needs it: yes · requirements unchanged: yes · feasible: yes · no better alternative: yes. **Verdict:** proceed
  **Observable outcomes:**
  - CLI: vitest on the real Prompt panel: send, then deliver text within 50 ms → view and stored draft both hold exactly the new text
  - Browser (dev app): with two notices of different widths, `document.elementFromPoint` in the gap and left of the narrow row returns the pane, and each row's × still works
  - CLI: `tsc` rejects `registerOsc52(term)` without a failure sink; `osc52Text` is gone; a third-agent caps row (one CC-tier cap only) keeps that surface alone
  - CLI: `RemoteHostsSettings` drift lines all say "origin" the same way
  **Alignment questions:**
  - none
  - [x] P2.1 `send` clears the view directly
  - [x] P2.2 Notice stack lets clicks through its gaps
  - [x] P2.3 OSC 52: required failure sink, wrapper deleted
  - [x] P2.4 `OpenTimeNotice` and `FireRun.inject` typed from their sources
  - [x] P2.5 `workspaceSurfaces` per-cap mapping; `RightPanelHost` passes its agent
  - [x] P2.6 One workflow-gate name in `Workspace`; one "origin" wording
  - [x] verify-auto — evidence: two-lane gate 9/9 exit 0, 38 s; vitest 4617, cargo 1877; 7 mutants each killed; `tsc` rejects `registerOsc52(term)`
  - [x] verify-self — orchestrator-driven over the tauri bridge; boundary = the Prompt panel and the workspace notices in the dev app
    - [x] Prompt — evidence: deliver → send → view "" at 20 ms → deliver → view and stored draft both "typed right after", still so 700 ms later
    - [x] notices — evidence: rows 512 px + 97 px; `elementFromPoint` in the gap and left of the short row = the panel below; both × hit and dismissed
    - [x] cleanup — evidence: probe draft removed, dev app stopped, dev store equal to its backup
  - [x] verify-human — zero admissible leaves (F11); Phase 1 had the operator's look
  - [x] verify-codify — tests written with the build (`promptSendWiring`, `noticeStackCss`, `workspaceSurfaces`), mutation-proven
    Test scope: full — last phase (the verify-auto run; no code changed since)

## Current Node
- **Path:** Feature > closed
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Test Triage — turnNavWiring "hands the parent FRESH nav state on the turn-recorded edge"
Classification: obsolete test shape (the builder intentionally gained a fullscreen branch)
Confidence: high
Evidence: the regex spells out `turnNavView`'s whole body, and R4 adds one `if` before its return
Action: the regex now also requires the fullscreen branch; the rest is unchanged

## Test Triage — workspaceSurfacesGuard "supervisor loop is enabled only when the kind has one" + supervisorWiring "passes the M10.9 workflow gate as `enabled`"
Classification: obsolete test name (P2.6 merges two identical gate variables into `workflowEnabled`)
Confidence: high
Evidence: both guards match the removed variable's name; the expression is still `enabled: <gate> && surfaces.supervisor`
Action: the guards name `workflowEnabled`; what they require is unchanged

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Code-Quality Review — 2026-12-24 (`03e62f3..6fc26e9`)
0 CRITICAL, 0 MAJOR, 4 MINOR, all FIXED in the finalize commit:
- **MINOR (fixed)** `applyRecover` kept the deferred `setDoc` path. One `replaceText` helper now serves send and recover; test + mutant.
- **MINOR (fixed)** an orphaned comment in `Workspace.tsx`.
- **MINOR (fixed)** `turnNavWiring` transcribed the whole builder; it now asserts only the live refs and the origin's inputs; 2 mutants killed.
- **MINOR (fixed)** `surfacesForCaps` documents that a mixed agent gets a new object per call.

## Retrospect
- **What changed in our understanding:** the dead turn button was worse than dead: its counter moved. And "CC uses the alternate screen" had been recorded as both always and never; it follows the `tui` setting.
- **Assumptions that held:** the existing nav view could carry the state; the typing latch was the Prompt bug's cause.
- **Assumptions that were wrong:** text plus Enter in one injected chunk submits. A long line is taken as a paste, so a live probe must send Enter separately (the first probe run proved nothing for that reason).
- **Approach delta:** the recover path was fixed too, from the review.

**Closure:** Requester = operator; closure notice for self-record.
