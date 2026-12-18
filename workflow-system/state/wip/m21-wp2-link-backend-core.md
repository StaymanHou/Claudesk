---
drive_mode: autopilot
---

# Feature: M21 WP2 — companion link backend core (keys, pinned verifier, pairing, tailnet listener, read side)

**Workflow:** feature
**State:** plan (complete)
**Created:** 2026-12-18
**Entry:** spec (complex feature — new data file `link.json`, new Tauri commands, a new inbound network listener)

## Problem Statement
Claudesk has no way for the operator's paired phone to reach it. WP2 builds the Rust half of the companion link (`src-tauri/src/companion_link/`) that lets a phone **pair and see** Claudesk over a pinned mutual-TLS link on the tailnet address: the key store, the pinned verifier, the pairing bootstrap, the listener, and the read-side stream (`hello` / `workspaces` / `status` / `focus`). It also builds a stand-in phone that drives it. No phone → Claudesk command and no UI yet (WP3/WP4); no Wi-Fi listener (WP5).

Design authority: `workflow-system/product/arch/companion-link.md` §B (tailnet half), §C, §D, §E, §F (status + snapshot half), §H. Task list: `wbs.md` WP2 2.1–2.9. Where this spec and the arch differ, the arch wins and the spec is corrected.

## User Stories
- As the operator, I want the link **off with nothing bound** until I turn it on and pair, so that Claudesk's first inbound listener costs me nothing when I don't use it.
- As the operator, I want a phone to pair only with a one-time code **I** showed and a confirm **I** clicked, so that no other device on the ~27-device tailnet can become my keyboard.
- As the phone (and its stand-in), I want `hello`, the `workspaces` snapshot, `focus` and live `status` over the link, so that its tiles can mirror the filmstrip.
- As the WP3 implementer, I want Tauri commands for the link state, enable, pairing open/confirm/cancel, unpair, and key retry/reset, so that the Phone sheet talks to a real, tested backend.

## Acceptance Criteria
**Off / listening (§B)**
- AC-1 With `link.enabled = false` (the default, and the state after a corrupt/unknown-version `link.json`), the app binds **no** companion socket at all.
- AC-2 The listener exists iff `enabled ∧ (paired ∨ pairing open) ∧ key readable`, and binds **only** the `100.64.0.0/10` address of a `utun*` interface on the identity's port (47823 prod / 47824 dev, stored in `link.json`). Never `0.0.0.0` / `::`. It re-binds within one 5 s poll when the tailnet address appears or disappears. A taken port or no tailnet address is reported in `companion_link_state` in plain words (no auto-pick).

**Keys and store (§C)**
- AC-3 `KeyStore` has a Keychain impl (prod identifier) and a `0600` file impl (dev identifier), chosen from the running identifier (the `script_basename` single-source pattern), not `cfg(debug_assertions)`.
- AC-4 Reads run with user interaction disabled and return `Found` / `NotFound` / `Unreadable { code }`. Only `NotFound` leads to generating a key (at the first pairing). `Unreadable` leaves the stored item byte-identical and binds no listener. `errSecInteractionNotAllowed` is retried on the 5 s poll; any other code only on enable, pairing open, or `companion_key_retry`.
- AC-5 Rotation (unpair, `companion_key_reset`) is delete-or-advance: delete the item, and if the delete is refused, advance `link.json`'s `key_generation` (account `link-key-<generation>`). Rotation also deletes the phone pin.
- AC-6 Claudesk's certificate is ECDSA **P-256** / SHA-256, self-signed, from `KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)`. A test asserts the curve.

**Verifier and pairing (§D)**
- AC-7 TLS 1.3 only, client auth mandatory, `ring` provider built in one constructor with a scoped `#[allow(deprecated)]`. `verify_client_cert` matches the pinned SHA-256 in constant time. `verify_tls13_signature` delegates to the provider's real check.
- AC-8 Pairing: a 128-bit CSPRNG code in Crockford base32, single use, consumed by **any** `pair` attempt, expiring 120 s after it is shown. While pairing is open an unpinned certificate is admitted (still signature-checked) as a `Pairing` connection whose only accepted message is `pair` within 10 s. A right code → a pending confirm surfaced to the UI. Confirm pins the certificate, writes `link.json`, answers `result { ok: true }`, and continues the **same** connection as authenticated (`hello` + `workspaces` + `focus` follow). Cancel or expiry → `result { ok: false, error: { code: "pairing_declined" } }` and close. Re-pairing replaces the pin and disconnects the old phone.
- AC-9 Outside pairing, an unpinned certificate and a missing certificate both fail the handshake.

**Protocol and server (§E, §F read half)**
- AC-10 NDJSON, `snake_case` DTOs, unknown fields ignored, a line over 64 KiB closes the connection, one live connection (a new authenticated one replaces the old), requests handled in order, ping/pong 10 s / 25 s, `result.error` as `{ code, message }`. A request whose handler is not built yet (all phone → Claudesk commands other than `ping` and `unpair`) answers `bad_request` with a plain "not supported yet" message. It is never silently dropped (`[PRIOR: a-silent-non-action-must-not-read-as-done]`).
- AC-11 `hello { protocol: 1, claudesk_version, identity }`. `status` comes from a Rust-side subscriber to the existing `workspace-status` broadcast, using the `display_state` funnel and wire strings, plus a `workspace_status_snapshot` read on connect. It does not depend on the webview. `companion_publish` (sync, non-blocking) stores the latest `workspaces` / `focus` and forwards them to the connected phone, and they are re-sent on connect.
- AC-12 `unpair {}` over the link has the same effect as `companion_unpair` and is answered with `result` before the close.

**Commands for WP3 (2.7)**
- AC-13 `companion_link_state`, `companion_set_enabled`, `companion_pairing_open` (QR SVG from `qrcodegen` + expiry, **never** the raw code), `companion_pairing_confirm` / `_cancel`, `companion_unpair`, `companion_key_retry`, `companion_key_reset`, and an event for connected/disconnected, pairing requests and state changes. Every sync command passes `sync_commands_do_not_block.rs`.

**Stand-in phone and tests (2.8, 2.9)**
- AC-14 `tooling/companion-client/` (Python, dev-only, P-256 key, `ssl`): `pair <uri>` and `watch`. It is the live-check driver.
- AC-15 Tests over **real TLS on loopback** cover every case in WBS 2.9 (no cert, wrong cert, right cert without its key, unpinned outside pairing, wrong / expired / reused code, a non-`pair` message on a pairing connection, a second connection replacing the first, the 64 KiB cap, link off → nothing bound, the captured-log secrets guard), plus the WP1 additions (P-256 curve, a failed read leaving the item untouched with nothing bound, Try again → Found, Reset with the delete refused advancing the generation). Each guard is mutation-proven individually, with the mutation in executable code.
- AC-16 `pnpm verify:auto` is green.
- AC-17 Live, on `pnpm tauri:dev` (dev identity, port 47824): the stand-in pairs from a `companion_pairing_open` URI (with the confirm driven through `companion_pairing_confirm`) and `watch` prints `hello`, a `workspaces` snapshot and live `status` changes. `lsof -nP -iTCP -sTCP:LISTEN` shows the dev app on the tailnet address only while the link is on, and nothing once it is off.

## Out of Scope
- Every UI surface: the Phone sheet, the QR rendering in the webview, ⌘⇧M, the indicator, the focus record and the webview publisher (WP3). WP2's `companion_publish` is exercised by tests and by a hand-driven invoke.
- Phone → Claudesk commands other than `ping` / `unpair`: `focus_workspace`, `deliver_text`, `send_prompt`, `run_command`, `scroll`, `keys`, `new_workspace`, `picker`, `activate`, and the `companion-request` bridge (WP4).
- The Wi-Fi listener, network identity and the trusted-network list (WP5). `link.json` carries `trusted_networks: []` for forward-compatibility.
- The real phone's handshake (WP3.7) and any installed-build check (WP6).
- Bonjour (never in v1).

## Technical Constraints
- **Crates (WP1 = the completed probe):** `rustls` 0.23 (lock 0.23.42), `tokio-rustls` 0.26, `security-framework` 3.x and `subtle` are already in the lock transitively and become direct. `rcgen` 0.14 and `qrcodegen` are new direct deps. CSPRNG via `getrandom` (in the lock) or `ring::rand`. Crockford base32 is a small hand-rolled encoder or `data-encoding` (already in the lock transitively), decided at plan. A dependency spike lives **outside** the repo.
- **Runtime:** the accept loop and per-connection tasks run on Tauri's tokio runtime (`tauri::async_runtime`). No `std::thread::sleep` and no lock held across a main-thread marshal in a `#[command]`. The 5 s poll is its own thread or tokio task.
- **Status source:** the existing `workspace-status` event and `status_broadcaster::display_state`. The tray already consumes the emitted event Rust-side (`tray/commands.rs`: `app.listen(STATUS_EVENT, …)`); reuse that pattern rather than adding a channel to the broadcaster.
- **Identity:** `hook_install::commands::script_basename`'s identifier-derived single source is the pattern for prod/dev (KeyStore impl, default port, `hello.identity`).
- **Public repo:** no tailnet address, fingerprint, code or phone label in any committed file, fixture or WIP evidence. Logs carry counts and message types only.
- **Errors:** `thiserror` typed errors, no `unwrap()` outside tests.
- **Gate:** `pnpm verify:auto`; mutation-prove each guard individually (`docs/lessons/source-text-guards.md`). A security property is tested over real TLS on loopback, never against a stubbed verifier. The KeyStore read-outcome tests may use a fake `KeyStore`, since they test the store/listener logic and not TLS.
- **Priors:** `[PRIOR: guard-the-trust-boundary-not-each-action]` (the effort goes into the verifier and pairing tests), `[PRIOR: gate-substrate-dependent-feature-class-behind-default-off-opt-in]` (default off, nothing bound), `[PRIOR: a-silent-non-action-must-not-read-as-done]` (a listener that cannot start, and an unsupported request, each say so), `[PRIOR: confirm-before-an-irreversible-loss]` (unpair/reset confirm in WP3's UI; the backend commands themselves do not prompt). All four agree with the arch and the WBS.

## Open Questions
- (none blocking) The plan picks the Crockford base32 source and whether the 5 s poll is a thread or a tokio interval.

## Elicitation
**Asked:** none. The arch (designed and revised 2026-12-18) and the WBS settle every problem-definition decision, and WP1 resolved the platform unknowns.

**Assumed:**
- WP2 phone → Claudesk commands other than `ping`/`unpair` answer `bad_request` "not supported yet" until WP4, rather than being left unhandled.
- WP2's live check confirms the pairing through `companion_pairing_confirm` (invoked via the MCP bridge or a test), since the confirm modal is WP3.
- The stand-in creates its P-256 key and self-signed certificate with the `openssl` CLI and uses only Python's stdlib `ssl`. No `cryptography` package is needed.
- `link.json` is written atomically (temp + rename), like the other app-data files.
- The `workspaces` snapshot is empty until WP3's publisher exists; WP2's live check publishes one by hand to prove the forward path.

## Work Tree

**Plan notes (2026-12-18):** wbs.md already in context (loaded by feature-spec). The backlog has no `high` item in this area; the only high item is the upstream mccc half of the deleted-export gate. No third-party service: the crates were proven by WP1 (the completed probe WP). Each phase lands green under `pnpm verify:auto`. Phases 1–2 are pure Rust plus `cargo test` over real TLS on loopback; Phase 3 wires the app and runs the live check.

- [ ] Phase 1: Security core: `link.json`, `KeyStore`, certificate, pinned verifier  <!-- status: in-progress -->
  **Observable outcomes:**
  - CLI: `cargo test --manifest-path src-tauri/Cargo.toml companion_link::` exits 0, and the run lists (by name) tests for: P-256 curve of the generated certificate; `link.json` tolerant read (corrupt → off+unpaired with a reason; unknown version → same; absent `key_generation` → 0); atomic write round-trip; KeyStore `Unreadable` leaves the item byte-identical; delete-refused rotation advances `key_generation` and the next key is written under `link-key-<n>`; identity → impl/port selection (prod → Keychain/47823, dev → file/47824).
  - CLI: loopback TLS tests (real `tokio-rustls` server with `PinnedClientVerifier`, client from `rustls`) list by name and pass: no client cert → handshake refused; unpinned cert → refused; pinned cert with a CertificateVerify from another key → refused; pinned cert with its key → accepted; TLS 1.2-only client → refused; pairing-mode verifier admits an unpinned cert and reports its fingerprint.
  - CLI: each security guard above is mutation-proven individually (a mutant of the verifier's fingerprint compare, of `verify_tls13_signature` returning `assertion()`, of `generate_for` → `generate()`, and of the `Unreadable` arm regenerating each turn exactly its test red), with the mutation landed in executable code and restored by `cp` + `shasum`.
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - none
  - [ ] P1.1 Cargo: make `rustls` (`ring` feature, no default aws-lc), `tokio-rustls`, `security-framework`, `subtle`, `getrandom`, `data-encoding`, `sha2` direct; add `rcgen` 0.14 (ring backend) and `qrcodegen`. Check `Cargo.lock` adds only `rcgen`/`qrcodegen` (+ their own deps) and no second crypto backend (`aws-lc-*`).  <!-- status: NOT-STARTED -->
  - [ ] P1.2 `companion_link/mod.rs` skeleton (`tls`, `pairing`, `store`, `net`, `server`, `protocol`, `identity`, `error` via `thiserror`); `identity`: prod/dev from the identifier via `hook_install`'s `is_dev_identity` (default port, KeyStore impl, `hello.identity`).  <!-- status: NOT-STARTED -->
  - [ ] P1.3 `store`: `LinkFile` serde (`enabled`, `port`, `key_generation`, `phone`, `trusted_networks`, `version`), tolerant read returning `(LinkFile, Option<ResetReason>)`, atomic write (temp + rename, `0600`).  <!-- status: NOT-STARTED -->
  - [ ] P1.4 `store::KeyStore` trait (`read`, `write`, `delete` → `Found/NotFound/Unreadable{code}` / `Ok/Refused{code}`), `KeychainKeyStore` (generic password, service `<identifier>.companion-link`, account `link-key-<generation>`, interaction disabled) and `FileKeyStore` (`0600`, file name by generation); `rotate()` = delete-or-advance. A `FakeKeyStore` for tests.  <!-- status: NOT-STARTED -->
  - [ ] P1.5 `tls`: `generate_identity()` via `generate_for(&PKCS_ECDSA_P256_SHA256)` (CN `Claudesk <identity>`, returns cert DER + PKCS#8 key + SHA-256 fp); `provider()` the ONE `#[allow(deprecated)]` ring constructor with the decision-A comment; `PinnedClientVerifier` (mode `Strict { pin } | Pairing { pin: Option }`, constant-time compare via `subtle`, delegated TLS 1.3 signature check, TLS 1.3 only, mandatory auth, empty root hints), recording the presented fingerprint for the server.  <!-- status: NOT-STARTED -->
  - [ ] P1.6 Tests for everything in the outcomes, over real TLS on loopback for the verifier cases; mutation-prove each.  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

- [ ] Phase 2: Pairing, protocol, server, tailnet listener lifecycle  <!-- status: NOT-STARTED; depends on Phase 1 -->
  **Observable outcomes:**
  - CLI: `cargo test … companion_link::` lists and passes (real TLS on loopback, an in-test server on an ephemeral `127.0.0.1` port): wrong code → `result{ok:false}` + close, and the same code then refused (consumed); expired code (injected clock) → refused; reused code after a successful pair → refused; non-`pair` first message on a pairing connection → close; no `pair` within 10 s (injected short deadline) → close; right code → pending confirm, confirm → `result{ok:true}` then `hello` on the same connection with the fingerprint pinned in the written `link.json`; cancel → `pairing_declined`; a second authenticated connection → the first is closed; a 64 KiB + 1 line → close; an unsupported request → `result{ok:false,error:{code:"bad_request"}}`; ping → pong; 25 s silence (injected) → drop; `unpair{}` → `result` then close, pin gone and key rotated.
  - CLI: listener-lifecycle tests: the bind decision (`enabled ∧ (paired ∨ pairing) ∧ key readable`) as a table test, including `Unreadable` → nothing bound; the tailnet finder picks only a `100.64.0.0/10` address on a `utun*` name from captured `getifaddrs`-shaped input (placeholder addresses) and never returns `0.0.0.0`/`::`; a taken port → a plain-words error naming the port.
  - CLI: each guard mutation-proven individually (code-consumed-on-wrong, expiry, the 64 KiB cap, the `Pairing`-only-accepts-`pair` rule, the bind condition's `key readable` term).
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - none
  - [ ] P2.1 `pairing`: code (128-bit `getrandom`, Crockford base32 via `data-encoding` with the Crockford alphabet), `PairingSession { code, shown_at, consumed, pending: Option<PendingConfirm> }`, constant-time compare, 120 s expiry and the 10 s first-message deadline behind an injectable clock; confirm/cancel; replace-on-repair; unpair/reset → `store::rotate` + delete pin.  <!-- status: NOT-STARTED -->
  - [ ] P2.2 `protocol`: serde DTOs for every §E message (incoming requests parsed by `type`, unknown fields ignored, the WP4 commands parsed but answered `bad_request` "not supported yet"), `ErrorCode` enum with the §E codes, `result`, `hello`, `workspaces`, `status`, `focus`, `ping`/`pong`; NDJSON line reader with the 64 KiB cap.  <!-- status: NOT-STARTED -->
  - [ ] P2.3 `server`: `LinkServer` on `tauri::async_runtime` (tokio): accept → TLS (verifier mode from the current state) → per-connection task; one live connection (new replaces old); in-order request handling; ping every 10 s / drop after 25 s; the pairing-connection path; an outbound channel so later pushes (`status`, `workspaces`, `focus`) reach the live connection. No address/fingerprint/code/label in any log line.  <!-- status: NOT-STARTED -->
  - [ ] P2.4 `net` (tailnet half): `tailnet_addr()` from `getifaddrs` (pure filter fn + thin libc wrapper); the `LinkController` that owns state (`LinkFile`, key read outcome, pairing, listener handle) and applies the bind decision; the 5 s poll (a tokio interval) that re-evaluates the tailnet address and retries an `errSecInteractionNotAllowed` read.  <!-- status: NOT-STARTED -->
  - [ ] P2.5 Tests for everything in the outcomes; mutation-prove each.  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

- [ ] Phase 3: Read side, Tauri commands, app wiring, stand-in phone, live check  <!-- status: NOT-STARTED; depends on Phase 2 -->
  **Observable outcomes:**
  - CLI: `cargo test` lists and passes: `hello` carries `protocol:1`, `claudesk_version`, `identity`; on connect the phone receives `status` for every row of `workspace_status_snapshot` and the last published `workspaces` + `focus`; a `WorkspaceStatusUpdate` fed through the Rust-side `STATUS_EVENT` subscriber arrives as `status{display_state}` using the `display_state` funnel (a held verify-human overlay → `awaiting_input`); `companion_publish` forwards to the live connection and replaces the stored copy; the **secrets-out-of-logs** test drives a pairing, a publish and a status burst through the real server with stderr captured and finds no address, fingerprint, code, label or workspace name in it (with a positive control proving the capture sees a planted line).
  - CLI: `cargo test --test sync_commands_do_not_block` exits 0 with every new `companion_*` command classified (sync ones scanned; async ones in `ASYNC_COMMANDS` with a reason).
  - CLI (state-changing, dev identity only): with `pnpm tauri:dev` running, `lsof -nP -iTCP -sTCP:LISTEN -a -p <dev PID>` shows **no** companion socket at launch; after `companion_set_enabled(true)` + `companion_pairing_open` (invoked via the tauri MCP bridge), exactly one listener on the tailnet address port 47824; `python3 tooling/companion-client/client.py pair '<uri>'` then `companion_pairing_confirm` → the client prints `result ok` and `hello` with `identity: "dev"`; `client.py watch` prints a `workspaces` snapshot after a hand-driven `companion_publish`, and a `status` line when a scratch workspace's status changes; after `companion_set_enabled(false)`, `lsof` shows no companion socket. The dev `link.json` + dev key file are removed afterwards (declared state change, dev app-data only).
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - "Unsupported requests answer `bad_request` 'not supported yet' until WP4" (spec assumption) in action: the stand-in sends `deliver_text` and prints the reply. Now that you see it, still what you want?
  - [ ] P3.1 Read side: `hello` on authenticate; the Rust `STATUS_EVENT` listener (the tray pattern) that maps each `WorkspaceStatusUpdate` through `display_state` to a `status` push; the snapshot replay on connect via the registry's snapshot read; `companion_publish` storing + forwarding `workspaces`/`focus`.  <!-- status: NOT-STARTED -->
  - [ ] P3.2 `commands.rs`: `companion_link_state` (enabled, paired label/date, listening address count, key state incl. waiting-for-unlock, last error in plain words, reset reason), `companion_set_enabled`, `companion_pairing_open` (QR SVG via `qrcodegen` of `claudesk-companion://pair?v=1&ts=…&fp=…&code=…` + expiry; the URI itself returned only under the dev identity for the stand-in, never logged), `companion_pairing_confirm`/`_cancel`, `companion_unpair`, `companion_key_retry`, `companion_key_reset`, `companion_publish`; the `companion-link-state` event on every change. Register in `lib.rs` (`.manage` + `.setup` start of the controller + `generate_handler!`).  <!-- status: NOT-STARTED -->
  - [ ] P3.3 Update `sync_commands_do_not_block.rs` (`ASYNC_COMMANDS` entries with reasons where async).  <!-- status: NOT-STARTED -->
  - [ ] P3.4 `tooling/companion-client/` (Python stdlib + `openssl` CLI; key/cert in a dev-only state dir outside the repo, default under the scratchpad or `~/.cache`): `pair <uri>` (parse URI, connect, pin `fp`, send `pair`, print replies), `watch` (connect pinned, print each line with fingerprints/addresses elided), `send <json>` (raw request, for the alignment check and WP4). README with usage.  <!-- status: NOT-STARTED -->
  - [ ] P3.5 Tests for the read side, the secrets guard and the commands; mutation-prove each (the `display_state` funnel vs raw `state`, the snapshot replay, the log guard's positive control).  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

## Current Node
- **Path:** Feature > Phase 1 > P1.1
- **Active scope:** P1.1 (first task)
- **Blocked:** none
- **Unvisited:** Phase 2, Phase 3, ship, review-quality, finalize
- **Open discoveries:** none

## Discoveries
- [SURFACED-2026-12-18] feature-spec — design-priors.md exceeds size guard (448 lines); read its headings only (the four priors that govern WP2 are already applied in wbs.md and the arch).
