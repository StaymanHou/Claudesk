---
stage: roadmap
state: complete
updated: 2026-12-02  # M20 (new-project settings at first open) added, next after M19; was: M19 added
---

# Roadmap

Claudesk grows in increments you can dogfood, and each one is usable on its own. **Every milestone
through M18 has shipped** (M1–M18, both Group F asks, and the features inserted after them); M19 is
next. This file holds three things: a one-line index of what shipped, the rulings that still bind
future work, and what comes next.

⚠️ **The full milestone and revision text (1,202 lines) is archived VERBATIM at
[`archive/revision-log/roadmap-2026-06-to-09.md`](archive/revision-log/roadmap-2026-06-to-09.md)**
(condensed 2026-09-29). Section headings are unchanged there, so an older citation like
*"`roadmap.md` → Revision 2026-08-14"* resolves to the same heading in that file. **The as-built
record is `arch/<subsystem>.md`** (indexed by `arch.md`). Where the two disagree, `arch/` wins.

**Conventions (unchanged):**
- Milestones are a **flat, continuous list**, and `## Group` headings are cosmetic only.
- A between-milestone insert is numbered `N.5` (or `N.9`) so the tail does not renumber.
- A **QoL bucket** is an OPEN collection of dogfooding papercuts. There have been four so far
  (M6, M10.5, M11.5, M13.5), and each closed at 4–5 WPs.
- Operator asks may enter as **un-numbered items** (Group F) and get numbered only when scheduled.

## Shipped

| # | Milestone | Closed | What it delivered |
|---|---|---|---|
| M1 | Bare shell + tab substrate (PoC) | 2026-06-19 | Tauri shell, picker, PTY terminal running `claude`, tab substrate; thumbnail probe PASS (live ~1 fps mirrors) |
| M2 | Lite editor + diff viewer | 2026-06-22 | CM6 editor (finder, palette, find/replace, splits, tabs, file tree), git diff viewer, panel hotkeys, Sublime Text + Merge buttons (kept permanently) |
| M3 | CC lifecycle & state plumbing | 2026-06-22 | Hook script + `AF_UNIX` socket + status broadcaster; state comes from hooks, never PTY scraping |
| M4 | Multi-workspace UX | 2026-06-24 | Filmstrip with live mirrors, `⌘⇧`+digit, drag-reorder, collapse, focus indicator. **This was the dogfood-replace point** |
| M5 | Picture-in-picture | 2026-06-27 | NSPanel PiP with 4 layouts and auto-summon on blur; display-only |
| M6 | Friend-requested QoL (bucket) | 2026-06-28 | Stuck-dot fix, split control, terminal zoom, wrap toggle, gitignored-file reach, no-yolo setting |
| M7 | Menu-bar status item | 2026-06-29 | Tray alarm (lit when any workspace is awaiting input) and an actuator menu; the popover was cut as a PiP subset |
| M8 | Demo assets | 2026-06-29 | Synthesized filmstrip and PiP GIFs in the README |
| M9 | Time-analytics panel | 2026-07-16 | Absorbed claude-time: write-gated SQLite, reclassifier, dashboard (default OFF) |
| M10 | In-app auto-updater | 2026-07-18 | minisign-signed updater; Homebrew installs self-update too |
| M10.5 | QoL bucket | 2026-07-19 | PiP top-right default, active-close confirm, SIGHUP-first group kill, UTF-8 fixes |
| M10.9 | Workflow-features opt-in gate | 2026-07-31 | `workflow_features_enabled` (default OFF, byte-identical when off); the two-tier audience |
| M11.5 | QoL bucket | 2026-08-01 | Per-project `--model` override on the picker row, plus pre-M11 guard debt |
| M11 | Workflow-docs markdown viewer | 2026-08-03 | Gated docs panel with live reload |
| M12 | Smart auto-resume + drive mode | 2026-08-12 | Two-signal resume (unclean flag → `--continue`, else `.session.md` → `/session-restore`); drive mode on the picker row, delivered through a hook |
| M13 | Skill orchestration | 2026-08-18 | A fixed five-button skill row, plus Recycle Session as a callable operation. **Group C closed: all six vision metrics met** |
| M13.5 | QoL bucket | 2026-08-26 | Window-state persistence, the BackgroundWork (purple) state, turn-boundary `↑ N/N ↓`, drive mode on the workspace surface |
| M14 | Polish & open-source release | 2026-09-18 | MIT license, a README with two setup tiers, a read-only hotkey reference, Developer-ID signing and notarization (`v0.5.2`) |
| M15 | Workflow supervisor | 2026-09-15 | Typed policy graph, turn-end break detection, auto-fire, `claude -p` adjudicator, context-pressure recycle at 400k tokens |
| F-a | Prompt staging area | 2026-09-22 | CM6 prompt panel, bracketed-paste send (`⌘↵`) and stage-only (`⇧⌘↵`), sent-draft ring |
| F-b | Isolated CC profiles as workspaces | 2026-09-24 | `CLAUDE_CONFIG_DIR` profiles spawned directly, with per-profile hook registration (`arch/profiles.md`) |
| — | Supervisor activity record | 2026-09-28 | `supervisor-activity.log` JSONL, badge hint, `▾` popover, turn `⚙` |
| — | Silent-supervisor fix | 2026-09-28 | Three causes fixed (`778fe72`); shipped in `v0.7.1` |
| — | Analytics week export | 2026-09-29 | Day view 5.7× faster, resumed-session lives, Week default, `claudesk export-week` (`v0.7.1`) |
| M16 | Right-panel media viewer | 2026-10-20 | Images, SVG, sniff-gated PDF, audio and video open in the editor file tab: glance viewer, review player (midpoint frame-step, frame-accurate timecode, reload keeps the playhead), a 4 GiB cap with Open in default app (`arch/right-panel-surfaces.md`) |
| M16.5 | Supervisor hardening, QoL + paydown | 2026-11-08 | Only execution workflows chain; emitted-token rule; full-id adjudicator pin + loud failures; artifact watch reads idle, every verify-human pause reads blue; QoL batch; per-result replace; the 15-WP code-quality paydown; context-pressure recycle only at F15 |
| M17 | Remote workspaces (one SSH host first) | 2026-11-17 | A workspace whose CC runs on another Mac over SSH + tmux: one ControlMaster per host, the hook over the link with `(origin, cwd)` routing, lifecycle R-1–R-4 (reconnect, Detach, dialogs, the remote two-signal rule), OUT rows absent through one `workspaceSurfaces` funnel, remote Docs with an on-screen-only poller. Released in `v0.9.0` and accepted on the installed build against the mini. Known gap: remote Recycle never respawns CC (backlogged); drop / quit / live dev+prod waived on the installed build (dev-build basis). Entry: `archive/milestone-17-remote-workspaces/roadmap-entry.md` |
| M18 | Remote workflow substrate | 2026-11-20 | The workflow system per remote host account: the host as `workflow_applicable`'s third input (unknown fails closed; a skill-less host shows the absent-host note), Settings → Remote hosts (state + drift vs GitHub), in-app Install / Update / Uninstall over the master with provenance on the host behind a remote refuse-guard (a Developer host is offered nothing), plus remote Recycle, the bypass-dialog withhold + `claude` PATH fallback, and remote copy to the Mac clipboard (OSC 52). ⚠️ Released AFTER the milestone: the installed-build acceptance goes with the release (operator, 2026-11-20). Entry archived to `archive/milestone-18-remote-workflow-substrate/roadmap-entry.md` |

**Carried forward from shipped work. These are not complete, so read them before reading any `[x]` as "done":**
- ⚠️ **M15's live half: firing IS observed on an installed build** (`v0.7.1`, four fires on
  2026-10-12 in `bluecg-maps`), but the on-screen checks (a fire with its `⚙`, a fire while another
  app is focused, Esc recovery) are still unconfirmed. Tracked at
  `SURFACE-2026-09-14-SUPERVISOR-NEVER-OBSERVED-FIRING-IN-A-LIVE-SESSION`. ⚠️ M16.5 WP7 did NOT close
  it: the operator deferred the on-screen checks to ordinary dogfooding (2026-11-04).
- ⚠️ **M16.5 WP9 (recycle only at F15) is unobserved on an installed build.** Replayed against the 4 real
  field recycles; in dogfooding, every `recycle-started` line should carry `edgeId: "F15"`.
- ⚠️ **F-a's motivating case, voice dictation, is ASSUMED WORKING, NOT VERIFIED.** macOS text-input
  services do not engage under `pnpm tauri:dev`, so it needs an installed build.
- ⚠️ **F-b has two checks deferred to the release gate:** an installed-`.app` profile spawn with its
  status dot, and whether `trash::delete` needs a Finder Automation grant.
- ⚠️ **M16 has two checks deferred, NOT passed:** hardened runtime for the media transport and player (a notarized release build; deferred to `/release`), and the operator's `scripture-reading` dogfood review pass (AC-21, deferred 2026-10-20). The installed-origin tier passed on a debug bundle only.
- ⚠️ **M13's dynamic skill registry was NEVER BUILT, and that was deliberate.** The fixed five shipped
  instead. A registry would need an enumerator plus a YAML parser, which reverses the §4c decision
  (the command name is the only stable cross-repo coupling). M15 R-7 declined it. It re-enters only
  as a product decision.

## Standing rulings (settled; do not re-litigate)

Each ruling is one line here. Its full text is in the archive, under the heading named.

- **Ownership boundary with mccc (2026-08-14): "absorb the machine, not the skills."** Claudesk owns
  the drive mode's VALUE and TURN-BOUNDARY enforcement. mccc owns its MEANING and INTRA-TURN
  semantics, and mccc's prose remains the fallback for sessions run without Claudesk. Full absorption
  of mccc was rejected. → *Milestone 15*, *Revision 2026-08-14*.
- **M15 R-1–R-7.** Among them: the stored mode is the authority, and Mode 0 is not a suppressor. The
  recycle threshold is an absolute token count, and no model→window map exists. The verdict lives in
  TypeScript. → `arch/workflow-supervisor.md`.
- **M14 R-1:** sign and notarize, with minisign kept and the trust anchor `774E2E8429FDF78A`
  unchanged. **M14 R-2:** project-list management was **DROPPED, not deferred**. → *Milestone 14*.
- **F-a:** newlines are preserved through bracketed paste, and `slashCommandPayload` is not modified.
  → *F-a decisions — `/util-grill-me`, 2026-09-21*.
- **F-b:** the profile/project model, hook-registration ownership, and self-hosting. → *F-b decisions
  — `/util-grill-me`, 2026-09-23*.
- ⛔ **Turn-output re-orientation (F-c) was DROPPED** (2026-09-15). Re-open it only on a fresh operator
  ask, never by citing the product thesis. → *F-c*.
- **Group C lesson for the next `/product-vision`:** success metrics written as "every X", or that
  name a mechanism, were refuted by the build twice. Metrics that name an outcome survived.
  → *Milestone 13*, Group C exit.
- ⭐ **A `/util-grill-me` pass is the ENTRY step of each operator-requested capability**, not a review
  step. (This was the Group F convention, and it carries forward.)

## Next

✅ **M18 (remote workflow substrate) closed 2026-11-20.** Its release shipped as `v0.10.0`, and the 2026-11-27 paydown shipped in `v0.10.1`. ✅ **The installed-build acceptance owed since `v0.10.1`** was taken on `v0.11.0` at M19 WP7 (2026-12-03), including the unlisten-fix control (dev-only StrictMode leak: 0 rejections on a fix-absent bundled build, 19 on a fix-absent dev build). Operational: the `tank-sim-lite-demo` workspace has run remote on the mini since 2026-11-18.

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

### Milestone 20: Choose a new project's settings when it is first opened

⏭ **Scheduled immediately after M19** (operator, 2026-12-02: "the immediate next thing after agy support is implemented"). Not yet scoped: per the standing convention, a `/util-grill-me` pass is its entry step.

**Goal:** opening a NEW folder (Open Folder…) lets the operator choose its **agent, profile, model and drive mode** before the first spawn, instead of the project starting on the defaults and being corrected on the picker row afterwards.

**Shape to grill (not decided):**
- Ordered by the priors: the **agent first**, and it decides which of the other choices exist (`[PRIOR: a-choice-that-decides-relevance-leads-and-resets-its-dependents]`; an `agy` project has no profile, model or drive-mode choice). The choices are spawn-time settings, so they belong to the open itself (`[PRIOR: set-a-spawn-time-choice-where-the-spawn-is-chosen]`).
- Defaults pre-selected, so accepting them is one step; whether the step can be skipped or remembered.
- Which doors it covers: Open Folder… only, or also Add Remote Project… (a remote row has no profile or agent choice) and a re-picked existing folder.
- The drive-mode choice only exists with the workflow gate ON (the funnel, unchanged).

### Held open, not scheduled

- The stale minimap (feature-sized; revive as its own feature when the `drawLine` rewrite is worth
  funding). The other QoL seeds and the paydown were absorbed into M16.5.

## Revisions

- **2026-12-02** — **M20 (choose a new project's settings when it is first opened) added**, scheduled immediately after M19 (operator, during M19 WP4 Phase 3). Unscoped; its entry step is a `/util-grill-me` pass.
- **2026-12-01** — **M19 (a second agent CLI, basic tier: `agy`) added** after a `/product-vision` revisit made Claudesk "CC-first, others basic" (prior `cc-first-other-agents-basic`, which amends `a-workspace-is-its-cc-session`). Scoped at a `/util-grill-me` pass: a partial status dot from `agy`'s official hooks is acceptable. The installed-build acceptance of `v0.10.1` stays owed outside the milestone list.

- **2026-11-20** — **M18 closed** at `/product-finalize` (WP1–WP8, WP2.5 inserted), moved to Shipped, its entry archived verbatim to `archive/milestone-18-remote-workflow-substrate/roadmap-entry.md`. Exit criteria: met on dev builds; the "accepted on an installed build" criterion **moved after M18 with the release** (operator ruling: "the release will be after M18, not the last part of M18"), and WP8 shipped as the WP7-review paydown. Next: the release, then choose the next milestone.
- **2026-11-17 (b)** — **M17 closed** at `/product-finalize` (WP1–WP8; `v0.9.0`), moved to Shipped, its entry archived verbatim to `archive/milestone-17-remote-workspaces/roadmap-entry.md`. Exit criteria: met on the installed build except remote Recycle (accepted known failure) and the drop / quit / live dev+prod checks the operator waived on the installed build (dev-build basis WP3–WP5). Next: M18.
- **2026-11-17** — **M18 (remote workflow substrate) added** after M17, by operator ruling during M17 WP8: detect + install the workflow system on a remote host, and decide remote profiles. Not an M17 insert; the mini's account was set up by hand for tank's checkpoint.
- **2026-11-14** — `/product-vision` revisit done: vision condensed, the CC-cockpit direction set, and remote workspaces ruled a general capability built one host first. **M17 (remote workspaces) added and scoped** at a `/util-grill-me` pass (lifecycle rulings R-1 to R-4). Its first consumer is `tank-sim-lite-demo`, with a checkpoint on 2026-12-11.
- **2026-11-08** — M16.5 closed (9 WPs; WP9, an operator insert, made the recycle key on the F15 edge). The M15 on-screen checks and WP9's installed check stay deferred to dogfooding. Next: the `/product-vision` revisit.
- **2026-10-20 (b)** — M16.5 scoped at a `/util-grill-me` pass: one bucket of supervisor hardening + the status-dot items + the QoL seeds (minimap excluded) + a closing code-quality paydown; the supervisor gate recorded as met by the 2026-10-12 fires.
- **2026-10-20** — M16 (right-panel media viewer) closed at `/product-finalize`: moved to Shipped, its two deferred checks added to "Carried forward", and its Next entry archived verbatim with the cycle docs. Next in order: the supervisor-hardening bucket (still gated on a live fire), then the `/product-vision` revisit.
- **2026-09-29** — Condensed. All closed milestone and revision text moved verbatim to
  `archive/revision-log/roadmap-2026-06-to-09.md`; the file went from 1,202 lines to about 110.
  Execution order set by the operator: **M16 media viewer** → a supervisor-hardening bucket (gated
  on a live fire) → a `/product-vision` revisit before M17. The mccc asks went to its inbox.
- *Earlier revisions, 2026-06-15 → 2026-09-25, are in the archive under their original headings.*
