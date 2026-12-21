# Backlog — Code-Quality Findings

This file collects findings surfaced by `feature-review-quality` between ship and finalize. Each entry is grouped under a `# <feature-name> — <YYYY-MM-DD>` header. A single pointer per feature is added to `workflow-system/state/backlog.md`.

To pick up: read the entries below, then run `/feature-refactor` to address them. To dismiss: edit the originating WIP file's `## Code-Quality Review` section and mark the line `[DISMISSED]`.

# m12-wp1-probe-flag-store-and-announce — 2026-08-03

## SURFACE-2026-08-03-QUALITY-WP1-PHASE2-OBSERVABLE-LEFT-UNAMENDED
- **Source:** feature-review-quality (M12 WP1, MINOR)
- **Type:** gap (process)
- **Summary:** Phase 2's observable required the verdict cite `ProjectPicker.tsx:38-42` "as the precedent it **is following**." The verdict correctly *reversed* that conclusion (sibling command, not a widening) and cites the precedent as **declined**, by name rather than by line — so the literal string `ProjectPicker.tsx:38-42` appears nowhere, and a mechanical grep of the observable reports a miss on a phase marked `[x]`.
- **Context:** The reversal is the *right* outcome; the defect is that the observable was not amended when the conclusion inverted. Generalizable process point: **when a phase's finding overturns the assumption its own observable encoded, the observable must be rewritten, not silently outgrown** — otherwise a later audit reads the mismatch as an unfinished phase.
- **Suggested action:** No code change. Consider whether `feature-verify-codify` should prompt to reconcile observables that a verdict reversed. Low value alone; worth folding into a future workflow-system pass.
- **Priority:** low
- **Status:** pending — upstream (mccc) — consolidated into `HANDOFF-to-mccc-2026-09-23-paydown.md` §B.6

# paydown-2026-11-27-wp5-input-and-listeners — 2026-11-27

*(feature-review-quality on ship commit `bc161e8`, window `bc161e8^..bc161e8`; drive_mode=autopilot. 0 CRITICAL, 2 MAJOR, 5 MINOR, all auto-backlogged.)*

## SURFACE-2026-11-27-QUALITY-RESTOREFOCUS-FALLBACK-USES-TEST-HOOK-SELECTOR
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MAJOR)
- **Type:** tech-debt (guard + seam)
- **Summary:** `PickerOverlay.tsx` → `restoreFocus`'s fallback selects `.workspace[data-visible="true"] [data-testid="xterm-pane"] .xterm-helper-textarea`: a test hook (`XtermPane`'s default `testId`) plus an xterm-internal class, beside the existing `ccPaneRef.current?.focus()` path `Workspace` uses on its visible edge. Both new tests (`pickerFocusLive` unit case, `pickerFocusWiring` App case) hand-build that DOM, so an explicit CC-pane `testId` or an xterm class rename would silently strand focus on `<body>` again with both tests green.
- **Suggested action:** route the fallback through the existing handle (e.g. a center-stage "focus the CC pane" callback App or the workspace store can call), or at least a dedicated non-test attribute on the CC pane; add a test that mounts the real `XtermPane` under jsdom (`[[real-xtermpane-mounts-under-jsdom]]`) so the selector's assumption is checked against the real component.
- **Priority:** medium

## SURFACE-2026-11-27-QUALITY-STRICTMODE-TEST-FAKES-A-SYNC-THROW-NOT-THE-REAL-REJECTION
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MAJOR)
- **Type:** test precision (guard reports green on the wrong shape)
- **Summary:** `useTauriListenStrictMode.test.tsx`'s fake unlisten throws synchronously, but Tauri's real unlisten is `async () => _unlisten(…)`, so the live failure is a rejected promise, handled in `useTauriListen.ts` → `safeUnlisten` by the `r instanceof Promise` branch the test never reaches. Deleting that branch leaves the test green while the live `unhandledrejection` returns. The test header's "reproduces exactly that" is wrong about the mechanism.
- **Suggested action:** make the fake async (resolve to `async () => { throw … }`) or run both shapes; mutation-prove by deleting the `.catch` branch (the async case must fail on the `rejections` assertion). Correct the header.
- **Priority:** medium

## SURFACE-2026-11-27-QUALITY-WORKSPACE-REDUNDANT-WORKFLOW-DERIVATION
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MINOR)
- **Summary:** `Workspace.tsx` → `workflowFeaturesEnabled` is now the same `isWorkflowApplicable(workflowGate, workspaceProfile, workspaceHost)` as `workflowEnabled`; the comment above `workspaceProfile` still mentions "the second hook call further down".
- **Suggested action:** one name, and fix the stale comment.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-HOST-STORE-RETRY-NEEDS-A-LATER-SUBSCRIBER
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MINOR)
- **Summary:** `useHostSubstrate.ts` → `ensureStarted`: after a failed listen the retry happens on the next `subscribe`; the mounted workspace that hit the failure keeps reading closed until something else subscribes. The comment reads as if that workspace is covered.
- **Suggested action:** state the dependence in the comment, or retry the listen once on a short timer.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-LISTENER-COUNT-REGEX-MISSES-INFERRED-CALLS
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MINOR)
- **Summary:** `remoteRunPanelListenerCount.test.ts` counts `\buseTauriListen\s*<`, so a `useTauriListen("evt", …)` with an inferred type would not count; `RUN_LISTENERS` is declared inside the component body.
- **Suggested action:** `\buseTauriListen\s*[<(]` plus a one-spelling near-miss; hoist the constant to module scope.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP5-DOC-LINES-PAST-WRAP-WIDTH
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MINOR)
- **Summary:** the edited first lines of `workspaceSurfaces.ts` → `shortHost`'s doc and `workflowApplicableGuard.test.ts` → `checkCall`'s doc run past the wrap width.
- **Suggested action:** rewrap by hand.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-DRIFT-COPY-UNEVEN-ORIGIN-WORDING
- **Source:** feature-review-quality (paydown-2026-11-27 WP5, MINOR)
- **Summary:** `RemoteHostsSettings.tsx` → `driftLine` mixes "the clone's origin", "its origin" and "origin" in one readout.
- **Suggested action:** pick one wording (the operator approved "origin" at WP5 verify-human; keep the decision, even the phrasing).
- **Priority:** low

# hook-listener-read-timeout — 2026-11-27

*(feature-review-quality on ship commit `e96e3b4`, window `e96e3b4^..e96e3b4`; drive_mode=autopilot. 0 CRITICAL, 1 MAJOR, 5 MINOR, all auto-backlogged.)*

## SURFACE-2026-11-27-QUALITY-HOOK-LISTENER-STALLS-STILL-ADD-UP
- **Source:** feature-review-quality (hook-listener-read-timeout, MAJOR)
- **Type:** gap (residual risk + open root cause)
- **Summary:** The 2 s idle read timeout (`hook_socket::HOOK_READ_TIMEOUT`) caps ONE stalled connection, but two shapes of the same failure remain. (1) The timeout is per read, so a client that sends a byte at least every 2 s holds the serial loop with no limit. (2) Stalls add up: if the single `ssh -R` link carrying every remote hook goes bad, each forwarded event costs every session 2 s, and at more than one remote event per 2 s the 128-connection listen backlog fills again (`HOOK write-failed`). The root cause of the 2026-11-27 incident is still open: the stuck client was most likely a forwarded channel, and why it delivered its line and never closed is unknown.
- **Suggested action:** on the next stall, read the `HOOKSOCK read-timeout` lines (`peer=ssh` + `lines=1` confirms the forwarded-channel hypothesis) and find why the forward does not close. Then consider a total per-connection cap (a hook writes one line; e.g. 5 s wall-clock from accept), and decide whether remote-forwarded connections need their own lane (ordering is per session, so a per-session ordered handoff would keep the order guarantee).
- **Priority:** medium

## SURFACE-2026-11-27-QUALITY-PEER-TRY-CLONE-ON-EVERY-CONNECTION
- **Source:** feature-review-quality (hook-listener-read-timeout, MINOR)
- **Type:** tech-debt (doc overclaim)
- **Summary:** `accept_loop` calls `stream.try_clone()` on every accepted connection (an fd dup + close) although the peer is only needed on timeout, which contradicts `peer_info`'s "the hot path pays nothing".
- **Suggested action:** keep the `BufReader`, loop on `read_line`, and use `reader.get_ref()` at timeout.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-EINVAL-CALL-SITE-UNPINNED
- **Source:** feature-review-quality (hook-listener-read-timeout, MINOR)
- **Type:** test precision (machine pinned, caller not)
- **Summary:** The EINVAL test pins the `peer_already_closed` classifier, but deleting the `!peer_already_closed(&e)` check in `accept_loop` passes every test and brings back one stderr line per local hook event.
- **Suggested action:** extract the per-connection timeout setup into a function that returns whether to warn, and test that function, or accept the gap (stderr noise only).
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-THIRD-NOW-MS-HELPER
- **Source:** feature-review-quality (hook-listener-read-timeout, MINOR)
- **Type:** tech-debt (duplication)
- **Summary:** `status_log::now_ms` is a third copy beside `time_store::now_ms` (same clamp-to-0 contract, already `pub`) and `config_store::now_ms` (different fallback).
- **Suggested action:** reuse `time_store::now_ms`, or note why `status_log` keeps its own (a leaf module that should not depend on `time_store`).
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-STATUS-LOG-WRITER-LIST-STALE
- **Source:** feature-review-quality (hook-listener-read-timeout, MINOR)
- **Type:** doc drift
- **Summary:** The `status_log` module doc's "Concurrency-safe" bullet names the drain thread + register/deregister commands as the writers; the hook-listener thread is now a third.
- **Suggested action:** add the listener thread to that bullet.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-HOOKSOCK-LINES-COUNTS-GARBAGE
- **Source:** feature-review-quality (hook-listener-read-timeout, MINOR)
- **Type:** doc/semantics mismatch
- **Summary:** The `lines=` field of `HOOKSOCK read-timeout` counts every non-empty line, including ones that fail `parse_line`; the format doc calls them lines the connection "had already delivered".
- **Suggested action:** rename to "received" in the doc, or count only parsed lines.
- **Priority:** low

# paydown-2026-11-27-wp6-rust-small-correctness — 2026-11-27

*(feature-review-quality on ship commit `7f14181`, window `d26df84..7f14181`; drive_mode=autopilot. 0 CRITICAL, 1 MAJOR, 3 MINOR, all auto-backlogged; the MAJOR (§H doc drift) was resolved at this feature's finalize.)*

## SURFACE-2026-11-27-QUALITY-WP6-REMOTE-READ-ASSERT-WEAKER-THAN-ITS-COMMENT
- **Source:** feature-review-quality (paydown-2026-11-27 WP6, MINOR)
- **Type:** guard precision
- **Summary:** `remote_fs`'s `const _: () = assert!(REMOTE_READ_MAX_BYTES < CAPTURED_PIPE_MAX as u64)` says a read at the limit *plus its answer framing* must fit one exec's stdout, but it passes at 4 MiB − 1, where the `read:ok:<len>` line would overflow. Safe today (1 MiB headroom).
- **Suggested action:** assert with an explicit framing margin, or reword the comment to "strictly below".
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP6-CHECKRESULT-NAME-DOC-OMITS-ZSH-127
- **Source:** feature-review-quality (paydown-2026-11-27 WP6, MINOR)
- **Type:** doc precision
- **Summary:** `remote_cmd::preflight::CheckResult.name`'s doc says a check-script transport failure is named `script`, without the exception that a zsh exit 127 stays `tools` (pinned by `a_missing_zsh_is_named`).
- **Suggested action:** add the one clause.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP6-RENAME-LEFT-LONG-DOC-LINES
- **Source:** feature-review-quality (paydown-2026-11-27 WP6, MINOR)
- **Type:** style
- **Summary:** `subprocess::CAPTURED_PIPE_MAX`'s doc reads "an [`RunError::OutputTooLarge`]" (should be "a"), and the mechanical `MAX_OUTPUT` → `CAPTURED_PIPE_MAX` rename left over-long doc lines in `adjudicator/mod.rs`, `subprocess/captured.rs` (two), `remote_fs/mod.rs` and `remote_cmd/mod.rs` (rustfmt does not wrap comments).
- **Suggested action:** fix the article and rewrap those doc lines.
- **Priority:** low

# paydown-2026-11-27-wp8-workspace-notices — 2026-11-27

*(feature-review-quality on ship commit `53bac5a`, window `53bac5a^..53bac5a`; drive_mode=autopilot. 0 CRITICAL, 0 MAJOR, 7 MINOR, all auto-backlogged.)*

## SURFACE-2026-11-27-QUALITY-WP8-TOAST-STACK-GAPS-BLOCK-CLICKS
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** UX gap (new with the stack)
- **Summary:** `.workspace-inject-toasts` (`src/App.css`) is an absolutely positioned flex column sized to its WIDEST row. The empty area left of narrower rows, and the `gap` between rows, sits over the content beneath (usually the CC pane) and swallows clicks there while notices are showing. The old single toast had no such dead area.
- **Suggested action:** `pointer-events: none` on `.workspace-inject-toasts`, `pointer-events: auto` on `.workspace-inject-toast`. Verify live: a click in the gap reaches the pane (`document.elementFromPoint`).
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP8-OSC52-FAILURE-SINK-OPTIONAL
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** API shape
- **Summary:** `osc52.ts` → `registerOsc52` / `osc52Handler` / `macClipboardSink` take `onFailure` as OPTIONAL, and `sink` defaults to `writeMacClipboard` (no failure sink). A bare `registerOsc52(term)` brings the silent failed copy back. `XtermPane` passes the same callback twice (`registerOsc52(term, macClipboardSink(copyFailed), copyFailed)`). The same WP made `withheldNotice`'s `cause` required for this reason. Latent: the only production caller is pinned by `osc52Live`.
- **Suggested action:** make `onFailure` required and build the Mac sink inside `registerOsc52` (a test override stays possible through an options argument).
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP8-OSC52TEXT-TEST-ONLY-WRAPPER
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** dead-ish code
- **Summary:** `osc52.ts` → `osc52Text` is now a wrapper over `osc52Decode` with no production reader; only `osc52.test.ts` calls it.
- **Suggested action:** move the `osc52Text` tests onto `osc52Decode` and delete the wrapper.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP8-OPENTIMENOTICE-DUPLICATES-TOAST-TYPES
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** duplication
- **Summary:** `remoteHookWarning.ts` → `OpenTimeNotice` restates `kind: "error" | "info"` and `source?: "hook"` instead of importing `ToastKind` / `ToastSource` from `workspaceToasts.ts`, and `Workspace.tsx` spreads it straight into a `push` action.
- **Suggested action:** type it from the toast module (e.g. `Pick<Toast, "text" | "kind"> & { source?: "hook" }`).
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP8-FIRERUN-INJECT-WIDENED-TO-UNKNOWN
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** typing
- **Summary:** `autoResumeFire.ts` → `FireRun.inject` was widened to `Promise<unknown>` rather than `Promise<InjectRefusal | null>`, dropping the new typed refusal at that seam (a double may return anything).
- **Suggested action:** type it `Promise<InjectRefusal | null | void>` (the existing doubles return void) or migrate the doubles to return `null`.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP8-PROJECT-LABEL-SECOND-DERIVATION
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** duplication / doc precision
- **Summary:** `cc_session::remote::project_label`'s doc says it is "the project as its picker row names it", but the row shows the stored `display_name` (`config_store`'s `derive_display_name`), a separate derivation. Equal today; the doc asserts an equivalence nothing pins.
- **Suggested action:** read the row's stored `display_name` for the emit (or reuse `derive_display_name`), or reword the doc to "the remote path's last segment".
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP8-CLOSE-NOT-ENDED-MIRROR-WHOLE-FILE-CONTAINS
- **Source:** feature-review-quality (paydown-2026-11-27 WP8, MINOR)
- **Type:** guard precision
- **Summary:** `the_close_not_ended_event_matches_its_ts_mirror`'s new TS-side checks (`project: string;`, the `reason` union) are whole-file `contains`, not scoped to the `RemoteCloseNotEnded` declaration. They would still pass if the field moved to another interface in the file. Same pattern as the existing `projectPath` / `host` checks.
- **Suggested action:** slice the interface body (`export interface RemoteCloseNotEnded {` … `}`) and assert within it; mutation-prove by moving one field out.
- **Priority:** low

# paydown-2026-11-27-wp9-cc-session-shape — 2026-11-27

*(feature-review-quality on ship commit `ee37ae3`, window `ee37ae3^..ee37ae3`; drive_mode=autopilot. 0 CRITICAL, 0 MAJOR, 5 MINOR, all auto-backlogged.)*

## SURFACE-2026-11-27-QUALITY-WP9-DRIVE-MODE-WIRE-THIRD-COPY
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** duplication + inconsistent failure handling
- **Summary:** `cc_session::drive_mode_wire` is the third `DriveMode` → wire-string conversion, beside the inline `serde_json::to_string` in `cc_spawn_env` and the inline `to_value` chain in `announce` (`remote_cmd::drive_mode_of` is the inverse). They fail differently: `cc_spawn_env` logs a serialize failure (the WP8 M2.2 "say so, never drop silently" ruling), while `drive_mode_wire` returns `None` silently, which would record `Attach(Mode(m))` as "no mode".
- **Suggested action:** one `DriveMode::wire()` in `config_store` (via serde, so the set still has one copy), used by all three; keep the logging on failure. Pin it against `drive_mode_serializes_to_these_literal_strings`.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-ENV-DRIVE-MODE-LOOKUP-TWICE
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** duplication of two values that must agree
- **Summary:** `env.iter().find(|(k, _)| k == DRIVE_MODE_ENV)` is written in `record_remote_spawn` (the mode the start records locally) and in `RemoteCcSession::spawn_cc` (the mode put on the remote command line). The record must equal what the session runs under, but only identical code ties them together.
- **Suggested action:** one `env_drive_mode(&[(String, String)]) -> Option<&str>` helper used by both; extend the record test to assert the two agree.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-SPAWN-PARALLEL-TARGET-MATCHES
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** parallel derivation
- **Summary:** `SessionRegistry::spawn` opens with four sibling `match &target` blocks (admit, `remote_open`, `remote_transcript`, `remote_handle`) before the dispatch match. `RemoteExit` is also built from `RemoteSpawn` fields in two places (`SessionRegistry::spawn` and `remote.rs`).
- **Suggested action:** one `if let SpawnTarget::Remote(r)` that yields a small struct, or a `RemoteSpawn::exit_handle()`. Re-spell the caller guards that pin these `let` lines (`a_reconnect_spawn_attaches_…`, `remote_spawn_caller_admits_first_…`) in the same change.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-GUARD-FAILURE-MESSAGES-DUMP-BODY
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** guard precision (diagnostics)
- **Summary:** Several asserts re-spelled at WP9 in `profile_spawn_caller_orders_its_profile_decisions` and `remote_spawn_caller_admits_first_and_never_continues_from_local_transcripts` use `"{code}"` as their only message, so a red guard dumps the whole `SessionRegistry::spawn` body without naming the property that broke.
- **Suggested action:** a one-line property statement in front of each dump, as their neighbouring asserts already have.
- **Priority:** low

## SURFACE-2026-11-27-QUALITY-WP9-ARCH-SPAWNTARGET-PARENT-STALE
- **Source:** feature-review-quality (paydown-2026-11-27 WP9, MINOR)
- **Type:** doc drift
- **Summary:** `arch/remote-workspaces.md` §C: WP9's new "As built" sub-bullet sits under a parent that still reads `SpawnTarget::{Local { cwd }, Remote { target }}`, while the real shape is `Local` / `Remote(Box<RemoteSpawn>)`. A reader sees two spellings one line apart.
- **Suggested action:** correct the parent line to the as-built shape (or mark it as the design-time sketch). Doc-only.
- **Priority:** low

# paydown-2026-11-27-wp10-remote-link-lifecycle — 2026-11-27

*(feature-review-quality on ship commit `226f863`, window `226f863^..226f863`; drive_mode=autopilot. 0 CRITICAL, 0 MAJOR, 6 MINOR, all auto-backlogged.)*

## SURFACE-2026-11-27-QUALITY-WP10-STATUS-FUNNEL-GUARD-BLIND-SPOTS
- **Source:** feature-review-quality (paydown-2026-11-27 WP10, MINOR)
- **Location:** src-tauri/src/status_broadcaster/commands.rs: `every_status_emit_is_settled`
- **Finding:** The site count matches only `emit(STATUS_EVENT,`-shaped forms, so `emit_to(<target>, STATUS_EVENT, …)`, `emit_filter`, and UFCS `Emitter::emit(&app, STATUS_EVENT, …)` would bypass it. The "inside a settle" check is the text since the previous `;`, so `if emit_settled(…).is_err() { emit_raw(&app, u) }` passes.
- **Suggested action:** Add the `emit_to(`/`emit_filter(`/`Emitter::emit(` forms to the crate-wide count; tighten the use check to "is an argument of the `emit_settled(`/`apply_link_edge(` call" (e.g. the closure `|u|emit_raw(&app,u)` as the third argument). Mutation-prove each form alone.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-11-27-QUALITY-WP10-FORGET-MASTER-WINDOW-UNDOCUMENTED
- **Source:** feature-review-quality (paydown-2026-11-27 WP10, MINOR)
- **Location:** src-tauri/src/remote_link/mod.rs: `forget_master`, `run_worker`, `SshMaster::try_exit`
- **Finding:** `forget_master` runs after `try_exit` has already reaped the child (plus a 50 ms stderr sleep) and after the up-timeout `kill` reaped it, so a `halt()` in that window can still `killpg` a freed pid. The ship commit message says "as soon as a master exits", which overstates it.
- **Suggested action:** Document the residual window at `forget_master` (or publish/clear the pid inside the `Master` impl around its reap if it ever matters). No behaviour change needed.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-11-27-QUALITY-WP10-ORPHANED-MASTERS-DOC-SAYS-DIRECTLY-UNDER
- **Source:** feature-review-quality (paydown-2026-11-27 WP10, MINOR)
- **Location:** src-tauri/src/remote_link/mod.rs: `orphaned_masters` doc
- **Finding:** The doc says `-S` names a path "directly under `ssh_dir/`", but `cmd.contains(&needle)` accepts any depth (`ssh/sub/x`). It affects only the doc: real ControlPaths are one level deep.
- **Suggested action:** Reword to "under `ssh_dir/`", or match exactly one path component after the needle (then add a `ssh/sub/x` near-miss and mutation-prove it).
- **Priority:** low
- **Status:** pending

## SURFACE-2026-11-27-QUALITY-WP10-DRAIN-LOOP-SECOND-TRY-STATE
- **Source:** feature-review-quality (paydown-2026-11-27 WP10, MINOR)
- **Location:** src-tauri/src/status_broadcaster/commands.rs: `drain_loop` emit block
- **Finding:** The emit block calls `app.try_state::<SharedRegistry>()` a second time. That branch is unreachable (the first lookup succeeded), and if it were hit it would drop the update silently, unlike the first lookup's explicit "dropping event" log.
- **Suggested action:** Lift the registry handle out of the first block and reuse it for `emit_settled`.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-11-27-QUALITY-WP10-LINK-EDGE-EMIT-IGNORES-FAILURE
- **Source:** feature-review-quality (paydown-2026-11-27 WP10, MINOR)
- **Location:** src-tauri/src/status_broadcaster/mod.rs: `apply_link_edge`
- **Finding:** The unit-returning `emit` is wrapped to `Ok(())` and the result is `.ok()`'d, so the link-edge path never stops on a failed emit while the drain/promote/clear paths do. It is benign (a failed emit leaves the registry unchanged, so the re-read matches), but asymmetric.
- **Suggested action:** Make `apply_link_edge`'s `emit` (the `LinkEdgeSink` body) return `Result<(), String>` and pass `emit_raw` straight through.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-11-27-QUALITY-WP10-FUNNEL-GUARD-ABOVE-USE-LINES
- **Source:** feature-review-quality (paydown-2026-11-27 WP10, MINOR)
- **Location:** src-tauri/src/status_broadcaster/commands.rs: `mod tests`
- **Finding:** `every_status_emit_is_settled` sits above `use super::*;` and the module's other `use` lines (cosmetic).
- **Suggested action:** Move it below the `use` block.
- **Priority:** low
- **Status:** pending

# m19-wp3-agy-session — 2026-12-02

*(feature-review-quality on ship commit `92aea81`, window `92aea81^..92aea81`; drive_mode=autopilot. 0 CRITICAL, 1 MAJOR, 5 MINOR, all auto-backlogged; the WIP-tree MINOR was fixed in place before finalize.)*

## SURFACE-2026-12-02-QUALITY-CONTINUE-RULE-DUPLICATED-IN-ANNOUNCE
- **Source:** feature-review-quality (M19 WP3, MAJOR)
- **Type:** tech-debt (duplicated rule; unenforced label/argv agreement)
- **Summary:** "A conversation-id agent's continue arm needs an exact key" is decided twice: in `cc_session::resolve_agent_resume` (spawn) and as a separate `match agent.cli().resume` in `announce::announce_actions_with`. The two read home from different sources (`app.path().home_dir()` vs `std::env::var_os("HOME")`), and the agy announce tests inject `has_conversation`, so nothing ties the label to what the click decides. The binding `unclean` there now means "the continue arm is earned", not "the flag is set".
- **Context:** arch §D promises "the label never promises a resume the click would not perform"; today that rests on two hand-synced copies. A third agent or any change to the resume rule must edit both, and nothing fails if only one is edited.
- **Suggested action:** One shared predicate in `cc_session` (e.g. `continue_arm_available(agent, flag_set, home, project)`) that both `spawn`'s resume step and `announce_actions_with` call, with ONE home source; rename the announce binding (`continue_signal`). Pair with `SURFACE-2026-12-02-ANNOUNCE-NO-STAT-PROPERTY-UNTESTED` (same function).
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-SPAWN-RE-RESOLVES-HOME-AND-DATA-DIR
- **Source:** feature-review-quality (M19 WP3, MINOR)
- **Type:** tech-debt (duplication in a long function)
- **Summary:** `SessionRegistry::spawn` resolves `home` once for the conversation lookup but the adjacent transcript closure calls `app.path().home_dir()` again; `app_data_dir()` is read twice (agent resolution, then `data_dir`). `spawn` is ~260 lines with a 25-line inline closure.
- **Suggested action:** Reuse `home` / `data_dir`; lift the transcript closure into a named helper. Mind the dense-text caller guards that pin `spawn`'s call text.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-RUNTIMES-PRIOR-BULLETS-PER-RUN
- **Source:** feature-review-quality (M19 WP3, MINOR)
- **Type:** doc drift (schema)
- **Summary:** WP3 added 9 `**Prior:**` bullets to `runtimes.md` → `## pnpm verify:auto`, one per run; the file's own header says ONE bullet per feature/WP and exactly one `**Use timeout:**` / `**History:**` per command. The pattern pre-dates WP3 (89 lines).
- **Suggested action:** Collapse WP3's bullets to one; consider a one-time sweep of the entry back to its documented schema.
- **Priority:** low
- **Status:** pending

# m19-wp4-agy-surfaces-picker — 2026-12-02

## SURFACE-2026-12-02-QUALITY-AGENT-SWITCH-DROPS-RESTORE-ANNOUNCEMENT
- **Source:** feature-review-quality (M19 WP4, MAJOR)
- **Type:** bug
- **Summary:** `ProjectPicker`'s `handleAgentCommitted` drops the row's WHOLE announce-map entry on any agent change (`withoutAnnouncement`). Only the flag-based `continue` is retired by the backend (`apply_project_agent` clears the unclean flag); a `restore` announcement comes from `.session.md`, which the switch leaves in place. Claude → agy → Claude within one picker mount loses the `↻ restore` label, and the next open fires NO `/session-restore` (`handleOpenRecent` derives the action from `announceMap`) until the picker remounts.
- **Context:** A silently missed auto-resume, the failure direction the resume code guards against. Introduced by the P2.verify-human.6 fix ("the ↻ continue state should just be reset and gone") being wider than the flag-clear it mirrors.
- **Suggested action:** drop only a `continue` entry (or re-read `picker_announce_actions` for the row after the commit), with a live picker test: a row announced `restore`, switched away and back, still opens with the `/session-restore` inject.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-UNKNOWN-AGENT-REVERSAL-STALE-COMMENTS
- **Source:** feature-review-quality (M19 WP4, MAJOR)
- **Type:** tech-debt (docs in code)
- **Summary:** Comments still state the WP2/WP3 unknown-agent REFUSAL that WP4 reversed (unknown → Claude Code): `src/state/workspace.ts` (⚠️ block: "The picker refuses to open a row whose stored agent is unknown"), `src/state/workflowApplicable.ts` ("an unknown stored value" as an `undefined` source), `ProjectModelCell.tsx` ("`undefined` = unknown → closed"), `announce_actions_with`'s doc ("an UNKNOWN stored agent announces nothing"), and `apply_project_agent`'s doc ("A previously UNKNOWN stored value counts as a change", now false: `read_project_agent` reads it as Claude, so setting Claude does not clear the flag).
- **Context:** The WP's post-reversal sweep grepped identifiers, not the retracted claim in prose; in this repo comments carry the invariants (`doc-correction-scope-list-is-a-floor`).
- **Suggested action:** grep the retracted claim repo-wide ("unknown" + "refus"/"agent") and rewrite each; decide whether an unknown→Claude switch SHOULD clear the flag (then make `apply_project_agent` compare the raw stored string) or fix the doc.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-SURFACES-CAPS-MAPPING-LOSSY
- **Source:** feature-review-quality (M19 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** `workspaceSurfaces` maps caps to surfaces lossily (`caps.supervisor && caps.turnMarkers ? LOCAL : AGY`) and names the basic-tier set after one agent. Derive `{ ...LOCAL, supervisor: caps.supervisor, turnJump: caps.turnMarkers }` and call the `undefined` fallback `BASIC_TIER`.
- **Context:** A third agent with only one of the two caps would silently lose the other surface.
- **Suggested action:** as above, with the `workspaceSurfaces.test.ts` rows per cap.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-CORE-PASSER-GUARD-EXCLUDES-AUTORESUMEFIRE
- **Source:** feature-review-quality (M19 WP4, MINOR)
- **Type:** gap (guard precision)
- **Summary:** `injectionFunnelGuard`'s `corePassers()` excludes the whole of `autoResumeFire.ts` because the `InjectPurpose` type spells `"core"`; a future `injectCommand(..., "core")` in that module (the auto-resume fire's home) would pass the guard.
- **Suggested action:** strip the type declaration before matching instead of excluding the file; mutation-prove with a planted `"core"` call there.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-TRANSCRIPT-GATE-COMMENT-CONTRADICTS
- **Source:** feature-review-quality (M19 WP4, MINOR)
- **Type:** tech-debt (docs in code)
- **Summary:** `transcript_tail`'s call-site comment says withholding is "the binding failure direction here", while `session_supervisable` deliberately returns `true` (reads) for no id / unknown id / a poisoned lock.
- **Suggested action:** reword the call-site comment to the documented rule (only a KNOWN capless agent withholds).
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-SWITCH-LOSSES-COMPUTED-TWICE
- **Source:** feature-review-quality (M19 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** `ProjectModelCell` computes `agentSwitchLosses` in the select's `onChange` (to decide) and again when the modal renders; the dialog's text could in principle differ from the decision that opened it.
- **Suggested action:** hold `{ to, losses }` in `pendingSwitch`.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-RIGHTPANEL-SURFACES-UNDEFINED-AGENT
- **Source:** feature-review-quality (M19 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** `RightPanelHost` calls `workspaceSurfaces(projectPath, undefined).fsWatch` although it holds `workspaceAgent`; harmless today (fsWatch is agent-independent) but blurs the "pass `undefined` only when no agent is held" rule.
- **Suggested action:** pass `workspaceAgent`.
- **Priority:** low
- **Status:** pending

# m19-wp5-agy-status-backend — 2026-12-02

## SURFACE-2026-12-02-QUALITY-AGENT-TAG-VALIDATED-PER-CONSUMER
- **Source:** feature-review-quality (M19 WP5, MAJOR)
- **Type:** tech-debt (structural)
- **Summary:** `HookEvent.agent` stays a raw `Option<String>`, and "an unknown tag is dropped everywhere" is re-enforced at four consumers: `event_to_state` (the `?`), `status_broadcaster::resolve_event`, `has_turn_markers`, and `TimeStore::write_gated`. A doc comment ("read ONLY through `agent::event_agent`") is the only link between them, so a fifth `HookEvent` consumer gets the unvalidated string and must remember the check.
- **Context:** The exact "correct mechanism behind a caller that does not honor it" shape the `agent/` module header names as this repo's recurring defect. Behaviour today is correct and tested per consumer (mutation-proven each); this is future-reader cost.
- **Suggested action:** parse the tag once at the wire boundary (a typed tri-state, e.g. `HookAgent::{Known(Agent), Unknown}` via a custom deserializer, or a single `HookEvent::agent()` accessor with the field private), so a forgotten check is a type error. Keep the four existing tests as the regression net.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-WP5-TEST-CALLSITE-CHURN
- **Source:** feature-review-quality (M19 WP5, MINOR)
- **Type:** tech-debt (readability)
- **Summary:** 84 test call sites in `status_broadcaster/mod.rs` spell `crate::agent::Agent::Claude` though `Agent` is in scope via `use super::*` (newer tests write `Agent::Agy`); rustfmt turned many one-line `register`/`resolve` calls into 4–5-line blocks, ~800 lines of churn.
- **Suggested action:** shorten to `Agent::Claude` (a mechanical `perl -pi` in the test module only), or add a `register_cc(reg, path, id)` test helper; prove the rewrite by re-running `cargo test` and a token diff.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-IS-NONE-OR-RAISES-MSRV
- **Source:** feature-review-quality (M19 WP5, MINOR)
- **Type:** tech-debt (toolchain)
- **Summary:** `table_event_to_state` uses `Option::is_none_or` (stable since Rust 1.82); CLAUDE.md's prerequisite says "Rust (stable, ≥1.77)" and `Cargo.toml` declares no `rust-version`. (It replaced `map_or(true, …)` because clippy's `unnecessary_map_or` fails `-D warnings` on the current toolchain.)
- **Suggested action:** raise the documented prerequisite to ≥1.82 (and optionally set `rust-version`), rather than reverting to the form clippy rejects.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-02-QUALITY-ARCH-SUPERSEDED-LINE-KEPT
- **Source:** feature-review-quality (M19 WP5, MINOR)
- **Type:** tech-debt (docs)
- **Summary:** `arch/time-analytics.md` (M19 section) and `arch/agent-clis.md` §F keep the superseded design sentence ("drops every hook line that carries an `agent` field") with an inline "superseded" note, rather than rewriting it; a grep for the rule finds the wrong statement first in the as-built authority.
- **Suggested action:** rewrite both sentences to the as-built cap rule ("refuses a line whose agent lacks `time_analytics`; an explicit `claude` tag is recorded"), at the next `/product-finalize` resync at the latest.
- **Priority:** low
- **Status:** pending

# m19-wp6-agy-hooks-install — 2026-12-03

## SURFACE-2026-12-03-QUALITY-HOOK-INSTALL-ERROR-HAS-NO-SUBSCRIBER
- **Source:** feature-review-quality (M19 WP6, MAJOR)
- **Type:** gap (failure surface)
- **Summary:** `hook_install::commands::install_agent_hooks_on_launch` (and, since M3, `install_on_launch` in `lib.rs`) report failures with `eprintln!` plus `emit("hook-install-error", …)`, documented as "never swallowed". But no frontend code subscribes to `hook-install-error` (`grep -rln 'hook-install-error' src` → 0), the emit can fire from the setup worker before any webview listener exists, and an installed `.app`'s stderr reaches nobody.
- **Context:** WP6 adds a likelier failure: the user owns `~/.gemini/config/hooks.json`, so a malformed file (refused, correctly) leaves the `agy` dot dark with no visible cause. The CLAUDE.md rule "silence from a component whose success is invisible is not evidence it works" applies.
- **Suggested action:** either add a subscriber (a toast, buffered so a pre-listener emit isn't lost, e.g. a managed "last install errors" state the frontend reads on mount) or reword the docs to say stderr / `status-channel.log` is the only surface, and write the failure into `status-channel.log` so a dot investigation finds it. A test that a refused install leaves a reader-visible record.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-03-QUALITY-AGY-HOOK-HEADER-NAMES-A-GHOST-MODULE
- **Source:** feature-review-quality (M19 WP6, MINOR)
- **Type:** tech-debt (doc)
- **Summary:** `src-tauri/resources/claudesk-agy-hook.pl`'s header says "Registered by `hook_install::agy`"; the module is `hook_install::named_entry` (the merge) plus `hook_install::commands::install_agent_hooks` (the wiring). The name was a plan-time name, renamed at Phase 3 build (recorded deviation).
- **Context:** a stale pointer in the file that documents the R-9 safety contract.
- **Suggested action:** fix the header line; grep the repo for any other `hook_install::agy` mention (the WIP's plan text is archival).
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-03-QUALITY-NAMED-ENTRY-DUPLICATE-CHECK-ONLY-FIRST
- **Source:** feature-review-quality (M19 WP6, MINOR)
- **Type:** tech-debt (invariant wording vs code)
- **Summary:** `NamedRoot::merge` refuses OUR name holding a non-object only at its FIRST occurrence; later duplicate keys of our name are folded away whatever they hold (`{"claudesk": {}, "claudesk": "on"}` silently drops `"on"`). The module doc's invariant reads as covering every occurrence.
- **Context:** duplicates of our key can only come from a hand edit; folding them is the intended self-heal, so the question is wording, or refusing any non-object occurrence.
- **Suggested action:** either check every position (and add the case to test (iv)) or reword the invariant to "the first occurrence".
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-03-QUALITY-NAMED-ENTRY-RMW-RACE-UNDOCUMENTED
- **Source:** feature-review-quality (M19 WP6, MINOR)
- **Type:** tech-debt (concurrency doc)
- **Summary:** `named_entry::install`'s read-modify-write has no lock. The per-identity temp name (added at Phase 3 verify-self) stops dev and prod clobbering one temp, but two launches at the same moment can each read the old root, and the later rename drops the earlier identity's new entry until that identity relaunches. A rewrite also resets the file mode to the umask default.
- **Context:** dev + prod side by side is a stated dogfooding setup; the window is milliseconds and a relaunch self-heals.
- **Suggested action:** say so in `write_root`'s doc (or add an advisory `flock` on a sidecar), and preserve the existing file's mode on rewrite.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-03-QUALITY-TWO-AGY-SOCKET-HARNESSES
- **Source:** feature-review-quality (M19 WP6, MINOR)
- **Type:** tech-debt (test duplication)
- **Summary:** `status_broadcaster` tests' `real_agy_hook_line` is a second, simpler socket-capture harness (single accept, no read timeout, a wake-connect to unblock `accept`) beside `tests/agy_hook_pl_output.rs`'s `Listener` (records every connection, handles the macOS `setsockopt` EINVAL on a peer-closed stream).
- **Context:** a fix to one won't reach the other (the EINVAL fix landed only in `Listener`).
- **Suggested action:** share one harness (a `test_support` helper both can reach), or note the difference in both.
- **Priority:** low
- **Status:** pending

# m20-wp2-new-project-sheet — 2026-12-04

## SURFACE-2026-12-04-QUALITY-SHEET-ROUTES-ON-PRE-LOAD-RECENTS
- **Source:** feature-review-quality (M20 WP2, MINOR)
- **Type:** tech-debt (UX edge)
- **Summary:** `handleOpenFolder`'s "is it listed?" check reads `recents`, which is `[]` until the mount-time `prune_missing_projects` + `list_projects` resolve, and Open Folder… is enabled meanwhile. Picking an already-listed folder in that window shows the sheet; the operator's choices are then silently dropped (the backend only touches the row, by the §S.2 insert-only design) and the workspace opens with the RECORD's agent.
- **Context:** the design is right (stale `recents` must never reset a row); the cost is a silently ignored choice with no feedback. A tiny window in practice (the picker's first IPC round trip).
- **Suggested action:** disable Open Folder… until the first list load lands, or toast when the returned record does not reflect the sent `initial` (the row was already listed).
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-04-QUALITY-AGENT-TIER-GUARD-REPINS-SUBJECT-TOTAL
- **Source:** feature-review-quality (M20 WP2, MINOR)
- **Type:** tech-debt (test)
- **Summary:** `agentTierGuard.test.tsx` "still 6 arms / 12 subjects" re-pins the OFF-guard's TOTAL subject count (`toHaveLength(12)`), duplicating `offInvariantGuard`'s own `toBe(12)`. Every future arm-subject addition must edit both (WP2's first verify-auto run failed on exactly this, unplanned).
- **Context:** its real intent is "no M19 agent-tier surface became a subject, and still 6 arms".
- **Suggested action:** assert the intent directly (no subject name is agent-tier; the arm set is exactly 1–6) and drop the hard-coded total.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-04-QUALITY-OPEN-FOLDER-GUARDS-KEYED-ON-LOCAL-NAME
- **Source:** feature-review-quality (M20 WP2, MINOR)
- **Type:** tech-debt (test)
- **Summary:** `announceRow.test.ts`'s two Open Folder… source guards match `/onOpen\(picked,…/`, so `addAndOpen` keeps its parameter named `picked` only to satisfy them: a guard keyed on a local identifier name.
- **Context:** the behavior they protect (the Open Folder… door is `"no-fire"` with a `null` action) is now asserted behaviorally on live mounts (`pickerOpenFolderLive.test.tsx`, `pickerNewProjectSheetLive.test.tsx`).
- **Suggested action:** retire the two regex guards (after confirming the live tests fail on each mutant they covered) or re-key them on something rename-proof.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-04-QUALITY-SHEET-ARIA-MODAL-WITHOUT-FOCUS-TRAP
- **Source:** feature-review-quality (M20 WP2, MINOR)
- **Type:** tech-debt (a11y / keyboard)
- **Summary:** `NewProjectSheet` declares `aria-modal="true"` but does not trap focus: Tab leaves the sheet into the picker behind the backdrop, where keys skip the layer's `stopPropagation` (Enter on a row could open a project with the sheet pending; Esc in the "+" overlay would close overlay and sheet together).
- **Context:** outcomes are benign (the picker unmounts, nothing is written), and `ConfirmModal` shares the gap, so it is an existing pattern, but the `aria-modal` claim is not honored.
- **Suggested action:** a small shared focus-trap for the portaled dialogs (sheet + `ConfirmModal`), or `inert` on the picker while a sheet is open (⚠️ jsdom does not enforce `inert`: verify live).
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-04-QUALITY-DRIVE-MODE-SELECT-OPTIONS-TRIPLICATED
- **Source:** feature-review-quality (M20 WP2, MINOR)
- **Type:** tech-debt (duplication)
- **Summary:** the drive-mode `<select>` option markup (unset placeholder + `DRIVE_MODES.map`) now exists three times (`ProjectModelCell.tsx`, `Workspace.tsx`, `NewProjectSheet.tsx`), the profile options (default label + listed names) twice.
- **Context:** the vocabulary is shared constants already; only the option markup is copied, so drift risk is in labels/ordering.
- **Suggested action:** a tiny `<DriveModeOptions />` (and `<ProfileOptions />`) component the three surfaces render inside their own `<select>`.
- **Priority:** low
- **Status:** pending

# m21-wp2-link-backend-core — 2026-12-18

## SURFACE-2026-12-18-QUALITY-WP2-RUSTLS-TLS12-FEATURE-VS-COMMENT
- **Source:** feature-review-quality (M21 WP2, MINOR)
- **Type:** tech-debt
- **Summary:** `Cargo.toml` enables rustls `tls12` under a comment saying "TLS 1.3 only".
- **Context:** The manifest contradicts its own comment (the server config is TLS 1.3 only; the feature is needed by the test client's TLS 1.2 refusal case and possibly reqwest's unification).
- **Suggested action:** Say why in the comment, or move the TLS 1.2 test dependency so the feature can drop.
- **Priority:** low
- **Status:** pending

# m21-wp4-input-commands — 2026-12-19

## SURFACE-2026-12-19-QUALITY-WP4-NO-BLOCK-GUARD-RENAME-NOT-LEDGERED
- **Source:** feature-review-quality (M21 WP4, MAJOR)
- **Type:** tech-debt
- **Summary:** `window.rs` `pause` uses `tokio::time::sleep_until` only so `sync_commands_do_not_block.rs`'s final-name match does not flag `profile_create`/`profile_adopt` through the shared name `install`.
- **Context:** The workaround bypasses the guard's documented remedy (a `LEDGER` entry with a reason); the next async `sleep` behind a shared name will hit the same false positive.
- **Suggested action:** Record the async-`sleep` false positive in the guard's "What this does NOT cover" list (or exempt `tokio::time::sleep` by path), then let `window.rs` use plain `tokio::time::sleep`.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-SEND-PROMPT-SECOND-BLANK-CHECK
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** PromptPanel's companion `sendPrompt` repeats `planSend`'s blank check (the file's own comment puts the blank check in `planSend`).
- **Context:** Two predicates for one rule can drift.
- **Suggested action:** Derive the empty-draft words from `send`'s `null` result instead.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-RESTORE-COMMAND-TWO-CONSTANTS
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** The phone's restore fires `RESTORE_COMMAND` (`recycleSession.ts`); the button fires `SKILL_BUTTONS`' `btn.command`.
- **Context:** Same function, two string sources.
- **Suggested action:** Export one restore constant used by both.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-NAMED-KEYS-THREE-LISTS
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** The named-key set lives in `promptEdits.ts` (inline), `keyBytes.ts` `VT_KEYS` and Rust's `NAMED_KEYS`.
- **Context:** A new key needs three edits.
- **Suggested action:** Share one TS constant; a test pinning TS against the Rust list.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-ERRORCODE-FROM-WIRE-UNTESTED
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** `ErrorCode::from_wire` is a hand table beside serde's snake_case names, with no round-trip test.
- **Context:** A new variant missing from it silently becomes `internal`.
- **Suggested action:** Derive `Deserialize` or add a serialize→`from_wire` round-trip test over every variant.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-TOKEN-TOO-LONG-WORDS
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** A text token over 8 characters is refused with `TOO_MANY_KEYS` ("Too many keys in one call…").
- **Context:** The words describe the other limit.
- **Suggested action:** A separate message for an over-long token.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-PLACEHOLDER-ACTIVATE-READS-OK
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** `ControllerOptions::production`'s placeholder `activate` answers `Ok(())`; `request_emit`'s placeholder fails.
- **Context:** A missing `install` override would report a no-op as done.
- **Suggested action:** Make the placeholder answer `internal`.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-19-QUALITY-WP4-PHONE-INPUT-COUNTS-AS-KEYSTROKES
- **Source:** feature-review-quality (M21 WP4, MINOR)
- **Type:** tech-debt
- **Summary:** Phone keys and wheel ticks go through `cc_inject`, which records keystroke activity by byte count (a 500-line scroll ≈ 6 KB).
- **Context:** Time analytics may read phone scrolling as heavy typing.
- **Suggested action:** Decide deliberately: a `cc_inject` flag to skip activity for companion bytes, or accept and document.
- **Priority:** low
- **Status:** pending

# m21-wp5-trusted-wifi — 2026-12-21

## SURFACE-2026-12-21-QUALITY-WP5-TRUSTED-NETWORK-RULES-OPEN-CODED
- **Source:** feature-review-quality (M21 WP5, MAJOR)
- **Type:** tech-debt
- **Summary:** The trusted-network registry is open-coded across `controller.rs`: the row lookup by `gateway_mac_sha256 == id` is written separately in ~7 functions, and the `temp_trust` ("trust until I leave") lifecycle is ended by hand in 5 sites (`set_enabled`, `tick_with`, `network_trust`, `network_label`, `network_forget`), with only a field doc listing those exits.
- **Context:** "The Wi-Fi listener binds only while the current network is trusted" is the WP's security-relevant rule, today the OR of two sources kept in step by hand; a new operator action that forgets one exit silently leaves a trust in place. The controller's production half is ~1,100 lines and also owns the listener lifecycle.
- **Suggested action:** Extract a small pure `networks` module (stored rows + temporary trust; `is_trusted(current)`, `on_network_change`, `trust`/`label`/`forget`/`trust_until_leave`), table-tested without the TLS rig; the controller calls it.
- **Priority:** medium
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-STALE-ROUTE-ARP-COMMENTS
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** tech-debt
- **Summary:** Three ⚠️ comments (controller.rs `tick`, `read_network`; commands.rs poll) still say the poll "spawns `route` / `arp`"; it spawns `/usr/sbin/scutil` (net.rs: "configd, NEVER the ARP table").
- **Context:** A stale ruling-style comment points the next reader back at the approach this WP rejected.
- **Suggested action:** Say `scutil` in all three.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-PUBLISH-DOC-ON-WRONG-COMMAND
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** tech-debt
- **Summary:** The new network commands were inserted between `companion_publish`'s doc comment and its fn, so that doc now attaches to `companion_network_trust`.
- **Context:** rustdoc merges two docs onto the wrong command.
- **Suggested action:** Move the `companion_publish` doc back above its fn.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-SCUTIL-NO-TIMEOUT-STALLS-POLL
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** tech-debt
- **Summary:** `scutil_show` has no timeout and the poll awaits each tick, so a stuck scutil/configd stalls pairing-code expiry, the keychain retry and the tailnet follow too; `refresh_network_soon` can also apply a reading out of order with the periodic tick (self-corrects in 5 s).
- **Context:** One stuck external process freezes unrelated link maintenance.
- **Suggested action:** Bound the scutil call (a kill after ~2 s), or read the network on its own task separate from the maintenance tick.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-LOG-CAPTURE-SERIAL-IN-WRONG-MODULE
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** tech-debt
- **Summary:** `LOG_CAPTURE_SERIAL` lives in controller.rs's tests, but the need comes from `log::capture()`'s global sink.
- **Context:** A capture test elsewhere will not know about the lock and can wipe another test's lines.
- **Suggested action:** Hold the serialization inside `CaptureGuard` (log.rs).
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-LABEL-CAP-DUPLICATED
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** tech-debt
- **Summary:** The sheet's `maxLength={64}` repeats Rust's `NETWORK_LABEL_MAX_CHARS` (and counts UTF-16 units vs chars).
- **Context:** Copies can drift; Rust's cap is the real one.
- **Suggested action:** Drop the UI copy or derive it from one shared constant.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-OFFLINE-FIRST-OPEN-NOT-LISTENING
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** bug (rough edge)
- **Summary:** Opening the sheet with the link OFF runs the bind decision before the network is read (`refresh_network_soon` runs after), so on the offline path (no tailnet, a saved trusted network) the first `pairing_open` fails "not listening" and the auto-open latch has fired; the operator clicks New code once the Wi-Fi listener comes up.
- **Context:** A rough edge on exactly the path WP5 adds.
- **Suggested action:** Read the network synchronously on a blocking worker BEFORE the bind in the off→on path (an async `pairing_open`), or let the sheet retry the auto-open once when `listening` turns true.
- **Priority:** low
- **Status:** pending

## SURFACE-2026-12-21-QUALITY-WP5-NETWORKS-SECTION-INLINE-JSX
- **Source:** feature-review-quality (M21 WP5, MINOR)
- **Type:** tech-debt
- **Summary:** The Trusted networks section is ~155 lines of inline JSX in `PhoneSheet.tsx`, with three similar row shapes.
- **Context:** Its model is already pure (`phoneSheetModel.ts`); a `NetworksSection` subcomponent keeps the sheet readable as later WPs add to it.
- **Suggested action:** Extract `NetworksSection`.
- **Priority:** low
- **Status:** pending
