---
drive_mode: autopilot
---

# Feature: M21 WP2 — companion link backend core (keys, pinned verifier, pairing, tailnet listener, read side)

**Workflow:** feature
**State:** Completed 2026-12-18 (finalize)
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

**Phase 3 build notes (2026-12-18):** `read_side` (status through `display_state`, the published `workspaces`/`focus` copies, the connect replay), `log` (THE log funnel + a test capture), `commands` (10 sync commands, the QR as SVG, the pairing URI, `install` from `.setup()`: controller + the Rust-side `workspace-status` subscriber + the 5 s poll spawned in `async move`), `tooling/companion-client/` (stand-in phone, stdlib + openssl, state outside the repo). All 146 per-item dead-code allows REMOVED; what rustc then reported dead was deleted (5 WP4-only `ErrorCode` variants, two `kind()` loggers, `PairingView.code`, `PairingWindow::code`) or test-gated (`server()`, `listen_addr()`, `KeyStoreKind`). 72 `companion_link::` tests ×3 green; 7 read-side/log mutants KILLED; `sync_commands_do_not_block` green AND positive-controlled (a planted `thread::sleep` in `companion_link_state` is caught by name, restored byte-exact); `stale_dead_code_allows -- --ignored` green.

**Phase 2 build notes (2026-12-18):** modules `protocol`, `pairing`, `net`, `server`, `controller` (the one owner of `link.json`, the key state, the sheet state and the listener; the server reaches it through `LinkHooks`). 62 `companion_link::` tests (24 controller tests over real TLS on loopback through the real controller with a `FakeKeyStore` + temp dir), stable over 8 runs. 16 mutants all KILLED (byte-exact restore, `shasum -c` clean). ⚠️ The first run left 4 survivors, 2 of them real holes: (1) the test helper returned `None` for EOF AND for 2 s of silence, so every "closed" assertion also passed on an open-but-quiet connection; the replace-without-close mutant survived that way. Now `read()` returns `Closed | Silent | Msg` and every closed assertion requires `Closed`. (2) no test sent a line that never ends, the case the across-chunk cap check exists for (memory DoS); added. The other 2 were wrong expectations: expiry and the newline-chunk cap each have a second guard at the server level, so only their unit tests can see them. Un-wired Phase 2 items carry the same per-item allows (retired in Phase 3).

**Phase 1 build notes (2026-12-18):** 26 tests in `companion_link::` (identity, `link.json`, KeyStore read outcomes/rotation, P-256, 8 loopback-TLS verifier cases). 10 mutants (verifier any-cert, unchecked TLS 1.3 signature, P-384 key, presence-only pin compare, optional client auth, TLS 1.2 allowed, unreadable-regenerates, refused-delete-not-advancing, unknown-version accepted, file read error as not-found) each KILLED by its named test, landed in executable code, restored by byte compare. The loopback helper distinguishes a refused handshake from one that completed without a client certificate (else the optional-client-auth mutant was equivalent). Un-wired Phase 1 items carry per-item `#[allow(dead_code)]` + a comment naming Phase 3, the repo's rule (`workflow_install/mod.rs`: never a module-wide allow); Phase 3 has an outcome that retires them. Crate set: only `rcgen` + `qrcodegen` (and rcgen's lock-only optional deps, not built) added; no `aws-lc`.

**Plan notes (2026-12-18):** wbs.md already in context (loaded by feature-spec). The backlog has no `high` item in this area; the only high item is the upstream mccc half of the deleted-export gate. No third-party service: the crates were proven by WP1 (the completed probe WP). Each phase lands green under `pnpm verify:auto`. Phases 1–2 are pure Rust plus `cargo test` over real TLS on loopback; Phase 3 wires the app and runs the live check.

- [x] Phase 1: Security core: `link.json`, `KeyStore`, certificate, pinned verifier  <!-- status: done -->
  **Observable outcomes:**
  - CLI: `cargo test --manifest-path src-tauri/Cargo.toml companion_link::` exits 0, and the run lists (by name) tests for: P-256 curve of the generated certificate; `link.json` tolerant read (corrupt → off+unpaired with a reason; unknown version → same; absent `key_generation` → 0); atomic write round-trip; KeyStore `Unreadable` leaves the item byte-identical; delete-refused rotation advances `key_generation` and the next key is written under `link-key-<n>`; identity → impl/port selection (prod → Keychain/47823, dev → file/47824).
  - CLI: loopback TLS tests (real `tokio-rustls` server with `PinnedClientVerifier`, client from `rustls`) list by name and pass: no client cert → handshake refused; unpinned cert → refused; pinned cert with a CertificateVerify from another key → refused; pinned cert with its key → accepted; TLS 1.2-only client → refused; pairing-mode verifier admits an unpinned cert and reports its fingerprint.
  - CLI: each security guard above is mutation-proven individually (a mutant of the verifier's fingerprint compare, of `verify_tls13_signature` returning `assertion()`, of `generate_for` → `generate()`, and of the `Unreadable` arm regenerating each turn exactly its test red), with the mutation landed in executable code and restored by `cp` + `shasum`.
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - none
  - [x] P1.1 Cargo: make `rustls` (`ring` feature, no default aws-lc), `tokio-rustls`, `security-framework`, `subtle`, `getrandom`, `data-encoding`, `sha2` direct; add `rcgen` 0.14 (ring backend) and `qrcodegen`. Check `Cargo.lock` adds only `rcgen`/`qrcodegen` (+ their own deps) and no second crypto backend (`aws-lc-*`).  <!-- status: done -->
  - [x] P1.2 `companion_link/mod.rs` skeleton (`tls`, `pairing`, `store`, `net`, `server`, `protocol`, `identity`, `error` via `thiserror`); `identity`: prod/dev from the identifier via `hook_install`'s `is_dev_identity` (default port, KeyStore impl, `hello.identity`).  <!-- status: done -->
  - [x] P1.3 `store`: `LinkFile` serde (`enabled`, `port`, `key_generation`, `phone`, `trusted_networks`, `version`), tolerant read returning `(LinkFile, Option<ResetReason>)`, atomic write (temp + rename, `0600`).  <!-- status: done -->
  - [x] P1.4 `store::KeyStore` trait (`read`, `write`, `delete` → `Found/NotFound/Unreadable{code}` / `Ok/Refused{code}`), `KeychainKeyStore` (generic password, service `<identifier>.companion-link`, account `link-key-<generation>`, interaction disabled) and `FileKeyStore` (`0600`, file name by generation); `rotate()` = delete-or-advance. A `FakeKeyStore` for tests.  <!-- status: done -->
  - [x] P1.5 `tls`: `generate_identity()` via `generate_for(&PKCS_ECDSA_P256_SHA256)` (CN `Claudesk <identity>`, returns cert DER + PKCS#8 key + SHA-256 fp); `provider()` the ONE `#[allow(deprecated)]` ring constructor with the decision-A comment; `PinnedClientVerifier` (mode `Strict { pin } | Pairing { pin: Option }`, constant-time compare via `subtle`, delegated TLS 1.3 signature check, TLS 1.3 only, mandatory auth, empty root hints), recording the presented fingerprint for the server.  <!-- status: done -->
  - [x] P1.6 Tests for everything in the outcomes, over real TLS on loopback for the verifier cases; mutation-prove each.  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (65 s): eslint 0 errors (1 pre-existing warning, `XtermPane.tsx`, untouched); prettier, `tsc`, `check:link` green; vitest `Tests 4440 passed (4440)`; `cargo fmt --check` + `cargo clippy --all-targets -D warnings` green; `cargo test` 1755 passed, 0 failed, incl. the 26 `companion_link::` tests.
    — evidence: the 10 Phase 1 mutants KILLED (build notes above), `mutate.py` with byte-exact restore.
  - [x] verify-self  <!-- status: done -->
    - [x] O1 26 `companion_link::` tests, bodies read against the outcome — evidence: `cargo test … companion_link::` → EXIT=0, "26 passed; 0 failed" (limit: `link-key-<n>` proven via `account_name` + the fake store, not a real Keychain account; see the Discoveries note)
    - [x] O2 8 loopback-TLS verifier cases, verdict from the server-side accept — evidence: same run, all 8 `tls::tests` ok
    - [x] O3 10 mutants KILLED, landed in code, files byte-identical after (`shasum -c` 4× OK, `git diff --stat` unchanged) — evidence: `mutate.py … p1_mutants.json` → "ALL KILLED" (M3 and M7 each also redden one sibling test, by construction)
    - [x] O4 `pnpm verify:auto` re-run — evidence: EXIT=0 (62 s), vitest 4440 passed, cargo 1755 passed / 0 failed
    No integration boundary: the phase adds an isolated new module (`lib.rs` gains only its `mod` line).
  - [x] verify-human  <!-- status: done --> — zero admissible leaves (F11)
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (`runtimes.md` `pnpm verify:auto` Last 65s)
    — evidence: added `pinned_phone_stays_pinned_while_pairing_is_open` (the paired phone is not demoted to a pairing-only connection while the sheet is open), KILLED by the pairing-before-pin order-swap mutant; every other verified behaviour already had a mutation-proven test (no duplicates). `pnpm verify:auto` → EXIT=0 (64 s), vitest 4440 passed, cargo 1756 passed / 0 failed.

- [x] Phase 2: Pairing, protocol, server, tailnet listener lifecycle  <!-- status: done -->
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — the phone side adopted all 11 protocol deltas and is building its pairing WP against this listener (message 2026-12-18).
  - Requirements unchanged: yes — one addition, `hello.lan` (delta 12), lands at WP5 with the Wi-Fi listener; Phase 2's `hello` omits it. The phone side relies on in-order request handling (P2.3 already requires it).
  - Solution still feasible: yes — Phase 1's verifier, pin policy and loopback harness are the substrate P2.3 builds on.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: `cargo test … companion_link::` lists and passes (real TLS on loopback, an in-test server on an ephemeral `127.0.0.1` port): wrong code → `result{ok:false}` + close, and the same code then refused (consumed); expired code (injected clock) → refused; reused code after a successful pair → refused; non-`pair` first message on a pairing connection → close; no `pair` within 10 s (injected short deadline) → close; right code → pending confirm, confirm → `result{ok:true}` then `hello` on the same connection with the fingerprint pinned in the written `link.json`; cancel → `pairing_declined`; a second authenticated connection → the first is closed; a 64 KiB + 1 line → close; an unsupported request → `result{ok:false,error:{code:"bad_request"}}`; ping → pong; 25 s silence (injected) → drop; `unpair{}` → `result` then close, pin gone and key rotated.
  - CLI: listener-lifecycle tests: the bind decision (`enabled ∧ (paired ∨ pairing) ∧ key readable`) as a table test, including `Unreadable` → nothing bound; the tailnet finder picks only a `100.64.0.0/10` address on a `utun*` name from captured `getifaddrs`-shaped input (placeholder addresses) and never returns `0.0.0.0`/`::`; a taken port → a plain-words error naming the port.
  - CLI: each guard mutation-proven individually (code-consumed-on-wrong, expiry, the 64 KiB cap, the `Pairing`-only-accepts-`pair` rule, the bind condition's `key readable` term).
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - none
  - [x] P2.1 `pairing`: code (128-bit `getrandom`, Crockford base32 via `data-encoding` with the Crockford alphabet), `PairingSession { code, shown_at, consumed, pending: Option<PendingConfirm> }`, constant-time compare, 120 s expiry and the 10 s first-message deadline behind an injectable clock; confirm/cancel; replace-on-repair; unpair/reset → `store::rotate` + delete pin.  <!-- status: done -->
  - [x] P2.2 `protocol`: serde DTOs for every §E message (incoming requests parsed by `type`, unknown fields ignored, the WP4 commands parsed but answered `bad_request` "not supported yet"), `ErrorCode` enum with the §E codes, `result`, `hello`, `workspaces`, `status`, `focus`, `ping`/`pong`; NDJSON line reader with the 64 KiB cap.  <!-- status: done -->
  - [x] P2.3 `server`: `LinkServer` on `tauri::async_runtime` (tokio): accept → TLS (verifier mode from the current state) → per-connection task; one live connection (new replaces old); in-order request handling; ping every 10 s / drop after 25 s; the pairing-connection path; an outbound channel so later pushes (`status`, `workspaces`, `focus`) reach the live connection. No address/fingerprint/code/label in any log line.  <!-- status: done -->
  - [x] P2.4 `net` (tailnet half): `tailnet_addr()` from `getifaddrs` (pure filter fn + thin libc wrapper); the `LinkController` that owns state (`LinkFile`, key read outcome, pairing, listener handle) and applies the bind decision; the 5 s poll (a tokio interval) that re-evaluates the tailnet address and retries an `errSecInteractionNotAllowed` read.  <!-- status: done -->
  - [x] P2.5 Tests for everything in the outcomes; mutation-prove each.  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence (1st run): `pnpm verify:auto` → EXIT=101: `sync_commands_do_not_block` flagged ~30 existing sync commands via `… update_projects → mutate → evaluate → accept_loop → sleep`. Cause: the guard resolves calls by final name, so `config_store`'s `mutate` reached the controller's `mutate`, and `rt.spawn(accept_loop(..))` passed the async loop as a plain argument (walked), reaching `tokio::time::sleep`. Fixed at the source: the accept loop is spawned inside `async move { .. }` (the guard's spawn boundary, accurate: it runs on a tokio worker), and the controller's generic names became `change_and_rebind` / `apply_bind_decision` / `start_link`. No ledger entry.
    — evidence (2nd run): `pnpm verify:auto` → EXIT=0 (54 s): eslint 0 errors (the pre-existing `XtermPane.tsx` warning); vitest `Tests 4440 passed (4440)`; `cargo test` 1791 passed, 0 failed (incl. `sync_commands_do_not_block` 24 passed, 62 `companion_link::`); clippy `-D warnings` + `fmt --check` green.
    — evidence: 16 Phase 2 mutants ALL KILLED (build notes), run before the rename + async-block change, which are behaviour-preserving (the 62 tests are green after).
  - [x] verify-self  <!-- status: done -->
    - [x] O1 pairing + session behaviours, bodies read against the outcome; every close assertion uses `closed()` — evidence: `cargo test --lib companion_link::` ×3 → 62 passed, 0 failed each run (no flakes). Weak spots noted (both covered elsewhere): the reused-code test replays a placeholder, not the ticket's code (fixed at codify); the live expired-code test has a second guard (confirm wait ends at expiry), so expiry itself is proven by the pairing unit test.
    - [x] O2 bind table (incl. key_readable=false rows), tailnet finder on placeholder rows, taken port named — evidence: same runs, `bind_decision_table`, `tailnet_finder_…`, `an_unreadable_key_…`, `a_taken_port_…` ok
    - [x] O3 16 mutants ALL KILLED post-rename, byte-exact restore (shasum + `git status` identical) — evidence: `mutate.py … p2_mutants.json` → "ALL KILLED"
    - [x] O4 `pnpm verify:auto` — evidence: EXIT=0; vitest 4440 passed; cargo 1791 passed / 0 failed
    No integration boundary: new modules only (the one edit to existing code is Phase 1's `key_store_for` return type, used only inside the module).
  - [x] verify-human  <!-- status: done --> — zero admissible leaves (F11)
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (`runtimes.md` `pnpm verify:auto` Last 54s)
    — evidence: tightened `a_used_code_is_refused_after_a_successful_pairing` to replay the ticket's REAL code after a confirmed pairing and assert the pin stays the first phone's (verify-self had found it replayed a placeholder). The scenario has three independent guards (consumed code, policy closed on attempt, window closed on confirm), so it pins the observable rather than one line; P1/P2 mutation-prove the first two. Every other verified behaviour already had a mutation-proven test. `pnpm verify:auto` → EXIT=0 (65 s), vitest 4440 passed, cargo 1791 passed / 0 failed.

- [x] Phase 3: Read side, Tauri commands, app wiring, stand-in phone, live check  <!-- status: done -->
  **Relevance check (before Phase 3):**
  - Requester still needs this: yes — the phone side is building its pairing WP against this link; WP3's Phone sheet needs these commands.
  - Requirements unchanged: yes — `hello.lan` (delta 12) stays WP5; Phase 3's `hello` omits it.
  - Solution still feasible: yes — the controller exposes every operation the commands need; `server().push` is the read side's outbound path; `STATUS_EVENT` + `display_state` exist.
  - No superior alternative discovered: yes.
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: `cargo test` lists and passes: `hello` carries `protocol:1`, `claudesk_version`, `identity`; on connect the phone receives `status` for every row of `workspace_status_snapshot` and the last published `workspaces` + `focus`; a `WorkspaceStatusUpdate` fed through the Rust-side `STATUS_EVENT` subscriber arrives as `status{display_state}` using the `display_state` funnel (a held verify-human overlay → `awaiting_input`); `companion_publish` forwards to the live connection and replaces the stored copy; the **secrets-out-of-logs** test drives a pairing, a publish and a status burst through the real server with stderr captured and finds no address, fingerprint, code, label or workspace name in it (with a positive control proving the capture sees a planted line).
  - CLI: `cargo test --test sync_commands_do_not_block` exits 0 with every new `companion_*` command classified (sync ones scanned; async ones in `ASYNC_COMMANDS` with a reason).
  - CLI (state-changing, dev identity only): with `pnpm tauri:dev` running, `lsof -nP -iTCP -sTCP:LISTEN -a -p <dev PID>` shows **no** companion socket at launch; after `companion_set_enabled(true)` + `companion_pairing_open` (invoked via the tauri MCP bridge), exactly one listener on the tailnet address port 47824; `python3 tooling/companion-client/client.py pair '<uri>'` then `companion_pairing_confirm` → the client prints `result ok` and `hello` with `identity: "dev"`; `client.py watch` prints a `workspaces` snapshot after a hand-driven `companion_publish`, and a `status` line when a scratch workspace's status changes; after `companion_set_enabled(false)`, `lsof` shows no companion socket. The dev `link.json` + dev key file are removed afterwards (declared state change, dev app-data only).
  - CLI: no `#[allow(dead_code)]` remains under `src-tauri/src/companion_link/` (`grep -rc` = 0 per file) and `cargo clippy --all-targets -- -D warnings` is green: every Phase 1/2 item has a production caller once the link is wired, or is deleted. `cargo test --test stale_dead_code_allows -- --ignored` exits 0.
  - CLI: `pnpm verify:auto` exits 0.
  **Alignment questions:**
  - "Unsupported requests answer `bad_request` 'not supported yet' until WP4" (spec assumption) in action: the stand-in sends `deliver_text` and prints the reply. Now that you see it, still what you want?
  - [x] P3.1 Read side: `hello` on authenticate; the Rust `STATUS_EVENT` listener (the tray pattern) that maps each `WorkspaceStatusUpdate` through `display_state` to a `status` push; the snapshot replay on connect via the registry's snapshot read; `companion_publish` storing + forwarding `workspaces`/`focus`.  <!-- status: done -->
  - [x] P3.2 `commands.rs`: `companion_link_state` (enabled, paired label/date, listening address count, key state incl. waiting-for-unlock, last error in plain words, reset reason), `companion_set_enabled`, `companion_pairing_open` (QR SVG via `qrcodegen` of `claudesk-companion://pair?v=1&ts=…&fp=…&code=…` + expiry; the URI itself returned only under the dev identity for the stand-in, never logged), `companion_pairing_confirm`/`_cancel`, `companion_unpair`, `companion_key_retry`, `companion_key_reset`, `companion_publish`; the `companion-link-state` event on every change. Register in `lib.rs` (`.manage` + `.setup` start of the controller + `generate_handler!`).  <!-- status: done -->
  - [x] P3.3 Update `sync_commands_do_not_block.rs` (`ASYNC_COMMANDS` entries with reasons where async).  <!-- status: done -->
  - [x] P3.4 `tooling/companion-client/` (Python stdlib + `openssl` CLI; key/cert in a dev-only state dir outside the repo, default under the scratchpad or `~/.cache`): `pair <uri>` (parse URI, connect, pin `fp`, send `pair`, print replies), `watch` (connect pinned, print each line with fingerprints/addresses elided), `send <json>` (raw request, for the alignment check and WP4). README with usage.  <!-- status: done -->
  - [x] P3.5 Tests for the read side, the secrets guard and the commands; mutation-prove each (the `display_state` funnel vs raw `state`, the snapshot replay, the log guard's positive control).  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 (68 s): eslint 0 errors (the pre-existing `XtermPane.tsx` warning); vitest `Tests 4440 passed (4440)`; `cargo test` 1801 passed, 0 failed (72 `companion_link::`, `sync_commands_do_not_block` 24/24); clippy `-D warnings` + `fmt --check` green; no `#[allow(dead_code)]` under `companion_link/`.
    — evidence: 7 Phase 3 mutants KILLED; sync guard positive control (planted sleep caught by name).
  - [x] verify-self  <!-- status: done -->
    - [x] O1 read side (runner): hello fields, connect replay (workspaces → focus → one status per registry row, verify-human row → awaiting_input), the real `STATUS_EVENT` subscriber body through the display funnel, publish forwards + last copy wins, secrets-out-of-logs with a positive control (the funnel is the module's only writer: no other `eprintln!`/`println!` under `companion_link/`) — evidence: `cargo test companion_link` → 72 passed, 0 failed
    - [x] O2 sync guard (runner) — evidence: `cargo test --test sync_commands_do_not_block` → 24 passed, "scanned 136 commands (112 sync, 24 async)"; positive control: a planted sleep in `companion_link_state` → FAILED naming it; restored, shasum matches
    - [x] O3 LIVE on `pnpm tauri:dev` (dev identity; orchestrator, tauri MCP bridge; placeholders for address/fingerprint/code) — evidence:
      - launch (dev PID, started after the last source restore): `lsof -nP -iTCP -sTCP:LISTEN -a -p <dev PID>` → only `127.0.0.1:9223` (the MCP bridge); no `link.json`, no key file
      - `companion_set_enabled(true)` + `companion_pairing_open` → `{enabled:true}`, QR SVG 57×57 viewBox, `expires_in_secs:119`, `dev_uri` present; `lsof` → exactly `<tailnet>:47824` added
      - `client.py pair '<dev_uri>'` → `[pair sent]`; state showed `pending_label:"stand-in phone"`, code `consumed:true`; `companion_pairing_confirm` → `true`; the client printed `{"type":"result","req_id":1,"ok":true}` then `{"type":"hello","protocol":1,"claudesk_version":"0.11.3","identity":"dev"}`; dev `link.json` (0600) `{enabled:true, port:47824, key_generation:0, phone:{label:"stand-in phone", cert_sha256:<64 hex>}}`, key in `companion-link-key-0.key` (0600, the dev FILE store)
      - `client.py watch` (reconnect with the stored pin) + a hand-driven `companion_publish(workspaces)` + `workspace_register(scratch-a → ws-probe)` + two REAL hook events through `src-tauri/resources/claudesk-hook.pl` at the dev `hook.sock` (`status-channel.log`: `UserPromptSubmit … resolved=ws-probe outcome=emitted`, `Stop … resolved=ws-probe outcome=emitted`) → the phone printed `hello`, the `workspaces` snapshot, `status ws-probe running`, `status ws-probe idle`
      - the QR, rendered in the dev window and looked at (screenshot): three finder patterns, quiet zone, black on white, square modules (no decoder on this Mac; a real scan is WP3.7)
      - `companion_set_enabled(false)` → `{enabled:false, listening:false}` (pairing kept); `lsof` → only `127.0.0.1:9223`; port 47824 held by nothing
      - cleanup (declared): probe deregistered, bridge stopped, only my dev PIDs stopped (`pgrep -x claudesk` → 0; 1420/9223 free), dev `link.json` + `companion-link-key-0.key` removed, stand-in state (scratchpad) removed
    - [x] O4 no dead-code allows; clippy green; stale-allow guard green (runner) — evidence: `grep -rc allow(dead_code)` → 0 in all 14 files; `stale_dead_code_allows -- --ignored` → ok
    - [x] O5 `pnpm verify:auto` (runner) — evidence: EXIT=0; vitest 4440 passed; cargo lib 1730 passed / 0 failed
    - [x] align: "Unsupported requests answer `bad_request` 'not supported yet' until WP4" — evidence (CAPTURED, live): `client.py send '{"type":"deliver_text","req_id":42,"workspace_id":"ws-probe","text":"hello from the stand-in"}'` → after `hello` + the replayed `workspaces` + `status ws-probe idle`: `{"type":"result","req_id":42,"ok":false,"error":{"code":"bad_request","message":"This request is not supported by this Claudesk yet."}}`
    Integration boundary: app launch (`lib.rs` `.setup()` → `companion_link::commands::install`) — consuming surface driven live above (O3).
  - [x] verify-human  <!-- status: done -->
    - [x] P3.verify-human.1 (align) commands not built yet answer `bad_request` "This request is not supported by this Claudesk yet." — operator: ok (2026-12-18)
    - [x] P3.verify-human.2 (decision) the prod `KeychainKeyStore` stays first exercised at WP6.1 on the installed release (no prod-identity debug build now: it would orphan a Keychain item the release cannot read or delete) — operator: A, accept the gap (2026-12-18)
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    — evidence: added `src-tauri/tests/companion_link_wiring.rs` (the integration boundary, app launch): every `#[tauri::command]` in `companion_link/commands.rs` is in `lib.rs`'s `generate_handler!`, and `lib.rs` CALLS `companion_link::commands::install` (syn-parsed: a comment cannot satisfy it; positive controls for both walks). Mutants: dropping `companion_key_reset` from the handler → only the registration test red; turning the install call into a comment → only the install test red; `lib.rs` restored byte-exact. Every other verified behaviour already had a mutation-proven test. `pnpm verify:auto` → EXIT=0 (68 s), vitest 4440 passed, cargo 1803 passed / 0 failed.

## Ship (2026-12-18)
- Cleanup: no TODO/FIXME/debug output in the shipped code (the one `eprintln!` is the `log` funnel); working tree clean.
- Full suite: reused the last-phase codify run (`Test scope: full — last phase`, `pnpm verify:auto` EXIT=0: vitest 4440 passed, cargo 1803 passed / 0 failed); nothing changed after it. Fast checks re-run: `cargo fmt --check` OK, eslint 0 errors (the pre-existing `XtermPane.tsx` warning).
- Release: committed on `main` (`4998daf` Phase 1, `d83d266` Phase 2, `2b0001d` Phase 3), local only. Pushing is the operator's call (public repo: grep every staged blob for real identifiers first). No `/release`: WP2 ships nothing user-visible until WP3's Phone sheet.

## Current Node
- **Path:** Feature > finalize (complete)
- **Active scope:** finalize (review-quality complete: 0 CRITICAL, 3 MAJOR + 6 MINOR auto-backlogged)
- **Blocked:** none
- **Unvisited:** none after finalize
- **Open discoveries:** none

## Code-Quality Review

## Code-Quality Review — m21-wp2-link-backend-core

### Strengths
- One named home per security invariant: one `ring` constructor, one bind decision (`net::should_listen`), one key-generation path (`ensure_link_key`, from `NotFound` only), one log sink guarded by a captured-log test.
- The key store implements arch §C precisely (`Found`/`NotFound`/`Unreadable`, never writes on `Unreadable`, delete-or-advance rotation; `KEYCHAIN_LOCK` because interaction-disable is process-global).
- TLS/server subtleties handled deliberately: `classify_peer` re-reads policy after the handshake; consume-on-any-attempt + `pairing_open=false` under one lock; `read_line_capped` on its own task (not cancel-safe); secret-free `Debug` impls.
- Test seams keep security tests on real TLS over loopback; the `Closed | Silent | Msg` helper fixed a real hole.
- `tests/companion_link_wiring.rs` (syn, call expression required, positive controls) catches the never-installed / never-registered failure the module's own tests cannot.

### Issues
**CRITICAL**
- (none)

**MAJOR**
- [`controller.rs` `persist` vs `apply_bind_decision`] A failed `link.json` write is reported and then cleared in the same call (`last_error = None` on the not-listening branch and after a successful bind). Link off with a failed write shows no error and the link comes back on at next launch; same for a failed unpair write. Violates `a-silent-non-action-must-not-read-as-done` on the link's off switch. Keep persist errors in their own field, or never clear an error the bind decision did not set.
- [`controller.rs` `CtrlHooks::paired`] `st.link.phone` is set before `write_link_file`; a failed write returns `Err` with the phone still in memory and no pin. The phone is told `internal`, the sheet shows it paired, and any later `persist` writes it to disk, so the next launch pins a pairing reported as failed. Build the new `LinkFile` on a copy, write, then commit to `st` and `set_pin`.
- [`server.rs` `accept_loop`/`handle_connection`; `controller.rs` `stop_listener`] Per-connection tasks outlive the listener. Link off aborts the accept loop and closes the live connection, but a handshake already in flight reaches `authenticated()` → `install_live()` with the link off and nothing bound, and its ping loop keeps it up. "Off means off" holds for sockets, not sessions; at WP4 that session can type. Fix: an `active`/generation flag `authenticated` checks before `install_live`, or a `JoinSet` that `stop_listener` aborts.

**MINOR**
- [`controller.rs` "already listening" check] `self.opts.port_override == Some(0)` is a test-only branch in production logic; store the requested port on `Running` and compare that.
- [`controller.rs` `ensure_key` `WriteFailed`] resets to `NotFound`, so every 5 s tick regenerates a P-256 key and retries the Keychain write; arch §C limits non-transient retries to operator actions.
- [`controller.rs` `pairing_open`] opens the pairing window even when no listener is bound and returns `Err`; if the tailnet address appears within 120 s the tick binds a listener admitting unpinned certs for an unseen code. Harmless (128-bit code) but pointless; open the window only once `listen_addr` is `Some`.
- [`server.rs` outbound channel + `write_msg`] unbounded channel, no write deadline: a peer that stops reading blocks the `select!` inside a branch (close and silence-drop can't fire) and queues grow. `timeout` around `write_msg`, or a bounded channel that drops the connection when full.
- [`protocol.rs` `pair` parse] `phone_label` has no length cap beyond 64 KiB; it lands in `link.json` and the sheet. Truncate/reject at ~64 chars.
- [`Cargo.toml` `rustls`] enables `tls12` under a "TLS 1.3 only" comment; say why (feature unification) or drop it.

### Assessment
A well-built module that leaves the codebase better: organized by arch section, each invariant behind one named function, comments that cite the WP1 finding or arch paragraph. The security core reads correct and is tested over real TLS. The real risks sit in the controller's lifecycle/error edges (lost persist errors, a partial pairing write, connection tasks not bound to the listener): none exploitable by an unpaired device, but two weaken the operator's off switch and pairing record, and all are cheap to fix before WP4 gives the live connection keyboard power. `controller.rs` is ~1,415 lines, ~800 of them tests.

### If you disagree
Operator: mark a finding `[DISMISSED]` here before `feature-finalize` archives the WIP.

**Disposition (autopilot, 2026-12-18):** 3 MAJOR + 6 MINOR auto-backlogged to `backlog-quality-findings.md` → `# m21-wp2-link-backend-core — 2026-12-18`; pointer in `backlog.md`. Pickup: the 3 MAJORs before WP4 (ideally WP3's first task).

## Discoveries
- [SURFACED-2026-12-18] feature-spec — design-priors.md exceeds size guard (448 lines); read its headings only (the four priors that govern WP2 are already applied in wbs.md and the arch).

## Retrospect
- **What changed in our understanding:** (1) The test helper's `None`-on-EOF-or-silence made every "the connection was closed" assertion pass on an open-but-quiet connection; only a mutant that forgot to close exposed it. A close assertion must tell CLOSED from SILENT. (2) `sync_commands_do_not_block` resolves calls by final name, so generic method names (`mutate`, `evaluate`, `start`) in a new module are pulled into unrelated commands' graphs; passing a future as a plain `spawn` argument is walked, an `async move` block is the boundary. (3) Dead code in a module wired only at its last phase needs per-item allows (the repo's rule); removing them all at wiring time surfaced real dead items (5 WP4-only error codes, two unused loggers, a never-read field), which were deleted, not re-allowed.
- **Assumptions that held:** the arch's design needed no change to build (the verifier, pairing bootstrap, three key-read outcomes and the bind decision all went in as written); WP1's facts held live (no prompt on bind or inbound TCP on the tailnet, P-256 interop with Python `ssl`); the tray's Rust-side `listen` pattern carried the status stream with no broadcaster change.
- **Assumptions that were wrong:** that 62 green tests meant the closes were proven (4 of 16 mutants survived the first run, 2 of them real holes); that the bridge's `ipc_execute_command` could call app commands (it serves its own plugin only; `__TAURI_INTERNALS__.invoke` from `webview_execute_js`, fire-and-forget, did).
- **Approach delta:** the plan was followed in three phases. Additions: a `log` funnel module (so the secrets guard captures real output), `tests/companion_link_wiring.rs` (the launch boundary, found missing at codify), and the phone side's `hello.lan` ask recorded as arch delta 12 for WP5. The review found 3 MAJOR lifecycle/error-edge issues the tests did not reach; they are WP3 task 3.0.

**Feature complete:** Requester = operator — closure notice for self-record. M21 WP2 shipped: Claudesk's Rust core for the companion link (off by default; a pinned mutual-TLS listener on the tailnet only while on and paired or pairing; one-time-code pairing with a Mac-side confirm; the read side streaming `hello` / `workspaces` / `focus` / `status`). Verified live on `pnpm tauri:dev` with the stand-in phone `tooling/companion-client/` (pair, watch, link off → nothing listens).
