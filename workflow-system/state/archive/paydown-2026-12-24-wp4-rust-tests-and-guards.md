---
workflow: task
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
docs-only: false
---

# Task: Paydown 2026-12-24 WP4 — Rust tests and guards

**Workflow:** task
**State:** Completed 2026-12-24
**Created:** 2026-12-24

## Problem Statement
A flaky Rust gate, a duplicated `agy` hook test harness and three imprecise guards (WBS WP4).

## Work Tree
- [x] T1 One shared `agy` hook harness, with a longer bound for the forwarding tests
- [x] T2 The wedged-socket test can no longer hang
- [x] T3 The three guards + the empty-socket test
- [x] T4 `Agent::Claude` in the test module
- [x] T5 Repeat runs; fixed-name temp files in 5 test modules made private

## Current Node
- **Path:** Task > closed
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Verification Observable
**Observable:** with `JSON::PP` made to load in 1.3 s (a loaded machine), the old tests fail with the recorded signature and the new ones pass; every guard fails on its own mutant; repeated full runs are green.
**Verification command:** `PERL5LIB=<slow stand-in>` over the two suites; 5 mutants; the lib binary 12 times, three at a time.
**Expected result:** as stated.

## Verification Result
**Status:** PASS
**Date:** 2026-12-24
**Evidence:** old: 6+ tests red, one hang, and `the agy hook always exits 0` in the lib suite; new: `13 passed`, `157 passed`; mutants 5 of 5 red; `12 test result: ok. 1802 passed`.
**Notes:** the wedged-socket test needs the shipped 1 s bound, so on a machine too slow to load the module in 1 s five times running it fails, by name, in ~5 s. It used to hang the binary.

## Discoveries
- [SHORTCUT-2026-12-24] task-verify — the repeat runs exposed fixed names in the shared temp dir (`editor_fs`, `transcript`, `wip`): two suites at once collided. Fixed in place, re-verified by the 12 runs.

## Retrospect
- **What changed in our understanding:** the unnamed lib flake is very probably the `agy` replay in `status_broadcaster`: same script, same bound, 1800 tests in parallel. It was never caught by name, so this is inference.
- **Assumptions that held:** the hook script's own bound must not change.
- **Assumptions that were wrong:** that the flake could only fail; it could also hang.
- **Approach delta:** T5 was not planned.
