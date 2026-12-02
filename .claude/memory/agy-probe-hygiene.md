---
name: agy-probe-hygiene
description: Probing Google's Antigravity CLI (agy) on the operator's Mac — the global hooks file, `agy -c` opening a real conversation, and how to drive its TUI
metadata:
  type: feedback
---

Probing `agy` (M19) touches the operator's real `agy` account and config. Three traps, all hit in the M19 WP1 probe (2026-12-01):

1. **`~/.gemini/config/hooks.json` is GLOBAL, read at `agy` SESSION START only.** Every `agy` session started after you write it (other terminals, the Antigravity App/IDE) runs your hook. A `PreToolUse` hook that prints `{}`, exits ≠ 0 or times out **denies** that session's tool call. Gate the hook's **output**, not just its logging, on your own scratch `cwd`; for any other `cwd`, print `{"decision":"allow"}` (and `{"decision":""}` for `Stop`). Restore = put the file back exactly as it was. It was absent, so delete it; `test ! -e` afterwards.
2. **Never run `agy -c` in a dir with no exact `~/.gemini/antigravity-cli/cache/last_conversations.json` key.** It resumes a **real, unrelated operator conversation** from an ancestor dir (`$HOME`) and writes a key binding your dir to it. If it happens: `/exit` at once, send NO prompt, then remove only your probe keys (targeted delete, not a file restore: other sessions write that file too).
3. **Driving the TUI:** a Python `pty.fork` driver with `pyte` (scratchpad venv) renders the screen, and commands are appended to a file the driver polls. Write those lines with `printf '%s\n' '…'`, **never zsh `echo`**: zsh's echo expands `\n`, which split a JSON line, crashed the driver and orphaned `agy`. The first run in a folder shows a trust dialog (default "Yes", answer `\r`). `/exit` + `\r` exits 0. `agy` accepts bracketed paste.

**Why:** the probe's first hook version denied tool calls machine-wide for a few minutes (harmless only because the operator's one live session predated the file), and P3 opened an operator conversation. Both were avoidable.

**How to apply:** before any `agy` probe (M19 WP6.0 re-probes in a sandboxed `$HOME`), check for running `agy` processes (`ps`, and leave any you did not start), back up whatever `~/.gemini` file you will touch, and use scratch dirs under `../claudesk-scratch/`. Design facts (the hook contract, fail-closed R-9, `--conversation=<id>`) live in `workflow-system/product/arch/agent-clis.md`. Related: [[remote-verify-hygiene]], [[never-touch-the-prod-app-or-its-listener]], [[cc-trust-dialog-defaults-to-exit]].
