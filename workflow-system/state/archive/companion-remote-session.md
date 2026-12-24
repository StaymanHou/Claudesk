---
drive_mode: autopilot
---

# Feature: open a workspace's session in the Claude app (`remote_session`)

**Workflow:** feature
**State:** Completed 2026-12-24 (`4596db5`)
**Created:** 2026-12-24
**Entry:** spec (complex feature)
**Source:** `SURFACE-2026-12-24-COMPANION-REMOTE-SESSION-COMMAND`; the full request is `workflow-system/inbox/archive/2026-12-24-claudesk-companion-remote-session-command.md`

## Problem Statement

To follow a session from the phone, the operator has to be at the Mac to type `/rc` in it. The paired phone should do that with one tap: Claudesk turns on Claude Code Remote Control in that workspace's live session and sends the session's ID, and the phone opens it in the Claude app. This replaces the CC-pane stream the companion project had planned to ask for.

## User Stories

- As the operator away from the Mac, I want to tap a key on a workspace and land in that session in the Claude app, so that I can read and steer it from the phone.
- As the operator, I want the tap never to answer an open question or lose text I had half typed, so that it is always safe to use.

## Acceptance Criteria

Wire (protocol v1, no version change):

1. `workspaces[].commands` lists `"remote_session"` exactly for a local Claude Code workspace with a running session. Absent for `agy`, SSH workspaces, and a workspace with no session.
2. `run_command {workspace_id, command: "remote_session"}` gets its `result` at once (never held until Remote Control connects), so keys queued behind it are not delayed.
3. Each accepted request is followed, after its `result`, by exactly one push: `remote_session {req_id, workspace_id, state: "on", session_id: "session_…"}` or `remote_session {req_id, workspace_id, state: "failed", message}`, within 20 s. `req_id` is that request's own (asked by the companion 2026-12-24).
4. New error code `waiting_for_answer`.

Behaviour:

5. Remote Control off → `/rc` is typed once, then `on` with an ID that opens that session in the Claude app.
6. Already on → `on` with the same ID and nothing typed, even with a question open.
7. Off, with a question, permission prompt or menu open → `waiting_for_answer`, nothing typed, and the question is still open.
8. A verify-human pause (blue dot, session idle) is not refused.
9. An unsent draft, including a multi-line one, is back in the input afterwards and is never submitted.
10. While a stash may be held in that terminal, the request is refused (`surface_absent`, "You may have a draft set aside with Ctrl+S in that terminal. Send a prompt there, then try again.") and nothing is typed. "May be held" = the operator typed Ctrl+S there and no prompt has been submitted since (the status file's `promptedAt`). [Updated in Phase 2: the agreed rule cleared on Enter; an Enter on an empty input leaves the stash held, so `promptedAt` replaced it.]
11. A second request while the first is still connecting types nothing more; each request gets its own push.
12. After `/clear`, and after a disconnect followed by a new tap, the right ID is sent.
13. A missing or changed `sessions/<pid>.json` (no file, unknown `status`, unexpected ID form) → `failed` in plain words, nothing typed. Never silence.
14. The ID, and any URL holding it, never reaches a log line.
15. Only this request turns Remote Control on. No window activation, no promotion of the workspace.

## Out of Scope

- Turning Remote Control off, or on for every session.
- SSH workspaces (the status file is on the host; add later if wanted).
- A button for this in Claudesk's own window.
- Draft handling for the existing `clear` / `restore` buttons, which submit a draft along with their command today (Discoveries).

## Technical Constraints

**Probed live 2026-12-24 on Claude Code 2.1.358** (three scratch sessions, macOS). Everything below is undocumented by Claude Code.

*State and ID both come from `<config root>/sessions/<claude pid>.json`:*

| Situation | `status` / `waitingFor` |
|---|---|
| idle, with or without a draft | `idle` |
| working | `busy` |
| a question (`AskUserQuestion`) | `waiting` / `input needed` |
| a permission prompt | `waiting` / `permission prompt` |
| `/model`, `/config`, rewind, the `/rc` menu | `waiting` / `dialog open` |
| the folder-trust dialog | no file yet |
| idle with a background shell running | `shell` |

- `bridgeSessionId` is absent before the first `/rc`, `session_…` while on, and `null` after a disconnect. It keeps its value across `/clear` (the file's `sessionId` changes to the new one). A re-connect gives a new ID.
- In all three sessions it equalled the transcript's last `cse_…` with the prefix swapped. So the transcript is **not** read: the pid file is one small current file, while the transcript's line can sit far from the end of a long one. Send the ID as read: the companion confirmed on the phone that both forms open the session.

*Typing it:*

- One write of `Ctrl+S` `/rc` `Enter` works: Ctrl+S stashes the draft, and Claude Code puts it back after the command. Checked with one-line and multi-line drafts and with an empty input.
- ⚠️ Ctrl+S on an **empty** input with a stash held brings the stash back, and `second draft/rc` was sent to Claude as a prompt. With a draft typed over a held stash, the older stash is lost. Hence criterion 10.
- A draft in `!` shell mode stays stashed; the operator presses Ctrl+S to get it back.
- Accepted limits of the Ctrl+S mark (operator, 2026-12-24, over an on-screen check of the input line, which would need an exception to "never from PTY output"): a stash restored by a second Ctrl+S or a slash command refuses needlessly until the next prompt; a remapped stash key is not seen; a shell-mode draft stashed by Claudesk itself is not marked, so a later tap that types again could send it.
- `/rc` while on opens a menu that holds the terminal, so 6 and 11 must check before typing.
- Mid-turn `/rc` connected while the command was still running.

*Claudesk side:*

- The config root is the session's live profile, as `transcript_tail` resolves it (`live_config_target`). The registry has the child handle but exposes no pid yet.
- Check and write in the backend, close together: a question can still open in between (accepted, very small window).
- Bytes go through `cc_inject`'s `inject_bytes`, purpose `core` (stock command, no workflow gate). Agent and remote checks go through `agentCaps` and `workspaceSurfaces`.
- The 20 s wait runs on a worker, never in a sync command or under the registry lock.
- `commands` is still reported by each `Workspace` through `companionCommands`; the push is a new outgoing message type.

## Open Questions

None. (The companion answered 2026-12-24: both ID forms open the session.)

## Elicitation

**Asked:** how to handle a stash that is already held → track Ctrl+S and refuse (operator, 2026-12-24). Spec approved the same day.

**Assumed** (each cheap to change):

- A draft is stashed and restored, rather than refusing whenever one might exist.
- A possibly held stash is refused with the existing code `surface_absent` and its own message, not another new code.
- SSH workspaces are left out.
- An unreadable or missing status file is accepted and then pushed as `failed`, as the companion asked.
- An unknown `status` value counts as unsafe to type into. `shell` counts as safe (P1.1).

## Design (plan, 2026-12-24)

1. **Reader:** new Rust module `cc_status_file` reads `<config root>/sessions/<pid>.json` into `Off | On(id) ` + `safe_to_type: bool`, or an error in plain words. One place knows the file's shape. The pid comes from a new `CcSession::pid()`; the config root from `live_config_target`.
2. **Route:** phone → `run_command` → webview (it alone maps `ws-N` to the live session) → new async command `companion_remote_session(workspace_id, session_id)`, on a blocking worker. It checks caps / remote, reads the file, refuses or types, and leaves the outcome (`already on` / `watch` / `failed`) with the `LinkController`.
3. **Result before push:** `LinkHooks::route` starts the push task only after the webview's ok came back, in the same poll that completes the request. The session loop is `biased` with the in-flight reply ahead of the outbound queue, so the `result` is written first. A test pins the order.
4. **Double tap:** a per-session "typed at" time; within 20 s a second request watches and does not type. Each request has its own 20 s watch and push.
5. **Stash mark:** `SessionRegistry::operator_input` (only `cc_input` calls it) records when the operator typed Ctrl+S; `remote_session` compares it with `promptedAt`. Nothing is read or parsed on a keystroke. (Revised in Phase 2 from a bool cleared on Enter.)

## Work Tree

- [x] Phase 1: one tap turns Remote Control on and sends the ID
  **Observable outcomes** (dev app + `scratch-a`, driven by `tooling/companion-client/client.py`; state-changing: starts scratch CC sessions and turns Remote Control on in them, then disconnects):
  - CLI: `client.py watch` shows `remote_session` in `commands` for the local CC workspace, and not for an `agy` or SSH one
  - CLI: `client.py run_command <ws> remote_session` with Remote Control off → `result ok` in under 2 s, then one `remote_session` push, `state: "on"`, `session_id` equal to the pid file's ID, `req_id` the request's own
  - CLI: sent again → `on` with the same ID; the terminal shows no new `/remote-control` line
  - CLI: sent twice within 1 s while off → two `ok`, two pushes with one ID, one `/remote-control` line, no menu open
  - CLI: with an `AskUserQuestion` open and off → error code `waiting_for_answer`; the question is still open. Same for a permission prompt
  - CLI: with a question open and on → `on`
  - CLI: with a multi-line draft → `on`, and the draft is back in the input
  - CLI: after `/clear` → same ID; after a disconnect → a new ID
  - CLI: with the status file made unreadable by a test fixture (`cargo test`) → `failed`, nothing written to the session
  - CLI: the captured link log holds no `cse_` or `session_` text (`cargo test` secrets guard)
  **Alignment questions:**
  - Draft kept and restored, in action: tap with something half typed. Is that still what you want?
  - [x] P1.1 Probe `status: "shell"`: what it means and whether typing is safe in it. **Idle with a background shell running; `/rc` typed there connected, so it is safe.**
  - [x] P1.2 `cc_status_file` reader + `CcSession::pid()`, with fixtures taken from the probe table
  - [x] P1.3 Protocol: `RunCommandName::RemoteSession`, `ErrorCode::WaitingForAnswer`, the `remote_session` push
  - [x] P1.4 `companion_remote_session` command: check, type once, double-tap window; `ASYNC_COMMANDS` entry
  - [x] P1.5 Controller: outcome slot, the 20 s watch, result-before-push
  - [x] P1.6 Webview: `companionCommands`, `runCommand`, `linkBridge` types; `client.py`
  - [x] verify-auto — evidence (2026-12-24, the whole gate in two lanes, 88 s):
    - lint, format:check, tsc, check:link, cargo fmt, clippy `-D warnings`, cargo doc → all exit 0
    - vitest → 4,632 passed; cargo test → 1,917 passed, 0 failed
    - first run was red twice: my missing effect dependency (fixed), and `backlogHeadings.test.ts`, which failed on a findings file the paydown sweep had rightly emptied (test corrected)
  - [x] verify-self — driven by the orchestrator, not the runner subagent (the Tauri bridge does not reach subagents). Dev app, `scratch-a` under the `original-dev` profile, stand-in phone:
    - [x] listed — evidence: `watch` → `commands: ["clear","remote_session"]`. `agy` is covered by a mounted-workspace test, SSH by the surfaces test; neither was opened live
    - [x] off → on — evidence: `result ok` in 0.01 s, push `on` at 0.8 s, ID equal to the status file's, `req_id` echoed
    - [x] again → same ID, no new `/rc` line
    - [x] double tap — evidence: 2 ok, 2 pushes with their own `req_id` and one ID, 1 `/rc` line. **FAILED first (F9b):** connect → disconnect → tap within 19 s never typed; fixed, red-then-green test `a_disconnect_after_the_push_lets_the_next_tap_type_again`, Rust gate re-run (1,918 passed)
    - [x] question open and off → `waiting_for_answer`, question still open. A permission prompt was checked at the status-file level only (it reads `waiting` too)
    - [x] question open and on → `on`, question still open
    - [x] two-line draft → `on`; the input then submitted exactly those two lines
    - [x] `/clear` → same ID; disconnect → a new ID
    - [x] unreadable status → `failed`, nothing typed (`cargo test`)
    - [x] no ID in the log — evidence: 0 matches in the dev log across the live run, and the `cargo test` guard
    - [x] align: draft kept and restored — evidence: the two-line draft above
    - Seen once: an account that never used Remote Control gets a consent dialog on its first `/rc`. By design the push should then be `failed`, "showing a question or a menu there", after 19 s (not captured live)
  - [x] verify-human — operator, 2026-12-24: "all good, and go with your recommendation"
    - [x] P1.verify-human.1 happy path from the real phone, with a draft half typed
    - [x] P1.verify-human.2 (decision) first-ever `/rc` on an account: wait 19 s or answer after about 3 s → **A: keep the 19 s wait**
  - [x] verify-codify — added: the command refuses `agy` / SSH / unknown sessions; the phone's list for an SSH workspace and for one with no session (both mutation-checked). Consuming surface (`run_command`) end to end: `remote_session_answers_first_then_pushes_once_and_logs_no_id`
    - Test scope: full — suite not long (the two-lane gate, 59 s): 4,634 frontend + 1,919 Rust passed

- [x] Phase 2: refuse while a stashed draft may be held
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes — the operator chose this rule on 2026-12-24
  - Requirements unchanged: yes
  - Solution still feasible: yes — P2.1 confirmed that a stash survives an Enter that answers a question
  - No superior alternative discovered: yes
  **Verdict:** proceed
  **Observable outcomes** (same setup):
  - CLI: type a draft, Ctrl+S, then `run_command remote_session` → `surface_absent` with the criterion 10 message; nothing typed
  - CLI: then send a prompt → the next request is accepted
  - CLI: Ctrl+S, then Enter on an empty input → still refused
  - CLI: Ctrl+S, then answer an open question with Enter → still refused
  - CLI: Remote Control already on with a stash held → `on` (nothing needs typing)
  **Alignment questions:**
  - none
  - [x] P2.1 Probe: does a stash survive answering a question with Enter? **Yes, it does** (probed 2026-12-24 with P1.1).
  - [x] P2.2 The Ctrl+S time in `operator_input`, compared with `promptedAt`; the refusal
  - [x] P2.3 Docs: `arch/companion-link.md` §E / §F and the companion standing rules
  - [x] verify-auto — evidence: the two-lane gate, 49 s, all 9 steps exit 0; 4,634 frontend + 1,923 Rust passed
  - [x] verify-self — by the orchestrator (the Tauri bridge does not reach subagents); dev app, `scratch-a`, operator keys typed through the real xterm, taps from the stand-in phone:
    - [x] no Ctrl+S → `on`
    - [x] Ctrl+S, Enter on an empty input → `surface_absent`, 0 new prompts in the transcript
    - [x] Ctrl+S mid-turn, question answered with Enter → `surface_absent`
    - [x] then a real prompt → `on`, nothing extra sent
    - [x] stash held and already on → `on`; the same stash after a disconnect → `surface_absent`
    - [x] question open → `waiting_for_answer` (it wins over the stash message)
    - [x] no ID in the dev log (0 matches)
  - [x] verify-human — zero admissible leaves (F11)
  - [x] verify-codify — added: the command hands over the Ctrl+S time (mutation-checked); the rest was written with P2.2
    - Test scope: full — last phase (the two-lane gate, 43 s): 4,634 frontend + 1,924 Rust passed

After ship: tell the companion's inbox which build has it.

## Current Node
- **Path:** Feature > finalize
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Discoveries

- [SURFACED-2026-12-24] header `clear` / `restore` buttons and the phone's `clear` / `session_restore`: typed after an unsent draft, the command is expected to be submitted as part of it (seen here as `second draft/rc`; not tested for `/clear`). The Ctrl+S approach may fix them too.

## Code-Quality Review

Reviewed `4596db5` (2026-12-24): 0 CRITICAL, 1 MAJOR, 6 MINOR. Assessment: well built on a fragile (undocumented) foundation that it handles openly; nothing calls for a refactor before finalize.

**Strengths:** the undocumented file is confined to one module and an unknown shape never reads as "off"; `decide()` is pure and one lock covers check and write; the result-before-push order is explained and tested; the existing funnels are reused.

- **MAJOR** — `begin` treats one failed status read as final, `watch` retries → backlogged
- **MINOR** — the `connecting` arm hides an open question; the command body is mostly untested; the `typed` lock spans a PTY write; `Refused` duplicates `ErrorBody`; the refusal ternary in `Workspace.tsx` → backlogged
- **MINOR** — `CLAUDE.md` does not name the status file as an exception to "state comes from the hook channel" → fixed at finalize

## Retrospect
- **What changed in our understanding:** Claude Code's own `sessions/<pid>.json` answers all three open points (question open, Remote Control ID, last prompt time), so neither the transcript nor the hook channel is needed. Ctrl+S is a toggle on an empty input, which made the draft fix itself a hazard.
- **Assumptions that held:** `/rc` works mid-turn; a verify-human pause can be told from a question; the draft can be kept.
- **Assumptions that were wrong:** that Enter means "a prompt was sent" (it may hit an empty input or answer a question); that a 19 s "connecting" mark could be left to expire (connect, disconnect, tap typed nothing; found live); that the ID's prefix had to be changed.
- **Approach delta:** the stash rule compares the Ctrl+S time with `promptedAt` instead of a flag cleared on Enter; the push gained `req_id` at the companion's request.

**Closure:** requester = operator and the companion project. The wire shape and `req_id` were confirmed to it; the build message waits on a release.
