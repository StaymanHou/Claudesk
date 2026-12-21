---
name: jsdom-teardownlive-must-be-awaited-in-a-loop
description: In this repo's jsdom harness, `teardownLive()` is async; a test that mounts more than once must AWAIT each call, or the previous mount's PORTALED surface stays in <body> and later queries find the stale one (false failures).
metadata:
  type: project
---

`teardownLive()` (`src/components/picker/__tests__/livePicker.tsx`) unmounts inside `act`, settles, then
removes the host: it returns a Promise. `afterEach(teardownLive)` awaits it, but a call INSIDE a test (a loop
over states, or a second mount in the same test) written as a bare `teardownLive();` does not finish before
the next `mountLive`. A component that portals into `<body>` (the Phone sheet, any `.picker-dialog-layer`
surface) is not inside the host, so the old copy stays in the document and `document.querySelector` finds it
first. Found at M21 WP5 (2026-12-21): 6 "failures" in `phoneSheetNetworks.test.tsx` that all read the first
mount's sheet.

**Why:** the symptom (assertions seeing the wrong state) looks like a product bug, not a harness leak.
**How to apply:** always `await teardownLive();` inside a test; when assertions on a portaled surface disagree
with the state you just mounted, count the surfaces in `<body>` first. Related:
[[jsdom-listener-throw-is-silent-in-vitest]], [[real-xtermpane-mounts-under-jsdom]].
