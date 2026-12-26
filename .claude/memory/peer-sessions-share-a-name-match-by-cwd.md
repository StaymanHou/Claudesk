---
name: peer-sessions-share-a-name-match-by-cwd
description: ListAgents can show several peer sessions with the SAME name and no project folder; find the right one by cwd in ~/.claude/sessions/<pid>.json before SendMessage
metadata:
  type: reference
---

Session names come from the first prompt, so every session opened with `/session-restore` is called something like "Session restore workflow handoff". `ListAgents` prints name, `[ref]`, busy/idle and age, but **no folder**. On 2026-12-26 two peers shared a name: one was the companion project, the other an unrelated project.

To tell them apart, read the live `~/.claude/sessions/<pid>.json` files (also `sessions/` in each profile's config dir): `cwd`, `status` and `startedAt`. Match `status` and the age against the `ListAgents` row, then send to `name [ref]`. A process `kill -0 <pid>` drops stale files. The files carry no `[ref]`, so the match is by status + age: if two rows still look alike, ask the operator.

**Why:** a message about one project sent to another project's session leaks context and gets a wrong answer.
**How to apply:** do this before any cross-session message whenever the listing shows two equal names.
