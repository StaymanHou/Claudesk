---
workflow: feature
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
---

# Feature: Paydown 2026-12-24 WP7 — Companion link

**Workflow:** feature
**State:** Completed 2026-12-24
**Created:** 2026-12-24
**Source:** `workflow-system/product/backlog-paydown-wbs.md` §WP7

## Problem Statement
Twelve review findings from M21 WP4/WP5 remain on the companion link. The MAJOR: `window.rs` spells its
pause `sleep_until` only to slip past `sync_commands_do_not_block.rs`, which reads any call named `sleep`
as a thread sleep. Two are behaviour: opening the Phone sheet with the link off and no tailnet shows no
code even after the trusted Wi-Fi listener comes up, and a stuck `scutil` stalls all link maintenance.
The other nine are duplicated constants, wrong or missing words, a test lock in the wrong module and one
oversized component.

**Design decisions**
- **Guard:** exempt the fully written path `tokio::time::sleep` only. A bare `sleep(..)` still flags,
  because the scan does not resolve imports; the module doc says so.
- **Offline first open:** the SHEET retries its automatic open once when `listening` turns true. The
  command stays sync, and "no listener, no pairing window" stays true in Rust.
- **scutil:** the crate's `run_captured` with a 2 s limit (it already kills on timeout). Ticks are
  serialized, so an older reading can never land after a newer one.
- **Label cap:** kept in the UI as a named constant, pinned to Rust's by a test. Dropping it would leave
  over-long text in the field whenever Rust's cut equals the stored name.
- **`ErrorCode::from_wire`:** goes through a derived `Deserialize`, so there is one name table.

## Work Tree

- [x] Phase 1: Rust side
  **Observable outcomes:**
  - CLI: `cargo test --test sync_commands_do_not_block` passes with `window.rs` on plain `tokio::time::sleep`; fixtures show `tokio::time::sleep` not flagged, and `std::thread::sleep` and a bare `sleep` still flagged
  - CLI: a test runs the scutil reader's spawn path on a child that never exits → `None` within the limit, child gone
  - CLI: a test overlaps two ticks → the later reading is the one kept
  - CLI: a 9-character text token is refused `too_large` with words naming the 8-character limit; 65 keys keep the "too many keys" words
  - CLI: every `ErrorCode` variant survives serialize → `from_wire`; an unknown string is `None`; the production placeholder `activate` answers `internal`
  - HTTP (link protocol, state-changing, dev app + stand-in phone, dev `link.json` backed up): `activate` from `tooling/companion-client/` answers `ok` with the dev window in front; an over-long key token gets the new words
  **Alignment questions:**
  - none
  - [x] P1.1 Guard: path exemption, fixtures, module doc; `window.rs` uses `tokio::time::sleep`
  - [x] P1.2 `scutil_show` bounded; ticks serialized
  - [x] P1.3 `log::capture()` holds its own serialization; `LOG_CAPTURE_SERIAL` removed
  - [x] P1.4 Protocol: token-too-long words, `ErrorCode` derives `Deserialize`, round-trip test
  - [x] P1.5 Placeholder `activate` answers `internal`
  - [x] verify-auto — evidence: every `pnpm verify:auto` step as two lanes → 9/9 exit 0, 36 s; vitest 4618, cargo 1884 (+7); 8 mutants in throwaway clones, each killed, control run green
  - [x] verify-self — orchestrator-driven (the bridge does not reach subagents); boundary = the link protocol on the running dev app, stand-in phone pinned in a backed-up dev `link.json`
    - [x] activate — evidence: another app in front → `activate` → `ok: true`, front app = the dev app's pid; `ok` over the Wi-Fi listener too
    - [x] limits — evidence: 9-character token → `too_large` "One of the texts in that call is too long (8 characters at most)."; 65 keys → "Too many keys in one call (64 at most)."; 8 characters passes validation (`unknown_workspace`)
    - [x] scutil reader — evidence: on launch the app read the network and started the Wi-Fi listener
    - [x] guard, timeout, tick order, codes, placeholder — evidence: the named tests in the verify-auto run
  - [x] verify-human — zero admissible leaves (F11)
  - [x] verify-codify — tests written with the build, mutation-proven; the limits also run over a real TLS session (`every_limit_is_refused_…`)
    Test scope: full — suite not long (36 s; the verify-auto run, no code changed since)

- [x] Phase 2: Webview side
  **Relevance check (before Phase 2):** requester still needs it: yes · requirements unchanged: yes · feasible: yes · no better alternative: yes. **Verdict:** proceed
  **Observable outcomes:**
  - CLI: vitest on the live `PhoneSheet`: first `companion_pairing_open` rejects, then a state with `listening: true` arrives → exactly one more open, and the QR shows; a second failure is not retried
  - CLI: a parity test reads `protocol.rs` / `networks.rs` and fails if the TS key list or label cap differs from Rust's
  - CLI: `grep` finds one inline key list, one restore-command constant used by button and phone, no blank check in `sendPrompt`; the existing `phoneSheetNetworks` tests pass unchanged over the extracted `NetworksSection`
  - Browser (dev app, tauri bridge): the Phone sheet renders the Trusted networks section with its switch, name field and buttons, no console errors
  - HTTP (link protocol, state-changing, dev app + stand-in phone): `send_prompt` on an empty Prompt answers `surface_absent`-style plain words, never `ok`; named keys move the Prompt caret
  **Alignment questions:**
  - none
  - [x] P2.1 Sheet retries the automatic open once when a listener appears
  - [x] P2.2 `NetworksSection` component; label cap as a pinned constant
  - [x] P2.3 One named-key list, pinned to Rust's
  - [x] P2.4 One restore constant for the button and the phone
  - [x] P2.5 `sendPrompt` takes "empty" from `send`'s result
  - [x] verify-auto — evidence: two-lane gate 9/9 exit 0; vitest 4624 (+6), cargo 1884; 14 mutants, each killed (one survived at first: an unknown key in the Prompt; test added, now killed)
  - [x] verify-self — orchestrator-driven; boundary = the Phone sheet and the link protocol on the running dev app
    - [x] offline first open — evidence: link off, no phone, tailnet port held by another process, trusted Wi-Fi → sheet opened: refused at 21 ms ("Port … is already in use"), QR showing by itself at 135 ms, no click
    - [x] Trusted networks section — evidence: screenshot: switch, name field, Listening line, Forget, a second network's row; no window errors
    - [x] pairing through that sheet — evidence: stand-in paired over Wi-Fi, `ok: true`, sheet closed
    - [x] phone → Prompt — evidence: empty Prompt → `surface_absent` "The Prompt is empty, so nothing was sent."; "abc" + left left X enter tab backspace right Y → `aX⏎bYc`
    - [x] cleanup — evidence: dev store equal to its backup; the probe draft survived the first clear and was removed on the next launch
  - [x] verify-human — operator: "all good" (2026-12-24)
    - [x] P2.verify-human.1 the Phone sheet in the dev app; a code appears by itself once the trusted Wi-Fi listens
  - [x] verify-codify — tests written with the build (`phoneSheetLive`, `rustParity`, `linkBridgePromptLive`), mutation-proven
    Test scope: full — last phase (the verify-auto run; no code changed since)

## Current Node
- **Path:** Feature > closed
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Code-Quality Review — 2026-12-24 (`3ad5901..632ab38`)
0 CRITICAL, 1 MAJOR, 2 MINOR, all FIXED in the finalize commit:
- **MAJOR (fixed)** a `scutil` timeout became "no network", so one slow read dropped the phone's Wi-Fi session and ended "Trust until I leave". A failed read is now `NetworkUnread`: the last reading stands, and 3 failures in a row fail closed. Test over a real TLS session + 3 mutants killed.
- **MINOR (fixed)** `arch/companion-link.md`'s WP5 note named `wait_with_output` and lacked the limit and the tick order.
- **MINOR (fixed)** `captured.rs`'s caller list lacked `companion_link::net`.
Re-gate: 9/9 exit 0, vitest 4624, cargo 1885.

## Retrospect
- **What changed in our understanding:** bounding a call creates a new outcome, and "gave up" needs its own value; folding it into an existing "nothing there" gave the timeout the power to drop a session.
- **Assumptions that held:** the sheet could retry on its own; Rust's "no listener, no pairing window" rule stayed intact.
- **Assumptions that were wrong:** that `None` was a safe answer for a timed-out read.
- **Approach delta:** the offline first open was reproduced without touching Tailscale, by holding the tailnet port from another process.

**Closure:** Requester = operator; closure notice for self-record.
