---
drive_mode: autopilot
---

# Feature: M21 WP1 — Probe: the platform facts the link stands on

**Workflow:** feature
**State:** Completed 2026-12-18
**Created:** 2026-12-18

## Problem Statement
`arch/companion-link.md` (designed 2026-12-18) assumes four platform facts it has not observed: a pinned-certificate rustls listener can bind the tailnet `utun` address and the Wi-Fi address and be reached from another device with no OS prompt; an Android-shaped P-256 client certificate interoperates with it (and a certificate without its key does not); a Keychain item written by a Developer-ID-signed build is read back with no prompt across a re-signed rebuild; and a Rust-emitted event reaches a hidden or screen-locked webview, which can write CM6/`localStorage` state and reply by `invoke`. Plus: ⌘⇧M is free of macOS system and Services bindings. This WP answers each with evidence and revises the arch before WP2 if any fails. All spike code lives **outside the repo** (the session scratchpad); nothing in the repo changes except `wbs.md` → "Probe outcomes" (and `arch/companion-link.md` if a fact fails).

**Known environment facts (2026-12-18):** the application firewall is **disabled** on this Mac (`socketfilterfw --getglobalstate` → State = 0), so the firewall-prompt sub-question is recorded as not observable here; a Developer ID Application identity is in the login keychain; the mini is reachable as ssh host `mini` and is on the tailnet. ⚠️ Public repo: the probe write-up uses placeholders for addresses, MACs, the signing identity's name and team, and fingerprints.

## Work Tree

- [x] Phase 1: Agent-driven probes (spike outside the repo)
  **Observable outcomes:**
  - CLI: the spike (`<scratchpad>/m21-probe/`, `cargo run`) binds a TLS 1.3 listener with a pinned `ClientCertVerifier` on the tailnet `utun` 100.x address and on the default-route Wi-Fi address (and on neither `0.0.0.0` nor `::`); `lsof -nP -iTCP -sTCP:LISTEN -p <spike pid>` shows exactly those two sockets.
  - CLI: from the **mini** over the tailnet, `openssl s_client -connect <mac-tailnet>:<port> -cert c.pem -key k.pem` (P-256, pinned) completes the handshake and the spike logs a verified line; with no certificate, with an unpinned certificate, and with the pinned certificate + a **different key**, each handshake fails (non-zero exit / alert), and the spike logs no verified line for them.
  - CLI: Python `ssl` client (P-256 cert, TLS 1.3) on this Mac against the loopback-bound variant completes the handshake and exchanges one NDJSON line each way.
  - CLI: the mini attempts the Mac's **Wi-Fi** address too; the result (reached, or not on the same LAN) is recorded.
  - CLI (state-changing, login keychain: one generic-password item under a probe-only service name, deleted at the end): a spike binary signed with the Developer ID identity writes the item and reads it back with no prompt; rebuilt + re-signed with the same identity, it reads it back with no prompt; an ad-hoc-signed rebuild's read is recorded (prompt, or `errSecInteractionNotAllowed` when run non-interactively). Item deleted afterwards (`security find-generic-password -s <probe service>` → not found).
  - CLI (state-changing, dev app only: one probe `localStorage` key + an in-memory CM6 editor in the dev webview, removed afterwards): against `pnpm tauri:dev`, a webview listener registered via the MCP bridge receives an event emitted from the backend (`ipc_emit_event`) **while the window is hidden**, writes a CM6 transaction and the `localStorage` key, and `invoke`s a read-only command; a read-back after re-showing shows all three happened within 5 s of the emit, with timestamps.
  - CLI: `defaults read com.apple.symbolichotkeys` and `defaults read pbs NSServicesStatus` contain no ⌘⇧M (`@$m`) binding; the dev app's chord registry and CM6 default keymaps have none either.
  **Alignment questions:**
  - none
  - [x] P1.1 Spike crate in the scratchpad: rcgen P-256 server cert, pinned `ClientCertVerifier` (signature check delegated to the provider), TLS 1.3, bind on given addresses, NDJSON echo, log verified/refused
  - [x] P1.2 Client certs: P-256 key + cert on the mini (openssl) and locally (Python); the wrong-cert and the cert-without-its-key variants
  - [x] P1.3 Run the bind + reach matrix (tailnet from the mini; Wi-Fi from the mini; loopback Python)
  - [x] P1.4 Keychain spike binary: Developer-ID sign → write/read; rebuild + re-sign → read; ad-hoc → read; delete the item
  - [x] P1.5 Hidden-webview event delivery on the dev app via the MCP bridge; clean up the probe key
  - [x] P1.6 ⌘⇧M check
  - [x] verify-auto — evidence: (1) `git status --short` → only `?? workflow-system/state/wip/` (no repo code touched; the spike lives in the scratchpad); (2) spike `cargo build --release` → 0 error lines; (3) identifier grep on this WIP for the mini's host + short name, the tailnet suffix, the tailnet and Wi-Fi addresses, the signing identity's name, the admin account, the scratchpad path, the server fingerprint, and any MAC → 0 hits each; (4) leftovers: `security find-generic-password -s com.claudesk.probe.m21` → absent, no `probe-server` process, the mini's `~/claudesk-scratch-remote/m21-probe` removed
  - [x] verify-self (fresh `feature-verify-self-runner`, independent re-run on port 47897 with its own pin; addresses/host/identity redacted)
    - [x] bind — evidence: `probe-server --bind <tailnet>:47897 --bind <wifi>:47897` → 2 LISTEN lines; `lsof -a -p <pid>` → exactly 2 rows; `*:47897`/`[::]` count 0
    - [x] reach matrix from the mini over the tailnet — evidence: Homebrew OpenSSL 4.1.0 `s_client -tls1_3 -cert/-key` → `Protocol: TLSv1.3`, reply, EXIT=0, server `VERIFIED`; no cert → alert 116, EXIT=1, `REFUSED: peer sent no certificates`; unpinned → alert 40, `REFUSED: client certificate not pinned`; `probe-client wrongkey` → `DecryptError`, EXIT=2, `REFUSED: BadSignature`; mutant `--no-sig-check` → wrongkey `OK` + `VERIFIED` while wrongcert still refused (the case discriminates)
    - [x] Python `ssl` (3.14.6 / OpenSSL 3.6.3) — evidence: `TLSv1.3 TLS_AES_256_GCM_SHA384`, reply `{'type': 'hello', 'protocol': 1}`, EXIT=0
    - [x] Wi-Fi from the mini — evidence: same /24; `nc -z` exit 0; `probe-client <wifi>:47897 good` → OK, server `VERIFIED`
    - [x] Keychain — evidence: `kc-signed write/read` → written / read ok; `kc-signed-v2 read` → read ok (CDHash d0c37b5b… vs 9622f608…, designated requirement byte-identical); `kc-adhoc read` → `ERR code=-25293` (errSecAuthFailed, not the predicted -25308; still refused, no prompt, no secret); item deleted, `find-generic-password` exit 44. Note: the item's ACL is DR-keyed with a teamid partition.
    - [x] hidden webview — UNVERIFIED by the runner (undrivable: the tauri bridge reaches the orchestrator only); covered by the orchestrator's own bridge evidence in "Phase 1 evidence" → P1.5 (visible control 7 ms; hidden 2 ms; after 196 s hidden, immediate)
    - [x] ⌘⇧M — evidence: symbolichotkeys 80 entries / 0 `@$m`; NSServicesStatus no `@$m`; chordRegistry 30 labels, no ⌘⇧M; CM6 keymaps only `Mod-Shift-l`, `Shift-Mod-k` (+ `Ctrl-m`/`Shift-Alt-m`); `pbs -dump`: M = Terminal "Open man Page in Terminal", A = Terminal "Search man Page Index", F = Spotlight, L = Safari web search (the A/F/L class Claudesk already ships)
    - cleanup — evidence: no probe-server, port 47897 free, keychain item gone, the mini's folder removed
  - [x] verify-human (2026-12-18, operator: "A, A")
    - [x] P1.verify-human.1 TLS crypto provider → **A: keep `ring`**, constructed in ONE function with a scoped `#[allow(deprecated)]` + a note; revisit only if rustls drops `ring` (not `aws-lc-rs`: no PQ need for a pinned link usually inside WireGuard; `ring` is already in the tree via the updater)
    - [x] P1.verify-human.2 Pair Phone chord → **A: keep ⌘⇧M** (same accepted class as ⌘⇧A/⌘⇧F/⌘⇧L, which share a chord with a text Service); the real-keystroke check with text selected stays in WP6
  - [x] verify-codify — no repo code in this probe phase, so no test is written here; the verified behaviours are codified by WBS WP2.9 (real-TLS loopback tests incl. wrong-key + its mutant, Keychain/file store, no-listener-when-off). No integration boundary — the phase added only scratchpad artifacts.
    Test scope: full — suite not long (`runtimes.md` → `pnpm verify:auto` Last 153s < 300s) — `pnpm verify:auto` EXIT=0 in 71s (vitest 4440 passed; cargo 1656 + integration suites passed)

- [x] Phase 2: Operator-device probes + the write-up
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — WP2 builds on these facts
  - Requirements unchanged: yes — Phase 1 decisions (ring, ⌘⇧M) do not touch Phase 2's questions
  - Solution still feasible: yes — the dev app is still running hidden with the probe listener
  - No superior alternative discovered: yes
  **Verdict:** proceed
  **Observable outcomes:**
  - CLI: the spike's log shows a verified handshake from the operator's **phone** over Tailscale, and (if the phone is on the same Wi-Fi) over the Wi-Fi address, using a P-256 client certificate from the phone side (a test client such as a TLS terminal app, or the phone repo's own test harness); no OS prompt appeared on the Mac.
  - CLI: with the **screen locked**, an event emitted to the dev webview is handled (CM6 write + `localStorage` + `invoke`) with a timestamp inside the locked interval, read back after unlock.
  - CLI: `wbs.md` → "### Probe outcomes" has a verdict + evidence line for 1.1–1.5, with placeholders only (`grep -nE '100\.[0-9]+\.[0-9]+\.[0-9]+|([0-9a-f]{2}:){5}' wbs.md` finds nothing but the generic `100.64.0.0/10`); any failed fact has a matching edit in `arch/companion-link.md`.
  **Alignment questions:**
  - The phone-side test client: can you connect from the phone with a P-256 client certificate (a TLS client app, or the phone repo's harness), or should this sub-probe move to WP3's live check with the stand-in + phone? (decision)
  - The locked-screen check needs you to lock the Mac for ~1 minute at a moment I name. OK to do it during verify-human?
  - [x] P2.1 Phone handshake over tailnet (+ Wi-Fi if same LAN) — DEFERRED to WBS WP3.7 (+ WP6 conformance) by operator decision A (2026-12-18): Conscrypt/BoringSSL is the same family as the three stacks Phase 1 proved; recorded in `wbs.md` WP3.7
  - [x] P2.2 Locked-screen event delivery — evidence: `ioreg` `CGSSessionScreenIsLocked` present at t=…914 (lock detected ~1 s after "go"), …929 and …932; event emitted at ~…930 → `recv 1797622930647`, `done +6 ms`, doc `… | locked 锁屏`, `localStorage` written, `inv: ok:list`, `hidden: true`. Cleanup: listener unlistened, CM6 host removed, probe key removed (`ls: null`), bridge session stopped, the agent-launched dev app (PID started 14:27:43) + its Vite (started 14:27:41, cwd = this repo) + the `pnpm tauri:dev` launcher stopped; ports 9223 and 1420 free
  - [x] P2.3 Write "### Probe outcomes" in `wbs.md`; revise `arch/companion-link.md` for any failed fact; remove the spike's state (keychain item, probe key) and confirm — done: `wbs.md` → "Probe outcomes" (verdict GO, 1.1–1.5 + build findings), WP1 marked DONE, WP3.7 gains the phone handshake; `arch/companion-link.md` 6 ⚙️ WP1 notes (§C P-256 explicit + Keychain-read-failure never regenerates; §D keep `ring` in one constructor + the signature-delegation proof; §G ⌘⇧M Service note; §H results); `research.md` locked-Mac risk resolved. No fact FAILED, so no design reversal
  - [x] verify-auto — evidence: (1) `git status --short` → only `runtimes.md`, `wbs.md`, `arch/companion-link.md`, `research.md` modified + the WIP (docs only); (2) identifier grep over the 4 files (435 lines; positive control `rcgen` → 8 hits): the mini's host + short name, the tailnet and Wi-Fi addresses, the identity name, the scratchpad path, both probe fingerprints, MACs → 0; the admin-account name and tailnet suffix appeared once (my own pattern list in the Phase 1 evidence line) and were reworded → 0. ⚠️ A first run was a FALSE GREEN (zsh does not word-split `$F`, `cat` read nothing); re-run with an array + positive control; (3) structure: `wbs.md` 6 `### WP` headings + frontmatter, `companion-link.md` 8 `## §` headings, mermaid fence 1 open / 1 close; (4) state gone: Keychain probe item absent, no probe/dev processes, the mini's folder absent
  - [x] verify-self (fresh `feature-verify-self-runner` ×2)
    - [x] phone handshake — UNVERIFIED: undrivable (the operator's phone), deferred by operator decision A; the deferral record was the drivable part: first run FAILED (BLOCKING) — WP3.7 did not carry it (my P2.3 `str.replace` had no assert and silently missed); fixed in place (shortcut below); fresh re-run → PASS — evidence: `wbs.md` line 74 (3.7) "the real phone completes the pinned TLS 1.3 handshake against the dev app …" + line 138 (Probe outcomes 1.2) "deferred to WP3.7 / WP6"
    - [x] locked screen — UNVERIFIED by the runner (undrivable: bridge + operator lock); orchestrator evidence internally consistent: recv 1797622930.647 s ∈ [1797622929, 1797622932] (`python3` → True)
    - [x] write-up — evidence: identifier regex (positive control matches a 100.x and a MAC) → only `100.64.0.0/10` in wbs/arch/research; 1.1–1.5 present (4 HOLDS, 1 KEEP); every build finding has a ⚙️ WP1 arch note and the numbers match the Phase 1 evidence (196 s, 7/2/6 ms, -25293, 0.23.48/0.23.42, alert 116); WP1 DONE, 1.1–1.6 checked
    - [x] write-up heading is `## Probe outcomes` (h2), the outcome and task 1.6 say `###` — resolved as a plan-wording fix: h2 matches its sibling sections in `wbs.md` (`## Dependency map`, `## The reply…`); the plan text was wrong, not the file
  - [x] verify-human — zero admissible leaves (F11); Assumed: the `##` vs `###` plan-wording fix; the phone handshake was already decided by the operator (A, deferred to WP3.7/WP6) and the locked-screen check was run with the operator during build, so neither is re-asked
  - [x] verify-codify — no test written: docs-only phase (wbs.md / arch / research write-up); the probe behaviours are codified by WBS WP2.9. No integration boundary.
    Test scope: full — last phase — `pnpm verify:auto` EXIT=0 in 57s (vitest 4440 passed; cargo 1656 + integration suites passed)

## Current Node
- **Path:** Feature > finalize (complete)
- **Active scope:** none (archived)
- **Blocked:** none
- **Unvisited:** none (Phase 2 is the last)
- **Open discoveries:** none

## Phase 1 evidence (2026-12-18; addresses, host, identity and team redacted)

- **P1.1** spike at `<scratchpad>/m21-probe/server` (`probe-server`, `probe-client`, `gen-client`; rustls 0.23.49 + tokio-rustls 0.26 + rcgen 0.14.12, provider `ring`). ⚠️ Two build findings: (a) **rcgen 0.14 `KeyPair::generate()` is P-384**, so P-256 needs `generate_for(&PKCS_ECDSA_P256_SHA256)`; (b) **`rustls::crypto::ring::default_provider()` is `#[deprecated(since = "0.23.48")]`** ("no support for post-quantum algorithms"); the repo locks 0.23.42 (not deprecated), so a future `cargo update` turns it into a `-D warnings` failure.
- **P1.3 bind:** `LISTEN <tailnet>:47899` + `LISTEN <wifi>:47899`; `lsof` shows exactly those two sockets for the spike PID, no `*`/`::`.
- **P1.2/P1.3 reach matrix from the mini (arm64, macOS 27.2.1):** tailnet → `good: OK reply={"type":"hello","protocol":1}` (exit 0); `nocert: REFUSED (fatal alert: CertificateRequired)`; `wrongcert: REFUSED (HandshakeFailure)`; `wrongkey: REFUSED (DecryptError)` (each exit 2). Server log: `VERIFIED … client_fp8=<fp8>`, `REFUSED: peer sent no certificates`, `REFUSED: client certificate not pinned`, `REFUSED: invalid peer certificate: BadSignature`. Wi-Fi address (the mini shares the LAN): `good: OK`, `wrongkey: REFUSED (DecryptError)`.
- **Mutant (`--no-sig-check`, verify_tls13_signature returns assertion):** `wrongkey: OK` + `VERIFIED` → the delegated signature check is what refuses a certificate presented without its key.
- **Interop:** Python `ssl` (OpenSSL 3.6.3) → `TLSv1.3 TLS_AES_256_GCM_SHA384`, reply received; `openssl s_client -tls1_3` on the mini (LibreSSL 3.3.6) with the PEM pair → reply received; without a certificate → `SSL alert number 116` (certificate_required).
- **Firewall:** application firewall disabled on this Mac (State = 0), so no prompt could be observed either way; no Local Network prompt appeared for the inbound Wi-Fi connections (ad-hoc-signed spike).
- **P1.4 Keychain** (`<scratchpad>/m21-probe/kc`, `security-framework` 3, user interaction disabled): Developer-ID-signed `kc-signed` → `write: written`, `read: read ok (21 bytes)`; changed rebuild re-signed with the same identity (cdhash `d0c37b5bdb` → `9622f6086b`) → `read ok` with no prompt; ad-hoc-signed rebuild → `read: ERR code=-25293` (would prompt with interaction allowed). Item deleted; `security find-generic-password -s com.claudesk.probe.m21` → not found.
- **P1.5 hidden webview** (dev app PID launched by this session; listener via `plugin:event|listen`, CM6 `EditorView` from Vite deps, emit via the MCP bridge's backend `ipc_emit_event`): visible control → handled in 7 ms (doc `visible-1 中文`, `inv: ok:list`); app hidden by PID (System Events `visible of (process whose unix id is <pid>)`, since `plugin:window|hide` is not in the capability set: `core:window:allow-hide`) → `hidden: true`, handled in 2 ms; after **196 s hidden** → handled immediately (done 44 ms before the read-back). The dev app is left hidden with the listener in place for P2.2.
- **P1.6 ⌘⇧M:** no symbolic hotkey (59 scanned), no `NSUserKeyEquivalents`, not in `chordRegistry.ts` or CM6 default keymaps. **But** Terminal's text Service "Open man Page in Terminal" is bound to ⌘⇧M (and Stickies' "Make Sticky" to ⌘⇧Y). Claudesk already ships ⌘⇧A, ⌘⇧F and ⌘⇧L, which each share a chord with a text Service (man-page index, Spotlight, web search) and work, so ⌘⇧M is in the same, already-accepted class; the real-keystroke check (with text selected) stays in WP6.

## Retrospect
- **What changed in our understanding:** two library defaults would have bitten WP2 silently: `rcgen` 0.14 generates P-384 by default (the phone's Keystore wants P-256), and rustls deprecated its `ring` provider at 0.23.48. The Keychain ACL is keyed to the designated requirement, so any ad-hoc build of the prod identity is locked out of the release's key, which made "a failed read never regenerates" a necessary rule. And macOS text Services share ⌘⇧ chords with app shortcuts (⌘⇧M with Terminal's man-page service), which Claudesk already lives with for ⌘⇧A/F/L.
- **Assumptions that held:** every arch §H assumption, where observable: tailnet + Wi-Fi bind with no Local Network prompt; P-256 pinned interop across OpenSSL 3.6/4.1 and LibreSSL 3.3; a prompt-free Keychain read across a re-signed rebuild; a backend event handled by a hidden (196 s) and a locked-screen webview with no rAF.
- **Assumptions that were wrong:** none in the design. Not observable here: the firewall prompt (the operator's firewall is off) and the Local Network behaviour of a Developer-ID-signed build; both now need an owning WP6 task (review MAJOR).
- **Approach delta:** the phone's own handshake moved to WP3.7 (operator decision A). Two of my own checks failed silently and were caught: a zsh unquoted-variable false green in an identifier grep (caught by a positive control) and a `str.replace` without an assert that never wrote the WP3.7 line (caught by the verify-self runner; fixed via the shortcut). The review found the arch revisions had not reached the WP2/WP6 task lists.

**Closure notice:** Requester = operator — closure notice for self-record. M21 WP1 has shipped: the platform facts the companion link depends on are proven on this Mac (pinned mTLS over the tailnet and Wi-Fi, Keychain on a signed build, webview delivery while hidden or locked), and the architecture is revised for four findings. Read `wbs.md` → "Probe outcomes" and the ⚙️ WP1 notes in `arch/companion-link.md`.

## Code-Quality Review

Review of `7aaa9d3` (fresh `code-quality-reviewer`, 2026-12-18): **0 CRITICAL, 3 MAJOR, 4 MINOR**, all auto-backlogged per drive_mode=autopilot to `workflow-system/state/backlog-quality-findings.md` → `# m21-wp1-platform-probes — 2026-12-18` (pointer in `backlog.md`).

- **Strengths:** evidence traceable end to end (numbers agree across WBS / arch / WIP); the mutant proves the signature delegation is the guard; the Keychain no-regenerate rule is the right defensive default; public-repo hygiene holds (incl. the caught zsh false green); operator decisions recorded with reasons and revisit triggers.
- **MAJOR** — `…ARCH-REVISIONS-NOT-IN-WP2-TASKS` (WP2.1/2.2/2.9 lack P-256-explicit, read-failure-never-regenerates and their tests, the single `ring` constructor); `…KEYSTORE-READ-FAILURE-RECOVERY-UNSPECIFIED` (no retry for a transient failure, no recovery path, no Phone-sheet state); `…UNOBSERVED-CONDITIONS-HAVE-NO-OWNING-TASK` (firewall-on prompt, signed-build Local Network, ⌘⇧M with text selected not in WP6's tasks; "all four HOLD" overstates).
- **MINOR** — research.md risk labels stale; `###` vs `##` in two WBS plan lines; the §G ⌘⇧M note vs "checked free"; the keep-`ring` rationale omits the LAN path.
- **Assessment (reviewer):** a well-run probe; the debt is in the handoff — fold the WBS/§G updates in before WP2 starts.
- **If you disagree:** mark a line `[DISMISSED]` here before finalize archives this file.

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
[SHORTCUT-2026-12-18] P2.3 — the WP3.7 phone-handshake line my P2.3 edit claimed was never written (a `str.replace` without an assert silently matched nothing); added it to `wbs.md` 3.7 in place; a fresh `feature-verify-self-runner` re-verified both `wbs.md` places → PASS.
