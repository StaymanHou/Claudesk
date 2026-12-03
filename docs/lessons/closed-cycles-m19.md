# Closed-cycle properties: M19 (a second agent CLI, basic tier: `agy`)

Extracted VERBATIM from the project-root `CLAUDE.md` "Current Milestone" section at M19's `/product-finalize`
(2026-12-03). M19 is **closed** (WP1–WP7), released in `v0.11.0` and accepted on that installed build at WP7. The
operator waived the `agy` dot on a real turn to dogfooding: no `agy` turn ran during acceptance, so the installed
build's dot has not been seen yet. On the first real turn, `grep 'agent=agy' …/com.claudesk.app/status-channel.log`
should show `PreInvocation`→running.

⚠️ Where this file and the `arch/` set differ, **the `arch/` set is the authority**: `arch/agent-clis.md` (its
per-WP as-built notes win over its design text) is the AS-BUILT record. The cycle's WBS, research and roadmap entry
are in `workflow-system/product/archive/milestone-19-agy-basic-tier/`.

## The milestone paragraph, as it stood at close

⭐ **Active: M19, a second agent CLI at a basic tier (`agy`, Google Antigravity CLI)** (planned 2026-12-01). Roadmap → "Milestone 19"; WPs in `workflow-system/product/wbs.md` (WP1 is the probe P1–P3); design in `workflow-system/product/arch/agent-clis.md`. Identity: **CC-first, others basic** (vision revision 2026-12-01; prior `cc-first-other-agents-basic`, which amends `a-workspace-is-its-cc-session`). ⚠️ Nothing CC-specific is generalized. "Does this agent get X" goes ONLY through `agent_caps` / `agentCaps`. `agy` status comes from its official hooks only, and a partial dot is accepted (never scraped). ✅ M18 closed 2026-11-20 (rulings → `docs/lessons/closed-cycles-m18.md`), and the 2026-11-27 paydown shipped in `v0.10.1`. ✅ The installed-build acceptance owed since `v0.10.1` was taken on `v0.11.0` at M19 WP7 (2026-12-03). The unlisten rejection was shown to be dev-only (StrictMode): 0 on a fix-absent bundled build vs 19 on a fix-absent dev build. ✅ The `tank-sim-lite-demo` workspace moved to the mini on 2026-11-18 (tank's checkpoint is **2026-12-11**). After the move, tank writes to its own `workflow-system/outbox/` on the mini ("read tank's outbox" = fetch it over ssh), and messages to tank go over ssh into the mini's `~/tank-sim-lite-demo/workflow-system/inbox/` (one file, no commit).
