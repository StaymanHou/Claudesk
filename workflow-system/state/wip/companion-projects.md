---
drive_mode: autopilot
---

# Feature: Projects from the phone (`projects`)

**Workflow:** feature
**State:** build (Phase 2)
**Created:** 2026-12-26
**Entry:** spec (complex feature)

## Problem Statement
Away from the Mac, the operator can drive open workspaces from the paired phone but cannot start a project. `new_workspace` opens a picker they cannot see, and Open Folder is a macOS dialog the link cannot work. The phone needs its own list of projects, and a way to open one, add an existing folder, or make a new folder, with an honest answer each time. Source: Part B of `workflow-system/inbox/archive/2026-12-26-claudesk-companion-panel-keys-and-projects.md`. Backlog: `SURFACE-2026-12-26-COMPANION-PROJECTS-FROM-THE-PHONE`.

**The scenario that decides the design (operator, 2026-12-26):** *"I'm away with Claudesk open on my desktop, I use my phone to connect … I came up with a new idea, I want to start a new workspace and start recording the vision of the new idea, or even start the full workflow."*

So the feature ends when Claude Code is working on the idea, not when a workspace is open:
1. New project on the phone: pick a projects folder, type or say a name.
2. The workspace opens on the Mac and **is ready for input**; the phone lands on it.
3. Tap **Record the vision** (`/product-vision`) or **Start the workflow** (`/session-start`).
4. Dictate the idea and Send (exists).
5. Read and answer Claude Code's questions through Remote Control in the Claude app (exists: `remote_session`).

⚠️ **THE RULE (operator, 2026-12-26): "When I'm away, how can I do anything on the Mac?"** Every step works from the phone alone, the first time too: no setup at the Mac beforehand, and no failure whose remedy is "do it on the Mac" when the phone could do it. An earlier draft broke this twice (a projects-folder setting, and trust settled at the Mac).

## User Stories
- As the operator away from my Mac with a new idea, I want to make a project and have Claude Code recording its vision within a minute, so that the idea is captured while it is fresh.
- As the operator away from my Mac, I want to open one of my projects from the phone, so that work starts without walking back.
- As the operator, I want to start in a folder Claudesk doesn't know yet, or a brand-new one, next to the projects I already have, with nothing set up first.
- As the operator, I want the phone to say plainly when something did not open, because I cannot see the Mac.

## Acceptance Criteria
**Protocol** (v1, additions only; `hello.features` gains `"projects"`)
- **AC-1** `list_projects {}` → `result`, then one `projects {req_id, items, roots, truncated}` push. `items`: `{project_id, name, hint, open, remote, note?}` in the picker's order (`orderPickerRows`), missing folders left out as the picker does. The Mac's picker neither has to be open nor opens.
- **AC-2** `list_folders {root_id}` → `result`, then one `folders {req_id, root_id, items: [{folder_id, name}], truncated}` push: direct subfolders not already in the project list; no hidden ones, no symlinks, no nesting.
- **AC-3** `open_project`, `open_folder`, `create_folder` → `result`, then **exactly one** `project_open` push per accepted request within 30 s, echoing its `req_id`: `{state: "opened", workspace_id}` or `{state: "failed", message}`. **`opened` means ready:** a local Claude Code session has started and takes input (its status file exists, `cc_status_file`); an `agy` or SSH workspace, which has no such file here, is `opened` once its session is running. After a `failed` for time, nothing opens later.
- **AC-4** `open_project` does what a click on the picker row does, auto-resume included, through the SAME open path. An already open project comes to center stage. Where the Mac would ask Reconnect / End for a live SSH session, the phone's open reconnects: that loses nothing. What cannot work at all (missing profile, unreachable host) is `failed` with the reason.
- **AC-5** `open_folder` / `create_folder` add the project with default settings (`add_project`, no `initial`) and open it with no auto-resume, as Open Folder does.
- **AC-6** `create_folder` names: 1–100 characters after trimming; no `/`, `:` or control characters; no leading dot. An existing name is refused, saying so. The folder is made directly inside the root (root resolved through symlinks, one non-recursive create), never anywhere else. If the open then fails, the folder stays and the message says so.
- **AC-7** Ids are opaque, handed out by Claudesk, and good until the next list of that kind or the end of the connection. An unknown or stale id is refused. **The phone never names a path;** `roots[].path` is sent only to be shown, from `~/` (operator, 2026-12-26).
- **AC-8** Every line stays under 64 KiB: lists are cut and `truncated` set.

**On the Mac**
- **AC-9** `roots` need no setup: they are the folders that already hold two or more of the listed local projects, most projects first. They are known to be readable, because Claudesk already runs projects there.
- **AC-10** With no such folder, `roots` falls back to the parent of the most recently opened local project; with no local project at all it is empty and the phone says there is nowhere to create one yet.
- **AC-11** Logs carry counts and outcomes only: no project, folder or root names.
- **AC-12** With the link off nothing changes. The Mac gets no new setting.

**Starting work**
- **AC-13** `commands` gains `product_vision` and `session_start`, listed exactly where the workflow features apply to that workspace (the same funnel as `session_restore`), run through the same path as the header's skill buttons. The Mac gets no new button.
- **AC-14** After a phone creates a project, `product_vision` then a dictated Send reaches a running `/product-vision`, with no step on the Mac.

**Startup questions are answered from the phone**
- **AC-15** A folder the phone just CREATED is trusted by that act: it is empty and the operator named it. Claudesk answers Claude Code's "trust this folder?" with Yes itself, and `opened` comes once the session takes input. No extra tap.
- **AC-16** An EXISTING folder that is not trusted yet: `project_open` is `{state: "opened", workspace_id, asks_trust: true}`, the phone asks "Trust this folder?", and `answer_trust {workspace_id, trust: true}` answers it. Its `result` is ok only once the session is seen to take input. `trust: false` closes that workspace, so nothing is left stuck.
- **AC-17** The question counts as showing only when all hold: Claude Code's own trust record does not cover the folder, its process is alive, and it has written no status file. Otherwise `answer_trust` is `surface_absent` and nothing is typed. Never decided from terminal output.
- **AC-18** The Bypass Permissions warning (once per account) is handled the same way when it is due: the phone asks, and the answer is typed there.
- **AC-19** If an answer closes the session instead (the question's default is "No, exit"), the workspace is opened once more; a second failure is `failed` with the reason.

## Out of Scope
- Agent, model, profile or drive mode on the phone; browsing the disk; nested folders; rename, delete, git clone or `git init`; a filter; driving the Mac's picker rows remotely.
- A projects-folder setting on the Mac. It can come later if the derived folders turn out wrong.
- Dictated text sent as the ARGUMENT of a workflow command. The command first, then the idea, needs nothing new.
- Showing Claude Code's output in the phone app: Remote Control does that.
- Adding SSH projects from the phone. Listed ones can be opened.

## Technical Constraints
- **One open path.** The row click's logic lives in `ProjectPicker.handleOpenRecent` and needs a mounted picker. It has to move to something both the picker and the link call; a second copy would drift (its own comment says why).
- The open can outlast the link's 5 s bridge wait, so it follows `remote_session`: `result` first, one push later.
- Trust facts, probed earlier (`src-tauri/src/folder_trust/mod.rs`): the record is `projects[path].hasTrustDialogAccepted`; **trusting a folder covers everything under it**; the dialog's default is "No, exit".
- ⚠️ Standing rules: state never comes from PTY output; a paired phone is the operator's keyboard (no per-command confirm); a phone command never takes the Mac's keyboard from a picker or dialog; `companion_link` Rust never blocks a main-thread path.

## Asked
- **Q1** Who answers "Do you trust this folder?" → the phone. Operator: "When I'm away, how can I do anything on the Mac?"

## Assumed
- [PRIOR: guard-the-trust-boundary-not-each-action] A paired phone may create folders, open projects and accept trust with no confirm on the Mac. Flag if wrong.
- Creating is limited to the derived folders; the phone cannot browse the disk.
- Opening from the phone brings the workspace to center stage but does not bring Claudesk in front of another app.
- A new project keeps the default settings, so it has no drive mode; `/session-start` asks for one, and it is answered through Remote Control.
- `note` is the picker row's announced action in its own words.
- Symlinked subfolders are not listed. A folder that cannot be read is refused with the reason.
- `create_folder` makes an empty folder only.

## Open Questions
- [x] Which keys answer the trust question safely, and how soon? **↓ and Enter in ONE write, repeated about every 0.5 s until the status file appears** (probe 2026-12-26, CC 2.1.358, throwaway folders, dev profile):
  - Once the question takes input: `↓⏎` in one write → trusted, `idle` within ~0.15 s. ↓ then ⏎ as two writes also works, but a lost ↓ would leave ⏎ on "No, exit"; one write cannot split.
  - Sent before the question takes input, the write is dropped whole (0–1 s after start, 6 variants): the question then shows untouched, and nothing exits.
  - ⏎ alone, or ↓↓⏎, picks "No, exit" and closes the session. `1`, `2` and `y` do nothing.
  - The loop: 8 of 8 runs ready in 0.5–2.3 s with 1–5 writes; none exited.
  - ⚠️ The bypass warning has the same shape and default, so a write too many would ACCEPT it. Check whether it is due (`bypass_prompt`) before the loop, and never run the loop past the trust record turning true. The warning itself was not probed: it was already accepted in both profiles.
- [x] Can Claudesk tell a ready session from one stuck on the trust question? **Yes** (probe 2026-12-26, CC 2.1.358, one run each in a throwaway folder, since removed). New folder under a trusted parent: no question, status file `idle` 0.25 s after start. New folder with no trusted parent: the question on screen, and no status file in 8 s.

## Plan: design decisions
- **Order of phases = value.** Phase 1 is the operator's scenario whole (new idea → project → vision recording). Listed projects and existing folders follow.
- **Who does what.** The webview owns what only it knows (picker order, `note`, what is open, opening) and holds the id → path tables. Rust owns the disk (roots, subfolders, create), the trust and status reads, the answer loop, and the wire.
- **Pushes.** The controller forwards an accepted request with its own `push` token and, once the `result` is written, waits for the webview's `companion_push {token, body}`; it adds `type` and the phone's `req_id`. That one place guarantees the order (result, then push), exactly one push, and the 30 s limit. The webview stops at 28 s and opens nothing after it.
- **Startup** (`companion_link/startup.rs`): one worker answers "is this session ready?" from the trust record, the bypass record, the live process and the status file, and runs the `↓⏎` loop when told to. ⚠️ It refuses to type while the bypass warning is due unless the phone answered that one, stops at the first of: trust recorded, status file, process gone, deadline.
- **Trust by creation** is limited to a folder THIS request created. Never a folder that already existed.
- **One open path** (Phase 2): `handleOpenRecent`'s decisions move to a module with no picker state; the picker and the link both call it.
- `product_vision` is phone-only, like `remote_session`; `session_start` runs the row's existing button. Both need the session ready, so they are typed only into a session that takes input.

## Work Tree

- [x] Phase 1: a new idea from the phone (roots, create, ready, start commands)  
  **Observable outcomes:**
  - CLI: `cargo test companion_link` exits 0, covering names (each AC-6 rule), create under a symlinked root, an existing name, roots from two or more listed projects and the fallback, push order, exactly one push, and the 30 s failure
  - Browser + link (state-changing: dev app, stand-in phone, scratch folders and dev `projects.json` rows, removed afterwards): `list_projects` returns `roots` and no path; `create_folder` under an UNTRUSTED scratch root → `result`, then `opened` within 10 s, and `sessions/<pid>.json` reads `idle`
  - Link: straight after `opened`, `run_command product_vision`, `deliver_text`, `send_prompt` → `UserPromptSubmit` twice in the dev `status-channel.log`, and CC's transcript holds `/product-vision` and the dictated text
  - Link: `../x`, `a/b`, `.x`, an empty name, a 101-character name and a duplicate → refused, and the root's listing is unchanged
  - Link: `hello.features` holds `projects`; `product_vision` / `session_start` are listed only where `session_restore` is
  - CLI: `pnpm verify:auto` exits 0
  **Alignment questions:**
  - The main flow over the stand-in phone, recorded step by step: is this the path from an idea to a recorded vision you meant?
  - (decision) The folders offered for a new project, from your real list: are these the right places, in the right order?
  - [x] P1.1 Rust: the messages, limits and `features`; the push token and `companion_push`
  - [x] P1.2 Rust: roots, name rules and the single create, as pure functions plus thin commands
  - [x] P1.3 Rust: `startup.rs` (ready / asks trust / asks bypass / exited) and the answer loop, with an injected reader and writer
  - [x] P1.4 Webview: `list_projects` (roots and items), id tables cleared when the phone disconnects
  - [x] P1.5 Webview: `create_folder` → add, open without auto-resume, wait for ready, push; one retry if the session exits
  - [x] P1.6 `product_vision` and `session_start` in `commands` and `runCommand`
  - [x] P1.7 Tests through the real App and real Workspace, mutation-proved; the stand-in client's commands; arch §E/§F
  - [x] verify-auto (webview lane EXIT 0, 4661 tests; Rust lane EXIT 0)
  - [x] verify-self (orchestrator-driven: the bridge is not in subagents. Dev app HIDDEN, stand-in phone over the real TLS link; `link.json` and the dev project list restored, the test folder removed)
    - [x] list — evidence: `features ['key_panel','projects']`; `roots` = projects, claudesk-scratch; no path in the push
    - [x] create under an untrusted parent — evidence: `result` ok, one `project_open` `opened` 0.86 s later; Chrome stayed in front
    - [x] start — evidence: `product_vision`, `deliver_text`, `send_prompt` sent at once; the transcript holds `/product-vision`, then the dictated idea, then "Got it: an app that turns your voice memos into a weekly plan."
    - [x] refusals — evidence: `../x`, `a/b`, `.x`, empty, 101 characters, an existing name and a stale id each refused in words; nothing made
    - [x] tests — evidence: 23 mutants; 20 killed at once, two got a test (typing pace, forgotten pushes), one is equivalent (an SSH row's parent is never a folder on this Mac)
    - align: the main flow — evidence: the timings and transcript above
    - align: the places offered — evidence: on the real list, six folders led by the ones with 14 and 10 projects
  - [x] verify-human
    - [x] P1.verify-human.1 the path from an idea to a recorded vision (operator: all good)
    - [x] P1.verify-human.2 (decision) all six places, in this order, each shown as its path from `~/` (operator)
  - [x] verify-codify
    Test scope: full — suite not long (runtimes.md: 53 s in two lanes)

- [ ] Phase 2: open a listed project  <!-- status: NOT-STARTED; depends on Phase 1 -->
  **Observable outcomes:**
  - Browser: the picker's own tests pass unchanged after the extraction; a row click and `open_project` on the same row spawn the same argv and inject the same command
  - Link (dev app, scratch rows): items match the picker's rows in order, with `open`, `remote` and `note`; opening one gives `opened` and center stage; an already open one is brought to center stage with no new session
  - Link: a stale id, a missing profile and an unreachable host → `failed` or refused with words, and no new tile
  - CLI: `pnpm verify:auto` exits 0
  **Alignment questions:**
  - A phone open of a live SSH session reconnects without asking: still what you want?
  - [ ] P2.1 Extract the open path from `ProjectPicker` with no behaviour change  <!-- status: NOT-STARTED -->
  - [ ] P2.2 `open_project` on it, incl. reconnect instead of the Mac's question  <!-- status: NOT-STARTED -->
  - [ ] P2.3 Truncation at 64 KiB for both lists  <!-- status: NOT-STARTED -->
  - [ ] P2.4 Tests, mutation-proved  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

- [ ] Phase 3: existing folders and the trust question  <!-- status: NOT-STARTED; depends on Phase 2 -->
  **Observable outcomes:**
  - Link (dev app, untrusted scratch folder): `list_folders` lists it; `open_folder` → `opened` with `asks_trust: true`; `answer_trust {trust: true}` → ok and `idle`; `{trust: false}` closes the workspace
  - Link: `answer_trust` with no question showing → `surface_absent`, and nothing is typed (CC's input unchanged)
  - CLI: with the bypass warning due (fixture records), the loop never types and the request says so
  - CLI: `pnpm verify:auto` exits 0
  **Alignment questions:**
  - (decision) "No" to trust closes that workspace: right?
  - [ ] P3.1 Probe the bypass warning's keys in a throwaway config, then settle its wire shape and tell the companion  <!-- status: NOT-STARTED -->
  - [ ] P3.2 `list_folders`, `open_folder`  <!-- status: NOT-STARTED -->
  - [ ] P3.3 `answer_trust` and the bypass answer  <!-- status: NOT-STARTED -->
  - [ ] P3.4 `asks_trust` for `open_project` on an untrusted row  <!-- status: NOT-STARTED -->
  - [ ] P3.5 Tests, mutation-proved; arch; the note naming the build  <!-- status: NOT-STARTED -->
  - [ ] verify-auto  <!-- status: NOT-STARTED -->
  - [ ] verify-self  <!-- status: NOT-STARTED -->
  - [ ] verify-human  <!-- status: NOT-STARTED -->
  - [ ] verify-codify  <!-- status: NOT-STARTED -->

## Current Node
- **Path:** Feature > Phase 2 > P2.1
- **Active scope:** P2.1
- **Blocked:** none
- **Unvisited:** Phase 3
- **Open discoveries:** none

## Discoveries
- [NOTE-2026-12-26] the live run left a trust record and a transcript for the removed `zz-phone-idea` folder in the default profile; harmless.
- [PROBE-2026-12-26] left ten trust records for removed `zz-trust-*` folders in the dev profile's `.claude.json`; harmless.
- [SURFACED-2026-12-26] feature-spec — design-priors.md exceeds size guard (465 lines); read the headings and the eight priors that could apply.
