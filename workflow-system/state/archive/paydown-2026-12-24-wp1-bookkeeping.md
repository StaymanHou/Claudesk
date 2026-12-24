---
workflow: task
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
docs-only: false  # a test (backlogHeadings) reads both backlog files
---

# Task: Paydown 2026-12-24 WP1 — backlog bookkeeping

**Workflow:** task
**State:** Completed 2026-12-24
**Created:** 2026-12-24

## Problem Statement
Thirteen settled items (10 tracked in mccc's own backlog, 1 fixed upstream, 2 closed by the operator with checks waived) still sit in the backlog as open work.

## Context
- `workflow-system/product/backlog-paydown-wbs.md` → WP1, rulings R1 and R2
- `workflow-system/state/backlog.md`, `workflow-system/state/backlog-quality-findings.md`, `CHANGELOG.md`
- Live docs that present a deleted entry as open: `CLAUDE.md`, `arch/workflow-supervisor.md`, `roadmap.md`, `.claude/memory/supervisor-activity-observable-from-cc-transcripts.md`. Provenance citations in code comments stay.

## Work Tree

- [x] T1 One CHANGELOG line per ID (13), then delete the 12 backlog entries + the m12 pointer and its body
- [x] T2 Move the deleted-export planning rule into `docs/lessons/verify-auto-gate.md`; re-point `CLAUDE.md`
- [x] T3 Correct the live docs that call the supervisor item open
- [x] T4 Second PiP reading (taken 12:08, all 4 desktops; too soon after the first, so the entry stays open with both readings)
- [x] T5 Verify: only the intended blocks left both files; the heading guard passes

## Current Node
- **Path:** Task > closed
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Verification Observable
**Observable:** Only the 13 settled blocks (plus the m12 finding body and its group heading) leave the backlog files, each with its own CHANGELOG line, and the heading guard passes.
**Verification command:** split both files on headings and diff against the pre-edit copies; `./node_modules/.bin/vitest run src/__tests__/backlogHeadings.test.ts`
**Expected result:** 13 blocks gone, only the PiP entry changed, 13 CHANGELOG lines, test green.

## Verification Result
**Status:** PASS
**Date:** 2026-12-24
**Evidence:** `backlog.md 52 -> 39`, changed: `SURFACE-2026-12-18-PIP-STUCK-ON-ONE-DESKTOP` only; `backlog-quality-findings.md 90 -> 88`, changed: none; `changelog lines 13`; `Tests  13 passed (13)`.

## Discoveries
none

## Retrospect
- **What changed in our understanding:** a backlog deletion also strands live docs that call the item open (arch, roadmap, a memory, a lesson), so those were corrected in the same commit.
- **Assumptions that held:** mccc's backlog tracks all ten asks.
- **Assumptions that were wrong:** the PiP reading could not close here; its criterion is a working day of desktop switching.
- **Approach delta:** the PiP entry stays open, carried by the WBS fold-back.
