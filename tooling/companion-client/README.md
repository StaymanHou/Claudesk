# Stand-in phone (dev-only)

Plays the phone's side of the companion link (M21) against a `pnpm tauri:dev` Claudesk, so every
live check of the link runs without the real phone. Design: `workflow-system/product/arch/companion-link.md`.

- Python 3 stdlib + the `openssl` CLI. No packages.
- Its P-256 key, certificate and the pinned Claudesk fingerprint live **outside the repo**:
  `$CLAUDESK_COMPANION_CLIENT_DIR`, default `~/.cache/claudesk-companion-client`.
- It never prints the pinned fingerprint, the pairing code or the address.

## Use

1. In the dev app, open pairing (`companion_pairing_open`). Under the dev identity the result
   carries `dev_uri`, the same URI the QR encodes.
   (`companion_address_code` is the paired sheet's address-only code: the same URI with no
   `code=`. It opens no pairing, so `pair` cannot use it.)
2. `python3 tooling/companion-client/client.py pair '<dev_uri>'`, then confirm on the Mac
   (`companion_pairing_confirm`, or the Phone sheet from WP3). It prints the `result`, then
   `hello`, the snapshot and live messages for `--for` seconds.
3. `client.py watch --for 30` reconnects with the stored pin and prints everything (it answers
   Claudesk's pings, so the link stays up).
4. `client.py send '{"type":"keys","req_id":1,"keys":["up"]}'` sends one raw request.
5. **Trusted Wi-Fi (WP5):** every command takes `--via lan` to dial the Wi-Fi listener instead
   of the tailnet one (`--via ts`, the default). The `lan` address comes from the QR's `lan=` and
   is refreshed by every `hello` (gone when a `hello` has no `lan`). `hello.lan` prints as
   `"<present>"`.

Delete the state dir to start over as a brand-new phone.
