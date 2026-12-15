---
workflow: task
state: close (complete)
completed: 2026-12-15
created: 2026-12-15
docs-only: false
---

# Task: PiP status dots out of sync with the main window — snapshot on mount

**Workflow:** task
**State:** Completed (2026-12-15)
**Created:** 2026-12-15

## Problem Statement
The PiP sometimes shows a grey dot while the main window shows amber (running) or purple (background work), because the PiP webview builds its status map only from `workspace-status` events it receives after it mounts, and nothing gives it the current statuses at mount.

## Context
- Operator report 2026-12-15: "PiP would show grey, while main window shows amber or purple", "since 1 or 2 versions ago", intermittent.
- **Root cause (investigated before planning):**
  - `src/pip/Pip.tsx` folds `workspace-status` into a fresh `emptyStatusMap` from its own mount. The roster has a mount handshake (`pip-ready` → `pip-frame`, `usePipFanout.ts`); status has none ("STATUS is NOT fanned out here — the backend already broadcasts to all webviews"), which misses everything emitted BEFORE the PiP webview existed.
  - The PiP webview mounts late: `pip_set_visible` builds the panel on its FIRST show (`src-tauri/src/pip/commands.rs`), e.g. the first Auto summon. In the operator's live prod session (launched 18:07:31) the PiP page was constructed at 18:34:12 (unified log, `WebPageProxy::constructor` + a 2nd WebContent pid). A second trigger: Tauri's default `on_web_content_process_terminate` handler reloads a webview whose WebContent process dies (`tauri-runtime-wry` 2.11.2 `lib.rs`), which remounts the PiP the same way.
  - Quiet states emit no events for long stretches: Running through a long tool call or subagent, BackgroundWork, AwaitingInput. A PiP mounted during one shows `unknown` (#484f58 grey) until that workspace's next event. Busy-running workspaces self-heal on the next `PostToolUse`, hence "sometimes".
  - No PiP/status code changed in the last two releases (`git log v0.10.0..HEAD`), so this is a long-standing gap made more visible, not a regression.
- The registry already holds exactly what every surface should show now: `WorkspaceRegistry::current_view` over `last_emitted` (overlays on, turn markers cleared), `src-tauri/src/status_broadcaster/mod.rs`.
- Arch: `workflow-system/product/arch/status-channel-and-surfaces.md` §B.3 (PiP as-built).

## Design
- Backend: `WorkspaceRegistry::snapshot()` → `Vec<WorkspaceStatusUpdate>` = `current_view` of every workspace in `last_emitted`; `#[tauri::command] workspace_status_snapshot` (sync, short lock, no emit), registered in `lib.rs`.
- Frontend: pure `applyStatusSnapshot(map, updates)` in `src/state/workspaceStatus.ts` that folds a snapshot entry ONLY for a workspace the map does not hold yet. The PiP map starts empty at mount, so "held" means "a live event already arrived since subscribing", which is newer than or equal to the snapshot. That makes the subscribe-then-fetch race safe without a second ref.
- `Pip.tsx`: in the `workspace-status` listener's `onSubscribed`, `invoke("workspace_status_snapshot")` and fold it with `applyStatusSnapshot`. Subscribe FIRST, then fetch, so no event falls in a gap.
- Main window is NOT changed: it subscribes at app start, before any workspace registers.

## Work Tree

- [x] T1 Backend: `WorkspaceRegistry::snapshot()` + unit tests (overlay carried, turn markers cleared, deregistered workspace absent); `workspace_status_snapshot` command + `generate_handler!` entry; check `sync_commands_do_not_block` ledger needs
- [x] T2 Frontend pure: `applyStatusSnapshot` + unit tests (fills absent ids, never overwrites a live-held id, ignores empty)
- [x] T3 `Pip.tsx` wiring: fetch snapshot on subscribe; render test under `mockIPC` (snapshot-only workspace shows its real dot; a live event delivered before the snapshot reply wins); mutation-prove both
- [x] T4 Comments/docs: `usePipFanout.ts` header ("STATUS is NOT fanned out" → the snapshot handshake), arch §B.3 bullet
- [x] T5 `pnpm verify:auto` green
  - [x] T5.1 Added during act: the gate caught a null snapshot reply throwing inside the `setStatusMap` updater (`appBoot` PiP mount, `snapshot is not iterable`), which would blank the whole panel. `Pip.tsx` now rejects a non-list reply before the updater (logged; live events keep folding)

## Current Node
- **Path:** Task > close (complete)
- **Active scope:** none (archived)
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** 1 (lint warning, logged to backlog; not this task's)

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
[SURFACED-2026-12-15] T5 — `pnpm lint` prints a standing `exhaustive-deps` warning in `XtermPane.tsx` (pre-existing since `92aea81`; its disable comment sits one line too high). Logged as `SURFACE-2026-12-15-XTERMPANE-SPREAD-DEPS-LINT-WARNING`.

## Act evidence
- Rust: `snapshot_is_every_recorded_workspace_current_view_and_nothing_else`; mutant (snapshot returns the raw record, no overlay) → FAILED, restored (shasum match).
- TS pure: 3 `applyStatusSnapshot` tests; mutant (drop the "already held" skip) → "never overwrites…" FAILED, restored.
- TS render (real `Pip` under `mockIPC`, `pipStatusSnapshot.test.tsx`): mutant M1 (no fetch) → both FAIL; mutant M2 (snapshot overwrites live) → only the race test FAILS. Restored (shasum match).
- `pnpm verify:auto` EXIT=0 (95s).

## Verification Observable

**Observable:** In the live dev app, a workspace driven to `running` by a real hook event while NO PiP window exists shows the running (amber) dot in the PiP once the PiP is first summoned, with no further status event sent after the summon.
**Verification command:** (1) dev `settings.json` `pip_mode` → `off`, launch `pnpm tauri:dev` with the Claude-marker `env -u` strip; (2) open `../claudesk-scratch/scratch-a` (`window.__seedWorkspace`), wait for CC to settle; (3) assert `manage_window list` has no `pip`; (4) pipe a `UserPromptSubmit` payload (cwd = scratch-a) into the working-tree `claudesk-hook.pl` at the dev `hook.sock`; (5) `invoke('pip_set_mode', {mode: 'on'})`; (6) read `[data-testid="pip-tile-<id>"] .status-dot` className over the bridge (`windowId: pip`) and the main filmstrip/center-stage dot; (7) the dev `status-channel.log` has no `outcome=emitted` line for that workspace after the summon time.
**Expected result:** PiP dot class contains `status-dot-running`, equal to the main window's dot; zero emitted events for the workspace between summon and read (so only the snapshot can have supplied it). Restore `pip_mode` to `on` afterwards.

## Verification Result

**Status:** PASS
**Date:** 2026-12-15
**Evidence:**
- Before the event and before the summon, `manage_window list` → only `main` ("Claudesk (dev)"), no `pip`.
- Real hook script → dev `status-channel.log`: `1797378406000 STATUS event=UserPromptSubmit cwd=…/claudesk-scratch/scratch-a mapped=running resolved=ws-1 outcome=emitted`
- `pip_set_mode {mode:'on'}` at `1797378409702` → `pipSet: "ok"`; window list now has `pip` (`http://localhost:1420/pip.html`).
- Main: `["status-dot status-dot-running","status-dot status-dot-running"]`
- PiP (read at `1797378419500`): `{"dot":"status-dot status-dot-running","id":"pip-tile-ws-1","title":"scratch-a"}`
- `awk '$1 >= 1797378409702' status-channel.log | grep -c "resolved=ws-1"` → `0`
**Notes:** The PiP mounted ~3.7 s after ws-1's only event and received no event for it afterwards, yet shows running, matching the main window. Only the snapshot can have supplied it, so the operator's failure mode (late-mounted PiP grey during a quiet state) is fixed end-to-end. Cleanup: dev stack killed by PID (prod PID 2403 untouched), dev `settings.json` identical to the original.

## Retrospect
- **What changed in our understanding:** The PiP's status map was never self-sufficient. The roster got a mount handshake (`pip-ready`) at M5, but status was assumed covered because "the backend broadcasts to all webviews", which only holds for webviews that already exist. The PiP is built on its first show, and Tauri's default WebContent-termination handler reloads it, so it can mount at any time. Quiet states (a long tool call, background work, a pending question) are exactly the ones that stay wrong, hence "sometimes".
- **Assumptions that held:** The registry's `current_view` already carried the right per-surface truth (overlays, cleared turn markers), so the fix needed one read-only command, no new state. Subscribe-then-fetch plus "fill only what no live event set" closes the race without a second ref.
- **Assumptions that were wrong:** That this was a regression from the last 1–2 releases. No PiP or status code changed since v0.10.0. It is a long-standing gap that became more noticeable. Also: the first green-looking wiring would have blanked the whole PiP on a malformed reply (`appBoot` caught `snapshot is not iterable` thrown inside the state updater).
- **Approach delta:** Added T5.1 (validate the reply before the updater). Otherwise matched the plan.

## Closure notice
> **Closure notice:** PiP status-dot desync is fixed. On mount, the PiP now reads the backend's current status for every open workspace (`workspace_status_snapshot`) instead of waiting for each workspace's next event, so it matches the main window even when summoned mid-session or reloaded. Verified live in the dev app; it reaches the installed app with the next release.

Requester = operator — closure notice for self-record.
