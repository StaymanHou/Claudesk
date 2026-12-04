---
stage: wbs
state: complete
updated: 2026-12-04  # WP1 shipped (94c21e5); WP2 shipped (50fd93f) — all WPs done
---

# WBS — Milestone 20: choose a new project's settings when it is first opened

**Scope:** Milestone 20 only (`roadmap.md` → "Milestone 20", scoped at the 2026-12-04 `/util-grill-me` pass). Design: [`arch/session-resumption.md`](arch/session-resumption.md) §S (designed 2026-12-04). No `research.md` this cycle: everything the design touches is in-repo and already built (no external API, SDK or service, so no probe WP). Later milestones are tracked in `roadmap.md`.

**Priors consulted:**
- `[PRIOR: a-choice-that-decides-relevance-leads-and-resets-its-dependents]`: the sheet's agent line comes first and a switch resets the hidden dependents in the draft (WP2). Agrees with the common-sense default.
- `[PRIOR: confirm-before-an-irreversible-loss]`: does **not** fire inside the sheet (nothing is stored before Open), so the sheet has no switch confirmation (WP2).
- `[PRIOR: set-a-spawn-time-choice-where-the-spawn-is-chosen]`: its "one home" clause was **overridden by the operator's ruling** at the grilling (a sheet over add-then-edit-the-row). The design keeps the cost it was guarding against (a sync path) out of reach: the sheet holds a draft and writes once, on insert (§S.1).
- `[PRIOR: gate-substrate-dependent-feature-class-behind-default-off-opt-in]`: the sheet's drive-mode line exists only through the gate funnel, and is guarded (WP2, §S.4).

**Standing rules for every WP here:** `pnpm verify:auto` is the gate. A guard is mutation-proven per subject, and the mutation must land in executable code. Live checks run on `pnpm tauri:dev` (the dev identity) against folders in `../claudesk-scratch/`, never a real project, and never touch the prod app or its listener.

---

### WP1: Backend — `add_project(path, initial)`, one atomic insert ✅ SHIPPED 2026-12-04 (commit 94c21e5)
**Description:** extend `add_project` with an optional `InitialSettings { agent, profile, model, drive_mode }` applied **only when the row is inserted**, in one `update_projects` closure, through the same normalization as the per-field setters, and checked by `check_agent_invariants` on the candidate row before it is written (§S.2).
**Milestone:** M20
**Dependencies:** none
**Size:** S
**Tasks:**
- [x] 1.1 Extract the per-field normalizations the setters apply today (profile: trim, `"default"` → `None`; agent: Claude stored as an absent key; model: free string, empty → `None`; drive mode: closed `DriveMode`) into shared helpers. Make the existing setters call them, with their current tests unchanged and still green.
- [x] 1.2 `InitialSettings` (serde, wire names matching the setters' arguments) and `add_or_touch` taking `Option<&InitialSettings>`: on **insert**, build the candidate, apply the helpers, run `check_agent_invariants`, insert; on an **existing** row, touch exactly as today and ignore `initial`. A refused candidate writes nothing.
- [x] 1.3 `add_project` command gains `initial: Option<InitialSettings>`; `record_open` stays `initial`-less. An absent `initial` is byte-identical to today (pin with a test comparing the written `projects.json`).
- [x] 1.4 Tests:
  - an insert stores each value, normalized;
  - `initial` on an already-listed path changes nothing but the touch (the stale-`recents` case);
  - `agy` + a non-default profile is refused and writes nothing;
  - `initial: None` behaves exactly as before.

  Mutation-prove the "insert only" condition and the invariant check, one at a time.
- [x] 1.5 Frontend IPC wrapper (`addProject(path, initial?)`) with a typed `InitialSettings`. No caller passes `initial` yet.

**WP1 → WP2 rationale:** the sheet's only write is this command. Building it first means the sheet is built against a real, tested, atomic write rather than a sequence of setter calls that WP2 would be tempted to stand in with (the partial-write hazard §S.2 rules out).

---

### WP2: The new-project sheet ✅ SHIPPED 2026-12-04 (commit 50fd93f)
**Description:** route an **unlisted** folder from Open Folder… through a modal sheet (agent, profile, model, drive mode; Cancel / Open; Enter = Open on the defaults) whose lines derive from the row's own funnels, and register its drive-mode line as arm 4's new subject (§S.1, §S.3, §S.4).
**Milestone:** M20
**Dependencies:** WP1
**Size:** M
**Tasks:**
- [x] 2.1 `newProjectSheetLines(draft, ctx)`: a pure derivation over `agentLineFor`, `agentCaps`, `isWorkflowApplicable` (host from the same host input a local row uses, never a `"local"` literal at the call site), giving each line's presence and options in agent-first order. Plus `applySheetAgentSwitch(draft, to)`, which resets the dependents the new agent hides, and `sheetToInitial(draft, lines)`, which sends `null` for every hidden line. Unit tests cover:
  - `agy` hides profile, model and drive mode;
  - a non-default profile hides the drive mode;
  - gate OFF hides the drive mode;
  - only Claude available → no agent line;
  - a hidden value is never sent.
- [x] 2.2 `NewProjectSheet` component: a modal portaled into a fixed `.picker-dialog-layer`; native `<select>`s for agent, profile and drive mode; a free text model field (`normalizeModelValue`, not validated); initial focus on **Open**; Enter submits (including from the model field); Esc = Cancel. Inputs come from the picker's once-per-mount reads (agent availability, profile list without `NEW_PROFILE_OPTION`, the gate). Dark only, styles copied from existing classes.
- [x] 2.3 `handleOpenFolder` routing: a listed path (exact `project_path` equality against `recents`) takes today's path unchanged; an unlisted path opens the sheet. Cancel writes and adds nothing. Open calls `addProject(path, sheetToInitial(…))`, folds the record into `recents`, then `onOpen(path, null, "no-fire", draft.agent)`. An IPC error shows the existing error toast and leaves the sheet open.
- [x] 2.4 Gate guard: add the `"4 ROW-CELL/newProjectSheetLines"` subject to `armSubjects` (gate OFF → no drive-mode line; anti-vacuity: gate ON + default profile + Claude → the line exists). Update the subject count in `arch.md`'s load-bearing line (11 → 12) in the same commit. Add a render test of the real sheet with the gate OFF (the CALLER half). Mutation-prove the derivation subject and the render test individually.
- [x] 2.5 CSS both directions: every class the sheet emits is styled, and no sheet style is dead (the picker-cell precedent).
- [x] 2.6 Live verify-self on `pnpm tauri:dev` with scratch folders: the sheet appears for an unlisted folder and not for a listed one. Cancel adds no row (compare row sets, never a shasum across a launch). Open writes the chosen values (read `projects.json`) and the spawn carries them (pane footer / `ps` argv for the model; the drive-mode hook line). An `agy` pick spawns `agy` with no profile/model/drive-mode env. ⚠️ The native folder dialog and real Enter/Esc keystrokes are the operator's checks (the agent cannot send real keystrokes); everything else is the agent's.

**WP2 exit = milestone exit.** There is no separate installed-build WP: M20 changes no PATH, env or spawn mechanics (it hands the existing spawn the values it already reads), so dev-vs-installed parity is not at risk. The installed build is checked at the next `/release` as an ordinary smoke test, not as an acceptance gate. ⚠️ Flag this if a WP2 change ends up touching spawn or env after all: that would bring back the installed-build WP.

---

## Dependency map

```
WP1 (atomic insert, S) ──▶ WP2 (the sheet, M)  ── milestone exit
```

Critical path: WP1 → WP2. No parallel tracks: the milestone is two serial WPs.
