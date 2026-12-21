---
workflow: task
state: close (complete)
completed: 2026-12-21
created: 2026-12-21
docs-only: false
drive_mode: autopilot
---

# Task: Extract the trusted-network rules into a pure `networks` module

**Workflow:** task
**State:** Completed 2026-12-21
**Created:** 2026-12-21

## Problem Statement
The rule for whether the Mac's current network is trusted ("the Wi-Fi listener binds only while the current network is trusted") lives in `companion_link/controller.rs`, spread across ~7 row lookups by `gateway_mac_sha256 == id` and 5 hand-written ends of "trust until I leave". Nothing outside the controller and its TLS test rig tests it, and a new operator action that forgets one of those ends would leave a trust in place.

## Context
- Backlog: `SURFACE-2026-12-21-QUALITY-WP5-TRUSTED-NETWORK-RULES-OPEN-CODED` (MAJOR), `…-STALE-ROUTE-ARP-COMMENTS`, `…-PUBLISH-DOC-ON-WRONG-COMMAND` (MINOR) — full text in `backlog-quality-findings.md` → `# m21-wp5-trusted-wifi`.
- `src-tauri/src/companion_link/controller.rs`: `CtrlState.temp_trust`; `network_trust` / `network_label` / `network_trust_until_leave` / `network_forget`; `set_enabled(false)`; `tick_with` (network change); `state()` (the `networks` list); `Inner::{network_row, refresh_stored_subnet, take_temp_trust, is_stored, current_trusted, network_view}`; `apply_bind_decision` reads `current_trusted`.
- `store::TrustedNetwork` (persisted rows in `LinkFile.trusted_networks`), `net::LocalNetwork`.
- No reference to these outside `controller.rs` (grep: tests/, other modules). `NetworkView` / `NETWORK_LABEL_MAX_CHARS` used only there.
- Existing controller tests (`stored_networks(&r)` …, ~controller.rs tests §WP5) are the behavioral net; they must pass unchanged.
- `sync_commands_do_not_block.rs` follows `tick` → `read_network` → `net::read_local_network`; the new module spawns nothing, and `read_network` keeps its name.

## Design
`networks.rs`: a borrowed view `Networks<'a> { rows: &'a mut Vec<TrustedNetwork>, temporary: &'a mut Option<String>, current: Option<&'a LocalNetwork> }`, built from `CtrlState`'s disjoint fields by ONE controller helper. Operations return what the controller needs (`known`, and whether stored rows changed → persist):
- `is_current_trusted()` — the bind rule's input (the OR of the stored row and the temporary trust, in one place).
- `trust(id, bool)`, `label(id, &str)` (trim + cap moves here), `trust_until_leave(id)`, `forget(id)`.
- `follow_current()` — the ONE temporary-trust exit tied to the network: ends it unless `current.id == temporary`, refreshes the stored subnet. `tick_with` calls it after a change; `set_enabled(false)` sets `network = None` then calls it (so link-off ends the trust through the same rule, not a second hand-written line).
- `current_view(n)`, `other_views()` → `NetworkView` (moves here; re-exported from `controller` so paths stay stable). `NETWORK_LABEL_MAX_CHARS` moves too, re-exported.
- Every operator action's temporary-trust exit goes through one private `take_temporary(id)`.
Behavior identical, including: persisting whenever a row was found (even when unchanged); untick of a temporary-only trust stores nothing; naming a temporary network saves it trusted; forget of a temporary-only id is `known`.

## Work Tree

- [x] T1 Create `companion_link/networks.rs` (+ `pub mod networks;` in `mod.rs`) with the view, operations and `NetworkView`/`NETWORK_LABEL_MAX_CHARS`; table tests for each rule with no TLS rig (trust/untrust stored + current, untick temporary-only, label stores current untrusted, label of temporary saves trusted, trust-until-leave refused when not current or trusted for good, forget stored / temporary-only / unknown, follow_current keeps on same id + new address, ends on change and on none, subnet refresh, is_current_trusted from each source)
- [x] T2 Switch `controller.rs` to it: the four `network_*` methods, `set_enabled`, `tick_with`, `state()`, `apply_bind_decision`; delete the six `Inner` helpers; update `temp_trust`'s field doc to point at the module
- [x] T3 Fix the three stale `route` / `arp` comments (controller `tick`, `read_network`; commands.rs poll) to say `scutil`; move `companion_publish`'s doc comment back above its fn
- [x] T4 Gate: `pnpm verify:auto` green; mutation-prove the new table tests individually (e.g. drop the `follow_current` clear, drop the temporary arm of `is_current_trusted`, make `label` not re-trust a temporary) — each must fail a networks test

## Current Node
- **Path:** Task > close (complete)
- **Active scope:** none (archived)
- **Blocked:** none
- **Open discoveries:** SURFACE-2026-12-21-RUSTDOC-47-BROKEN-INTRA-DOC-LINKS (crate-wide, pre-existing, backlogged)

## Act evidence (2026-12-21)
- `networks.rs` (pure, 13 table tests); `controller.rs` −197/+53: the four `network_*` methods go through one `network_action`, `set_enabled(false)` and `tick_with` end the temporary trust through `follow_current`, `state()` takes the two views, the bind decision reads `is_current_trusted`; the six `Inner` helpers and the `NetworkView` struct moved out. Arch §A WP5 note gained (9).
- `pnpm verify:auto` EXIT=0, 84 s: cargo 1,869 passed / 0 failed; vitest 4,577 passed; 1 ESLint warning (pre-existing, `XtermPane.tsx`, untouched).
- Mutation, each ALONE, source restored by copy + sha256 check: 13/13 killed. Module: M1 follow_current keeps a stale temp, M2 trust ignores temp, M3 name does not re-trust, M4 untick stores a row, M5 trust-until-leave over a for-good trust, M6 forget of a temp-only id unknown, M7 take_temporary does not clear, M8 no subnet refresh, M9 other_views includes current (each fails ≥1 `networks` test). Callers (existing controller tests): M10 link off keeps temp, M11 network change keeps temp, M12 bind ignores trust (10 fail), M13 an action never saves (3 fail).

## Verification Observable

**Observable:** After the source restore, the controller's real-listener tests (trust binds the Wi-Fi listener, untrust / network change / link off end it and the temporary trust, label and forget store only what was acted on) and the `networks` table tests all pass, and the moved rustdoc links resolve.
**Verification command:** `cargo test --lib companion_link::` then `RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links -D rustdoc::private_intra_doc_links" cargo doc --no-deps --document-private-items` (in `src-tauri`)
**Expected result:** `test result: ok` with 0 failed, including every `companion_link::networks::tests::*` and `companion_link::controller::tests::*network*` / `*trust*` test; `cargo doc` exit 0.

## Verification Result

**Status:** PASS
**Date:** 2026-12-21
**Evidence:** `cargo test --lib companion_link::` → `test result: ok. 137 passed; 0 failed; 1 ignored` (all 13 `networks::tests::*` ok; the controller's real-listener network tests ok, incl. `a_temporary_trust_ends_on_link_off_or_untrust_and_keep_or_a_name_saves_it`, `trust_until_i_leave_listens_stores_nothing_and_ends_when_the_mac_leaves`, `a_network_change_drops_the_wifi_listener_and_its_session_and_trust_follows_the_mac`, `untrust_closes_a_wifi_session_at_once_but_never_a_tailnet_one`). `cargo doc` with `-D broken_intra_doc_links` exits 101 crate-wide on 47 PRE-EXISTING links in other modules; filtered to `companion_link/{networks,controller,commands}.rs`: zero. Positive control: a planted `[`no_such_item`]` in `networks.rs` → `--> src/companion_link/networks.rs:18:11` caught by the same filter; source restored, sha256 equal.
**Notes:** Behavior preserved and the moved doc links resolve. The doc-exit half of the stated expected result is met per-file, not crate-wide: the crate-wide failure predates this task and is SURFACED to backlog (`SURFACE-2026-12-21-RUSTDOC-47-BROKEN-INTRA-DOC-LINKS`); original observable still PASS.

## Discoveries
[SURFACED-2026-12-21] verify — 47 pre-existing broken rustdoc intra-doc links crate-wide (none in companion_link); logged as SURFACE-2026-12-21-RUSTDOC-47-BROKEN-INTRA-DOC-LINKS
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Retrospect
- **What changed in our understanding:** The temporary trust's "five hand-written exits" were really two rules: leaving the network (which link-off is a case of, once it clears the current network) and any operator action on that id. With link-off folded into `follow_current`, exactly one function clears the temporary trust for each rule.
- **Assumptions that held:** No code outside `controller.rs` touched the network internals; the existing controller tests were a real net (all 4 caller mutants killed by them, M12 by 10 tests); the borrow of three disjoint `CtrlState` fields into one view compiles without restructuring the state.
- **Assumptions that were wrong:** That re-exporting `NETWORK_LABEL_MAX_CHARS` from `controller` was needed for stable paths: only a test used it (clippy's unused-import caught it). And that `cargo doc` could serve as a doc-link gate as is: it fails crate-wide on 47 pre-existing links, so the check had to be per-file with a planted-link positive control.
- **Approach delta:** As planned, plus one `network_action` helper that the four operator commands share (save on `Outcome.save`, answer `known`), which the plan did not name. `state()` now locks `&mut` to borrow the views (a read through a mutable view; acceptable inside the one lock).

## Closure
Requester = operator — closure notice for self-record.
> **Closure notice:** The WP5 review MAJOR (trusted-network rules open-coded in the controller) is fixed. The rules now live in a pure, table-tested `companion_link::networks` module, and the controller only borrows its state into it; the two stale `route`/`arp` comments and the misplaced `companion_publish` doc are fixed too. See `src-tauri/src/companion_link/networks.rs` and arch §A's WP5 note (9).

