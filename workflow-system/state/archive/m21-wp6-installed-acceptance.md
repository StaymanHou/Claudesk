---
drive_mode: autopilot
---

# Feature: M21 WP6 — installed-build acceptance with the real phone

**Workflow:** feature
**State:** closed 2026-12-23 — Phases 2 and 3 WAIVED by the operator (dogfooding instead), not passed
**Created:** 2026-12-23

## Problem Statement
M21's companion link (WP1–WP5) is proven only on dev builds. The Keychain, the application firewall, Local Network permission and the GUI launch all differ on the Developer-ID-signed, notarized `.app`. WP6 checks the roadmap's exit criteria (`wbs.md` 6.1–6.6) on installed v0.12.0 with the operator's real phone. No product code is planned; a defect found here opens a back-loop or a task. No third-party unknown: WP1's probes cover the platform.

⚠️ The installed app hosts the operator's live sessions, this one included. The agent only OBSERVES it (sockets, logs, Keychain item existence, `link.json` shape) and connects to it as a network client; it never drives, restarts or kills it. No MCP bridge exists in a release build, so every UI action on it is the operator's.
⚠️ Public repo: no address, host, fingerprint, label or code in this file.

## Work Tree

- [x] Phase 1: Link-off baseline and the security probe kit
  **Observable outcomes:**
  - CLI: with the link never enabled on installed v0.12.0, no listener on 47823 or any other TCP port of the app's PID; no `link.json`; no Keychain item `com.claudesk.app.companion-link` (6.3)
  - CLI: the installed app is v0.12.0, Developer-ID signed, hardened runtime, notarized (`codesign`, `spctl`)
  - CLI: the probe kit reports REFUSED against a local `openssl s_server` that requires a client certificate and ACCEPTED against one that does not (positive control, so a later REFUSED means something)
  **Alignment questions:** none
  - [x] P1.1 Record the link-off baseline
  - [x] P1.2 Write the probe kit in the session scratchpad (no certificate, wrong certificate, listener list, log secret scan) and prove it with both controls
  - [x] verify-auto
  - [x] verify-self
  - [x] verify-human
  - [x] verify-codify

- [ ] Phase 2: Pair the real phone; security and conformance on the installed build  <!-- status: WAIVED by the operator 2026-12-23 -->
  **Observable outcomes:**
  - CLI (state-changing: the operator turns the link on and pairs): the Keychain item exists; `link.json` has a phone pin and no private key; listeners are on specific addresses only, never `*` (6.1, 6.6)
  - CLI: no certificate and a wrong certificate are both REFUSED on the tailnet address and on the trusted Wi-Fi address, while the phone's own link stays up as the positive control (6.3)
  - CLI: before Trust is switched on there is no listener on the Wi-Fi address; it appears after and goes again on untrust (6.3)
  - CLI: an expired and a used pairing code are refused (the agent decodes the QR from a screenshot, waits for expiry, then tries it with the stand-in client) (6.3)
  - CLI: `status-channel.log*` holds no address, fingerprint, phone label, code or sent text (6.3)
  **Alignment questions (operator-held: only they have the phone and the real keyboard):**
  - Pairing from ⌘⇧M in Keyboard & mouse mode completes, with no Keychain or Local Network prompt (6.1, 6.5b, 6.6)
  - ⌘⇧M with text selected in the terminal, then in the Prompt editor, opens the Phone sheet, not a Terminal man page (6.5c)
  - Conformance with Claudesk behind another app, then with the Mac locked (6.2)
  - With the link unused, the Bluetooth hotkeys ⌘⇧1–9, ⌘⇧O, ⌘↵, ⌘⇧N work as before (6.4)
  - On the phone's hotspot, "Trust until I leave" works (6.5b)
  - [ ] P2.1 Operator pairs; agent runs the security probes  <!-- status: in-progress -->
  - [ ] P2.2 Record every verdict against 6.1–6.6  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

- [ ] Phase 3: Firewall and relaunch  <!-- status: WAIVED by the operator 2026-12-23 -->
  **Observable outcomes:**
  - CLI (state-changing, operator's system setting, by the operator): firewall on → the phone still connects; prompt appeared or not is recorded; then the firewall is back to **disabled**, its state on 2026-12-23 (6.5a)
  - CLI (operator quits and reopens Claudesk; ends this session): after relaunch the listener is back, the Keychain item is unchanged, and the phone reconnects without pairing (6.1)
  - Deferred by nature: "survives the next self-update" (Keychain, firewall approval) is observable only at the next release; it goes to the backlog as a named check
  **Alignment questions:**
  - Any Keychain or firewall prompt seen on relaunch?
  - [ ] P3.1 Firewall on, check, restore  <!-- status: NOT-STARTED -->
  - [ ] P3.2 Relaunch check  <!-- status: NOT-STARTED -->
  - [ ] P3.3 Log the next-self-update check in the backlog  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

## Current Node
- **Path:** closed. Phase 1 done; Phases 2–3 waived before any check in them ran (the link was never enabled on the installed build here)
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Evidence
- Dev-build evidence already in hand for 6.2/6.6 (does not replace the installed check): inbox (archived) `2026-12-21-claudesk-companion-m21-tiles-match-and-one-connection.md`.
- **Phase 1 (2026-12-23), agent-run, nothing for the operator to judge. No code changed, so there was no test suite to run and nothing to codify (the link's rules already have WP2–WP5 tests).**
  - Installed app: v0.12.0, Developer ID, hardened runtime, notarized and stapled; `codesign --verify --deep --strict` passes.
  - Link never enabled: the app has no TCP listener at all; 47823 refuses connections on both the tailnet and the Wi-Fi address; no `link.json`; no Keychain item. Firewall disabled (the state to restore).
  - Probe controls: a server requiring a client certificate → REFUSED (no certificate, wrong certificate); one that does not → ACCEPTED for both; a closed port → NOT REACHABLE. QR decoding from a screenshot proven on a generated code.
  - On the installed build the companion log funnel (`eprintln!`) goes to `/dev/null` (the app's stderr), so link events are not recorded anywhere. No secret can leak there, and there is also no field log to diagnose a link problem from.

## Discoveries
