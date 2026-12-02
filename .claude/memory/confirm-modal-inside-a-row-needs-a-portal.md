---
name: confirm-modal-inside-a-row-needs-a-portal
description: The shared ConfirmModal's backdrop is `position:absolute; inset:0` — rendered inside a picker row/cell it fills that ROW and inherits the cell's no-wrap/right-aligned text; portal it into a fixed layer on <body>.
metadata:
  type: project
---

`src/components/workspace/editor/ConfirmModal.tsx` renders `.confirm-dialog-backdrop`
(`position: absolute; inset: 0`, `App.css`). It only looks like a full-window overlay when its
nearest positioned ancestor IS the full surface (the picker root, a workspace).

**Observed (M19 WP4 Phase 2 verify-self, 2026-12-02):** the agent-switch confirm, rendered inside
`ProjectModelCell` (a picker row), sat squeezed into the ROW and its message ran past the box on ONE
line — it inherited the cell's `white-space: nowrap` / right alignment. A jsdom test passes either
way (no layout); only a screenshot showed it.

**Fix / convention:** wrap it and portal it out of the row:
`createPortal(<div className="picker-dialog-layer"><ConfirmModal …/></div>, document.body)`.
`.picker-dialog-layer` shares the `.profile-dialog-layer` rule (`position: fixed; inset: 0; z-index:
60`, centred, and its inner backdrop made transparent). Precedent: `NewProfileWizard` (portal) and
`ProfilesSettings` (`.profile-dialog-layer`). Pin it with a DOM test: the dialog is not inside the
row and its layer's parent is `<body>`.

**How to apply:** any ConfirmModal (or other absolute-backdrop overlay) mounted below a list row,
cell, header or panel — portal it. Verify with a screenshot, not jsdom.
