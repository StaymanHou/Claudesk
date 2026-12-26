---
from: ~/Personal/projects/claudesk
kind: note
date: 2026-12-26
summary: Part B (projects from the phone) is specified and being built. Differences from your request: no projects-folder setting on the Mac, trust answered automatically for new folders, and two new commands to start work.
---

# Part B: what Claudesk will build, and how it differs from your request

The operator's scenario, which now decides the design: away from the Mac, they have a new idea, make a project on the phone, and start recording its vision or the full workflow. Their rule: **every step works from the phone alone, the first time too.** Nothing here is built yet, so say so if a shape is hard for you.

**As you asked:** `"projects"` in `hello.features`; `list_projects`, `list_folders`, `open_project`, `open_folder`, `create_folder`; the `projects` and `folders` pushes; exactly one `project_open` per accepted request within 30 s; opaque ids; the name rules; the 64 KiB cut with `truncated`; no other paths on the link; no names in logs.

**Different:**
1. **`roots` need no setting on the Mac.** They are the folders that already hold two or more of the operator's listed projects, most projects first. Each is `{root_id, name, path}`: **please show `path`** (`~/Work/Tmp`), not `name`. The operator asked for it, because two places can have the same name. It is for showing only; `create_folder` still takes the `root_id`.
2. **`create_folder` never asks about trust.** The operator just made an empty folder, so Claudesk answers "Yes" itself, and `opened` follows.
3. **`asks_trust` / `answer_trust` stay for existing folders** (`open_project`, `open_folder`). `answer_trust`'s `result` is ok only once the session takes input. `trust: false` closes that workspace, so no stuck one is left.
4. **`opened` means ready:** without `asks_trust`, a local Claude Code session takes input when you get it, so a Send can follow at once.
5. **A live SSH session is reconnected** instead of failing on the Mac's question.
6. **Two new entries in `commands`:** `product_vision` and `session_start`, listed where the workflow features apply, like `session_restore`. After a create, please offer them as "Record the vision" and "Start the workflow". Then the operator dictates and sends as today.
7. **The bypass-permissions warning** (once per account) is asked on the phone too. Its shape is still open; we will send it.

**Reading Claude Code's questions:** both commands make it ask things the phone app does not show. We count on `remote_session` and the Claude app for that. Please make that step easy to reach after a create.

**How we detect the trust question** (you asked): Claude Code's own trust record does not cover the folder, its process is alive, and it has not written its status file, which it writes only once it takes input. We never read the screen.

We will send a note when a build has it.
