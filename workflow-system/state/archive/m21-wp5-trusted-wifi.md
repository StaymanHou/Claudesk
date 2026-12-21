---
drive_mode: autopilot
---

# Feature: M21 WP5 — Trusted Wi-Fi, the offline path

**Workflow:** feature
**State:** finalize (complete) — Completed 2026-12-21
**Created:** 2026-12-21
**Entry:** spec (complex feature)
**WBS:** `workflow-system/product/wbs.md` → WP5 (5.1–5.5). Design: `arch/companion-link.md` §B (Wi-Fi half), §E delta 12, §G (trusted-networks list).

## Problem Statement

The link listens only on the tailnet address (WP2). That covers the operator at home and away, but it fails exactly when the phone is the Mac's only network: on the phone's hotspot with no internet, or wherever Tailscale is down. In those places the phone cannot reach Claudesk. WP5 adds a second listener on the Mac's local-network address. It binds **only** while the Mac is on a network the operator marked trusted, and it closes at once when the network changes or is untrusted. The phone learns the address from the QR (`lan=`) or from `hello.lan` on a tailnet connection, so it can try that address next time.

Two WP4 review MAJORs touch the same code and ride along:
- **No overall deadline on a Rust-answered request** (`server.rs`): `activate` and `focus_workspace`'s window half wait on the main thread with no limit, and requests are serial. A busy or hung main thread would block every later phone command while pings keep the session alive.
- **The picker's visible rows are derived twice** (`ProjectPicker.tsx`): render's `rowList` for the Mac's ↑/↓/⏎, and the `pickRef` effect's own `filter` + `orderPickerRows` for the phone. Operator decision Q1 (WP4) is ONE selection model, and two derivations can drift so that the phone's `enter` opens a row other than the highlighted one.

Three WP2 review MINORs sit in the rebind/poll code this WP rewrites, so they ride along too: the test-only `port_override == Some(0)` branch in the "already listening" check; a failed key write retried (a fresh P-256 key plus a Keychain write) on every 5 s tick; the pairing window opened with no listener bound.

Problem statement unchanged (F12 re-entry, 2026-12-21): the operator found an affordance gap (no Forget on the network they are on), not a change in what WP5 solves.

Problem statement unchanged (F9b re-entry, 2026-12-21): the identity is still the gateway MAC alone, read with no permission; only its SOURCE moves from `route` + `arp` (the ARP table is hidden from the app without Local Network permission) to configd's per-service `NetworkSignature`.

## User Stories

- As the operator on my phone's hotspot (no internet, no Tailscale), I want the phone to reach Claudesk over the hotspot, so I can drive it from the couch, the train or the car.
- As the operator, I want to choose which networks Claudesk listens on with one switch per network, so the café's Wi-Fi never gets an open port while home and my hotspot do.
- As the operator, I want the Wi-Fi listener gone the moment I leave a trusted network or untrust it, so a network change never leaves a port open on a network I didn't trust.
- As the phone app, I want to learn the current trusted-Wi-Fi address from `hello`, so I can fall back to it next time without re-scanning a QR.

## Acceptance Criteria

**Network identity (5.1)**
1. Claudesk reads the current local network from the default route: its interface, the interface's IPv4 address and subnet, and the gateway's MAC address. It needs no permission and does not use CoreWLAN or the SSID.
2. **A network's identity is the SHA-256 of its gateway MAC alone** (operator, 2026-12-21: see Asked). The subnet is stored and shown, never compared. `link.json`'s `trusted_networks[]` keeps its existing shape (`gateway_mac_sha256`, `subnet`, `label`, `trusted`); `subnet` is refreshed to the last value seen.
3. In each of these cases there is no current local network, so no Wi-Fi listener: no default route; a default route through a `utun*` interface (a Tailscale exit node or a VPN); a gateway with no ARP entry; a default-route interface with no IPv4 address.
4. The network is read **only while the link is on**. It is read outside the controller's state lock, and off any main-thread path.

**Listener (5.2)**
5. The Wi-Fi listener exists iff all of these hold: the existing bind decision holds (on ∧ (paired ∨ pairing open) ∧ key readable), there is a current local network, and that network is trusted. It binds `<interface IPv4>:<link.json port>`, the same port as the tailnet listener. It never binds `0.0.0.0` or `::`.
6. The tailnet and Wi-Fi listeners are independent. Either can be up while the other is down. **A missing tailnet address no longer stops the Wi-Fi listener.** On a trusted network with Tailscale down, the link listens on Wi-Fi alone, and the sheet notes that the tailnet is missing as a note, not as a failure.
7. On any change to the current network (a different gateway MAC, a different interface address, or no network at all), the poll **first** drops the Wi-Fi listener and **then** re-evaluates. Untrusting the current network, or turning the link off, drops it at once without waiting for the poll.
8. **A session that came in through the Wi-Fi listener closes when that listener stops.** A tailnet session is untouched when the Wi-Fi listener stops, and a Wi-Fi session is untouched when the tailnet listener stops. (Today one `serving` epoch closes everything.)
9. A port taken on one address is reported in plain words, naming the port and which listener (tailnet or Wi-Fi), as WP2 already does for the tailnet. The other listener still comes up.
10. **QR:** the pairing URI carries `lan=<host:port>` only while the Wi-Fi listener is up, and `ts=` only while the tailnet listener is up. With neither up, no code is shown (the existing "cannot start" path). The sheet shows every address the QR carries.
11. **`hello.lan`** (§E delta 12) carries the Wi-Fi listener's `host:port` while it is up and is **absent** (not `null`) otherwise. A test covers both. Like every address, it never reaches a log line.

**Phone sheet (5.3)**
12. While the link is on and the key is readable (the sheet's paired and unpaired modes), the sheet shows a **Trusted networks** section:
    - **This network:** its label, or its subnet when it has no label. A **Trust** switch (default off, no confirm). A label field (saved on blur/Enter, at most 64 characters). When there is no current local network: "Not on a local network" and no switch.
    - **Other networks:** every stored network other than the current one, each with its label or subnet, its Trust switch and a **Forget** button (no confirm: nothing is lost that one switch on that network cannot bring back).
    - Whether the Wi-Fi listener is up, in words ("Listening on this network" / "Not listening on this network"). The address appears only where the QR's addresses already appear.
13. A network is **stored only once the operator acts on it** (turns Trust on or gives it a label). Merely visiting a network writes nothing.
14. Untrusting the current network drops the Wi-Fi listener and any Wi-Fi session at once (AC 7, 8). The sheet's state updates through the existing `companion-link-state` event.
15. With the link off, or the key unreadable, the section is absent (Core Principle 7: no dead controls).

**Trust until I leave (added by the operator at Phase 2 verify-human, 2026-12-21)**
21. On "This network", when it is neither saved nor trusted, a **Trust until I leave** button trusts it for now WITHOUT storing it: nothing is written to `link.json`. While active, the row says "Trusted until you leave this network", the Trust switch shows on, and the Wi-Fi listener is up as usual.
22. The temporary trust ends by itself when the Mac leaves that network (a different gateway, or no network), when the link turns off, or when Claudesk restarts (it was never saved). Unticking Trust ends it early. **Keep**, or giving it a name, turns it into a normal saved, trusted network. Why (operator): a Pixel hotspot gets a new MAC on every start, so a stored trust would never match again and only piles up rows to Forget.

**Folded review findings**
16. **Overall request deadline:** every in-flight phone request has one deadline (the bridge's `reply_timeout` plus the activation settle), applied in the server around `route()`. At the deadline the phone receives `timeout` in plain words and the next queued request starts. The work that timed out may still finish on the main thread, but the phone has already had its one answer, so nothing more is sent.
17. **Picker:** the phone's `move` / `enter` read the same `rowList` the render uses. There is one derivation of the visible rows, and a test fails if the phone's `enter` and ⏎ could open different rows.
18. **WP2 MINORs:** `Running` stores the port it was asked to bind, and the "already listening" check compares that (no `port_override == Some(0)` branch). A failed key write is held as its own state, retried only on an operator action (Try again, sheet open, link on), never on the tick. `pairing_open` opens the pairing window only once at least one listener is bound.

**Verification (5.4, 5.5)**
19. Tests (`pnpm verify:auto` green, each guard mutation-proven on its own, the mutation landing in executable code):
    - the `route`/`arp` parser on captured-shaped input with placeholders only (`192.0.2.x`, locally-administered `02:00:…` MACs), covering AC 3's every no-network case
    - the bind decision table (trusted / untrusted × changed / unchanged × tailnet up / down)
    - a simulated network change closes the Wi-Fi listener and its session, leaving a tailnet session up
    - untrust closes the Wi-Fi listener at once
    - over real TLS on loopback, a session accepted on the "Wi-Fi" listener closes when that listener stops
    - `hello.lan` present and absent
    - `lan=` / `ts=` in the URI
    - the request deadline answers `timeout` and the next request runs
    - the picker's single derivation
    - the network commands in `sync_commands_do_not_block.rs`
    - the secrets-out-of-logs guard extended to `lan`, the gateway MAC and its hash, the subnet and the network label
20. Live on `pnpm tauri:dev` with the stand-in phone:
    - on a trusted network the stand-in connects on the Wi-Fi address, and `hello.lan` names it
    - after untrust, `lsof -nP -iTCP -sTCP:LISTEN` shows only the tailnet listener
    - with the link off, `lsof` shows no Claudesk listener
    - switching to the operator's phone hotspot (untrusted, then trusted) and back. **This leg needs the operator** (it moves the Mac's own network). It records whether the hotspot's gateway MAC survives a hotspot restart, which is the open question below.

## Out of Scope

- `SCDynamicStore` push notifications (the 5 s poll stays; arch §B's upgrade path).
- Bonjour / mDNS (arch §B, §E delta 10).
- IPv6 on the local network: the Wi-Fi listener is IPv4 only.
- SSID or network names from CoreWLAN (needs Location Services).
- More than one local network at once (Ethernet and Wi-Fi together): only the default route's network counts.
- Auto-trust of any network, including the phone's own hotspot.
- The other WP4 review findings (the no-block guard rename, the 7 MINORs) and the WP2 `tls12` comment: those stay in the backlog for a paydown.
- The real phone (WBS 6.6) and the installed-build checks (WP6).

## Technical Constraints

- **Network read:** `/sbin/route -n get default` and `/usr/sbin/arp -n <gateway>`, called by **absolute path**. A GUI-launched app has a minimal PATH; `env_path` fixes it app-wide, but absolute paths don't depend on that. Research verified both on this Mac 2026-12-18 with no prompt and no permission. The plan may instead read the same data in process (`sysctl` `NET_RT_FLAGS` / `PF_ROUTE`) if it can be done without new `unsafe` breadth. Either way a pure parser is tested on captured-shaped input. The interface's address and netmask come from `getifaddrs`, extending `net::interface_addrs` to carry the netmask.
- **Threading** (CLAUDE.md, the main-thread rule):
  - the poll's process spawns run on a blocking worker (`spawn_blocking`), never on a tokio core worker or the main thread
  - the network is read **before** the state lock is taken, never while holding it, because sync commands (main thread) take that lock
  - the new sync commands (`companion_network_trust`, `_label`, `_forget`) only edit state and apply the bind decision with the last network read, so they spawn nothing
  - `sync_commands_do_not_block.rs` covers them
- **Server: one epoch per listener.** `LiveSlot.serving: Option<u64>` becomes a set of serving epochs. `LiveConn` records the epoch it was accepted on. `stop_serving(epoch)` closes the live session only if it came from that epoch. The WP3 "handshake in flight at link-off never becomes a session" property must hold per listener (its test is extended, not replaced).
- **`hello.lan`** is built from shared state the controller updates when the Wi-Fi listener starts or stops, read by `authenticated()` when it writes `hello`. `OutMsg::Hello` gains `lan: Option<String>` with `skip_serializing_if`.
- **Bind decision.** It stays ONE function: `net::should_listen` plus a pure Wi-Fi predicate (`should_listen_wifi(base, network_trusted)`) and a pure "network changed" comparison, all table-tested. `apply_bind_decision` becomes one routine that handles both listeners (no copy-paste of the bind path).
- **No secrets or identifiers in logs** (the `log` funnel): no address, MAC, MAC hash, subnet or label, only counts and events ("wifi listener started", "network changed").
- **Public repo:** no real MAC, address, subnet or network label in any fixture, test, WIP evidence or commit message. Placeholders only (CLAUDE.md, WBS standing rules). Run the staged-blob identifier grep before any push.
- **Webview:** `LinkStateView` gains `network: { id, label, subnet, trusted } | null`, `networks: [...]` (other stored ones), `wifi_listening: bool` and `tailnet_missing: bool`. `id` = the MAC hash, not a secret but never shown. The model and render stay in `phoneSheetModel.ts` / `PhoneSheet.tsx`, with jsdom renders for the section's presence, absence and states.
- **No 3rd-party API:** the phone app's protocol is ours (cross-workspace). Two items go in a note to the companion workspace after the WP ships: `lan=` / `hello.lan` are live, and **`ts=` may be absent** from a QR shown while Tailscale is down (AC 10). That note also covers the pending "WP4 is on `main`".
- **Priors:**
  - `[PRIOR: gate-substrate-dependent-feature-class-behind-default-off-opt-in]`: every network starts untrusted, with nothing bound. Agrees.
  - `[PRIOR: confirm-before-an-irreversible-loss]`: Trust, untrust and Forget do **not** confirm (nothing is lost that one switch cannot restore). Agrees with WBS 5.3.
  - `[PRIOR: a-silent-non-action-must-not-read-as-done]`: a Wi-Fi port taken, no local network, and the tailnet missing are each said in plain words. Agrees.
  - `[PRIOR: guard-the-trust-boundary-not-each-action]`: the gate is the pinned handshake, so matching a network by MAC alone (AC 2) adds no exposure beyond a port that refuses unpinned handshakes. Agrees.
  - `[PRIOR: background-work-only-for-what-is-on-screen]`: does not fire. The 5 s poll is a security close (WBS priors note).

## Asked

1. **How is a trusted network recognised?** The arch says `(gateway MAC, subnet)`; an Android hotspot probably randomises its subnet per start (MED, unchecked). **Answer (operator, 2026-12-21): gateway MAC only.** The subnet is stored and shown, not compared. Arch §B is revised to match at finalize (§B "Trusted network identity").

## Assumed (defaults taken without asking — flag any that are wrong)

- **A Wi-Fi session closes when its listener stops** (AC 8), including on untrust, so an untrusted network never keeps a live session.
- **Networks are stored only when acted on** (AC 13), not every network visited, so `link.json` does not become a list of every café the Mac joined.
- **Forget exists** for stored, non-current networks, with no confirm (it pairs with Trust, `[PRIOR: paired-actions-need-paired-affordances]`; nothing irreversible is lost).
- **The label defaults to empty**, shown as the subnet. At most 64 characters (the phone-label cap's number).
- **The Wi-Fi listener uses the same port** as the tailnet one (`link.json` `port`). No second port.
- **A missing tailnet address becomes a note, not a blocker** (AC 6). The QR then carries `lan=` without `ts=`, and the phone side is told.
- **An exit node or VPN as the default route means no local network** (AC 3). The operator can still use the tailnet.
- **The unsalted MAC hash is accepted as is:** a MAC is guessable, so the hash is an identifier, not a secret. Nothing here relies on it being secret (the security is the pinned handshake).
- **The request deadline is `reply_timeout` + the activation settle** (about 5.5 s), one constant in `Timings`, not a new setting.
- **The three WP2 MINORs are folded in**, because the rebind code they sit in is rewritten here. `tls12` and the WP4 MINORs are not.

## Open Questions

- [x] **Does the operator's Android hotspot keep its gateway MAC across hotspot restarts?** — ANSWERED 2026-12-21 (P2.verify-human.3): **no**, not with its default setting (a restart shows a new network). Remedy: the hotspot's MAC set to the device MAC (operator's call, pre-agreed); re-check then. MAC-only matching (AC 2) depends on it. Settled by AC 20's hotspot leg (operator-assisted). If the MAC also changes per start, the hotspot cannot be recognised by any permission-free identity. **Operator (2026-12-21): the hotspot is probably on Android's default (randomized MAC); if it changes, switching the hotspot to a fixed/device MAC is acceptable.** The hotspot is used only occasionally, with only the Mac on it. So a changing MAC is a phone setting to flip, not a redesign: the live check records it, and the fix is the operator's setting.
- [ ] *(Not blocking)* Does the phone app accept a QR without `ts=`? Asked in the post-ship note; until it does, pairing happens with Tailscale up, as today.

## Work Tree

- [x] Phase 1: the Rust core — network identity, two listeners, `hello.lan`, the request deadline  <!-- status: done -->
  **Observable outcomes:**
  - CLI: `cargo test companion_link` passes. New tests:
    - `net` parsers on captured-shaped `route -n get default` / `arp -n` text (placeholders only) → gateway + interface + MAC hash; every AC 3 no-network case (no default, `utun*` default, no ARP entry / `(incomplete)`, no IPv4) → `None`
    - `should_listen_wifi` + `network_changed` tables
    - over real TLS on loopback, two listeners (two loopback addresses standing in for tailnet and Wi-Fi):
      - a session accepted on the "Wi-Fi" listener closes when that listener stops, while a "tailnet" session survives
      - a handshake in flight at a listener's stop never becomes a session, per listener
      - a simulated network change (the injected network source flips) drops the Wi-Fi listener on the next tick, and untrust drops it with no tick
      - with no tailnet address and a trusted network, the Wi-Fi listener alone is up and the state says `tailnet_missing`
      - `hello` carries `lan` while the Wi-Fi listener is up and has no `lan` key otherwise
    - the pairing URI carries `ts=` / `lan=` exactly when each listener is up
    - a routed request that never answers gets `timeout` at the overall deadline and the next queued request is answered
    - a failed key write is not retried on `tick` (count the store's writes) but is on `key_retry`
    - `pairing_open` with no listener opens no pairing window (`policy` stays closed)
    - the "already listening" check has no `port_override` branch (a listener asked for port P is compared to P)
    - a network is written to `link.json` only by trust / label, and forget removes it
    - the secrets-out-of-logs guard also covers the `lan` address, the gateway MAC + its hash, the subnet and the network label
  - CLI: `cargo test --test sync_commands_do_not_block --test companion_link_wiring` passes with `companion_network_trust`, `companion_network_label` and `companion_network_forget` in both tables.
  - CLI: `pnpm verify:auto` exits 0.
  - CLI (state-changing, dev app `pnpm tauri:dev` + the dev `link.json`; the stand-in re-paired against the dev build): `lsof -nP -iTCP -sTCP:LISTEN -a -p <dev pid>` shows exactly one listener (the tailnet address). Then, via the bridge:
    - `invoke("companion_network_trust", {id: <current>, trusted: true})` → `lsof` shows a second listener on the default-route interface's IPv4, same port, and no `*` / `0.0.0.0` / `::`
    - `client.py watch --via lan` connects on that address, and its printed `hello` shows `lan: <present>`
    - `trusted: false` → `lsof` shows only the tailnet listener again, and the `--via lan` session has ended
    - `companion_set_enabled(false)` → `lsof` shows no Claudesk listener
  **Alignment questions:**
  - none (no operator-visible surface in this phase)
  - [x] P1.1 ⚙️ **Re-done at F9b (2026-12-21):** the network is read from configd, not `route`/`arp`: `scutil` `show State:/Network/Global/IPv4` → `PrimaryService` (UUID chars only, since it is spliced into the next line), then `show State:/Network/Service/<id>/IPv4` → `NetworkSignature`'s `IPv4.RouterHardwareAddress` (NEVER the `ARPResolvedHardwareAddress` field), `InterfaceName` (`utun*` → none), `Addresses[0]`, `SubnetMasks[0]`. The `route`/`arp` parsers and the `getifaddrs` netmask plumbing were removed. New mutants N1–N5 all killed (utun accepted, MAC from the ARP-resolved field, octets unpadded, identity including the address, any service id accepted). The no-block guard mutant now reports `… → read_local_network → scutil_show → wait_with_output`. Original task text: `net.rs`: `interface_addrs` gains the IPv4 netmask; pure `parse_route_default` / `parse_arp_mac`; `LocalNetwork { iface, addr, subnet, gateway_mac_sha256 }`; `read_local_network()` running `/sbin/route` and `/usr/sbin/arp` by absolute path (`utun*` default → `None`); pure `should_listen_wifi` and `network_changed`  <!-- status: done -->
  - [x] P1.2 `server.rs` + `protocol.rs`: `LiveSlot.serving` becomes a set; `LiveConn.epoch`; `stop_serving(epoch)` closes only that listener's session; a shared `lan` slot read when writing `hello`; `OutMsg::Hello.lan` (`skip_serializing_if`); `Timings.request_deadline` wrapping the in-flight future → `timeout` (folded WP4 MAJOR)  <!-- status: done -->
  - [x] P1.3 `controller.rs`: one bind routine for both listeners (`Running` per kind, storing its requested port; WP2 MINOR); the tailnet missing no longer blocks Wi-Fi; `KeyState::WriteFailed` cleared only by an operator action (WP2 MINOR); `pairing_open` opens the window only once a listener is bound (WP2 MINOR); `tick_with(network)`: a network change drops Wi-Fi FIRST; `network_trust` / `_label` / `_forget` (stored only when acted on, subnet refreshed, label ≤ 64 chars); `LinkStateView` += `network`, `networks`, `wifi_listening`, `tailnet_missing`; the network source is injectable (`ControllerOptions`) for tests  <!-- status: done -->
  - [x] P1.4 `commands.rs`: the poll reads the network on a blocking worker (`spawn_blocking`) BEFORE the controller's lock, only while the link is on, then `tick_with`; the pairing URI's optional `ts=` / `lan=`; `PairingQr.address` lists every address; three new sync commands registered in `lib.rs`; the no-block + wiring tables  <!-- status: done -->
  - [x] P1.5 Stand-in `tooling/companion-client/client.py`: store `lan` from the QR and from `hello`; `--via lan|ts` on every command; print `hello`'s `lan` as `<present>` / absent, never the address  <!-- status: done -->
  - [x] P1.6 Tests per the outcomes above; each guard mutation-proven on its own  <!-- status: done -->
  ⚙️ **Build notes (2026-12-21):**
  - **Mutants.** 19 single mutants, each confirmed landed and restored by shasum (scratchpad runner `mut.sh`). Every one killed except **M4**, "trust also compares the subnet". M4 is EQUIVALENT: the tick copies the current subnet into the stored row before any comparison, so for this rule a subnet comparison behaves exactly like none. The real risk, a subnet leaking into the identity, is **M4b** (`network_id` over MAC + address), killed by `the_identity_is_the_gateway_mac_alone_not_the_subnet`. **M15** (utun default accepted) first SURVIVED, because the test's interface list had no IPv4 on that utun. The test now gives the utun an address plus a positive control, and the mutant is killed.
  - **No-block guard made able to see the poll.** Production calls `net::read_local_network` BY NAME (`ControllerOptions.network_source` is `None` in production, a stand-in in tests). An injected closure called through a field is invisible to `sync_commands_do_not_block.rs`. Mutant `set_enabled → self.tick()` is now flagged with the full path `companion_set_enabled → set_enabled → tick → read_network → read_local_network → run_tool → output`.
  - **The two log-capture tests are serialized** (`LOG_CAPTURE_SERIAL`): the capture is one global sink, and a guard's drop ended the other test's capture.
  - **`request_deadline` is 7 s,** not the spec's "~5.5 s": `reply_timeout` (5 s) plus up to two main-thread focus reads with the 120 ms + 400 ms settles. One `Timings` field.
  - **Try again retries a failed key write at once** (it is an operator action). The tick never does.
  - **PairingQr `address` → `addresses`** (string list): the sheet joins them with " · " until Phase 2.
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 in 85 s, after the final `cargo fmt` (lint, format:check, tsc, check:link, vitest `Tests 4559 passed (4559)`, cargo fmt --check, clippy --all-targets -D warnings, cargo test: 13× `test result: ok`)
    — evidence: `cargo test --lib companion_link` → exit 0, `119 passed; 0 failed`
    — evidence: `cargo test --test sync_commands_do_not_block --test companion_link_wiring` → exit 0, `24 passed` + `2 passed` (the three network commands registered and seen by the no-block guard)
    — evidence: `python3 -I -m py_compile tooling/companion-client/client.py` → exit 0; `vitest run src/companion` → `83 passed (83)`
    — evidence (re-run after the F9b network-source fix): `pnpm verify:auto` → EXIT=0 in 79 s; vitest `4559 passed`; cargo lib `1778 passed; 0 failed; 5 ignored` (the 5th ignored is the live `live_local_network_reads_with_no_permission`); 13× `test result: ok`
    — evidence: `cargo test --lib companion_link::net` → `10 passed; 1 ignored`; `--ignored live_local_network` → `local network found: true`
  - [x] verify-self  <!-- status: done after F9b (1 BLOCKING found + fixed: the ARP table is hidden from the app) -->
    - [x] CLI `cargo test --lib companion_link` (all 23 new tests named + ok) — evidence: runner subagent, exit 0, `119 passed; 0 failed`
    - [x] CLI no-block + wiring, the three commands in `commands.rs` and `generate_handler!` — evidence: `24 passed` + `2 passed`; lib.rs:750-752
    - [x] CLI `pnpm verify:auto` — evidence: exit 0, vitest `4559 passed`, cargo lib `1778 passed; 0 failed; 4 ignored`
    - [x] Public-repo scan of the diff (MACs and IPv4s are placeholders only) — evidence: runner subagent grep; the only off-list value, `192.0.0.0`, is a computed /16 mask result in a test
    - [x] Live dev app: on a network, `companion_link_state().network` is set  <!-- status: re-verified after F9b -->
      — first run FAILED (BLOCKING): `network: null` on every tick. The ARP table is hidden from a process without Local Network permission (see Discoveries). F9b: the read moved to configd's `NetworkSignature` via `/usr/sbin/scutil`.
      — re-verify evidence (build's gate, 2026-12-21): the relaunched dev app logged `companion-link: network changed` on its first poll; the bridge read `companion_link_state()` → `network: {id: 64 hex, trusted: false, label: "", subnet: n.n.n.n/n}`, `wifi_listening: false`, `last_error: null`. The ignored `live_local_network_reads_with_no_permission` test (a non-shell process) → `local network found: true`.
    - [x] Live leg on the dev app (PID started 11:21:22; the stand-in re-paired into the session scratchpad; addresses masked in all evidence) — orchestrator-driven, because the `tauri` bridge does not reach subagents
      — evidence: pairing on an UNTRUSTED network → the QR's `dev_uri` has `ts=` and no `&lan=` (1 address); the first `hello` has no `lan` key
      — evidence: `lsof -iTCP -sTCP:LISTEN -a -p <dev>` before trust → `<TAILNET>:47824` (+ the dev MCP bridge `127.0.0.1:9223`)
      — evidence: `companion_network_trust(<current id>, true)` → `{wifi_listening: true, trusted: true, last_error: null}`; `lsof` → 3 listeners, `<WIFI>:47824` where `<WIFI>` = the primary service's IPv4 read independently via `scutil`, same port; wildcard binds (`*`, `0.0.0.0`, `::`) = 0
      — evidence: `client.py watch` (tailnet) → `hello … "lan": "<present>"`, and `pairing.json` now holds `lan`; `client.py watch --via lan` → `hello` + `workspaces`; with one held open, `lsof -sTCP:ESTABLISHED` shows 1 connection on `<WIFI>:47824->`
      — evidence: untrust mid-session → `lsof` shows only `<TAILNET>:47824` (+ bridge); the held `--via lan` session printed `[closed by Claudesk]` within ~2 s of its 25 s window; the next tailnet `hello` has no `lan` and the stand-in dropped its stored `lan`
      — evidence: `companion_set_enabled(false)` → `lsof` shows only the dev MCP bridge `127.0.0.1:9223` (NO link listener); `set_enabled(true)` → `<TAILNET>:47824` back, and `companion-link: network changed` logged at once (the refresh-on-enable read), the row still untrusted
      — evidence: the dev app's 17 `companion-link` log lines contain 0 IPs, MACs, 64-hex hashes or CIDRs; the dev `link.json` holds 1 row (untrusted, label "", subnet set, 64-hex id), stored only because the operator-equivalent Trust acted on it
  - [x] verify-human  <!-- status: done --> — zero admissible leaves (F11)
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — suite not long (runtimes.md `pnpm verify:auto` Last: 79s, < 300s)
    — new: `turning_the_link_on_reads_the_network_at_once_not_at_the_next_poll` (controller; no `tick()` called, so only the read scheduled by `set_enabled(true)` / `pairing_open` from off can fill `network`; mutants Q1 enable and Q2 sheet-open each killed alone); `scutil_is_spawned_by_absolute_path_with_the_key_on_stdin` (net; the real spawn → stdin → wait path on a key no machine has → "No such key" → no network; mutant Q3 "key never written" killed)
    — existing coverage kept (not duplicated): every other verified behaviour already has a loopback-TLS or table test from build (the 23 named tests + N1–N5)
    — no integration-boundary gap: the consuming surfaces (`commands::pairing_qr` → the QR, `hello` over real TLS, the listener sockets) are exercised end-to-end by `the_pairing_qr_carries_both_addresses_tailnet_first`, `no_tailnet_and_a_trusted_network_listens_on_wifi_alone_with_a_note`, `trusting_binds_the_wifi_address_and_hello_carries_lan_only_while_it_is_up`
    — evidence: `pnpm verify:auto` → EXIT=0 in 75 s; vitest `4559 passed`; cargo lib `1780 passed; 0 failed; 5 ignored`; 13× `test result: ok`

- [x] Phase 2: the Phone sheet's Trusted networks section, the picker's one row list, and the network-change run  <!-- status: done -->
  **Observable outcomes:**
  - CLI: `pnpm vitest run src/companion src/components/picker` passes. New tests:
    - jsdom renders of the section: present in the paired and unpaired modes, absent with the link off and with the key unreadable
    - "This network" with a Trust switch + label field, or "Not on a local network" with no switch
    - other networks, each with Trust + Forget
    - "Listening on this network" / "Not listening on this network"
    - the tailnet-missing note
    - the QR's address line listing both addresses
    - Trust / Forget / label call their command wrappers with the network's `id`
    - the picker: the phone's `move` / `enter` and ⏎ open the same row through a filter + open-group reorder. The test fails if the handle derives its own list (mutation: restore the effect's `orderPickerRows` call over a different filter).
  - CLI: `pnpm verify:auto` exits 0.
  - Browser (dev app via the `tauri` MCP bridge, the sheet opened with ⌘⇧M via `menu` emit):
    - the DOM shows the Trusted networks section with the current network's subnet as its label
    - clicking Trust (`el.click()`) → the words read "Listening on this network" and `lsof` shows the Wi-Fi listener
    - typing a label + Enter → the row shows it, and the dev `link.json` row has it
    - clicking Trust again → "Not listening on this network", and `lsof` shows only the tailnet listener
    - Forget on a stored non-current row removes it from the DOM and from `link.json` (a placeholder row seeded into the dev `link.json` before launch: state-changing, dev `link.json` only)
  - CLI (stand-in): with the current network trusted, `client.py --via lan watch` receives `hello` with `lan` present and the tile list matching the filmstrip.
  **Alignment questions:**
  - Assumed defaults in action: **a network is saved only once you trust or label it; Forget needs no confirm; an unlabeled network shows its subnet.** Now that you see the section, still what you want?
  - **The hotspot leg (operator-assisted; it moves the Mac's own network):**
    1. You join the Mac to your phone's hotspot. The sheet shows it as a new, untrusted network and `lsof` shows no Wi-Fi listener.
    2. Trust it → the stand-in connects `--via lan`.
    3. Turn the hotspot off and on again and rejoin → is it still recognised as trusted? (This settles the spec's open question about the gateway MAC.)
    4. Back on home Wi-Fi → the hotspot's listener is gone and the home network's trust state is unchanged.
  - **(decision)** Trusting or untrusting THIS network while a pairing code shows (unpaired sheet) fetches a NEW code at once, because the old QR's `lan=` would be stale. The old code was never scanned; another network's switch never does this. The spec was silent here; agent's choice. Keep it?
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — the sheet is the only way to trust a network
  - Requirements unchanged: yes
  - Solution still feasible: yes — Phase 1 exposes `network` / `networks` / `wifi_listening` / `tailnet_missing` and the three commands
  - No superior alternative discovered: yes
  **Verdict:** proceed
  - [x] P2.1 `linkState.ts`: the new view fields + `networkTrust` / `networkLabel` / `networkForget` wrappers  <!-- status: done -->
  - [x] P2.2 `phoneSheetModel.ts` + `PhoneSheet.tsx`: the Trusted networks section (This network / Other networks / listening words / tailnet-missing note); the QR's address line shows `ts` and `lan`  <!-- status: done -->
  - [x] P2.3 `ProjectPicker.tsx`: the phone's handle reads render's `rowList` (written to a ref in an effect), with no second `filter` + `orderPickerRows` (folded WP4 MAJOR)  <!-- status: done -->
  - [x] P2.4 Tests per the outcomes above; mutation-proven  <!-- status: done -->
  - [ ] P2.5 **Trust until I leave** (AC 21–22; the operator's request at verify-human, 2026-12-21, "go"): Rust `temp_trust` (the current network's id, never persisted), cleared when the network's id changes or goes away, on link off, untrust, Keep, name or Forget; `NetworkView.temporary`; the command `companion_network_trust_until_leave`; the sheet's button, the "Trusted until you leave this network" note and Keep. Tests + mutants; live on the dev app (office network: trust until I leave → listener up, `link.json` unchanged; link off/on → ended)  <!-- status: done -->
    ⚙️ **Built 2026-12-21:** Rust `CtrlState.temp_trust` (never persisted; `current_trusted` ORs it in; cleared in `tick_with` when the read network's id differs or it is gone, in `set_enabled(false)`, and via `take_temp_trust` in untrust / Keep (trust true) / a name (saves it TRUSTED) / Forget); untick of an unsaved temporary trust stores NO row; `NetworkView.temporary`; `companion_network_trust_until_leave` (only the current network, refused when already trusted for good). Sheet: "Trust until I leave" on the Forget row's slot (unsaved + untrusted only), and while active a "Trusted until you leave this network" line with **Keep**; a temp trust while a code shows fetches a new code (same rule as Trust).
    — tests: Rust `trust_until_i_leave_listens_stores_nothing_and_ends_when_the_mac_leaves`, `a_temporary_trust_ends_on_link_off_or_untrust_and_keep_or_a_name_saves_it`; jsdom ×3 (offered only when unsaved + untrusted; the note, switch on, Keep → trust true, untick → trust false; a new code while one shows). Mutants T1–T6 (leaving keeps it, link off keeps it, untick stores a row, a name drops the trust, temp trust does not bind, temp trust written to link.json) and U1–U3 (button on a saved network, Keep sends untrust, no new code), each killed alone.
    — evidence: `pnpm verify:auto` → EXIT=0 in 81 s; vitest `4576 passed`; cargo lib `1783 passed`; no-block + wiring guards green with the new command
    — evidence (live, dev app; `link.json` copied aside first, as declared): `office` forgotten → "This network" unsaved, "Trust until I leave" offered → clicked → `lsof` `<TAILNET>:47824` + `<LAN>:47824`, `link.json` rows `[('hotspot', True)]` (nothing written), the stand-in's tailnet `hello` has `lan` and `--via lan` connects, the sheet shows Trust on + "Trusted until you leave this network" + Keep. Screenshot: `/private/tmp/claude-501/s/576288565103/scratchpad/p2-sheet-trust-until-leave.png`. Link off → on → only `<TAILNET>:47824`, the sheet back to unsaved/untrusted with the button offered (the temp trust ended). Restored through the sheet (Trust + name "office") → the same row set as the copy; Wi-Fi listener back; 0 log lines with a name, IP, MAC or hash
  ⚙️ **Build notes (2026-12-21):**
  - **Picker.** The visible rows are ONE `useMemo` in the hook section (`rows.ordered` for the render's groups, `rows.list` for ↑/↓/⏎ AND the phone's `pickRef`). A plain const between hooks makes the React Compiler skip the component (memory). A behaviour test cannot see a second identical derivation (an equivalent mutant), so `pickerOneRowList.test.ts` guards the SOURCE: one `orderPickerRows(` call and one `matchesFilter(` call, comments stripped, with a positive control. Mutant F1 (the handle derives its own list again) is killed by the source guard only, as expected; `pickerSelectionWiring` gained "after a filter, the phone's enter opens exactly the highlighted row".
  - **Sheet.** `networksSection` / `networkName` / `trustChangeNeedsNewCode` are pure, in `phoneSheetModel.ts`; `PhoneSheet.tsx` only renders them. Mutants F2–F9 were each killed alone (section in off/keyless, never / always a new code, an unchanged label saved, trust inverted, listening words swapped, note always shown, rows always by subnet, Forget with the wrong id).
  - **The label input spreads `NO_TEXT_ASSIST`** (the project's population guard caught its absence: WebKit would autocorrect a network name).
  - **`teardownLive` must be AWAITED inside a test** (a loop of mounts): un-awaited, the portaled sheets leaked into later tests (6 false failures, fixed in the test).
  — evidence: `pnpm verify:auto` → EXIT=0 in 65 s; vitest `4572 passed (4572)`; 13× cargo `test result: ok`
  - [x] verify-auto  <!-- status: done -->
    — evidence: `pnpm verify:auto` → EXIT=0 in 65 s on this exact tree (after the `NO_TEXT_ASSIST` fix); vitest `4572 passed`; 13× cargo `test result: ok`
    — evidence: `tsc --noEmit` → exit 0; `eslint src/companion ProjectPicker.tsx + the two picker tests` → exit 0
    — evidence: `vitest run src/companion pickerOneRowList pickerSelectionWiring noTextAssist` → `14 files, 111 passed`
    — evidence (after the F12 Forget fix): `pnpm verify:auto` → EXIT=0 in 78 s; vitest `4573 passed`; cargo lib `1781 passed; 0 failed; 5 ignored`; 13× `test result: ok`
    — evidence (after P2.5): `pnpm verify:auto` → EXIT=0 in 81 s on this exact tree; `tsc --noEmit` → 0; `eslint src/companion` → 0; `vitest phoneSheetNetworks` → `14 passed`
  - [x] verify-self  <!-- status: done (1 UNVERIFIED: undrivable — the hotspot leg) -->
    - [x] CLI vitest (runner subagent): the 13 new tests named and ✓ — evidence: `vitest run src/companion src/components/picker pickerSelectionWiring noTextAssist --reporter=verbose` → exit 0, `51 files, 414 passed`
    - [x] CLI `tsc --noEmit` + `eslint src/companion src/components/picker` → both exit 0 (runner); `pnpm verify:auto` → EXIT=0, 65 s on this exact tree (verify-auto)
    - [x] Public-repo scan of `git diff -- src/ tooling/` + the untracked test files — evidence: no MAC, IPv4 only 192.0.2.0 / 198.51.100.0, no 64-hex run (runner)
    - [x] Browser (dev app, PID started 11:36:15; a placeholder row seeded into the dev `link.json` before launch, as declared; the sheet opened by emitting `menu` `app.pairPhone`, which is the native menu's own channel) — orchestrator-driven via the bridge
      — evidence: DOM `phone-sheet` mode `paired`; the section present; "This network" with an unchecked Trust, the label field's placeholder = the subnet (`n.n.n.n/n`), "Not listening on this network"; one other row "placeholder-forget" with Trust + Forget; no errors. Screenshot: `/private/tmp/claude-501/s/576288565103/scratchpad/p2-sheet-untrusted.png` (looked at: the section sits under the paired details, the sheet's own type and buttons)
      — evidence: `el.click()` on Trust → the switch checked, "Listening on this network"; `lsof` → `<TAILNET>:47824` + `<LAN>:47824` (+ the dev bridge)
      — evidence: label typed + Enter → the field kept "placeholder-home" and lost focus; the dev `link.json` row → `('placeholder-home', trusted)`
      — evidence: Trust clicked again → unchecked, "Not listening on this network"; `lsof` → only `<TAILNET>:47824` (+ bridge)
      — evidence: Forget on "placeholder-forget" → gone from the DOM, and the `link.json` rows → `[('placeholder-home', False)]`. Screenshot: `/private/tmp/claude-501/s/576288565103/scratchpad/p2-sheet-labelled.png`
      — evidence: the 8 `companion-link` log lines contain no label, IP, MAC or hash
    - [x] CLI (stand-in) with this network trusted: `client.py watch` → `hello … "lan": "<present>"`; `client.py watch --via lan` → `hello` + `workspaces {"items": []}` (no workspace open, so an empty filmstrip: they match) + `focus {panel: picker}`
    - [x] Live picker (the folded WP4 MAJOR): the sheet closed, then `client.py picker down` ×2 → ok, ok; the DOM highlight = index 2 (`scratch-c`) of the rendered rows; `picker up` ×2 → ok (put back). `enter` NOT sent (it would open a workspace and spawn CC); `enter` on the shared list is covered by `pickerSelectionWiring`'s "after a filter, the phone's enter opens exactly the row highlighted on screen"
    - [x] align (a): the Assumed defaults in action — evidence: the two screenshots above, plus the `link.json` row sets before/after (a network stored only once labelled/trusted; Forget with no confirm; an unlabeled network shown by its subnet)
    - [x] align (decision): a Trust change on THIS network while a code shows fetches a new code — evidence: `phoneSheetNetworks.test.tsx` "trusting THIS network while a code shows asks for a new code … another network's switch does not" (`companion_pairing_open` 1 → 2 on this network's switch, unchanged on another's). Not shown live: the dev link is paired, so the code-showing (unpaired) sheet would need an Unpair, which is not a declared state change
    - [x] After the F12 Forget fix (runner subagent + orchestrator): `vitest run src/companion` → `94 passed`, incl. "this network gets Forget once it is stored (trusted or named), not before"; `cargo test --lib companion_link` → `122 passed`, incl. `the_current_network_is_forgettable_once_stored_and_forgetting_it_untrusts_it`; code grep: the button renders only under `networks.current.stored &&` and forgets the current id; `NetworkView.stored` = `row.is_some()` (current) / `true` (others); public-repo scan clean (labels are placeholders; "office"/"hotspot" appear in no test)
      — evidence (live, the re-verify gate): Forget on the operator's stored `office` → removed from `link.json`, Wi-Fi listener stopped, "This network" back to unknown; restored through the sheet → the same row set. Screenshot after restoring: `/private/tmp/claude-501/s/576288565103/scratchpad/p2-sheet-current-forget.png` (looked at: "Listening on this network" with Forget on its row, aligned with the hotspot row's Forget)
    - [x] After P2.5 (runner subagent; the live leg was driven at build through the bridge, recorded under P2.5): `cargo test --lib companion_link` → `124 passed` incl. both temp-trust tests; no-block `24 passed` + wiring `2 passed` with `companion_network_trust_until_leave` declared (commands.rs:190-191) and registered (lib.rs:751); `vitest src/companion` → `97 passed` incl. the 3 new sheet tests; code read: `temp_trust` lives only in `CtrlState` (never in `LinkFile`), one setter (`network_trust_until_leave`, pushes no row), cleared on disable (433), on leaving in `tick_with` (657-659, also when the network is gone), and via `take_temp_trust` in trust/label/forget. (Unpair does not clear it: harmless, as the Mac is still on the network the operator chose.)
      — the runner flagged a test label `"placeholder-hotspot"` against MY over-strict scan rule ("office"/"hotspot" never as a label). It is a generic placeholder, not an operator identifier: reclassified COSMETIC, and renamed to `"placeholder-temp"` anyway (test re-run → `1 passed`; 0 string literals containing office/hotspot remain in the link code, the sheet or the stand-in)
    - [ ] The hotspot leg (join the phone's hotspot → untrusted; trust → `--via lan`; restart the hotspot → still trusted?; back home → the listener is gone)  <!-- status: UNVERIFIED: undrivable — it moves the Mac's OWN network onto the operator's phone hotspot (the operator's device, and the session's connectivity) -->
  - [x] verify-human  <!-- status: done --> — leaves 1–3 approved after the F12 fix ("good", 2026-12-21); hotspot c → the phone's MAC setting (re-check at WP6)
    - [x] P2.verify-human.4 (b) "Trust until I leave" (P2.5, the operator's own request): the button, the note + Keep, and that it ends when you leave / turn the link off. Is this what you meant? — operator: **good** (2026-12-21)
    - [x] P2.verify-human.1 (a/b) The main flow in the running dev app (⌘⇧M → Trusted networks: Trust, name it, untrust), plus its Assumed defaults: a network is saved only once trusted or named; Forget has no confirm; an unnamed network shows its subnet. Still what you want?  <!-- status: done after F12 -->
      — operator (2026-12-21): "how to forget it? I don't see a button for it … I see it later after I switched to hotspot, then the office wifi has the forget button … can I still have the option to forget 'the only network' before I connect to a 2nd one?" The CURRENT network, once stored (trusted or named), has no Forget, so the only way back is to leave the network. Fix: a Forget on "This network" whenever it is stored (`[PRIOR: paired-actions-need-paired-affordances]`: storing it by Trust or a name pairs with un-storing it). The rest of the flow and the defaults: ok.
      — **fixed (F12 build, 2026-12-21):** `NetworkView.stored` (Rust: `row.is_some()` for the current network, always true for the others); the sheet shows **Forget** on "This network" exactly when it is stored, on the listening line's row. Tests: `the_current_network_is_forgettable_once_stored_and_forgetting_it_untrusts_it` (Rust) + "this network gets Forget once it is stored (trusted or named), not before" (jsdom); mutants G1 (always shown), G2 (never shown), G3 (`stored` always true) each killed. Re-verify on the relaunched dev app: on the operator's stored `office` network, the sheet showed Forget → clicked → `link.json` rows `[('hotspot', True)]`, `lsof` only `<TAILNET>:47824`, "This network" back to unknown (no name, Trust off, no Forget); then restored through the sheet (Trust + name "office") → the SAME row set as the pre-check copy (id, label, trusted, subnet), Wi-Fi listener back.
    - [x] P2.verify-human.2 (c, decision) Trust / untrust on THIS network while a pairing code shows → a new code at once (the old QR's `lan=` would be stale). Keep, or leave the code alone? — operator: **keep** (2026-12-21)
    - [x] P2.verify-human.3 (d) The hotspot leg: does the phone's hotspot stay trusted across a hotspot restart (the gateway-MAC question)? — operator (2026-12-21): **a (join → new, untrusted) and b (trust) work; d (back home) done; c FAILS: after a hotspot restart it shows up as a new, different network.** So the phone randomizes the hotspot's MAC per start (Android's default), exactly the open question's risk. Per the operator's earlier ruling ("if we need to change to a fixed MAC configuration, I'd be ok with it"), the remedy is a PHONE setting (the hotspot's MAC → device / non-randomized), not a code change. Accepted as the known behaviour; c is re-checked after the setting is flipped (at WP6 6.5(b) at the latest). Recorded for the companion note and the arch.
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    — new: `phoneSheetWiring.test.tsx` "M21 WP5: the backend's live link-state event reaches the sheet's Trusted networks section, and Trust calls the command". This is the CONSUMING SURFACE: the real App boot (`src/main.tsx`), the backend's `companion-link-state` event → App's single `useCompanionLinkState` → the menu's `app.pairPhone` → the sheet shows the section (and "Trust until I leave") → Trust → `companion_network_trust`. Mutant W1 (the sheet never renders the section) killed.
    — existing coverage kept (not duplicated): every other behaviour verified live or by the operator already has a test from build / F12 / P2.5 (phoneSheetNetworks ×14, pickerOneRowList ×2, pickerSelectionWiring +1, Rust ×4 for the Forget and temp trust)
    — evidence: `pnpm verify:auto` → EXIT=0 in 85 s; vitest `4577 passed`; cargo lib `1783 passed; 0 failed; 5 ignored`; 13× `test result: ok`

## Retrospect
- **What changed in our understanding:** The network identity WP1 and the research "verified" (gateway MAC from `route` + `arp`, no permission) was true only from a SHELL: macOS hides the ARP table from a process without Local Network permission, and the shell rides on its host app's permission. The app needed configd's `NetworkSignature` instead. Second, the operator's real hotspot (Pixel 8a) gets a new MAC on every start, so a stored trust can never match it; "Trust until I leave" (the operator's own request) became the hotspot's path.
- **Assumptions that held:** The design's shape: one listener per address, never a wildcard, a 5 s poll that drops Wi-Fi FIRST, `hello.lan` absent when down, no permission needed to read the gateway MAC (from the right source). Gateway-MAC-only identity (the operator's call at spec) was right; the subnet never mattered.
- **Assumptions that were wrong:** "routing/ARP data, no permission" (WP1/research); "the hotspot keeps its MAC, or a phone setting fixes it" (no such setting on stock Pixel); that the current network needs no Forget (the operator found the gap at verify-human); a test-only `q<T>` generic and un-awaited `teardownLive` in my own tests (both caught before ship).
- **Approach delta:** The network read moved from `route`/`arp` to `scutil` at an F9b back-loop (verify-self found the dev app read no network). Phase 2 grew two operator-driven additions after verify-human: Forget on the current network (F12) and "Trust until I leave" (P2.5). The verify-self live legs ran in the orchestrator (the `tauri` bridge does not reach subagents); runner subagents covered the CLI outcomes and caught one over-strict scan rule of my own.

## Communicate
> **Feature complete:** M21 WP5, trusted Wi-Fi, has shipped (`0a2bff2` + `8644c49`, on `main`, not pushed). Claudesk's phone link now also listens on the Mac's local network while the operator trusts it, so the phone reaches Claudesk on a hotspot or with Tailscale down; the Phone sheet (⌘⇧M) trusts, names and forgets networks, and "Trust until I leave" covers a hotspot whose MAC changes. See it in the dev build's Phone sheet; the companion workspace was told (`outbox/HANDOFF-to-claudesk-companion-2026-12-21-m21-commands-and-trusted-wifi-live.md`).

Requester = operator — closure notice for self-record.

## Code-Quality Review — m21-wp5-trusted-wifi

**Reviewed:** `0c2bee7..8644c49` (2026-12-21), fresh-context `code-quality-reviewer`. **0 CRITICAL, 1 MAJOR, 7 MINOR.** Per drive_mode=autopilot: the MAJOR and the 6 code MINORs auto-backlogged (`backlog-quality-findings.md` → `# m21-wp5-trusted-wifi — 2026-12-21`, pointer in `backlog.md`); the 7th MINOR (record the partial backlog resolutions at finalize) is a finalize task, not debt, so it is in Current Node instead.

### Strengths
- `net.rs` keeps parsing apart from spawning: pure, placeholder-fixture tested, each `None` case against a positive control, plus one real spawn → stdin → wait test on a non-existent key.
- `LiveSlot.serving` as a set + `LiveConn.epoch`: stopping a listener closes only its own session; pinned, incl. a handshake in flight at untrust.
- The no-block discipline holds and is now visible to the guard (production calls `net::read_local_network` by name).
- The ride-along fixes are structural (`requested_port`, `KeyState::WriteFailed`, one `useMemo` row list), each tested.
- Log and wire hygiene extended (a positive-controlled capture test over the LAN address, MAC hash, subnet, label; `hello.lan` absent, not null).

### Issues
**CRITICAL**
- (none)

**MAJOR**
- [controller.rs] The trusted-network registry is open-coded: ~7 hand-written row lookups by `gateway_mac_sha256 == id`, and the `temp_trust` lifecycle ended by hand in 5 sites with only a doc comment listing them — the WP's security-relevant rule kept in step by hand. Suggest a small pure `networks` module. → backlogged `SURFACE-2026-12-21-QUALITY-WP5-TRUSTED-NETWORK-RULES-OPEN-CODED`

**MINOR**
- [controller.rs, commands.rs] three ⚠️ comments still say `route` / `arp` (it is `scutil`) → backlogged
- [commands.rs] `companion_publish`'s doc now sits on `companion_network_trust` → backlogged
- [net.rs, commands.rs] `scutil_show` has no timeout; a stuck call stalls the whole poll; `refresh_network_soon` can race the periodic tick (self-corrects) → backlogged
- [controller.rs tests] `LOG_CAPTURE_SERIAL` belongs inside `CaptureGuard` → backlogged
- [PhoneSheet.tsx] `maxLength={64}` duplicates `NETWORK_LABEL_MAX_CHARS` → backlogged
- [controller.rs `pairing_open`] offline path: the first sheet-open with the link off fails "not listening" (the network read lands after the bind) → backlogged
- [PhoneSheet.tsx] the networks section as ~155 lines of inline JSX → backlogged
- [WIP] finalize must record the partial backlog resolutions (2 of 3 WP4 MAJORs, 3 of 4 WP2 MINORs) → finalize task (Current Node)

### Assessment
Well built; leaves the link backend better than it found it. The two-listener split is principled, the ride-along fixes remove debt for real, the repo's load-bearing rules hold (no new `unwrap()`, no main-thread blocking, nothing secret in logs, placeholder fixtures), and the downstream contract changes are scheduled for finalize. The main debt is organizational (the trusted-network rules open-coded in an already large controller); the rest is small.

### If you disagree
Edit this section and mark a finding `[DISMISSED]` before `feature-finalize` archives the WIP.

## Current Node
- **Path:** Feature > DONE (finalize complete; next: session-reflect)
- **Active scope:** finalize — incl. the PARTIAL backlog resolutions (delete-on-resolve carve-out): WP4 review MAJORs "routed request no overall deadline" + "picker visible rows derived twice" RESOLVED (rewrite the m21-wp4 pointer to the 1 remaining MAJOR + 7 MINORs, delete those 2 finding bodies); WP2 MINORs "port override zero in production check", "key write failure retried every tick", "pairing window opens without a listener" RESOLVED (rewrite the m21-wp2 pointer to the remaining `tls12` MINOR, delete those 3 bodies); one `**Backlog resolved:**` line each
- **Shipped:** `0a2bff2` (code) + `8644c49` (docs), on `main`, NOT pushed. Full suite reused from the last-phase codify run (`Test scope: full — last phase`, EXIT=0, vitest 4577 / cargo lib 1783); lint, format:check, tsc, cargo fmt --check re-run green at ship; the staged additions passed the public-repo identifier grep (the one hit was the tailnet-suffix pattern matching inside `self.opts.network_source`, a false positive) → verify-human (P2.5 only) → verify-codify (full)
- **Blocked:** none
- **Unvisited:** ship → review-quality → finalize (finalize: arch §B "Trusted network identity" revised to gateway MAC only; the note to the companion workspace: WP4 + WP5 on `main`, `lan=` / `hello.lan` live, `ts=` may be absent)
- **Open discoveries:** SURFACE-2026-12-21-ARP-TABLE-FILTERED-WITHOUT-LOCAL-NETWORK-PERMISSION (arch §B source text, at finalize). For session-reflect: a possible design prior from the operator's P2.5 request ("trust temporarily without having to forget it afterward": a one-off action should not leave state the operator must clean up later) — PROPOSE, do not write.

## Discoveries
[SURFACED-2026-12-21] Phase 1 verify-self → product:arch — arch §B "(gateway MAC, subnet) of the default route, read without any permission (verified 2026-12-18)" held only from a shell. The ARP table is EMPTY for a process without Local Network permission (macOS privacy), and the dev app is such a process. The permission-free source is configd's per-service IPv4 `NetworkSignature` (`IPv4.RouterHardwareAddress`). The design (gateway-MAC identity, no permission) stands; arch §B's source text is corrected at finalize. Also logged to backlog.

[SURFACED-2026-12-21] feature-spec — design-priors.md exceeds size guard (448 lines), truncated to first 100 + headings; the five priors WBS WP5 names were consulted by name. Consider summarizing.
