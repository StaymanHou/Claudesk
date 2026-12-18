---
workflow: task
state: close (complete)
completed: 2026-12-18
created: 2026-12-18
drive_mode: autopilot
docs-only: false
---

# Task: Filmstrip divider between tile 5 and tile 6

**Workflow:** task
**State:** Completed 2026-12-18
**Created:** 2026-12-18

## Problem Statement
The filmstrip shows one undivided run of tiles, so it does not read like Claudesk Companion's two rows (row 1 = ⌘⇧1–5, row 2 = ⌘⇧6–9 + New workspace); a vertical divider between slot 5 and slot 6 makes the mapping visible.

## Context
- Source: inbox message `2026-12-18-claudesk-companion-m5-companion-link.md` ("The filmstrip divider" section; operator asked 2026-12-17). The rest of that message (the companion link) is routed separately: `/util-grill-me`, then a new milestone.
- `src/components/workspace/Filmstrip.tsx`: two render branches (collapsed pills, expanded tiles), both `tiles.map(...)` in ⌘⇧-digit order (`deriveTiles` in App).
- `src/components/workspace/filmstripTiles.ts`: the pure tile-list module; home for the "divider before index N?" predicate.
- Drag-reorder safety: `onStripPointerDown` resolves the press via `closest("[data-tile-index]")`, and `targetIndex` measures only `[data-tile-index]` midpoints. A divider element without that attribute is ignored by both: a press on it bails, and the midpoints are measured live, so the divider's width is accounted for.
- `src/App.css` `.filmstrip`: flex row, `gap: 8px`, 84px tall (30px collapsed).
- Render-test precedent: `__tests__/linkOverlayRender.test.tsx` (`renderToStaticMarkup` of `<Filmstrip>` under jsdom).

## Design
- **Positional, by construction:** the divider renders immediately BEFORE the tile at index 5 (0-based) in whatever order `tiles` arrives. It never attaches to a workspace id, so a drag-reorder cannot move it. Index 5 exists only once a 6th workspace is open, so "only with ≥6 tiles" falls out of the same predicate.
- **Both modes** (expanded tiles AND collapsed pills): the request is about reading slots, and the collapsed row addresses the same ⌘⇧ slots. Default taken without asking; easy to drop if wrong.
- A non-interactive `<span aria-hidden="true" class="filmstrip-row-divider">` (decorative), a 1px vertical rule in the existing grey `rgba(128, 128, 128, 0.5)`, height scaled to the mode. Dark-only, no new hue.

## Work Tree

- [x] T1 Add `ROW_DIVIDER_BEFORE_INDEX = 5` + `rowDividerBefore(index)` to `filmstripTiles.ts`, with vitest cases (4→false, 5→true, 6→false)
- [x] T2 Render the divider in both branches of `Filmstrip.tsx` (Fragment-keyed, before the tile/pill whose index satisfies the predicate)
- [x] T3 CSS: `.filmstrip-row-divider` (expanded) + collapsed-height override in `App.css`
- [x] T4 Render test `filmstripRowDivider.test.tsx`: 5 tiles → none; 6 and 9 tiles → exactly one, between the 5th and 6th tile in DOM order; a reordered tile list keeps it after the 5th child; same for collapsed; the divider carries no `data-tile-index`. Mutation-prove (break the predicate → red)
- [x] T5 `pnpm verify:auto` green

## Current Node
- **Path:** Task > close (complete)
- **Active scope:** none (archived)
- **Blocked:** none
- **Open discoveries:** none

## Act notes
- T4 mutation proof: predicate `=== INDEX - 1` → 8/10 red; divider removed from the collapsed branch only → 4/10 red (exactly the collapsed cases). Both restored, shasum-matched.
- T5: `pnpm verify:auto` EXIT=0 first run, 153s.

## Verification Observable

**Observable:** The real `Filmstrip` component, styled by the real `src/App.css` and laid out by a real browser engine, draws exactly one 1px vertical rule between the 5th and 6th tile once 6+ workspaces are open (none at 5), in both expanded and collapsed modes, and a real-mouse drag of tile 6 to the front still reorders while the rule stays after the 5th tile.
**Verification command:** Vite (`--port 1499`) serving the throwaway harness `tmp/divider-verify/` (mounts `Filmstrip` with `App.css`, `onReorder` wired to the real `reorder`); headless Playwright loads `?n=5|6|9&collapsed=0|1`, reads `getBoundingClientRect()` of `[data-testid=filmstrip-row-divider]` vs the 5th/6th tile, and drives `page.mouse` down/move/up on tile 6.
**Expected result:** n=5 → 0 dividers; n=6 and n=9 → 1 divider, width 1px, height 56px (expanded) / 18px (collapsed), `tile5.right < divider.left` and `divider.right < tile6.left`, background `rgba(128, 128, 128, 0.5)`; after the drag the order starts `w6` and the divider's previous sibling is the 5th tile (`w4`).

## Verification Result

**Status:** PASS
**Date:** 2026-12-18
**Evidence:** headless Chromium (Playwright `page.mouse`), harness served by Vite on :1499:
- `n5_c0` / `n5_c1`: `{"dividers":0}`
- `n6_c0` / `n9_c0`: `{"dividers":1,"w":1,"h":56,"between":true,"gapL":8,"gapR":8,"bg":"rgba(128, 128, 128, 0.5)","vCenterDelta":0,"prev":"w5"}`
- `n6_c1` / `n9_c1`: same with `"h":18`
- drag (n=7, w6 → front): `{"order":["w6","w1","w2","w3","w4","w5","w7"],"prev":"w4","next":"w5"}`
- press-and-drag starting ON the divider: `{"unchanged":true}`
- console: only the harness's favicon 404 + React DevTools info; no errors.
**Notes:** Rendered by Chromium, not WKWebView; the CSS is a plain flex item, so engine variance is negligible. The live tile drag still works with the divider in the strip. Harness and Vite were removed or stopped after the run. Seen in the screenshot: pressing in a strip gap (the divider passes the press through, like any gap) and dragging selects tile-name text. That is pre-existing gap behaviour, not introduced here.

## Retrospect
- **What changed in our understanding:** The strip's drag machinery already ignores anything without `data-tile-index`. A decorative child in the strip needed no change to the drag code; the live midpoint measurement absorbs its width.
- **Assumptions that held:** Positional placement by index gives "only with ≥6" and "stays put through reorder" from one predicate; both modes take the same element.
- **Assumptions that were wrong:** None.
- **Approach delta:** No surprises. Implementation matched the plan. Verify added a real-engine layout check (throwaway Vite harness + headless Playwright with a real mouse), because jsdom cannot compute geometry.

**Closure notice:** Requester = operator (via the claudesk-companion inbox), closure notice for self-record. The filmstrip now draws a thin vertical divider between tile 5 and tile 6 once a 6th workspace is open, in both expanded and collapsed modes, fixed to the slot through drag-reordering. Open six workspaces in a dev build to see it.

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
