---
workflow: task
state: Completed
created: 2026-12-24
docs-only: false
---

# Task: an address-only code in the Phone sheet while a phone is paired

**Workflow:** task
**State:** Completed (2026-12-24)
**Created:** 2026-12-24

## Problem Statement
On a network that blocks multicast DNS, a paired phone can only learn the Mac's new address through a pairing QR, which costs an Unpair and a full re-pair.

## Context
- Source: `workflow-system/inbox/archive/2026-12-24-claudesk-companion-address-only-code-while-paired.md` (operator: build now, behind a button).
- As-built: `workflow-system/product/arch/companion-link.md` §D, §G.
- Rust: `companion_link/commands.rs` (`pairing_uri`, `pairing_qr`), `controller.rs` (`pairing_open`; `view_key` already carries both addresses, so the poll emits `companion-link-state` on an address change).
- Webview: `PhoneSheet.tsx` mode `paired`, `linkState.ts`.
- Rulings: a separate READ-ONLY command (no code, no `sheet_open`, no key generation, no bind, no emit). The button is absent while nothing listens (no dead control). The code refetches on every link-state event while shown.
- ⚠️ Claudesk Dev is in use for the operator's phone run: do not replace, restart or launch a second one until they say it is done.

## Work Tree

- [x] T1 Rust: `companion_address_code` + URI without `code=`; tests (read-only, strict verifier, follows addresses, refusals)
- [x] T2 webview: "Show address code" in the paired sheet, following address changes; live jsdom tests
- [x] T3 mutation-prove the new tests; arch §D/§G + stand-in client README
- [x] T4 `pnpm verify:auto` steps, two parallel lanes: all green (4594 vitest; 1800 Rust lib + integration); 10 of 10 mutants caught
- [x] T5 dev bundle installed and checked live on the Mac side (the phone's scan: confirmed later the same day, see Verification Result)
- [x] T6 reply to the companion's inbox (commit, whether a dev build has it)

## Current Node
- **Path:** Task > done
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Discoveries

## Verification Observable

**Observable:** with a phone paired, the sheet shows a QR with the current address and no `code=`; an unpinned certificate is still refused while it shows; the pairing is unchanged.
**Verification command:** the installed Claudesk Dev over the MCP bridge; the on-screen QR decoded with CoreImage; `openssl s_client` with a fresh self-signed P-256 certificate.
**Expected result:** as stated.

## Verification Result

**Status:** PASS (Mac side)
**Date:** 2026-12-24
**Evidence:** the QR decoded to `…?v=1&ts=…&fp=…` with no `code=`, `fp` equal to the served certificate's SHA-256; the unpinned certificate got a TLS `access denied` alert; `pairing` was null and `paired_at` unchanged across the app swap and after the code was shown; layout checked by screenshot. Full gate green (4594 vitest; 1800 Rust lib + integration); 10 of 10 mutants caught.
**Notes:** NOT confirmed: that a phone SCANNED the address code. The phone was later connected with the same `paired_at`, but it also reconnects by itself, and the Mac cannot tell the two apart. The code following a live address change is covered by tests only.
**Follow-up (2026-12-24, reported by the companion session, `inbox/archive/2026-12-24-claudesk-companion-address-only-code-scanned.md`):** the phone scanned the code from Claudesk Dev and was back up 0.3 s later, with no pairing exchange and no Confirm. Still NOT tested: a network that blocks multicast; the phone could also find the Mac by name on that network.

## Retrospect
- **What changed in our understanding:** the link-state event already fires on an address change, so following it needed no new event, only a command that never emits one.
- **Assumptions that held:** pairing could stay closed throughout; the protocol needed no change.
- **Assumptions that were wrong:** that the Mac could confirm a scan. A phone that scanned and one that reconnected by itself look the same here.
- **Approach delta:** the QR decode moved from the gate to the live check.
