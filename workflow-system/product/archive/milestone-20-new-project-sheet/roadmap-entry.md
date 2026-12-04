# M20 roadmap entry, archived verbatim at `/product-finalize` (2026-12-04)

### Milestone 20: Choose a new project's settings when it is first opened

✅ **Both WPs shipped 2026-12-04** (WP1 `94c21e5`, WP2 `50fd93f`); closes at `/product-finalize`. Operator at WP2 verify-human: "all good" on the sheet and its four decisions (defaults, the one-option profile line, the title wording, the in-sheet error); the real-keystroke check (Enter / Esc / the native dialog) was WAIVED.

⏭ **Scheduled immediately after M19** (operator, 2026-12-02: "the immediate next thing after agy support is implemented"). **Scoped at a `/util-grill-me` pass, 2026-12-04.**

**Goal:** opening a NEW folder (Open Folder…) lets the operator choose its **agent, profile, model and drive mode** before the first spawn, instead of the project starting on the defaults and being corrected on the picker row afterwards.

**Ruling (operator, 2026-12-04 grilling):** a **settings sheet before the first spawn**: after the folder dialog, a small sheet shows the four settings and **Cancel / Open**, with **Enter = Open on the defaults**. Chosen over "add the row without spawning, set it on the row", knowingly accepting a second surface that writes the same per-project values as the picker row (a deliberate exception to the "one home" clause of `[PRIOR: set-a-spawn-time-choice-where-the-spawn-is-chosen]`; no new prior recorded).

**Defaults taken at the grilling (correct any at arch/WBS):**
- **Cancel adds nothing**: `add_project` runs only on Open.
- **Only an UNLISTED folder gets the sheet.** Re-picking a folder already in the list opens with its row's settings, as today.
- **Add Remote Project… is unchanged**: it already adds without spawning, so its row's settings are set before the first open; a remote row has no agent or profile choice.
- **Defaults are the app defaults** (Claude Code, default profile, no model override, drive mode unset), not the last-used values.
- **No "don't ask again" setting**: Enter accepts the defaults in one keystroke.
- **The sheet obeys the row's rules from the SAME code, never a copy**: agent first, `agy` hides profile/model/drive mode (`[PRIOR: a-choice-that-decides-relevance-leads-and-resets-its-dependents]`, `agentCaps`); the drive-mode line exists only through the workflow-gate funnel (`isWorkflowApplicable`, gate ON + default profile).
- **No confirmation on an agent switch inside the sheet**: nothing is persisted yet, so nothing is lost (`[PRIOR: confirm-before-an-irreversible-loss]` does not fire).
- **Same profile choice list as the row**; profile creation stays where it is.
- **The button keeps the label "Open Folder…"**.
