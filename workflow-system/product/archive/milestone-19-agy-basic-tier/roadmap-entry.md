<!-- M19's roadmap entry, archived verbatim from workflow-system/product/roadmap.md at /product-finalize (2026-12-03). -->

### Milestone 19: A second agent CLI, basic tier (`agy`)

**Goal:** a project the operator works in with Google's Antigravity CLI (`agy`) opens as a Claudesk workspace like any other, with `agy` in the left half instead of Claude Code. It gets only the core shell; nothing CC-specific is generalized (vision → "A second agent CLI", metric 8). `[PRIOR: cc-first-other-agents-basic]` and `[PRIOR: set-a-spawn-time-choice-where-the-spawn-is-chosen]` agree with this shape. Flag it if wrong.

**Deliverables:**
- **A per-project agent choice on the picker row** (`claude` / `agy`), stored in `projects.json`. A project with no value set runs Claude Code. The cell appears only when `agy` is found on the app's PATH.
- **An `agy` spawn for a local workspace:** a PTY in the project directory, yolo by default (`--dangerously-skip-permissions`) with the existing no-yolo setting honored, using the GUI-PATH capture and the env handling a GUI-launched spawn needs. The spawn goes through the session seam; arch decides between a second `CcSession` implementation and a parameterized spawn.
- **Surfaces for an `agy` workspace, through the existing `workspaceSurfaces` funnel.** IN: the terminal, the right-half IDE and Sublime buttons, and the live filmstrip thumbnail. **Absent** (never greyed out): the workflow layer (docs, drive mode, the skill row, Recycle, the supervisor, the attention overlay), the model override, `.session.md` auto-resume, time analytics and remote hosts.
- **A status dot from `agy`'s official hooks (`hooks.json`).** It shows whichever of the four states those hooks can report, and a partial set is accepted (operator, grilling 2026-12-01). The hook is installed the way CC's is, with the dev/prod identifier split. It never infers state from PTY output. If research finds no usable official channel, this deliverable becomes "no dot".
- **A basic resume:** reopening after an unclean exit spawns `agy` with `--conversation=<id>` from the project's EXACT `last_conversations.json` key; with no exact key it spawns fresh. ⚠️ Never `--continue`: WP1 P3 showed it falls back to an ancestor dir's conversation.
- **Guards learn the agent axis:** the workflow-gate OFF invariant, the close/quit and respawn guards (acting only on states that are actually reported), and `workspaceSurfaces`.

**Exit Criteria:**
- Metric 8 is met on an **installed build** launched from Finder: picking an `agy` project gives a ready `agy` prompt in the project directory in <10s, in the same filmstrip as the CC workspaces.
- A CC project behaves exactly as before. Its surfaces and spawn are unchanged when no agent is set, which is proven by the existing tests plus a positive control.
- Every surface listed as absent is absent on an `agy` workspace (hidden, never erroring). The dot reflects only states that `agy`'s hooks report.

**Out of scope (vision → Future Possibilities):** `agy` on a remote host, generalizing any CC feature, and a third agent CLI.
