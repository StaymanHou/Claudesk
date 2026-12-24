# Closed-cycle properties: M20 (choose a new project's settings when it is first opened)

Extracted VERBATIM from the project-root `CLAUDE.md` "Current Milestone" section at M20's `/product-finalize`
(2026-12-04). M20 is **closed** (WP1–WP2) on `main`, **not yet released**. The operator approved the sheet at WP2
verify-human ("all good") and WAIVED the real-keystroke check (Enter on an untouched sheet, Esc, the native folder
dialog), so the next `/release`'s installed-build smoke test is the first time a human presses those keys on it.

⚠️ Where this file and the `arch/` set differ, **the `arch/` set is the authority**: `arch/session-resumption.md` §S
(its ⚙️ as-built notes under §S.2–§S.4 win over its design text) is the AS-BUILT record. The cycle's WBS and roadmap
entry are in `workflow-system/product/archive/milestone-20-new-project-sheet/`.

## The milestone paragraph, as it stood at close

⭐ **Active: M20, choose a new project's settings when it is first opened** (scoped 2026-12-04 at a `/util-grill-me` pass; design `workflow-system/product/arch/session-resumption.md` §S; WBS `workflow-system/product/wbs.md`). Operator ruling: picking an **unlisted** folder in Open Folder… shows a **settings sheet** (agent, profile, model, drive mode; Cancel / Open, Enter = Open on the defaults) before the first spawn. A listed folder, Add Remote Project… and row opens are unchanged. ⚠️ The sheet holds a **draft** and writes **once, atomically, on insert only** (`add_project(path, initial)`, one `update_projects` closure + `check_agent_invariants`; `initial` never overwrites a listed row). Its lines come from the row's own funnels (`agentLineFor`, `agentCaps`, `isWorkflowApplicable`), it sends only what it shows, and its drive-mode line is the OFF-invariant guard's **arm 4 subject**, not a seventh arm (11 → 12 subjects). WP1 = the atomic insert (S), WP2 = the sheet (M, milestone exit; no installed-build WP because M20 changes no PATH/env/spawn mechanics). ✅ **Both shipped 2026-12-04** (WP1 `94c21e5`, WP2 `50fd93f`; as-built in §S.2 / §S.3 / §S.4); the milestone closes at `/product-finalize`. ✅ **M19 (`agy`, basic tier) closed 2026-12-03** (released in `v0.11.0`; the `agy` dot on a real turn waived to dogfooding); its milestone paragraph → `docs/lessons/closed-cycles-m19.md`. Standing from M19: identity **CC-first, others basic** (prior `cc-first-other-agents-basic`). ⚠️ "Does this agent get X" goes ONLY through `agent_caps` / `agentCaps`; nothing CC-specific is generalized; `agy` status comes from its official hooks only. ✅ M18 closed 2026-11-20 (rulings → `docs/lessons/closed-cycles-m18.md`), and the 2026-11-27 paydown shipped in `v0.10.1`. ✅ The installed-build acceptance owed since `v0.10.1` was taken on `v0.11.0` at M19 WP7 (2026-12-03). The unlisten rejection was shown to be dev-only (StrictMode): 0 on a fix-absent bundled build vs 19 on a fix-absent dev build. ✅ The `tank-sim-lite-demo` workspace moved to the mini on 2026-11-18 (tank's checkpoint is **2026-12-11**). After the move, tank writes to its own `workflow-system/outbox/` on the mini ("read tank's outbox" = fetch it over ssh), and messages to tank go over ssh into the mini's `~/tank-sim-lite-demo/workflow-system/inbox/` (one file, no commit).

## Standing rules

Moved VERBATIM from the project-root `CLAUDE.md` (2026-12-24).

- **New-project sheet (M20, closed 2026-12-04, `v0.11.1`):** as-built `workflow-system/product/arch/session-resumption.md` §S (⚙️ notes under §S.2–§S.4: `initial` applies on INSERT only and the insert REFUSES `agy` + a profile rather than resetting it; the sheet's workflow funnel is a picker-built CALLBACK; the pure module is `newProjectSheetLines.ts`, never `newProjectSheet.ts`, a macOS case collision) → milestone paragraph in `docs/lessons/closed-cycles-m20.md`.
