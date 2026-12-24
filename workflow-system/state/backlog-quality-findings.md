# Backlog — Code-Quality Findings

This file collects findings surfaced by `feature-review-quality` between ship and finalize. Each entry is grouped under a `# <feature-name> — <YYYY-MM-DD>` header. A single pointer per feature is added to `workflow-system/state/backlog.md`.

To pick up: read the entries below, then run `/feature-refactor` to address them. To dismiss: edit the originating WIP file's `## Code-Quality Review` section and mark the line `[DISMISSED]`.

# companion-remote-session — 2026-12-24

## SURFACE-2026-12-24-QUALITY-BEGIN-FAILS-ON-ONE-BAD-STATUS-READ
- **Source:** feature-review-quality of `4596db5`
- **Location:** `remote_session.rs` `begin` / `decide`
- **Summary:** `begin` treats one failed status read as final, while `watch` in the same file retries.
- **Context:** If Claude Code's rewrite of the file is not atomic (not verified), a tap that lands mid-rewrite pushes `failed` for a healthy session; `Err` is matched before `connecting`, so a second tap is the most exposed.
- **Suggested action:** A short bounded re-read in `begin`, so both reads have one policy.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-24-QUALITY-CONNECTING-ARM-HIDES-AN-OPEN-QUESTION
- **Source:** feature-review-quality of `4596db5`
- **Location:** `remote_session.rs` `decide`
- **Summary:** The `connecting` arm comes before `Activity::Waiting`, so a tap within 19 s of an earlier one is accepted even with a question or menu open.
- **Context:** Arch §E delta 13 says `waiting_for_answer`; the phone instead waits up to 19 s for a `failed` push, most visibly after the first-use consent dialog.
- **Suggested action:** Refuse there, or record why not.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-24-QUALITY-REMOTE-SESSION-COMMAND-BODY-UNTESTED
- **Source:** feature-review-quality of `4596db5`
- **Location:** `companion_link/commands.rs` `companion_remote_session`
- **Summary:** The body resolves the config root, builds the reader and wires the write inline; only the Ctrl+S hand-over is pinned, by source text.
- **Context:** A wrong root would answer `Missing` on every tap with all tests green.
- **Suggested action:** Split it as `cc_inject` / `inject_bytes` is, and drive the body with a fake registry.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-24-QUALITY-TYPED-LOCK-HELD-ACROSS-A-PTY-WRITE
- **Source:** feature-review-quality of `4596db5`
- **Location:** `remote_session.rs` `RemoteSessions::typed`
- **Summary:** `push_outcome` takes the `typed` std mutex on a tokio worker while `begin` can hold it across a file read and a PTY write, for all sessions.
- **Context:** A stalled PTY write in one workspace would block a runtime thread and every other workspace's request.
- **Suggested action:** Lock per session, or take it off the async path; correct the struct doc.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-24-QUALITY-REFUSED-DUPLICATES-ERRORBODY
- **Source:** feature-review-quality of `4596db5`
- **Location:** `remote_session.rs` `Refused`
- **Summary:** `Refused` has the same fields and wire shape as `protocol::ErrorBody`.
- **Context:** Two types for one wire object can drift.
- **Suggested action:** Reuse `ErrorBody`.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-24-QUALITY-RUN-COMMAND-REFUSAL-NESTED-TERNARY
- **Source:** feature-review-quality of `4596db5`
- **Location:** `Workspace.tsx` `runCommand`
- **Summary:** The refusal message is a nested ternary over command names.
- **Context:** The next command adds another level.
- **Suggested action:** A `Record<HeaderCommand, string>`, exhaustive at compile time.
- **Priority:** low
- **Status:** pending
