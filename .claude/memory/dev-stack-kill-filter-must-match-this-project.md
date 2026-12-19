---
name: dev-stack-kill-filter-must-match-this-project
description: A kill loop over `ps | grep vite.js|esbuild` hits OTHER projects' dev servers; filter on this repo's path AND the PIDs you launched, never on a tool name.
metadata:
  type: feedback
---

When stopping the `pnpm tauri:dev` stack you launched, never kill every PID a name-pattern grep returns (`vite.js`, `esbuild --service`, `pnpm dev`). Other workspaces run their own Vite/esbuild/vite-node processes: on 2026-12-19 (M21 WP4) such a loop killed PID 14846, a child of another session's verification run in `<another project>`, while stopping Claudesk's dev stack.

**Why:** the process names are generic to every Vite project on the machine; reading the list is not enough when the kill is a loop over it.

**How to apply:** kill by an explicit PID list built from processes whose command line contains `/Personal/projects/claudesk/` (or `target/debug/claudesk` you started) AND whose start time matches your launch; prefer killing the launcher's process tree (the `pnpm tauri:dev` PID and its descendants via `pgrep -P`). Show the list, then kill only those. Related: [[never-touch-the-prod-app-or-its-listener]], [[lsof-ti-tcp-misses-ipv6-vite]].
