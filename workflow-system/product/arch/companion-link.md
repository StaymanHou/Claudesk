---
updated: 2026-12-18  # WP2 as-built (Rust core shipped); was: WP1 review fold-in
---

# Companion link: a paired phone (M21)

🛠 **DESIGNED 2026-12-18; the Rust core is BUILT (WP2, 2026-12-18, `2b0001d`); the UI (WP3), commands (WP4) and Wi-Fi half (WP5) are not.** Inputs: `vision.md` → "The direction from here: a paired phone"; `roadmap.md` → Milestone 21; `research.md` (2026-12-18). Source request: `inbox/archive/2026-12-18-claudesk-companion-m5-companion-link.md`. Prior: `guard-the-trust-boundary-not-each-action`.

**Scope (YAGNI):** one paired phone, one protocol (v1), one listener per address. No Bonjour, no second client kind, no web UI, no API for anything but the phone. Forward-compatible only in that the protocol carries a version and ignores unknown fields.

## §A. Shape: who owns what

⚙️ **WP2 as-built (2026-12-18).** `src-tauri/src/companion_link/`: `identity` (prod/dev from `is_dev_identity`), `store` (`link.json` + `keystore`: Keychain prod / `0600` file dev, the three read outcomes, delete-or-advance `rotate`), `tls` (the ONE `ring` provider, `PinnedClientVerifier`, `PinPolicy`, `classify_peer`), `pairing`, `protocol`, `server`, `net` (tailnet filter + THE bind decision `should_listen`), `controller` (`LinkController`: the one owner of the state and the listener; the server reaches it through `LinkHooks`), `read_side`, `log` (THE log funnel, guarded by a secrets-out-of-logs test), `commands` (10 sync commands + `install`, called from `.setup()`). Differences from the design text: (1) **`ErrorCode` carries only `bad_request`, `pairing_declined`, `internal`**; WP4 adds the rest of delta 1's vocabulary with their first users. (2) Phone → Claudesk commands other than `ping`/`unpair` answer `bad_request` "This request is not supported by this Claudesk yet." until WP4 (operator-approved at WP2 verify-human). (3) The QR's URI is returned to the webview only under the **dev** identity (`dev_uri`, for the stand-in phone `tooling/companion-client/`); prod returns the SVG alone. (4) The 4th status subscriber is a Rust `app.listen(STATUS_EVENT, …)` (the tray's pattern) whose body is `controller::handle_status_payload`. (5) `tests/companion_link_wiring.rs` pins that `lib.rs` calls `install` and registers every command. The 3 WP2 review MAJORs (persist error cleared, `paired` partial write, connection tasks outliving the listener) are WBS 3.0.

```mermaid
flowchart LR
  Phone["Claudesk Companion (Android)"] -- "mTLS 1.3, NDJSON" --> Listener
  subgraph Rust["Rust core: companion_link/"]
    Listener["server: accept + per-connection task (tokio)"]
    Verifier["tls: PinnedClientVerifier"]
    Pairing["pairing: code + state machine"]
    Store["store: link.json + key store (Keychain | dev file)"]
    Net["net: tailnet + trusted Wi-Fi addresses, 5 s poll"]
    Bridge["bridge: request → webview, reply ← webview"]
  end
  Listener --> Verifier
  Listener --> Pairing
  Listener --> Bridge
  Broadcaster["status_broadcaster (4th subscriber)"] --> Listener
  Bridge -- "companion-request event" --> Web["webview: src/companion/linkBridge.ts"]
  Web -- "invoke companion_reply / companion_publish" --> Bridge
  Web --> Drafts["draftStore / PromptPanel CM6"]
  Web --> Inject["cc_inject → inject_bytes"]
  Net --> Listener
```

- **Rust owns the network, the crypto, the pins and the status stream.** New top-level module `src-tauri/src/companion_link/` with `tls`, `pairing`, `store`, `net`, `server`, `protocol` (serde DTOs, `snake_case`), `bridge`.
- **The webview owns everything that is frontend state:** filmstrip order, drafts (`draftStore.ts` keeps them in `localStorage` by project path, never in Rust), the CM6 Prompt editor, the picker, and each workspace's focus record. Commands that touch those are **routed to the webview** and answered from it. Rust never re-implements them.
- **Rust answers directly:** `ping`, `activate` (an AppKit op, marshalled with `run_on_main_thread`), and the `status` pushes.
- **One phone, one live connection.** A new authenticated connection replaces the old one (the phone reconnected). Requests on a connection are handled **in order, one at a time**, which also gives `deliver_text` its required ordering.

## §B. Listening: addresses, ports, re-binds

- **The listener exists iff** `link.enabled && (paired || pairing_sheet_open) && key_readable` (`key_readable` = the KeyStore read is `Found` or `NotFound`, never `Unreadable`; §C). Off by default; with the link off, **no socket is bound anywhere** (the vision's ruling). Opening "Pair Phone…" turns the link on.
- **Addresses** (`net`): (1) the tailnet address: the `100.64.0.0/10` address on a `utun*` interface, found with `getifaddrs` (`libc`, already direct); (2) the Wi-Fi address of the default-route interface **only if** the current network is trusted. **Never `0.0.0.0`, never `::`.** One `TcpListener` per address.
- **Trusted network identity:** `(gateway MAC, subnet)` of the default route, read without any permission (verified 2026-12-18; never CoreWLAN/SSID, which needs Location Services). Stored as a hash of the gateway MAC plus the CIDR, never the raw MAC.
- **Re-bind:** a background thread polls every **5 s** (interface addresses + default gateway). On any change: drop the Wi-Fi listener at once, re-evaluate trust, re-bind what is allowed; the tailnet listener follows the tailnet address appearing or disappearing (Tailscale may start after Claudesk). A changed address does not leave a listener on the new network: the old socket stays bound to an address the new network does not have, and the poll closes it. Worst case a same-IP move between two networks keeps the Wi-Fi socket up for ≤5 s; mutual TLS still gates it. (`SCDynamicStore` push notifications are the upgrade path if 5 s proves too slow; not in v1.)
- **Port:** one fixed port per identity, chosen on first enable and stored in `link.json` (default **47823 prod / 47824 dev**). It travels in the QR. If it is taken, the listener does not start, and the Phone sheet says so in plain words with the port number. No auto-pick, because the paired phone already stores the port.
- **Bonjour: not in v1** (research: every Bonjour operation needs the Local Network permission, plus Info.plist entries; plain TCP listening needs none). The QR carries the Wi-Fi address.

## §C. Identity, keys, pins

- **Claudesk's certificate:** self-signed, ECDSA P-256 / SHA-256 (`rcgen` 0.14), generated on the **first pairing**, CN `Claudesk <identity>`. Its SHA-256 fingerprint is the QR's `fp`.
  - ⚙️ **WP1 (2026-12-18): `rcgen` 0.14's `KeyPair::generate()` is P-384.** Always `KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)`; a test asserts the generated certificate's key is P-256 (Android Keystore signs only NIST curves, and P-256 is its common one).
- **Key storage is one seam, `store::KeyStore`, with two impls:**
  - **prod** (`com.claudesk.app`): a generic-password item in the login Keychain (`security-framework`, already in the lock), service `com.claudesk.app.companion-link`. The Developer-ID designated requirement keeps the ACL across updates.
  - **dev** (`com.claudesk.app.dev`): a `0600` file in the dev app-data dir. A `tauri:dev` build is ad-hoc signed and gets a new cdhash every rebuild, so a Keychain item would prompt on every rebuild.
  - The impl is chosen from the running identifier (the `hook_install::commands::script_basename` single-source pattern), **not** from `cfg(debug_assertions)`, so a `tauri build --debug` of the prod identity exercises the Keychain path.
  - ⚙️ **WP1 (2026-12-18): the Keychain ACL is keyed to the designated requirement** (a re-signed Developer-ID rebuild reads the item with no prompt; an ad-hoc build is refused, `-25293`). Consequence: **any ad-hoc-signed build of the prod identity cannot read the release's item.** A KeyStore read that fails (as opposed to "not found") must **never** regenerate the key or overwrite the item; the link stays off and the Phone sheet says the link key could not be read. Only "not found" means "generate on the next pairing". Reads run with user interaction disabled, so a failure is an error code, never a dialog.
  - ⚙️ **Read outcomes and recovery (settled 2026-12-18 from the WP1 review, before WP2).** `KeyStore::read` returns one of three outcomes: **`Found(key)`**, **`NotFound`** (generate on the next pairing), **`Unreadable { code }`** (every other OSStatus, or an unreadable dev file). While the key is `Unreadable` **no listener is bound** (the §B condition) and the existing item is left exactly as it is.
    - **Retry.** `errSecInteractionNotAllowed` (-25308) can be transient (a login keychain still locked when Claudesk launches as a login item), so in that state the 5 s `net` poll retries the read (interaction disabled, no log line per attempt) and the link comes up by itself once the keychain unlocks. Any other code (e.g. `errSecAuthFailed` -25293, an ad-hoc build of the prod identity) is retried **only** on an operator action: turning the link on, opening the Phone sheet, or the sheet's **Try again**. A code that never clears is therefore cheap: one read per operator action.
    - **Reset link key** (the way out of a permanent refusal). The Phone sheet's unreadable state offers it beside Try again. It **confirms** first, naming the loss ("the paired phone will need to pair again"; `[PRIOR: confirm-before-an-irreversible-loss]`), then does exactly what Unpair does (§C below): delete the phone pin and rotate the key. **Rotation is delete-or-advance:** delete the current item; if the delete is refused too (an ACL that refuses the caller usually refuses its delete), leave that item orphaned and advance `link.json`'s `key_generation` (an integer, default 0), so the key lives under the account name `link-key-<generation>`. The next pairing generates into the new name. Unpair uses the same rotation, so neither path can wedge on an item it cannot delete. The orphan is harmless (the release that owns it can still delete it, and nothing reads it). A dev file the app cannot read or delete is reset the same way (a new file name by generation).
- **`link.json`** in the app-data dir (its own file, not `settings.json`, so a malformed link file can never fail the settings deserialize): `{ enabled, port, key_generation, phone: { cert_sha256, label, paired_at } | null, trusted_networks: [{ gateway_mac_sha256, subnet, label, trusted }] }` (`key_generation`: integer, absent = 0; see the read-outcomes note above). Read tolerantly: a corrupt or unknown-version file reads as **link off, unpaired**, and the Phone sheet says it was reset. No secret is in this file (the phone's certificate fingerprint is a pin, not a secret; the private key is in the KeyStore).
- **Unpair** (in Claudesk, or the phone's `unpair` message): drops the connection, closes every listener, deletes the phone pin **and rotates Claudesk's key** (delete-or-advance, per the read-outcomes note above; the next pairing generates a fresh one), so the old phone's pin of Claudesk is dead too. It confirms first (`[PRIOR: confirm-before-an-irreversible-loss]`: a re-pair needs the QR again). Turning the link off is reversible and does not confirm.

## §D. The handshake verifier and the pairing bootstrap

- **`PinnedClientVerifier: rustls::server::danger::ClientCertVerifier`.** TLS 1.3 only, provider `ring`, client auth offered and **mandatory**.
  - ⚙️ **WP1 (2026-12-18, operator decision A): keep `ring`.** `rustls::crypto::ring::default_provider()` is deprecated since rustls 0.23.48 (no post-quantum key exchange); the repo locks 0.23.42. Build the provider in **one** function with a scoped `#[allow(deprecated)]` and a comment naming this decision, so a `cargo update` past 0.23.48 trips nowhere else. Not `aws-lc-rs`: a pinned link usually inside Tailscale's WireGuard has no harvest-now-decrypt-later exposure worth a second crypto stack. The trusted-Wi-Fi path (WP5) has no WireGuard layer: there the key exchange is classical TLS 1.3 on the LAN, accepted because it is still pinned mutual TLS, only on a network the operator marked trusted; the residual exposure is a recorded LAN capture of session traffic decrypted by a future quantum attacker. A revisit should weigh this path, not only the tailnet one. Revisit only if rustls removes `ring`.
  - ⚙️ **WP1 confirmed the signature delegation is the guard:** a mutant that returned `assertion()` from `verify_tls13_signature` accepted the pinned certificate signed with another key; the real check refuses it (`BadSignature`).
  - `verify_client_cert`: SHA-256 of the end-entity certificate, compared in constant time to the pinned fingerprint. **Mismatch → handshake failure, no fallback.**
  - `verify_tls13_signature` / `supported_verify_schemes` **delegate to the provider's real signature check** (`rustls::crypto::verify_tls13_signature` with the provider's `signature_verification_algorithms`). ⚠️ **Never return `HandshakeSignatureValid::assertion()` without verifying**: a pinned certificate proves nothing until the signature proves the client holds its key.
  - `root_hint_subjects`: empty.
- **Pairing mode** (the one unpinned window). While the Pair Phone sheet is open **and** a code is live:
  - The verifier accepts a client certificate **whose fingerprint is not pinned**, still with the real signature check (key possession is proven), and tags the connection `Pairing { cert_sha256 }`.
  - On a `Pairing` connection the **only** accepted message is `pair { req_id, code, phone_label }`. Anything else, or no `pair` within 10 s → close.
  - The code: 128 bits from the OS CSPRNG, Crockford base32, **single use**, **expires 120 s** after it is shown (the sheet counts down; at 0 it offers "New code"). Compared in constant time. **Any** `pair` attempt consumes it, right or wrong; a wrong code closes the connection and the sheet shows "a pairing attempt failed, new code" (the next code is generated only by the operator's click). That makes a brute force one guess per operator click.
  - A right code → the sheet shows **"Pair this phone? `<phone_label>`"** with **Confirm** / Cancel. Confirm → pin `cert_sha256`, write `link.json`, answer `result { req_id, ok: true }`, close the sheet, and **continue the same connection as authenticated** (`hello` and the snapshot follow). Cancel or the 120 s running out → `result { ok: false, error: { code: "pairing_declined" } }`, close.
  - Pairing again while a phone is paired is allowed and **replaces** the pin when confirmed (one phone ↔ one Claudesk); the old phone is disconnected.
- **Outside pairing mode** the verifier is strict: an unpinned certificate fails the handshake, and so does no certificate.

## §E. Protocol v1, as Claudesk implements it

The message's protocol is adopted **with the deltas below** (they go in the reply). Framing: one JSON object per line, UTF-8, `\n`-terminated; unknown fields ignored both ways; **a line over 64 KiB closes the connection**. Every message has a `type` field (the message's names: `hello`, `workspaces`, `status`, `focus`, `result`, `ping`, `pong`, and the request names).

**Deltas from the proposal:**
1. **`result.error` is an object**, `{ code, message }`, so the phone can branch on `code`: `unknown_workspace`, `surface_absent`, `too_large`, `bad_request`, `timeout`, `pairing_declined`, `not_in_pairing_mode`, `internal`. `message` is plain words for display.
2. **`workspaces.items[]` gains `agent`** (`"claude"` | `"agy"`) **and `commands`**, the subset of `["clear", "session_restore"]` that workspace supports right now (restore only with the workflow gate ON and an agent/host where Claudesk shows the button; `[]` for an `agy` workspace without a clear button). The phone hides keys that are absent there (Core Principle 7). A command sent anyway → `surface_absent`.
3. **`workspace_id`s are per-launch** (`ws-N`, reset on every Claudesk start). The phone treats each `workspaces` snapshot as authoritative and never stores an id across a reconnect.
4. **`hello` gains `identity`** (`"prod"` | `"dev"`), shown on the phone, so a dev build paired for testing is never mistaken for the real one.
5. **`unpair {}`** (phone → Claudesk) is added: same effect as Unpair in Claudesk (§C), answered with `result` before the close.
6. **Pairing completes on the same connection**, then `hello` + `workspaces` + `focus` follow (§D).
7. **`keys`**: at most 64 entries per call; named keys `up`, `down`, `left`, `right`, `enter`, `esc`, `tab`, `backspace`; text tokens are any string of ≤ 8 characters (so `"1"`…`"5"`, `"A"`…`"C"` and short words fit). Over the limits → `too_large`.
8. **`deliver_text`**: ≤ 16 KiB of UTF-8 **bytes** (not characters), else `too_large`; an empty string is a no-op success.
9. **`scroll.lines`**: clamped to ±500.
10. **No Bonjour** (§B): the address comes from the QR.
11. **`status.display_state`** uses Claudesk's wire strings: `idle`, `running`, `awaiting_input`, `background_work`, `unknown` (the `display_state` funnel, so a verify-human pause reads `awaiting_input`). An `agy` workspace sends only the states its hooks report. `link` is present only while the M17 remote-link overlay is live.
12. **`hello` gains an optional `lan`** (asked by the phone side 2026-12-18, after the reply; accepted): the Wi-Fi listener's `host:port`, the same form as the QR's `lan=`, present **only while the current network is trusted and the Wi-Fi listener is up**, absent otherwise. The phone caches it from a tailnet `hello` and tries it on its next connect (the hotspot / offline path), since without Bonjour the QR was its only source and goes stale when the address changes or a network is trusted after pairing. No new message type: a fresh value on the next `hello` is enough. It travels only inside the authenticated link; like every address it never reaches a log line. Built with the Wi-Fi listener (WBS WP5.2).

**Confirmed for the reply:** dot colours `running #d97757`, `idle #6e7681`, `awaiting_input #539bf5`, `background_work #a371f7`, `unknown #484f58` (`src/App.css` `.status-dot-*`; `.status-dot-unknown` is `#484f58`). The authority is `App.css`; there is no token layer.

## §F. Command routing

| Message | Who answers | How |
|---|---|---|
| `ping` | Rust | `pong`; Claudesk also pings every 10 s and drops the connection after 25 s of silence |
| `activate` | Rust | show + unminimize + focus the main window, on the main thread (`run_on_main_thread`), never blocking a main-thread path |
| `focus_workspace` | webview, then Rust | promote via the same funnel ⌘⇧digit uses (`workspaceSwitchChord`), set that workspace's focus record to `terminal`, then Rust activates the window |
| `deliver_text` | webview | append to the workspace's draft through the Prompt panel's own write path (`promptDraftSync.ts` `planEdit` → `draftStore`), caret at the end, set the focus record to `prompt`; if that workspace is center stage, also front the Prompt tab and focus its editor. **Never sends.** Never activates the window |
| `send_prompt` | webview | the same function ⌘↵ calls for that workspace (`promptSendRouting.ts` / `sendStagedDraft.ts`), incl. its dictated-wrapper toggle |
| `run_command` | webview | the function the header's button calls (`clearButton.ts`; `skillButtons.ts` for restore). If the button is absent for that workspace → `surface_absent` |
| `scroll` | webview | left: the workspace's xterm `Terminal.scrollLines(n)`; right: the front tab's scroll container (CM6 `scrollDOM`), by `n` × line height |
| `keys` | webview | by the workspace's **focus record** (below): `terminal` → `cc_inject` with VT bytes (↑ `ESC[A`, ↓ `ESC[B`, → `ESC[C`, ← `ESC[D`, ⏎ `\r`, Esc `\x1b`, Tab `\t`, Backspace `\x7f`; text tokens as UTF-8); `prompt` → CM6 transactions / commands on that workspace's Prompt view (insert at the caret; arrows = cursor moves; ⏎ = newline, **not** send). **Never a synthetic `KeyboardEvent`** (they skip native defaults) |
| `new_workspace` | webview | the ⌘⇧N handler (open the picker) |
| `picker` | webview | the picker's own selection model (up/down/enter/cancel); `not_open` → `surface_absent` |
| `unpair` | Rust | §C |

- **The bridge:** Rust emits `companion-request { req_id, request }` to the main webview and waits **5 s** for `invoke("companion_reply", { req_id, result })`; no reply → `timeout`. The webview handler is registered once at app level (`src/companion/linkBridge.ts`) and must not depend on `requestAnimationFrame` (a hidden window gets none).
- **The workspace focus record** (`companionFocus`, frontend, per workspace id): `"terminal" | "prompt"`, default `"terminal"`. Written by real focus (a `focusin` inside the center-stage workspace's terminal or Prompt editor, from the existing capture-phase handler that feeds `deriveFocusHalf`) and by the link (`focus_workspace` → terminal, `deliver_text` → prompt). ⚠️ **Never derived from `document.activeElement`**: there is one global focus and background workspaces are `inert`, so it cannot answer for a background workspace.
- **`focus.panel`**: `picker` while the picker is open; else the center-stage workspace's focus record (`prompt` / `terminal`); `other` when the center stage has none (no workspace open, or a non-terminal/non-Prompt surface took real focus). `claudesk_active` = the main window's `WindowEvent::Focused`. Sent on every change.
- **The snapshot publisher:** the webview pushes `workspaces` (ordered tiles + names + `agent` + `commands`) and `focus` to Rust with `invoke("companion_publish", …)` whenever they change (debounced to one frame-independent 50 ms tick); Rust forwards to the connected phone and keeps the last copy for the next connect. `status` comes straight from `status_broadcaster` (a 4th subscriber) plus the `workspace_status_snapshot` read on connect, so it never depends on the webview.

## §G. Claudesk surfaces

- **App menu → "Pair Phone…"** with **⌘⇧M** ("mobile"). ⚙️ **WP1 (operator decision A):** Terminal's text Service "Open man Page in Terminal" is also bound to ⌘⇧M, the same class as ⌘⇧A / ⌘⇧F / ⌘⇧L, which Claudesk ships beside same-chord Services; kept. WP6.5 tries it on the installed build with text selected. Per `arch/app-menu.md`, the accelerator is **display-only** in the native menu; the real binding is a capture-phase chord registered in `chordRegistry.ts` (the ⌘⇧N pattern). ⌘⇧M is free of app, CM6 and system hotkeys (checked 2026-12-18) and shares its chord only with a Terminal text Service (above); WP6.5 tries the real keystroke on the installed build. It opens the **Phone sheet**.
- **The Phone sheet** (one surface, the `.picker-dialog-layer` portal pattern): the link switch (on/off); when unpaired, the QR (SVG from `qrcodegen`, rendered in Rust, so the one-time code never sits in a frontend store) with its 120 s countdown and the addresses it carries; when paired, the phone's label, paired date, **Unpair**; the **trusted networks** list: the current network with a per-network **Trust** switch (default off, no confirm), and previously seen ones; any listener error in plain words (port taken, no tailnet address). **When the link key is unreadable** (§C read outcomes): "Claudesk could not read the link key (<plain reason>)", with **Try again** and **Reset link key** (confirms, naming that the phone must pair again); the QR and the paired details are not shown in that state. The waiting-for-unlock case says so ("waiting for the keychain to unlock") and offers only Reset.
- **The connected indicator:** a small phone glyph at the trailing end of the filmstrip (beside the analytics button), present **only while the link is on**: lit while the phone is connected, dim while listening with no phone. Click → the Phone sheet. Absent with the link off (Core Principle 7).
- **The pairing confirm** is a modal on the Phone sheet ("Pair this phone? <label>", Confirm / Cancel, Cancel focused).

## §H. Guards and verification shape

- **Security tests (Rust, real TLS on loopback in `cargo test`):** no client certificate → refused; wrong certificate → refused; the **right certificate presented without its key** (a hand-built `CertificateVerify` from another key) → refused; unpinned certificate outside pairing mode → refused; in pairing mode a wrong code → closed and the code consumed; an expired code → refused; a second `pair` with a used code → refused; a non-`pair` message on a pairing connection → closed. Each mutation-proven.
- **"Nothing listens" tests:** link off → no listener at all; untrusted network → only the tailnet listener; network change → the Wi-Fi listener closes. Checked at the end with `lsof -nP -iTCP -sTCP:LISTEN` against the running dev app.
- **Secrets-out-of-logs guard:** a test drives a pairing, a `deliver_text` and a status burst through the real server with the log captured, and asserts no address, fingerprint, code, label or delivered text appears in it (counts and message types only).
- **Webview routing tests:** jsdom tests drive `linkBridge.ts` against the real draft/Prompt/clear/send functions (`mockIPC`), including a **background** workspace (not center stage) for `deliver_text`, `keys` (prompt and terminal) and `send_prompt`.
- **OFF invariant:** with the link off the app is behaviourally unchanged; the existing chords (incl. everything the phone sends over Bluetooth HID) keep their tests green. The workflow-gate OFF pin gains no arm (the link is core-tier; `session_restore` reads the gate through the same funnel as the button).
- **`sync_commands_do_not_block.rs`** covers the new commands (`companion_reply`, `companion_publish` are sync and must not block; the link's waits live on the tokio runtime).
- ⚙️ **WP1 probe results (2026-12-18): all four held where observable** (`wbs.md` → "Probe outcomes"). Not observed, each owned by a WP6 task: the application-firewall prompt (the firewall is off on the dev Mac; WP6.5), the Local Network behaviour of the Developer-ID-signed build with the phone on Wi-Fi (the probe used an ad-hoc spike and a Mac client; WP6.5), ⌘⇧M with text selected (WP6.5). Observed: tailnet + Wi-Fi bind and reach with no Local Network prompt; P-256 interop with OpenSSL 3.6 / 4.1 and LibreSSL 3.3; the Keychain read is prompt-free across a re-signed rebuild; the webview handles a backend event while hidden (196 s) and while the screen is locked, with no rAF. The phone's own handshake moved to WP3.7.
- **Probes before the build (first WP):** (1) bind on the tailnet `utun` address and on the Wi-Fi address from an installed-shape build, with the application firewall on, and accept a connection from another device with no Local Network prompt; (2) the Keychain item from a Developer-ID-signed `tauri build`, surviving an update with no prompt; (3) a hidden window and a locked screen still deliver `companion-request` to the webview and the CM6/draft write lands; (4) a P-256 client certificate from Python's `ssl` (or `openssl s_client`) completes the handshake against the pinned verifier, as a stand-in for Android's TLS stack.
- **Acceptance** needs an installed build (Keychain, firewall, TCC and the GUI launch differ from `tauri:dev`), plus the phone app against Claudesk for the conformance criterion.
