---
workflow: task
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
docs-only: false
---

# Task: Paydown 2026-12-24 WP3 — frontend tests, guards and lint

**Workflow:** task
**State:** Completed 2026-12-24
**Created:** 2026-12-24

## Problem Statement
Nine findings: two flaky live tests, one test of the wrong failure shape, four imprecise guards, a standing lint warning and a missing policy row (WBS WP3).

## Work Tree
- [x] T1 The two flakes, each reproduced deterministically first
- [x] T2 The StrictMode test, both failure shapes
- [x] T3 The four guards
- [x] T4 Lint warning, then `--max-warnings 0`
- [x] T5 The I2 policy row + the upstream row-count drift test

## Current Node
- **Path:** Task > closed
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Verification Observable
**Observable:** each flake's cause, forced on, fails the old test and passes the new one; each changed guard fails on its own mutant; the gate is green.
**Verification command:** throwaway `zz*Slow` copies (scheduler slowed to 60 ms per task; Prompt chunk delayed 200 ms); 10 mutants, one per run; every gate step.
**Expected result:** as stated.

## Verification Result
**Status:** PASS
**Date:** 2026-12-24
**Evidence:** old tests under the forced cause: `2 failed | 5 passed`, with the recorded signatures (`to include 'pip_get_layout'`, `got xterm-helper-textarea`); new: `7 passed`. 10 of 10 mutants red. `Tests 4595 passed`; lint 0 warnings; Rust suite green.
**Notes:** with the rejection handling removed, both StrictMode cases go red, because the first case's teardown rejection lands during the second. The green state is unaffected.

## Retrospect
- **What changed in our understanding:** the boot flake's eight `transformCallback` errors were a consequence of the failure, not its cause: teardown removed the mocks before the late effects ran.
- **Assumptions that held:** the live Open Folder… tests already covered the retired source guards.
- **Assumptions that were wrong:** the lint disable "covered nothing": it hid a second report, so both lines need one.
- **Approach delta:** added a row-count drift test, since the edge-id check could not see a new policy row.
