---
stage: wbs
state: complete
updated: 2026-12-23  # WP6 waived by the operator (2026-12-23); was: WP5 shipped
---

# WBS — Milestone 21: Companion link (a paired phone controls Claudesk directly)

**Scope:** Milestone 21 only (`roadmap.md` → "Milestone 21", scoped at the 2026-12-18 `/util-grill-me` pass + `/product-vision` revisit). Design: [`arch/companion-link.md`](arch/companion-link.md) §A–§H (designed 2026-12-18). Stack and risks: `research.md`. Source request: `inbox/archive/2026-12-18-claudesk-companion-m5-companion-link.md`.

**Priors consulted:**
- `[PRIOR: guard-the-trust-boundary-not-each-action]`: WP4's commands carry **no** per-command confirm, allow-list or locked-screen refusal. The effort goes into WP2's verifier/pairing tests and WP3's indicator + Unpair. Agrees with the ruling it was recorded from.
- `[PRIOR: gate-substrate-dependent-feature-class-behind-default-off-opt-in]`: the link is default OFF with no socket bound (WP2 "nothing listens" tests). Agrees.
- `[PRIOR: confirm-before-an-irreversible-loss]`: **Unpair confirms** (the pins are deleted and Claudesk's key is rotated, so re-pairing needs the QR again). The link switch and a network's Trust switch do **not** confirm (nothing is lost) (WP3, WP5).
- `[PRIOR: a-silent-non-action-must-not-read-as-done]`: a listener that cannot start (port taken, no tailnet address) and a refused command each say so in plain words (the Phone sheet; `result.error.message`) (WP2, WP3, WP4).
- `[PRIOR: background-work-only-for-what-is-on-screen]`: does **not** fire. The phone is a status surface seen from elsewhere, the case the prior itself exempts, so the snapshot publisher and status stream run while Claudesk is hidden. The 5 s network poll (WP5) is a security close, not a display refresh, so it is outside the prior's axis (over-infer guard).

**Standing rules for every WP here:** `pnpm verify:auto` is the gate. A guard is mutation-proven per subject, and the mutation must land in executable code. Live checks run on `pnpm tauri:dev` (the dev identity, its own port and pin), driven by the **stand-in phone** built in WP2 (`tooling/companion-client/`), never against the prod app. A security property is tested over **real TLS on loopback**, never against a stubbed verifier. ⚠️ This repo is **public**: no tailnet address, gateway MAC, fingerprint or phone label in any committed file, test fixture or WIP evidence (use placeholders). A dependency spike lives **outside** the repo (a `tmp/` spike still rewrites `pnpm-lock.yaml` / `Cargo.lock`).

---

### WP1: Probe — the platform facts the link stands on ✅ SHIPPED 2026-12-18 (commit 7aaa9d3; GO, see "Probe outcomes")
**Type:** probe
**Milestone:** M21
**Dependencies:** none
**Size:** M
**Learning objective:** Do the four platform behaviours `arch/companion-link.md` §H assumes actually hold on this Mac, before any of the module is written?
**Timebox:** 1 day
**Success criterion:** a written verdict per question in this WBS (`## Probe outcomes`), each with its evidence, and any assumption that failed turned into an arch revision (a P8 back-loop) **before** WP2 starts.
**Tasks:**
- [x] 1.1 **Bind + reach:** a throwaway Rust spike (outside the repo, `rustls` + `tokio-rustls` with a pinned verifier) binds on the tailnet `utun` 100.x address and on the Wi-Fi address. A second device connects to each (the operator's phone over Tailscale and on the LAN, or the mini as the client). Record: did the application firewall prompt (firewall on), did a Local Network prompt appear, for an ad-hoc-signed binary and for a Developer-ID-signed one.
- [x] 1.2 **Client interop:** a P-256 client certificate from Python's `ssl` and from `openssl s_client -cert/-key` completes the TLS 1.3 handshake against the pinned verifier. The same certificate **without its key** (a mismatched key) and a wrong certificate are refused. This is the stand-in for Android's TLS stack.
- [x] 1.3 **Keychain:** a generic-password item written by a Developer-ID-signed build is read back with no prompt, and still with no prompt after re-signing a rebuilt binary with the same identity (the update path). Confirm an ad-hoc build prompts (the reason dev uses a file).
- [x] 1.4 **Hidden / locked webview:** with the dev app's window hidden, and with the screen locked, a Rust-emitted event reaches a webview listener, the listener writes a CM6 transaction and a `localStorage` value, and replies by `invoke` within 5 s. (Memory: a hidden dev window gets no rAF; the handler must not need one.)
- [x] 1.5 **⌘⇧M:** check it against the macOS system shortcuts and the Services menu on this Mac (an AppKit service binding would take the key before the webview).
- [x] 1.6 Write `## Probe outcomes`; on any failed assumption, revise `arch/companion-link.md` first.

**WP1 → WP2 rationale:** every later WP assumes these four facts (a bindable tailnet address with no prompt, Android-compatible P-256 interop, a prompt-free Keychain on the release, an event path that works while hidden). Any one failing changes the design (e.g. a Local Network prompt would add an Info.plist entry and a first-run explanation). Learning that after the module exists would mean a rewrite.

---

### WP2: Backend core — keys, the pinned verifier, pairing, the listener, the read side ✅ SHIPPED 2026-12-18 (commits 4998daf, d83d266, 2b0001d; live-verified on `tauri:dev` over the tailnet with the stand-in phone)
**Description:** the Rust `companion_link/` module and a stand-in phone. Everything the phone needs to pair and to **see** Claudesk, with no command yet. Arch §B (tailnet address only; the Wi-Fi half is WP5), §C, §D, §E, the `status` and snapshot half of §F.
**Milestone:** M21
**Dependencies:** WP1
**Size:** L
**Tasks:**
- [x] 2.1 `store`: `link.json` (tolerant read: corrupt or unknown version reads as off + unpaired, with a reason the sheet can show; `key_generation`, absent = 0) and `KeyStore` with the Keychain (prod) and `0600` file (dev) impls, chosen from the running identifier (the `script_basename` single-source pattern, not `cfg(debug_assertions)`). ⚙️ **From WP1 (arch §C "Read outcomes and recovery"):** reads run with interaction disabled and return `Found` / `NotFound` / `Unreadable { code }`; only `NotFound` leads to generating a key; `Unreadable` **never** regenerates or overwrites the item and keeps every listener unbound; `errSecInteractionNotAllowed` is retried on the 5 s poll, any other code only on an operator action (enable, sheet open, Try again); rotation (Unpair and **Reset link key**) is delete-or-advance-`key_generation`, account name `link-key-<generation>`.
- [x] 2.2 `tls`: P-256 self-signed certificate generation (`rcgen`; ⚙️ **always** `KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)`, never `KeyPair::generate()`, which is P-384 in 0.14), the `ring` provider built in **one** constructor with a scoped `#[allow(deprecated)]` and a comment naming operator decision A (arch §D), `PinnedClientVerifier` (constant-time fingerprint match; `verify_tls13_signature` delegating to the provider; TLS 1.3 only; client auth mandatory) with the pairing-mode branch (§D).
- [x] 2.3 `pairing`: the state machine (code from the CSPRNG, Crockford base32, 120 s expiry, consumed by any attempt, 10 s first-message deadline, confirm/cancel from the UI, replace-on-repair, unpair + key rotation).
- [x] 2.4 `protocol` DTOs (`snake_case`, unknown fields ignored, the §E deltas) and `server`: the accept loop on Tauri's tokio runtime, NDJSON framing with the 64 KiB line cap, one live connection (a new one replaces the old), in-order request handling, ping/pong (10 s / 25 s).
- [x] 2.5 `net` (tailnet half): find the `100.64.0.0/10` address on a `utun*` interface; bind only there; re-bind when it appears or disappears (the 5 s poll thread, which WP5 extends). The listener exists iff on ∧ (paired ∨ pairing open) ∧ key readable (arch §B).
- [x] 2.6 Read side: `hello` (+ `identity`), `status` as the 4th `status_broadcaster` subscriber (the `display_state` funnel + the link overlay) with the `workspace_status_snapshot` read on connect, and the `companion_publish` command that receives `workspaces` / `focus` from the webview and forwards the last copy to the phone.
- [x] 2.7 Tauri commands for the UI: `companion_link_state` (incl. the key-unreadable state and whether it is waiting for unlock), `companion_set_enabled`, `companion_pairing_open` (returns the QR SVG from `qrcodegen` + expiry, never the raw code), `companion_pairing_confirm` / `_cancel`, `companion_unpair`, `companion_key_retry`, `companion_key_reset`; an event for connected/disconnected and pairing requests.
- [x] 2.8 **Stand-in phone** `tooling/companion-client/` (Python, dev-only, P-256 key + `ssl`): `pair <uri>`, `watch` (prints the read side), and later WP4's commands. It is the live-check driver for WP2–WP5.
- [x] 2.9 Tests over real TLS on loopback (§H): no certificate, wrong certificate, right certificate without its key, unpinned outside pairing, wrong code (closed + consumed), expired code, reused code, non-`pair` message on a pairing connection, a second connection replacing the first, the 64 KiB cap, link off → nothing bound, no log line carrying an address/fingerprint/code/label (captured log). Each mutation-proven individually. `sync_commands_do_not_block.rs` covers the new sync commands. ⚙️ **Plus, from WP1:** the generated certificate's key is P-256 (parse its SPKI and assert the curve OID; a `generate()` mutant must fail it); a KeyStore read that fails leaves the stored item byte-identical and binds no listener (a fake store returning `Unreadable`, then a check that nothing was written and nothing listens); an `Unreadable` → Try again → `Found` recovery; Reset when the delete is refused advances `key_generation` and the next pairing writes under the new name. (These are store/listener tests, not TLS ones, so they run against a fake `KeyStore`; the Keychain impl itself is covered at WP6.1.)

**WP2 → WP3 rationale:** the security core is the whole gate (`security-posture.md` → "Inbound network link"), so it is built and adversarially tested before any UI can make it look done. The UI then talks to a real, tested backend instead of stubs.

---

### WP3: Frontend — the Phone sheet, Pair Phone…, the indicator, the snapshot publisher ✅ SHIPPED 2026-12-19 (commits d34cfa1, 8909034, 18c3535; live-verified on `tauri:dev` with the stand-in phone; the real phone moved to 6.6)
**Description:** the operator-facing half of pairing and the webview's half of the read side (arch §F publisher + focus record, §G). **End state: the phone (or the stand-in) pairs from a QR and shows tiles that match the filmstrip**, the phone app's own M5 exit criterion.
**Milestone:** M21
**Dependencies:** WP2
**Size:** M
**Tasks:**
- [x] 3.0 **First, the 3 WP2 review MAJORs** (backlog "Code-quality findings — m21-wp2-link-backend-core"): a failed `link.json` write must stay visible (the bind decision clears it today); the `paired` hook must write before committing the pin to memory; connection tasks must not outlive the listener (link off mid-handshake must not leave a session). Each with a failing-write or link-off-mid-handshake test. Before WP4 gives the live connection keyboard power.
- [x] 3.1 App menu "Pair Phone…" (display-only ⌘⇧M accelerator per `arch/app-menu.md`) + the capture-phase chord in `chordRegistry.ts`, both opening the Phone sheet; the chord-registry test updated.
- [x] 3.2 The Phone sheet (`.picker-dialog-layer` portal): link switch; unpaired → the QR SVG + 120 s countdown + "New code"; the "Pair this phone? <label>" confirm (Cancel focused); paired → label, date, **Unpair** (confirms, naming the loss); listener errors in plain words; **key unreadable** (arch §G) → the plain reason + **Try again** + **Reset link key** (confirms, naming that the phone must pair again), or "waiting for the keychain to unlock" + Reset only. (Trusted networks are added in WP5.)
- [x] 3.3 The connected indicator at the filmstrip's trailing end: present only while the link is on, lit when connected; click opens the sheet.
- [x] 3.4 The per-workspace focus record (`companionFocus`): written by real focus through the existing capture-phase handler that feeds `deriveFocusHalf` (terminal vs Prompt editor), defaults to `terminal`, dropped on workspace close.
- [x] 3.5 The publisher: `workspaces` (filmstrip order, names, `agent`, `commands` from the same funnels that render the clear/restore buttons) and `focus` (`panel` from the picker state + the center stage's focus record; `claudesk_active` from the window focus), pushed via `companion_publish` on change, debounced without rAF.
- [x] 3.6 Tests: jsdom renders of the sheet's four states (off, unpaired, paired, key unreadable) and the indicator's presence/absence; the publisher's snapshot through open, close, reorder, rename, a picker open and an agy workspace; `commands` agrees with the rendered buttons (the same funnel, not a copy). Mutation-proven.
- [x] 3.7 Live: pair the stand-in from the dev app's QR (decoded from a screenshot, or the URI from the sheet), `watch` tiles + dots through open/close/reorder/rename and a held verify-human status. Then send the companion workspace a short note that the dev build is reachable for pairing (the full reply went 2026-12-18; see "The reply" below). **Plus (from WP1, deferred by operator decision A, 2026-12-18):** the real phone completes the pinned TLS 1.3 handshake against the dev app (the phone's own TLS stack, Conscrypt/BoringSSL; Phase 1 proved only OpenSSL 3.6 / 4.1 and LibreSSL 3.3).

**WP3 → WP4 rationale:** read-only first (the grilling's order). It closes the phone side's critical-path criterion (tiles = filmstrip) without waiting on the input half, and it proves the bridge's other direction (webview → Rust → phone) before WP4 adds Rust → webview requests.

---

### WP4: Input commands — the request bridge and every command ✅ SHIPPED 2026-12-19 (commit 287bc0e; live-verified on `tauri:dev` with the stand-in phone: hidden, behind another app, and with the screen locked; the real `AskUserQuestion` answered by ↓ ⏎)
**Description:** arch §F: the `companion-request` / `companion_reply` bridge and the webview handlers, each calling the **same** function its Claudesk control calls. No per-command confirm (`[PRIOR: guard-the-trust-boundary-not-each-action]`).
**Milestone:** M21
**Dependencies:** WP3
**Size:** L
**Tasks:**
- [x] 4.1 Rust: route requests to the webview with a 5 s reply timeout (`timeout`); `activate` and the window half of `focus_workspace` on the main thread; `unpair` over the link.
- [x] 4.2 `src/companion/linkBridge.ts`, registered once at app level, no rAF dependency: `focus_workspace`, `deliver_text` (append through `promptDraftSync`/`draftStore`, caret at end, record → prompt; front the Prompt tab only if center stage; never sends, never activates), `send_prompt` (the ⌘↵ path incl. the dictated wrapper), `run_command` (the clear/restore button functions; absent → `surface_absent`), `scroll` (xterm `scrollLines`; the front tab's scroll container), `new_workspace` (the ⌘⇧N handler), `picker` (the picker's selection model).
- [x] 4.3 `keys` by the focus record: terminal → `cc_inject` with the VT byte map; prompt → CM6 transactions/commands on that workspace's Prompt view (⏎ = newline, not send). Never a synthetic `KeyboardEvent`. Limits per §E (64 entries, tokens ≤ 8 chars).
- [x] 4.4 Tests (jsdom + `mockIPC`, real functions): every command on the **center-stage** workspace AND on a **background** one (deliver_text, keys→prompt, keys→terminal, send_prompt, clear); restore with the gate OFF → `surface_absent`; an agy workspace's `commands`; a remote workspace's `cc_inject` path; size limits; unknown workspace id. Mutation-proven per command.
- [x] 4.5 Live with the stand-in, Claudesk **behind another app**: dictate-shaped text (incl. 中文) into a background workspace's Prompt, tokens, send; ↑/↓/⏎ answer an `AskUserQuestion` in a scratch workspace (`../claudesk-scratch/`); clear; scroll both halves; the picker; `activate`. Then once more with the screen locked.

⚙️ **As built (2026-12-19), differences from the tasks above:** (1) the picker had NO selection model (the arch's premise) → operator decision Q1: ONE highlight model driven by ↑/↓/⏎ in the filter box AND the phone's `picker`; (2) `activate` → operator decision A: hide then unhide when Claudesk is not in front (macOS 14+ ignores a background `activateIgnoringOtherApps`), answering an honest `surface_absent` when it still is not ("…another app is in front, or the Mac is locked"); (3) the left `scroll` on Claude Code sends SGR wheel ticks through the injection funnel (CC draws in xterm's ALTERNATE screen, where `scrollLines` moves nothing); every scroll answers ok only when something moved. Rides along: the WP2 MINORs "no write deadline / unbounded outbound" and "phone label unbounded". Review: 3 MAJOR + 7 MINOR backlogged (`backlog.md` → "Code-quality findings — m21-wp4-input-commands").

**WP4 → WP5 rationale:** the tailnet listener alone covers every remote case the operator has (home and away), so the input half delivers the milestone's value without the Wi-Fi half. Trusted Wi-Fi is the offline path (the phone's hotspot) and carries the most network-change edge cases, so it goes last, on top of a working link.

---

### WP5: Trusted Wi-Fi — the offline path ✅ SHIPPED 2026-12-21 (commit 0a2bff2; live-verified on `tauri:dev` with the stand-in phone; the operator ran the hotspot leg)
**Description:** arch §B's Wi-Fi half: network identity, the trust list, binding the Wi-Fi address only on a trusted network, closing it on change.
**Milestone:** M21
**Dependencies:** WP4 (WP2 for the poll thread)
**Size:** M
**Tasks:**
- [x] 5.1 `net`: the default-route interface, its address + subnet, and the gateway MAC (routing/ARP data, no permission, no CoreWLAN), stored as `gateway_mac_sha256 + subnet`; the 5 s poll compares and acts.
- [x] 5.2 Listener: bind the Wi-Fi address iff the current network is trusted; on any change drop it at once, then re-evaluate; the QR's `lan=` only when trusted; `hello.lan` (arch §E delta 12) carries the same `host:port` only while the Wi-Fi listener is up, absent otherwise (a test covers both).
- [x] 5.3 The Phone sheet's trusted-networks list: the current network with a Trust switch (default off, no confirm) and a label field; previously seen networks; untrust removes the listener.
- [x] 5.4 Tests: the network-identity parser on captured `route`/`arp`-shaped input (placeholders, no real MACs); the bind decision table (trusted/untrusted × changed/unchanged); a simulated change closes the Wi-Fi listener. Mutation-proven.
- [x] 5.5 Live: on a trusted network the stand-in connects on the Wi-Fi address; untrust → `lsof -nP -iTCP -sTCP:LISTEN` shows only the tailnet listener; switch to the phone's hotspot (untrusted, then trusted) and back; with the link off, `lsof` shows no Claudesk listener at all.

⚙️ **As built (2026-12-21), differences from the tasks above** (full note: `arch/companion-link.md` §A "WP5 as-built"): (1) the identity is the gateway MAC ALONE (operator), the subnet shown only; (2) ⚠️ 5.1's "routing/ARP data" is WRONG for the app: macOS hides the ARP table without Local Network permission, so the MAC comes from configd's `NetworkSignature` via `/usr/sbin/scutil` (found at verify-self: the dev app read no network); (3) the sheet also has Forget on the current network once saved (operator) and **"Trust until I leave"** (operator's addition: trusted for now, nothing stored) because (4) the operator's **Pixel 8a hotspot gets a new MAC on every start** with no setting to fix it (5.5's restart leg: a new network each time). Rides along: the WP4 review MAJORs (overall request deadline; one picker row list) and 3 WP2 MINORs. Review: 1 MAJOR + 7 MINOR backlogged (`backlog.md` → "Code-quality findings — m21-wp5-trusted-wifi").

**WP5 → WP6 rationale:** WP6 is acceptance, which needs the full feature on an installed build.

---

### WP6: Installed-build acceptance with the real phone ⏭ WAIVED 2026-12-23
⚠️ **WAIVED, not passed (operator: "skip this whole WP. I'll dogfood it and give you feedback").** The boxes below stay open on purpose: none was verified on the installed build, except the link-off half of 6.3 (v0.12.0 with the link never enabled: no TCP listener, no Keychain item, no `link.json`). A phone-link problem found in use is a new task or incident. Record: `state/archive/m21-wp6-installed-acceptance.md`.

**Description:** the roadmap's exit criteria on a release (Keychain, firewall, TCC and the GUI launch differ from `tauri:dev`; a release is a verification prerequisite). The release itself is the operator's `/release` (manual-only).
**Milestone:** M21
**Dependencies:** WP5, a release containing WP2–WP5
**Size:** S
**Tasks:**
- [ ] 6.1 After `/release`: pair the real phone with the installed app (⌘⇧M from Keyboard & mouse mode), Keychain item created with no prompt on later launches and after the next self-update.
- [ ] 6.2 **Conformance:** the phone app, built against its stand-in, works against Claudesk unchanged: tiles = filmstrip through open, close, reorder and a verify-human pause (⚙️ no rename: an open workspace's name derives from its folder and cannot change, found at WP3); text (incl. 中文) into a named workspace's Prompt; ↑/↓/⏎ answer an `AskUserQuestion`; tokens; send, clear, restore, scroll, the picker, `activate`, all with Claudesk behind another app, and while locked.
- [ ] 6.3 **Security:** `openssl s_client` with no certificate and with a wrong one is refused on the tailnet and a trusted Wi-Fi address; nothing listens on an untrusted network's Wi-Fi address; nothing listens with the link off; a used and an expired pairing code are refused; the log carries none of the secrets.
- [ ] 6.4 **No regressions:** with the link unused, the Bluetooth-HID hotkeys (⌘⇧1–9, ⌘⇧O, ⌘↵, ⌘⇧N) work as before.
- [ ] 6.5 **What WP1 could not observe** (each held only where it was observable): (a) turn the application firewall **on**, enable the link on the installed build, record whether the "Accept incoming network connections?" prompt appears and that an approval survives the next self-update, then **restore the operator's firewall setting**; (b) the real phone on a trusted Wi-Fi connects to the **Developer-ID-signed** build's Wi-Fi address with no Local Network prompt (WP1 used an ad-hoc spike and a Mac client), AND the installed build reads the network from configd's `NetworkSignature` with no prompt (WP5 verified it on the dev build only); on the phone's hotspot, "Trust until I leave" (a Pixel hotspot changes its MAC every start); (c) a real ⌘⇧M keystroke with text selected in the terminal and in the Prompt editor opens the Phone sheet, not Terminal's "Open man Page" Service.
- [ ] 6.6 **The real phone pairs (moved from WP3.7, operator 2026-12-19):** once the companion app ships its own M5 WP5 (QR scan + `PairingFlow`; it had no scan at WP3), the real phone scans Claudesk's QR, the operator confirms, and the pinned TLS 1.3 handshake completes on the phone's own stack (Conscrypt/BoringSSL; WP1 proved only OpenSSL 3.6 / 4.1 and LibreSSL 3.3); its tiles + dots match the filmstrip. The dev-build note (`outbox/HANDOFF-to-claudesk-companion-2026-12-19-m21-dev-build-reachable.md`) asks the phone side to pair against the dev build as soon as it can, so this may land before WP6.
  - **Handshake half ✅ on the dev build (2026-12-21, inbox `2026-12-21-claudesk-companion-m21-dev-pairing-works.md`):** the operator's Pixel 8a (the companion debug app) scanned the dev QR, the operator confirmed, and the pinned TLS 1.3 handshake completed on Android's Conscrypt with a StrongBox P-256 key, both unpinned while pairing and on the link that followed (`result ok`, then `hello` with `lan`, `workspaces`, `focus` on the same connection, no reconnect). **Tiles half ✅ on the dev build (2026-12-21, inbox `2026-12-21-claudesk-companion-m21-tiles-match-and-one-connection.md`):** tiles, order and dot colours match the filmstrip through open, close and reorder, and the commands the phone uses work with Claudesk behind another app. **Never checked on the INSTALLED build** (WP6 waived).

---

## Dependency map

`WP1 → WP2 → WP3 → WP4 → WP5 → WP6`, a single critical path. That is deliberate: each WP's live check needs the previous WP's link. The one parallel opportunity: WP3's sheet layout (3.2, 3.3) can start against WP2's command signatures before WP2's tests are finished.

## The reply to the companion inbox

✅ **SENT 2026-12-18** (after WP1, before WP2): `outbox/HANDOFF-to-claudesk-companion-2026-12-18-m21-companion-link-reply.md`. It also tells the phone side that a handshake failing against a stored `fp` means "pair again" (Unpair / Reset link key rotate the key), and that WP3.7 pairs the real phone against the dev build (port 47824). WP3.7's "send the reply if it has not gone yet" is therefore done; WP3.7 sends a short "dev build reachable" note instead.

The operator ruled one reply after arch. It goes once WP1's probes confirm the design (so the protocol deltas are not retracted) and **no later than WP3's live check**. It carries: taken, and the order (read side first, so the phone's M5 criterion can be met before the input half); the protocol deltas (arch §E 1–11, incl. per-launch `workspace_id`s, `error {code, message}`, `items[].agent`/`commands`, `hello.identity`, `unpair`, no Bonjour); the pairing details (§D: same-connection completion, any attempt consumes the code); the default port per identity; the dot colours confirmed; the asks of the phone side (the link key usable only with the phone unlocked; a Pair Phone button sending ⌘⇧M in Keyboard & mouse mode is the operator's to settle with the phone side).

## Probe outcomes

**WP1, 2026-12-18** (feature WIP `m21-wp1-platform-probes`; spike outside the repo; addresses, hosts, identities and fingerprints redacted). **Verdict: GO.** Every assumption in `arch/companion-link.md` §H held where it was observable (the firewall-on prompt, the signed build's Local Network behaviour with the phone, and ⌘⇧M with text selected were not observable here and are WP6.5's); four details changed the arch (revised the same day, §C/§D/§G/§H ⚙️ notes).

- **1.1 Bind + reach — ✅ HOLDS.** ⚠️ **Correction (WP5 verify-self, 2026-12-21):** the network-identity reading (`route -n get default` + `arp -n`, research.md) holds only from a SHELL; for the app the ARP table is hidden without Local Network permission. WP5 reads configd's `NetworkSignature` instead (arch §A WP5 note). A rustls 0.23 TLS 1.3 listener with the pinned verifier binds the tailnet `utun` 100.x address and the default-route Wi-Fi address; `lsof` shows exactly those two sockets (no `*`, no `::`). Reached from a second Mac over the tailnet and over the LAN (the mini shares the LAN, so it can be WP5's Wi-Fi client). No Local Network prompt for inbound TCP. ⚠️ The application firewall is **off** on this Mac, so its prompt was not observable; it is keyed to the designated requirement, so the Developer-ID release keeps an approval and dev rebuilds would re-prompt where the firewall is on.
- **1.2 Client interop — ✅ HOLDS.** A pinned P-256 client certificate completes TLS 1.3 from Python `ssl` (OpenSSL 3.6.3), OpenSSL 4.1.0 and LibreSSL 3.3.6. Refused: no certificate (alert 116), an unpinned certificate (`not pinned`), the pinned certificate signed with another key (`BadSignature` / `DecryptError`). A mutant verifier that skips the TLS 1.3 signature check **accepts** the wrong-key case, so the delegated signature check is the guard (arch §D warning confirmed). The phone's own handshake is **deferred to WP3.7 / WP6** (operator, 2026-12-18): Conscrypt/BoringSSL is the same family as the three stacks proven.
- **1.3 Keychain — ✅ HOLDS, with one consequence.** A Developer-ID-signed binary writes and reads a generic-password item with no prompt; a changed rebuild re-signed with the same identity (different cdhash, identical designated requirement) reads it with no prompt (the ACL is DR-keyed with a teamid partition). An ad-hoc rebuild is refused (`-25293`, errSecAuthFailed, with interaction disabled), so dev needs the file store, and **any ad-hoc build of the prod identity cannot read the release's item** (arch §C ⚙️).
- **1.4 Hidden / locked webview — ✅ HOLDS.** A backend-emitted event reaches a webview listener, which writes a CM6 transaction (incl. CJK) and `localStorage` and replies by `invoke`: visible 7 ms; app hidden 2 ms; after 196 s hidden, immediate; with the **screen locked** (confirmed by `ioreg` `CGSSessionScreenIsLocked` before and after), 6 ms. No rAF needed.
- **1.5 ⌘⇧M — ✅ KEEP (operator decision A).** No system hotkey, user key equivalent, Claudesk chord or CM6 binding. Terminal's text Service "Open man Page in Terminal" is bound to ⌘⇧M, the same class as ⌘⇧A / ⌘⇧F / ⌘⇧L, which Claudesk already ships beside a same-chord Service. WP6.5(c) owns the real-keystroke check with text selected.
- **Build findings:** `rcgen` 0.14's `KeyPair::generate()` is **P-384**; P-256 needs `generate_for(&PKCS_ECDSA_P256_SHA256)`. `rustls::crypto::ring::default_provider()` is **deprecated since 0.23.48** (no post-quantum); the repo locks 0.23.42. **Operator decision A: keep `ring`**, built in ONE constructor with a scoped `#[allow(deprecated)]` (not `aws-lc-rs`).
