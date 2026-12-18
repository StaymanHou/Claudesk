---
stage: context
state: complete
updated: 2026-12-18
---

# Context

The project CLAUDE.md is at `CLAUDE.md` (project root). It is hand-curated and was **merged, not regenerated**: only its "Current Milestone" paragraph changed (M21 active). `.gitignore` already matched the artifact-tracking policy, and the project-memory symlink already existed (checked at session start), so neither changed.

**Active milestone:** **Milestone 21: Companion link (a paired phone controls Claudesk directly).** It was planned on 2026-12-18 through:
- an entry `/util-grill-me`: the listener is in scope as a core, default-off feature (no socket until paired); a paired phone counts as the operator's keyboard (prior `guard-the-trust-boundary-not-each-action` recorded); "Pair Phone…" in the app menu with a key combo;
- a `/product-vision` revisit recording those rulings (+ metric 9, the "not a remote-access server" anti-goal);
- `/product-research`: `rustls`/`tokio-rustls` already in the lock, `rcgen` P-256, Keychain (prod) vs file (dev), `qrcodegen`, gateway MAC without permission, Bonjour dropped from v1;
- `/product-arch`: `arch/companion-link.md` §A–§H, DESIGNED; a `security-posture.md` section; four new must-not-cross warnings in the `arch.md` index;
- `/product-wbs`: 6 WPs on one critical path.

**First work package:** **WP1: Probe — the platform facts the link stands on** (size M, 1-day timebox): tailnet/Wi-Fi bind with the firewall and no Local Network prompt, P-256 client interop, the Keychain on a signed build, event delivery to a hidden/locked webview, ⌘⇧M against macOS shortcuts. It gates WP2.
