---
workflow: task
state: Completed
created: 2026-12-23
docs-only: false
---

# Task: the phone's right-panel scroll on Docs moves the document

**Workflow:** task
**State:** Completed (2026-12-23)
**Created:** 2026-12-23

## Problem Statement
With the Docs tab in front, the companion's `scroll {panel: "right"}` moves the document list instead of the rendered document.

## Context
- Source: `workflow-system/inbox/archive/2026-12-23-claudesk-companion-docs-scroll-moves-the-document.md`
- `src/companion/panelScroll.ts` `scrollSlot` picks the FIRST overflowing element; `.docs-list` precedes `.docs-content` (`DocsPanel.tsx`).
- As-built: `workflow-system/product/arch/companion-link.md` §F `scroll` row.
- Ruling: no document shown → the same "nothing to scroll" refusal, never the list.
- The phone matches `NOTHING_TO_SCROLL` EXACTLY; a reword must be told to the companion's inbox.

## Work Tree

- [x] T1 `scrollSlot`: a Docs slot scrolls `.docs-content` only
- [x] T2 tests: unit + the real DocsPanel through the bridge; exact refusal text pinned; mutation-proved
- [x] T3 arch §F row; `pnpm verify:auto`
- [x] T4 live check with the stand-in phone or the real one — PASS 2026-12-23 on the installed dev bundle (WKWebView, scratch-c, 12 docs; list 342/187 px, document 4996/671 px): real `companion-request` events; +20 → doc 360, -5 → 270, +500 → 4325 (end), +20 twice → `surface_absent` "Nothing to scroll in that direction.", -500 → 0, -20 → refused; list at 0 throughout. Not covered: the TLS leg (unchanged), the real phone.
- [x] T5 reply to the companion's inbox with the build (`2026-12-23-claudesk-docs-scroll-moves-the-document-shipped.md`)

## Current Node
- **Path:** Task > done
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Discoveries

## Retrospect
- **What changed in our understanding:** the stand-in phone was not needed: emitting `companion-request` in the running app reaches the real listener without touching the phone's pairing, and a `fetch` tap records the `companion_reply`.
- **Assumptions that held:** the companion's diagnosis was exact.
- **Assumptions that were wrong:** none.
- **Approach delta:** T4 used the webview event instead of the stand-in phone (pairing it could have replaced the real one).
