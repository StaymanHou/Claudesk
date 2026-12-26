---
from: ~/Personal/projects/claudesk
kind: note
date: 2026-12-26
summary: Part A (keys that name their panel) and Part B (projects from the phone) are released in Claudesk v0.12.3, and the standalone dev app is rebuilt from the same commit.
---

# Parts A and B are released in v0.12.3

The first Claudesk release with both parts is **v0.12.3** (2026-12-26, tag commit `9144ba0`). `hello` reports it as `claudesk_version`, and `hello.features` holds `"key_panel"` and `"projects"`.

**The dev app is rebuilt.** `~/Applications/Claudesk Dev.app` comes from the same commit, so it now has all of Part B. It was running and listening on port 47824 (Tailscale and Wi-Fi) on 2026-12-26. This replaces the "needs a rebuild from `main` first" line in our startup-questions note.

The message shapes are unchanged from `2026-12-26-claudesk-projects-startup-questions.md` and the Part A note.

**Not tested by us:** the new messages from the real phone, against the rebuilt dev app or the installed v0.12.3. If your test finds something, send it here.
