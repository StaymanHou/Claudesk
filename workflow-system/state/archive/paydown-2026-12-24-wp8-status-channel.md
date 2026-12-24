---
workflow: feature
state: Completed 2026-12-24
created: 2026-12-24
drive_mode: autopilot
---

# Feature: Paydown 2026-12-24 WP8 — Status channel: hook install and listener

**Workflow:** feature
**State:** Completed 2026-12-24
**Created:** 2026-12-24
**Source:** `workflow-system/product/backlog-paydown-wbs.md` §WP8 (ruling R3; defaults D4, D7, D8)

## Problem Statement
Every status dot depends on one path: the hook registered in the user's config, the socket, the listener,
the broadcaster. When registration fails, nobody is told: `hook-install-error` (and its sibling
`hook-socket-error`) has no subscriber, can fire before the webview exists, and an installed app's stderr
goes nowhere. The registration writers also replace a symlinked config file with a regular one. In the
listener, one client that trickles bytes can hold the serial loop forever, and every forwarded connection
that delivers its line without closing costs all sessions 2 s. Eight smaller findings share these files.

**Design decisions**
- **R3:** one `report` funnel for both failures: stderr, a `status-channel.log` line, and a managed list the
  webview reads on mount. The event only says "the list changed", so nothing is lost before mount.
- **D7:** one shared atomic writer follows the link, writes its temp beside the TARGET and keeps the file's
  mode. A target that cannot be written is an error (now visible), never a replaced link.
- **D4:** the loop stays serial. A connection ends at 2 s idle (as now), at 5 s from accept whatever it
  sends, or 250 ms after a delivered line when the peer is `ssh`. The peer is looked up only once a wait
  passes 250 ms, so a normal hook pays nothing.
- **D8:** the two-identity write race is documented, not locked.

## Work Tree

- [x] Phase 1: Registration: failures are seen, links survive
  **Observable outcomes:**
  - CLI (state-changing, sandboxed `$HOME`, dev identity): launch with a malformed `~/.claude/settings.json` → the file is byte-identical and `status-channel.log` has a line naming it
  - Browser (same launch): the app shows a notice naming the file; × removes it; no window errors. The failure happens before the webview mounts, so this also proves the mount read
  - CLI (sandboxed `$HOME`): `settings.json` as a symlink with mode 600 → after launch still a symlink, the target holds Claudesk's hooks and mode 600
  - CLI: tests for both writers: symlink, chained link, dangling link, unwritable target (error, link intact), mode kept; a duplicate non-object under our name is refused
  - CLI: vitest: a failure recorded before mount shows, one that arrives later is added, a dismissed one does not return
  **Alignment questions:**
  - R3 in action: the notice's wording and place, now that you see it, still what you want?
  - [x] P1.1 `report` funnel + managed list + command; both failure kinds go through it
  - [x] P1.2 The app shows the list
  - [x] P1.3 One atomic writer: follow links, keep the mode; race documented
  - [x] P1.4 `NamedRoot::merge` checks every occurrence of our name
  - [x] verify-auto — evidence: two-lane gate 9/9 exit 0; vitest 4628, cargo 1895 (then one boot-test assertion added, 6/6 in its files); 15 mutants in throwaway copies, each killed
  - [x] verify-self — orchestrator-driven, dev app with a sandboxed `$HOME`; boundary = the launch install and the app shell
    - [x] malformed `settings.json` — evidence: file hash unchanged; a `CHANNEL problem=…` line in `status-channel.log`; the notice shows although the failure precedes the webview
    - [x] socket failure (over-long sandbox path) — evidence: a second notice and log line; × on one keeps the other; the gap between them is click-through
    - [x] symlinked `settings.json`, mode 600 — evidence: still a link after launch, the target holds the 10 hook entries and the user's key, mode 600
    - [x] containment — evidence: the real `~/.claude/settings.json` and `~/.gemini/config/hooks.json` have the same hash and mtime
    - [x] align: R3 in action — evidence: screenshot with both notices
  - [x] verify-human — operator: "good" (2026-12-24)
    - [x] P1.verify-human.1 R3 in action: the notice's wording and place
  - [x] verify-codify — tests written with the build (`atomic_write`, both writers, `channel_problems`, `statusChannelNotice`, `appBoot`), mutation-proven
    Test scope: full — suite not long (36 s)

- [x] Phase 2: Listener and broadcaster
  **Relevance check (before Phase 2):** requester still needs it: yes · requirements unchanged: yes · feasible: yes · no better alternative: yes. **Verdict:** proceed
  **Observable outcomes:**
  - CLI: tests on a real socket: a byte-a-moment client is dropped at the total cap and the next client is served; an `ssh`-named peer is dropped at the short limit after its line; a local peer still gets the full idle limit; two lines in one connection both arrive
  - CLI: deleting the EINVAL check fails a test; the hot path makes no `try_clone`
  - CLI (state-changing, dev app): the real hook script piped at the dev socket moves a dot while a held-open client and a trickling client are connected; `status-channel.log` names which limit ended each
  - CLI: a failed emit on the link edge stops the settle loop and is reported, as on the other paths
  **Alignment questions:**
  - none
  - [x] P2.1 Connection limits: idle, forwarded, total
  - [x] P2.2 Timeout arming as one tested function; no per-connection dup
  - [x] P2.3 One `now_ms`; log-doc fixes (writers, `lines`)
  - [x] P2.4 Drain loop's one registry lookup; `apply_link_edge` returns the emit result
  - [x] verify-auto — evidence: two-lane gate 9/9 exit 0; vitest 4628, cargo 1901; 12 mutants killed (one first hung a test, whose client is now bounded)
  - [x] verify-self — orchestrator-driven, dev app; boundary = the real hook script on the dev socket
    - [x] real hook vs bad clients — evidence: two events through in 35 ms alone; 2003 ms behind a silent client; 234 ms behind an `ssh` that never closes (was 2 s); 4903 ms behind a trickling client (was unbounded); all `outcome=emitted`
    - [x] log — evidence: `limit=idle`, `limit=forwarded peer=ssh lines=1`, `limit=total`; no `set_read_timeout failed` line
    - [x] cleanup — evidence: dev app and clients stopped, dev store unchanged
  - [x] verify-human — zero admissible leaves (F11); Phase 1 had the operator's look
  - [x] verify-codify — tests written with the build, mutation-proven
    Test scope: full — last phase (the ship gate)

## Current Node
- **Path:** Feature > closed
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Test Triage — `format_hooksock_timeout_line_names_the_peer_or_marks_it_unknown`
Classification: obsolete test shape (the line intentionally gained `limit=`)
Confidence: high
Evidence: the test spells out the whole line, and D4 adds one field
Action: the expected lines name the limit; the peer rules are unchanged

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Code-Quality Review — 2026-12-24 (`d07b8a1`)
0 CRITICAL, 1 MAJOR, 5 MINOR, all FIXED in the finalize commit:
- **MAJOR (fixed)** `arch/agent-clis.md` still said a symlinked hooks file becomes a regular one.
- **MINOR (fixed)** two test doc comments had landed on a neighbouring new test.
- **MINOR (fixed)** the arch file's "Log lines" sub-bullet had moved under another bullet.
- **MINOR (fixed)** `emit_start_error` no longer emitted; inlined at its one caller.
- **MINOR (fixed)** the broadcaster's two "did not start" arms also go through the funnel.
Re-gate: 9/9 exit 0, vitest 4628, cargo 1901.

## Retrospect
- **What changed in our understanding:** the install failure had two silent siblings (the socket, the broadcaster), so the fix is one funnel for "the dots will stay dark", not a toast for one event.
- **Assumptions that held:** every logged stall was the forwarded shape; a serial loop with better limits is enough.
- **Assumptions that were wrong:** that a per-read timeout plus a cap is enough with `read_line`; that call never returns to a trickling client, so the loop reads by chunk.
- **Approach delta:** none in scope. One new test hung under its own mutant and is now bounded.

**Closure:** Requester = operator; closure notice for self-record.
