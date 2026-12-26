# Memory Index

## Operator preferences

- [Labelling pass shape](feedback-operator-labelling-pass-shape.md) — Keyboard card reviewer, two blind readers, sample-then-contested; never a text sheet.
- ["All good" is the verdict](feedback-operator-all-good-is-the-verdict.md) — Record it; never re-interrogate on ambiguous logs, re-check with own captures; they dogfood rather than click through acceptance rounds (WAIVED, never PASS).

## Verification method & instrument traps

- [Circular detector score](detector-scored-against-its-own-table-is-circular.md) — Scored against its own policy table it gets 1.000 by identity; use an independent signal.
- [Skills are mccc symlinks](installed-skills-are-symlinks-into-the-mccc-repo.md) — Editing `~/.claude/skills/` dirties the mccc repo; `cp -RL`, check its status.
- [No git checkout restores](git-checkout-no-ops-on-untracked-file.md) — Restore mutants by `cp` aside + `shasum`, `|| exit` if the aside copy fails; never pipe the run into `head`.
- [Redaction: check what remains](verify-redaction-by-what-remains.md) — Ask what is STILL unredacted across the whole artifact, not field by field.
- [Mutation landed?](verify-the-mutation-landed.md) — Confirm the mutant changed EXECUTABLE code, only that line (a whole-file substitution can rewrite a source guard's expected string too); require a `Tests N` line per run AND a GREEN subject before mutating; a bundle mutant is proven by vite's content hash, not a minified grep.
- [Dictated wrapper is ours](prompt-panel-dictated-wrapper-is-claudesks.md) — The Prompt panel's default-on toggle wraps sends; check the sender before blaming the receiving CLI.
- [projects.json re-sorted](projects-json-resorted-on-every-launch.md) — Every launch rewrites it; compare row sets, never a shasum across a launch.
- [Live app may run a mutant](live-dev-app-may-run-a-mutant.md) — `tauri:dev` rebuilds from a Rust mutant; check PID start + binary mtime.
- [Equivalent mutant](behavioral-test-can-still-be-an-equivalent-mutant.md) — Both paths give identical observables; find the discriminating input.
- [Closed vs silent](closed-vs-silent-connection-assertion.md) — A close assertion must tell EOF from a read timeout; "no message" for both passes when nothing closes.
- [Kill before the fork](signal-test-kill-can-land-before-the-fork.md) — A kill on the sentinel line can precede the child: delay it inside the step; zsh resets an ignored trap in `( … )`.
- [React 19 unmount setState silent](react19-unmounted-setstate-is-silent.md) — A console.error spy is a false green; assert no work starts after unmount.
- [React Compiler between hooks](react-compiler-skips-on-computation-between-hooks.md) — A plain `const` between hook calls skips the whole component; errors blame unrelated callbacks.
- [End state already reached](end-state-already-reached-by-a-sibling-mechanism.md) — Another mechanism produced it earlier in the scenario; undo it just before the step under test, and always try the "delete the feature" mutant.
- [Unreachable mutant line](mutant-survives-because-its-line-never-executes.md) — A gate short-circuits above it; check the arm is reachable first.
- [Caller guard for plan*](extracted-machine-needs-a-live-caller-guard.md) — A pure module's tests can't see it has no callers; guard each exported `plan*`.
- [jsdom whole-app boot](whole-app-jsdom-boot-via-tauri-mockipc.md) — Real `main.tsx` via `mockIPC` + `shouldMockEvents` + `mockWindows` (`appBoot.test.tsx`); a document Esc does NOT close Settings there.
- [mockIPC listen is sync](mockipc-listen-registers-synchronously.md) — A subscribe-then-query race can't occur; wrap the invoke and hold back the `listen` replies.
- [XtermPane under jsdom](real-xtermpane-mounts-under-jsdom.md) — Fake `@xterm/*`, ResizeObserver, rAF; `useRealTimers()` before teardown.
- [Await teardownLive in a loop](jsdom-teardownlive-must-be-awaited-in-a-loop.md) — Async; un-awaited, a portaled sheet from the last mount stays in `<body>` and later queries find it.
- [jsdom listener throws](jsdom-listener-throw-is-silent-in-vitest.md) — Swallowed, test stays green; tap `window` `error`.
- [Vitest console silence](vitest-console-log-silent-on-passing-tests.md) — No console output on a passing test (stderr.write shows); silence is not a negative.
- [Widened param hides](ts-arity-flexible-assignability-hides-a-widened-param.md) — Breaks no impl; capture the VALUE in the double, mutate the call site.
- [Representative input](measurement-input-must-be-representative.md) — Else the reading is about the input, not the system.
- [Renamed skill counts](skill-usage-count-spans-renamed-command-names.md) — Count every historical name, `<command-name>` in text only.
- [?raw anchor uniqueness](raw-guard-substring-must-be-unique-to-its-site.md) — Anchor on a substring unique to its site; `grep -c` it first.
- [Invalid probe vs hole](invalid-probe-and-real-hole-look-identical.md) — Verify the probe's premises before weakening a guard.
- [Spread bindings](source-guard-blind-to-spread-bindings.md) — A regex can't see `...searchKeymap`; resolve the spread.
- [Guard predicate completeness](guard-predicate-completeness-vs-mutation-landing.md) — Incomplete predicate makes "0 findings" meaningless; mutate each option alone; banning one value of a 2-valued axis misses `!= other`.
- [?raw satisfied by comments](raw-guard-identifier-satisfied-by-own-comments.md) — Strip comments, assert `fn(`.
- [Extract, don't regex](extract-for-import-when-a-raw-guard-cant-express-the-property.md) — For behavior, extract so a test drives the real code.
- [?raw over JSX prose](raw-guard-jsx-prose-needs-flattened-haystack.md) — Flatten whitespace first (Prettier wraps); the meta-guard reads RAW.
- [Widened selector](widened-selector-must-be-strict-superset.md) — Diff old vs new candidate sets; it can silently drop a module.
- [Cite by symbol](cite-code-by-symbol-not-line.md) — Never `file:line`; line citations drift and get copied.
- [Rustdoc cites ghost test](rustdoc-link-to-a-nonexistent-test-fails-no-gate.md) — Passes every gate; check `grep -rc "fn <name>"`.
- [Doc-fix list is a floor](doc-correction-scope-list-is-a-floor.md) — Grep the retracted claim repo-wide first.
- [Backlog as-of date](backlog-finding-carries-an-implicit-as-of-date.md) — Re-check a finding first; don't fabricate a mandate.
- [Handoff detail vs conclusion](handoff-detail-can-be-wrong-while-its-conclusion-is-right.md) — Check shipped-state claims against `git tag` / `git log`.
- [Grep-addressed docs](grep-addressed-doc-loses-value-to-prose-rewrite.md) — Move near-verbatim, diff the token set (a rewrite dropped 259 identifiers).
- [Prove formatter sweep](prove-mechanical-transform-by-rerunning-it.md) — Re-run it on the pre-change input and diff.
- [Prove render unchanged](prove-render-unchanged-via-head-worktree.md) — `renderToStaticMarkup` at a HEAD worktree vs working tree; wait on lazy panels, run HEAD twice.
- [Prove old guard hole](prove-guard-hole-via-head-test-copy.md) — Run HEAD's test as a throwaway `zz*.test.ts` beside the real one.
- [Comments-only diff](prove-comments-only-diff-via-parser-tokens.md) — Compare parser leaf tokens (filter JSDoc), with a positive control.
- [Execution evidence](observable-outcomes-execution-evidence.md) — Needs typing-side AND execution-side evidence; a marker in output is too weak.
- [Supervisor in transcripts](supervisor-activity-observable-from-cc-transcripts.md) — Fires and misses are readable there (a fire lands ~4 s after turn end).
- [No stray TRANSITION token](never-emit-provocation-token-in-supervised-reply.md) — In a supervised workspace, never write one you don't mean, even in code.
- [pnpm exec false green](pnpm-exec-shadows-local-binaries.md) — `pnpm exec tsc` exits 0 regardless; use `./node_modules/.bin/tsc`.
- [?raw CSS is processed](vitest-raw-import-css-returns-processed-not-text.md) — Read CSS guards via `node:fs`.

## verify-self: what the agent can and cannot observe

- [Stub hides the boundary](verify-self-stub-cannot-cross-subprocess-boundary.md) — A stubbed check passes exactly where it can't reach.
- [ARP hidden without LN permission](macos-arp-table-hidden-without-local-network-permission.md) — `arp` from the app (or a Python child) sees an EMPTY table; zsh passes on its host's permission. Gateway MAC permission-free: configd `NetworkSignature` via `scutil`.
- [PTY via ps/screencapture](verify-native-pty-via-ps-screencapture-stderr.md) — When Playwright can't see the WKWebView.
- [Space membership via SkyLight](read-window-space-membership-via-skylight.md) — Which desktops any window is on, no Space switch; Finder desktop = control; cross-process window tags are a false zero.
- [Main-thread freeze](verify-main-thread-freeze-via-sample.md) — `sample` during a fire-then-poll invoke, plus a HEAD positive control.
- [HEAD control vs moved exports](positive-control-from-head-can-break-on-moved-exports.md) — Blanks the app; revert only the behavior.
- [jsdom ignores inert](jsdom-does-not-enforce-inert.md) — Focus into a background workspace "works" in jsdom, is refused live (lands on `<body>`); reproduce live, check `closest("[inert]")`.
- [Background focus sets no :focus-within](background-webview-focus-sets-no-focus-within.md) — Hover/focus-revealed controls stay hidden to the bridge; reveal inline to capture; `el.click()` still works.
- [No real keystrokes](agent-cannot-send-real-keystrokes-to-dev-app.md) — Synthetic keydowns skip native defaults; ⌘R-type checks go to the operator.
- [Drive the native menu](drive-native-menu-via-event-emit.md) — Emit `menu` via `plugin:event|emit` from the webview; it reaches App's real listener.
- [Read DOM a frame later](react-state-read-needs-a-deferred-frame.md) — Else you see the PREVIOUS render (a false FAIL).
- [Same-tick editor input](bridge-same-tick-editor-input-sends-stale-draft.md) — Set Prompt text and ⌘↵ in separate calls, else a stale draft sends nothing.
- [xterm DOM fakes blank](xterm-dom-reads-fake-a-blank-pane.md) — `.xterm-rows` reads empty; `innerText` returns a stylesheet.
- [read_logs console empty](read-logs-console-captures-nothing.md) — Captures nothing for this app; empty is a false green.
- [Agent-launched dev app](agent-launched-app-cannot-verify-continue.md) — Needs the Claude-marker `env -u` strip; send text, then a separate `\r`; the session id is `workspace.cc_session_id` (fiber props).
- [--continue needs clear flag](turn-respawn-continue-needs-a-clear-unclean-flag.md) — Proves a turn-respawn only with the flag clear; `/exit` leaves it set.
- [Live resume needs an app crash](live-resume-check-needs-an-app-crash.md) — SIGKILL the dev app PID, not the agent: a tile close clears the flag.
- [⚠️ Never touch prod](never-touch-the-prod-app-or-its-listener.md) — Kill only PIDs you launched (read the command line); prod carries every session's dots; a dot loss gets a status-channel.log timeline.
- [Dev-stack kill filter](dev-stack-kill-filter-must-match-this-project.md) — Kill only this repo's own tree; a `vite.js` grep loop killed another project's run.
- [Dev vs prod name collision](verify-self-dev-vs-prod-process-name-collision.md) — osascript/bundle-id hits PROD; drive dev via the bridge, kill by PID.
- [lsof misses IPv6 Vite](lsof-ti-tcp-misses-ipv6-vite.md) — Never kill a `target/debug/claudesk` you didn't launch.
- [F-b dev profile](dev-profile-for-f-b-verification.md) — Use `~/.config/claude-original-dev`, never real profiles.
- [Debug bundle origin](debug-bundle-verifies-bundled-origin.md) — `tauri build --debug --bundles app` + `open` verifies `tauri://localhost`.
- [Hidden dev window: no rAF](hidden-dev-window-blocks-raf-and-term-spawn.md) — Right-panel terminal never spawns, screenshots stale; write into the real xterm `Terminal` via its fiber; relaunch → bridge stop+start.
- [Hidden/locked dev app](verify-dev-app-hidden-or-locked.md) — Hide by PID (window.hide not permitted), detect lock via `ioreg` CGSSessionScreenIsLocked, bridge-registered listener; events land hidden and locked.
- [Installed-build checks](installed-build-verify-deferred-to-release.md) — Installed-`.app` and native-window checks wait for the `/release` gate.
- [Run CLI captures yourself](verify-human-agent-runs-cli-captures.md) — Ask the operator only for judgment calls.
- [TCC granted, still flaky](macos-tcc-permissions-granted.md) — `screencapture` can fail a session; use the bridge screenshot.
- [notarytool preflight errors](notarytool-credential-unreadable-while-screen-locked.md) — "No Keychain password item" = screen locked (unlock, don't re-store); 403 "agreement missing" = Account Holder must accept.
- [Trash via Finder](verify-trash-via-finder-not-ls.md) — `~/.Trash` is TCC-blocked; read-only Finder osascript query.
- [Mini account](mini-remote-user-is-stayman.md) — Which account to use (never root-ops; the dev `projects.json` row is still root-ops, so never take ssh's user from it), token location, the pre-push identifier grep list (scratchpad paths count). Gitignored: names real accounts.
- [Remote verify hygiene](remote-verify-hygiene.md) — Real commands only in a scratch remote folder; check open remote workspaces before stopping the app; rebuilds and App.tsx edits are hard stops; the mini's dev account HAS the workflow skills (HTTPS origin, `git pull` works since 2026-11-18); seed a scratch WIP before a live Recycle; probe a host without Claudesk via your own `ssh -M` (socket in a short `/tmp` dir, scripts on stdin); a hand-added dev `projects.json` row needs integer timestamps (null breaks the whole list); the open check's 20 s grace gives an Up link without spawning CC; a close-while-unreachable check kills ONLY the dev master (by ControlPath + PPID) and clicks × at once, then ends the surviving tmux session itself.
- [Live preflight harness](remote-preflight-live-test-harness.md) — Check the add-time preflight on a real host via the ignored `live_preflight_against_a_real_host` + `CLAUDESK_TEST_REMOTE_HOST/_PATH`; no source edit.
- [agy probe hygiene](agy-probe-hygiene.md) — `~/.gemini/config/hooks.json` is global: gate a probe hook's OUTPUT on cwd; never `agy -c` without an exact key (opens a real conversation); `printf`, not zsh `echo`, for driver lines; `agy` self-updates mid-session; "loaded N named hooks" ≠ ran (dead-socket trace is the control).
- [Trust dialog exits](cc-trust-dialog-defaults-to-exit.md) — Defaults to "No, exit"; read the pane, answer ↓ then \r.
- [Throwaway CC account](throwaway-cc-account-via-api-key-helper.md) — A temp config dir + `apiKeyHelper: echo dummy` gives a real idle CC with no login: probe trust/bypass questions; `claudesk-scratch` is already trusted.
- [Companion link, stand-in phone](companion-link-live-check-with-stand-in-phone.md) — Swap the certificate hash in the dev `link.json` (app stopped), never unpair the real phone; type as the operator via `Terminal.input(s, true)`.
- [Drive the real hook](drive-status-channel-with-real-hook-script.md) — Pipe a payload into the working-tree hook script at the dev socket; a late-mount PiP check needs dev `pip_mode` off until after the event.
- [WKWebView perf](wp4-macos-perf-measurement.md) — How to measure CPU, RAM and frame time on macOS.
- [fs::copy keeps source mtime](macos-fs-copy-keeps-source-mtime.md) — A deploy's mtime can't prove it ran; use ctime or a same-launch birth time.

## MCP tauri bridge (caveat chain)

- [Bridge not in subagents](mcp-bridge-tools-not-exposed-to-subagents.md) — `mcp__tauri__*` reaches the orchestrator only.
- [el.click() fallback](mcp-bridge-interact-click-needs-el-click-fallback.md) — If `webview_interact{click}` fails; switch tiles via a pointerdown+pointerup pair on the tile.
- [Native geometry](mcp-bridge-manage-window-reads-native-geometry.md) — `manage_window{info}` returns native frames.
- [Hold a status via fiber](mcp-bridge-seed-held-workspace-status-via-fiber.md) — Dispatch `setStatusMap`, not `ipc_emit_event`.
- [execute_js timeout keeps running](mcp-bridge-execute-js-timeout-keeps-running.md) — Fire-and-forget, store on `window`, read back; assume side effects happened.
- [Drive xterm mouse/copy](drive-xterm-mouse-and-selection-via-bridge.md) — MouseEvent needs `detail: 1`; sync scripts; read Terminal via fiber; `execCommand('copy')` lies.
- [HMR stamped URL](vite-hmr-stamped-url-is-a-separate-module-instance.md) — A bridge import must use `<path>?t=<ts>`.

## CC hooks, PTY & terminal

- [Production-shaped claude -p](production-shaped-claude-p-for-adjudicator-scoring.md) — cwd `/`, CLAUDE* env stripped, `--no-session-persistence`.
- [Capture beats docs](cc-hook-capture-beats-docs.md) — For hook-channel work, capture live.
- [Hook event facts](cc-hook-event-facts.md) — Live-captured CC v2.1.x hook facts for the status channel.
- [Raw mode: \r](raw-mode-cr-is-enter.md) — PTY input lines end in `\r`, for every subprocess.
- [Inject ends in \r](cc-tui-cr-not-lf.md) — `\n` only triggers autocomplete.
- [SGR per word](cc-tui-wraps-each-word-in-sgr.md) — A multi-word raw-stream sentinel never matches.
- [Buffer until cc_ready](pty-output-buffer-until-frontend-ready.md) — New PTY kinds buffer output until the frontend listens.
- [Observable PTY probe](pty-probe-observable-default.md) — Mirror reader output to an observable surface by default.
- [xterm + PTY gotchas](tauri-xterm-pty-gotchas.md) — Explicit TERM, `term.focus()`, rAF-deferred `fit()`.
- [Button keeps xterm focus](wkwebview-button-click-does-not-take-focus.md) — Overlays must take focus or keys reach CC.
- [HISTFILE overridden](zsh-histfile-overridden-by-etc-zshrc.md) — Isolate via HOME; SIGHUP saves history, SIGTERM doesn't.
- [Time capture is global](time-tracking-capture-is-machine-global.md) — Logs ALL CC sessions on the machine.

## Architecture, seams & precedents

- [Derived state ≠ event](derived-state-is-not-a-proxy-for-its-event.md) — Match every state X maps to; sweep consumers when the enum grows.
- [Key on the property](classifier-must-key-on-the-classified-property.md) — A correlate fails as a silent under-report.
- [Status map collapses](workspace-status-map-collapses-consecutive-events.md) — Per-event consumers read the RAW stream.
- [No CSS token layer](no-css-custom-property-layer.md) — `var(--x)` resolves to nothing; copy hex from `.panel-tab`.
- [ConfirmModal in a row: portal](confirm-modal-inside-a-row-needs-a-portal.md) — Its absolute backdrop fills the row; portal into a fixed `.picker-dialog-layer`.
- [Philosophy](claudesk-philosophy.md) — Opinionated, Claude-specific, parallel; attention is the scarce resource.
- [No CSP](app-ships-with-no-csp.md) — `"csp": null`, full `__TAURI_INTERNALS__`; a sanitizer is the only defense.
- [Docs viewer intent](m7-docs-viewer-intent.md) — An attention/re-orientation feature, not a doc reader.
- [Day view frame](day-view-flexible-timeline-model.md) — One coordinate source every consumer reads, never recomputes.
- [Session-end cap](reclassifier-primitives-need-session-end-cap.md) — Clip at `resolve_session_end` first; the cap lives in the caller.
- [Dismiss precedent](session-only-vs-permanent-dismiss-precedent.md) — Copy `useUpdater.ts`'s "later vs never".
- [Synthetic tab seam](synthetic-tab-seam-reusable-readonly-buffer.md) — Read-only content as an editor tab; supply font size + decorations.
- [Command removal sweep](tauri-command-removal-needs-invoke-sweep.md) — Sweep frontend `invoke()` calls, then smoke-launch.
- [PiP AppKit gotchas](tauri-nspanel-pip-gotchas.md) — Four, each found via a live crash.
- [⌘⇧digit reserved](cmd-shift-digit-reserved-for-filmstrip.md) — For workspace/filmstrip switching.
- [⌘⇧ chords vs Services](macos-services-share-cmd-shift-chords.md) — `pbs -dump` shows text Services' chords (⌘⇧M/A/F/L/Y); plists miss them; sharing one is an accepted class.
- [No CM6 Compartment by analogy](cm6-dont-copy-compartment-by-analogy.md) — Check the case needs live reconfigure first.

## Toolchain & environment traps

- [strip-types imports](node-strip-types-fails-on-extensionless-runtime-imports.md) — Breaks on extensionless imports; use a throwaway vitest spec.
- [open('w') truncates](open-w-truncates-before-read-wipes-untracked-file.md) — Copy an untracked file aside before scripted edits.
- [BSD sed no \b](bsd-sed-lacks-word-boundary.md) — A mutation silently no-ops; use `perl -pi -e`, check it landed.
- [Python string eats `\`-newline](python-heredoc-eats-backslash-newline-in-written-code.md) — A scripted edit drops Rust's `\` continuations (space runs); use Edit or `r'''…'''`.
- [find -newer binds to one -o branch](find-newer-binds-only-to-its-own-or-branch.md) — Prunes first, `-newer` on the print branch, plus a positive control.
- [Check payload first](check-payload-before-outward-send.md) — `test -s` + `head` before any outward send (an empty public issue).
- [zsh no word-split](zsh-unquoted-var-does-not-word-split.md) — `$rev:src/x` is a modifier; write `"${rev}:path"`.
- [zsh `log` builtin](zsh-log-builtin-shadows-usr-bin-log.md) — Shadows `/usr/bin/log`; an empty `log show` is a false negative.
- [zsh =word expansion](zsh-equals-expansion-eats-tmux-exact-targets.md) — `-t =cd-x` fails; quote it or send the script on stdin.
- [cargo PATH](bash-cargo-env.md) — Bash subshells lack `~/.cargo/env`; prefix PATH.
- [Bound cross-thread test waits](bound-cross-thread-waits-in-tests.md) — `recv_timeout`, or a mutant hangs `cargo test` and leaves itself on disk.
- [alarm orphans test binary](perl-alarm-watchdog-orphans-cargo-test-binary.md) — `pgrep -fl claudesk_lib-`, kill yours.
- [HMR stale after rename](hmr-stale-across-file-rename.md) — Can fake a regression; an App hook change resets the webview and orphans CC; relaunch first.
- [StrictMode latch deadlock](strictmode-remount-deadlocks-an-unreleased-fetch-latch.md) — Release a fetch-once latch in cleanup.
- [Regex ends block comment](block-comment-terminated-by-regex-star-slash.md) — Prefer `//` headers.
- [Case-collision names](macos-case-collision-module-naming.md) — `foo.ts` vs `Foo.tsx` collide on macOS.
- [brew cask desync](brew-cask-manual-delete-desync.md) — Why brew won't reinstall after a manual delete, and the fix.
- [Scaffold recipe](tauri-scaffold-recipe.md) — Non-interactive scaffold + merge that keeps strategic docs.
- [--help before matrix](feedback_read_help_before_cli_matrix.md) — Collapses rows, surfaces native flags.
- [Never brew upgrade to verify](never-propose-brew-upgrade-to-verify-a-release.md) — ⚠️ It kills every running Claudesk.
- [Release = three artifacts](release-is-three-artifacts-verify-each.md) — .app / .dmg / .app.tar.gz; the self-update payload above all; minisign `.sig` checkable via OpenSSL 3.
- [Stage around operator edits](stage-around-operator-edits-via-blob.md) — Computed blob via `git update-index --cacheinfo`.

## Dev-time side effects (macOS focus)

- [Activate gathers windows](feedback_osascript_activate_side_effects.md) — osascript / `open -a` / `subl` pull windows to this Desktop: a WRITE.
- [No Sublime activate](feedback_no_sublime_activate.md) — Dev-time only: Spaces yanks live Sublime windows.

## Workflow-system discipline

- [Peer sessions share a name](peer-sessions-share-a-name-match-by-cwd.md) — `ListAgents` shows no folder; match by `cwd` in `~/.claude/sessions/<pid>.json` before SendMessage.
- [SURFACED in Discoveries](feedback_surfaced_in_discoveries_not_worktree.md) — Tree leaves are work; SURFACED notices belong in Discoveries.
