---
stage: context
state: complete
updated: 2026-12-01
---

# Context

The project CLAUDE.md is at `CLAUDE.md` (project root). It is hand-curated and was **merged, not regenerated**: only its "Current Milestone" section (M19 active) and the direction line changed. `.gitignore` already matched the artifact-tracking policy, and the project-memory symlink already existed, so neither changed.

**Active milestone:** **Milestone 19: a second agent CLI, basic tier (`agy`).** It was planned on 2026-12-01 through:
- a `/product-vision` revisit: "CC-first, others basic", the new prior `cc-first-other-agents-basic`, and the agent as a picker-row setting;
- an entry `/util-grill-me`: a partial status dot from `agy`'s official hooks is acceptable;
- `/product-research`: `agy` hooks map onto all four states (`--continue` was believed directory-scoped; ⚠️ refuted at WP1 P3, see below);
- `/product-arch`: `arch/agent-clis.md`, DESIGNED;
- `/product-wbs`: 7 WPs.

**First work package:** **WP1: Probe, `agy` 1.5.21 behavior** (hook capture incl. env inheritance and the background `Stop`; exit command and bracketed paste; `agy -c` with no cache entry). It gates WP2–WP6. ✅ Done 2026-12-01: P3 refuted `-c` scoping (it falls back to an ancestor dir's conversation), so the resume uses `--conversation=<id>` from the exact key; R-9 (a fail-closed `PreToolUse` hook) was ruled KEEP-under-rule.
