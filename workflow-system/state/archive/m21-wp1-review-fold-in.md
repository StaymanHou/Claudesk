---
workflow: task
state: close (complete)
completed: 2026-12-18
created: 2026-12-18
drive_mode: autopilot
docs-only: true
---

# Task: Fold the M21 WP1 review findings into the WBS and arch

**Workflow:** task
**State:** Completed 2026-12-18
**Created:** 2026-12-18

## Problem Statement
The 3 MAJOR + 4 MINOR findings from the M21 WP1 code-quality review (`7aaa9d3`) are in the backlog, not in the WBS/arch that WP2's `/feature-plan` will read, so WP2 would be planned without them.

## Context
- Findings: `workflow-system/state/backlog-quality-findings.md` → `# m21-wp1-platform-probes — 2026-12-18` (7 SURFACE blocks); pointer stub in `backlog.md` → "Code-quality findings — m21-wp1-platform-probes".
- Targets: `workflow-system/product/wbs.md` (WP1 plan lines, WP2 2.1/2.2/2.9, WP3 3.2, WP6, Probe outcomes), `workflow-system/product/arch/companion-link.md` (§B listener condition, §C key store, §D ring rationale, §G sheet + ⌘⇧M, §H verdict), `workflow-system/product/research.md` (Risks).
- Prior `confirm-before-an-irreversible-loss` governs the new "Reset link key" action (it drops the pairing).

## Work Tree

- [x] T1 MAJOR 2 (design): arch §C KeyStore read outcomes (found / not found / unreadable), retry rule, "Reset link key" via delete-or-advance-generation; §B listener condition gains "key readable"; §G sheet state  <!-- status: done -->
- [x] T2 MAJOR 1: WP2 2.1 (read-failure rule + retry + reset), 2.2 (explicit P-256 `generate_for`, single `ring` constructor), 2.9 (P-256 test, failed-read-leaves-item test, reset test); WP3 3.2 (sheet state)  <!-- status: done -->
- [x] T3 MAJOR 3: WP6 tasks for firewall-on prompt, signed-build Local Network from the phone on Wi-Fi, ⌘⇧M with text selected; "all four HOLD" → "held where observable" (arch §H, WBS Probe outcomes)  <!-- status: done -->
- [x] T4 MINORs: research.md Risks (3 lines), WBS `### Probe outcomes` → `## Probe outcomes` (2 lines), arch §G ⌘⇧M wording, arch §D ring rationale gains the LAN path  <!-- status: done -->
- [x] T5 Bump `updated:` frontmatter on the three docs  <!-- status: done -->

## Verification Observable

Verification skipped: docs-only declared at plan time. No runtime surface to verify.

## Current Node
- **Path:** Task > close (complete)
- **Active scope:** all complete, ready for close
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Retrospect
- **What changed in our understanding:** MAJOR 2 needed a design decision, not just a doc edit. An ACL that refuses a read usually refuses its delete too, so "Unpair rotates the key by deleting it" could wedge. Rotation became delete-or-advance a `key_generation` counter in `link.json`, shared by Unpair and the new Reset link key. Also, `errSecInteractionNotAllowed` cannot by itself tell "keychain still locked" from "this binary would need a prompt", so it gets automatic retries on the 5 s poll and Reset stays available in both cases.
- **Assumptions that held:** every finding mapped onto an existing WBS task or arch section. No new WP and no reordering was needed.
- **Assumptions that were wrong:** the repo-wide sweep found a fourth stale "WP6 keeps" line (WBS Probe outcomes 1.5) that the review had not listed. The fix list was a floor, not a ceiling.
- **Approach delta:** the plan was followed. Additions: WP2.7 gains `companion_key_retry` / `companion_key_reset`, WP3.6's sheet renders go from three states to four, and the three unobserved WP1 conditions are one task (WP6.5 a/b/c) rather than edits to 6.1/6.2.

**Closure notice:** Requester = operator — closure notice for self-record. The M21 WP1 review findings are folded into `wbs.md` (WP2 2.1/2.2/2.7/2.9, WP3 3.2/3.6, new WP6.5) and `arch/companion-link.md` (§B/§C key read outcomes + Reset link key, §D LAN rationale, §G sheet state + ⌘⇧M wording, §H "held where observable"). WP2's `/feature-plan` now plans against them.
