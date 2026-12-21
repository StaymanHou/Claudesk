---
name: macos-arp-table-hidden-without-local-network-permission
description: On this Mac, `arp` run by a process without Local Network permission (the dev/installed Claudesk, any child of Python) sees an EMPTY ARP table; a check run from the agent's zsh passes because zsh inherits its host app's permission. The gateway MAC is readable permission-free from configd's NetworkSignature.
metadata:
  type: project
---

`arp -an` from the zsh the Bash tool runs lists every neighbour, but the same `/usr/sbin/arp` spawned by a
Python child, or by `target/debug/claudesk`, prints nothing (and `arp -n <gw>` → exit 1 "no entry").
macOS Local Network privacy filters neighbour MACs per responsible process; zsh rides on its host
app's permission. Found 2026-12-21 at M21 WP5 verify-self: the dev app's network read was `None` on
every tick, while the same commands "worked" in the shell (and WP1 had verified them only from a shell).

**Why:** A permission-sensitive read verified from the agent's shell proves nothing about the app.
**How to apply:**
- Verify any network/privacy-gated read from a NON-shell child (`python3 -c 'subprocess.run(…)'`) or the
  app itself, never from zsh alone. An empty result there is the real answer.
- The gateway MAC without any permission: `scutil` → `show State:/Network/Global/IPv4` (PrimaryService),
  then `show State:/Network/Service/<id>/IPv4` → `NetworkSignature = IPv4.Router=…;IPv4.RouterHardwareAddress=<mac>`
  (also InterfaceName, Addresses, SubnetMasks). Hash-equal to the shell's `arp` MAC (checked 2026-12-21).
- When printing evidence, mask MACs/IPs (public repo); compare hashes, not values.
Related: [[verify-self-stub-cannot-cross-subprocess-boundary]], [[mini-remote-user-is-stayman]].
