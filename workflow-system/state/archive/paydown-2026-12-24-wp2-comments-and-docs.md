---
workflow: task
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
docs-only: false
---

# Task: Paydown 2026-12-24 WP2 — comments and docs only

**Workflow:** task
**State:** Completed 2026-12-24
**Created:** 2026-12-24

## Problem Statement
Eighteen findings where a comment, doc or registry says something the code does not (WBS WP2).

## Work Tree
- [x] T1 Stale claims in comments (9)
- [x] T2 Arch, `CLAUDE.md`, README, `runtimes.md` (4)
- [x] T3 Decisions D1 and D2 in `arch/time-analytics.md`
- [x] T4 Rewraps (2)
- [x] T5 Rustdoc links, then the `cargo doc` gate step (D9), in its own commit

## Current Node
- **Path:** Task > closed
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Verification Observable
**Observable:** the source diff touches comment lines only, no doc link is broken, and the whole gate passes with the new step.
**Verification command:** `git diff -U0` filtered for non-comment lines; every `verify:auto` step, run as parallel lanes.
**Expected result:** no non-comment line; all steps exit 0; a planted broken link fails the doc step.

## Verification Result
**Status:** PASS
**Date:** 2026-12-24
**Evidence:** 0 non-comment lines in `src`, `src-tauri/src`, the hook script and `Cargo.toml`; `Tests 4594 passed`; 1873 Rust tests passed; `NEGATIVE CONTROL doc exit=101`, `unresolved link to no_such_item_zz`.
**Notes:** the comment check is line-based, not the parser-token diff the WBS names; every changed line is a whole-line comment on both sides, so the two agree here.

## Retrospect
- **What changed in our understanding:** the finding's MSRV (1.82) was too low; dependencies need 1.88. The `Master::pid` doc pointed at `LinkRegistry::stop`, which is test-only: production goes through `halt`.
- **Assumptions that held:** the doc step is cheap (7 s incremental).
- **Assumptions that were wrong:** 43 links were broken, not 47 (some counted lines were other lints).
- **Approach delta:** none.
