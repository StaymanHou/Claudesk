---
shape: runtime-registry
updated: 2026-12-24
---

# Runtime Registry

<!--
Timeout policy: `**Use timeout:**` is the larger of the formula value
(ceil(observed * 1.5 + 60) * 1000) and a 120000 ms safety floor. For sub-40s
commands the formula yields < 120000, so these entries clamp UP to 120000 — a
deliberate floor, not a recording error. The floor guards against spurious
kills on a cold/contended run where a fast command runs much slower than its
recorded best case. Long commands (tauri dev/build) exceed the floor and use
the formula's value (clamped to the Bash tool's 600000 ms max).

History granularity: ONE BULLET PER FEATURE/WP, not one per run. A work package
typically runs its suite three or more times (a verify-auto per phase, plus
verify-codify), and logging each would bury the signal — what a future session
needs is the runtime and the test COUNT at that unit's close, not a transcript.
When several runs within a unit disagree meaningfully (a cold compile, a
contended machine), record the SLOWEST, since the timeout is sized off it.
Settled 2026-08-12 at the paydown sweep; it had been implicit, and one entry
labelled "M11 WP1 P1 verify-auto" was in fact the last of three runs.

Entry schema: exactly ONE `**Use timeout:**` and ONE `**History:**` per command.
The `## cargo test` entry had accumulated two and three respectively (merged at
the same sweep) — a stitched-together entry reads as two commands and hides the
real chronology.
-->

## pnpm verify:auto

- **Last:** 68s (2026-12-24, companion-address-only-code task act, every step run as two parallel lanes (webview / Rust), all EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 84s (2026-12-21, task m21-wp5-networks-module T4 (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 85s (2026-12-21, m21-wp5 Phase 2 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 81s (2026-12-21, m21-wp5 Phase 2 P2.5 build (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 78s (2026-12-21, m21-wp5 Phase 2 verify-auto after F12 (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 65s (2026-12-21, m21-wp5 Phase 2 build/verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 75s (2026-12-21, m21-wp5 Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 79s (2026-12-21, m21-wp5 Phase 1 verify-auto after F9b (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 85s (2026-12-21, m21-wp5 Phase 1 build/verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 73s (2026-12-19, m21-wp4 Phase 3 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-12-19, m21-wp4 Phase 3 verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 65s (2026-12-19, m21-wp4 Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 68s (2026-12-19, m21-wp4 Phase 2 verify-auto re-run after F9b (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 60s (2026-12-19, m21-wp4 Phase 2 verify-auto (full), EXIT=0 on the 2nd run (1st stopped at format:check, 13s); incremental, timeout kept at the cold-run value)
- **Prior:** 76s (2026-12-19, m21-wp4 Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 71s (2026-12-19, m21-wp4 Phase 1 verify-auto re-run after F12 (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 76s (2026-12-19, m21-wp4 Phase 1 verify-auto (full), EXIT=0 on the 3rd run; the 1st stopped at format:check (12s), the 2nd at vitest (36s, 2 guards red on build changes, fixed); incremental, timeout kept at the cold-run value)
- **Prior:** 57s (2026-12-19, m21-wp3 Phase 3 verify-codify (full, last phase), EXIT=0 on the 2nd run; the 1st, 57s, EXIT=101 at the `agy_hook_pl_output` integration test (a SIGALRM flake, passed twice alone); incremental, timeout kept at the cold-run value)
- **Prior:** 56s (2026-12-19, m21-wp3 Phase 3 verify-auto (full), EXIT=0 on the 1st run; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-12-19, m21-wp3 Phase 2 verify-codify (full), EXIT=0 on the 1st run; incremental, timeout kept at the cold-run value)
- **Prior:** 72s (2026-12-19, m21-wp3 Phase 2 verify-auto (full), EXIT=0 on the 3rd run; the 1st, 12s, EXIT=1 at prettier (5 new files), the 2nd, 36s, EXIT=1 at vitest: the OFF-invariant guard's exact chord-module count, 20 → 21 for the new `pairPhoneChord.ts`, bumped deliberately; incremental, timeout kept at the cold-run value)
- **Prior:** 80s (2026-12-19, m21-wp3 Phase 1 verify-auto (full), EXIT=0 on the 2nd run; the 1st, 36s, EXIT=1 at `cargo fmt --check` on the new tests; incremental, timeout kept at the cold-run value)
- **Prior:** 68s (2026-12-18, m21-wp2 Phase 3 verify-auto (full), EXIT=0 on the 1st run; incremental, timeout kept at the cold-run value)
- **Prior:** 54s (2026-12-18, m21-wp2 Phase 2 verify-auto (full), EXIT=0 on the 2nd run after a `sync_commands_do_not_block` fix; incremental, timeout kept at the cold-run value)
- **Prior:** 65s (2026-12-18, m21-wp2 Phase 1 verify-auto (full), EXIT=0 on the 1st run; incremental + new Rust module, timeout kept at the cold-run value)
- **Prior:** 80s (2026-12-18, pip-stuck-on-one-desktop task act (full), EXIT=0 on the 1st run; incremental, timeout kept at the cold-run value)
- **Prior:** 57s (2026-12-18, m21-wp1-platform-probes Phase 2 verify-codify (full, last phase), EXIT=0; incremental, docs-only change, timeout kept at the cold-run value)
- **Prior:** 71s (2026-12-18, m21-wp1-platform-probes Phase 1 verify-codify (full), EXIT=0; incremental, no code change since the previous run, timeout kept at the cold-run value)
- **Prior:** 153s (2026-12-18, filmstrip-row-divider task act (full), EXIT=0 on the 1st run; incremental, timeout kept at the cold-run value)
- **Prior:** 135s (2026-12-15, cmd-shift-o-always-focuses-prompt task act (full), EXIT=0 on the 2nd run; the 1st, 8s, EXIT=1 at eslint (an unused `el` in the new test); first run after the v0.11.2 release build, so cargo partly cold; timeout kept at the cold-run value)
- **Prior:** 95s (2026-12-15, pip-status-snapshot-on-mount task act (full), EXIT=0 on the 3rd run; the 1st, 11s, EXIT=1 at prettier, the 2nd, 33s, EXIT=1 at vitest on `appBoot`'s PiP mount (a real defect: a null snapshot reply threw in the updater); incremental, timeout kept at the cold-run value)
- **Prior:** 58s (2026-12-04, m20-wp2-new-project-sheet Phase 1 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-12-04, m20-wp2-new-project-sheet Phase 1 verify-auto (full), EXIT=0 on the 2nd run; the 1st, 32s, EXIT=1 at vitest on `agentTierGuard`'s 11-subject pin; incremental, timeout kept at the cold-run value)
- **Prior:** 59s (2026-12-04, m20-wp1-atomic-insert Phase 1 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 72s (2026-12-04, m20-wp1-atomic-insert Phase 1 verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 141s (2026-12-03, m19-wp7-installed-acceptance ship (full), EXIT=0; first run after the v0.11.0 release's `cargo clean`, so cargo test/clippy partly cold; timeout kept at the cold-run value)
- **Prior:** 75s (2026-12-03, m19-wp6-agy-hooks-install Phase 4 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 73s (2026-12-03, m19-wp6-agy-hooks-install Phase 4 verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 75s (2026-12-03, m19-wp6-agy-hooks-install Phase 3 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 67s (2026-12-02, m19-wp6-agy-hooks-install Phase 3 verify-auto (full, re-run), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 34s (2026-12-02, m19-wp6-agy-hooks-install Phase 3 verify-auto (full), EXIT=1 at vitest: the known `appBoot` PiP flake; stopped before cargo)
- **Prior:** 66s (2026-12-02, m19-wp6-agy-hooks-install Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 55s (2026-12-02, m19-wp6-agy-hooks-install Phase 2 verify-auto (full, third run after two formatting F9s), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 49s (2026-12-02, m19-wp6-agy-hooks-install Phase 1 verify-codify (full; docs + fixture only), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 60s (2026-12-02, m19-wp5-agy-status-backend Phase 3 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 61s (2026-12-02, m19-wp5-agy-status-backend Phase 3 verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 60s (2026-12-02, m19-wp5-agy-status-backend Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 57s (2026-12-02, m19-wp5-agy-status-backend Phase 2 verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 57s (2026-12-02, m19-wp5-agy-status-backend Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 58s (2026-12-02, m19-wp5-agy-status-backend Phase 1 verify-auto (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 57s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 3 verify-codify (full, last phase), EXIT=0)
- **Prior:** 59s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 3 build-end gate, EXIT=0)
- **Prior:** 46s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 52s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 2 re-verify #2 gate, EXIT=0)
- **Prior:** 60s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 2 back-loop #1 gate, EXIT=0)
- **Prior:** 62s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 2 build-end gate, EXIT=0)
- **Prior:** 54s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 47s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 1 verify-auto, EXIT=0)
- **Prior:** 55s (2026-12-02, m19-wp4-agy-surfaces-picker Phase 1 build-end gate, EXIT=0)
- **Prior:** 55s (2026-12-02, m19-wp3-agy-session Phase 3 verify-codify (full), EXIT=0)
- **Prior:** 55s (2026-12-02, m19-wp3-agy-session Phase 3 verify-auto, EXIT=0)
- **Prior:** 52s (2026-12-02, m19-wp3-agy-session Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 50s (2026-12-02, m19-wp3-agy-session Phase 2 verify-auto after the flag-restore back-loop, EXIT=0)
- **Prior:** 60s (2026-12-02, m19-wp3-agy-session Phase 2 verify-auto after the O7 back-loop, EXIT=0)
- **Prior:** 64s (2026-12-02, m19-wp3-agy-session Phase 2 verify-auto, EXIT=0)
- **Prior:** 46s (2026-12-02, m19-wp3-agy-session Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 52s (2026-12-02, m19-wp3-agy-session Phase 1 verify-self re-run, EXIT=0)
- **Prior:** 59s (2026-12-02, m19-wp3-agy-session Phase 1 verify-auto, EXIT=0)
- **Prior:** 53s (2026-12-02, m19-wp2-agent-axis Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 61s (2026-12-02, m19-wp2-agent-axis Phase 1 verify-auto, EXIT=0)
- **Prior:** 128s (2026-12-01, m19-wp1-agy-probe Phase 1 verify-codify (full; cold cargo rebuild), EXIT=0)
- **Prior:** 73s (2026-11-27, paydown-2026-11-27 WP10 Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 87s (2026-11-27, paydown-2026-11-27 WP10 Phase 2 verify-auto, EXIT=1: the appBoot PiP flake only; vitest + cargo steps re-run green)
- **Prior:** 89s (2026-11-27, paydown-2026-11-27 WP10 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 67s (2026-11-27, paydown-2026-11-27 WP10 Phase 1 verify-auto, EXIT=101: the flaky hook_socket closed-peer test only; cargo test re-run green)
- **Prior:** 66s (2026-11-27, paydown-2026-11-27 WP9 Phase 1 verify-auto, EXIT=0)
- **Prior:** 80s (2026-11-27, paydown-2026-11-27 WP8 Phase 2 verify-auto, EXIT=0)
- **Prior:** 69s (2026-11-27, paydown-2026-11-27 WP8 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 73s (2026-11-27, paydown-2026-11-27 WP8 Phase 1 verify-auto, EXIT=0)
- **Prior:** 72s (2026-11-27, paydown-2026-11-27 WP7 task-verify, EXIT=0)
- **Prior:** 68s (2026-11-27, paydown-2026-11-27 WP6 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 96s (2026-11-27, paydown-2026-11-27 WP6 Phase 1 verify-auto, EXIT=0)
- **Prior:** 71s (2026-11-27, hook-listener-read-timeout Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 89s (2026-11-27, hook-listener-read-timeout Phase 1 verify-self re-run, EXIT=0)
- **Prior:** 82s (2026-11-27, hook-listener-read-timeout Phase 1 verify-auto, EXIT=0)
- **Prior:** 66s (2026-11-27, paydown-2026-11-27 WP5 Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 57s (2026-11-27, paydown-2026-11-27 WP5 Phase 2 verify-auto, EXIT=0)
- **Prior:** 59s (2026-11-27, paydown-2026-11-27 WP5 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 63s (2026-11-27, paydown-2026-11-27 WP5 Phase 1 verify-auto, EXIT=0)
- **Prior:** 69s (2026-11-27, paydown-2026-11-27 WP4 verify, EXIT=0)
- **Prior:** 67s (2026-11-27, paydown-2026-11-27 WP3 verify (re-run after a Prettier fix), EXIT=0)
- **Prior:** 13s (2026-11-27, paydown-2026-11-27 WP3 verify, EXIT=1: `format:check` on the tripwire test)
- **Prior:** 90s (2026-11-27, paydown-2026-11-27 WP2 verify, EXIT=0)
- **Prior:** 69s (2026-11-27, picker-qol Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 170s (2026-11-27, picker-qol Phase 1 verify-auto, EXIT=0; first run in a week, cold cargo cache)
- **Prior:** 75s (2026-11-20, M18 WP8 Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 82s (2026-11-20, M18 WP8 Phase 2 verify-auto, EXIT=0)
- **Prior:** 57s (2026-11-20, M18 WP8 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 79s (2026-11-20, M18 WP8 Phase 1 verify-auto (re-run after a clippy fix), EXIT=0)
- **Prior:** 56s (2026-11-20, M18 WP8 Phase 1 verify-auto, EXIT=101: clippy `double_ended_iterator_last`)
- **Prior:** 76s (2026-11-20, M18 WP7 Phase 4 verify-codify (full, last phase), EXIT=0)
- **Prior:** 92s (2026-11-20, M18 WP7 Phase 4 build, EXIT=0)
- **Prior:** 77s (2026-11-20, M18 WP7 Phase 3 verify-codify (full), EXIT=0)
- **Prior:** 55s (2026-11-20, M18 WP7 Phase 3 build, EXIT=0)
- **Prior:** 69s (2026-11-20, M18 WP7 Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 77s (2026-11-20, M18 WP7 Phase 2 build, EXIT=0)
- **Prior:** 87s (2026-11-20, M18 WP7 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 56s (2026-11-20, M18 WP7 Phase 1 verify-auto, EXIT=0)
- **Prior:** 57s (2026-11-20, M18 WP6 Phase 3 verify-codify (full, last phase), EXIT=0)
- **Prior:** 55s (2026-11-20, M18 WP6 Phase 3 verify-auto, EXIT=0)
- **Prior:** 69s (2026-11-20, M18 WP6 Phase 2 verify-codify (full), EXIT=0)
- **Prior:** 71s (2026-11-20, M18 WP6 Phase 2 verify-auto, EXIT=0)
- **Prior:** 60s (2026-11-20, M18 WP6 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 64s (2026-11-20, M18 WP6 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 48s (2026-11-20, M18 WP5 Phase 3 verify-codify (full, last phase), EXIT=0)
- **Prior (0000):** 52s (2026-11-20, M18 WP5 Phase 3 verify-auto, EXIT=0)
- **Prior (000):** 56s (2026-11-20, M18 WP5 Phase 2 verify-codify (full), EXIT=0)
- **Prior (00):** 50s (2026-11-20, M18 WP5 Phase 2 verify-auto, EXIT=0)
- **Prior (0):** 57s (2026-11-20, M18 WP5 Phase 1 verify-codify (full), EXIT=0)
- **Prior:** 63s (2026-11-20, M18 WP5 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior (2):** 56s (2026-11-20, M18 WP4 Phase 3 verify-codify (full, last phase), EXIT=0)
- **Prior (3):** 54s (2026-11-20, M18 WP4 Phase 3 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-11-20, M18 WP4 Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 65s (2026-11-20, M18 WP4 Phase 2 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 60s (2026-11-20, M18 WP4 Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 61s (2026-11-20, M18 WP4 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 54s (2026-11-20, M18 WP3 Phase 2 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 47s (2026-11-20, M18 WP3 Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 54s (2026-11-18, M18 WP2.5 Phase 2 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 61s (2026-11-18, M18 WP2 Phase 3 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 49s (2026-11-18, M18 WP2 Phase 3 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 48s (2026-11-18, M18 WP2 Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 48s (2026-11-18, M18 WP2 Phase 2 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 46s (2026-11-18, M18 WP1 Phase 1 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 44s (2026-11-18, M18 WP1 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 42s (2026-11-17, M17 WP8 Phase 3 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 50s (2026-11-17, M17 WP8 Phase 2 verify-codify, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 120s (2026-11-17, M17 WP8 Phase 1 verify-codify, EXIT=0; cold debug build after the release's `cargo clean`, timeout kept at the cold-run value)
- **Prior:** 73s (2026-11-17, M17 WP7 review-MAJORs task, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 75s (2026-11-17, M17 WP7 review-CRITICAL refactor, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 70s (2026-11-17, M17 WP7 Phase 4 verify-codify (full, last phase), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 52s (2026-11-17, M17 WP7 Phase 4 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 71s (2026-11-17, M17 WP7 Phase 3 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-11-17, M17 WP7 Phase 3 verify-auto re-run after the verify-human back-loop, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-11-17, M17 WP7 Phase 3 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 60s (2026-11-17, M17 WP7 Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-11-17, M17 WP7 Phase 2 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 45s (2026-11-17, M17 WP7 Phase 1 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 58s (2026-11-17, M17 WP7 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 64s (2026-11-17, M17 WP6 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 72s (2026-11-17, M17 WP5 refactor (the review CRITICAL), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 75s (2026-11-17, M17 WP5 Phase 4 verify-self/codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 68s (2026-11-17, M17 WP5 Phase 3 verify-self/codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 69s (2026-11-17, M17 WP5 Phase 3 build, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 46s (2026-11-17, M17 WP5 Phase 2 verify-codify (full), EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 68s (2026-11-17, M17 WP5 Phase 2 build, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 57s (2026-11-16, M17 WP5 Phase 1 verify-auto, EXIT=0; incremental, timeout kept at the cold-run value)
- **Prior:** 44s (2026-11-16, M17 WP4 Phase 4 verify-codify (full), EXIT=0; incremental cache, timeout kept at the cold-run value)
- **Use timeout:** 315000
  <!-- ⚠️ Deliberately NOT recomputed from the 32s observation. That run had a warm
       incremental cargo cache; a cold one is the realistic worst case and the history
       below shows 93-104s. Recomputing from the warm figure would set a timeout that
       kills the next cold run. -->
- **History:**
  - 141s — 2026-12-03 (m19-wp7 ship, full; first run after the release cargo clean)
  - 54s — 2026-11-20 (M18 WP3 P2 verify-codify, full)
  - 47s — 2026-11-20 (M18 WP3 P1 verify-codify, full)
  - 60s — 2026-11-17 (M17 WP7 P2 verify-codify, full)
  - 64s — 2026-11-17 (M17 WP7 P2 verify-auto)
  - 45s — 2026-11-17 (M17 WP7 P1 verify-codify, full)
  - 58s — 2026-11-17 (M17 WP7 P1 verify-auto)
  - 44s — 2026-11-16 (M17 WP4 P4 verify-codify, full)
  - 49s — 2026-11-16 (M17 WP4 P4 verify-auto, after F9b)
  - 50s — 2026-11-16 (M17 WP4 P4 verify-auto)
  - 46s — 2026-11-16 (M17 WP4 P3 verify-codify, full)
  - 48s — 2026-11-16 (M17 WP4 P3 verify-auto)
  - 47s — 2026-11-16 (M17 WP4 P2 verify-codify, full)
  - 53s — 2026-11-16 (M17 WP4 P2 verify-auto)
  - 50s — 2026-11-16 (M17 WP4 P1 verify-auto)
  - 47s / 63s / 59s / 57s / 72s / 54s / 56s / 72s / 50s / 28s(fail) / 45s / 45s / 47s / 47s / 46s — 2026-11-16 (M17 WP3 Phases 1–5)
  - 47s / 97s — 2026-11-14 (M17 WP1; Phase 2 warm / Phase 1 after a full rebuild)
  - 56s — 2026-11-09
  - 63s — 2026-11-09
  - 65s — 2026-11-09
  - 49s — 2026-11-09
  - 44s — 2026-11-09 (paydown-2026-11-08 WP4)
  - 57s — 2026-11-09 (paydown-2026-11-08 WP3)
  - 135s — 2026-11-09 (paydown-2026-11-08 WP2; first run after the v0.8.2 release build)
  - 49s — 2026-11-08 (WP9 P1 codify)
  - 43s — 2026-11-07 (WP9 P1 verify-auto)
  - 50s — 2026-11-07 (WP14 P3 codify)
  - 46s — 2026-11-07 (WP14 P3 verify-auto)
  - 65s — 2026-11-07 (WP14 P2 codify re-run)
  - 58s — 2026-11-07 (WP14 P2 codify, 1 flaky fail)
  - 58s — 2026-11-07 (WP14 P2 verify-auto)
  - 58s — 2026-11-07 (WP14 P1 codify)
  - 62s — 2026-11-07 (WP14 P1 verify-auto)
  - 45s — 2026-11-07
  - 42s — 2026-11-06 (WP13 ship)
  - 68s — 2026-11-06 (WP13 P2 verify-codify)
  - 119s — 2026-11-06 (WP13 P2 verify-auto, dev app running)
  - 55s — 2026-11-06 (WP13 P1 verify-codify)
  - 63s — 2026-11-06 (WP13 P1 verify-auto)
  - 49s — 2026-11-06 (paydown WP12 Phase 2 verify-codify, EXIT=0)
  - 45s — 2026-11-06 (paydown WP12 Phase 2 build, EXIT=0)
  - 60s — 2026-11-06 (paydown WP12 Phase 1 verify-codify, EXIT=0)
  - 42s — 2026-11-06 (paydown WP12 Phase 1 verify-auto, EXIT=0)
  - 52s — 2026-11-06 (paydown WP12 Phase 1 build, EXIT=0; timeout kept at 207000)
  - 63s — 2026-11-06 (paydown WP11 act, EXIT=0)
  - 98s — 2026-11-06 (paydown WP10 act re-run, EXIT=0; a `tauri build --debug` just before left cargo partly cold)
  - 62s — 2026-11-06 (paydown WP10 act, EXIT=0; Rust editor_fs edit forced a partial rebuild)
  - 46s — 2026-11-06 (paydown WP9 act, EXIT=0)
  - 52s — 2026-11-06 (paydown WP8 ship; WP8 runs also 56s, 54s)
  - 48s — 2026-11-06 (paydown WP7, warm)
  - 47s — 2026-11-04 (paydown WP6, EXIT=0; one earlier run that day exited 101 on a clippy lint in the new test, fixed)
  - 49s — 2026-11-04 (paydown WP5, EXIT=0; timeout kept at 207000)
  - 54s — 2026-11-04 (paydown WP4, EXIT=0; timeout kept at 207000)
  - 52s — 2026-11-04 (paydown WP3, EXIT=0; timeout kept at 207000, the cold 98s is the worst case)
  - 98s — 2026-11-04 (paydown WP2, EXIT=0)
  - 47s — 2026-11-03
  - 50s — 2026-11-02 (m16-5-wp6 refactor, EXIT=0)
  - 41s — 2026-11-02 (m16-5-wp6 P3 verify-codify, EXIT=0)
  - 37s — 2026-11-02 (m16-5-wp6 P3 verify-auto re-run, EXIT=0)
  - 35s — 2026-11-02 (m16-5-wp6 P3 verify-auto, EXIT=0)
  - 43s — 2026-11-02 (m16-5-wp6 P2 verify-codify, EXIT=0)
  - 47s — 2026-11-02 (m16-5-wp6 P2 verify-auto, EXIT=0)
  - 45s — 2026-11-02 (m16-5-wp6 P1 verify-codify, EXIT=0)
  - 43s — 2026-11-02 (m16-5-wp6 P1 verify-auto)
  - 36s — 2026-11-02 (m16-5-wp5 P3 verify-codify, EXIT=0)
  - 43s — 2026-11-02 (m16-5-wp5 P2 verify-codify, EXIT=0)
  - 45s — 2026-11-02 (m16-5-wp5 P2 verify-auto, EXIT=0)
  - 35s — 2026-11-02 (m16-5-wp5 P1 verify-codify, EXIT=0)
  - 44s — 2026-11-02 (m16-5-wp5 P1 verify-auto re-run, EXIT=0)
  - 39s — 2026-11-02 (m16-5-wp5 P1 verify-auto, warm cache, EXIT=0)
  - 35s — 2026-10-27
  - 33s — 2026-10-27
  - 40s — 2026-10-27
  - 36s — 2026-10-27
  - 52s — 2026-10-26 (m16-5-wp3 P2 verify-codify)
  - 46s — 2026-10-26 (m16-5-wp3 P2 verify-auto)
  - 43s — 2026-10-26 (m16-5-wp3 P1 verify-codify)
  - 44s — 2026-10-26 (m16-5-wp3 P1 verify-auto; warm, timeout kept)
  - 42s — 2026-10-26 (P4 verify-codify)
  - 48s — 2026-10-26 (P4 verify-auto)
  - 39s — 2026-10-26 (P3 verify-codify)
  - 44s — 2026-10-26 (warm cache; timeout kept per the note above)
  - 52s — 2026-10-21 (m16-5-wp4 P1 verify-codify)
  - 44s — 2026-10-21 (m16-5-wp4 P1 verify-auto)
  - 34s — 2026-10-21
  - 35s — 2026-10-21
  - 49s — 2026-10-20 (m16-5-wp1 P1, warm cache)
  - 38s — 2026-10-20
  - 66s — 2026-09-29
  - 53s — 2026-09-29
  - 98s — 2026-09-29 (m16-wp1-media-probe P2 verify-codify)
  - 46s — 2026-09-29 (m16-wp1-media-probe P1 verify-codify, post-`cargo fmt`)
  - 109s — 2026-09-29 (m16-wp1-media-probe P1 verify-auto, cold `protocol-asset` rebuild)
  - 54s — 2026-09-29 (analytics-week-export P2 verify-codify)
  - 46s — 2026-09-28 (analytics-week-export P2 verify-auto)
  - 41s — 2026-09-28 (analytics-week-export P1 verify-codify)
  - 45s — 2026-09-28 (analytics-week-export P1 verify-auto)
  - 43s — 2026-09-28
  - 46s — 2026-09-28 (silent-supervisor P3 verify-codify)
  - 44s — 2026-09-28 (silent-supervisor P1 verify-auto)
  - 40s — 2026-09-28 (activity-log-append-tear task)
  - 40s — 2026-09-28 (supervisor-activity-record P3 verify-auto)
  - 43s — 2026-09-25
  - 45s — 2026-09-24 (F-b P5 codify)
  - 39s — 2026-09-24 (F-b P5 verify-auto)
  - 52s — 2026-09-24
  - 39s — 2026-09-23 (F-b Phase 1 verify-auto; Rust rebuild)
  - 31s — 2026-09-23 (paydown WP10 act)
  - 35s — 2026-09-23 (paydown WP9 P2 verify-codify)
  - 38s — 2026-09-23 (paydown WP9 P2 back-loop 3)
  - 31s — 2026-09-23 (paydown WP9 P1 verify-codify)
  - 38s — 2026-09-23 (paydown WP8 act; Rust rebuild)
  - 33s — 2026-09-23 (paydown WP7 P1 verify-codify; Rust rebuild)
  - 37s — 2026-09-23 (paydown WP7 P1 verify-auto; Rust rebuild)
  - 25s — 2026-09-23 (paydown WP6 run 2; 220 files / 2973 tests)
  - 35s — 2026-09-23 (paydown WP6 run 1; Rust rebuild after src-tauri edits)
  - 28s — 2026-09-23 (paydown WP5; 220 files / 2968 tests)
  - 35s — 2026-09-23 (paydown WP4; comments-only diff)
  - 28s — 2026-09-23 (paydown WP3 P2; 220 files / 2966 tests)
  - 26s — 2026-09-23 (paydown WP3 P1 verify-codify)
  - 27s — 2026-09-23 (paydown WP3 P1; first run with check:link, +~2s)
  - 38s — 2026-09-23 (paydown WP3 step 0; first green gate since v0.6.0)
  - 27s — 2026-09-22 (F-a WP4 COMPLETE; warm; frontend 218 files / 2959 tests)
  - 25s — 2026-09-22 (F-a WP4 P1 close; warm; frontend 211 files / 2884 tests)
  - 24s — 2026-09-22
  - 28s — 2026-09-21
  - 27s — 2026-09-21
  - 22s — 2026-09-17 (M14 WP3 P2 verify-auto, warm; frontend 2717 / Rust 926)
  - 99s — 2026-09-17 (M14 WP3 P1 verify-codify, cold-ish)
  - 32s — 2026-09-17 (M14 WP0 supervisor-hotfix, all 3 phases; warm cache; frontend 2711 / Rust ALL GREEN)
  - 103s — 2026-09-15
  - 33s — 2026-09-14 (pre-WP5 observability paydown; warm; frontend 2589 / Rust 901)
  - 38s — 2026-09-14 (M15 WP3 quality refactor; warm; frontend 2513 / Rust 887)
  - 33s — 2026-09-13 (M15 WP3 all 5 phases; warm cargo cache; frontend 2509 / Rust 887)
  - 32s — 2026-09-12 (warm cargo cache)
  - 93s — 2026-09-12
  - 96s — 2026-09-11
  - 104s — 2026-09-11
  - 31s — 2026-08-26
  - 29s — 2026-08-25
  - 30s — 2026-08-25
  - 31s — 2026-08-25
  - 34s — 2026-08-22
  - 55s — 2026-08-21 (M13.5 WP1; Rust 859 / frontend 2136)

## pnpm vite build

- **Last:** 1.15s (2026-07-18, M10 WP6 Phase B1: one-self-update-path revert — removed brew branch; built clean)
- **Use timeout:** 180000
- **History:**
  - 1.15s — 2026-07-18 (M10 WP6 Phase B1)
  - 1.23s — 2026-07-17 (M10 WP6 P1)
  - 1.19s — 2026-07-15 (WP6c-1 P2)
  - 1.96s — 2026-07-06 (mirror-fill-from-bottom)
  - 1.10s — 2026-06-28 (WP6 P3)

## pnpm install

- **Last:** 3s (2026-06-16)
- **Use timeout:** 120000
- **History:**
  - 3.5s — 2026-08-04 (147 files / 1806 pass)
  - 3.6s — 2026-08-04 (145 files / 1776 pass)
  - 3s — 2026-06-16

## pnpm tauri dev

- **Last:** 65s (2026-06-27, WP3 verify-self: cold-ish rebuild after source change — recompiled claudesk + plugins, ~65s to MCP-bridge bind + window)
- **Use timeout:** 600000
- **History:**
  - 65s — 2026-06-27 (WP3 P1 verify-self; cold-ish: source changed since last build, full claudesk + plugin recompile to bridge bind)
  - 15s — 2026-06-20 (warm rebuild after WP4 git2 add; cargo recompiled claudesk + plugins, ~14.8s)
  - 29s — 2026-06-16 (first compile; incremental rebuilds will be faster)

## pnpm tauri build

- **Last:** 119s (2026-12-24, /release v0.12.1: cold build alone, after a cargo clean that removed 27173 files / 14.6 GiB; Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 154s (2026-12-21, /release v0.12.0: cargo clean removed 149315 files / 66.4 GiB + cold build, timed together; Apple-signed + minisign-signed; notarization a separate 28s notarytool round-trip, not counted; the first submit hit the transient "No Keychain password item" error and passed one minute later)
- **Prior:** 108s (2026-12-16, /release v0.11.3: cargo clean removed 18099 files / 9.4 GiB + cold build, timed together; Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 111s (2026-12-15, /release v0.11.2: cargo clean removed 19674 files / 10.4 GiB + cold build, timed together; Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 110s (2026-12-04, /release v0.11.1: cargo clean removed 4667 files / 1.7 GiB + cold build, timed together; Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted; a first cut as v0.12.0 built in 112s after removing 13.4 GiB, then was re-versioned to 0.11.1 before publishing)
- **Prior:** 165s (2026-12-03, /release v0.11.0: cargo clean removed 165684 files / 64.4 GiB + cold build, timed together; Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted; the first submit failed on a locked screen and was retried)
- **Prior:** 246s (2026-11-27, /release v0.10.1: cargo clean removed 96919 files / 40.8 GiB in 9s + cold build, Apple-signed + minisign-signed; notarization a separate 27s notarytool round-trip, not counted; slowest cold build yet, still well inside the 600000 timeout)
- **Prior:** 154s (2026-11-20, /release v0.10.0: cargo clean + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted; first release on Xcode 27.2 + CLT 27.2)
- **Prior:** 129s (2026-11-17, /release v0.9.0: cargo clean removed 243573 files / 85.7 GiB + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 141s (2026-11-09, /release v0.8.3: cargo clean removed 45549 files / 17.0 GiB + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 151s (2026-11-08, /release v0.8.2: cargo clean removed 64056 files / 22.2 GiB + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 204s (2026-11-03, /release v0.8.1: cargo clean removed 69790 files / 25.6 GiB + cold build, Apple-signed + minisign-signed; notarization a separate 33s notarytool round-trip, not counted)
- **Prior:** 106s (2026-10-20, /release v0.8.0: cargo clean removed 41435 files / 17.5 GiB + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 104s (2026-09-29, /release v0.7.1: cargo clean removed 54256 files / 21.6 GiB + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 129s (2026-09-24, /release v0.7.0: cargo clean removed 45843 files / 16.0 GiB + cold build, Apple-signed + minisign-signed; notarization a separate notarytool round-trip, not counted)
- **Prior:** 117s (2026-09-23, /release v0.6.1: cargo clean removed 68363 files / 20.4 GiB + cold build, Apple-signed + minisign-signed; notarization a separate 28s notarytool round-trip, not counted)
- **Prior:** 120s (2026-09-22, /release v0.6.0: cargo clean removed 25978 files / 10.3 GiB + cold build, Apple-signed [Developer ID + hardened runtime] AND minisign-signed; notarization is a SEPARATE ~2min notarytool round-trip, not counted here)
- **Prior:** 116s (2026-09-18, /release v0.5.2)
- **Prior:** 105s (2026-09-17, /release v0.5.1: cargo clean removed 19973 files / 8.7 GiB + cold build, 1m18s rust + bundle triad [.dmg/.app.tar.gz/.sig], signed — "Finished 1 updater signature" confirms the key was read as CONTENTS not a path)
- **Prior:** 131s (2026-09-06, /release v0.4.0: cargo clean removed 116836 files / 38.7 GiB — largest yet + cold build, bundle triad, signed)
- **Use timeout:** 600000
- **History:**
  - 165s — 2026-12-03 (/release v0.11.0: cargo clean 165684 files/64.4GiB, signed + notarized)
  - 246s — 2026-11-27 (/release v0.10.1: cargo clean 96919 files/40.8GiB, signed + notarized)
  - 154s — 2026-11-20 (/release v0.10.0: cargo clean + cold build, signed + notarized)
  - 151s — 2026-11-08 (/release v0.8.2: cargo clean 64056 files/22.2GiB, signed + notarized)
  - 104s — 2026-09-29 (/release v0.7.1: cargo clean 54256 files/21.6GiB, signed + notarized)
  - 129s — 2026-09-24 (/release v0.7.0: cargo clean 45843 files/16.0GiB, signed + notarized)
  - 117s — 2026-09-23 (/release v0.6.1: cargo clean 68363 files/20.4GiB, signed + notarized)
  - 105s — 2026-09-17 (/release v0.5.1: cargo clean 19973 files/8.7GiB, 1m18s rust + bundle, signed)
  - 105s — 2026-09-15 (/release v0.5.0: cargo clean 39937 files/13.2GiB, 1m19s rust + bundle, signed)
  - 131s — 2026-09-06 (/release v0.4.0: cargo clean 116836 files/38.7GiB — largest yet, 1m22s rust + bundle, signed)
  - 106s — 2026-08-19
  - 114s — 2026-08-18 (/release v0.3.3: cargo clean 107736 files/36.1GiB — largest yet, 1m28s rust + bundle, signed)
  - 110s — 2026-08-06 (/release v0.3.2: cargo clean 81435 files/25.9GiB, 1m18s rust + bundle, signed)
  - 107s — 2026-08-03 (/release v0.3.0: cargo clean 0 files, 1m21s rust + bundle, signed)
  - 103s — 2026-07-20 (/release v0.2.9: cargo clean 11.8GiB, 1m21s rust + bundle, signed)
  - 102s — 2026-07-18 (/release v0.2.8 no-op target: cargo clean 1.6GiB, 1m18s rust + bundle, signed)
  - 110s — 2026-07-18 (/release v0.2.7: cargo clean 7.8GiB, 1m24s rust + bundle, signed)
  - 99s — 2026-07-17 (M10 WP1 probe "from" 0.2.5: fresh tauri-plugin-updater+process compile, 1m39s rust + bundle; "to" 0.2.6 warm-incremental 20.84s)
  - 88s — 2026-07-02 (/release v0.2.5 cold build: cargo clean removed 6.9GiB, full recompile ~63s incl. tauri-nspanel + bundle)
  - 91s — 2026-06-30 (/release v0.2.4 cold build: cargo clean removed 7.5GiB, full recompile ~67s incl. tauri-nspanel + bundle)
  - 92s — 2026-06-29 (/release v0.2.3 cold build: cargo clean removed 7.3GiB, full recompile ~67s incl. tauri-nspanel + bundle)
  - 102s — 2026-06-28 (/release v0.2.2 cold build: cargo clean removed 8.6GiB, full recompile ~77s incl. tauri-nspanel + bundle)
  - 89s — 2026-06-27 (/release v0.2.1 cold build: cargo clean removed 6.4GiB, full recompile ~65s incl. tauri-nspanel + bundle)
  - 83s — 2026-06-27 (/release v0.2.0 cold build: cargo clean removed 16.9GiB, full recompile ~60s incl. tauri-nspanel + bundle)
  - 73s — 2026-06-25 (/release v0.1.2 cold build: cargo clean removed 9.7GiB, full recompile ~50s + bundle)
  - 78s — 2026-06-24 (/release v0.1.1 cold build: cargo clean removed 24.4GiB, full recompile ~49s + bundle)
  - 32s — 2026-06-24 (dev-prod-isolation Phase 2 verify-human: prod .app for the concurrent test)
  - 40s — 2026-06-16

## pnpm tauri build --debug --bundles app --config src-tauri/tauri.dev.json --config '{"bundle":{"createUpdaterArtifacts":false}}'

- **Last:** 38s (2026-12-24, standalone dev app rebuild for claudesk-companion; warm cargo, timeout kept at the cold-run value)
- **Use timeout:** 155000
- **History:**
  - 38s — 2026-12-24 (standalone dev app rebuild, warm cargo)
  - 63s — 2026-12-03 (m19-wp7 Phase 2, cold cargo)

## cargo build (src-tauri)

- **Last:** 14.1s (2026-07-17, M10 WP2 P1: new production `updater` module wired [updater_check/updater_apply + migrated self-clear core], probe module removed — incremental recompile of claudesk crate)
- **Use timeout:** 131000  <!-- 14.1s warm; cold (dep re-resolve) has hit 47s → the 131000 floor still covers it -->
- **History:**
  - 14.1s — 2026-07-17 (M10 WP2 P1: new production updater module wired, probe module removed — incremental recompile)
  - 13.6s — 2026-07-16 (M9 WP7 build smoke: docs-only change, incremental recompile 13.60s — timeout kept at the 47s-cold sizing)
  - 47s — 2026-06-30 (debt-paydown WP1: dep removal forced re-resolve + relink, 46.76s)
  - 1s — 2026-06-29 (M7 WP1: warm rebuild, tray module + features already compiled)
  - 12s — 2026-06-27 (M5 WP5 Phase 1 compile gate: pip_set_visible/teardown/focus-probe/menu item)
  - 10s — 2026-06-26 (M5 WP3 P1: warm rebuild after pip module rename — compile gate)
  - 50s — 2026-06-25 (M5 WP1: tauri-nspanel v2.1.0 @a3122e89 fetch + compile vs tauri 2.11.2, clean)

## pnpm test

- **Last:** 3.14s wall / 2.39s exec (2026-08-18, paydown WP1 close — 165 files / **2118** pass, 0 fail. ⚠️ **This corrects a stale figure:** the prior entry recorded 2115 for M13 WP4, but HEAD already read **2118** before any WP1 edit — verified by stashing WP1's changes and re-counting, so the +3 predates WP1 and is not its delta. WP1 is count-NEUTRAL (2118 → 2118), which for a no-behavior narrowing IS the attribution. ⚠️ A hand-maintained count in a doc is a drift channel; re-count rather than trusting the entry when attribution matters)
- **Prior:** 3.69s wall / 1.78s exec (2026-08-14, M13 WP2 Phase 1 verify-auto — 163 files / **2045** pass, 0 fail. +19 over WP1's 2026: 18 new in `skillButtons.test.ts` (the skill-button row) and +1 net in `sessionStartButton.test.ts`, whose assertions were retargeted rather than deleted when the row absorbed the standalone `/session-start` button)
- **Prior:** 4.48s wall / 1.86s exec (2026-08-14, M13 WP1 Phase 1 verify-codify — 162 files / 2026 pass, 0 fail. WP1 was a probe: zero lines under `src/`, so its run's only job was attribution)
- **Use timeout:** 120000
- **History:**
  - 3.69s wall / 1.78s exec — 2026-08-14
  - 4.48s wall / 1.86s exec — 2026-08-14
  - 3.05s wall / 1.87s exec — 2026-08-11
  - 3.5s wall / 2.66s exec — 2026-08-05
  - 3.5s wall / 2.5s exec — 2026-08-04
  - 3s wall / 2.62s exec — 2026-08-03
  - 1.9s — 2026-08-01 (M11 WP1 P1 verify-auto: 1470 pass, +0 — knowledge-only phase, baseline confirm)
  - 2.0s — 2026-08-01 (M11.5 WP3 P1 verify-codify: +7, 1467 pass — cross-surface copy-promise guard)
  - 1.9s — 2026-08-01 (M11.5 WP3 P1 build: +11, 1460 pass — time-tracking copy guard)
  - 2.5s — 2026-07-31 (M11.5 /product-wbs baseline: 121 files / 1400 pass)
  - 2.3s — 2026-07-29 (WP3 P4 verify-codify: +2, 1307 pass — WP3 COMPLETE)
  - 2.3s — 2026-07-29 (WP3 P3 verify-codify: +12, 1278 pass)
  - 2.2s — 2026-07-29 (WP3 P3 build: +6, 1262 pass)
  - 2.14s — 2026-07-29 (WP3 P2: +12, 1253 pass)
  - 1.79s — 2026-07-28 (M10.9 WP2 P4 verify-codify: +3 coerce-behavior tests → 111 files / 1239 pass)
  - 1.68s — 2026-07-28 (M10.9 WP2 P4 operator-requested picker Settings button: +5 discovery-parity tests → 111 files / 1236 pass)
  - 1.70s — 2026-07-28 (M10.9 WP2 P4 build: migrate 3 controls + gate + retire picker strip → 111 files / 1231 pass)
  - 1.71s — 2026-07-28 (M10.9 WP2 P3 verify-codify: no-backdrop + z-index pins → 110 files / 1225 pass)
  - 1.78s — 2026-07-28 (M10.9 WP2 P3 P3.2 back-loop fix: escDismiss pure seam + 6 exhaustive tests, replaced the misleading source-order guard → 110 files / 1223 pass)
  - 1.77s — 2026-07-28 (M10.9 WP2 P3 build: ⌘, Settings panel shell + menu item → 109 files / 1217 pass)
  - 1.90s — 2026-07-28 (M10.9 WP2 P2 verify-codify: +4 meta-tests, caught+fixed a camelCase matcher defect → 107 files / 1199 pass)
  - 1.78s — 2026-07-28 (M10.9 WP2 P2 build: consumption seam + OFF-invariant guard → 107 files / 1195 pass)
  - 1.59s — 2026-07-28
  - 3.29s — 2026-07-20 (backlog-paydown WP6 verify-auto: +1 tie assertion, comment/naming nits → 105 files / 1181 pass)
  - 1.87s — 2026-07-20 (backlog-paydown WP5 verify-auto: dead-code cleanup, −4 viewportFromRange tests → 105 files / 1181 pass)
  - 1.87s — 2026-07-20 (backlog-paydown WP4 verify-auto: dashboard dedup, 1 wiring-guard test updated → 105 files / 1185 pass)
  - 1.87s — 2026-07-20 (backlog-paydown WP3 verify-auto: query/reclassify dedup, no new FE tests → 105 files / 1185 pass)
  - 1.71s — 2026-07-19 (M10.5 WP4 P1 codify: +2 bridge UTF-8 round-trip tests → 105 files / 1176 pass)
  - 1.75s — 2026-07-18 (M10 WP6 Phase B1: revert — 105 files / 1163 pass)
  - 1.99s — 2026-07-17 (M10 WP6 P2 brew real-check-and-notify: 106 files / 1170 pass)
  - 1.78s — 2026-07-17 (M10 WP4 P5 build: +9 menu/picker-updates tests → 106 files / 1154 pass)
  - 2.38s — 2026-07-17 (M10 WP4 P4 codify: +2 layout-invariant guards → 104 files / 1145 pass)
  - 2.72s — 2026-07-17 (M10 WP4 P4 build: +11 updateFlowState/updaterWiring tests → 104 files / 1143 pass)
  - ~2s — 2026-07-17 (M10 WP4 P3 build: +12 updateNotifyState pure-gate tests → 102 files / 1132 pass)
  - 2.21s — 2026-07-17 (M10 WP2 P2 verify-auto regression: probe UI removed + throwaway UpdaterTrigger added [no dedicated test] → 101 files / 1120 pass, unchanged)
  - 2.43s — 2026-07-17 (M10 WP1 P2 verify-codify regression; 101 files / 1120 pass, no new FE tests)
  - 2s — 2026-07-15 (M9 WP6c-2 P2 verify-codify: +21 compareMath pins + 2 Compare-enabled updates → 101 files / 1120 pass)
  - 1.68s — 2026-07-15 (M9 WP6b-4 re-spec P2 verify-codify: +1 Minimap-alignment pin → 99 files / 1083 pass)
  - 1.67s — 2026-07-15 (M9 WP6b-4 re-spec P2: +3 dashboardWiring pins → 99 files / 1082 pass)
  - 1.84s — 2026-07-15 (M9 WP6b-4 re-spec P1: +18 flexible-timeline math pins → 99 files / 1079 pass)
  - 2.68s — 2026-07-15 (M9 WP6b-4 P2: +6 nowMarkerAbsMin pins → 99 files / 1061 pass)
  - 1.64s — 2026-07-15 (M9 WP6b-4 P1: multi-day coordinate core pins → 99 files / 1055 pass)
  - 1.62s — 2026-07-14 (M9 WP6b-2 P4: SidePanel + click-to-select seam → 99 files / 1015 pass)
  - 1.6s — 2026-07-08 (M9 WP6a P3 F12 back-loop: dropped Most-used-tool stat + retuned palette → 89 files / 857 pass)
  - 1.5s — 2026-07-08 (M9 WP5 P3: +7 pickerTimeTrackingWiring.test.ts → 83 files / 813 pass)
  - 1.48s — 2026-07-08 (M9 WP4 P3 build: +5 timeAnalytics.test.ts [DTO shape + ?raw invoke-wiring guards] → 82 files / 806 pass)
  - 1.37s — 2026-06-28 (M6 WP8 static gate: 780 pass / 79 files, verification-only baseline)
  - 1.3s — 2026-06-28 (M6 WP7 P3 build: 731 pass / 75 files, +5 pickerYoloWiring guards)
  - 1.3s — 2026-06-28 (M6 WP7 P2 build: 726 pass / 74 files, +3 cc-yolo menuBridge + App.tsx wiring guards)
  - 1.3s — 2026-06-27 (M6 WP5 verify-codify: 719 pass / 74 files, +8 editorWrapToggle + wrap cases)
  - 1.3s — 2026-06-27 (M6 WP4 verify-codify: 711 pass / 73 files, +17 terminalFontZoom)
  - 1s — 2026-06-27 (M5 WP5 P2R tri-state rework verify-codify: 670 pass / 71 files)
  - 1s — 2026-06-27 (M5 WP5 Phase 1 verify-codify: 670 pass / 71 files, +1 menu-wiring guard)
  - 1s — 2026-06-26 (M5 WP4 Phase 5 verify-codify: 669 pass / 71 files)
  - 1s — 2026-06-26 (M5 WP4 Phase 4 verify-codify: 663 pass / 71 files)
  - 1s — 2026-06-26 (M5 WP4 Phase 3 verify-codify: 652 pass / 71 files)
  - 1s — 2026-06-26 (M5 WP4 P3 rebuild: +9 pipPanelSize (content-driven size); pip-scoped 49)
  - 1s — 2026-06-26 (M5 WP4 P2: 640 pass / 70 files, +3 switcher wiring guards)
  - 1s — 2026-06-26 (M5 WP4 P1: 637 pass / 70 files, +pipLayout (16) + WP4 wiring guards)
  - 1s — 2026-06-26 (M5 WP3 P3: 622 pass / 69 files, +9 mirrorFrameSharing + mirror guards)
  - 1s — 2026-06-26 (M5 WP3 P2: 610 pass / 68 files, +5 pipFanoutWiring guards)
  - 1s — 2026-06-26 (M5 WP3 P1: 600 pass / 66 files, +9 pipEntryWiring guards)
  - 1s — 2026-06-25 (QoL-WP8 P2: 591 pass, +7 stickyHeaderStacking)
  - 1s — 2026-06-25 (QoL-WP8 P1: 584 pass, +5 commitsCollapsedDefault)
  - 1s — 2026-06-25 (QoL-WP7 P2: 579 pass)
  - 1s — 2026-06-25 (QoL-WP7 P1: 573 pass)
  - 1s — 2026-06-25 (QoL-WP6 verify-codify: +8 newWorkspaceChord cases → 61 files / 562 tests; run ~1.05s)
  - 1s — 2026-06-25 (QoL-WP5 Phase 3 verify-codify: +11 ?raw wiring assertions → 60 files / 514 tests; run ~1.07s)
  - 1s — 2026-06-25 (QoL-WP5 Phase 2 verify-codify: +16 pure-seam tests → 59 files / 503 tests; run ~1.04s)
  - 1s — 2026-06-25 (QoL-WP1 Phase 3 verify-codify: +8 dirtyDocCount + closeWorkspaceSpec tests → 53 files / 456 tests)
  - 1s — 2026-06-25 (QoL-WP1 Phase 1 verify-codify: +6 closeWorkspace focus-repick tests → 52 files / 448 tests; run ~0.94s)
  - 1s — 2026-06-23 (M4 WP4b verify-codify: +5 focusHalf derivation tests → 49 files / 426 tests; run ~0.86s)
  - 1s — 2026-06-23 (M4 WP2 P4: +6 mapIpcError picker-error-surfacing tests → 39 files / 361 tests; run ~0.74s)
  - 1s — 2026-06-23 (M4 WP2 P1 codify: +1 3+-workspace generalization test → 38 files / 355 tests; run ~0.94s)
  - 1s — 2026-06-23 (M4 WP2 P1 build: +4 openWorkspace append/focus-existing + viewFor N>1 → 38 files / 354 tests; run ~0.78s)
  - 1s — 2026-06-22 (M4 WP1 verify-codify: 38 files / 350 tests, no new tests — throwaway probe phase; run ~0.73s)
  - 1s — 2026-06-21 (WP11 P4: +10 railWidth cases → 35 files / 337 tests; run ~0.73s)
  - 1s — 2026-06-21 (WP11 P3: +6 gitStatus cases → 34 files / 327 tests; run ~0.67s)
  - 1s — 2026-06-21 (WP11 P1: +4 cases → 33 files / 321 tests; run ~0.63s)
  - 1s — 2026-06-16

## pnpm lint

- **Last:** <1s (2026-07-28, M10.9 WP1 close: 0 errors, 1 pre-existing warning [XtermPane.tsx:464 exhaustive-deps])
- **Use timeout:** 120000
- **History:**
  - <1s — 2026-07-28
  - 1s — 2026-06-16

## tooling/autofire-timing/probe.sh --arm cc-ready --runs 5
- **Last:** 54s (2026-08-19)
- **Use timeout:** 141000
- **Note:** one delay arm, 5 cold CC spawns. A `--arm delay-sweep` run walks 6 delays and costs
  roughly 6x this — budget ~5 min and pass a timeout accordingly.
- **History:**
  - 54s — 2026-08-19

## python3 tooling/autofire-timing/test_probe.py

- **Last:** <1s (2026-08-04, M12 WP3 Phase 1 — 21 tests, pure predicate/verdict logic, no subprocess)
- **Use timeout:** 60000
- **History:**
  - <1s — 2026-08-04

## cargo test --test stale_dead_code_allows -- --ignored

The stale-`#[allow(dead_code)]` guard (paydown WP1, 2026-08-12). `#[ignore]`d because it shells out
to its own `cargo check` with `RUSTFLAGS="--force-warn dead_code"` — run it explicitly in the
per-phase verify-auto gate, alongside `clippy --all-targets`.

⚠️ First run after any change to the crate's non-test sources pays a **full recompile into a
separate target dir** (`target/force-warn-dead-code`, kept distinct so it does not invalidate the
ordinary build's cache — the two use different `RUSTFLAGS`). Warm runs are ~1s.

- **Last:** 33s cold / 0.65s warm (2026-08-12, paydown WP1: 9 attributes, all accurate → pass;
  mutation-proven by adding a stale attribute above `read_default_model`, which failed it and
  named `src/config_store/mod.rs:220`)
- **Use timeout:** 120000
- **History:**
  - 33s cold / 0.65s warm — 2026-08-12

## cargo test

- **Last:** 3.78s exec / 10.79s wall (2026-08-18, paydown WP1 close: full `cargo test -p claudesk`, **828 lib** + 16 hook_pl_output + 1 integration = **845 pass** / 0 fail, +1 ignored. ⚠️ **Exactly the M13 WP4 baseline** — WP1 is pure visibility narrowing with no behavior change, so an unchanged count IS the attribution. The load-bearing check for WP1 was not this suite but `clippy --all-targets -D warnings` plus two mutation probes: a green suite cannot distinguish a real narrowing from a no-op)
- **Prior:** 3.92s exec (2026-08-18, M13 WP4 verify-codify: full `cargo test -p claudesk`, **828 lib** + 16 hook_pl_output + 1 integration = **845 pass** / 0 fail, +1 ignored. ⚠️ **Exactly the WP3 close baseline** — WP4 touched no Rust, so an unchanged count IS the attribution. Run from `src-tauri/` with an explicit cargo PATH; the dev app was running but a running binary does not contend on the `target/` lock)
- **Prior:** 18.6s wall / 3.86s warm exec (2026-08-14, M13 WP1 Phase 1 verify-codify: full `cargo test -p claudesk`, **827 lib** + 16 hook_pl_output + 1 integration = **844 pass** / 0 fail, +1 ignored. Phase 1 touched no Rust — measurements + doc edits only — so this run's only job is attribution, and the count matches `CLAUDE.md`'s recorded 827. ⚠️ A verify-human finding claiming the app-quit clean-exit route had no caller was **retracted** this phase: the clear is implemented in `perform_quit_teardown` and covered by 4 tests. No code changed, so no count movement is expected or observed)
- **Prior:** 12s wall / 4.04s warm exec (2026-08-12, paydown WP1 verify-auto: full `cargo test -p claudesk`, **823 lib** + 16 hook_pl_output + 1 integration = **840 pass** / 0 fail, **+1 ignored**. Deleting the callerless `project_get_default_model` command left the lib count **unchanged at 823** — the right result, since no test drove it; that is the attribution. The new ignored test is `stale_dead_code_allows`, which is opt-in because it runs its own `cargo check`)
- **Prior:** 14s wall / 4.80s warm exec (2026-08-12, M12 WP5 Phase 1-3 verify-auto: full `cargo test -p claudesk`, **823 lib** + 16 hook_pl_output + 1 integration = **840 pass** / 0 fail. WP5 is frontend-only so far, so this run's job is attribution — the count matches WP4d exactly, confirming the guard work is inert to Rust)
- **Prior:** 8s wall / 4.30s warm exec (2026-08-11, M12 WP4d verify-auto: full `cargo test -p claudesk`, **823 lib** + 16 hook_pl_output + 1 integration = **840 pass** / 0 fail. WP4d touched no Rust at all, so this run's only job is attribution — the count matches WP4c's post-review close, confirming the doc edits are inert)
- **Use timeout:** 510000
- **History:**
  - 18.6s — 2026-08-14
  - 12s — 2026-08-12
  - 14s — 2026-08-12
  - 8s wall / 4.30s exec — 2026-08-11 (840 total; WP4d doc-only — run purely to prove inertness)
  - 7s wall / 3.84s exec — 2026-08-10 (838 total, unchanged; WP4c Phase 1 baseline — CSS-only change, run purely to fix attribution)
  - 7s wall / 3.93s exec — 2026-08-07 (838 total: 821 lib + 16 hook + 1; WP4b complete)
  - 7s wall / 4.18s exec — 2026-08-07 (817 lib pass, +7 WP4b Phase 2 spawn-env)
  - 9s wall / 5.5s exec — 2026-08-06 (810 lib pass, +11 WP4b drive-mode)
  - 8s wall / 4.0s exec — 2026-08-05 (781 lib pass, +4 round-trip)
  - 8s — 2026-08-04 (776 pass, warm)
  - 8s — 2026-08-04 (765 pass, warm)
  - 19s wall / 4.06s exec — 2026-08-03
  - 4.04s warm — 2026-07-31 (M11.5 WP1 P1; full run, 698 pass)
  - ~300s cold (estimate, backgrounded) — 2026-07-31 (WP3.5b P1; first post-`cargo clean` run)
  - 0.78s — 2026-07-29 (WP3 P4 verify-codify: +2, 581 lib)
  - 0.71s — 2026-07-29 (WP3 P1 verify-codify: +2, 579 lib)
  - 0.76s — 2026-07-29 (WP3 P1 build: +12, 577 lib)
  - 0.73s — 2026-07-28 (M10.9 WP2 P4 verify-codify: +1 milestone-invariant source guard [proven to bite by injecting a ~/.claude/skills path], 565 lib pass; warm)
  - 0.75s — 2026-07-28 (M10.9 WP2 P3 verify-codify: +1 settings_id membership pin [proven to bite where the 5 iterate-FUNCTIONAL_IDS tests do not], 564 lib pass; warm)
  - 0.74s — 2026-07-28 (M10.9 WP2 P1 verify-codify: +2 persistence-contract tests, 563 lib pass; warm)
  - 0.75s — 2026-07-28 (M10.9 WP2 P1 build: workflow_features_enabled field + workflow_gate module, 561 lib pass; warm)
  - 3.54s — 2026-07-28
  - 0.69s — 2026-07-20 (backlog-paydown WP7 P2 codify: +validate_root canonical-form-tolerance pin, 556 lib + 6 integ + 1 shell-history pass; warm)
  - 0.71s — 2026-07-20 (backlog-paydown WP7 P2 build: validate_root + AppHandle-injected commands, 555 lib + 6 integ + 1 shell-history pass; warm)
  - 0.86s — 2026-07-20 (backlog-paydown WP7 P1: leaf-symlink full-target canonicalize in resolve_within, 550 lib + 6 integ + 1 shell-history pass; warm)
  - 0.69s — 2026-07-20 (backlog-paydown WP6: surface change-point precompute + ACTIVECTX single-lock + hook privacy-test self-consistency, 547 lib + integ pass; warm)
  - 1.07s — 2026-07-20 (backlog-paydown WP5: dead-code cleanup + 8 targeted per-item allows, 547 lib pass; warm-ish)
  - 0.69s — 2026-07-20 (backlog-paydown WP3: query/reclassify dedup, 547 lib pass unchanged; warm)
  - 0.68s — 2026-07-19 (M10.5 WP4 P2 codify: color_tty_env +LANG/LC_ALL locale — 547 lib pass [+1 locale test], warm)
  - 0.92s — 2026-07-17 (M10 WP4 P2 build: +2 download-progress tests, 547 lib + 6 integ pass; warm)
  - 0.72s — 2026-07-17 (M10 WP4 P1 build: +6 updater-prefs tests, 545 lib + 6 integ pass; warm)
  - 0.82s — 2026-07-17 (M10 WP3 verify-codify: full lib 539 pass + 6 integ pass; warm)
  - 0.58s — 2026-07-17 (M10 WP3 verify-auto: +9 updater tests [install_source detection + brew-defer command shape], 539 lib pass; warm)
  - 0.76s — 2026-07-17 (M10 WP1 P2 verify-codify; warm, 530 lib pass, +6 updater_probe tests)
  - 0.81s — 2026-07-17 (M10 WP1 P1 verify-codify regression; warm, 524 lib pass, no new tests)
  - 1s — 2026-07-15 (M9 WP6c-2 P1; warm, 523 lib pass)
  - 3.74s — 2026-07-14 (M9 WP6b-3 P1; cold-ish first compile)
  - 0.72s — 2026-07-08 (M9 WP5 P1; warm)
  - 0.72s — 2026-07-08 (M9 WP5 P1: +7 tracking-toggle tests [time_tracking_enabled settings + write-gate seam], 463 lib + 5 integ = 468 pass; warm)
  - 0.80s — 2026-07-08 (M9 WP4 P3 build: +7 time_store::commands tests [time_analytics_query], 457 lib + 5 integ = 462 pass; warm)
  - 1.00s — 2026-07-08 (M9 WP4 P2 build: +15 time_store::query tests [day/range/week builders + snake_case DTO key-shape], 450 lib + 5 integ = 455 pass; warm. Cold compile of the new chrono dep was ~12s.)
  - 0.72s — 2026-07-08 (M9 WP4 P1 build: +2 reclassify tests [surface_tie_break_is_last_wins_same_ms, trailing_open_await_is_bounded_at_window_end_not_dropped], 435 lib pass; warm)
  - 0.69s — 2026-07-07 (M9 WP2.5 P4 codify [FINAL]: +4 tests [launch tool-id all 3, launch gate-off, ActiveSurface attribution, surface-change detect], 367 lib + 5 integ = 372 pass; warm)
  - 0.70s — 2026-07-07 (M9 WP2.5 P3 codify: +3 tests [keystroke privacy SECRETKEYS, gate on/off, count+attribution], 363 lib + 5 integ = 368 pass; warm)
  - 0.79s — 2026-07-07 (M9 WP2.5 P2 codify: +4 tests [set_active_context round-trip/clear, focus-row attribution, empty-context blur], 360 lib + 5 integ = 365 pass; warm)
  - 0.73s — 2026-07-07 (M9 WP2.5 P1 build: +11 native-signal tests [NativeSignal/native_row/write_native_gated: round-trip, privacy-on-structured-fields, now_ms sanity, gate-off zero-IO], 356 lib + 5 integ = 361 pass; warm)
  - 0.69s — 2026-07-07 (M9 WP2 P3 codify: +1 fan-out gate-OFF stream test [socket_stream_fans_out_but_gate_off_writes_nothing], 345 lib + 5 integ = 350 pass; warm)
  - 0.75s — 2026-07-07 (M9 WP2 P2 codify: +time_store module 17 tests [15 build + 2 real-file WAL/persist codify], 341 lib + 5 integ = 346 pass; warm)
  - 0.72s — 2026-07-07 (M9 WP2 P1 codify: +5 hook_pl_output integration tests [Perl hook output + privacy invariant], 324 lib + 5 integ = 329 pass; warm)
  - 0.69s — 2026-06-29 (M7 WP2 codify: +toggle_pip_cycles + tray_menu_ids_route tests, 302 pass; warm)
  - 0.69s — 2026-06-29 (M7 WP1 codify: +1 DTO serde round-trip test, 300 pass; warm)
  - 40s — 2026-06-29 (M7 WP1 build: +4 tray tests, 299 pass; cold compile of new tray-icon + image-png deps ~40s, run ~0s)
  - 0.69s — 2026-06-28 (M6 WP8 static gate: 295 pass, verification-only baseline)
  - 1s — 2026-06-28 (M6 WP9 codify: +len_tracks_open_workspace_count + on_mode/arm_summon count tests, 295 pass; warm 0.69s)
  - 1s — 2026-06-28 (M6 WP7 P1 codify: +1 cc_yolo_absent_in_present_file test, 291 pass; warm 0.68s)
  - 4s — 2026-06-28 (M6 WP7 P1 build: +5 cc_yolo/build_cc_argv tests, 290 pass; cold-ish compile ~3.5s, run 0.71s)
  - 0.67s — 2026-06-28 (WP6 P2 codify, 285 pass)
  - 0.72s — 2026-06-28 (WP6 P1 codify, 283 pass)
  - 0.64s — 2026-06-27 (m5-wp5, 266 pass)
  - 1s — 2026-06-27 (m5-wp5 MAJOR-findings refactor: View-menu checkmark refresh; 266 pass, no behavior change)
  - 1s — 2026-06-27 (M5 WP5 P2 tri-state rework: 266 pass, pip_mode enum)
  - 1s — 2026-06-27 (M5 WP5 P2 build: 264 pass, +6 settings + pip state-machine)
  - 1s — 2026-06-26 (M5 WP4 P2: 258 pass, +9 layout enum + settings store)
  - 3s — 2026-06-26 (M5 WP2 verify-codify: 249 pass, no new tests — probe deliverable is the wbs.md verdict; dev-only mcp-bridge wiring compiles under debug_assertions w/ no test regression)
  - 5s — 2026-06-25 (M5 WP1 verify-codify: 249 pass, no new tests — probe knowledge artifact is the wbs.md verdict)
  - 7s — 2026-06-25 (QoL-WP5 Phase 1 build: delete_file_core + delete_file command + IsDirectory variant; +6 editor_fs tests, 237 pass; warm recompile)
  - 6s — 2026-06-25 (QoL-WP2 Phase 2 build: Notification gated on notification_type; +7 tests, 231 pass; warm recompile)
  - 7s — 2026-06-25 (QoL-WP2 Phase 1 build: PostToolUse→Running + CLAUDESK_EVENTS 3→4; +3 tests, 224 pass; warm recompile)
  - 4s — 2026-06-25 (QoL-WP1 Phase 2 verify-auto: no new Rust — frontend-only unmount-kill; 221 pass, no regression; warm run 0.62s)
  - 6s — 2026-06-24 (QoL-WP0 fs-watcher Phase 1 — new fs_watch module, 13 unit tests incl. ignore-filter + FsChange snake_case DTO, 221 pass)
  - 5s — 2026-06-24 (app-menu-bar Phase 1 codify — new app_menu module, 3 unit tests incl. FUNCTIONAL_IDS uniqueness, 208 pass)
  - 6s — 2026-06-23 (M4 WP2 P4 — +1 registry_generalizes_to_n_gt_1 test, 186 pass)
  - 6s — 2026-06-23 (M4 WP2 P3 codify — +1 kill_all_is_best_effort test (FailingSession double), 185 pass)
  - 6s — 2026-06-23 (M4 WP2 P3 — +1 kill_all_runs_grace_windows_in_parallel test, 184 pass; FakeSession gained a kill_delay seam)
  - 5s — 2026-06-22 (M3 WP4 P1 — +14 status_broadcaster tests, 178 pass; warm recompile + run ~0.63s)
  - 9s — 2026-06-22 (M3 WP2 P1 — +13 hook_install tests, 151 pass)
  - 8s — 2026-06-22 (WP11 path-keying task: +2 nested-workspace tests → 138 pass; recurse_untracked_dirs fix, no new deps)
  - 8s — 2026-06-21 (WP11 P2: new git_status module, +8 status_map_core tests → 136 pass; reuses git2/git_diff, no new deps)
  - 4s — 2026-06-21 (warm, WP12 P1: +4 stat_file_core tests → 111 pass; no new deps, serde already present)
  - 5s — 2026-06-20 (warm, WP10 P1: +8 walk_tree_core tests → 90 pass; no new deps, reused ignore crate)
  - 30s — 2026-06-20 (cold build, WP6 P1: +9 fs_index tests → 82 pass; ignore 0.4.26 dep tree compiled, test run itself ~0.37s)
  - 6s — 2026-06-20 (warm, WP5 P1: +4 merge_command tests → 71 pass; sublime module generalized for Sublime Merge)
  - 7s — 2026-06-20 (warm, WP4 Phase A: +12 tests → 72 pass; git_diff hunks + commit log/diff)
  - 21s — 2026-06-20 (cold build, WP4 git_diff: +13 tests → 60 pass; git2 0.21 linked fast, no slow C compile)
  - 6s — 2026-06-19 (warm rebuild, WP9 P1.1/P1.3: +6 tests → 35 pass; test run itself ~0s)
  - 8s — 2026-06-19 (cold build of WP8 global-shortcut dep tree: 31 tests pass; test run itself ~0s)
  - 11s — 2026-06-19 (cold build of WP7 cc_session dep tree; test run itself ~0s warm)
  - 17s — 2026-06-18 (cold; new dep tree from WP6 — incremental runs are ~2s)
  - 2s — 2026-06-16

## npm run pip (tooling/demo)
- **Last:** 19s (2026-06-29, round-3 10s loop)
- **Use timeout:** 180000
- **History:**
  - 19s — 2026-06-29 (round-4: +mouse react + 1+⏎ keycap, 10s/150 frames)
  - 19s — 2026-06-29 (round-3 re-author: 10s loop, 150 frames, region-switch ending)
  - 18s — 2026-06-29 (round-2 re-author: 9s loop, 135 frames)
  - 16s — 2026-06-29
