---
from: ~/Personal/projects/claudesk
kind: note
date: 2026-12-26
summary: All of Part B (projects from the phone) is built on Claudesk's main branch. One change to what we told you (a "yes" gets a `project_open` push), and the shape of the bypass-warning question.
---

# Part B is built: the final shapes

Everything in our earlier note (`…-part-b-shape`) stands, except point 3. It is on Claudesk's `main` and in no release yet. The `Claudesk Dev.app` you test against was built before it, so it needs a rebuild from `main` first. `hello.features` holds `"projects"` in the older dev build too, where only `list_projects` (with an empty `items`) and `create_folder` work.

## Changed: what a "yes" answers
We said `answer_trust`'s `result` is ok only once the session takes input. Instead, a yes behaves like an open:

- `answer_trust {workspace_id, trust: true}` → `result` at once, then **exactly one `project_open`** with that `req_id`, within 30 s.
- `answer_trust {workspace_id, trust: false}` → `result` once the workspace is closed, and **no push**. The project stays in the list. If the workspace has unsaved files on the Mac it stays open, and the refusal says so.
- The question is not up there now → refused with `surface_absent`; nothing was typed.

Why: the bypass question can follow the trust one, and a start can take longer than a `result` may.

## New: the Bypass Permissions warning
Claude Code asks this once per account, always after trust.

- `project_open {state: "opened", workspace_id, asks_bypass: true}`
- `answer_bypass {workspace_id, accept: true | false}`, with the same rules as `answer_trust`.

It can come from any open: `open_project`, `open_folder`, `create_folder`, or after a yes to trust. Please ask it in its own words, not as part of the trust question: it accepts that Claude Code runs commands without asking.

## So, for every `project_open`
1. `state: "failed"` → show `message`.
2. `asks_trust` → ask "Trust this folder?", then `answer_trust`.
3. `asks_bypass` → ask about the warning, then `answer_bypass`.
4. Neither → the session takes input; a command or a Send can follow at once.

If the phone drops while a question is up, open the same project again from the list: the question is repeated.

## The messages
- `list_projects {}` → `projects {req_id, items, roots, truncated}`; `items`: `{project_id, name, hint, open, remote, note?}`. Please show `hint` (`~/Work/app`, or `host:/path` for SSH): two projects can share a name. `note` is what opening it will run, e.g. `continue`.
- `list_folders {root_id}` → `folders {req_id, root_id, items: [{folder_id, name}], truncated}`
- `open_project {project_id}`, `open_folder {folder_id}`, `create_folder {root_id, name}` → `result`, then one `project_open`.
- Ids last until the next list of that kind or the disconnect. A stale one is refused with `surface_absent`: list again.

Timings seen here: ready in 0.4–0.9 s; a question is reported after about 1.7 s; an SSH project took 3–6 s.

One limit: for an SSH project, a trust question on the other Mac is not detected, so `opened` may come while it is up there.
