---
stage: vision
state: complete
updated: 2026-12-18  # /product-vision revisit: a paired phone (the companion link, M21)
---

# Vision — Claudesk

⚠️ **Condensed 2026-11-14.** The previous text (every revision banner from 2026-05-22 to 2026-08-18 and every "⚠️ corrected" note) is archived **verbatim** at [`archive/revision-log/vision-2026-05-to-11.md`](archive/revision-log/vision-2026-05-to-11.md). Section headings are unchanged there, so an older citation resolves to the same heading. **The as-built record is `arch/<subsystem>.md`** (indexed by `arch.md`). Where this file and `arch/` disagree on what was built, `arch/` wins. This file says what the product is *for*.

> **Revision 2026-11-14 (`/product-vision` revisit, roadmap Next item 3).** The operator made three rulings:
> 1. **Non-coding workspaces are a product direction, not a one-off.** Claudesk is a **cockpit for parallel Claude Code sessions**. A workspace is one CC session in one context, and the IDE right half is attached where the context has a local working tree. F-b (profiles) and M16 (media) were the first steps; remote workspaces are the next.
> 2. **Remote workspaces are a general capability, built against one host first.** A workspace may run its CC on an SSH host. The first host and first consumer is the `tank-sim-lite-demo` Mac mini (accepted inbox request, 2026-11-13; that project's checkpoint is 2026-12-11).
> 3. **PiP click-to-focus and the visual workflow-state view stay deferred.** Neither has shown dogfooding pull.
>
> All six original success metrics are met (Group C exit, M13). Metric 7 below is new.

> **Revision 2026-12-01 (`/product-vision` revisit: a second agent CLI).** The operator made four rulings:
> 1. **Claudesk is CC-first, with other agent CLIs at a basic tier.** It is a cockpit for parallel *agent-CLI* sessions. Claude Code stays the first-class agent, and every CC-specific feature stays CC-only. A second CLI gets the core shell and nothing generalized from CC. The first one is Google's Antigravity CLI, `agy`.
> 2. **The status dot comes only from an official signal, and a partial dot is fine.** `agy` 1.5.x has a command-hook system (`hooks.json`). The dot shows **whichever of the four states those hooks can report**, even if "awaiting input" is not one of them (operator, grilling 2026-12-01: *"partial dot is acceptable… it's better than nothing for something that I don't use that often"*). With **no** official channel, there is no dot (absent, not grey). The session-and-status bar in `a-workspace-is-its-cc-session` is relaxed for basic-tier agents. Terminal scraping stays forbidden.
> 3. **The agent is a per-project setting on the picker row,** stored in `projects.json`. One project opens one workspace, using its agent.
> 4. **An `agy` workspace keeps** the right-half IDE and the Sublime buttons, live filmstrip thumbnails, and a basic resume on reopen after an unclean exit (as built: `--conversation=<id>`; ⚠️ never `agy -c`, see below). **Everything else is absent:** the workflow layer, smart auto-resume's `.session.md` branch, drive mode, the skill and Recycle buttons, the supervisor, the model override, time analytics, and remote (SSH) hosts.

> **Revision 2026-12-18 (`/product-vision` revisit: a paired phone, after a `/util-grill-me` pass).** Source: the accepted claudesk-companion inbox request (`inbox/archive/2026-12-18-claudesk-companion-m5-companion-link.md`). The operator made three rulings:
> 1. **A network listener is in scope, as a core feature that is OFF by default.** It is the first inbound network surface Claudesk has. **No socket is bound at all** until the operator turns the link on and pairs a phone; unpairing closes every listener. A fresh install, or anyone else running the public build, has zero network surface. *(The listener tie-breaker of `escape-hatch-to-the-os-over-in-app-infrastructure` does not apply: phone control is the operator's everyday path, not an edge case.)*
> 2. **A paired phone counts as the operator's own keyboard.** It may put text and keys into every workspace, remote ones included, while Claudesk is in the background and while the Mac is locked; that away-from-desk use is the point. With yolo sessions this is shell-equivalent on this Mac and on every open remote host, and that is accepted. The protection sits at the **boundary**, not on each action: pinned mutual TLS, a visible "phone connected" indicator, one-click Unpair, Claudesk's private key in the macOS Keychain, and (asked of the phone side) a link key usable only with the phone unlocked. **No** per-command confirm, **no** command allow-list, **no** refusal while the Mac is locked.
> 3. **Pairing starts from Claudesk:** a **"Pair Phone…"** item in the app menu **with a key combo** (chosen at arch; it must not clash with ⌘⇧1–9 / O / N / A / E), so the phone's Keyboard & mouse mode can open it. Whether the phone gets a button for it is settled on the phone side.

## Vision

**The problem.** Starting work on any given project takes minutes of repetitive setup. You open a terminal, `cd`, and launch `claude`; you open Sublime Text and load the project; you open Sublime Merge and load it again; sometimes you open a second terminal and `cd` again. The cost is small once and ruinous in aggregate: 20+ projects rotate through the queue, 3–4 are in flight on any given day, and every context switch pays the setup tax again. A second tax sits on top of that one: with several projects in flight, finding the one waiting on input means clicking through windows or switching Spaces. **The scarce resource is the operator's attention across parallel CC sessions,** not keystrokes inside any one of them.

**The newest form of the problem (2026-11-14).** Some projects can't run on the main box. A game project's engine, builds and CC session live on a spare Mac mini, because the main box has to stay light. Today that project is the one place where every tax comes back: an SSH terminal outside Claudesk, no status dot, no auto-resume, no drive mode, and no buttons.

**A second agent (2026-12-01).** Some work is done in Google's Antigravity CLI (`agy`), not Claude Code. That session lives in a terminal outside Claudesk and pays the whole setup tax: `cd`, launch, open the editor, and find the window again.

**The solution.** Claudesk is a macOS-only, single-user, open-source **cockpit for parallel agent-CLI sessions, with Claude Code first-class**. It is one window with many workspaces inside it. *(Until 2026-12-01 this read "cockpit for parallel Claude Code sessions". Everything below that says "CC" still means Claude Code. The basic tier for other CLIs is described in "A second agent CLI" below.)*

- **One workspace = one CC session in one context.** *(An `agy` workspace is one `agy` session in a local project directory; see below.)* The context is a local project directory, a CC profile (F-b), or (planned) a project on a remote host. The **left half** is always the CC session, a real PTY terminal in yolo mode by default (a no-yolo setting exists). The **right half** is a lite IDE (editor, diff viewer, second terminal, prompt panel, docs, media), attached where the context has a local working tree.
- **A project picker.** Click a row and the whole environment is up in <10s, as a new workspace inside the existing window. Spawn-time choices live **on the picker row**: the model override, the drive mode, and the announced auto-resume action (with a `⊘` door that opens the workspace without firing it).
- **A Mission Control layout.** The **center stage** holds the focused workspace at full size. A **top filmstrip** shows every open workspace in a user-arranged order: live ~1 fps mirrors, with the focused one shown as an active-marked placeholder so tile positions never renumber. Click a tile or press `⌘⇧`+digit to switch. The strip collapses to mini status tiles.
- **Status surfaces that reach beyond the window.** Every workspace carries one of four states (idle, running, awaiting input, background work) plus an attention overlay that reads blue at every verify-human pause. The state shows on the filmstrip, on a display-only **PiP** NSPanel (Off / On / **Auto**, which summons itself when Claudesk loses focus), and on a **menu-bar** alarm with an actuator menu. All three read one broadcast stream. → `arch/status-channel-and-surfaces.md`
- **A stateful CC controller, not just a terminal.** Claudesk owns each session's lifecycle and reads CC's official hook channel and known workflow files. It **never** infers state from terminal output.
- **An opt-in workflow layer** for operators who run the companion workflow system (gated, default OFF; see Target Audience). It adds the docs viewer, smart auto-resume, the drive mode, a fixed five-button skill row plus **Recycle Session**, and the headless **workflow supervisor**.
- **A paired phone (planned, M21, off by default).** The operator's Android app (Claudesk Companion) mirrors every workspace's name and status dot and drives Claudesk directly over a pinned mutual-TLS link: dictated text into a named workspace's Prompt panel, keys, send, clear and restore, scroll, the picker, and bring-to-front. Never through macOS keystrokes, and whether Claudesk is in front or not.
- **Escape hatches, permanently.** One-click Sublime Text and Sublime Merge buttons, plus a write-gated time-analytics panel (default OFF).

Built with Tauri 2: one WKWebView, one Rust process, and one PTY host owning N child sessions.

### Load-bearing rulings carried from the archive (do not re-derive)

- **Smart auto-resume has TWO signals, not three.** First, an unclean-exit flag → spawn with `--continue`. Otherwise, `workflow-system/state/.session.md` present → inject `/session-restore`. Otherwise **nothing fires**: `/session-start` is never auto-fired and has its own button. **The unclean flag beats `.session.md`.** ⚠️ The original three-branch spec keyed on *"does CC have a resumable conversation here?"* That question is unqueryable and permanently true, because transcripts never prune. **Never reinstate it.** → `arch/session-resumption.md` → "The two signals".
- **Drive-mode values are `stepping` / `orchestrated` / `autopilot` / `fsd`** (not `step-by-step` / `full-autopilot`). They live **on the picker row only** and are stored in `projects.json`. They reach CC through an env-gated `UserPromptSubmit` hook line and are **never** mirrored into a WIP file.
- **Claudesk reads the workflow's world; it never writes into `workflow-system/`.**
- **`/session-pause` and `/session-resume` do not exist.** They were renamed `/session-handoff` / `/session-restore` at M9 WP5.
- **"Every skill as a button" was refuted by measurement** (11 of 50 skills were ever typed by hand). The skill row is a fixed set of five.

### The direction from here: remote workspaces (2026-11-14)

**A workspace may run its CC session on an SSH host.** These constraints are product-level:

- **Built for one host first, but not hard-wired to one.** The per-workspace config is `{ssh_host, remote_repo_path, tmux_session}` (or its equivalent), stored in Claudesk's own `projects.json` like every other per-project setting. Nothing goes in the repo, and there is no multi-host management screen.
- **The session is the workspace.** For the operator, a remote workspace has the same session-level parity as a local one: the CC terminal; the status dots on all three surfaces (four states plus attention); the Docs and Prompt panels; the drive mode and its hook line; smart auto-resume; the skill, Session-Start and Recycle buttons; and live filmstrip thumbnails. Terminal and status belong to the core tier. The docs, drive mode, auto-resume and buttons follow the workflow gate, the same as for local workspaces.
- **The IDE half is out for now.** The editor, diff viewer, second terminal, ⌘P finder, file tree, project search and Sublime launchers are **absent** on a remote workspace. Time analytics and the supervisor are deferred. Absent means hidden, never greyed out and never erroring (Core Principle 7).
- **A dropped network or a sleeping remote does not lose the session.** The workspace returns to the same CC session without the operator retyping anything.
- **The main box stays light.** No system extension (macFUSE / FUSE-T), and no long-running process on the remote beyond CC, its session host and the hook path. The remote is shared with other workloads.
- **Windows isn't needed, but don't foreclose it without a reason.**

**Left for research and arch** (these are questions, not decisions):
1. What "close workspace" means when the remote keeps CC alive.
2. How the two-signal resume rule maps onto a session that outlives Claudesk. "The remote session still exists" is an **observable** signal, which fits the M12 rule "prefer an explicit user signal over an unobservable inference" (recorded in `arch/session-resumption.md`; it is not an entry in `design-priors.md`).
3. How hook events cross the SSH link, and how the hook is installed on the remote while keeping the dev/prod identifier split.
4. How the docs panel and `.session.md` are read and watched remotely without a mount.
5. Which seam a remote spawn plugs into. `CcSession` is the stated swap seam, and the spawn command is currently a constant in `cc_session`.
6. Which standing guards bind a new workspace kind, for example the workflow-gate OFF invariant.

### The direction from here: a second agent CLI (2026-12-01)

**A project may run Google's Antigravity CLI (`agy`) in its left half instead of Claude Code.** These constraints are product-level:

- **CC-first, others basic.** A basic-tier agent gets the **core shell**: the picker row, one-click open in <10s, a real PTY terminal already in the project directory with permissions auto-approved by default (`agy --dangerously-skip-permissions`, mirroring CC's yolo default), the workspace lifecycle (spawn, switch, close), and live filmstrip thumbnails. The right-half IDE and the Sublime buttons attach as usual, since they depend on the working tree, not the agent.
- **Nothing CC-specific is generalized.** The workflow layer (docs viewer, drive mode, skill row, Recycle, supervisor), the model override, `.session.md` auto-resume, time analytics and remote hosts stay CC-only and are **absent** on an `agy` workspace (Core Principle 7). Making any of them agent-neutral is out of scope for this milestone and needs its own revisit.
- **The agent is chosen on the picker row** (per project, stored in `projects.json`), following `set-a-spawn-time-choice-where-the-spawn-is-chosen`. With no value set, a project runs Claude Code, so existing projects behave exactly as before.
- **Status only from an official signal; a partial dot is acceptable.** `agy`'s official hooks (`hooks.json`) drive the dot, showing whichever of the four states they can report. A state they cannot report is never shown (for example, no blue "awaiting input" if no hook marks it). With no official channel at all, the workspace has **no dot** on any surface. The close and quit guards act only on states that are actually reported. The blue attention overlay is workflow-only and absent. Inferring state from PTY output stays forbidden (Core Principle 2).
- **Basic resume only.** Reopening after an unclean exit resumes the project's own last `agy` conversation, mirroring CC's unclean-flag branch. There is no `.session.md` branch. ⚠️ *(Corrected 2026-12-01, M19 WP1 P3: this read "spawns `agy --continue`". `agy -c` falls back to an ancestor directory's conversation, so the resume uses `--conversation=<id>` from the exact project key → `arch/agent-clis.md` §D.)*
- **Local only.** `agy` on a remote host is a Future Possibility.

**Left for research and arch** (these are questions, not decisions):
1. Does `agy` 1.5.x have an official, machine-readable state channel (hooks, ACP's `agy acp`, a `--log-file` format), and does it map onto the four states?
2. Which seam carries the agent choice: a second `CcSession` implementation, or a parameterized spawn command inside `PtyCcSession`? What does the trait's CC-only surface (`state_events`, `recycle`) do for a basic agent?
3. How the close/quit guards and the respawn guard behave for a workspace with no status.
4. Whether `agy` needs the same GUI-PATH capture and env stripping that CC does, smoke-tested from an installed build.
5. How `agy --continue` scopes "most recent conversation" (per directory or global?). If it is global, the basic resume may need `--conversation <id>`, or it may not be viable. → **Answered (WP1 P3):** neither. It falls back to an **ancestor** directory's conversation, so the resume uses `--conversation=<id>` (arch §D).
6. Which standing guards (the workflow-gate OFF invariant, `workspaceSurfaces`) must learn the new agent axis.

### The direction from here: a paired phone (2026-12-18)

**The operator's phone becomes a second control surface for Claudesk, over a network link Claudesk owns.** These constraints are product-level:

- **Off until paired.** The link is a core-tier setting, default OFF and not behind the workflow gate. Nothing listens until the operator enables it and completes a pairing; Unpair (in Claudesk or on the phone) closes every listener and deletes the pins.
- **Where it listens (the operator's design):** always on the Mac's tailnet address; on the Wi-Fi address **only** on networks the operator marks trusted (identified by default gateway MAC + subnet, no Location Services), closed the moment the network changes. Never `0.0.0.0`. The authentication is the real gate, not the network.
- **Who may connect:** exactly one phone, by pinned mutual TLS 1.3 on both sides, with no CA. Pairing is a QR code on a Claudesk sheet carrying a single-use code that expires in 2 minutes, then a **"Pair this phone?"** confirm on the Mac. Pairing again replaces the old pin.
- **Trust = the operator's keyboard** (ruling 2 above): no per-command gate, remote workspaces included, works while locked. The connected state is always visible in Claudesk, and Unpair is one click.
- **A display and command surface only.** The phone's status is the same `display_state` the filmstrip shows (verify-human reads blue), from the hook-driven broadcaster: never PTY parsing (Core Principle 2). Workspaces are addressed by id, never by slot. Commands do what the matching Claudesk control does, nothing more; a command whose surface is absent for that workspace (e.g. restore with the workflow gate OFF) is refused in plain words (Core Principle 7).
- **Bluetooth HID is untouched.** The phone's Keyboard & mouse mode keeps sending Claudesk's own hotkeys; nothing in the link may change or break them.
- **Secrets stay out of logs.** No addresses, fingerprints, codes or delivered text in any log; counts only.

**Left for research and arch** (questions, not decisions):
1. The TLS stack (`rustls` + `tokio`?), self-signed certificate generation, and Keychain storage of Claudesk's private key from an unsigned dev build vs the signed release.
2. How the listener tracks the tailnet address and the Wi-Fi network: gateway-MAC detection from the routing/ARP tables, and the re-bind on a network change.
3. Whether Bonjour (`_claudesk-link._tcp`) is needed on trusted networks, and with which crate.
4. How `keys` reaches "whatever has focus inside that workspace" (terminal vs Prompt editor) without macOS keystrokes, and how `focus.panel` is derived.
5. How `deliver_text` and `send_prompt` drive the Prompt panel of a workspace that is not center stage.
6. Dev/prod isolation: separate port, pin and Keychain item per identity; the dev link off by default.
7. Which standing guards bind the new surface (the workflow-gate OFF invariant, `agent_caps`, `workspaceSurfaces`, the main-thread rule for window activation).

## Target Audience

**A single operator: the author.** This is a personal tool designed against one person's workflow: heavy Claude Code use, the companion workflow system at `~/.claude/skills/`, daily Sublime use, macOS, 20+ rotating projects, and now more than one Mac. It is open-sourced so anyone with a similar setup can use or adapt it.

**Two tiers, one app (refined 2026-07-20, unchanged here).**
- **The workflow-independent core** is for any Claude Code user, out of the box, with zero config: the picker, the workspaces, the PTY terminals, the IDE half, and the hook-driven status surfaces. **Remote workspaces' terminal and status sit in this tier.**
- **The workflow-orchestration layer** covers everything that assumes the workflow system: the docs viewer, auto-resume, drive mode, skill buttons and the supervisor. It is opt-in behind `workflow_features_enabled` (default OFF), and with the gate OFF the app is **byte-identical** to one that never had the layer. A one-time invite explains how to enable it.

**"No concession" still means** that nothing is built *for* a secondary user at the operator's expense, and the roadmap is not bent for them. The refinement only forbids dead affordances. Remote workspaces follow the same rule: they exist because the operator needs them, and they get no general remote-dev features beyond that. **So does the phone link (2026-12-18):** it is core-tier but default OFF with no socket bound, so a user without the companion app meets neither an affordance that does nothing nor an open port. → `design-priors.md` → `gate-substrate-dependent-feature-class-behind-default-off-opt-in`.

## Success Metrics

Metrics name an **outcome**, never a mechanism or "every X". Both shapes were refuted by the build twice (the Group C lesson). Metrics 1–6 are **met** (Group C exit, M13, 2026-08-18). Their as-built details and corrections are in the archive.

1. ✅ **Time-to-productive on a project drops from minutes to <10s.** Pick a project and get a workspace with CC running in the project directory, ready to type.
2. ✅ **The clean-context ritual is one click.** Recycle Session (M13) does handoff → wait for a composite completion marker → respawn → restore. It is also a callable operation.
3. ✅ **The skills the operator actually types by hand are one click.** That is the fixed five-button row (M13), not every skill.
4. ✅ **Finding the CC that is waiting on you takes under 1 second of scanning, with zero clicks, inside the window** (the filmstrip).
5. ✅ **Returning to a project is one click however the last session ended,** and the active drive mode is visible on the picker row at the moment of that click.
6. ✅ **The same <1 s glance works with Claudesk out of focus** (PiP Auto mode and the menu-bar alarm).
7. **A project whose compute lives on another Mac is as one-click and as glanceable as a local one.** Picking it opens a workspace on its CC session. Metrics 4–6 hold for it unchanged. After a network drop or the remote sleeping, the operator is back in the **same** session without retyping anything. *(The open-time budget is set against metric 1's <10s once the probe has measured a warm connection; it is not asserted here.)*
8. **(New 2026-12-01) A project the operator works in with `agy` no longer needs a terminal outside Claudesk.** Picking it opens a workspace with `agy` ready to type in the project directory in <10s (metric 1). It sits in the same filmstrip as the CC workspaces, and a CC project's behavior is unchanged. *(Its dot is as glanceable as `agy`'s official hooks allow: a partial state set is acceptable, and scraping is not.)*
9. **(New 2026-12-18) From the phone, the operator can see which workspace needs them and answer it without touching the Mac.** The phone's tiles show each workspace's name and dot exactly as the filmstrip does, and dictated text (any language), ↑/↓/⏎ and send reach the named workspace with Claudesk behind another app or the Mac locked. With the link off, Claudesk has no listening socket and behaves exactly as before.

## Core Principles

1. **Lite over featureful.** If it isn't a daily friction, don't build it. Reject scope that turns this into a general-purpose IDE or a remote-development platform.
2. **CC-process-aware and workflow-state-aware, never terminal-scraping.** Session state comes from CC's official hook channel, and workflow state from known files, read-only. This line separates Claudesk from "tmux with a nicer skin." It holds for remote workspaces too: their state crosses the network as hook events, never as parsed output. It also holds for other agent CLIs: an agent with no official state signal shows **no status**, never status read from its output.
3. **The Sublime *features* are sacred, and both Sublime apps stay one click away.** The in-app editor is the primary editing surface and must be a genuine replacement (multi-cursor, ⌘P, palette, project find/replace, splits, minimap). Sublime Text and Sublime Merge stay as permanent buttons, Merge for staging, blame, history and blob-at-revision.
4. **One window, many workspaces, fewer prompt-level rituals.** Never manage OS windows for Claudesk itself. A state that affects how every skill runs is visible at a glance and changeable in one click: spawn-time choices on the picker row, skill buttons in the workspace header.
5. **No per-project config burden.** Projects are added and removed in the UI. Nothing goes in the repo: no `.claudesk.json`, no launcher scripts. A remote workspace's host settings live in `projects.json` with everything else.
6. **Status visibility scales beyond the foreground.** Every session's state is reachable with at most one action from any app, Space or workspace, including sessions running on another machine, and (once paired) from the operator's phone.
7. **(New 2026-11-14) A surface works or it is absent.** Workspaces now come in kinds (local project, profile, remote). A surface that cannot function for a workspace's kind is **hidden for that workspace**: never greyed out, never empty, never erroring. This extends the no-dead-affordances rule from the workflow gate to workspace kinds.

## Anti-Goals

- Not a VSCode replacement or a general-purpose IDE.
- **Not a remote-development platform.** Remote means the operator's own Macs over SSH. There is no multi-host management screen, no cloud dev environments or containers, no remote editing or diffing (for now), and no system extension on the main box.
- Not cross-platform. macOS only, but avoid needlessly foreclosing a later Windows client.
- Not multi-user; no team or sharing features. Teammates watch over screen sharing. *(A paired phone does not change this: one operator, one phone, 2026-12-18.)*
- **Not a remote-access server** (2026-12-18). The phone link is the only inbound listener: one paired device, one protocol, off by default. No web UI, no API for other clients, no second paired device, no listener on an untrusted network.
- Not a Claude Code fork. Claudesk wraps the official CLI.
- **Not an agent-agnostic abstraction layer** (2026-12-01). Other agent CLIs get the core shell. Claudesk does not generalize CC features, hooks or the workflow layer to them.
- Not an extension ecosystem.
- **Not multi-window for Claudesk itself.** The PiP and the menu-bar item are the only auxiliary surfaces. Sublime windows are external apps.
- **The PiP is display-only.** Click-to-focus is a Future Possibility.

## Future Possibilities (not scheduled)

The architecture should leave room for these; none of them is on the roadmap.

- **PiP click-to-focus.** A tile click brings Claudesk forward on that workspace. Still deferred as of 2026-11-14 because display-only hasn't proven insufficient.
- **A visual view of workflow state**: the current state, valid next transitions, drive mode, pending SURFACE items and back-loop history. *(The enforcement half of the old "migrate the state machine into Claudesk" idea was absorbed by the M15 supervisor, which is headless and follows the "absorb the machine, not the skills" ruling. Only the visualization half remains here.)*
- **The deferred remote rows:** editor, diff and file reach on a remote workspace; time analytics and the supervisor for remote sessions; and more than one remote host.
- **Further workspace kinds,** if dogfooding asks for them.
- **More for basic-tier agents:** `agy` on a remote host, the states `agy`'s hooks cannot report today, if they become officially observable later, and a third agent CLI on the same basic tier.

*Shipped since the original list: time-tracking integration (M9, as the time-analytics panel). Resolved: all four 2026-06-15 open design questions (thumbnail cost → M1 probe PASS; PiP mechanics → M5 NSPanel; menu-bar item → M7 tray alarm, popover cut; tab shell → built from scratch in M1).*
