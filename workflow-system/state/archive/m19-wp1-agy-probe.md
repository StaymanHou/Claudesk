---
drive_mode: autopilot
---

# Feature: M19 WP1 — Probe: `agy` 1.5.21 behavior the design depends on

**Workflow:** feature
**State:** finalize (complete) — Completed 2026-12-01
**Created:** 2026-12-01
**Type:** probe (output is knowledge; **no app code changes**)
**WBS:** `workflow-system/product/wbs.md` → WP1 · **Design under test:** `workflow-system/product/arch/agent-clis.md` §H (and the §B/§C/§D/§E lines each probe gates)

## Problem Statement

M19's design rests on four unverified claims about `agy` 1.5.21. (1) Hook commands inherit the spawning process's environment, so a spawn-env marker can filter out foreign sessions (R-1). (2) A `Stop{fullyIdle:true}` follows background-work completion, so BackgroundWork can clear (R-2). (3) `agy`'s exit command and its bracketed-paste acceptance decide `exit_command` and whether the Prompt panel is IN (R-4, R-8). (4) `agy -c` with no cache entry behaves safely (P3). The docs state the payload fields, but they have not been observed on this version. This WP observes each claim live in a scratch directory and records raw evidence. It marks each design line CONFIRMED or REFUTED and updates `arch/agent-clis.md`. A REFUTED line is a P6/P8 back-loop to `/product-arch` before WP2.

**Backlog check:** no open item covers this area. The one `high` item (`SURFACE-2026-08-25-A-DELETED-EXPORT-BREAKS-THE-APP-AT-RUNTIME-NOT-JUST-TSC`) binds WP3/WP4's `build_cc_argv` rename, not this probe.

**3rd-party probe check:** this WP **is** the probe for the `agy` integration.

**Fence (declared state changes, all reversible):**
- **Outside the project dir, declared:** create `~/.gemini/config/hooks.json` (absent today) holding one disposable entry, `claudesk-probe`, then **delete it** at the end, and assert it is absent. The probe script logs **only** payloads whose `cwd` is under `../claudesk-scratch/`, so the operator's other `agy`, App or IDE sessions are not captured.
- `agy` sessions run only in `../claudesk-scratch/scratch-a` (and `scratch-b` for P3). They use the operator's `agy` account, with a few short turns.
- Logs, scripts and the pty driver live in the session scratchpad (`$SCRATCH/agy-probe/`), not in the repo.
- No Claudesk app is launched. Nothing touches the prod app or `~/.claude/`.

## Work Tree

- [x] Phase 1: Observe `agy` and record the results
  **Observable outcomes:**
  - CLI (state-changing, `~/.gemini/config/hooks.json`, declared above): after P1, the probe log `$SCRATCH/agy-probe/hooks.log` holds at least one JSON record for each of `PreInvocation`, `PostInvocation`, `Stop`, and one `PreToolUse` + `PostToolUse` pair whose tool name is `ask_question`. Every record carries `hookEventName` and `cwd` under `claudesk-scratch` (`jq -r .hookEventName` over the log lists them).
  - CLI: the env-inheritance verdict is decidable. A record's captured `env` either contains the marker `CLAUDESK_PROBE_MARK=<nonce>` set on the `agy` spawn (CONFIRMED) or lacks it (REFUTED). `grep -c` gives the count either way.
  - CLI: the background-completion verdict is decidable. For the background-task turn, the log shows the `Stop` sequence with `fullyIdle` values in order: whether a `fullyIdle:false` Stop is later followed by a `fullyIdle:true` Stop with no new user input in between.
  - CLI: P2. A pty transcript shows the exit command ending the `agy` process (exit status captured), and shows a bracketed-paste payload (`ESC[200~…ESC[201~` then `\r`) submitted as **one** prompt: the log has one `PreInvocation` whose `lastUserInput` equals the multi-line payload.
  - CLI: P3. `agy -c` in `scratch-b` with no `last_conversations.json` key for that path: the pty transcript and exit status show fresh / error / other-conversation, and `jq` on the cache file before and after shows which conversation id, if any, it took.
  - CLI: cleanup. `test ! -e ~/.gemini/config/hooks.json` exits 0 at the end, and no `agy` process started by the probe is still running (`pgrep -f` with the probe's nonce in its env or args returns nothing).
  - Doc: the WIP's `## Probe results` table has one row per probe (P1-env, P1-bg-stop, P1-fields, P2-exit, P2-paste, P3, R-7 min version), each with an evidence excerpt and CONFIRMED/REFUTED. `arch/agent-clis.md` §H carries the outcomes, and the dependent §B/§C/§D/§E lines are updated.
  **Alignment questions:**
  - (decision, added at build 2026-12-01 from WP1 finding R-9) `agy`'s `PreToolUse` hook **fails closed**: a hook that exits ≠ 0 or times out **denies** the tool call, and the hook file is global, so it affects every `agy` session on this Mac, in Claudesk or not. The design keeps one `PreToolUse` entry (matcher `^ask_question$` only) to light the dot blue when `agy` asks you a question. It prints `allow` first and swallows every error, and WP6 must prove that a missing or crashing script still allows the tool (or the entry is dropped). Keep it under that rule (recommended), or drop it now and accept no blue dot for `agy`?
  - [x] P1.1 Write the probe hook script (logs stdin + `env` as one JSON line, only for `cwd` under `claudesk-scratch`; always prints `{"decision":""}` / `{}` and exits 0) and a Python pty driver (spawn, send text/keys, bracketed paste, read the screen, wait for quiet, exit). Both go in `$SCRATCH/agy-probe/`.  <!-- status: done -->
  - [x] P1.2 P1: install the disposable `claudesk-probe` entry; in `scratch-a`, spawn `agy --dangerously-skip-permissions` with `CLAUDESK_PROBE_MARK=<nonce>`; drive (a) a plain turn, (b) a turn asking it to use `ask_question`, answered, (c) a turn that starts a ~20 s background `run_command` and ends its turn before the command finishes; wait for completion; read the log.  <!-- status: done -->
  - [x] P1.3 P2: in the same session, send a bracketed-paste multi-line prompt; then try `/exit` (then `/quit` if `/exit` doesn't end it); capture the exit status.  <!-- status: done -->
  - [x] P1.4 P3: confirm `scratch-b` has no cache key; run `agy -c` there; record the behavior and the cache before and after; exit.  <!-- status: done -->
  - [x] P1.5 Clean up: delete `~/.gemini/config/hooks.json`, verify it is absent, and verify no probe `agy` process remains. R-7: find the minimum version with `hookEventName` + `cwd` in `agy changelog`.  <!-- status: done -->
  - [x] P1.6 Write `## Probe results`; update `arch/agent-clis.md` §H plus the dependent lines (and `wbs.md` WP1 tasks `[x]`).  <!-- status: done -->
  - [x] verify-auto  <!-- status: done -->
    — evidence: `git status --short` → only `CLAUDE.md` + `workflow-system/**` changed (non-doc filter rc=1: no app code touched)
    — evidence: identifier grep over every changed/untracked file (account email, home-dir paths, account plan, conversation ids, scratchpad path, private conversation topic) → rc=1, clean (public repo)
    — evidence: `test ! -e ~/.gemini/config/hooks.json` → rc=0 (probe entry removed); `pgrep -f driver.py` → rc=1 (no probe drivers left)
  - [x] verify-self  <!-- status: done -->
    - [x] hook log covers PreInvocation/PostInvocation/Stop + an ask_question Pre/Post pair; all 56 records have hookEventName + a scratch cwd — evidence: jq over hooks.log → 56/56
    - [x] env inheritance decidable → CONFIRMED — evidence: grep -c <nonce> hooks.log → 56; 0 records without it
    - [x] background completion decidable → CONFIRMED — evidence: Stop{false}@…917.38 → PostToolUse(run_command)@…936.18 → Stop{true}@…940.42, same lastUserInput
    - [x] P2 exit + paste — evidence: p2.exit → 0; one PreInvocation whose lastUserInput == the two-line payload; ESC[?2004h ×1
    - [x] P3 — evidence: scratch-b key absent before, → the `~` key's id in pre-clean; p3.exit → 0; 0 scratch-b hook records (no prompt sent)
    - [x] cleanup — evidence: test ! -e ~/.gemini/config/hooks.json → 0; pgrep -f <nonce> → 1; no claudesk-scratch keys left in the live cache
    - [x] results table + arch updated — the runner flagged COSMETIC (R-7 row lacked a verdict word; P3 one-case nuance; incomplete field list). Fixed in the WIP table and re-read.
    - [x] align: R-9 keep-or-drop (decision) — evidence CAPTURED: `{}` → "tool call denied by pre-tool hook" (no PostToolUse); exit1 → `…PreToolUse_0_0" failed: … exit status 1` + read_file denied; sleep → `… signal: killed` after ~5 s + denied; empty stdout → allowed (PreToolUse → PostToolUse in 0.05 s). Files: scratchpad agy-probe/a.screen, hooks.log
    — no integration boundary: the phase changes docs only, no app code
  - [x] verify-human  <!-- status: done -->
    - [x] P1.verify-human.1: (decision) R-9: keep the `^ask_question$` `PreToolUse` hook under the fail-open-or-drop rule, or drop it now? → **KEEP for now** (operator 2026-12-01: *"keep for now. we may pivot when we actually work on it and prove or reject it. worst case, I at lease what two state, black for idle / returned to user input, and amber (or whatever color matches agy) for busy / reasoning / waiting for tool call to return / etc"*). Recorded in `arch/agent-clis.md` §C as the WP6 rule plus the operator's **two-state floor**.
  - [x] verify-codify  <!-- status: done -->
    Test scope: full — last phase
    — codified: `src-tauri/tests/fixtures/agy-hooks-1.5.21/` (rebuilt at refactor, M2/m5): three live-captured scenarios in capture order (`plain-turn`, `ask-question`, `background-task`) plus a README, scrubbed (cwd → `/tmp/claudesk-scratch/…`, home → `/Users/fixture-user`, fake conversation ids, tool-call ids replaced consistently so Pre/Post pairs keep one id). This is the input WP5 (agy-arm table tests) and WP6.1 (script tests) pipe in, so the probe's evidence survives the scratchpad. No test consumes it yet. The `agy` behavior itself needs a live `agy` account and cannot run in a gate. Leak grep on the fixture → rc=1 (clean).
    — evidence: `pnpm verify:auto` → EXIT=0 in 128 s; vitest `334 passed (334)` files / `4225 passed` tests; 11 `test result: ok` cargo blocks; lint 0 errors, 1 pre-existing warning (`XtermPane.tsx` exhaustive-deps, untouched by this WP)
    — No integration boundary: the phase changes docs and adds an unreferenced fixture only

## Probe results

Run 2026-12-01 against `agy` 1.5.21 in `../claudesk-scratch/scratch-a` / `scratch-b`, driven through a Python pty driver (pyte screen). The disposable `claudesk-probe` hook logged stdin + env for scratch cwds only. Raw evidence is in the session scratchpad (`agy-probe/hooks.log`, `*.screen`, `*.raw`, `lastconv.*.json`) and is NOT committed (it carries account details).

| # | Question | Evidence (excerpt) | Verdict → design line |
|---|---|---|---|
| P1-order | Event order across a plain turn | `SessionStart → PreInvocation → PostInvocation → Stop{fullyIdle:true, terminationReason:"NO_TOOL_CALL"}`. `SessionStart` fires at the **first prompt**, not at launch. | CONFIRMED §C (`PreInvocation`→Running, `Stop`→Idle) |
| P1-fields | Payload field names on 1.5.21 | Every event: `hookEventName, cwd, conversationId, workspacePaths, transcriptPath, artifactDirectoryPath, modelName, lastUserInput`. Tool events add `toolCall{id,name,args}`. `Stop` adds `fullyIdle, terminationReason, executionNum, continuationActive, error`. Also seen: `stepIdx` (tool events), `error` (`PostToolUse`), `invocationNum` and `initialNumSteps` (`Pre`/`PostInvocation`). The captured env also showed the parent's `CLAUDESK_DRIVE_MODE` inherited into `agy` and its hooks. Claudesk's spawn must strip it, which `CC_SPAWN_ENV_REMOVE` already does (§B). | CONFIRMED §C (forward `toolCall.name` as `tool_name`) |
| P1-env (R-1) | Does a spawn-env var reach hook commands? | `env_mark` = the spawn nonce in **every** record (all 6 event types). | **CONFIRMED** §C ownership filter (env equality); the `transcriptPath` fallback is NOT needed |
| P1-ask | `ask_question` as AwaitingInput | `PreToolUse(ask_question)` fired, then **no further event for 6 s+** while the question was on screen. Answering gave `PostToolUse(ask_question) → PostInvocation → PreInvocation → … → Stop`. | CONFIRMED §C (AwaitingInput / Running-on-answer) |
| P1-bg (R-2) | Does BackgroundWork clear? | `Stop{fullyIdle:false}` at turn end. When the 25 s command finished: `PostToolUse(run_command)` → the agent **woke** (`PreInvocation … PostInvocation`) → `Stop{fullyIdle:true}`. | **CONFIRMED** §C (purple clears; a short Running blip on wake) |
| P1-pretool-out ⚠️ | `PreToolUse` hook output contract | Printing `{}` → **"tool call denied by pre-tool hook"** (the deny is recorded; the hook version that printed `{}` was edited in place afterwards, so its source is not on disk). Empty stdout → allowed. `{"decision":"allow"}` → allowed. **Exit 1 → denied. Timeout (8 s vs 5 s) → denied ("signal: killed").** A denied tool fires no `PostToolUse`. | **REFUTED** §C "print `{}`" → must print `{"decision":"allow"}`. NEW risk **R-9: a `PreToolUse` hook fails CLOSED** |
| P1-stop-out | `Stop` hook failure modes | Empty stdout → stops normally. Exit 1 → stops normally (logged as a hook failure). No loop. | CONFIRMED (Stop fails open) |
| P1-load | When is `hooks.json` read? | The operator's own `agy` session, started before the file existed, logged `loaded 0 named hooks` at start and **no hook activity afterwards**. | NEW: hooks load **at session start only** (§C: install before spawn) |
| P2-exit (R-4) | Exit command | `/exit` + `\r` → the process exited **0** and printed `Resume with -c … agy --conversation=<id>`. | **CONFIRMED** §B `exit_command = "/exit"` |
| P2-paste (R-8) | Bracketed paste | `agy` enables `?2004h`. A two-line `ESC[200~…ESC[201~` paste then `\r` → **one** `PreInvocation` whose `lastUserInput` is the whole two-line text. | **CONFIRMED** §E: the Prompt panel is **IN** |
| P3 ⚠️ | `agy -c` with no cache key for the dir | In `scratch-b` (no key), `-c` **resumed an unrelated existing conversation, the one keyed to an ancestor dir (`$HOME`)**, and **wrote a new cache key** mapping `scratch-b` to it. It is not the globally most recent conversation, so the fallback is an **ancestor** match. One case only: `$HOME` was the only ancestor with a key, so "nearest" vs. "any" ancestor is not told apart. The §D exact-key rule holds either way. | **REFUTED** §D "`-c` is directory-scoped": it falls back to an ancestor. The guard is **load-bearing**; prefer `--conversation=<id>` from the exact key |
| R-7 | Minimum version | `agy changelog`: `1.5.4` added `hookEventName`, `cwd`, `toolCall.id` to hook input. | **CONFIRMED** (from the changelog built into the binary): minimum `agy` = **1.5.4** (§G availability) |
| misc | First run in a folder | A trust dialog ("Do you trust the contents of this project?", default **Yes**) shows in the PTY before the first prompt. No hook fires until the first prompt, so the dot reads unknown until then. | Informational (WP3/WP4 live checks expect it) |

**Probe side effects (disclosed):**
- Two scratch dirs were added to `agy`'s trusted folders (left in place).
- During P3 an unrelated existing conversation of the operator's was **opened** in `scratch-b`. It was exited immediately with `/exit`, with **no prompt sent** (0 `PreInvocation` from `scratch-b`); its metadata may record that open.
- The cache keys the probe added (`scratch-a`, `scratch-b`) were removed (a targeted key delete, not a file restore).
- `~/.gemini/config/hooks.json` was deleted (absent, as before).
- The operator's own running `agy` session (started before the probe) was never touched and loaded no probe hook.

## Code-Quality Review

Reviewer: a fresh-context `code-quality-reviewer` on `d797cd7` (2026-12-01). **1 CRITICAL / 2 MAJOR / 5 MINOR.** Under `drive_mode: autopilot`, a CRITICAL auto-invokes `feature-refactor` (F40). The refactor pass takes **all eight** findings: each is a doc or fixture edit inside this WP's own artifacts, cheaper to fix now than to backlog.

**CRITICAL**
- [C1] `arch/agent-clis.md` §B argv (`agy [...] [--continue]`), the data-flow diagram (`[--continue?]`), the `build_agent_argv(…, resume)` boolean, the WBS WP3 description (`[--continue]`) and task 3.4 ("reopens with `--continue`") still carry the refuted `-c` resume, contradicting §D and arch.md's invariant on the exact property P3 settled.

**MAJOR**
- [M1] The P3 refutation was not propagated upstream: vision ("a basic `--continue` on reopen", "spawns `agy --continue`"), research Q5 ("directory-scoped, confirmed; `--conversation` not needed", HIGH) and context.md ("`--continue` is directory-scoped").
- [M2] Fixture fidelity: the scrub broke Pre/Post `toolCall.id` correlation; the `ask_question` "pair" mixes the denied first call with the retry's Post without saying so; and the paths use a literal `~` that `agy` never emits.

**MINOR**
- [m1] Probe conditionals left after resolution: WBS "from P1, or the fallback", "Prompt panel IN or OUT per P2" / 4.4, 6.4 "if P1 showed it clears", and §H "put to the operator at WP1 verify-human" (already ruled).
- [m2] The arch.md index row still says "per-agent `--continue` guard".
- [m3] §D's "never someone else's conversation" overpromises: an outside `agy -c` can write an exact key bound to an ancestor's conversation, and realpath vs. `$PWD` keying is unprobed.
- [m4] The minimum 1.5.4 rests on `hookEventName`/`cwd`; `fullyIdle` and the `ask_question` name at 1.5.4 are unchecked.
- [m5] The fixture's `_fixture` header line is a non-payload JSON object, which a loader would push through the arm.

**Assessment (reviewer):** the design is well built (caps funnel, parameterized spawn, agy-arm-first, agent-matched routing, time-analytics exclusion), and the probe was a real falsification that changed two design lines. The weakness is incomplete propagation of the P3 correction, on a privacy-relevant property, plus a fixture scrub that needs fixing before WP5 builds on it.

**If you disagree:** mark a finding `[DISMISSED]` here before finalize archives this file.

**Refactor outcome (2026-12-01, F40):** all eight addressed.
- [C1] §B argv → `[--conversation=<id>]`, never `--continue`; `build_agent_argv(…, resume: ResumeArg)` with `None | Continue | Conversation(id)`, so `agy`+`Continue` is unrepresentable; the data-flow diagram; WBS WP3's description and 3.4 (checks the spawned argv for `--conversation`, never `--continue`).
- [M1] vision (ruling 4, the "Basic resume" bullet, Q5 answered), research Q5 (a REFUTED banner; the pre-probe text kept as a record), context.md and roadmap M19 all carry the correction (grep over the product docs: every remaining `agy --continue` mention is annotated never / refuted / superseded / corrected).
- [M2]+[m5] Fixture rebuilt as `src-tauri/tests/fixtures/agy-hooks-1.5.21/{plain-turn,ask-question,background-task}.jsonl` in capture order, with consistent `toolCall.id`s (Pre/Post share an id), absolute `/Users/fixture-user` paths, no header line, and provenance in a sibling README (which also names the excluded denied first call).
- [m1] Stale probe conditionals resolved in the WBS (2.x/3.x/4.x/6.4) and §H.
- [m2] The arch.md index row.
- [m3] §D's guarantee narrowed (an outside `agy -c` can pre-bind the exact key); realpath vs. `$PWD` keying added to WP3 3.4.
- [m4] The minimum version caveat noted in §G; WP6 6.0 confirms `fullyIdle` / `ask_question` at 1.5.4 or raises it.

## Retrospect
- **What changed in our understanding:** `agy`'s official hooks cover all four states (better than the "partial dot" the grilling braced for). But the hook channel has a fail-closed edge: a `PreToolUse` hook that errors, times out or prints `{}` denies the tool, machine-wide, because the hook file is global. And `agy -c` is not directory-scoped: it falls back to an ancestor directory's conversation and binds the project to it.
- **Assumptions that held:** env inheritance into hook commands (the ownership filter needs no fallback); `ask_question` as the AwaitingInput signal; `Stop.fullyIdle` for BackgroundWork, which does clear; `/exit`; bracketed paste (the Prompt panel is IN); the parameterized-spawn seam was untouched by any finding.
- **Assumptions that were wrong:** research Q5's HIGH-confidence "`-c` is directory-scoped (confirmed)". The "confirmation" was the cache file's per-path keying, which says nothing about the fallback when a key is missing. Also that `{}` is a safe no-op for every hook event.
- **Approach delta:** the driver crashed on the first paste (zsh `echo` expanded `\n`), orphaning that `agy` session; `printf '%s\n'` fixed it. The probe hook's test modes applied to every session's *output*, not only to scratch-dir sessions; harmless only because hooks load at session start and the operator's one live session predated the file (now guarded by `cwd`). P3 opened an unrelated operator conversation for a few seconds (no prompt sent). The first ship missed propagating P3 upstream; the code-quality review caught it as a CRITICAL, fixed in refactor a411e36.

**Communicate:** Requester = operator — closure notice for self-record.
> **Feature complete:** M19 WP1 (the `agy` probe) has shipped. It settled every probe-dependent line of the agy design: two were refuted and corrected (`PreToolUse` fails closed → explicit `allow` plus the R-9 keep-or-drop rule; `-c` → `--conversation=<id>` from the exact key). See `arch/agent-clis.md` §H and this file's "Probe results"; WP2 (the agent axis) is next.

## Current Node
- **Path:** Feature > complete (archived)
- **Active scope:** review-quality (shipped; full suite reused from the last-phase codify run: `Test scope: full — last phase`, EXIT=0, no source change since)
- **Blocked:** none
- **Unvisited:** none (single phase)
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
