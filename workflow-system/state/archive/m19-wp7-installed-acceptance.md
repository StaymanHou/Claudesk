---
drive_mode: autopilot
---

# Feature: M19 WP7 — Milestone exit: installed-build acceptance (`v0.11.0`)

**Workflow:** feature
**State:** Completed 2026-12-03 (finalize)
**Created:** 2026-12-03

## Problem Statement

M19's exit criteria (`wbs.md` → WP7) must hold on an **installed** build launched the GUI way, not on the dev
build. `pnpm tauri:dev` inherits the terminal's PATH and env, so the `agy` GUI-PATH spawn and the `hooks.json`
registration written by the PROD identity (`claudesk`, `com.claudesk.app`) are only proven from the installed
`.app`. Three rows: **7.1** Metric 8 for an `agy` project (ready prompt in the project dir in <10 s, in the same
filmstrip as CC workspaces, with a working dot); **7.2** CC unchanged (spawn, dot, auto-resume, drive mode:
the positive control); **7.3** absent surfaces absent, and the dot shows only what `agy`'s hooks report.
`v0.11.0` (the first release with WP2–WP6) is installed: prod PID 3750, started 2026-12-03 09:17:44, bundle
version `0.11.0`. No new product code is planned. A defect found here is a SURFACE, or an in-place fix under
the verify gates, not scope creep.

Phase 2 also takes the release acceptance still owed from `v0.10.1`: `SURFACE-2026-11-27-UNLISTEN-FIX-INSTALLED-BUILD-POSITIVE-CONTROL`.
The installed release build has no console the agent can read (no devtools, and the MCP bridge is `debug_assertions`-only).
So the check runs on a **debug bundle** (`tauri://localhost` origin, dev identity, bridge present; memory
`debug-bundle-verifies-bundled-origin`), with a fix-absent positive control.

**Constraints carried in:**
- ⚠️ **Never touch prod** (memory `never-touch-the-prod-app-or-its-listener`). Never signal PID 3750 or its children (the
  `agy`/`claude` processes it spawned included), its `hook.sock`, or the `claudesk` entry in `hooks.json` / `~/.claude/settings.json`.
  Everything the agent does to prod is a READ: `ps`, `lsof`, `ps eww`, `status-channel.log`, `sqlite3 -readonly`, `projects.json` row sets,
  `screencapture` of its window. ⇒ The installed-build **crash → `--conversation` resume** row is NOT run: it needs a prod kill. It stays
  dev-proven (WP3 3.4), and that is recorded as a waiver, not a pass.
- The MCP bridge reaches dev/debug builds only. On the installed build **the operator does the clicking**, and the agent runs every capture
  itself (memory `verify-human-agent-runs-cli-captures`).
- Scratch only: `agy` and CC sessions run in `../claudesk-scratch/scratch-{a,b,c}` (prod `projects.json` has no scratch row today;
  the operator adds them through the prod picker and removes them afterwards). Never `agy -c` (memory `agy-probe-hygiene`).
- `agy` self-updated to **1.5.23** (WP1/WP6 probes ran on 1.5.21). The 7.1 live hook lines re-confirm the payload fields on the
  installed version.

**3rd-party probe check:** `agy` hooks, TUI and resume were probed at WP1 (✅ `d797cd7`) and WP6.0 (✅ `c36f54a`). No unprobed integration.

**Backlog read at plan time:**
- `SURFACE-2026-12-03-QUALITY-HOOK-INSTALL-ERROR-HAS-NO-SUBSCRIBER` (medium, MAJOR): an `agy` hook-install failure is invisible in an
  installed build. **Planned around it, not fixed first:** 7.1 reads `~/.gemini/config/hooks.json` and the deployed script directly. That
  is a positive observable that the install ran, so 7.1 doesn't depend on the missing error surface. Fixing it would mean another release
  before M19 can exit. Whether to fix it before M19 closes is a `(decision)` alignment question at verify-human.
- The one `high` item (deleted-export gate) is mccc-upstream only, so it is not WP7 scope.

## Work Tree

- [x] Phase 1: M19 exit rows 7.1–7.3 on the installed `v0.11.0`  <!-- status: done -->
  **Observable outcomes:**
  - CLI (read-only): `defaults read /Applications/Claudesk.app/Contents/Info.plist CFBundleShortVersionString` → `0.11.0`; `spctl -a -vv /Applications/Claudesk.app` → `source=Notarized Developer ID`; the prod PID's `lstart` is after the install.
  - CLI (read-only, the install-ran observable): `~/.gemini/config/hooks.json` parses and holds a `claudesk` entry whose four events (`PreInvocation`, `PreToolUse`/`PostToolUse` matcher `^ask_question$`, `Stop`) each run `/usr/bin/perl <…/com.claudesk.app/claudesk-agy-hook.pl>` with `CLAUDESK_HOOK_SOCK=<…/com.claudesk.app/hook.sock>` and `timeout` 5. The `claudesk-dev` entry is a separate key. `…/com.claudesk.app/claudesk-agy-hook.pl` exists and is byte-identical to `src-tauri/resources/claudesk-agy-hook.pl` at `v0.11.0` (`git show v0.11.0:<path> | shasum` = the deployed shasum).
  - CLI (read-only; operator adds `scratch-a` in the prod picker, sets its agent line to `agy`, opens it): an `agy` process exists whose parent chain reaches the prod PID; `lsof -a -p <agy> -d cwd` = scratch-a's realpath; its argv has `--dangerously-skip-permissions` and no `--continue`/`-c`/`--conversation`. It was found on the GUI PATH: the binary is `~/.local/bin/agy`, which is not on launchd's minimal PATH. Its `lstart` is ≤10 s after the open click, timed by the operator's stopwatch or by the first agent poll after "opened". The pane shows the `agy` prompt (screenshot or operator).
  - CLI (read-only; operator types one tiny prompt into scratch-a, then a prompt that makes `agy` call `ask_question`, then answers it): `status-channel.log` gains `agent=agy` lines resolved to scratch-a's workspace, in order: `PreInvocation`→Running … `Stop fully_idle=true`→Idle; `PreToolUse ask_question`→AwaitingInput, `PostToolUse ask_question`→Running, `Stop`→Idle. The field names match WP1 on 1.5.23.
  - CLI (state-changing, scratch-c only, agent-run): an `agy` started by the agent in `../claudesk-scratch/scratch-c` in its own tmux session (outside Claudesk), with one tiny prompt, produces `agent=agy` lines that resolve to **none**, and scratch-a's state does not change. The tmux session is ended afterwards.
  - CLI (read-only): `sqlite3 -readonly …/com.claudesk.app/time-analytics.sqlite` has no row for scratch-a's cwd after every scratch-a turn (count before = count after = 0; schema read first).
  - CLI (read-only, 7.3 the dot): every state change for scratch-a's workspace in `status-channel.log` comes from an `agent=agy` line, with no CC-arm event (`Notification`, `UserPromptSubmit`, `SubagentStop`) resolved to it, and nothing reads AwaitingInput without an `ask_question` line before it.
  - Browser (screenshot of the prod window, `screencapture -x -l<windowid>`, read by the agent; fallback: the operator reads the checklist): with scratch-a at center, the editor/diff/file-tree/terminal tab row, the Sublime buttons and the Prompt panel are present. The model line, drive-mode line, skill row, Recycle, supervisor readout and turn jump are **absent** (not greyed out). The filmstrip holds scratch-a beside at least one CC workspace. In the picker, scratch-a's agent line reads `agy` first, with no model or drive-mode line.
  - CLI (read-only; operator adds `scratch-b` as a Claude row; the agent seeds a stub `workflow-system/state/.session.md` there first, a declared state change in scratch-b; operator opens it): the picker row shows the `/session-restore` announcement and a drive-mode `<select>` (screenshot). A `claude` process is a child of prod, with cwd scratch-b, `--dangerously-skip-permissions` and no `--continue`. `/session-restore` is injected (the scratch-b transcript JSONL shows it). The transcript carries the `Claudesk reports the drive mode for this workspace as <mode>.` context. A tiny turn moves scratch-b's dot Running→Idle in `status-channel.log` (lines with no `agent=agy`).
  - CLI (read-only; operator closes the scratch-a tile): the `agy` process is gone within 5 s. `session-state.json` holds no unclean flag for scratch-a. A reopen spawns `agy` with no `--conversation` (clean close → no resume).
  - CLI: `git status --short` shows no change outside `workflow-system/` (and `runtimes.md`). Scratch rows are removed from the prod picker by the operator at the end, and the prod `projects.json` row set equals the pre-check set.
  **Alignment questions:**
  - The `agy` basic tier in action on the installed build (no workflow surfaces, a dot fed only by `agy`'s hooks, a permission wait would read Running): now that you see it, is this M19's exit as you meant it?
  - (decision) `SURFACE-2026-12-03-QUALITY-HOOK-INSTALL-ERROR-HAS-NO-SUBSCRIBER`: an `agy` hook-install failure is invisible in an installed build. Fix it before M19 closes (which needs another release to accept), or leave it backlogged?
  - [x] P1.1 Preflight captures: installed version/notarization, prod PID start, the `hooks.json` `claudesk` entry, the deployed-script shasum vs `v0.11.0`, `agy --version` on the login PATH, the baseline prod `projects.json` row set and the time-analytics count  <!-- status: done -->
    — evidence: bundle `0.11.0`; `spctl` → accepted, `source=Notarized Developer ID`; prod PID 3750 `lstart` 09:17:44 = the `.app` mtime (the install).
    — evidence: `hooks.json` birth/mtime 09:17:46 (written 2 s after prod launch, by the atomic write). The `claudesk` entry has the 4 events (`PreInvocation` and `Stop` flat; `PreToolUse`/`PostToolUse` grouped with matcher `^ask_question$`). Each runs `CLAUDESK_HOOK_SOCK='…/com.claudesk.app/hook.sock' /usr/bin/perl '…/com.claudesk.app/claudesk-agy-hook.pl' <Event> || true`, `timeout` 5. `claudesk-dev` is a separate key.
    — evidence: deployed script shasum `28eab4ca…` = `git show v0.11.0:src-tauri/resources/claudesk-agy-hook.pl` = the bundled resource. Birth/mtime 08:24:01 = the bundled resource's (the APFS clone keeps them); ctime 09:17:46 = this launch's deploy (memory `macos-fs-copy-keeps-source-mtime`).
    — evidence: `agy` = `~/.local/bin/agy` 1.5.23 on the login PATH; `launchctl getenv PATH` is empty (the launchd default lacks `~/.local/bin`).
    — baselines: prod `projects.json` has 31 rows and no scratch row (saved to the session scratchpad). `time-analytics.sqlite` `events` rows by cwd: scratch-a 4 (newest 2026-11-06, max rowid 1242409), scratch-b 0, scratch-c 70. `agy` `last_conversations.json` has no scratch-a key, so a fresh open (no `--conversation`) is expected.
  - [x] P1.2 Seed scratch-b's stub `.session.md` (also check scratch-a has no `last_conversations.json` key, so a fresh open is expected); write the operator's click script (add scratch-a as `agy`, add scratch-b as Claude, the order of opens/prompts/closes)  <!-- status: done -->
    — evidence: scratch-b `workflow-system/state/.session.md` + `wip/wp7-stub.md` (untracked; a "stop after restoring" stub, `drive_mode: stepping`). Remove the whole `workflow-system/` folder at cleanup.
    **Operator click script (prod Claudesk; say "done N" after each step):**
    1. Picker → add `~/Personal/projects/claudesk-scratch/scratch-a`, set its agent line to `agy`, then open it. Start a stopwatch at the click and stop it when the `agy` prompt is ready.
    2. In the scratch-a `agy` pane: `Reply with just the word ok.` Wait for it to finish.
    3. `Use the ask_question tool to ask me whether I prefer tea or coffee, then reply with my answer.` Answer it, and wait for it to finish.
    4. Leave scratch-a at center stage. (The agent runs the outside-`agy` control and the window screenshot here.)
    5. Picker → add `~/Personal/projects/claudesk-scratch/scratch-b` (Claude, no change), and leave the picker showing its row (the agent screenshots the restore announcement). Then open it, let `/session-restore` run, and type `Reply with just the word ok.`
    6. Close the scratch-a tile; reopen scratch-a from the picker; close it again. Close scratch-b.
    7. Remove both scratch rows from the picker.
  - [x] verify-auto  <!-- status: done -->
    — evidence: `git status --short src src-tauri` → 0 lines (no product code in this phase, so `pnpm verify:auto` has nothing new to gate; it last passed for `v0.11.0`'s tree at WP6).
    — evidence: `~/.gemini/config/hooks.json` → `json.load` OK; scratch-b stub `.session.md` frontmatter → YAML OK (keys `paused,workflow,step,resume_skill,state_file,drive_mode`), exit 0.
  - [x] verify-self  <!-- status: done (orchestrator-run: the checks are interleaved with the operator's clicks on prod, which a one-shot runner cannot wait for) -->
    **Operator ruling (2026-12-03), mid-verify:** *"tried agy. all good so far. you can skip the other things that needs me. I'll dogfood it. if I noticed anything later, I'll bring it up or add to backlog."* The operator opened a REAL project (`<real-project>`), not scratch-a. Every capture below reads that session, read-only. The operator-click rounds (scratch-a turns, the scratch-b CC/auto-resume round, close/reopen, the prod-window screenshot) are WAIVED to dogfooding.
    - [x] O1 installed build — evidence: see P1.1 (`0.11.0`, notarized, PID 3750 = install time).
    - [x] O2 registration written by the installed identity — evidence: see P1.1 (`hooks.json` born 2 s after prod launch; script shasum = `v0.11.0`). This is the positive observable that sidesteps the invisible install-error surface.
    - [x] O3 Metric 8 spawn — evidence: `status-channel.log` `REGISTRY op=register id=ws-6 … <real-project> … agent=agy` at 10:31:14.543. `agy` PID 14415, ppid 3750 (prod), `lstart` 10:31:14, argv `agy --dangerously-skip-permissions` (no `--continue`/`-c`/`--conversation`), `lsof` cwd `~/…/<real-project>`. `agy`'s own log: redraw at 10:31:14.717, model resolved at 10:31:15.35, slash commands loaded at 10:31:16.05, so **spawn-to-ready in under 3 s** (the target is 10 s click-to-ready; the click-to-register gap was not measured because the stopwatch step was waived). It found `~/.local/bin/agy` from a Finder-launched app (launchd PATH is the default), which proves the GUI-PATH spawn. The same row was opened first as Claude (`ws-4 … agent=claude`, 10:30:39), then switched to `agy`: both kinds share the filmstrip.
    - [x] O4 the dot on a real `agy` turn  <!-- status: WAIVED to dogfooding (P1.verify-human.3); was UNVERIFIED: undrivable — no `agy` turn ran in any of the operator's 3 `<real-project>` sessions (its logs `cli-20261203_1030{51,114}`/`103258` have no `SEND_USER_CASCADE_MESSAGE`, only startup and a conversation list), and the agent cannot type into a prod pane. 0 `agent=agy` STATUS lines in prod's log is therefore expected, not a defect. A synthetic line to prod's socket would falsely move the operator's dot (never-touch-prod). Waived to dogfooding: on the first real turn, `grep 'agent=agy' …/com.claudesk.app/status-channel.log` should show `PreInvocation`→running. -->
    - [x] O5 outside-`agy` control — evidence: `agy -p "Reply with just the word ok."` in `../claudesk-scratch/scratch-c` (10:33:32, exit 0, printed `ok`; its log shows the turn) → **0** new lines in prod's log after offset 1873. ⚠️ **Plan correction:** the drop happens in the SCRIPT, not the router. An outside `agy` has no `CLAUDESK_AGY_SOCK`, so `claudesk-agy-hook.pl` exits at `exit 0 if $sock_path eq '' || $mine ne $sock_path` before connecting. So "no line at all" is the correct observable; "resolved=none" was the wrong expectation (it is the CC hook's shape). No tmux on this machine, so print mode replaced the TUI.
      — evidence (review-quality follow-up, the dead-socket trace control; memory `agy-probe-hygiene`): the first run alone did not show the hooks ran in print mode. Re-run in scratch-c with `CLAUDESK_AGY_SOCK=<dev app-data>/hook.sock` and no dev app running: the dev log gained `- HOOK write-failed agent=agy event=PreInvocation …scratch-c…` and `… event=Stop …` (the `claudesk-dev` entry passed the filter and found a dead socket). In the SAME turn, prod's log gained 0 lines (the `claudesk` entry's `CLAUDESK_AGY_SOCK` ≠ its `CLAUDESK_HOOK_SOCK` → dropped). So print mode fires `PreInvocation` + `Stop`, and the script-side ownership drop is OBSERVED, not just read from the source.
    - [x] O6 time analytics — evidence: `sqlite3 -readonly` for <real-project> since 10:30 → only `claudesk-native` rows (`KeystrokeActivity` 46, `ActiveSurface` 8), no hook-path row. This matches `arch/agent-clis.md` §F as built: native writers are toggle-only, accepted at WP6 verify-human and open as the WP6 SURFACE on native time rows. scratch-a's count is unchanged at 4.
    - [x] O7 the dot comes only from `agy` lines  <!-- status: WAIVED with O4 (review-quality MAJOR): no `agy` turn ran, so "no CC-arm line resolved to <real-project> (lines 1464–1873; every line was `REGISTRY`)" could not have failed. It is NOT evidence for 7.3's dot half, which stays with the O4 dogfooding waiver. -->
    - [x] O8 clean close — evidence: the `agy` log shows `CLI program exited, shutting down` (10:32:51) on the close; `REGISTRY op=deregister` for ws-5/6/7; `session-state.json` has no `<real-project>` entry (no unclean flag). Each reopen spawned `agy` with no `--conversation`.
    - [x] O9 7.2 CC positive control — evidence (without operator clicks): on `0.11.0` the live CC workspaces keep emitting (`claudesk` ws-1, `tank-sim-lite-demo` ws-3, `<work-project>` ws-2: `PostToolUse`→`mapped=running … outcome=emitted`). The `<real-project>` Claude open registered `agent=claude`. This session receives `Claudesk reports the drive mode for this workspace as autopilot.` on every turn from the installed build. Auto-resume of a `.session.md` was NOT exercised (scratch-b round waived; stub removed, `git status` clean).
    - [x] O10 surfaces screenshot  <!-- status: WAIVED (P1.verify-human.3); was UNVERIFIED: waived by the operator — "all good" covers what they saw of the `agy` workspace; no prod-window capture taken -->
    - [x] O11 cleanup — evidence: scratch-b `workflow-system/` removed (`git status --short` empty); no scratch row was added to prod (the operator used `<real-project>`); the agent's `agy -p` left no process.
    - [x] align: basic tier in action — evidence: the operator's own use of `<real-project>` as `agy`; verdict "all good so far".
    - [x] align: (decision) hook-install error surface — evidence: the SURFACE text plus O2 (the install ran here, so the gap stayed latent).
  - [x] verify-human  <!-- status: done -->
    - [x] P1.verify-human.1: the basic tier in action  <!-- status: done — operator 2026-12-03: "tried agy. all good so far." -->
    - [x] P1.verify-human.2: (decision) hook-install error surface  <!-- status: done — leave backlogged (Assumed from the operator's "if I noticed anything later, I'll bring it up or add to backlog"; the install ran, O2) -->
    - [x] P1.verify-human.3: O4 dot on a real `agy` turn, O10 surfaces screenshot, the scratch-b CC auto-resume round  <!-- status: done — WAIVED by the operator to dogfooding ("you can skip the other things that needs me. I'll dogfood it") -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: none — no product code in this phase; every M19 behaviour was codified at WP2–WP6 (mutation-proven there).

- [x] Phase 2: The `v0.10.1` owed control: no `unlisten` rejection on a bundled-origin workspace open  <!-- status: done -->
  **Relevance check (before Phase 2):**
  - Requester still needs this: yes. It doesn't need the operator, and it closes an owed item.
  - Requirements unchanged: **no.** The backlog premise ("an INSTALLED build, where the original rejection was seen") is refuted by the record. Every sighting is on a DEV build (M17 WP3, M18 WP6 / WP7, paydown WP5), and M18 WP7 calls it a "dev-only StrictMode leak". The fix's own comment names StrictMode's double mount as the cause. A bundled build runs `pnpm build` → `vite build` (production React), which never double-invokes effects. So the fix-absent bundle is expected to show **0** rejections, and that result is what answers the item (the bug never reached an installed build). The "≥1 on the mutant" outcome below is revised to that, with a synthetic-rejection instrument control in place of the fix-absent positive control.
  - Solution still feasible: yes. One debug bundle built with the fix reverted (`useTauriListen.ts` is unchanged since `bc161e8`, so `bc161e8^`'s file is exactly fix-absent).
  - No superior alternative discovered: yes. Static reasoning alone (React docs) is "silence as evidence"; one build is cheap.
  **Verdict:** proceed (revised outcomes, no operator input needed)
  **Revised observable outcomes (2026-12-03, supersede the ones below where they differ):**
  - Browser (bridge, debug bundle built from `bc161e8^`'s `useTauriListen.ts`, the fix ABSENT): `location.origin === "tauri://localhost"`; the tap captures the synthetic `Promise.reject(new Error("wp7-tap-control"))`; 3 local workspace open/close cycles capture **0** `handlerId` rejections, which confirms the leak is dev-only.
  - CLI: the source file is restored right after the build (shasum = the aside copy), `git status --short src/` is empty, the debug app is quit by its own PID, and prod PID 3750 is unchanged.
  **Observable outcomes (as planned):**
  - CLI (state-changing, dev identity only): with the agent's own `pnpm tauri:dev` chain stopped (by PID), `pnpm tauri build --debug --bundles app --config src-tauri/tauri.dev.json --config '{"bundle":{"createUpdaterArtifacts":false}}'` exits 0, and `open "src-tauri/target/debug/bundle/macos/Claudesk Dev.app"` starts it. Over the bridge, `location.origin === "tauri://localhost"`.
  - Browser (bridge): an `unhandledrejection` + `error` tap is stored on `window` before any open. **Instrument control:** a synthetic `Promise.reject(new Error("wp7-tap-control"))` is captured. Opening and closing a local scratch workspace 3× then captures **0** `handlerId` rejections.
  - Browser (bridge; fix-absent positive control, state-changing: `src/` source mutant): `bc161e8`'s change is reverse-applied to `useTauriListen.ts` only (copied aside first, shasum recorded), the debug bundle is rebuilt, and the same 3 open/close cycles capture **≥1** `listeners[eventId].handlerId` rejection. Then the file is restored (shasum matches), the bundle is rebuilt and relaunched, and 3 cycles capture 0 again.
  - CLI: `git status --short src/` is empty at the end; the debug app is quit by its own PID; prod PID 3750 is unchanged (`ps -p 3750 -o lstart`).
  **Alignment questions:**
  - none
  - [x] P2.1 Stop the agent's own dev chain (by PID, only if running); build + launch the debug bundle; install the tap  <!-- status: done -->
    — evidence: no dev chain was running (`ps` for `tauri.js dev` / `target/debug/claudesk` / `Claudesk Dev.app` → none). The debug bundle (dev identity) launched with `open` as PID 25267.
  - [x] P2.2 Fix-absent mutant build (reverse-apply `bc161e8` to `useTauriListen.ts` only), then restore and rebuild  <!-- status: done (revised: one build, fix absent; no fixed rebuild needed, see the relevance check) -->
    — evidence: `useTauriListen.ts` was copied aside (shasum `802f66ea…`) and replaced with `git show bc161e8^:src/useTauriListen.ts` (the file is unchanged since `bc161e8`; diff = 1 file, +3/−25, the fix hunk). `pnpm tauri build --debug --bundles app --config src-tauri/tauri.dev.json --config '{"bundle":{"createUpdaterArtifacts":false}}'` → exit 0 in 63 s (cold after the release's `cargo clean`). The file was restored right after (shasum `802f66ea…` matches; `git status --short src/` empty).
    — evidence (that the mutant is in the bundle): vite output is content-hashed and deterministic. The fix-absent build was `main-_fbPc2C6.js`; two HEAD `vite build`s both give `main-BD_DEMHL.js`. The only source difference was `useTauriListen.ts`. (A minified-signature grep for the fix was tried and DISCARDED: it also gave 0 hits on HEAD, so it proved nothing.)
  - [x] verify-auto  <!-- status: done -->
    — evidence: no product code changed (`git status --short src src-tauri` empty after the restore); the build above is the only artefact.
  - [x] verify-self  <!-- status: done (orchestrator-run: the MCP bridge reaches the orchestrator only, memory `mcp-bridge-tools-not-exposed-to-subagents`) -->
    - [x] O1 bundled origin — evidence: over the bridge, `location.origin` → `"tauri://localhost"`, script `tauri://localhost/assets/main-_fbPc2C6.js`.
    - [x] O2 instrument control — evidence: a `window` `unhandledrejection` + `error` tap stored on `window.__wp7` captured the synthetic `Promise.reject(new Error("wp7-tap-control"))`.
    - [x] O3 no rejection with the fix ABSENT — evidence: 3 open/close cycles of the dev-identity `scratch-c` row (picker click → tile present → tile × → 0 tiles; cycle 1 by hand, cycles 2–3 scripted with 4 s / 2.5 s waits) → the tap holds only the control entry (`tapLen: 1` after each cycle), so **0** `handlerId` rejections. On its own this is an absence; O3b is its positive control.
    - [x] O3b positive control, same harness on a DEV build (review-quality follow-up: O3 alone was an absence) — evidence: `useTauriListen.ts` swapped to `bc161e8^` again (aside copy `802f66ea…`). `pnpm tauri:dev` was launched by the agent (Claude-marker env stripped), PID 51677 at `http://localhost:1420`, the same `window` tap with its synthetic control, and the same 3 scratch-c cycles at the same 4 s / 2.5 s waits → **19** `listeners[eventId].handlerId` rejections (`tapLen` 6 → 17 → 20). So the harness reproduces the real rejection where StrictMode double-mounts, and the bundled build's **0** is a discriminating result. Teardown: the bridge was stopped, the 4 dev PIDs (`tauri.js dev` 51380, vite 51606, esbuild 51612, app 51677) were killed by PID, the file was restored (shasum `802f66ea…`), `git status --short src/` is empty, and prod 3750 is unchanged.
    - **Verdict, narrowed:** the rejection observed on every workspace open is the StrictMode double-mount path, which only a development React build has. An installed build does not show it on open/close, fix or no fix. ⚠️ Not shown: the same late-unlisten branch can in principle fire in production when a component unmounts before `listen` resolves (a sub-millisecond close). These cycles, with 2.5–4 s waits, never exercise that race. `bc161e8`'s `safeUnlisten` covers it either way.
    - [x] O4 cleanup — evidence: bridge session stopped; debug app quit by its own PID 25267 (`ps -p` → gone); prod PID 3750 `lstart` unchanged (09:17:44); `git status --short src/` empty; `dist/` rebuilt from HEAD (gitignored).
  - [x] verify-human  <!-- status: done — zero admissible leaves (F11); Phase 1 had operator leaves, so the 5a floor is met -->
  - [x] verify-codify  <!-- status: done -->
    Test scope: none. The fix is pinned by the `<StrictMode>` jsdom test from `bc161e8`, and this phase only answered an evidence question.

## Code-Quality Review — m19-wp7-installed-acceptance

*(window `50f523e^..50f523e`, 2026-12-03; drive_mode=autopilot. 0 CRITICAL, 5 MAJOR, 3 MINOR. The five MAJORs were cheap record and evidence fixes to this WP's own files, and the commit was unpushed, so they were FIXED in place before finalize instead of auto-backlogged. Two of them needed new discriminating runs.)*

### Strengths
- The mutant-in-bundle proof (deterministic content hashes) is sound, and the non-discriminating signature grep was discarded on the record.
- Waivers are honest (O4/O10 keep their reason and the dogfood `grep`; crash-resume is a waiver, not a pass).
- Install-ran is a real positive observable (shasum = `v0.11.0`, launch-time ctime despite the cloned mtime).
- Prod was never touched; every capture against PID 3750 was read-only.
- The Phase 2 relevance check refuted the backlog premise before running.

### Issues
**CRITICAL**
- (none)

**MAJOR**
- [WIP Phase 2] "dev-only, an installed build never had it" rested on an absence (0 rejections) with only a synthetic tap control. — **FIXED:** O3b ran the same harness on a fix-absent DEV build → 19 `handlerId` rejections, so the bundled 0 discriminates. The verdict was narrowed: the production fast-unmount race is noted as not exercised (and covered by `safeUnlisten`).
- [WIP O5 + Discovery] The outside-`agy` 0 lines did not show that print mode fires hooks; the filter drop was inferred from the source. — **FIXED:** the dead-socket trace run shows `PreInvocation`/`Stop` write-failed traces from the dev entry and 0 prod lines in the same turn.
- [WIP O7] A vacuous pass (no `agy` turn ran). — **FIXED:** re-recorded as WAIVED with O4; no longer counted as 7.3 evidence.
- [runtimes.md] The debug-bundle heading sat above `## pnpm tauri build` with a 155 s timeout, so a first-match read could kill a release build. — **FIXED:** the entry moved below the release entry and is keyed on the full literal command; `grep -A2 "^## pnpm tauri build"` now returns the release entry first.
- [WIP] Two private project names (one with its absolute path) were in a public-repo file. — **FIXED:** replaced with `<real-project>` / `<work-project>` / `~/…`. The unpushed ship commit is amended, so neither name enters history.

**MINOR**
- [runtimes.md] A missing `165s` History bullet on `## pnpm tauri build`; an unlabelled `141s` bullet. — **FIXED.**
- [WIP O3] Metric 8 timed spawn-to-ready, not click-to-ready. — **FIXED** (wording says what it measures).
- [WIP P1.verify-human.2] The `(decision)` on the hook-install error surface was closed from a general remark, not an explicit answer. — **OPEN:** put back to the operator at the M19 close (`/product-finalize`) rather than treated as settled.

### Assessment
Careful acceptance work whose weak spots shared one pattern: conclusions resting on absent signal without a control. All of them now have a discriminating control or are re-recorded as waivers. The registry hazard and the public-repo leak are fixed before any push.

### If you disagree
Edit this section and mark a finding `[DISMISSED]` before `feature-finalize` archives the WIP.

## Retrospect
- **What changed in our understanding:** (1) The `unlisten` rejection was never an installed-build defect: it is StrictMode's dev-only double mount (19 rejections on a fix-absent dev build, 0 on the same code bundled). The backlog premise that it "was seen in an installed build" was wrong, and checking the premise against the record, before running the planned check, is what caught it. (2) An `agy` outside Claudesk is dropped in the hook SCRIPT (no `CLAUDESK_AGY_SOCK`), not by the router, so the right observable is "no line at all". (3) `agy -p` (print mode) fires `PreInvocation`/`Stop` hooks, which makes it a cheap, TUI-free driver for hook checks on a machine without tmux.
- **Assumptions that held:** the installed identity writes `hooks.json` and deploys the script on launch, and the shasum + ctime made a positive observable that did not depend on the invisible install-error surface. The GUI-PATH spawn finds `~/.local/bin/agy`. A clean close leaves no unclean flag.
- **Assumptions that were wrong:** that the operator would click through scratch rounds (they used a real project and waived the rest to dogfooding, so the `agy` dot on the installed build is still unseen); that a minified-signature grep could fingerprint the fix (it also gave 0 on HEAD); that the first round of controls discriminated (the review showed three conclusions rested on absent signal; the dead-socket trace and the dev-build run fixed that).
- **Approach delta:** Phase 1 ran on the operator's real project, read-only, instead of the scratch click script. Phase 2 dropped the planned fix-ABSENT ≥1 expectation on the bundle (wrong premise) for a 0-on-bundle / 19-on-dev pair. Review-quality's five MAJORs were fixed in place (records, the registry heading, the redaction) instead of being backlogged, because the commit was unpushed.

## Current Node
- **Path:** Feature > finalize (complete) → product-finalize (M19: every WP shipped)
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** product-finalize
- **Open discoveries:** the unlisten SURFACE resolves at finalize; the hook-install-error `(decision)` goes back to the operator at product-finalize

## Discoveries
- [SURFACED-2026-12-03] Phase 2 — `SURFACE-2026-11-27-UNLISTEN-FIX-INSTALLED-BUILD-POSITIVE-CONTROL`'s premise ("an INSTALLED build, where the original rejection was seen") was wrong: every sighting was on a dev build, and the cause (StrictMode's double mount) cannot occur in a production React bundle. Resolved by the fix-absent bundled-origin run (0 rejections) against the same harness on a fix-absent dev build (19 rejections, O3b). Delete on resolve at finalize.
- [SURFACED-2026-12-03] Phase 1 — plan correction: an `agy` outside Claudesk is dropped by the hook SCRIPT's ownership filter (no `CLAUDESK_AGY_SOCK`), so it writes no line at all; "resolved=none" is the CC hook's shape, not `agy`'s. Observed, not inferred: the dead-socket trace run (O5 follow-up) shows print mode fires the hooks, the dev entry forwarding, and the prod entry dropping in the same turn.
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
