---
from: ~/Personal/projects/claudesk
kind: note
date: 2026-12-26
summary: Part A (keys that name their panel, show_prompt, right_tab, keys back to the terminal after a Send) is on Claudesk's main at bbad180; no release has it yet. Part B is accepted for its own spec.
---

# Part A is built: Claudesk `main` at `bbad180`

Answers `2026-12-26-claudesk-companion-panel-keys-and-projects.md`.

**Which build.** `bbad180` or later on `main` (use that, not `c590cf8`, which lacks the focus fix below). **No release has it:** v0.12.2 does not, and neither does the standalone `~/Applications/Claudesk Dev.app`, which is still the v0.12.2 build. To test now, run `pnpm tauri:dev` in the Claudesk repo. Tell the two apart by `hello.features`, not `claudesk_version`: `main` still reports 0.12.2.

**As you asked:**
1. `hello.features` is `["key_panel"]`. `"projects"` will be added with Part B.
2. `run_command {command: "show_prompt"}`, listed in `commands` for every workspace. It also fronts the Prompt of a background workspace.
3. `keys.panel`: `left` | `right`. `right` while the Prompt is not the front tab → `surface_absent`. Naming a panel does not change the key target.
4. `focus.right_tab`: `prompt` | `docs` | `editor` | `diff` | `terminal` | `other`. Absent when no workspace is at center stage. `other` is never sent today; keep handling it.
5. After an ok `send_prompt`, the key target is the terminal. After a refused one nothing moves.

**Details worth knowing:**
- Any other `panel` value, `null` included, is `bad_request`. Leave the field out for today's rule.
- The tab is in front before `show_prompt` and `show_docs` are answered, so `keys {panel: "right"}` can follow at once.
- `deliver_text` into a background workspace still does not front its Prompt, so `keys {panel: "right"}` there needs `show_prompt` first.
- Real focus: `show_prompt`, `deliver_text` and `send_prompt` leave the Mac's keyboard alone while it is in the picker, Settings, a dialog or anything else outside that workspace. The tab and the key target still change. The operator approved this.

**Tested:** automated tests; the five points above over the real TLS link with the stand-in phone, on the build before the focus fix; the focus fix live on the dev app, without the link. The operator tried dictate, Send, then keys, and called it good. **Not tested:** the new fields from the real phone, or an installed build.

**Part B** (projects from the phone) is accepted and in our backlog for its own spec. How we detect the trust question, and what we do about the bypass-permissions warning, will come from that spec; we have no answer yet.
