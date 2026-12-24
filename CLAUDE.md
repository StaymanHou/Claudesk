# Claudesk

## Project Overview

**Claudesk** — a macOS-only, single-user, open-source "lite IDE" that puts the daily Claude Code + Sublime Text workflow in **one window with multiple virtual workspaces inside it**. The pain point: starting work on any given project takes minutes of repetitive setup (open terminal → cd → `claude`, open Sublime Text and load project, open Sublime Merge and load again, occasionally a second terminal and cd again). Over 20+ rotating projects with 3–4 in flight on any given day, this cost compounds. Compounding it: when several projects ARE in flight, finding the one waiting on input means clicking through windows or switching Spaces — a second-order tax on top of the launch tax.

Claudesk provides:
- **VSCode-style project picker** — click a project → full environment fires up in <10s. Each pick opens a new **workspace** inside the existing Claudesk window (a new tab/stage), not a new OS window.
- **One workspace = one project = one CC session.** Single window holds N workspaces concurrently.
- **Mission Control-inspired layout.** Center stage = the focused workspace, full-size; top filmstrip = live thumbnails of every open workspace, in order, with project name + status dot. Clicking a tile promotes that workspace. The filmstrip collapses to a row of mini status tiles.
- **Left half of each workspace:** Claude Code in a true PTY-backed terminal, yolo mode by default, already `cd`'d into the project. Rendered with xterm.js DOM renderer (no WebGL).
- **Right half of each workspace:** a tabbed panel: Docs, Prompt, Editor, Diff, Terminal.
- **Stateful CC controller (Phase 2):** Claudesk owns each workspace's CC process lifecycle, watches workflow state files, and exposes workflow operations (skill buttons, Recycle Session) as clicks rather than typed slash commands.
- **Menu-bar status item:** an ambient alarm, lit when any workspace awaits input, plus a native menu of actions. ⚠️ The originally planned popover list was CUT (`arch/status-channel-and-surfaces.md` §B.2).
- **Picture-in-picture mini player:** a small always-on-top floating panel (via `tauri-nspanel`) mirroring the filmstrip's status. Display-only: clicking a tile does NOT bring the workspace forward.
- **Smart auto-resume on workspace open (M12):** opening a project fires the right resumption command and **announces it before you click**. ⚠️ **TWO** signals: unclean-exit flag → the `--continue` CLI flag, which **BEATS** `.session.md` → `/session-restore`; else **nothing** (`/session-start` is *never* auto-fired). ⚠️ **`/session-resume` and `/session-pause` DO NOT EXIST** (now `/session-restore` / `/session-handoff`). → `arch/session-resumption.md` → "The two signals".
- **Drive-mode selector on the picker row and (since M13.5) the workspace header:** `stepping` / `orchestrated` / `autopilot` / `fsd` (⚠️ **not** `step-by-step`/`full-autopilot`; authority is upstream `transitions.md`). ⚠️ A native `<select>` because the set is **closed**: a bad mode string fails serde and takes the whole project list down. Never generalize the model override's open-string rule here. → `arch/session-resumption.md` → "The picker-row cell".
- **Sublime launchers (both KEPT permanently — revised 2026-06-20, WP8):** Sublime Text and Sublime Merge are each one click away via icon buttons in the right-panel tab row. ⚠️ The Sublime *Text* pop is **NOT removed** — the in-app editor is the *primary* editing surface, but Sublime Text stays as a permanent escape hatch. See "Key Decisions" below.

Audience — **two tiers** (stance refined 2026-07-20; supersedes the earlier flat "no design concession for users who don't share the workflow"): (1) the **workflow-independent lite-IDE core** — picker, workspaces, PTY terminal, editor/diff, hook-driven status surfaces, time analytics — which any Claude Code user gets out of the box; and (2) an **opt-in, default-OFF workflow-orchestration layer** (M10.9's `workflow_features_enabled` gate) for users who install the companion workflow system at `~/.claude/skills/`. The primary user is a single operator (Stayman) running that system against 20+ rotating projects on macOS. The refinement is not a softening: with the gate OFF the app is byte-identical to one that never had the workflow features, so a secondary user meets **no dead affordances** rather than a diluted tool. See `workflow-system/product/vision.md` §Target Audience + roadmap M10.9.

Full vision, roadmap, research, architecture, and WBS live in `workflow-system/product/`.

## External reference

The companion workflow-system project (`my-claude-code-customization`) is symlinked at `_ref/claude-customization/` (gitignored). It's the source of truth for the workflow skills, orchestrator agents, and `transitions.md` that Claudesk integrates with. Read from it when you need current skill or transition definitions. Notable paths:
- `_ref/claude-customization/workflow-system/product/transitions.md` — pause-policy tables and drive-mode definitions
- `_ref/claude-customization/agents/<workflow>-workflow/AGENTS.md` — orchestrator procedures
- `_ref/claude-customization/skills/` — skill bodies (installed copies live at `~/.claude/skills/`)

## Tech Stack

- **Tauri 2** (2.9.x line) — Rust desktop framework with native WKWebView on macOS; ~3MB bundle, ~30–40MB RAM idle. Single `WebviewWindow` hosts all workspaces (no multi-webview).
- **Rust** (stable, ≥1.88) — backend: process lifecycle, PTY, filesystem, external-tool launch (Sublime via `sublime_open`), project config persistence. Phase 2 also: Unix-socket hook listener + status broadcaster.
- **TypeScript + React 19 + Vite** — frontend. WorkspaceList in React state; all workspaces stay mounted, switching center stage is `display: none` toggling.
- **xterm.js** (`@xterm/xterm` + `@xterm/addon-fit`) — terminal renderer. **DOM renderer only — no `@xterm/addon-webgl`.** Research established that WebGL contexts cap at ~16 per browser page; with a multi-workspace tab shell, the DOM renderer is simpler and good enough for the foreground.
- **`tauri-plugin-pty`** (wraps `portable-pty`) — embedded PTY in the Rust core (NOT node-pty + sidecar).
- **In-app Sublime-pop hotkey** — a webview `⌘⇧E` `keydown` handler owned by the focused workspace (WP8). NOT an OS-global shortcut: no `tauri-plugin-global-shortcut`, no macOS Accessibility permission. (The OS-global approach was built then rejected at verify-human 2026-06-19 — see WP8 in `workflow-system/product/archive/phase-1-bare-shell-poc/wbs.md`.)
- **`tauri-plugin-fs`** / **`tauri-plugin-dialog`** — file IO, file dialogs. (The Sublime launch uses `std::process::Command` directly, not `tauri-plugin-shell`.)
- **Phase 2 additions:** `tauri-nspanel` v2.1 (PiP NSPanel), `notify` (`workflow-system/state/.session.md` file-watcher).
- **No database, one exception** (the time-analytics SQLite store) — project list is a flat JSON file at `~/Library/Application Support/com.claudesk.app/projects.json` (`app_data_dir()` resolves to the bundle identifier `com.claudesk.app`, not the productName).
- **No backend infrastructure** — single-user desktop app.

## Project Structure

⚠️ Strategic docs + workflow state live under one `workflow-system/` root (migrated 2026-07-28, `aacc687`); `docs/` holds only `lessons/` + `demo/`. **A pre-migration reference to `docs/product/*` or a top-level `workflow/` is stale** — see the tree below for the live layout.

```
claudesk/
├── CLAUDE.md                  # this file
├── CHANGELOG.md               # append-only narrative log
├── README.md                  # + docs/demo/*.gif embeds (M8)
├── runtimes.md                # per-project runtime registry (long-command timeouts)
├── _ref/                      # gitignored — symlinks to companion repos for read-only reference
├── docs/
│   ├── lessons/               # extracted topic docs — verify-self tiers, MCP-bridge caveats,
│   │                          #   sandboxed-$HOME, PiP main-thread rule
│   ├── reference/             # reference material
│   └── demo/                  # filmstrip.gif, pip.gif (M8 demo assets)
├── workflow-system/
│   ├── product/               # vision, roadmap, arch, wbs, design-priors, context
│   │   ├── m11-wbs-parked.md  # M11's decomposition, parked while M10.9 runs
│   │   └── archive/           # <cycle-name>/ per closed milestone (11 so far)
│   ├── outbox/                # HANDOFF-to-mccc-*.md — Claudesk-side copies of messages SENT to
│   │                          #   other workspaces (mirror of their inbox/); cited by bare filename
│   └── state/
│       ├── wip/               # active feature/task/incident items
│       ├── backlog.md         # SURFACE discoveries (+ backlog-quality-findings.md)
│       ├── archive/           # completed items
│       └── .session.md        # transient session pointer (gitignored)
├── src/                       # frontend (React 19 + TS)
│   ├── components/
│   │   ├── workspace/         # Workspace, RightPanelHost, Filmstrip, editor/,
│   │   │                      #   diff/, filetree/, search/, dashboard/, finder/
│   │   └── picker/            # ProjectPicker (+ today's ad-hoc settings strip)
│   ├── state/                 # WorkspaceList store, fsChange, appView
│   ├── pip/                   # PiP NSPanel webview entry
│   ├── updater/               # in-app updater UI (M10)
│   ├── menu/                  # menuBridge (native menu → webview)
│   └── probe/                 # dev-only harnesses (not shippable UI)
├── src-tauri/                 # Rust backend (~20 modules)
│   ├── src/
│   │   ├── cc_session/        # CcSession trait + PtyCcSession impl
│   │   ├── config_store/      # projects.json + settings.json persistence
│   │   ├── status_broadcaster/# hook events → workspace-status fan-out
│   │   ├── hook_socket/       # AF_UNIX listener; hook_install/ registers in ~/.claude
│   │   ├── time_store/        # time-analytics SQLite (write-gated) + reclassify/
│   │   ├── editor_fs/ fs_index/ fs_watch/ git_diff/ git_status/
│   │   ├── pip/ tray/ app_menu/ updater/ env_path/ sublime/ finder/
│   │   └── lib.rs, main.rs
│   ├── Cargo.toml
│   ├── tauri.conf.json        # + tauri.dev.json (dev-identity overlay)
│   └── capabilities/
├── tooling/demo/              # dev-only demo-GIF pipeline (M8)
├── tmp/scratch/               # gitignored throwaway vitest specs (NOT the CC scratch workspaces:
│                              #   those live OUTSIDE the repo in ../claudesk-scratch/)
├── package.json
├── pnpm-lock.yaml
└── tsconfig.json
```

## Dev Environment

**Rationale for host-based dev env (copied from arch.md):** This is a desktop application targeting macOS. Tauri development requires direct access to the host's WKWebView, macOS code-signing chain (for later phases), and native windowing — all of which a Docker container on macOS cannot provide. The standard Tauri 2 toolchain runs natively on macOS via `rustup` + `node`. Industry practice for Tauri development is host-based; Dockerizing it would add friction without benefit.

Commands run directly on the host. Standard setup and tooling apply.

## Getting Started

### Prerequisites

- **macOS** (this project is macOS-only and will not be tested on Linux or Windows)
- **Rust** (stable, ≥1.88) via `rustup`
- **Node** 20 LTS or newer (recommend `fnm` or `nvm`)
- **pnpm** (preferred) — `npm i -g pnpm` or via `corepack enable`
- **Xcode Command Line Tools** — `xcode-select --install`
- **Sublime Text** with `subl` on `PATH` (or fallback to `open -a "Sublime Text"`)
- **Sublime Merge** with `smerge` on `PATH` — Phase 2 only
- **Claude Code CLI** (`claude`) installed and authenticated independently before launching Claudesk
- _(No macOS Accessibility permission needed — the Sublime launchers are in-app buttons, not OS-global shortcuts.)_

### Setup

From a fresh checkout:

```bash
pnpm install
pnpm tauri:dev   # dev build — runs under the com.claudesk.app.dev identity (isolated from a prod install)
```

To build a production `.app`:

```bash
pnpm tauri build
```

**Dev/prod isolation:** always `pnpm tauri:dev`, never plain `pnpm tauri dev` (it would collide with a prod install). The dev build has its own identity (`com.claudesk.app.dev`), app-data dir, hook socket and hook registration, so it runs **concurrently** with the installed `.app`. Details: `workflow-system/product/arch/foundations.md` → "Dev/prod isolation".

## Development Conventions

- **Workflow system.** This project follows the workflow system documented in `~/.claude/CLAUDE.md` (Product → Feature/Task/Incident state machines). Use `/session-start` for end-to-end orchestration; entry-point slash commands (`/feature-plan`, `/feature-spec`, `/task-plan`, `/incident-report`) for single-step work.
- **WIP layout.** Active features in `workflow-system/state/wip/<feature>.md` using the Work Tree format (see `~/.claude/CLAUDE.md` → "Work Tree Format"). Discoveries logged in `workflow-system/state/backlog.md`. Completed items archived to `workflow-system/state/archive/`.
- **CHANGELOG.md.** Append-only narrative — `**Feature shipped:** …`, `**Task closed:** …`, `**Backlog resolved:** …`, etc. Closing skills write to it automatically.
- **Code style.**
  - **⚠️ `pnpm verify:auto` IS the per-phase verify-auto gate — run that one command, not a remembered list.** Order: `lint` → `format:check` → `tsc --noEmit` → `check:link` (rollup; the only step that sees a deleted export at runtime) → `vitest` → `cargo fmt --check` → `cargo clippy --all-targets -D warnings` → `cargo doc` (broken links denied) → `cargo test`. ⚠️ **`cargo fmt --check` and `--all-targets` are in there deliberately** (never `--lib`, which skips the test target). Why each step earns its place — no CI/no git hook, the Prettier reflow that broke a `?raw` guard, the `cargo fmt` gap found at paydown WP1: `docs/lessons/verify-auto-gate.md`.
  - Frontend: ESLint + Prettier. TypeScript strict mode on. React 19 function components only.
  - Backend: no `unwrap()` outside of tests; use `?` with typed error returns (`thiserror`).
- **Dark mode only.** Claudesk's UI is **always dark** — it never follows the OS theme. Do NOT add `@media (prefers-color-scheme: light)` blocks or any light-theme tokens. `:root` in `src/App.css` sets `color-scheme: dark` and unconditionally dark color tokens; keep it that way. A light/theme toggle is explicitly out of scope (not even a Phase 4 setting).
- **Tests.**
  - Backend: `cargo test` for unit tests; integration tests in `src-tauri/tests/`.
  - Frontend: Vitest for unit tests; component tests where state logic is non-trivial.
  - End-to-end: deferred; manual testing on the host macOS is the verification path in Phase 1.
  - ⚠️ **Read the four verification lessons below before verifying anything non-trivial — they are the single biggest source of defects here, and each one exists because a green result was wrong.**
  - **Installed-build smoke test (dev-vs-installed parity)** · **scratch workspaces** (`../claudesk-scratch/scratch-{a,b,c}`, OUTSIDE the repo, mandatory once a check spawns/answers a CC session) · **⚠️ extracting a pure state machine proves the MACHINE, not its CALLER** (hit twice in M11 WP4, one a shipped CRITICAL — funnel shared-state writes through ONE function and guard *that*). ⚠️ Anything touching PATH, env vars, or external-process spawning MUST be smoke-tested from an installed `.app` launched from Finder/Dock; `pnpm tauri:dev` inherits the terminal's env and will not reproduce GUI-PATH failures. → `docs/lessons/verify-self-tiers.md`
  - **⚠️ Live verify-self via the `tauri` MCP bridge** — prefer it over carrying visual/DOM checks to the operator, but read the caveats first: several have produced false verdicts, including (h) a freshly-opened CC pane reading blank, (i) the xterm DOM not being the buffer, and (l) `__TAURI_INTERNALS__` having no `invoke` property to patch. ⚠️ Instrument **agreement is not correctness** when both share a defect, and **never conclude "no IPC happened" from a JS-level tap without a positive control**. → `docs/lessons/mcp-tauri-bridge-caveats.md`
  - **⚠️ Guards that report green while checking nothing** — 19 numbered ways a guard stops checking, the comment-budget rule, and THE render-harness authority (jsdom render + live `act`/`createRoot` mounts work today with no new dependency; render a DOM question, guard only a source question). Ask before trusting any guard: *could this pass if the code it names were deleted?* and *which steps can actually APPEAR in what I am asserting over?* ⚠️ Mutation-prove each form INDIVIDUALLY. → `docs/lessons/source-text-guards.md`
  - **Sandboxed-`$HOME` launch** — verifying a `~/`-touching feature without touching the operator's real home. ⚠️ The `RUSTUP_HOME`/`CARGO_HOME`/`PATH` overrides are mandatory, not optional. → `docs/lessons/sandboxed-home-verification.md`
- **One window, many workspaces.** Claudesk is single-window; N projects = N workspaces inside it, switched via filmstrip tiles. ⚠️ **Multi-window for Claudesk itself is explicitly out of scope.** The only auxiliary surfaces are the PiP NSPanel (M5) and the menu-bar item (M6/M7: an icon and a native menu, no window). Popped Sublime windows are external apps, not Claudesk windows, so they don't violate this (see the Sublime launcher decision below).
- **Tab-shell substrate ships in Phase 1.** Even though Phase 1 only ever opens one workspace at a time, the WorkspaceList + Center Stage + (empty) Filmstrip layout is built from day one. Phase 2 plugs into the existing structure rather than reshaping it. Design for N=1 with N>1 in mind.
- **All workspaces stay mounted.** Switching the center stage is `display: none` / `display: block` toggling, never an unmount/remount. PTY connections persist across switches; CC sessions in background workspaces continue to receive output (buffered to xterm scrollback).
- **xterm.js DOM renderer only.** Do not load `@xterm/addon-webgl`. The WebGL renderer caps at ~16 contexts per page across all xterm instances on the page combined; with a multi-workspace tab shell that's a real ceiling, and the modern DOM renderer is fast enough for the foreground workspace. If a single-workspace user ever proves the DOM renderer can't keep up, the decision is reversible (one-line addon load) — but never load it speculatively.
- **Single `WebviewWindow`, no multi-webview.** Tauri 2's multi-webview API is `unstable`-flagged and offers webview isolation we don't need (all workspaces share Claudesk's trust boundary). All workspaces are React components in one webview.
- **No `.claudesk.json` per repo.** Project list is centralized at `~/Library/Application Support/com.claudesk.app/projects.json` (the bundle-identifier path `app_data_dir()` returns). Adding or removing a project is a UI action, not a per-repo file edit.
- **`CcSession` trait is a stable seam.** Claudesk's "how to drive CC" path goes through `CcSession`. Phase 1 has `PtyCcSession`; never bypass the trait when calling CC from anywhere else. Phase 2 extends the trait with `state_events()` and `recycle()`; future work could swap to an `SdkCcSession`.
- **PTY byte-injection for input; hook channel for state. ⚠️ NEVER from PTY output.** We write bytes into the CC pty to send a slash command, but we do **not** parse CC's output text to infer state: workflow state comes from `workflow-system/state/.session.md` via a file watcher, and CC's idle/running/awaiting-input state from its official hook channel over a Unix socket. ⚠️ **`PostToolUse` is the answer-resume signal** (answering a prompt fires it, NOT `UserPromptSubmit`), and **`Notification`→AwaitingInput is gated on `notification_type`** backend-side in `status_broadcaster::event_to_state`. ⚠️ **An UNLISTED `notification_type` falls back to AwaitingInput — right for input-needed types, WRONG for completion ones; classify each new one deliberately** (M13.5 WP2: `agent_completed` fell through and lit the dot blue; `SubagentStop` was never involved). ⚠️ **FOUR states, not three** — `Stop` with outstanding background work → `BackgroundWork` (purple). The hook forwards the **count + each task's `type`, never command/description**. ⚠️ **A `monitor`-only `Stop` (an artifact watch) is Idle** (M16.5 WP4; exclude that one type, never allow-list; the count decides when the types are absent or misaligned). ⚠️ **Every verify-human pause reads BLUE** via a gated **display overlay** (`attention`), not a fifth state. Display surfaces read it through `display_state`/`displayStateFor`; the close/quit and respawn guards read `state`. ⚠️ **One exception, and only before typing for the phone:** `cc_status_file.rs` reads CC's undocumented `sessions/<pid>.json` (is a question open? the Remote Control ID); never feed a status surface from it → `arch/companion-link.md` §F. Full event table, 5-type vocabulary, socket path: `workflow-system/product/arch/status-channel-and-surfaces.md`.
- **CC hook channel uses Unix socket, not shared file.** Resolved by research: with three concurrent status-surface consumers (filmstrip, menu-bar, PiP), Unix-socket multi-consumer concurrency wins decisively. Claudesk opens the socket on launch; the installed CC hook script writes one JSON line per event.
- **Status broadcaster fans out one stream to every status surface.** Filmstrip (main webview), menu-bar icon (backend), and PiP (NSPanel webview) all read the same `WorkspaceStatusUpdate` broadcast. All three surfaces agree at all times.
- **⚠️ PiP/NSPanel window ops MUST run on the main thread.** Any background-thread/timer path calling a PiP window op must marshal via `app.run_on_main_thread(…)`. Off-main-thread AppKit ops **abort the process with a native exception and NO Rust panic** — invisible to `cargo test`, presenting as clean-launch-then-silently-die. ⚠️ **`#[command]` fns + `on_window_event` are main-thread — which cuts BOTH ways:** an AppKit call inside one is safe, but a `thread::sleep`/blocking poll, or a lock held across a main-thread-marshaling call, **freezes the UI**. A sync `cc_kill` doing exactly this hung the app (P1 2026-08-25; `sample` was the instrument that found it). Blocking work belongs on a worker, or in an `async` command via `spawn_blocking`. ⚠️ **Enforced by `src-tauri/tests/sync_commands_do_not_block.rs`**, which does NOT see a lock held across a marshal or scan `async` bodies. Its blind spots, `LEDGER` and `ASYNC_COMMANDS` table: `docs/lessons/pip-nspanel-main-thread.md`.
- **⚠️ Drive mode: Claudesk NEVER writes the WIP file's frontmatter — REVERSED 2026-08-06** (M12 WP4; the WIP-frontmatter mirror was **rejected**). **As built:** stored per-project in `projects.json` (`default_drive_mode`), delivered as an env-var-gated `UserPromptSubmit` hook `additionalContext` line. ⚠️ **The "companion skills unchanged" half is REVERSED (2026-11-02, M16.5 WP5 5.8):** the skills read the line for the mode but stopped SKIPPING the menu, so mccc was asked for an explicit skip-when-present rule (+ a point-and-select picker); the hook sentence stays fact-only. **Claudesk reads the workflow's world; it does not write it.** Why the mirror could not work + the full pipeline: `arch/session-resumption.md` → "The drive-mode signal".
- **Pre-risky-action checklist for scaffolders.** Scaffolders (`create-tauri-app`, `npm create *`, etc.) can wipe strategic docs. Before running one in a non-empty dir, ensure git is clean and scaffold into a sibling dir then merging. The strategic docs in `workflow-system/product/`, the root `CLAUDE.md`, and the `_ref/` symlink are load-bearing and must survive any scaffold.
- **⚠️ This repo is PUBLIC (GitHub).** Never commit real hostnames, account names, tailnet names or other infrastructure identifiers. In docs and WIPs use placeholders (`<mini-host>`, `<user>`, `~` for a remote home). Before any push, grep **every staged blob** (`git show :<path>`) for the real identifiers; a per-file check misses the ones you didn't think of. Strategic docs, WIP evidence and archived inbox messages are the usual leak path (M17 WP1, 2026-11-14: a remote host and account were redacted from 4 files before `fd4423b`).

## Setup & Ecosystem Gotchas

Setup-time pitfalls discovered during WP1 that any fresh checkout will hit.

- **pnpm v11+ moved `onlyBuiltDependencies`.** The allowlist for postinstall scripts now lives in `pnpm-workspace.yaml` as `allowBuilds:`, NOT in `package.json`'s `pnpm.onlyBuiltDependencies` field. On first install, pnpm v11 auto-generates a stub `pnpm-workspace.yaml` containing the literal text `set this to true or false` as a placeholder — that string must be replaced with `true` (or `false`) before `pnpm install` will succeed. Current state: `esbuild: true` in `pnpm-workspace.yaml`.
- **ESLint pinned to v9 LTS.** ESLint v10 (Nov 2025) is incompatible with `eslint-plugin-react` 7.37.x — the plugin uses `contextOrFilename.getFilename` which v10's API removed (`TypeError: contextOrFilename.getFilename is not a function` on every lint run). `eslint` and `@eslint/js` are pinned to `^9` until `eslint-plugin-react` ships a v10-compatible release. Do not bump to v10 without first verifying the plugin has caught up.
- **Prettier ignores strategic docs by design.** `.prettierignore` lists `docs/`, `workflow-system/` (was `workflow/` before the 2026-07-28 layout migration — the pattern was updated with it, so the unified root stays protected), `CLAUDE.md`, and `runtimes.md` — these are hand-authored prose where Prettier's blank-line-before-bullet-list rewrites are unwanted. Do NOT remove those entries casually; if you need to run Prettier on a sub-tree of those dirs, do it with explicit paths rather than removing the ignore rule. `pnpm format` skips them silently by design.
- **A dependency spike must live OUTSIDE the repo tree.** `pnpm add` in the gitignored `tmp/` still rewrites the tracked `pnpm-lock.yaml` (not `package.json`); spike in the scratchpad and check the lockfile. → `docs/lessons/dependency-spike-outside-repo.md`
- **GUI-launched app inherits a minimal PATH (installed build only; `tauri:dev` never reproduces it).** `src-tauri/src/env_path/` fixes it app-wide at `.setup()`; do NOT add per-spawn PATH hacks. → `arch/foundations.md` → "GUI-PATH capture".

## Current Milestone

⭐ **No active milestone**, and none is scheduled next: start one with `/product-vision` or a `/util-grill-me` pass. ✅ M21 (companion link) closed 2026-12-23, released in `v0.12.0`. ⚠️ **Its WP6 (installed-build acceptance) was WAIVED, not passed**: a phone-link report starts from "the installed Keychain, firewall and Local Network behaviour was never verified" (the real phone did pair with the installed `v0.12.1`). Standing from M19: identity **CC-first, others basic** (prior `cc-first-other-agents-basic`). ⚠️ "Does this agent get X" goes ONLY through `agent_caps` / `agentCaps`; nothing CC-specific is generalized; `agy` status comes from its official hooks only. The `tank-sim-lite-demo` workspace runs on the mini: tank writes to its own `workflow-system/outbox/` there ("read tank's outbox" = fetch it over ssh), and messages to tank go over ssh into the mini's `~/tank-sim-lite-demo/workflow-system/inbox/` (one file, no commit).

**Direction (vision revisit, 2026-11-14; widened 2026-12-01 to "CC-first, other agent CLIs at a basic tier"):** Claudesk is a **cockpit for parallel CC sessions**. A workspace = one CC session in a context (local dir, profile, remote host), and the IDE half attaches where a local tree exists. Prior: `a-workspace-is-its-cc-session`.

⚠️ **Closed cycles' "do NOT re-derive" rulings are EXTRACTED, not dropped. Read the matching file before touching that subsystem:**
- **Companion link (M21, closed 2026-12-23):** as-built `workflow-system/product/arch/companion-link.md`; the standing rules → `docs/lessons/closed-cycles-m21.md` → "Standing rules". ⚠️ Never bind `0.0.0.0`; a paired phone = the operator's keyboard (no per-command confirm); no secrets in logs; read `buffer.active.type`, never the `tui` setting.
- **New-project sheet (M20, closed 2026-12-04):** as-built `workflow-system/product/arch/session-resumption.md` §S (the ⚙️ notes under §S.2–§S.4) → `docs/lessons/closed-cycles-m20.md` → "Standing rules".
- **Agent CLIs (M19, closed 2026-12-03, `v0.11.0`):** as-built `workflow-system/product/arch/agent-clis.md` (each WP's ⚙️ as-built note wins over the design text: e.g. an UNKNOWN stored agent runs Claude Code, availability is read once per picker mount, resume is by the EXACT `last_conversations.json` key and never `--continue`, the hook script drops anything not from Claudesk's own root conversation) → milestone paragraph in `docs/lessons/closed-cycles-m19.md`.
- **Remote workflow substrate (M18, closed 2026-11-20; released after the milestone):** as-built `workflow-system/product/arch/claude-substrate.md` → "Remote hosts (M18)"; the per-WP rulings (the host is `workflow_applicable`'s THIRD input, never the live host account, a host-side trap window runs its child DIRECTLY never in `( … )`, a remote tmux call goes through `remote_cmd::login_shell`) → `docs/lessons/closed-cycles-m18.md`.
- **Remote workspaces (M17, closed 2026-11-17, `v0.9.0`):** as-built `workflow-system/product/arch/remote-workspaces.md`; every per-WP ⚠️ ruling (the `ssh -S` direct-fallback trap, `tmux attach` never `new -A`, `cc_inject` waits on the PANE's bracket-paste flag, `(origin, cwd)` routing, the open check DECIDES, `workspaceSurfaces` + `refuse_remote` first, the on-screen-only poller) → `docs/lessons/closed-cycles-m17.md`. ✅ The remote Recycle gap was fixed at M18 WP1: a relaunch never re-sends the Reconnect door (`relaunchIntent`).
- **Workflow supervisor (M15 + M16.5):** as-built `workflow-system/product/arch/workflow-supervisor.md`. The M15 rulings R-1–R-4, the two refuted premises (`message.model` does not give the context window; there is no skill registry), the mccc ownership boundary ("absorb the machine, not the skills") and every M16.5 WP verdict → `docs/lessons/closed-cycles-m14-m16-5.md`. ⚠️ The supervisor is headless and owns NO guard arm: the OFF-invariant pin stays at 6 arms (12 subjects since M20 WP2's new-project sheet).
- **Media viewer (M16):** `arch/right-panel-surfaces.md` → "Media in the editor tab" and `arch/security-posture.md` → "Media transport"; its rulings (the 4 GiB cap, no new `TabKind`, the `%PDF-` gate, frame-midpoint seeks) → the same lesson.
- **M14 remainder (R-1 signing reverses M10, minisign stays; R-2 settings = hotkeys only):** the same lesson.
- **M13 / M13.5:** `docs/lessons/closed-cycles-m13-m13-5.md`.

⚠️ **A deleted ES-module export is a RUNTIME failure, not just a `tsc` error** — never split an export deletion from its consumer migration across phases; boot-smoke-test before trusting any live observation on a phase that deleted anything (full write-up: `docs/lessons/verify-auto-gate.md`).

⚠️ **A release is a VERIFICATION prerequisite, not just distribution** — an installed-`.app` check cannot pass until a release containing the feature is installed. ⚠️ **Silence from a component whose success is invisible is NOT evidence it works**: find a positive observable before resolving on "no complaints".

## Previous Milestone (closed)

**⚠️ As-built architecture is organized BY SUBSYSTEM, not by milestone** — `workflow-system/product/arch/<subsystem>.md`, indexed by `arch.md` (split 2026-08-12). A milestone's WBS + probe outcomes live in `workflow-system/product/archive/<cycle-name>/`. Where the `arch/` set and `roadmap.md` differ, **the `arch/` set is the authority** — it is the as-built record, resynced at each `/product-finalize`. ⚠️ **Do not add a new milestone section to it**; edit the subsystem the change belongs to.

**M1–M12 all closed GO** (M1 2026-06-19 → M12 2026-08-12; 15 cycles counting the M10.5/M10.9/M11.5 inserts). ⚠️ **Do not maintain a milestone→as-built table here** — it duplicated `roadmap.md` (which carries each milestone's close note) and the `arch.md` index (which maps every subsystem to its file), so it was a third copy drifting against two authorities. **Look up a closed milestone's as-built home in `arch.md`'s index; its WBS + probe outcomes are in `workflow-system/product/archive/<cycle-name>/`.**

**Releases** via the `/release` skill. ⚠️ **Do NOT record the latest version here — this line went two releases stale once, then went stale again.** `git tag --sort=-v:refname | head -1` is the authority; `main` runs ahead of the last tag by design. Trust anchor unchanged since v0.2.9 (key `774E2E8429FDF78A`), so existing installs self-update; CHANGELOG carries each release's contents.

## Key Decisions

The full list with its reasoning (Tauri over Electron, `portable-pty` over node-pty, PTY injection over the Agent SDK, one window, DOM renderer only, the Unix hook socket, flat JSON, host-based dev, yolo by default): `workflow-system/product/arch/foundations.md` → "Key Decisions". Future possibilities: `workflow-system/product/vision.md`. Restated here only because it is easy to undo by accident:

- **Sublime launchers are click-only icon buttons in the panel tab row** (`sublime/sublimeLaunch.ts`; `sublime_open` / `smerge_open`). ⚠️ **No OS-global shortcut, no Accessibility permission** (built and rejected). ⚠️ **`⌘⇧O` is taken by the Prompt panel** (`panelHost.ts`). **Both launchers are PERMANENT** escape hatches beside the in-app editor (vision Core Principle 3).
