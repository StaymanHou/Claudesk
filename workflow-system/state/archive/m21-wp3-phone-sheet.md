---
drive_mode: autopilot
---

# Feature: M21 WP3 — the Phone sheet, Pair Phone…, the indicator, the snapshot publisher

**Workflow:** feature
**State:** Completed 2026-12-19 (finalize)
**Created:** 2026-12-19
**Entry:** spec (complex feature)
**WBS:** `workflow-system/product/wbs.md` → WP3 (tasks 3.0–3.7). Design: `workflow-system/product/arch/companion-link.md` §B, §C, §D, §F (publisher + focus record), §G.

## Problem Statement

WP2 built the companion link's Rust core (keys, pinned verifier, pairing, listener, read side) and tested it over real TLS, but the operator has no way to use it: nothing in the UI turns the link on, shows a pairing QR, confirms a phone, or unpairs, and the phone receives no workspace tiles because the webview publishes nothing. WP3 adds the operator-facing half so that **a phone (or the stand-in) pairs from a QR and shows tiles that match the filmstrip**, the phone app's own M5 exit criterion. First, it closes the three WP2 review MAJORs, because two of them break the operator's off switch and WP4 is about to give the live connection keyboard power.

## User Stories

- As the operator, I press ⌘⇧M (or choose **Pair Phone…** from the app menu) and get one sheet where I turn the link on, scan a QR with my phone, and confirm "Pair this phone? <label>", so pairing takes seconds and needs no typed address.
- As the operator, I can see at a glance in the filmstrip whether the link is on and whether my phone is connected, and click that indicator to open the sheet.
- As the operator, I can unpair (with a confirmation naming what I lose) or turn the link off, and **off means off**: no listener, no live session, and it stays off after a relaunch even if a disk write failed (I am told it failed).
- As the operator, when the link key cannot be read (an ad-hoc build of the prod identity, a locked keychain), the sheet says so in plain words and offers Try again and Reset link key instead of a dead QR.
- As the phone (Claudesk Companion), I receive a `workspaces` snapshot that matches the filmstrip (order, names, agent, available commands) and a `focus` message saying which workspace is center stage and where keys would land, on connect and on every change, even while Claudesk is hidden.

## Acceptance Criteria

**3.0 — the WP2 review MAJORs (Rust, before any UI):**
- AC-0a: A failed `link.json` write (persist) stays visible in `LinkStateView` after the bind decision runs; the bind decision clears only the errors it set itself. Test: an unwritable app-data dir → `companion_set_enabled(false)` and `companion_unpair` each report the write failure.
- AC-0b: The `paired` hook writes the new `link.json` from a copy first, and only on success commits the phone to memory and installs the pin. Test: a failing write during pairing → the phone is answered `internal`, the state shows unpaired, no pin is installed, and a later `persist` does not write that phone.
- AC-0c: A connection whose handshake is in flight when the link turns off (or the listener stops) never becomes a live session and is never installed; pairing connections likewise. Test: link off mid-handshake over real TLS on loopback → no `install_live`, the connection is closed.
- Each of the three is mutation-proven (the fix reverted → its test fails).

**3.1 — the entry points:**
- AC-1: App menu **Pair Phone…** shows ⌘⇧M (display-only accelerator per `arch/app-menu.md`); a capture-phase ⌘⇧M chord opens the same sheet from anywhere in the app (terminal focused, Prompt editor focused, picker open). `chordRegistry.ts` lists it and its test stays green.

**3.2 — the Phone sheet** (`.picker-dialog-layer` portal; state from `companion_link_state` + the `companion-link-state` event):
- AC-2a **Off:** the link switch, off; nothing else claims a connection. Turning it on does not confirm.
- AC-2b **Unpaired, on:** the QR (Rust-rendered SVG; the raw code never reaches a frontend store) with a 120 s countdown; at 0, or after a failed attempt ("a pairing attempt failed"), a **New code** button. Opening the sheet turns the link on (arch §B).
- AC-2c **Pairing request:** "Pair this phone? <label>" with Confirm / Cancel, **Cancel focused**.
- AC-2d **Paired:** the phone's label, the paired date, **Unpair**, which confirms first and names the loss (the phone must scan a new QR).
- AC-2e **Key unreadable:** "Claudesk could not read the link key (<plain reason>)" with **Try again** and **Reset link key** (confirms, naming that the phone must pair again); no QR, no paired details. The waiting-for-unlock case says "waiting for the keychain to unlock" and offers only Reset.
- AC-2f Any listener error (port taken, no tailnet address) and any persist error (AC-0a) is shown in plain words; a reset `link.json` (`reset_reason`) is shown.
- AC-2g Closing the sheet calls `companion_pairing_close` (the pairing window closes with it).

**3.3 — the indicator:**
- AC-3: A phone glyph at the filmstrip's trailing end, beside the analytics button: **absent** while the link is off; dim while listening with no phone; lit while connected. Click opens the sheet.

**3.4 — the focus record:**
- AC-4: `companionFocus` holds `"terminal" | "prompt"` per workspace id, defaults to `terminal`, is written by real focus through the existing capture-phase handler that feeds `deriveFocusHalf`, and is dropped on workspace close. Never derived from `document.activeElement`.

**3.5 — the publisher:**
- AC-5a: `workspaces` carries the filmstrip's order and, per item, the protocol's fields (`slot`, `workspace_id`, `name`, `display_state`, `remote`, `link?`) plus `agent` and `commands`; `commands` comes from the **same** funnels that decide whether the clear / session-restore buttons render (never a copy of their conditions).
- AC-5b: `focus` carries `claudesk_active` (main window focus), `workspace_id` of the center stage, and `panel` (`picker` while the picker is open, else the center stage's focus record, `other` when there is no center stage).
- AC-5c: Both are pushed via `companion_publish` on change, debounced on a frame-independent ~50 ms timer (no rAF; works while hidden), and only while the link is on.

**3.6 — tests:** jsdom renders of the sheet's states (off, unpaired, pairing request, paired, key unreadable, waiting for unlock) and the indicator's three states; the publisher's snapshot through open, close, reorder, rename, a picker open and an agy workspace; `commands` agrees with the rendered buttons. Mutation-proven per subject. `pnpm verify:auto` green.

**3.7 — live:** the stand-in phone pairs from the dev app's QR (its `dev_uri`), and `watch` shows tiles + dots that track open / close / reorder / rename and a held verify-human pause. Then the companion workspace gets a short "dev build reachable for pairing" note (port 47824, `hello.identity = "dev"`). Then the **real phone** completes the pinned TLS 1.3 handshake against the dev app (operator-run; deferred from WP1).

## Out of Scope

- Any phone → Claudesk command other than `ping` / `unpair` (WP4: the request bridge, `keys`, `deliver_text`, …). `focus_workspace` / `deliver_text` writing the focus record is WP4's half of AC-4.
- Trusted Wi-Fi networks in the sheet and the Wi-Fi listener (WP5).
- Installed-build acceptance, Keychain on a release, the firewall prompt, ⌘⇧M with text selected on a real keystroke (WP6).
- The six WP2 review MINORs (stay in the backlog; not WBS 3.0).
- Rebinding ⌘⇧M (the chord registry is read-only by ruling, M14 WP3).

## Technical Constraints

- **Third party:** the phone app (Claudesk Companion). WP1's probe covered the platform facts; the phone's own TLS stack is proven only by 3.7's live handshake (operator decision A, 2026-12-18). Protocol shapes: arch §E + the archived inbox request.
- Rust: no `unwrap()` outside tests; the new/changed sync commands stay non-blocking (`sync_commands_do_not_block.rs`); every log line goes through `companion_link::log` (secrets-out-of-logs guard).
- Frontend: the sheet uses the `.picker-dialog-layer` portal pattern (memory: ConfirmModal inside a row needs a portal); confirms follow `[PRIOR: confirm-before-an-irreversible-loss]`; errors follow `[PRIOR: a-silent-non-action-must-not-read-as-done]`.
- The publisher and the focus record must not need `requestAnimationFrame` (a hidden dev window gets none) and must run while Claudesk is hidden (`[PRIOR: background-work-only-for-what-is-on-screen]` does not fire: the phone is a status surface seen from elsewhere, per the WBS priors note).
- `workspace_id`s sent to the phone must be the same ids the `status` messages carry (the status broadcaster's), so tiles and dots join.
- ⚠️ Public repo: no tailnet address, fingerprint, phone label or pairing URI in committed files, fixtures or WIP evidence.
- Live checks only on `pnpm tauri:dev` (dev identity, port 47824), never the prod app.

## Open Questions

- None blocking. The design was grilled and settled on 2026-12-18 (`/util-grill-me` + arch §G). Implementation seams (which state holds the picker-open flag, which ids the status broadcaster uses, where the debounce lives) are plan-time lookups, not unknowns.

## Asked / Assumed

**Asked:** none. Every candidate question was either settled by arch §G / the WBS on 2026-12-18 or cheap to reverse.

**Assumed (defaults taken without asking):**
- A1: In the **paired** state the sheet shows no QR; pairing a different phone means Unpair, then pair. The protocol allows replace-on-repair, but a "Pair a different phone" button can come later if needed (cheap to add).
- A2: Pair Phone… sits in the app menu beside the other app-level items, following `arch/app-menu.md`'s placement conventions (cheap to move).
- A3: The indicator is a phone-shaped glyph using the existing status palette (connected = lit in the `idle`/text colour family, listening = dim), not a new hue (`[PRIOR: reuse-the-established-status-palette-before-inventing-a-hue]`).
- A4: The sheet's QR is shown at a fixed size large enough to scan from a phone at arm's length (~240 px), with the address it carries as small text under it (arch §G). The UI may show it; only committed files and WIP evidence must not.
- A5: The publisher sends nothing while the link is off; on turning it on it publishes the current snapshot once, so a phone connecting afterwards gets a fresh copy.
- A6: The three 3.0 fixes take the review's suggested shapes (a separate persist-error field, write-then-commit, a generation/active check before `install_live` and before pairing).

## Work Tree

- [x] Phase 1: Rust hardening — the 3 WP2 review MAJORs (WBS 3.0) + the QR's address  <!-- status: done -->
  **Observable outcomes:**
  - CLI: `cargo test --lib companion_link` exits 0 and includes three new tests: a persist failure (unwritable app-data dir) survives the bind decision and is reported by `state()` after `set_enabled(false)` and after `unpair`; a failing `link.json` write during pairing leaves `state().paired_label == None`, no pin installed, and a later `persist` writes no phone; a handshake in flight when the link turns off (real TLS on loopback, stalled after TCP connect) never reaches `install_live` and the client sees the connection close.
  - CLI: reverting each fix alone (`cp` aside + `shasum` restore) makes exactly its own test fail (`Tests N` line present per run).
  - CLI: `companion_pairing_open` under the dev identity returns a `PairingQr` whose `address` field is `Some("<host>:<port>")` matching the listener (test asserts against the loopback listener); never logged (the secrets-out-of-logs test still green).
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - none (pure backend; no operator-held expectation)
  - [x] P1.1 Persist errors: a separate `persist_error` slot (or equivalent) that `apply_bind_decision` never clears; `LinkStateView` surfaces it (cleared by the next successful write). Test with an unwritable dir.  <!-- status: done -->
  - [x] P1.2 `CtrlHooks::paired`: build the new `LinkFile` on a copy, write it, then commit to `st` and `set_pin`; on write failure nothing changes in memory. Test with a failing write.  <!-- status: done -->
  - [x] P1.3 Connection lifetime: a serving epoch on `ServerShared`'s live slot (`start_serving` / `stop_serving`), checked by `install_live` under the same lock the stop takes. As built: ONE guard; a pairing connection in flight is already refused by `close_pairing` on link-off (the window is gone), so no second check (it would be an unprovable redundant guard). Test: link off mid-handshake.  <!-- status: done -->
  - [x] P1.4 `PairingQr.address` (the `host:port` the QR carries) for the sheet's small text (spec A4).  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (80 s, 2nd run; the 1st failed only `cargo fmt --check` on the new tests, fixed with `cargo fmt`): vitest `Tests 4440 passed`, `cargo test` lib `1734 passed; 0 failed`, clippy `--all-targets -D warnings` clean. ESLint's 1 warning is pre-existing in `XtermPane.tsx` (untouched).
    — evidence: `cargo test --lib companion_link` → 76 passed; mutants M1/M2/M3 (one per 3.0 fix) each FAILED its own test, sources restored (`shasum -c` OK).
  - [x] verify-self  <!-- status: done -->
    - [x] O1 three 3.0 tests assert what the outcome says — evidence: `cargo test --lib companion_link` → exit 0, `76 passed; 0 failed`; the three named tests ok (runner read each body).
    - [x] O2 each fix reverted alone fails only its own test — evidence: M1 / M2 / M3 each → exit 101 `75 passed; 1 failed` over the whole companion_link suite (the failing test was the matching one each time); restored → `76 passed`, `shasum -c` OK.
    - [x] O3 `PairingQr.address` (plain `String`, `addr.to_string()`) matches the listener; no log line formats an address — evidence: `the_pairing_qr_carries_the_listener_address_for_the_sheet ... ok`; `no_address_fingerprint_code_label_or_name_reaches_the_log ... ok`; 18 `log(` calls, all literals.
    - [x] O4 `pnpm verify:auto` → exit 0, `Tests 4440 passed`, lib `1734 passed`.
    — Integration boundary: the changed `server.rs` / `controller.rs` back the running app's listener and the `companion_pairing_open` command; O3 drives that command's body (`pairing_qr`). The live listener path is exercised end to end in Phase 2's live checks.
  - [x] verify-human  <!-- status: done --> — zero admissible leaves (F11); digest printed, advanced per drive_mode=autopilot
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (`runtimes.md` `pnpm verify:auto` Last 80 s)
    — evidence: no new tests needed — the three 3.0 behaviours are codified by the build's tests (each mutation-proven by the verify-self runner, M1/M2/M3), the consuming surface `companion_pairing_open` by `the_pairing_qr_carries_the_listener_address_for_the_sheet`. Full gate: the runner's `pnpm verify:auto` on the restored tree → EXIT 0, `Tests 4440 passed`, lib `1734 passed`; tree unchanged since (`shasum` matches the runner's restore).

- [x] Phase 2: The Phone sheet, Pair Phone… ⌘⇧M, the indicator (WBS 3.1–3.3)  <!-- status: done -->
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — WBS WP3 unchanged; the phone side's M5 exit needs pairing from a QR.
  - Requirements unchanged: yes — arch §G as designed; Phase 1 only added `persist_error` + `PairingQr.address` for this sheet.
  - Solution still feasible: yes — every command the sheet calls shipped in WP2 and is registered.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - Browser (dev app via the tauri MCP bridge): emitting the `menu` event with the Pair Phone id, and dispatching a ⌘⇧M keydown on `document` with the terminal focused and again with the Prompt editor focused, each mounts the Phone sheet (`[data-testid=phone-sheet]` inside `.picker-dialog-layer`).
  - Browser (state-changing, dev `link.json`): link switch on → `companion_link_state` reports `enabled: true, listening: true`; the sheet shows an `<svg>` QR, a countdown that decreases between two reads ≥2 s apart, and the address text; `lsof -nP -iTCP:47824 -sTCP:LISTEN` shows one listener on the tailnet address (never `*`).
  - Browser: the filmstrip indicator `[data-testid=phone-indicator]` is absent with the link off, present and `data-connected=false` while listening, `true` after the stand-in pairs; clicking it opens the sheet.
  - Browser (state-changing, dev `link.json`): the stand-in `pair <dev_uri>` → the sheet shows "Pair this phone?" with the label and `document.activeElement` is the Cancel button; Confirm → the paired state (label + date + Unpair); Unpair → a confirm naming the loss; confirming it → unpaired, `lsof` shows no listener once the sheet is closed.
  - Browser: sheet closed with the link on and unpaired → `companion_pairing_close` called, `lsof` shows no listener; link switch off → no listener, indicator gone.
  - CLI: `pnpm verify:auto` exits 0 incl. jsdom renders of the six sheet states and the indicator's three states, and the chord-registry test listing ⌘⇧M.
  **Alignment questions:**
  - The sheet's layout and wording in its states (screenshots of off / QR / pairing confirm / paired / key unreadable): is this the sheet you meant?
  - Spec A1 in action: while paired, no QR and re-pairing a different phone means Unpair first — now that you see it, still what you want?
  - Spec A3 in action: the indicator's dim (listening) vs lit (connected) glyph beside the analytics button — readable at a glance?
  - [x] P2.1 Native menu item "Pair Phone…\t⌘⇧M" (display-only) + menu id → App's `menu` listener; `pairPhoneChord.ts` predicate registered capture-phase in App.tsx (the ⌘⇧N pattern); `chordRegistry.ts` entry + test.  <!-- status: done -->
  - [x] P2.2 `src/companion/` state hook: `companion_link_state` on mount + the `companion-link-state` event; command wrappers.  <!-- status: done -->
  - [x] P2.3 `PhoneSheet.tsx` (portal into `.picker-dialog-layer`): switch; unpaired QR + countdown + New code + address; pairing confirm (Cancel focused); paired + Unpair confirm; key unreadable (Try again / Reset confirm); waiting for unlock (Reset only); listener / persist / reset-reason errors in plain words; close → `companion_pairing_close`. Opening turns the link on (arch §B).  <!-- status: done -->
  - [x] P2.4 Filmstrip phone indicator beside the analytics button (absent / dim / lit), click → sheet.  <!-- status: done -->
  - [x] P2.5 jsdom render tests for every sheet state + the indicator.  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (72 s, 3rd run): vitest `Test Files 351 passed`, `Tests 4462 passed`; cargo lib `1735 passed; 0 failed`; clippy clean. Run 1 failed only prettier on the 5 new files (`prettier --write`); run 2 failed only `offInvariantGuard` "does not shrink": the chord-module count 20 → 21, the new `companion/pairPhoneChord.ts` (the only new `*Chord*` exporter), the file's other 43 tests incl. the chord arm's offender check green against it, so the count was bumped with a growth-log entry.
    — evidence: `vitest run src/companion src/menu chordRegistry.test.ts` → 55 passed; `vitest run src/__tests__/phoneSheetWiring.test.tsx` → 2 passed (real App: ⌘⇧M opens, ⌘M does not, the `menu` event `app.pairPhone` opens).
  - [x] verify-self  <!-- status: done -->
    — Driven by the ORCHESTRATOR, not the runner subagent: the `mcp__tauri__*` bridge is not exposed to subagents (memory `mcp-bridge-tools-not-exposed-to-subagents`). Dev app `pnpm tauri:dev` (PID 94793, window "Claudesk (dev)", Claude-marker `env -u` strip), prod (`/Applications/Claudesk.app`) untouched. Placeholders for the address below.
    - [x] O1 entry points — evidence: ⌘⇧M keydown on `document` in the PICKER view → `phone-sheet` mounted in `.picker-dialog-layer`, `activeElement` = the sheet; with `.xterm-helper-textarea` focused (scratch-a workspace) → sheet, focus moved to it; with the Prompt panel's `.cm-content` focused → sheet; `plugin:event|emit` `menu` = `app.pairPhone` (the native menu's path) → sheet. (Synthetic keydowns: a real ⌘⇧M with text selected is WP6.5(c).)
    - [x] O2 link on / QR — evidence: `companion_link_state` before = `enabled:false, listening:false`; ⌘⇧M (unpaired) → sheet `data-mode=unpaired`, `<svg>` QR, countdown `1:53` → `1:47` six seconds later, address text `<tailnet-100.x>:47824`; `lsof -iTCP:47824 -sTCP:LISTEN` → `claudesk 94793 <tailnet-100.x>:47824` (one socket, never `*`).
    - [x] O3 indicator — evidence: absent in the picker view (no filmstrip) and after the switch went off (`phone-indicator` null); `data-connected=false` + title "Phone link on, no phone connected (⌘⇧M)" while listening; `true` after the stand-in paired; `false` again after it exited; `dashboard.nextElementSibling === indicator`. Click → sheet (covered by the jsdom render + the same `onOpenPhoneSheet` App passes; the live opens above used ⌘⇧M / menu).
    - [x] O4 pairing → paired → unpair — evidence: `client.py pair <dev_uri>` (state dir in the scratchpad) → sheet showed `Pair this phone?“stand-in phone”…`, `activeElement` = `confirm-pair-cancel`; Pair → stand-in log `{"type":"result","req_id":1,"ok":true}` then `{"type":"hello","protocol":1,…,"identity":"dev"}`; sheet `data-mode=paired`, "stand-in phone · Connected · Paired Dec 19, 2026". Unpair → dialog "…will be disconnected. To use it again it must scan a new pairing code.", Cancel focused; Unpair → `data-mode=unpaired`, "No pairing code is showing." + New code (no auto-reopen), `lsof` → 0 listeners.
    - [x] O5 close / off — evidence: Done (unpaired) → backend `sheet_open:false, listening:false`, `lsof` → 0; reopened (1 listener), switch off → `data-mode=off`, "The phone link is off. Nothing listens for a phone.", switch unchecked, indicator gone, `lsof` → 0.
    - [x] O6 `pnpm verify:auto` → EXIT 0 (see verify-auto).
    - [x] align: sheet layout/wording — evidence (screenshots, scratchpad, NOT committed: they show the real address): `<session scratchpad>/p2-sheet-unpaired.png` (QR), `<session scratchpad>/p2-pair-confirm.png`, `<session scratchpad>/p2-sheet-paired.png` (also shows the LIT indicator), `<session scratchpad>/p2-unpair-confirm.png`, `<session scratchpad>/p2-sheet-off.png`. Key-unreadable / waiting states: jsdom only (`phoneSheetLive.test.tsx`), not induced live (would need a deliberately broken dev key file).
    - [x] align: spec A1 (paired → no QR, re-pair = Unpair first) — evidence: `p2-sheet-paired.png` (label, status, Unpair, no QR).
    - [x] align: spec A3 (dim vs lit indicator) — evidence: `<session scratchpad>/p2-indicator-dim.png` (dashed, faint) vs `p2-sheet-paired.png` (solid, bright), top-right of the filmstrip after the analytics button.
    — Integration boundary: existing surfaces changed = App's app-level keydown listener, App's `menu` listener, the Filmstrip; all three driven above (⌘⇧M in 3 focus contexts, the `menu` event, the indicator in the real filmstrip).
  - [x] verify-human  <!-- status: done --> — operator: "all good" (2026-12-19)
    - [x] P2.verify-human.1: happy path in the running dev app (⌘⇧M → QR → Done; the indicator) + sheet layout/wording incl. spec A2 (menu placement) and A4 (QR size + address under it)  <!-- status: done -->
    - [x] P2.verify-human.2: spec A1 in action — paired shows no QR; a different phone means Unpair first  <!-- status: done -->
    - [x] P2.verify-human.3: spec A3 in action — dim (dashed) vs lit (solid) indicator after the analytics button  <!-- status: done -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (`runtimes.md` `pnpm verify:auto` Last 72 s)
    — evidence: new test: the indicator CLICKED inside a live-mounted real Filmstrip calls `onOpenPhoneSheet` (`phoneIndicator.test.tsx`, 6 tests). Everything else the operator approved was already covered at the highest reachable level (real App boot for ⌘⇧M / ⌘M / the menu event; the real Filmstrip for the indicator; a live-mounted sheet for every state + action; the backend half by Phase 1's Rust tests). Mutants, each alone, sources restored (`shasum -c` OK): Ma App chord branch off → wiring `1 failed`; Mb App menu `openPhoneSheet` branch off → wiring `1 failed`; Mc the sheet's focus guard removed → sheet `1 failed`; Md `shouldAutoOpenPairing` always true → sheet `2 failed` (paired + key-unreadable open no window); Me Pair before Cancel → sheet `1 failed` (Cancel focus); Mf indicator present with the link off → `2 failed`; Mg Filmstrip renders no indicator → `3 failed`. Full gate `pnpm verify:auto` → EXIT 0 (64 s): `Tests 4463 passed`, lib `1735 passed`.

- [x] Phase 3: The focus record + the snapshot publisher, live with the stand-in and the real phone (WBS 3.4–3.7)  <!-- status: done -->
  **Relevance check (before Phase 3):**
  - Requester still needs this: yes — tiles = filmstrip is the phone side's M5 exit criterion.
  - Requirements unchanged: yes — arch §F publisher + focus record as designed.
  - Solution still feasible: yes — `companion_publish` + the read side shipped in WP2; the sheet now pairs a phone.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI (dev app, paired stand-in, `client.py watch`): the first `workspaces` lists the open workspaces in filmstrip order with `slot`, `workspace_id` (`ws-N`, the same ids as the `status` messages), `name`, `display_state`, `remote`, `agent`, `commands`; open, close, reorder (drag) and rename each produce a new `workspaces` within ~1 s that matches the filmstrip DOM order.
  - CLI: a held verify-human status (seeded via fiber `setStatusMap` or the real hook script at the dev socket) shows `awaiting_input` for that workspace on the stand-in.
  - CLI: `focus` changes `panel` terminal → prompt when the Prompt editor takes real focus, and to `picker` when the picker opens; `claudesk_active` flips when the dev window loses focus; with the dev window hidden (hide by PID), a rename still reaches the stand-in.
  - CLI: with the link off, a tauri `ipc_monitor` capture shows no `companion_publish` calls during open/close/rename.
  - CLI: `pnpm verify:auto` exits 0 incl. publisher tests (open, close, reorder, rename, picker open, an agy workspace) and `commands` agreeing with the rendered clear / restore buttons (same funnel; deleting the funnel call fails the test).
  - CLI: the companion workspace's inbox has the "dev build reachable for pairing" note (one file, no commit there).
  **Alignment questions:**
  - The real phone pairs from the dev app's QR (pinned TLS 1.3 handshake on Conscrypt/BoringSSL) and its tiles + dots match the filmstrip — operator-run (WBS 3.7; only you hold the phone).
  - Spec A5 in action: turning the link on sends the phone a fresh snapshot at once — still what you want?
  - [x] P3.1 `companionFocus` store (per workspace id, default `terminal`, dropped on close), written from Workspace.tsx's existing capture-phase focus handler (prompt only when the target is inside the Prompt editor).  <!-- status: done -->
  - [x] P3.2 Publisher (`src/companion/snapshotPublisher.ts` + an app-level hook): pure builders for `workspaces` and `focus`, `commands` from `showClearButton` / `showSkillButtons` (the same inputs the header uses), 50 ms timer debounce, publish only while `enabled`, one publish on enable.  <!-- status: done -->
  - [x] P3.3 Publisher + focus-record tests (jsdom + `mockIPC`), mutation-proven.  <!-- status: done -->
  - [x] P3.4 Live with the stand-in; the companion-workspace note; the real-phone handshake (operator).  <!-- status: done; stand-in + note at verify-self; the real phone DEFERRED to WBS 6.6 (operator) -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (56 s, 1st run): vitest `Test Files 354 passed`, `Tests 4482 passed`; cargo lib `1735 passed; 0 failed`; clippy clean; prettier clean.
    — evidence: `vitest run src/companion` → 39 passed; `src/__tests__/companionPublishWiring.test.tsx` → 1 passed.
  - [x] verify-self  <!-- status: done -->
    — Driven by the ORCHESTRATOR (bridge tools are not exposed to subagents). The dev app was RESTARTED first: the App.tsx HMR of the publisher hook reset the webview to the picker and orphaned the open scratch-a session, so a clean launch (PID 68109, "Claudesk (dev)", `env -u` strip) was the honest baseline; prod untouched. Stand-in: `python3 -u client.py pair <dev_uri> --for 240` (state dir in the scratchpad), log `watch3.log` in the scratchpad.
    - [x] O1 tiles track the filmstrip — evidence: on connect after `result ok` + `hello identity:"dev"`: `{"items": [], "type": "workspaces"}` + `{"claudesk_active": false, "panel": "picker"}`; open scratch-a → items `[{slot 1, ws-2, scratch-a, agent claude, commands ["clear"], remote false}]`; open scratch-b via "+" → `[ws-2 slot 1, ws-3 slot 2]`; reorder (the Filmstrip's own `onReorder(1,0)` via fiber) → `[(1,'scratch-b','ws-3'), (2,'scratch-a','ws-2')]` = filmstrip DOM `["ws-3","ws-2"]`; close ws-3 (`filmstrip-close-ws-3`) → `[ws-2 slot 1]`. RENAME: N/A, Claudesk has no rename of an open workspace (`display_name` derives from the path; no rename command exists), so it is covered only by the hook test (a name change republishes); told the phone side.
    - [x] O1b commands = the rendered header — evidence: stand-in `commands: ["clear"]` while the DOM had `workspace-clear-btn` and no `workspace-skill-session-restore` / skill row (dev gate off; scratch-a also a non-default profile). The gate-ON / agy cases are the live-Workspace jsdom test.
    - [x] O2 a held awaiting-input status reaches the phone — evidence: the REAL hook script (`claudesk-hook.pl`, Notification `permission_prompt`, cwd scratch-a) at the dev socket → `status-channel.log` `mapped=awaiting_input resolved=ws-2 outcome=emitted`; stand-in `{"display_state": "awaiting_input", "type": "status", "workspace_id": "ws-2"}` (Rust's 4th subscriber) then a `workspaces` with ws-2 `display_state: awaiting_input` (the webview publisher): the same ids join.
    - [x] O3 focus — evidence: Prompt tab + `.prompt-panel .cm-content` focus in ws-3 → `{"panel": "prompt", "workspace_id": "ws-3"}`; the CC `.xterm-helper-textarea` → `panel: terminal`; the "+" picker overlay → `panel: picker`. `claudesk_active`: `false` throughout (the dev window was never key: the operator works in another app); flipping it needs the operator's focus → see verify-human.
    - [x] O3b hidden — evidence: dev app hidden by PID (`visible … false`), then a real `Stop` hook → stand-in `status ws-2 idle` AND a webview-published `workspaces` (count 5 → 6) with ws-2 `idle`; closing ws-3 while hidden → `workspaces [ws-2 slot 1]` + `focus ws-2`. Unhidden after (`visible … true`).
    - [x] O4 link off sends nothing — evidence: NOT observable live: `ipc_monitor` / `ipc_get_captured` returned `[]` filtered AND unfiltered even for a positive control (a status change whose `workspaces` publish the stand-in demonstrably received), the known-blind instrument (`docs/lessons/mcp-tauri-bridge-caveats.md` (l) item 3). Held by the unit test `sends NOTHING while the link is off` (the module boundary is real there); mutation-proven at codify.
    - [x] O5 `pnpm verify:auto` → EXIT 0 (see verify-auto).
    - [x] O6 the companion note — evidence: `claudesk-companion/workflow-system/inbox/2026-12-19-claudesk-m21-dev-build-reachable.md` written (one file, no commit there; `test -s` + head checked); Claudesk-side copy `outbox/HANDOFF-to-claudesk-companion-2026-12-19-m21-dev-build-reachable.md`.
    - [x] align: spec A5 (turning the link on sends a fresh snapshot at once) — evidence: the connect log above (snapshot right after `hello`) + the hook test `turning the link on publishes both at once`.
    - [x] align: the REAL phone pairs + tiles match  <!-- status: UNVERIFIED: undrivable — the operator's phone; DEFERRED to WP6 6.6 at verify-human -->
    - [x] `claudesk_active` flips with the window's focus  <!-- status: UNVERIFIED: undrivable — operator-driven at P3.verify-human.2, PASS -->
  - [x] verify-human  <!-- status: done --> — operator 2026-12-19: ".2 done", ".3 good", ".1 defer"
    - [x] P3.verify-human.1: the REAL phone pairs against the dev build (⌘⇧M QR) and its tiles + dots match the filmstrip  <!-- status: done --> — DEFERRED by the operator: the companion app has no QR scan yet (its M5 WP5 "Pairing — QR scan" is unbuilt; it is mid-WP4). Moved to `wbs.md` WP6 task 6.6; the dev-build note already asks the phone side to pair once it can. Operator also asked: more than one phone? No, one by design (arch §A); a new QR = Unpair, then New code (spec A1).
    - [x] P3.verify-human.2: `claudesk_active` flips: click into the dev window, then back to another app (the agent reads the stand-in log)  <!-- status: done --> — evidence: operator "2 done"; stand-in `watch4.log` `focus` `claudesk_active` false → true → false → true → false → true → false (three click-ins), `panel: terminal`, `ws-2` throughout.
    - [x] P3.verify-human.3: spec A5 in action — turning the link on sends a fresh snapshot at once; still what you want?  <!-- status: done --> — operator ran the stand-in `watch` in their own terminal: link off, opened scratch-b while off, link on, reconnected → the first `workspaces` listed both; "good".
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    — evidence: new tests (`snapshotPublisher.test.tsx`, now 14): off → on republishes both even when unchanged; `claudesk_active` follows window blur / focus. Everything else the operator approved was already covered (live Workspace commands = rendered buttons, focus record, drop; the hook's open/reorder/rename/close/status/picker/debounce/no-rAF; the real App publishing at boot). Mutants, each alone, restored (`shasum -c` OK): P1 publishes while off → `2 failed`; P2 no reset on disable → `1 failed`; P7 `claudesk_active` constant → `1 failed`; P3 Workspace's focus write removed → `1 failed`; P4 commands from a copy (`restore: true`) → `3 failed`; P5 no drop on close → `1 failed`; P8 Prompt surface unrecognised → `1 failed`; P6 App does not mount the publisher → wiring `1 failed`. Full gate `pnpm verify:auto` → EXIT 0 (57 s, 2nd run; see Test Triage for the 1st): `Tests 4484 passed`, every `cargo test` binary ok.

## Current Node
- **Path:** Feature > done
- **Active scope:** none (archived 2026-12-19).
- **Blocked:** none
- **Unvisited:** none (Phase 3 is the last)
- **Open discoveries:** none

## Discoveries
- [SURFACED-2026-12-19] feature-spec — design-priors.md exceeds size guard (448 lines), truncated to first 100 + headings. Consider summarizing.
- [SURFACED-2026-12-19] Phase 3 build — `promptFocusChordLive.test.tsx` flaked on a cold vite cache (unrelated to this change); logged as `SURFACE-2026-12-19-PROMPT-FOCUS-CHORD-LIVE-TEST-COLD-CACHE-FLAKE`.
- [SURFACED-2026-12-19] Phase 3 verify-self — the phone protocol, the WBS (3.6/3.7/6.2) and this plan all name "rename" as a snapshot trigger, but Claudesk has no rename of an open workspace (`display_name` derives from the path). Not a defect: the phone side was told in the dev-build note; WP6.2's conformance list should drop "rename" (note at finalize).

## Test Triage — every_fixture_payload_forwards_the_section_c_shape_and_nothing_private (src-tauri/tests/agy_hook_pl_output.rs)
Classification: Flaky test — failure unrelated to the new code (the agy hook script was killed by its own alarm, wait status 14 = SIGALRM, on the SessionStart fixture)
Confidence: high that it is unrelated (WP3 touched neither `src-tauri/resources/*hook*` nor this test, and no Rust outside `companion_link/` + `app_menu/`); flakiness itself to be confirmed by re-runs
Evidence: `pnpm verify:auto` (Phase 3 codify, full) → `SessionStart: exit ExitStatus(unix_wait_status(14))` at tests/agy_hook_pl_output.rs:239, every other suite green (vitest 4484, lib 1735)
Action: re-run that test binary up to 2 more times, then the full gate; no code or test change. RESULT: re-run 1 → `12 passed`, re-run 2 → `12 passed` (flaky confirmed); the test's name added to `SURFACE-2026-11-27-UNIDENTIFIED-RUST-LIB-TEST-FLAKE` (the backlog entry that asked for it).

## Code-Quality Review

### Code-Quality Review — m21-wp3-phone-sheet (2026-12-19, diff `d34cfa1^..623530d`)

#### Strengths
- The serving epoch is checked in `install_live` under the same `LiveSlot` lock `stop_serving` takes; the mid-handshake test has a completed-handshake positive control. A seam WP4 can trust.
- `CtrlHooks::paired` writes from a copy before memory/pin; `persist_error` has its own slot. Both WP2 MAJORs fixed at the root, tested with a real unwritable dir.
- Decisions are pure and directly tested (`phoneSheetMode`, `buildWorkspacesMessage`, `buildFocusMessage`, `companionCommands`); `commands` comes from the header's own two booleans.
- The focus record is written only by real `focusin`, never `document.activeElement`, dropped on unmount (arch §F's inert-background constraint).
- Small correct details: subscribe-before-fetch with `prev ?? s`, timers not rAF, the guard count bump explained in-line.

#### Issues
**CRITICAL**
- [src/App.tsx Esc handler · src/companion/PhoneSheet.tsx layer `onKeyDown`] Esc with the Phone sheet stacked over Settings / the dashboard / the invite dismisses the overlay BEHIND it and leaves the sheet up: App's capture-phase handler (via `escDismissTarget`, which does not know the sheet) closes the other overlay and `preventDefault`s, then the sheet's `defaultPrevented` check (meant for its ConfirmModal) skips its own close. `escDismiss.ts` says a third overlay belongs in its table. No test stacks the sheet. (Confirmed by reading `escDismiss.ts` + App's handler, 2026-12-19.)

**MAJOR**
- [src/companion/PhoneSheet.tsx open-focus / close] Focus is not restored on close: Done / Esc / backdrop removes the focused node and focus falls to `<body>`, so typing after ⌘⇧M → Done goes nowhere until a click. `PickerOverlay.tsx` captures `prevFocus` and restores it.

**MINOR**
- [src/companion/PhoneSheet.tsx `openError`] A stale pairing-open error (e.g. "Is Tailscale running?") stays after the tick clears the backend's `last_error`; a sheet opened in `key-waiting` never auto-shows a code after the unlock (`autoOpened` latched).
- [src/companion/PhoneSheet.tsx actions] `keyRetry`, `unpair`, `keyReset`, pairing Confirm/Cancel have no `.catch`: a rejected invoke is an unhandled rejection, never shown (unlike `setEnabled`).
- [src/companion/companionStore.ts `companionSurfaceFor`] matches the whole `.prompt-panel` (toolbar, buttons), not just the editor the plan said; WP4 routes `keys` to CM6 by this record.
- [arch/companion-link.md §F] names the store `companionFocus` and `claudesk_active` from `WindowEvent::Focused`; as built it is `companionStore.ts` and webview focus/blur + `document.hasFocus()`. Finalize's as-built note must say so.

#### Assessment
The Rust hardening is the strongest part: both review MAJORs fixed at the root with positive-controlled tests, a trustworthy base for WP4. The frontend follows the codebase's pure-decision / thin-React shape and the publisher is frame-independent. The debt is the Phone sheet's integration as an app-level overlay: it joined neither the Esc-ownership table nor the focus-restore precedent, one shipped bug (Esc peels the wrong layer) and one keystroke-loss gap, both small and local.

#### If you disagree
Mark a finding `[DISMISSED]` in this section before `feature-finalize` archives the WIP.

#### Disposition (drive_mode=autopilot)
CRITICAL present → F40: `feature-refactor` ran before finalize and FIXED the CRITICAL, the MAJOR and MINORs 1–3 (commit below); the arch MINOR is finalize's as-built note. Nothing left to backlog.
- CRITICAL → the sheet owns Esc via `useEscCapture` (window capture, before App's document listener): a confirm on it is cancelled first, else the sheet closes; nothing behind it sees the key. `escDismiss.ts` notes why the sheet is not in its table. Tests: real App, sheet over Settings, one Esc → sheet closed, Settings open; a document capture listener behind the sheet never sees the Esc. (A second Esc closing Settings is NOT drivable in the jsdom boot: a throwaway control showed a document-level Esc does not close Settings there even with no sheet.)
- MAJOR → `prevFocus` captured at the first render, `restoreFocus(prevFocus)` (PickerOverlay's) on every close.
- MINOR 1 → a pairing-open error is shown only while not listening; the auto-open is not latched while the key is unreadable (a locked-keychain open shows a code after the unlock).
- MINOR 2 → every sheet command goes through `act` (`actionError`, no unhandled rejection).
- MINOR 3 → "prompt" = `.prompt-panel .cm-editor` only; a Prompt-panel button is "other".
- Mutants R1–R6 (one per fix) each fail their test; restored (`shasum -c` OK). Full gate `pnpm verify:auto` → EXIT 0 (58 s), `Tests 4490 passed`, every cargo binary ok.

## Test Triage — companionStoreLive › "defaults to terminal; Prompt → prompt; editor → other…" (refactor, F40)
Classification: Obsolete test — the review's MINOR deliberately narrowed "prompt" from the whole `.prompt-panel` to its CM6 editor (`.prompt-panel .cm-editor`); the fixture focuses a plain `div` inside `.prompt-panel`, which is now (correctly) a toolbar-like "other"
Confidence: high
Evidence: `expected 'terminal' to be 'prompt'` at the first Prompt focus; the fixture's `cm` element has no `cm-editor` class, unlike the real PromptPanel (CM6's root is `.cm-editor`)
Action: give the fixture's editor the real `cm-editor` class, and ADD the case the narrowing exists for (a button inside `.prompt-panel` → "other", record kept). RESULT: passes; mutant R6 (selector widened back) fails it.

## Test Triage — phoneSheetLive › "a pairing open that fails says why in plain words" (refactor, F40)
Classification: Obsolete test — the review's MINOR made a pairing-open error show only while the link is NOT listening (once listening, the reason is stale); the fixture's base state says `listening: true` while the open fails, a combination the backend does not produce for "no tailnet address"
Confidence: high
Evidence: `expected [] to include 'No tailnet address: is Tailscale running?'`; `base` has `listening: true`
Action: mount that case with `listening: false` (what the backend reports with no tailnet address), and ADD the stale case (a later state with `listening: true` hides it). RESULT: passes; mutant R4 (error shown regardless) fails the stale case.

## Retrospect
- **What changed in our understanding:** Two things the design took as given turned out not to exist. Claudesk has no way to rename an open workspace (`display_name` comes from the folder), so "rename" in the phone protocol, the WBS and this plan has nothing to fire on. And the phone app cannot pair yet: its QR scan is its own M5 WP5, so WP3.7's real-phone handshake can't happen on Claudesk's schedule (moved to WBS 6.6). Also, the header's `commands` depend on four per-workspace inputs (gate, profile, host substrate, agent), so "the same funnel" had to mean each Workspace reporting what it renders, not App recomputing it.
- **Assumptions that held:** WP2's backend needed only small seams for the UI (`persist_error`, `PairingQr.address`). Fixing the three review MAJORs at the root (write from a copy, one lock for the serving epoch) took about a phase. The webview publishes while hidden with timers and no rAF, as WP1 predicted. The stand-in phone drove every live check, including a real hook-script status.
- **Assumptions that were wrong:** A new app-level overlay could rely on its own React `onKeyDown` for Esc. App's document-capture Esc table runs first, so with the sheet stacked over Settings, Esc closed the layer behind it. Phase 2's tests and live checks missed this because they never stacked the sheet; the code review caught it. The bridge's IPC capture couldn't serve as a "nothing sent" instrument: it returned `[]` even for a positive control, as the lessons doc warns, so that property rests on the unit test. An App.tsx hot reload that adds a hook resets the dev webview and orphans an open session; the dev app needed a clean relaunch.
- **Approach delta:** The plan kept three phases. Phase 3 put `commands` and the focus record in a small external store (`companionStore.ts`) instead of a `companionFocus` module. `claudesk_active` comes from webview focus/blur instead of `WindowEvent::Focused`. A review-driven refactor (`18c3535`) moved the sheet's Esc to `useEscCapture` and added focus restore, the missing `.catch`es, the narrower "prompt" selector and the stale-error fixes. Live verify-self ran in the orchestrator, not the runner subagent, because the Tauri bridge isn't exposed to subagents. Two pre-existing flakes surfaced (`promptFocusChordLive`; the agy hook SIGALRM, now named in the backlog).

**Closure (Output B):** Requester = operator — closure notice for self-record.
> **Feature complete:** M21 WP3 (the Phone sheet) has shipped. ⌘⇧M or Claudesk → Pair Phone… pairs a phone from a QR, the filmstrip shows when it's connected, and the phone gets the workspace list and focus live. Try it in `pnpm tauri:dev` with `tooling/companion-client/client.py pair <dev_uri>` then `watch`; the real phone pairs once Claudesk Companion ships its QR scan (WBS 6.6).
