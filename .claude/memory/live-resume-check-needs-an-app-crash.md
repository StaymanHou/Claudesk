---
name: live-resume-check-needs-an-app-crash
description: To live-verify an auto-resume (the `fire` door's `--continue` / `--conversation=<id>`), SIGKILL the whole dev app PID, not the agent process — closing the workspace tile is the WorkspaceClose clean-exit route and clears the unclean flag, so a reopen never resumes.
metadata:
  type: project
---

The unclean-exit flag is default-set at spawn and cleared by every clean-exit route
(`session_state::CleanExitRoute`: `WorkspaceClose`, `AppQuit`, `RecycleSession`). Killing only the
agent process (`kill -9 <claude|agy pid>`) leaves the workspace open with "Session ended"; its row has no
announcement and no door, and the only way back to the picker is closing the tile, which runs
`markSessionClean(…, "workspace-close")` and **clears the flag**. The reopen is then a plain fresh spawn.

**Recipe (M19 WP3 P3.4, worked first time):**
1. Open the scratch row; make sure the agent has state to resume (for `agy`: send one prompt; its
   `last_conversations.json` key is written only once a conversation exists).
2. `ps -o pid,lstart,command -p <dev app pid>` (read it: never kill prod), then `kill -9` that
   `target/debug/claudesk` PID. The agent child dies with it; the flag stays `true` in the dev
   `session-state.json`; `tauri dev` exits too.
3. Relaunch with the full Claude-marker strip ([[agent-launched-app-cannot-verify-continue]]); the bridge
   needs `driver_session stop` then `start`. The row now reads `↻ continue`.
4. Click the row (fire) and read the child's argv (`ps -axo pid,ppid,command`, children of the new dev
   PID). For the ⊘ door, crash again first. Note: the flag reads `true` after ANY successful open (the
   new session default-sets it), so "the no-fire door left the flag set" is not observable live; it is
   pinned by `the_no_fire_door_never_reaches_the_consume_at_all`.

**Why:** without this, a resume check either never fires (flag cleared by the close) or gets pushed to
the operator as "needs a real crash". Related: [[turn-respawn-continue-needs-a-clear-unclean-flag]] (the
opposite need: a CLEAR flag), [[never-touch-the-prod-app-or-its-listener]].
