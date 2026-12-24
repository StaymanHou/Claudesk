---
name: companion-link-live-check-with-stand-in-phone
description: How to run a live companion-link check on the dev app without unpairing the operator's real phone, and how to type as the operator in its terminal
metadata:
  type: reference
---

The dev app is usually paired with the operator's REAL phone, and the link holds one phone. To drive it with `tooling/companion-client/client.py` without a re-pair (worked 2026-12-24, twice):

1. With the dev app STOPPED, copy `link.json` (dev app-data dir) aside. Set `phone.cert_sha256` to the SHA-256 of the stand-in's certificate (DER); `client.ensure_identity()` makes it in `$CLAUDESK_COMPANION_CLIENT_DIR`. Never unpair: that rotates the link key.
2. Launch, then `invoke('companion_address_code')`: its `dev_uri` has `ts=` and `fp=`. Write both into the client's `pairing.json`; no pairing step is needed.
3. Afterwards stop the app FIRST, then copy `link.json` back and compare its shasum.

**Operator keys vs phone keys.** The phone's `keys` go through `cc_inject`; the operator's go through `cc_input`. To test anything that depends on the operator typing, call the real xterm's `Terminal.input(s, true)` (found through the React fiber, see [[drive-xterm-mouse-and-selection-via-bridge]]); it fires `onData`.

**Traps.** `scratch-a` runs under the `original-dev` profile, so its `sessions/<pid>.json` and transcripts are in that config dir, not `~/.claude`. Read the screen or `status` before sending menu keys: the first `/rc` on an account opens a consent dialog, and blind keys accepted it. Give every driver script its own time limit. See [[dev-profile-for-f-b-verification]], [[never-touch-the-prod-app-or-its-listener]].
