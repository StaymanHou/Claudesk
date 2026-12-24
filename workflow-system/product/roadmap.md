---
stage: roadmap
state: complete
updated: 2026-12-23  # M21 closed (product-finalize): Shipped row, entry archived; was: M21 WP5 shipped
---

# Roadmap

Claudesk grows in increments you can dogfood, and each one is usable on its own. **Every milestone
through M21 has shipped** (M1–M21, both Group F asks, and the features inserted after them); none is
scheduled next. This file holds three things: a one-line index of what shipped, the rulings that still bind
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
| M19 | A second agent CLI, basic tier (`agy`) | 2026-12-03 | A per-project agent line on the picker row (`claude` / `agy`, shown when `agy` is available); a parameterized spawn (no second `CcSession`), resume by the exact `last_conversations.json` key (never `--continue`); `agy` workspaces get the core shell only, with every CC/workflow surface absent through `agent_caps` and the funnel's fourth input; a status dot from `agy`'s official hooks (a named `hooks.json` entry, root-conversation filter, agy arm first). Released in `v0.11.0` |
| M20 | New-project settings at first open | 2026-12-04 | Open Folder… on an UNLISTED folder shows a settings sheet (agent, profile, model, drive mode; Cancel / Open, Enter = the defaults) before the first spawn, its lines derived from the picker row's own funnels; one atomic insert-only write (`add_project(path, initial)`, `check_agent_invariants`), so a listed folder is never reset; the drive-mode line is arm 4's third OFF-guard subject (6 arms / 12 subjects). Released in `v0.11.1` |
| M21 | Companion link (a paired phone) | 2026-12-23 | The operator's phone sees every workspace's name + dot and drives Claudesk over a pinned mutual-TLS 1.3 link Claudesk owns: QR pairing from the Phone sheet (⌘⇧M), a tailnet listener plus one on trusted Wi-Fi only, OFF by default with no socket bound; every command acts through the function its Mac control calls, with Claudesk behind another app or the Mac locked. Released in `v0.12.0`. ⚠️ Installed-build acceptance (WP6) WAIVED to dogfooding |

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
- ⚠️ **M21's installed-build acceptance was WAIVED, NOT passed** (operator, 2026-12-23): the Keychain across relaunch / self-update, the firewall prompt, the Developer-ID build's Local Network behaviour, and a real ⌘⇧M with text selected are unverified. The real phone pairing with the installed app is reported working (companion session, `v0.12.1` over Wi-Fi, 2026-12-24). → `archive/milestone-21-companion-link/wbs.md` WP6.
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

✅ **M21 (companion link) closed 2026-12-23** (WP1–WP5 shipped, released in `v0.12.0`). ⚠️ **WP6, the installed-build acceptance, was WAIVED by the operator, not passed** ("I'll dogfood it and give you feedback"): the exit criteria hold on dev builds only (stand-in phone; the real phone's pairing, tiles and commands against the dev build). As built: `arch/companion-link.md`; its WBS, research and roadmap entry: `archive/milestone-21-companion-link/`. ⏭ **Next: no milestone scheduled.** Start the next one with `/product-vision` or a `/util-grill-me` pass.

✅ **M20 (choose a new project's settings when it is first opened) closed 2026-12-04** (WP1–WP2), released in `v0.11.1`. Operator at WP2 verify-human: "all good"; the real-keystroke check (Enter / Esc / the native folder dialog) was WAIVED, so it rides the next `/release`'s installed-build smoke test. As built: `arch/session-resumption.md` §S; its WBS and roadmap entry: `archive/milestone-20-new-project-sheet/`. 6 low MINOR review findings from WP2 are backlogged.

✅ **M19 (a second agent CLI, basic tier: `agy`) closed 2026-12-03** (WP1–WP7), released in `v0.11.0` and accepted on that installed build (the `agy` dot on a real turn waived to dogfooding). As built: `arch/agent-clis.md`; its WBS and roadmap entry: `archive/milestone-19-agy-basic-tier/`.

✅ **M18 (remote workflow substrate) closed 2026-11-20.** Its release shipped as `v0.10.0`, and the 2026-11-27 paydown shipped in `v0.10.1`. ✅ **The installed-build acceptance owed since `v0.10.1`** was taken on `v0.11.0` at M19 WP7 (2026-12-03), including the unlisten-fix control (dev-only StrictMode leak: 0 rejections on a fix-absent bundled build, 19 on a fix-absent dev build). Operational: the `tank-sim-lite-demo` workspace has run remote on the mini since 2026-11-18.

### Held open, not scheduled

- The stale minimap (feature-sized; revive as its own feature when the `drawLine` rewrite is worth
  funding). The other QoL seeds and the paydown were absorbed into M16.5.

## Revisions

- **2026-12-23** — **M21 closed** at `/product-finalize` (WP1–WP5; `v0.12.0`), moved to Shipped, its entry archived verbatim to `archive/milestone-21-companion-link/roadmap-entry.md`. WP6 (installed-build acceptance) waived by the operator in favour of dogfooding. No milestone is scheduled next.
- **2026-12-18** — **M21 (companion link) added and scoped**, scheduled next: a `/util-grill-me` pass ruled the network listener in scope as a core, default-off feature (no socket until paired) and a paired phone as the operator's keyboard (prior `guard-the-trust-boundary-not-each-action` recorded); `/product-vision` revisit recorded it. The request's filmstrip-divider part shipped separately as a task (`4ff4850`).
- **2026-12-04 (b)** — **M20 closed** at `/product-finalize` (WP1–WP2), moved to Shipped, its entry archived verbatim to `archive/milestone-20-new-project-sheet/roadmap-entry.md`. Exit: the sheet is live on `main` (not yet released); the real-keystroke check was waived to the next release's smoke test. No milestone is scheduled next.
- **2026-12-04** — **M20 scoped** at a `/util-grill-me` pass: a settings sheet before the first spawn of an unlisted folder (operator ruling); the defaults taken are listed under the M20 entry.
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
