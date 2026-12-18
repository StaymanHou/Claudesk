---
name: zsh-log-builtin-shadows-usr-bin-log
description: In the Bash tool's zsh, bare `log show …` hits zsh's builtin `log` and fails with "too many arguments" (or prints nothing under 2>/dev/null); call /usr/bin/log.
metadata:
  type: project
---

zsh has a builtin `log` (it lists logins/logouts) that shadows macOS's unified-log CLI. `log show
--start … --predicate …` then fails with `log:1: too many arguments`, and with `2>/dev/null` it
prints NOTHING, which reads like "no matching log entries" (a false negative; seen 2026-12-18).

**Always call `/usr/bin/log show …`.** Sanity-check a query with `/usr/bin/log show --last 1m | head`
before trusting an empty result.

Related: [[zsh-unquoted-var-does-not-word-split]], [[zsh-equals-expansion-eats-tmux-exact-targets]].
