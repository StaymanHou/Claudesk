---
name: end-state-already-reached-by-a-sibling-mechanism
description: A test asserting an end state passes with the code under test deleted when another mechanism already produced it; undo that state just before the step under test
metadata:
  type: feedback
---

A test that asserts only an END state can be satisfied by a different mechanism earlier in the same scenario. Seen 2026-12-24 (paydown WP5): "dismissing the + overlay after a ⌘⇧digit switch focuses the new pane" stayed green with `restoreFocus`'s fallback deleted, because the switch itself had already focused that pane. The inherited test had the same hole.

**Why:** the mutant "delete the fallback" was the only thing that showed it; the test read as a faithful end-to-end scenario.

**How to apply:** right before the step under test, put the system in a state where the asserted outcome is NOT yet true (there: focus the overlay's filter again) and assert that too. Always include the "delete the whole feature" mutant, not only its variations. Related: [[mutant-survives-because-its-line-never-executes]], [[behavioral-test-can-still-be-an-equivalent-mutant]].
