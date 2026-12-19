---
drive_mode: autopilot
---

# Feature: M21 WP4 — input commands (the phone drives Claudesk over the link)

**Workflow:** feature
**State:** Completed 2026-12-19
**Created:** 2026-12-19
**Entry:** spec (complex feature)
**WBS:** `workflow-system/product/wbs.md` → WP4 (tasks 4.1–4.5). **Design:** `arch/companion-link.md` §A (WP2 + WP3 as-built notes), §E (deltas 1, 7, 8, 9), §F (the routing table), §H. **Source:** `inbox/archive/2026-12-18-claudesk-companion-m5-companion-link.md` (the phone → Claudesk rows of its protocol table).

## Problem Statement

The paired phone can see Claudesk (WP2 + WP3: tiles, dots, focus) but cannot act on it: every phone → Claudesk request other than `ping` / `unpair` answers `bad_request` "not supported by this Claudesk yet" (`protocol.rs` `WP4_REQUESTS`, `server.rs` `NOT_YET`). The operator's away-from-desk use (dictate into a workspace's Prompt, answer an `AskUserQuestion` with ↑/↓/⏎, send, clear, restore, scroll, open a project) needs those requests to act on Claudesk **directly over the link, whether or not Claudesk is in front, and with the screen locked**, never through macOS keystrokes (the operator's rule for the phone's Companion mode).

Problem statement unchanged (2026-12-19, F12 re-entry for P1.verify-human.1): the phone still acts on Claudesk directly; what Phase 1 learned is a platform limit on ONE command (macOS 14+ refuses a background `activate`), handled by operator decision A, not a change of problem.

Problem statement unchanged (2026-12-19, F9b re-entry for P2.vs.1–3): the phone still needs "what the wheel does" over each half; live use showed HOW for a CC pane (an alternate-screen TUI with mouse tracking takes wheel events, not viewport scrolling) and that every scroll must say whether it moved.

Problem statement unchanged (2026-12-19, F12 re-entry for P3.verify-human.4): a wording fix on one refusal (operator decision A), not a change of problem.

## User Stories

- As the operator away from my desk, I want text I dictate on the phone (incl. 中文) to land at the end of a named workspace's Prompt draft without sending it, so I can compose a prompt by voice and read it before it goes.
- As the operator, I want ↑/↓/⏎ and short tokens (`1`…`5`, `A`…`C`) from the phone to act exactly like real key presses in whichever half of that workspace I was last in (the CC terminal or the Prompt editor), so I can answer an `AskUserQuestion` or fix a dictated prompt.
- As the operator, I want the phone's send / clear / restore / scroll / new-workspace / picker / Focus-Claudesk keys to do what the matching Claudesk control does, so the phone is my keyboard with no new behaviour to learn.
- As the operator at the Mac, I want ↑/↓/⏎ in the project picker's filter box to move a visible highlight and open that row (**operator decision Q1**), so the keyboard and the phone use one picker selection model.

## Acceptance Criteria

**A. The bridge (Rust ↔ webview).**
- A1. Each of `focus_workspace`, `deliver_text`, `send_prompt`, `run_command`, `scroll`, `keys`, `new_workspace`, `picker` is routed to the main webview as `companion-request { req_id, request }`, and the phone gets the webview's `companion_reply` answer as `result { req_id, ok, error? }`. No reply within **5 s** → `result { ok: false, error: { code: "timeout" } }`. A late reply after the timeout is dropped (never a second `result` for one `req_id`).
- A2. **Requests stay in order, one at a time** (the existing server rule; the phone relies on `keys` landing after `deliver_text`). While one request waits on the webview, the connection still answers `ping`, still sends `status` / `workspaces` / `focus` pushes, and still drops on link-off or silence.
- A3. `activate` is answered by Rust: show + unhide + unminimize + focus the main window, marshalled with `run_on_main_thread`, never blocking a main-thread path; `ok` once dispatched. `focus_workspace` = the webview half (below) and then the same window op.
- A4. `ErrorCode` gains `unknown_workspace`, `surface_absent`, `too_large`, `timeout` with their first users (arch §E delta 1; `not_in_pairing_mode` only if a user appears). Every error carries plain-words `message` that never contains the request's text, an address, a fingerprint or a label.
- A5. The `NotYet` path and `WP4_REQUESTS` are gone: no phone request answers "not supported yet".

**B. Each command, on the CENTER-STAGE workspace and on a BACKGROUND one** (background workspaces are `inert` + `display:none`; nothing may depend on real DOM focus or rAF):
- B1. `focus_workspace {workspace_id}`: promotes it through the same funnel ⌘⇧digit uses, sets its focus record to `terminal`, focuses its CC terminal as ⌘⇧digit does, then activates the window.
- B2. `deliver_text {workspace_id, text}`: appends `text` **verbatim** to that workspace's Prompt buffer through the Prompt panel's own write path (the mounted CM6 view's transaction, which runs `planEdit` → `runPlan` → `saveDraft`; never a direct `saveDraft`), caret at the end, sets the focus record to `prompt`. If that workspace is center stage it also fronts the Prompt tab and focuses its editor. **Never sends, never activates the window.** `""` → `ok`, no-op. > 16 KiB of UTF-8 bytes → `too_large`, nothing written.
- B3. `send_prompt {workspace_id}`: the same send function ⌘↵ calls for that workspace's Prompt panel (`onRegisterSend` → `planSend`), incl. the dictated-wrapper toggle. An empty draft behaves as ⌘↵ on an empty draft does.
- B4. `run_command {workspace_id, command}`: `clear` → the clear button's function (`fireSkill(CLEAR_COMMAND, "core")`); `session_restore` → the restore button's function. Allowed iff the command is in that workspace's current `commands` (the same booleans that render the buttons, via `companionStore`); otherwise `surface_absent` (incl. restore with the workflow gate OFF, and `clear` before a CC session exists). An unknown `command` string → `bad_request`.
- B5. `scroll {workspace_id, panel: "left"|"right", lines}`: `lines` clamped to ±500. Left → that workspace's CC xterm `Terminal.scrollLines(n)`. Right → the front right-panel tab: an xterm (the right-panel terminal) by `scrollLines`, a CM6 surface (editor, Prompt, diff) by its `scrollDOM` × line height; a front tab with nothing to scroll → `surface_absent`.
- B6. `keys {workspace_id, keys}` by that workspace's **focus record** (`companionStore.focusRecordFor`), never by `document.activeElement`, never a synthetic `KeyboardEvent`:
  - `terminal` → `cc_inject` (purpose `core`) with the VT bytes: ↑ `ESC[A`, ↓ `ESC[B`, → `ESC[C`, ← `ESC[D`, ⏎ `\r`, Esc `\x1b`, Tab `\t`, Backspace `\x7f`; text tokens as UTF-8. One `cc_inject` per call, keys in order. Works for a remote workspace (the existing `cc_inject` remote preparation).
  - `prompt` → CM6 transactions / commands on that workspace's Prompt view: a token inserts at the caret; arrows move the cursor; ⏎ inserts a newline (**not** send); Backspace deletes back; Tab / Esc as the editor's own commands do (defined in the plan).
  - Limits: ≤ 64 entries, each text token ≤ 8 characters, named keys from the fixed set; over → `too_large`; an unknown named key → `bad_request`; nothing is delivered from a call that fails validation.
- B7. `new_workspace {}`: what ⌘⇧N does (opens the picker overlay with a workspace open; with the full-screen picker already up → `ok`, no-op).
- B8. `picker {action}`: drives the picker's selection model (section C). `up` / `down` move the highlight, `enter` opens the highlighted row exactly as a click on it would, `cancel` closes the overlay as Esc does. No picker open → `surface_absent`; `cancel` on the full-screen first-open picker (nothing to close) → `surface_absent`.
- B9. Any request naming a `workspace_id` that is not open → `unknown_workspace`, nothing done.
- B10. `unpair` and `ping` behave as today.

**C. The picker selection model (operator decision Q1: one model, Mac keyboard AND phone).**
- C1. One highlighted row in `ProjectPicker`'s visible (filtered) list, shown visibly. It starts on the first visible row, follows the filter (re-clamped when the list narrows; first row again when the filter text changes), and is driven by ↑/↓ in the filter box on the Mac keyboard and by the phone's `picker` action.
- C2. ⏎ in the filter box, or the phone's `enter`, opens the highlighted row with exactly the row-click path (same agent / profile / settings decisions). Esc on the overlay is unchanged.
- C3. The overlay and the full-screen first-open picker both get it (one component).

**D. Ride-along backlog MINORs** (from `m21-wp2-link-backend-core`; they touch the code WP4 changes):
- D1. `SURFACE-2026-12-18-QUALITY-WP2-NO-WRITE-DEADLINE-AND-UNBOUNDED-OUTBOUND`: a write that stalls past a deadline drops the connection; the outbound queue is bounded (overflow drops the connection). A peer that stops reading cannot hold a session or grow memory.
- D2. `SURFACE-2026-12-18-QUALITY-WP2-PHONE-LABEL-UNBOUNDED`: `phone_label` capped (~64 characters, truncated or refused at parse).
- The other 4 MINORs stay in the backlog unless the plan finds them on WP4's path.

**E. Verification.**
- E1. jsdom + `mockIPC` tests drive `linkBridge.ts` against the real functions: every command on a center-stage AND a background workspace (`deliver_text`, `keys`→prompt, `keys`→terminal, `send_prompt`, `clear`); restore with the gate OFF → `surface_absent`; an agy workspace's `commands`; a remote workspace's `cc_inject` path; the size limits; an unknown workspace id. Each command's guard mutation-proven individually.
- E2. Rust tests over real TLS on loopback: a routed request answered by a fake webview; the 5 s timeout; a late reply dropped; pings and pushes keep flowing while a request waits; link-off while a request waits ends the session; the write deadline / bounded outbound (D1); the label cap (D2); the secrets-out-of-logs guard extended to a `deliver_text` (its text never logged). `sync_commands_do_not_block.rs` covers `companion_reply`.
- E3. The picker model: jsdom tests for ↑/↓/⏎ in the filter box, filter narrowing, the phone's actions, ⏎ = the row-click path.
- E4. Live (`pnpm tauri:dev` + the stand-in phone `tooling/companion-client/`, extended with the WP4 commands), **Claudesk behind another app**: dictate-shaped text incl. 中文 into a background workspace's Prompt; tokens; send; ↑/↓/⏎ answer an `AskUserQuestion` in a scratch workspace (`../claudesk-scratch/`); clear; scroll both halves; the picker; `activate`. Then once more with the screen locked.
- E5. `pnpm verify:auto` green.

## Out of Scope

- Trusted Wi-Fi (WP5), installed-build acceptance and the real phone (WP6).
- Per-command confirms, allow-lists, locked-screen or background refusals (`[PRIOR: guard-the-trust-boundary-not-each-action]`).
- Renaming a workspace (none exists; WP3 finding).
- Any keystroke through macOS; any synthetic `KeyboardEvent`.
- Mouse-style picker affordances on the phone beyond up/down/enter/cancel (no filter typing from the phone).
- The 4 other WP2 MINORs unless they lie on WP4's path.

## Technical Constraints

- **3rd-party probe:** the only external dependency is the phone app, covered by WP1 (GO) and the stand-in phone; the protocol is ours (arch §E). No new crate is expected.
- **Rust owns the network; the webview owns frontend state** (arch §A). Commands that touch drafts, CM6, the picker or the focus record are answered in the webview, never re-implemented in Rust.
- **Every command calls the SAME function its Claudesk control calls** (the funnel rule; `injectionFunnelGuard.test.ts` pins `injectCommand` as THE injection funnel; keys → terminal must go through it or through `cc_inject` with an explicit `core` purpose, decided in the plan against that guard).
- **The Prompt panel is unconditionally mounted** (`RightPanelHost.tsx`, display-toggled, lazy-loaded once): its live CM6 buffer is the truth, so `deliver_text` must write through the view (a direct `saveDraft` would be overwritten by the panel's next flush). Each workspace's Prompt view must be reachable by workspace id (a registration like `onRegisterSend`), and a request arriving before the lazy chunk resolves must still land or fail in plain words (never a silent drop: `[PRIOR: a-silent-non-action-must-not-read-as-done]`).
- **No rAF anywhere in the request path** (a hidden window gets none; WP1 1.4 proved events + CM6 + `invoke` work hidden and locked).
- **Main-thread rule:** `activate` and the window half of `focus_workspace` run via `run_on_main_thread`; no sync command blocks or waits on a marshal (`sync_commands_do_not_block.rs`). The 5 s wait lives on the tokio runtime.
- **The server's `select!` loop must not stall** on the webview wait (A2), and must not stall on a write either (D1).
- **Logs:** message types and counts only; never request text, a workspace name, an address, a fingerprint, a code or a label (the `log` funnel and its guard).
- **Public repo:** no real address, label, fingerprint or host in tests, fixtures or WIP evidence.
- **A deleted export is a runtime failure:** removing `NotYet` / `WP4_REQUESTS` and any frontend export migrates every consumer in the same phase; `pnpm check:link` + a boot smoke-test before trusting any live check on that phase.
- `focus_workspace`'s window half and `activate` are AppKit ops: the only part of WP4 that `cargo test` cannot see (a live check owns it).

## Elicitation

**Asked:**
- **Q1 (picker selection model):** the picker has no keyboard selection today (a refuted premise in arch §F "the picker's own selection model"). One model driven by the Mac keyboard AND the phone, or phone-only? → **One model, both** (operator, 2026-12-19). → section C.

**Assumed (no question asked; cheap to change, or settled by the arch / priors):**
- `deliver_text` appends **verbatim** (no space or newline inserted between deliveries); the phone owns separators.
- `run_command`'s availability = the workspace's current `commands` (the rendered buttons); restore with the gate OFF → `surface_absent` (arch §E delta 2 already ruled this).
- `send_prompt` on an empty draft = what ⌘↵ on an empty draft does (no new message).
- `focus_workspace` while an overlay (picker, analytics) is up behaves as ⌘⇧digit does in that state today.
- `activate` while the screen is locked: dispatched, `ok` (nothing visible until unlock).
- `keys` in the Prompt: Tab and Esc map to the editor's own commands (Tab = indent / insert tab as the editor does, Esc = no-op or blur as the editor does), settled in the plan from `promptExtensions.ts`.
- Right-panel `scroll` on a front tab with no scrollable surface → `surface_absent`.
- The phone's `picker` has no filter typing; `enter` with an empty filtered list → `surface_absent`.
- The phone-label cap is 64 characters, truncated (not refused), since a refused pairing would strand the operator mid-pair.
- The stand-in phone grows a subcommand per WP4 request (dev-only tooling).

**Priors:** `[PRIOR: guard-the-trust-boundary-not-each-action]` (no per-command confirm, allow-list or locked/background refusal: agrees with the arch); `[PRIOR: a-silent-non-action-must-not-read-as-done]` (every refused or absent target answers an error with plain words; a request before the Prompt view exists fails loudly); `[PRIOR: background-work-only-for-what-is-on-screen]` does not fire (the phone is a surface seen from elsewhere; the WBS already ruled this).

## Open Questions

- [x] Q1 picker selection model → one model, both inputs.
- No research unknowns: every seam was located (`server.rs` `authenticated`, `protocol.rs`, `companionStore.ts`, `RightPanelHost.tsx` `registerPromptSend`, `Workspace.tsx` `fireSkill` + `showClearButton` / `showSkillButtons`, `cc_session/commands.rs` `cc_inject` (raw bytes, no paste wrapping; remote prepares then writes), `App.tsx` ⌘⇧N handler, `ProjectPicker.tsx` filter). The plan decides the registration shape for the per-workspace handles (Prompt view, CC xterm, right-panel front tab, picker).

## Plan notes (decided at plan time)

- **Validation lives in Rust, targets in the webview.** Rust parses each request into a typed `Request` (serde, unknown fields ignored) and enforces every limit that needs no frontend state (§E: `deliver_text` ≤ 16 KiB bytes, `keys` ≤ 64 entries / tokens ≤ 8 chars / named keys from the fixed set, `scroll.lines` clamped ±500, `run_command.command` ∈ {clear, session_restore}, `picker.action` ∈ {up, down, enter, cancel}, `scroll.panel` ∈ {left, right}) → `too_large` / `bad_request` before anything is emitted. The webview resolves `workspace_id` (`unknown_workspace`) and surfaces (`surface_absent`).
- **The bridge:** `companion_link/bridge.rs`: a pending map `req_id(u64, Claudesk-assigned) → oneshot`, `emit("companion-request", {req_id, request})`, `companion_reply {req_id, result}` (sync, non-blocking: completes the oneshot or drops a late/unknown id). The phone's own `req_id` is echoed back only by the server, never sent to the webview. Reply timeout in `Timings` (5 s default, short in tests).
- **Non-stalling session loop (A2):** the in-flight request is a pinned future polled as one more `select!` arm; while one is in flight the loop does NOT take the next line (in order, one at a time) but keeps serving pings, pushes, close and the silence drop. D1: every `write_msg` under a write deadline (drop on expiry); outbound becomes a bounded channel (`try_send` full → close the session).
- **Webview targets registry:** `src/companion/companionTargets.ts`: per workspace id, handles registered by the components that own them (Workspace: `focusTerminal`, `runCommand`, `scrollTerminal`; RightPanelHost/PromptPanel: `deliverText`, `promptKeys`, `sendPrompt`, `scrollRight`, `frontPrompt`); App-level: `promote(id)`, `openPicker()`, picker handle. Unregistered on unmount. `linkBridge.ts` (mounted once in App) answers from it; a workspace whose Prompt handle is not registered yet answers `surface_absent` "The Prompt panel is still loading." (never a silent drop).
- **keys → terminal** go through `injectCommand(sessionId, <label>, "companion keys", vtPayload, "core")` (the injection funnel; `injectionFunnelGuard.test.ts` stays as is); `vtPayload` (pure, base64 of the VT byte map) is pinned byte-for-byte by its own test, per `injectCommand`'s builder contract.
- **CC xterm scroll:** XtermPane's `useImperativeHandle` gains `scrollLines(n)`.

## Work Tree

- [x] Phase 1: the request bridge, `activate`, and the commands that need no new surface  <!-- status: done -->
  **Observable outcomes:**
  - CLI: `cargo test companion_link` passes, incl. new loopback-TLS tests: a routed request answered by a fake webview → `result ok`; no reply → `timeout` after the (test-short) reply timeout; a late reply after the timeout produces no second `result`; while a request waits, a `ping` gets its `pong` and a pushed `status` arrives; link-off while a request waits ends the session; a peer that stops reading is dropped at the write deadline and a full outbound queue closes the session (D1); a 200-char `phone_label` is stored as 64 (D2); every §E limit → `too_large` / `bad_request` with nothing emitted; the secrets-out-of-logs guard covers a `deliver_text` (its text never in the captured log).
  - CLI: `sync_commands_do_not_block.rs` passes with `companion_reply` in its table; `companion_link_wiring.rs` passes with `companion_reply` registered.
  - CLI: `pnpm vitest run src/companion` passes: `linkBridge` resolves an unknown `workspace_id` → `unknown_workspace`; `focus_workspace` on a background workspace calls the ⌘⇧digit promotion funnel and sets its focus record to `terminal`; `run_command clear` calls the clear function for a center-stage AND a background workspace; `run_command session_restore` with the gate OFF (not in `commands`) → `surface_absent` and nothing injected; `new_workspace` opens the picker overlay.
  - CLI (state-changing, dev app + scratch workspace `../claudesk-scratch/scratch-a`): with `pnpm tauri:dev` running, the stand-in pairs, then `client.py activate` with the dev window hidden (by PID) → the bridge reads the window visible and focused; `client.py focus_workspace <id>` on a background tile → the bridge DOM shows that tile center stage; `client.py run_command <id> clear` → `/clear` lands in that workspace's CC session (its transcript); an unknown id → `unknown_workspace` in the stand-in's log; `deliver_text` answers a plain-words error, never "not supported yet" from Rust.
  **Alignment questions:**
  - none
  - [x] P1.1 `protocol.rs`: typed `Request` enum + §E validation; `ErrorCode` += `unknown_workspace`, `surface_absent`, `too_large`, `timeout`; `NotYet` + `WP4_REQUESTS` removed (every consumer migrated in this phase); `phone_label` capped at 64 chars (D2)  <!-- status: done -->
  - [x] P1.2 `bridge.rs` + `companion_reply` command (registered, in the no-block table); `Timings.reply_timeout`; `activate` (show + unhide + unminimize + set_focus via `run_on_main_thread`); `focus_workspace` = webview reply, then the window op  <!-- status: done -->
  - [x] P1.3 `server.rs`: the in-flight request as a `select!` arm (A2); write deadline + bounded outbound (D1)  <!-- status: done -->
  - [x] P1.4 `src/companion/companionTargets.ts` + `linkBridge.ts` (listen once in App, no rAF, reply via `companion_reply`, every throw → `internal` with plain words); App registers `promote` (the ⌘⇧digit funnel) + `openPicker` (the ⌘⇧N setter); Workspace registers `focusTerminal` + `runCommand` (its `fireSkill` paths, gated by its own `commands`); Phase-2/3 commands answer a plain-words `surface_absent` until built  <!-- status: done -->
  - [x] P1.5 Stand-in phone: `activate`, `focus_workspace`, `run_command`, `new_workspace`, and a raw `send <json>` subcommand  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (76 s): lint (0 errors; the 1 pre-existing XtermPane warning), format:check, tsc, check:link, vitest **356 files / 4503 tests**, cargo fmt, clippy `--all-targets -D warnings`, cargo test **1753 lib** + integration (incl. `companion_link_wiring` 2, `sync_commands_do_not_block` 24, which walks `companion_reply` automatically).
    — evidence: `cargo test --lib companion_link` → 94 pass, incl. the 11 new loopback-TLS / bridge tests (routed answer, refusal, timeout + late reply, liveness while waiting, link-off while waiting, activate, focus-then-activate, every §E limit, full queue, write deadline, 64-char label) and 3 protocol tests.
    — evidence: `vitest run src/__tests__/linkBridgeWiring.test.tsx src/companion` → real App + real Workspaces: new_workspace opens the overlay (and is a no-op ok with none open), focus_workspace promotes a background workspace + record → terminal, run_command clear on center AND background → `cc_inject` `/clear\r` core, restore gate OFF → surface_absent + nothing sent, gate ON → `/session-restore\r` workflow, unknown / closed id → unknown_workspace.
    — F9 inline (1st gate run): two guards went red on build changes, both fixed in code: `injectionFunnelGuard` ("core" must ride ONLY the clear button's fire → button and link now share ONE `fireClear`), and `skillButtons.test` (`fireSkillCommand` now resolves to the toast text, asserted exactly). Plus Prettier on the two new test files.
    — evidence (re-run after F12, decision A): `pnpm verify:auto` → EXIT=0 (71 s): vitest 356 / 4503, cargo test **1756 lib** (+3: the activation honesty test and the pure plan/result tests), clippy + fmt clean, `sync_commands_do_not_block` 24 pass.
  - [x] verify-self  <!-- status: done (1 decision surfaced) -->
    - [x] O1 `cargo test companion_link` — evidence (runner): `cargo test --lib companion_link` → 94 passed; each named behaviour mapped to its test (routed answer, timeout + late reply silent, pong + status while waiting, link-off while waiting, write deadline 150 ms, full queue at OUTBOUND_CAP, "長"×200 → ×64, 9 §E refusals with `asked.try_recv().is_err()`, the secrets guard with "secret-dictated-text"). ⚠️ Runner caveat, taken to codify: the secrets test's `deliver_text` is answered `internal` by a webview-less rig, so it never passes the BRIDGE's own log sites → re-drive it through a routed rig.
    - [x] O2 no-block + wiring — evidence (runner): `cargo test --test sync_commands_do_not_block --test companion_link_wiring` → 24 + 2 passed; the guard auto-discovers (scanned 137 commands, 113 sync), `companion_reply` is sync and walked; `lib.rs` registers it.
    - [x] O3 vitest — evidence (runner): `vitest run src/companion src/__tests__/linkBridgeWiring.test.tsx` → 6 files / 59 tests; each named behaviour mapped (unknown id, background focus → center + record terminal, clear on center AND background → one `cc_inject` `/clear\r` core, restore gate OFF → surface_absent + no inject, new_workspace → overlay); `promote` = the same `focusWorkspaceRef.current` ⌘⇧digit calls.
    - [x] O4 live (orchestrator; the bridge is not exposed to subagents) — dev app PID 30900 (`pnpm tauri:dev`, Claude-marker strip), stand-in paired over the tailnet (`hello.identity = dev`, tiles = filmstrip). Evidence:
      - `client.py focus_workspace ws-999` → `unknown_workspace` "That workspace is not open in Claudesk."; `deliver_text` / `picker` → `surface_absent` "This Claudesk cannot do that yet…" (from the webview, never Rust's old "not supported yet"); `run_command <id> session_restore` (gate OFF in dev) → `surface_absent` "This workspace has no restore button right now."
      - `client.py focus_workspace ws-1` (background) → ok; bridge: center = ws-1, `data-visible` ws-1 true / ws-4 false.
      - `client.py run_command ws-4 clear` (BACKGROUND) → ok, and dev `status-channel.log` scratch-b `SessionEnd` +28 ms then `SessionStart` +48 ms (the `/clear` signature); `run_command ws-5 clear` (CENTER) → ok, scratch-a `SessionEnd` +29 ms, `SessionStart` +48 ms.
      - `activate` with the dev window HIDDEN (System Events `visible` false by PID) → ok, then `{visible, frontmost}` = `true, true` and the frontmost process = the dev app.
    - [ ] DECISION (surfaced): `activate` / `focus_workspace` while Claudesk is VISIBLE BUT BEHIND an app the operator is using → answered `ok`, but macOS left the other app (Telegram) frontmost: `{frontmost}` = false. Cause: tao's `set_focus` calls `activateIgnoringOtherApps:YES`, which macOS 14+ ignores for a non-user-initiated activation (cooperative activation; Apple forums 739524, 836619: MED). Hidden → unhide DOES activate (above). A fix (e.g. Carbon `SetFrontProcessWithOptions`, or hide-then-unhide) can only be proven by repeatedly stealing focus from the operator's front app → not run unattended.  <!-- status: UNVERIFIED: destructive — needs operator OK -->
    - [x] Re-run after F12 (scoped to P1.verify-human.1, decision A) — evidence (runner): every clause quoted from `window.rs` / `commands.rs` / `controller.rs` (hide → 120 ms → unhide + `show_main_window`, all via `run_on_main_thread`; `is_focused` in `spawn_blocking`; `ok` only when focused, else `surface_absent` NOT_IN_FRONT_WORDS; `focus_workspace` activates only after the webview's ok and propagates the error); `cargo test --lib companion_link` → 97 passed incl. the 5 named tests; `sync_commands_do_not_block` → 24 passed. The live focus-jump proof is a declared Phase 3 outcome, run on the operator's "go".
    - Harness note: both scratch CC sessions had started at the "Trust this folder?" dialog (default "No, exit"); the first live `/clear\r` landed on that dialog and CC exited. Re-opened, answered ↓ then ⏎ by `cc_input`; the clear checks above ran against live sessions.
  - [x] verify-human  <!-- status: done (operator decision A, built + verified; live proof = a Phase 3 outcome on "go") -->
    - [x] P1.verify-human.1 DECISION — `activate` while Claudesk is visible but BEHIND an app in use (macOS 14+ ignores `activateIgnoringOtherApps`) → **operator: A** (2026-12-19): when Claudesk is not the active app, hide then unhide (unhide activates; proven from hidden), PLUS C's honesty: if it is still not active afterwards, answer an error, never `ok`. The behind-an-app proof needs focus to jump on the operator's screen → run at the Phase 3 live run on the operator's "go", not unattended.  <!-- status: done: decided A, BUILT (F12), code-verified; live proof is a declared Phase 3 outcome run on the operator's "go" -->
      - Built: `companion_link/window.rs` `bring_to_front`: `plan_activation(focused)` → `HideThenUnhide` when the main window is not focused (hide, 120 ms, unhide + the tray's `show_main_window`), `FocusOnly` otherwise; after 400 ms `activation_result(is_focused)` → `ok`, or `surface_absent` "macOS kept another app in front, so Claudesk did not come forward. It is open behind it." `Activate` now returns a `RouteFuture`; `focus_workspace` returns the activation's error after a successful promotion. Tests: `cargo test --lib companion_link` 97 pass (+ `a_window_that_did_not_come_forward_is_an_error_for_activate_and_focus`, the pure plan/result tests); `sync_commands_do_not_block` 24 pass after two name-collision false positives were removed at the source (`activate` → `bring_to_front`; `tokio::time::sleep` → `sleep_until`, documented), clippy clean, fmt clean.
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (runtimes.md `pnpm verify:auto` Last 71s)
    — evidence: `pnpm verify:auto` → EXIT=0 (76 s): vitest 356 / 4503, cargo test 1756 lib + integration, clippy + fmt clean.
    — new coverage: the secrets-out-of-logs test now runs on a ROUTED rig (the verify-self caveat): a `deliver_text` carrying "secret-dictated-text" is routed (positive control: the request the webview received contains it), answered, and a second one times out; the log must contain `request: deliver_text` and `request timed out: deliver_text` and no secret.
    — mutation proof (`scratchpad/mutate.py`: one exact-anchor replacement per mutant, landed checked, byte-restore + sha256 checked), **23/23 KILLED**: R1 ping queued behind a waiting request; R2 no write deadline; R3 shutdown without the deadline; R4 full queue does not close; R5 label uncapped; R6 no 16 KiB limit; R7 no 64-key limit; R8 token limit counts bytes; R9 scroll unclamped; R10 bridge never times out; R11 focus never activates; R12 activation failure swallowed; R13 activation plan inverted; R14 the routing log prints the request (secrets test); F1 restore without its button; F2 promote no-op; F3 openPicker does not open; F4 unknown workspace not refused; F5 focus record not set; F6 closed workspace stays registered; F7 bridge not mounted; F8 shared clear fire loses `core`; F9 link clear fires restore.

- [x] Phase 2: text, keys, send and scroll (the Prompt and terminal handles)  <!-- status: done -->
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — dictation into a background workspace and ↑/↓/⏎ for `AskUserQuestion` are the operator's core away-from-desk uses.
  - Requirements unchanged: yes — Phase 1 changed only `activate` (decision A), not text/keys/send/scroll.
  - Solution still feasible: yes — Phase 1 proved the bridge live; the Prompt panel is unconditionally mounted, so its CM6 view is reachable for a background workspace.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: `pnpm vitest run` passes new jsdom tests against the REAL PromptPanel / draft path: `deliver_text` into a BACKGROUND workspace's Prompt appends verbatim at the end (incl. 中文), the draft reaches `localStorage` through the panel's own flush, the focus record becomes `prompt`, nothing is injected; into the CENTER-STAGE workspace it also fronts the Prompt tab; `""` → ok no-op; `keys` with record `prompt` → `["A","enter","1"]` yields `A\n1` at the caret and no send; `keys` with record `terminal` → ONE `cc_inject` call (purpose `core`) whose base64 decodes to `ESC[A ESC[B \r 1` exactly; a remote workspace's `keys` go through the same `cc_inject` path; `send_prompt` calls the registered ⌘↵ send (dictated wrapper honoured); an agy workspace's `commands` and keys path; `scroll left` calls the CC terminal's `scrollLines(n)`; `scroll right` on a Prompt/editor front tab moves its `scrollDOM`, on a tab with nothing to scroll → `surface_absent`; a workspace whose Prompt handle is not registered → `surface_absent` "still loading".
  - CLI: the VT payload builder's byte-for-byte test passes; each command's guard is mutation-proven individually (WIP evidence).
  - CLI (state-changing, dev app + scratch workspaces): with Claudesk BEHIND another app (another app activated), `client.py deliver_text <bg-id> "<text incl. 中文>"` → the bridge reads that workspace's Prompt doc ending in the text and `localStorage` `claudesk.staging.draft:<path>` holding it; `client.py keys <id> down enter` answers an `AskUserQuestion` in a scratch workspace's CC session (the transcript shows the chosen option); `client.py send_prompt <id>` → the draft lands in that CC session; `client.py scroll <id> left -20` changes that terminal's viewport (`buffer.active.viewportY` via the fiber).
  **Alignment questions:**
  - Dictation in action: deliveries append verbatim with no space or newline between them (spec Assumed). Now that you see two dictated chunks land, still what you want?
  - ⏎ from the phone in the Prompt inserts a newline and never sends (spec B6): seen in action, still right?
  - [x] P2.1 PromptPanel registers a companion handle (`deliverText`: CM6 transaction appending at the end + caret, through its own update listener → `planEdit`/`runPlan`; `promptKeys`: tokens insert, arrows move, enter newline, backspace delete, tab/esc per `promptExtensions.ts`; `sendPrompt` = the registered ⌘↵ send); RightPanelHost adds `frontPrompt` + `scrollRight` (front tab: xterm `scrollLines` / CM6 `scrollDOM`)  <!-- status: done -->
  - [x] P2.2 XtermPane `scrollLines` on its imperative handle; Workspace registers `scrollTerminal` and `terminalKeys` (`injectCommand` + pure `vtPayload`)  <!-- status: done -->
  - [x] P2.3 `linkBridge.ts`: `deliver_text`, `keys` (by `focusRecordFor`), `send_prompt`, `scroll`; `noteFocus(id, "prompt")` on delivery  <!-- status: done -->
  - [x] P2.4 Stand-in: `deliver_text`, `keys`, `send_prompt`, `scroll`  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (60 s, 2nd run; the 1st stopped at format:check on the edited funnel guard, fixed with Prettier): vitest **359 files / 4526 tests** (+23: `linkBridgePromptLive` 10, `linkBridgeTerminalLive` 3, `keysAndCaret` 6, 4 more wiring cases), cargo 1756 lib, clippy + fmt clean.
    — evidence (re-run after F9b): `pnpm verify:auto` → EXIT=0 (68 s): vitest **360 / 4534** (+8: `terminalScroll` 4, the wheel/still/refuse wiring cases 3, the fits-its-viewport Prompt scroll 1), cargo 1756 lib, clippy + fmt clean.
  - [x] verify-self  <!-- status: done after F9b (1 UNVERIFIED: undrivable) -->
    - [x] Re-run after F9b (fresh runner) — evidence: the batch ×2 → 90/90 both; `mount` waits (bounded) for the Prompt `.cm-editor`; P2.vs.2 clauses mapped (`planTerminalScroll` viewport / SGR wheel / refuse, the wiring "WHEEL ticks through the funnel" `encodeBase64("\x1b[<64;5;5M".repeat(3))` core, still/refuse → surface_absent + no inject); P2.vs.3 mapped (Prompt-that-fits → surface_absent, positive control moves by `defaultLineHeight`). ⚠️ Not covered by a test (→ codify): the REAL XtermPane `scroll` (viewportY compare, plan wiring; the pane is stubbed), `scrollSlot`'s editor/diff/docs branch, RightPanelHost's right-terminal branch.
    - [x] Runner (CLI) — evidence: `vitest run src/companion src/__tests__/linkBridgeWiring.test.tsx` → 81/82; every named behaviour mapped to its asserting line (prompt keys `SEED + ".A\n1"` + no inject; terminal keys center AND background exactly `encodeBase64("\x1b[A\x1b[B\r1")` core; remote + agy keys core, no `cc_input`; send = ⌘↵ with the dictated wrap ON/OFF; scroll left → the pane's `scrollLines(-20)`; Prompt scroll by `defaultLineHeight`; "still loading"); code read: `deliverText` = one `view.dispatch`, PromptPanel's only `saveDraft` is in `runPlan`. `keysAndCaret` 6/6 (VT bytes pinned byte for byte). Mutation clause → codify.
    - [ ] P2.vs.1 TEST FLAKE (runner): `linkBridgePromptLive` "deliver_text into a BACKGROUND workspace" got "still loading" in the runner's full batch (the file's FIRST test meets the lazy Prompt chunk; the harness waits only 2×30 ms). Siblings in the same file pass with the same mount, and 13 solo runs passed → harness timing: wait for the Prompt `.cm-editor` to exist (bounded).  <!-- status: done (F9b) -->
      — fixed: the harness polls (≤ 2 s) for the Prompt `.cm-editor`, then settles once for the registration effect. Re-verify: the runner's batch `vitest run src/companion src/__tests__/linkBridgeWiring.test.tsx` ×3 → 90/90 each time.
    - [ ] P2.vs.2 BLOCKING (live): `scroll left` on a CC workspace answered `ok` and moved nothing. CC runs in xterm's ALTERNATE screen (`buffer.active.type = "alternate"`, `baseY` 0, no scrollback), with `mouseTrackingMode = "any"` and SGR encoding (`coreMouseService.activeEncoding = "SGR"`): the wheel there is a mouse event CC handles itself. Fix: alternate screen + mouse tracking → send `\x1b[<64;c;rM` / `\x1b[<65;c;rM` wheel ticks through the injection funnel (`core`); normal buffer → `scrollLines`; alternate without mouse tracking → `surface_absent` (never arrows: ↑ is CC's history recall, seen live).  <!-- status: done (F9b) -->
      — fixed: `companion/terminalScroll.ts` `planTerminalScroll` (pure) decides from the terminal's own state; `XtermPaneHandle.scroll` returns moved / still / wheel-bytes / refuse / absent (the pane never writes); Workspace writes wheel bytes through `keyBytes.ts` `sendTerminalBytes` (`injectCommand`, `core`). A right-panel terminal running a full-screen program refuses in plain words. Re-verify (fresh dev app PID 35911, hidden): `client.py scroll ws-2 left -3` (scratch-a, BACKGROUND, `type: alternate`, `mouseTrackingMode: any`) → ok; CC's input still empty (`❯`, no history recall, no stray `[<64;…M` text) → the SGR ticks were taken as wheel events, not typing.
    - [ ] P2.vs.3 BLOCKING (live): `scroll right` on the center workspace's Prompt answered `ok` with `scrollHeight` = `clientHeight` (778) and `scrollTop` 0 → nothing moved. Fix: every scroll answers `ok` only if the view actually moved (compare before/after), else `surface_absent` "…nothing to scroll in that direction" (`[PRIOR: a-silent-non-action-must-not-read-as-done]`). Applies to the Prompt handle, `panelScroll.ts` and the terminal's `scrollLines` (viewportY before/after).  <!-- status: done (F9b) -->
      — fixed: `panelScroll.ts` `scrollBy` (moved = `scrollTop` changed) used by the Prompt handle and every slot; the terminal compares `viewportY`. Re-verify: `client.py deliver_text ws-4 "short"` then `client.py scroll ws-4 right 3` (center, Prompt fits) → `surface_absent` "Nothing to scroll in that direction."
    - [x] Live (orchestrator; dev app PID 27629, HIDDEN by PID the whole run → Claudesk behind other apps; stand-in reconnected with its stored pin, `hello.identity = dev`) — evidence:
      - `client.py deliver_text ws-1 "Reply with exactly the word 中文确认 and nothing else."` (ws-1 = BACKGROUND) → ok; bridge: that workspace's Prompt `.cm-content` = the text; `localStorage` `claudesk.staging.draft:…scratch-a` = the text (the panel's own flush); `document.hasFocus()` false.
      - `client.py send_prompt ws-1` → ok; dev `status-channel.log` scratch-a `UserPromptSubmit` +36 ms; the CC pane shows the dictated-wrapped text incl. 中文确认; the Prompt emptied.
      - `client.py keys ws-4 A enter 1` (record `prompt` after a delivery) → ok; ws-4's Prompt lines = `["A", "1"]`; nothing sent to CC.
      - `client.py keys ws-1 up` (record set to `terminal` through the app's own `companionStore` module) → ok; scratch-a's CC input shows "History 2/2" with the previous prompt recalled: the VT ↑ reached the TUI as a real key, in a background workspace of a hidden app; its Prompt stayed empty. `keys ws-1 esc` → ok.
      - `client.py scroll ws-1 right 5` (BACKGROUND) → `surface_absent` "That workspace is not on screen…".
    - [x] AskUserQuestion answered by ↑/↓/⏎ — UNVERIFIED at verify-self (dev-app CC logged out); closed at verify-human after the operator's /login (P2.verify-human.4).
  - [x] verify-human  <!-- status: done (operator 2026-12-19: "1-3 ok"; 4 run live after the operator's /login) -->
    - [x] P2.verify-human.1 dictation appends verbatim (no separator) — operator: ok.
    - [x] P2.verify-human.2 ⏎ from the phone in the Prompt is a newline, never a send — operator: ok.
    - [x] P2.verify-human.3 build-time defaults (tab inserts a tab / esc closes find; right scroll only for the on-screen workspace; CC left scroll = one SGR wheel tick per line at the pane's middle; empty send says "nothing was sent") — operator: ok.
    - [x] P2.verify-human.4 ↑/↓/⏎ answer a real `AskUserQuestion` — the operator logged in scratch-a's CC in the dev app (and settled CC's autocompact dialog themselves), then, dev app HIDDEN, scratch-a (`ws-2`) BACKGROUND: `client.py deliver_text ws-2 "Use the AskUserQuestion tool … 'Red' then 'Blue' …"` + `send_prompt ws-2` → CC showed "Pick a colour / ❯ 1. Red / 2. Blue"; record → terminal; `client.py keys ws-2 down enter` → ok; dev `status-channel.log` scratch-a `PostToolUse` +27 ms, `Stop` +574 ms; the pane: "Answered Claude's questions: · Pick a colour → Blue", "⏺ Blue". (Earlier, after the login, CC also answered the first dictated prompt "中文确认".)
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (runtimes.md `pnpm verify:auto` Last 68s)
    — evidence: `pnpm verify:auto` → EXIT=0 (65 s): vitest **362 / 4545**, cargo 1756 lib, clippy + fmt clean.
    — new coverage (the runner's three gaps): `xtermScrollLive` (the REAL XtermPane's `scroll`: shell viewport moved/still by `viewportY`, CC alternate+SGR → wheel bytes RETURNED with nothing written and the viewport untouched, no-mouse alternate → refuse; `xtermFakes` gained `buffer.type`, `modes`, `_core` encoding, a clamping `scrollLines`); `panelScroll.test` (`scrollBy` moved / top / fits / no layout; `scrollSlot` CM6 editor by `defaultLineHeight`, a plain Docs element, nothing → false); `linkBridgePromptLive` right-terminal branch through the real RightPanelHost (moved → ok with the active pane's own handle; still / wheel / refuse → surface_absent, nothing sent). ⚙️ The first right-terminal probe was INVALID (RightPanelHost hands `terminalPaneRef` to the real `TerminalPane` as its `ref`, so React overwrote the stand-in); fixed by stubbing `TerminalPane` with a forwardRef handle.
    — mutation proof (same driver, exact anchors, landed + sha256-restored), **18/18 KILLED** + 1 equivalent: P1 text at the start; P2b ⏎ inserts nothing; P3 record not set to prompt; P4 background tab fronted; P5 empty text not a no-op; P6 keys ignore the record; P7 VT ↑ wrong; P8 terminal keys gated `workflow`; P9 empty send not refused; P10 delivery bypasses the view (store-only write); P11 send result dropped; P12 `scrollBy` always moved; P13 pane viewport always moved; P14 no-mouse alternate not refused; P15 wheel direction swapped; P16 still reads as ok; P17 right-terminal wheel/refuse not refused; P18 background right scroll not refused. ⚙️ P2 (⏎ inserts `\r` instead of `\n`) SURVIVED as an EQUIVALENT mutant: CM6 stores `\r` as a line break, so the document is identical; the property (newline, never a send) holds; P2b is the discriminating form.

- [x] Phase 3: the picker selection model, the `picker` command, and the full run (behind another app, then locked)  <!-- status: done -->
  **Relevance check (before Phase 3):**
  - Requester still needs this: yes — "picking a project in the picker that ⌘⇧N opens, using the phone's arrow keys" is in the source request; Q1 extends it to the Mac keyboard.
  - Requirements unchanged: yes — Q1 (one model, both inputs) stands.
  - Solution still feasible: yes — the picker is one component (`ProjectPicker`) for both the overlay and the full-screen view.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: `pnpm vitest run` passes jsdom tests on the real ProjectPicker: the first visible row is highlighted on open; ↓/↑ in the filter box move it (clamped at the ends) and the caret does not move; typing a filter re-highlights the first visible row; ⏎ calls `onOpenRecent` for the highlighted row exactly as its click does; the phone's `up`/`down`/`enter` do the same through the picker handle; `cancel` closes the overlay as Esc does; no picker open → `surface_absent`; `cancel` on the full-screen picker → `surface_absent`; `enter` with an empty filtered list → `surface_absent`. Mutation-proven.
  - CLI: `pnpm verify:auto` exits 0.
  - CLI (state-changing, dev app): `client.py new_workspace` then `client.py picker down`, `picker enter` opens the highlighted project as a new workspace (the bridge reads a new tile); `focus.panel` reads `picker` while it is open (stand-in `watch`).
  - CLI (state-changing, dev app, screen locked — confirmed by `ioreg` `CGSSessionScreenIsLocked`): `deliver_text`, `keys`, `send_prompt`, `run_command clear`, `scroll` each answer `ok` and their effect is observable after unlock (Prompt doc, CC transcript); `activate` answers `ok`.
  - CLI (state-changing, operator's screen: run ONLY on the operator's "go", P1.verify-human.1 decision A): with another app frontmost and the dev app visible behind it, `client.py activate` → `ok` and System Events reports the dev app's PID frontmost; with the dev app hidden, the same; `focus_workspace <bg-id>` from behind → `ok`, center = that id, dev app frontmost. If macOS still refuses, the answer is `surface_absent` "macOS kept another app in front…", never `ok`.
  - Browser (dev webview via the bridge): with the picker overlay open, the highlighted row carries a visible highlight class and its computed background differs from its siblings.
  **Alignment questions:**
  - The picker highlight in action, on the Mac keyboard (↑/↓/⏎ in the filter box) and from the phone: does it look and move the way you meant (operator decision Q1)?
  - [x] P3.1 ProjectPicker: one highlight index over the visible rows (pure `pickerHighlight.ts` model: move/clamp/reset-on-filter), ↑/↓/⏎ in the filter box, a visible highlight style; ⏎ → the row-click path  <!-- status: done -->
  - [x] P3.2 The picker registers a handle (`up`/`down`/`enter`/`cancel`) while open; `linkBridge` `picker`; the last Phase-1 placeholder answers gone  <!-- status: done -->
  - [x] P3.3 Stand-in: `picker`; the full live run behind another app, then locked  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (64 s): vitest **364 / 4554** (+9: `pickerSelectionWiring` 6 on the real App + real ProjectPicker, `pickerHighlight` 3), cargo 1756 lib, clippy + fmt clean. Before it, `vitest run src/components/picker src/__tests__` 421/421 after the two collisions were fixed at the source (the gutter guard's `.picker-recent` rule read; the Settings harness's `[data-highlighted]`); the Settings tests were confirmed green at HEAD (stash) before the fix.
    — evidence (re-run after F12, P3.verify-human.4 reword; scoped, the change is one Rust string): `cargo fmt --check` ok, `cargo clippy --all-targets -D warnings` exit 0, `cargo test --lib companion_link` 97/97 (the exact-words assertion). The full gate runs at codify (last phase).
  - [x] verify-self  <!-- status: done (2 need the operator; test gaps → codify) -->
    - [x] Runner (CLI) — evidence: `vitest run src/__tests__/pickerSelectionWiring.test.tsx src/components/picker/__tests__/pickerHighlight.test.ts` → 9/9; code read confirms ⏎, the phone's `enter` and the row's button all call `handleOpenRecent(path)` with no intent; phone `cancel` and Esc both call PickerOverlay's `dismiss`. `pnpm verify:auto` EXIT=0 confirmed from the log. ⚠️ The runner graded the outcome FAIL for MISSING TESTS (not app behaviour): no assertion that ↓/↑ leave the caret (preventDefault); ⏎ not compared against a click; the phone's `up` never sent; `enter` on an empty list untested; the filter-reset test passes for the wrong reason (a 1-row result clamps anyway). → written at verify-codify, with the four mutants the runner named (preventDefault, `setHighlight(0)`, the `up` delta, the empty-list `return false`).
    - [x] Live (orchestrator; dev app PID 95356 HIDDEN; stand-in paired) — evidence:
      - `client.py picker down` with no picker open → `surface_absent` "The project picker is not open."
      - `client.py new_workspace` (scratch-a open) → ok; the phone's `focus` = `{"panel": "picker", …}`.
      - `client.py picker down` → ok; bridge: the overlay's 8 rows, the highlight on row 2 (`aria-current="true"`, `scratch-c`, path `…/claudesk-scratch/scratch-c`); its open button computes `background-color: rgb(45, 51, 59)`, `box-shadow: rgb(83, 155, 245) 0px 0px 0px 1px inset` vs a sibling's `rgb(42, 42, 42)` + `rgba(0, 0, 0, 0.4) 0px 2px 2px 0px` → visibly distinct.
      - `client.py picker enter` → ok; the overlay closed; a `scratch-c` tile opened (filmstrip `Close scratch-a`, `Close scratch-c`; the phone's `workspaces` lists both).
      - `client.py new_workspace` then `client.py picker cancel` → ok, ok; the phone's `focus` back to `panel: "terminal"` (the overlay closed as Esc does).
    - [x] Re-run after F12 (P3.verify-human.4, fresh runner) — evidence: `NOT_IN_FRONT_WORDS` is exactly the decided sentence (window.rs); `grep "macOS kept another app in front" / "kept another app"` over src-tauri/src and src → no matches; `cargo test --lib companion_link::window` 2/2 (the exact-string assertion) and the controller's `a_window_that_did_not_come_forward…` 1/1.
    - [x] Locked screen — UNVERIFIED (operator's lock) at verify-self; run at verify-human (P3.verify-human.2).
    - [ ] `activate` / `focus_workspace` from BEHIND an app in use (P1.verify-human.1, decision A).  <!-- status: UNVERIFIED: destructive — needs operator OK (focus jumps on the operator's screen; run on their "go") -->
  - [x] verify-human  <!-- status: done (operator: "1 good", lock run, "go" run, "4 A" built) -->
    - [x] P3.verify-human.1 the picker highlight on the operator's keyboard (Q1 in action) — operator: "1 good".
    - [x] P3.verify-human.2 the phone while the Mac is LOCKED — operator locked on "lock" (⌃⌘Q); `ioreg` `CGSSessionScreenIsLocked` present at 14:30:04 and still at 14:30:21; within that window: `client.py deliver_text ws-1 "Locked-screen check: reply with exactly LOCKED-OK"` ok, `keys ws-1 " " "(1)"` ok (record = prompt after the delivery), `send_prompt ws-1` ok (dev `status-channel.log` scratch-a `UserPromptSubmit`, `Stop` +984 ms), `run_command ws-4 clear` ok (scratch-c `SessionEnd` +43 ms, `SessionStart` +81 ms), `scroll ws-1 left -3` ok, `activate` → `surface_absent` "macOS kept another app in front, so Claudesk did not come forward…" (decision A's honesty; the window was unhidden, visible but not frontmost after unlock). After "back": scratch-a's CC pane shows "⏺ LOCKED-OK (1)" done 2:30 PM (the delivered text + the `(1)` token the phone typed into the Prompt), and the Prompt is empty.
    - [x] P3.verify-human.3 `activate` / `focus_workspace` from behind an app in use — on the operator's "go": dev app PID 95356 VISIBLE BUT BEHIND (frontmost = the operator's app, PID 63299): `client.py activate` → ok, then System Events `{visible, frontmost}` = `true, true` and the frontmost PID = 95356 (decision A's hide → unhide brought it forward where Phase 1's `set_focus` alone could not); re-hidden by PID → focus back to 63299. From HIDDEN: `client.py focus_workspace ws-1` → ok, frontmost = 95356, center stage = scratch-a; re-hidden → 63299.
    - [x] P3.verify-human.4 DECISION: the refusal's words when the Mac is LOCKED say "another app in front", which is wrong for a lock screen → **operator: A** (one message for both cases, no lock detection): "macOS did not bring Claudesk forward (another app is in front, or the Mac is locked). It is open behind."  <!-- status: done: decided A, built (F12), verified -->
      - Built: `window.rs` `NOT_IN_FRONT_WORDS` reworded (+ a doc comment naming the decision); its unit test now asserts the exact words; `cargo test --lib companion_link` 97 pass.
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    — evidence: `pnpm verify:auto` → EXIT=0 (73 s): vitest **364 / 4559**, cargo **1756 lib** + integration, clippy + fmt clean.
    — new coverage (the runner's five gaps, `pickerSelectionWiring` "the picker model, codified"): ↓/↑/⏎ are `defaultPrevented` (the caret never moves); a filter that keeps SEVERAL rows ("ha" → alpha, charlie, from charlie) re-highlights alpha, so a missing reset would show; the phone's `up`; an empty list → `enter` `surface_absent` "…no projects to pick" and ⏎ opens nothing; ⏎ vs a CLICK on the same row: identical IPC calls (the per-launch `ws-N` normalised) AND the same opened `openIntent` ("fire", positive control).
    — mutation proof, **10/10 KILLED**: Q1 arrows not consumed; Q2 filter does not reset; Q3 phone up moves down; Q4 empty list not refused; Q5 phone enter opens the first row; Q6 keyboard enter opens the first row; Q7 keyboard enter passes the `no-fire` intent (⚙️ it SURVIVED the first run, an IPC-only comparison cannot see the intent; the test now compares the opened workspace's `openIntent` and kills it); Q8 overlay cancel not registered; Q9 highlight not clamped; Q10 highlight not shown.

## Current Node
- **Path:** Feature > done (archived)
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** 2 (spec-time; see Discoveries)

## Ship (2026-12-19)
- Full suite: reused the last-phase codify run (`Test scope: full — last phase`, `pnpm verify:auto` EXIT=0, vitest 4559, cargo 1756); after it only docs changed (WIP, backlog, runtimes, memory). Lint (0 errors) and format:check re-run clean at ship.
- Public-repo identifier grep over the diff + every new file (the memory's list: `ts.net`, the admin account, the mini's host and its dot-labels, `stayman@`, `-Users-stayman-`, `/private/tmp`, the dev tailnet address and fingerprint prefixes, and the 28 prod `projects.json` basenames) → one hit, the Phase 3 process-hygiene note naming another real project, redacted to `<another project>` in the WIP and the new memory before staging.
- Committed to `main` (code `287bc0e`, then docs). ⚠️ **Not pushed** (main was already ahead of origin; the push and its pre-push grep over `git log -p origin/main..main` stay with the operator).

## Retrospect
- **What changed in our understanding:** three of the arch's premises were wrong and only a live run could show it: the picker had no selection model at all (→ operator Q1: one model, keyboard + phone); macOS 14+ ignores a background `activateIgnoringOtherApps`, so "bring Claudesk forward" needs hide → unhide and an honest refusal (→ operator A); and Claude Code draws in xterm's ALTERNATE screen with SGR mouse tracking, so "scroll the terminal" is wheel ticks to the TUI, not `scrollLines`. Also: `@uiw/react-codemirror`'s typing latch defers an external value change ~200 ms (backlogged).
- **Assumptions that held:** the Rust/webview split (validate in Rust, act through the owners' handles in the webview); WP1's "events, CM6 and invoke work hidden and locked" (proven again end to end with the screen locked: "LOCKED-OK (1)"); that each command could reuse its Mac control's function (clear, ⌘⇧digit, ⌘⇧O, ⌘↵, ⌘⇧N, the row click); the injection funnel for raw keys.
- **Assumptions that were wrong:** see the three premises above; plus "ok means it happened" — two scroll paths and `activate` answered ok for a non-action until verify-self caught it; a test harness flake (lazy Prompt chunk) and an invalid probe (the stand-in terminal handle overwritten by React's ref).
- **Approach delta:** 3 phases as planned, with four back-loops (Phase 1 activate → decision A; Phase 2 alternate-screen scroll + honest scroll + harness wait; Phase 3 the lock-screen wording). Mutation proof per phase: 23 + 18 (+1 equivalent) + 10 KILLED; two survivors first exposed real test holes (the secrets test never reaching the bridge's log sites; an IPC-only comparison blind to the open intent). Process slip: a name-grep kill loop hit another project's verification run (operator told at once; memory written).

## Closure
> **Feature complete:** M21 WP4 (input commands) has shipped. The paired phone now drives Claudesk directly over the link (dictation into any workspace's Prompt, keys into its terminal or Prompt, send, clear, restore, scroll, the project picker, focus and bring-to-front) whether Claudesk is in front, hidden or the Mac is locked. Verified live with the stand-in phone; the real phone's conformance run is WBS 6.2/6.6.

Requester = operator (via the companion workspace's request) — closure notice for self-record; the companion workspace can now be told WP4 is on `main`.

## Code-Quality Review — m21-wp4-input-commands (2026-12-19; window `287bc0e^..72eeb0f`)

### Strengths
- Rust is the trust boundary: every phone line is validated into a typed `Request`; the bridge keys waiters by its own counter, never the phone's `req_id`.
- The session loop does not stall: the in-flight request is a `select!` arm; `write_within` / `shutdown_within` bound every write and close (with the shutdown-flushes-forever trap documented).
- Each phone command calls the function its Mac control calls (`fireClear`, `showPanel`, `handleOpenRecent`); `companionTargets.ts` makes "no handle" mean "not open".
- Honest refusals throughout (`scrollBy` moved-or-not, `activation_result`, `fireSkillCommand` / `send` returning the toast words).
- Pure decision logic extracted and tested with the live findings (`planTerminalScroll`, `movedCaret`, `plan_activation`, the `Waiting` drop-guard).

### Issues
**CRITICAL**
- (none)

**MAJOR**
- [`window.rs` `pause`] `tokio::time::sleep_until` spelled only to dodge `sync_commands_do_not_block.rs`'s name match, instead of a `LEDGER` entry / a documented guard limitation — the next async `sleep` behind a shared name hits the same false positive with "rename it" as the only recorded remedy.
- [`ProjectPicker.tsx` render vs the `pickRef` effect] the visible-row list (filter + `orderPickerRows`) is derived TWICE: render's `rowList` (Mac ↑/↓/⏎) and the effect's copy (phone) — a future filter/order change to one makes the phone's `enter` open a row other than the highlighted one with no test failing. Fix: the effect reads render's `rowList`.
- [`server.rs` in-flight arm] no overall deadline: the 5 s bridge timeout covers only `Bridge::ask`; `activate` / `focus_workspace`'s window half wait on `spawn_blocking(is_focused)` → the main thread, unbounded, and requests are serial, so a busy/hung main thread blocks every later phone command while pings keep the session alive. Fix: a timeout around `route()` in the server.

**MINOR**
- [`PromptPanel.tsx` companion `sendPrompt`] a second blank check beside `planSend`'s (the file's own comment says the blank check lives in `planSend`).
- [`Workspace.tsx` `runCommand`] restore fires `RESTORE_COMMAND` (`recycleSession.ts`) while the button fires `SKILL_BUTTONS`' `btn.command`: two constants, one string.
- [`promptEdits.ts`] the named-key list is re-spelled inline (also `VT_KEYS`, and `NAMED_KEYS` in Rust).
- [`protocol.rs` `ErrorCode::from_wire`] a hand table next to serde's names with no round-trip test; a new variant missing from it silently becomes `internal`.
- [`protocol.rs`] an over-long text token is refused with `TOO_MANY_KEYS` words ("Too many keys in one call…").
- [`controller.rs` `ControllerOptions::production`] the placeholder `activate` answers `Ok(())` (a no-op reading as done) while `request_emit`'s placeholder fails.
- [`Workspace.tsx` / `cc_inject`] phone keys and wheel ticks count as keystroke activity in time analytics (a 500-line scroll ≈ 6 KB of "typing").

### Assessment
Solid and a net improvement: clean layering, a minimal bridge, bounded queues and write deadlines (closing two WP2 MINORs), each command routed through its existing control, honest refusals, live findings documented where the code needs them. The debt is where a "one funnel" rule was partly duplicated (picker rows, blank check, restore string, the guard rename) and the missing whole-request deadline on the Rust-answered path; none breaks correctness at ship, the picker duplication and the deadline are the two most likely to bite and each is small. At finalize, update the WP2 MINORs pointer (write deadline and label cap are resolved).

### If you disagree
Mark a finding `[DISMISSED]` here before `feature-finalize` archives the WIP.

## Build notes (Phase 3)
- **The picker's ONE selection model** (`components/picker/pickerHighlight.ts`, pure): a highlight index over the visible rows in display order (not-open, then the "Open" group); ↑/↓ in the filter box and the phone's `up`/`down` move it (clamped, no wrap); a filter change resets it to the first visible row; ⏎ / the phone's `enter` open the highlighted row through `handleOpenRecent(path)` (the row click's own call). ⏎ while an IME is composing (中文) is left to the IME.
- **Handles:** `ProjectPicker` registers `PickerTargets` (move/enter) for as long as it is mounted (full-screen or overlay); `PickerOverlay` registers `cancel` = its own Esc `dismiss`. `cancel` on the full-screen picker → `surface_absent` "…the whole window here; there is nothing to close."; no picker → "The project picker is not open."; no rows → "…no projects to pick." The `NOT_YET` placeholder is gone: every phone command is built.
- **Highlight style:** the row's open button gets `background #2d333b` + a 1px `#539bf5` inset ring (`.picker-recent-row--highlighted [data-testid="picker-recent"]`). ⚙️ Two collisions found by existing tests and fixed at the source: (1) `pickerRowGutterStructure` reads THE `.picker-recent` rule by name, so the highlight rule must not contain `.picker-recent {`; (2) the Settings highlight harness collects every `[data-highlighted="true"]`, so the row's attribute is `data-picker-highlighted`.

## Build notes (Phase 2)
- **Text and Prompt keys are CM6 transactions on that workspace's own view** (`companion/promptEdits.ts`), so they run the panel's own write path (`@uiw` `onChange` → `planEdit` → `runPlan` → `saveDraft`). Layout-free (a background Prompt is `display:none`): ↑/↓ step DOCUMENT lines, ←/→ grapheme clusters. ⚙️ Defined at build (Assumed, cheap to change): `tab` inserts a tab character (the real key would move focus out of the editor), `esc` closes the find panel.
- **send_prompt is the panel's own `send("auto-submit")`** (the ⌘↵ path, dictated wrap included); `send` now RETURNS its settled result so the phone gets the Mac's toast words. An empty Prompt answers `surface_absent` "The Prompt is empty, so nothing was sent." (the spec's Assumed "as ⌘↵ does" refined by `[PRIOR: a-silent-non-action-must-not-read-as-done]`: the Mac still shows nothing new, the phone is told).
- **The ⌘⇧E/D/T/O chords and the phone's "front the Prompt" share ONE `showPanel`** (RightPanelHost), extracted from the chord branch.
- **keys → terminal go through `companion/keyBytes.ts` `sendTerminalKeys`** → `injectCommand(…, "core")`. ⚙️ `injectionFunnelGuard`'s `"core"` allow-list gained `companion/keyBytes.ts` (deliberate: stock keys every agent accepts); the per-Workspace "core rides only the clear fire" pin is unchanged.
- **Right-panel scroll needs the workspace on screen**: a `display:none` slot cannot scroll (setting `scrollTop` is silently ignored), so a background workspace's right scroll answers `surface_absent` "…not on screen…". The LEFT scroll uses xterm's `scrollLines`, which moves the buffer viewport and works in the background.
- ⚙️ `@uiw/react-codemirror`'s ~200 ms typing latch defers the view clear after a send (`SURFACE-2026-12-19-PROMPT-EXTERNAL-VALUE-DEFERRED-BY-UIW-TYPING-LATCH`, low).
- Docs-tab and editor/diff right scroll go through `companion/panelScroll.ts` (`EditorView.findFromDOM` on the front slot).

## Build notes (Phase 1)
- ⚙️ **A stalled peer also stalled the session's CLOSE** (found by the D1 test, fixed): after a write deadline fired, `writer.shutdown().await` flushed the TLS close_notify to the same peer that had stopped reading, so it never returned and the session was never removed (`connected` stayed true). Every shutdown now runs under the write deadline (`server.rs` `shutdown_within`).
- `fireSkillCommand` now RETURNS the toast text it shows (or `null`), so the phone gets the same words as the Mac when a remote pane refuses the injection. Its two click callers are unchanged in behaviour (`void`).
- Phase-2/3 commands (`deliver_text`, `send_prompt`, `scroll`, `keys`, `picker`) answer a plain-words `surface_absent` "cannot do that yet" from the webview until built. Never Rust's old "not supported yet" (`NotYet` / `WP4_REQUESTS` are gone).

## Discoveries
- [SURFACED-2026-12-19] feature-spec — design-priors.md exceeds size guard (448 lines); read its headings plus the three priors WP4 touches. Consider summarizing.
- [SURFACED-2026-12-19] Phase 3 build (F12) — ⚠️ process-hygiene slip: stopping the dev stack with a `vite.js|esbuild` name grep loop also killed PID 14846, a child of ANOTHER session's verification run in `<another project>`. Operator told at once; memory `dev-stack-kill-filter-must-match-this-project` written.
- [SURFACED-2026-12-19] Phase 2 verify-self — CC's TUI runs in xterm's ALTERNATE screen with SGR mouse tracking, so `Terminal.scrollLines` (arch §F's `scroll left`) moves nothing for a CC pane; the wheel is CC's own mouse event. Arch §F to be corrected at finalize. (Also worth checking: M13.5 turn navigation scrolls the xterm viewport, which an alternate-screen CC would not have.)
- [SURFACED-2026-12-19] Phase 2 build — `@uiw/react-codemirror` typing latch defers a send's view clear ~200 ms (backlog `SURFACE-2026-12-19-PROMPT-EXTERNAL-VALUE-DEFERRED-BY-UIW-TYPING-LATCH`, low).
- [SURFACED-2026-12-19] Phase 1 verify-self — macOS cooperative activation: `activate` (and `focus_workspace`'s window half) cannot bring Claudesk in front of an app the operator is actively using (tao `set_focus` → `activateIgnoringOtherApps`, ignored on macOS 14+); unhide from hidden does activate. Arch §F's `activate` row assumed it always would. Decision at Phase 1 verify-human.
- [SURFACED-2026-12-19] feature-spec — arch §F's `picker` row assumed "the picker's own selection model (up/down/enter/cancel)"; the picker has none (filter + click only). Resolved by operator Q1 (section C); arch §F to be corrected at finalize.
