// Native macOS application menu (the menu bar). Mirrors existing features only —
// predefined items (About/version, Edit, Window) wire to the native responder chain;
// custom items emit a `menu` event the frontend bridge acts on (see app_menu).
mod adjudicator;
// M19: the agent axis — `Agent` and the `agent_caps` funnel every "does this agent get X" asks.
mod agent;
mod app_menu;
// The one hop from an `async` command onto a blocking worker (`on_blocking_worker`).
mod blocking;
mod cc_session;
mod cc_status_file;
mod channel_problems;
// M21: the paired phone's pinned mutual-TLS link (arch `companion-link.md`).
mod companion_link;
// M18 WP2.5: write-only macOS clipboard (`pbcopy`), the sink of the terminal's OSC 52 handler.
mod clipboard;
mod config_store;
// M11 WP2: workflow-docs discovery — enumerates a project's conventional strategic
// docs (vision/roadmap/wbs/wip/backlog/…) for the Docs panel. Curated set, not a
// glob; scoped to the `workflow-system/` layout only (the legacy `docs/`+`workflow/`
// roots are deliberately NOT supported — operator decision 2026-08-01).
mod docs;
mod editor_fs;
// Process-wide PATH fix: a Finder/Dock-launched macOS app inherits the minimal
// launchd PATH, not the user's shell PATH, so user-installed CLIs (claude, subl,
// …) aren't found. Capture the login-shell PATH at startup and set it process-wide.
mod env_path;
// "Reveal in Finder" launcher — opens a workspace's project dir in the macOS
// Finder (`open <dir>`), alongside the Sublime Text / Merge launch buttons.
mod finder;
// M18 WP2: can a session open on CC's "Bypass Permissions mode" warning? The second fire-time
// read, beside folder trust: the warning's default is also "No, exit".
mod bypass_prompt;
// paydown-2026-11-08 WP5: has CC's folder-trust dialog been accepted for a project? Read before
// the auto-resume inject fires, so `/session-restore\r` never lands on the dialog's "No, exit".
mod folder_trust;
mod fs_index;
// QoL-WP0: filesystem watcher — per-workspace notify-debouncer-full watcher that
// emits debounced, gitignore-filtered `fs-change` events so the FileTree rail
// auto-refreshes and open editor docs live-reload on external on-disk changes.
mod fs_watch;
mod git_diff;
mod git_status;
// M3 WP2: register Claudesk's CC hook in ~/.claude/settings.json (additive,
// idempotent, reversible). The setup-hook install wiring lands in WP2 Phase 2.
mod hook_install;
// M3 WP3: AF_UNIX listener that receives the CC hook's JSON lines (the receive
// side of the status channel WP2's hook writes to). Phase 1 = the typed
// HookEvent + pure parse seam; Phase 2 binds the socket + accept-loop thread.
mod hook_socket;
// M5: Picture-in-Picture NSPanel — the out-of-focus workspace-status surface.
// Window mechanics (build/show/teardown) built on the WP1-confirmed (GO)
// tauri-nspanel contract; the React status surface loads at `pip.html`. See
// pip/mod.rs.
mod pip;
mod project_search;
// M9 WP3: the pure-logic reclassifier (metric-definitions REDESIGN). Row-slice in,
// typed metric structs out — NO DB I/O (WP4 owns the SQLite read + maps rows into
// EventRow). Phase 2 = AI kinds (ai-doing/subagent/ai-reasoning) + reused interval
// mechanics; Phase 3 = the human-state gap machine (focus-fusion + capped-working).
mod reclassify;
mod remote_cmd;
mod remote_fs;
mod remote_link;
mod remote_record;
// M18 WP4: a remote host account's workflow substrate (the funnel's third input).
mod remote_substrate;
// M12 WP2: the unclean-exit flag store (`session-state.json`) — one boolean per project
// path, DEFAULT-SET on workspace open and cleared only by a clean exit, so a power loss
// (which runs no code) leaves it set for free. ABSENT MEANS CLEAN: clearing removes the
// key and every degraded read yields clean, so the failure direction is "no auto-fire".
// Machine-local session state, NOT a user preference — it must never reach a settings
// surface. Its own file (not a field on `Project`) because `projects.json` writes are
// whole-file RMW and set-on-open is co-triggered by `add_or_touch` on the same click.
mod announce;
mod session_state;
// M3 WP4: status broadcaster — normalizes each HookEvent to a workspace state,
// maps cwd→open-workspace, and emits WorkspaceStatusUpdate on `workspace-status`.
// Phase 1 = the pure transform core + DTO + registry; Phase 2 drains WP3's receiver
// and wires the Tauri emit in `.setup()`.
mod status_broadcaster;
// M6 WP1: best-effort file telemetry for the status channel (stuck-`Running` dot
// probe) — readable from the launchd-launched prod `.app` where stderr is invisible.
mod status_log;
mod sublime;
// Process-group primitives shared by the subprocess runners (`workflow_install`, `adjudicator`).
mod subprocess;
#[cfg(test)]
mod test_support;
// `pub` so the items only the integration test uses are not dead code here.
#[cfg(test)]
pub mod agy_hook_harness;
// Supervisor activity record: one JSONL line per supervisor turn-end decision, in the app-data
// dir. File IO only (R-4); the schema and the decision live TS-side in `activityRecord.ts`.
mod supervisor_activity;
// M9 WP2: time-analytics store (absorb claude-time) — the SECOND, gated consumer of
// the HookEvent stream. Pure schema/mapping in time_store/mod.rs; the per-identity
// SQLite connection holder + gated write + toggle hook-point in time_store/commands.rs.
// Phase 2 = the module + tests (dormant); Phase 3 fans the stream out to its drain.
mod time_store;
// M7: menu-bar (system-tray) status item — the ambient 2-state ALARM. A template
// tray glyph lit when ANY workspace is AwaitingInput, neutral otherwise. Subscribes
// to the existing M3 `workspace-status` broadcast (no broadcaster change). The pure
// `aggregate_alarm` fold lives in tray/mod.rs; the tray-icon ops in tray/commands.rs.
mod transcript;
mod tray;
// M10 (in-app auto-updater): the production update flow. The flow commands
// (updater_check + updater_apply — the full check→download→install→relaunch) live in
// updater/commands.rs. The self-quarantine-clear core was DELETED at M14 WP2 when the
// app became notarized (a stapled ticket means Gatekeeper needs no xattr). There is ONE
// self-update path for every install: the brew detect-and-defer gate was removed at M10
// WP6 (decision reversed — brew installs self-update too; SURFACE-2026-07-17-M10-BREW-
// DECISION-REVERSED-TO-SELF-UPDATE).
mod updater;
// M10.9 WP2 (workflow-features opt-in gate): one persisted boolean, default OFF for
// everyone, gating the workflow-coupled feature class as a SET (M11 docs tab, M12
// auto-resume + drive-mode selector, M13 skill buttons). Two invariants live here — OFF
// is byte-identical to a build without the features, and enabling writes NOTHING into
// `~/.claude/`. See workflow_gate/mod.rs.
mod workflow_gate;
// M10.9 WP3 — read-only detection of the companion workflow system's install
// (`~/.claude/skills/`) plus the one-time invite's lifecycle marker. Separate from
// `workflow_gate` by enforcement, not just taste: that module's standing guard fails if its
// production code names `.claude`/`skills`/`HOME` at all, and this module must. Read-only —
// the install/uninstall wizards are WP3.5's, in their own module with a sandbox fixture.
mod workflow_substrate;
// M10.9 WP3.5a — installing the companion workflow system, plus the provenance record of
// having done it. Separate from `workflow_substrate` by enforcement: that module's
// `detection_reads_and_never_writes` guard fails if its production code names `Command`,
// `git`, or `install.sh`, and this module must. Carries the inverse guard — no ambient
// `HOME`/`home_dir()` anywhere, every root injected — because this is the first Claudesk code
// to write outside its own app-data dir, into a tree that is live-edited source on the
// operator's machine. Ships NO deleting path: uninstall is WP3.5b, refuse-guard first.
mod workflow_install;
// M13.5 WP1: main-window geometry persistence (size/position/maximized across launches).
// Owns the tauri-plugin-window-state registration POLICY — which state we persist
// (deliberately NOT fullscreen: the operator's ask means maximized/green-button) and
// which windows are in scope (the PiP NSPanel is denylisted: `window_state::denylist`).
mod window_state;
// M15 WP4: reading the active WIP file's TEXT for the supervisor's phase-boundary check.
// ⚠️ File IO only — the phase parse, the feature-workflow gate, and the boundary decision are
// all TypeScript-side per ruling R-4, next to the `resolvePolicy` funnel. Do not grow a
// "does a later phase exist?" answer here.
mod wip;
// M17 WP6: the backend refusal behind the frontend `workspaceSurfaces` funnel.
mod workspace_surfaces;

/// The main window's label. `tauri.conf.json` declares its one window without a `label`, so
/// Tauri assigns the framework default `"main"`. Every Rust site that addresses or scopes to the
/// main window uses this constant rather than re-spelling the string.
pub(crate) const MAIN_WINDOW_LABEL: &str = "main";

use std::sync::Mutex;

use tauri::{Emitter, Listener, Manager, WindowEvent};

use cc_session::SessionRegistry;

/// The app-quit teardown, extracted so BOTH the quit paths share one body (M10.5-WP2).
///
/// Kills every CC child (writing the M9 WP6.5 per-session close marker), unlinks the
/// hook socket, and tears down the PiP panel — the exact sequence the `CloseRequested`
/// handler used to run inline. Best-effort throughout (a poisoned lock / gated-off
/// time-store / absent state must never panic the quit path). Callers invoke this
/// immediately before `app.exit(0)`.
///
/// Since M10.5-WP2 the native `CloseRequested` no longer tears down directly — it holds
/// the close (`prevent_close`) and hands the quit decision to the frontend
/// active-workspace confirm, which calls the `quit_now` command below on confirm. This
/// fn is that command's body (and the ONLY teardown path — no double-teardown).
fn perform_quit_teardown(app: &tauri::AppHandle) {
    // Kill every CC child, capturing the ids killed OK so we can write the explicit
    // session-end marker per session (M9 WP6.5 signal 1) — the authoritative end for
    // the app-quit path. The registry lock is released before the (independent, gated)
    // marker writes.
    let mut killed_ids: Vec<String> = Vec::new();
    if let Some(registry) = app.try_state::<Mutex<SessionRegistry>>() {
        if let Ok(mut reg) = registry.lock() {
            killed_ids = reg.kill_all();
        }
    }
    // M9 WP6.5: explicit close marker per killed session (best-effort + gated; zero-IO
    // when tracking is OFF). Must not panic the quit path.
    for sid in &killed_ids {
        time_store::commands::record_workspace_close(app, sid);
    }
    // M12 WP2 (P2.3) — a graceful app quit is a CLEAN exit for every open workspace, so
    // clear each one's unclean flag. This runs on the same path as the markers above:
    // `CloseRequested` → the frontend quit round-trip → `quit_now` → here.
    //
    // The paths come from `WorkspaceRegistry` because the kill loop above has only
    // *session ids* — `PtyCcSession` does not retain its project path (it is consumed as
    // the PTY's cwd at spawn). Reading the registry avoids introducing a second path map
    // that would then have to be kept in sync with this one.
    //
    // ⚠️ A FORCE-quit (SIGKILL) never reaches this code, which is exactly right: no code
    // runs, the flags stay set, and the next open offers `/resume`. That is the design
    // working, not a gap — the same property `SURFACE-2026-07-08-M9-WP6.5-CLOSE-MARKER-
    // MISSES-FORCE-QUIT` documents for the time-analytics markers. Best-effort
    // throughout; a clearing failure must never panic the quit.
    if let Ok(dir) = app.path().app_data_dir() {
        if let Some(registry) = app.try_state::<status_broadcaster::SharedRegistry>() {
            let paths = registry
                .lock()
                .map(|reg| reg.open_project_paths())
                .unwrap_or_default();
            for path in &paths {
                session_state::clear_and_persist(&dir, path);
            }
            // M16.5 WP5 (5.7): a graceful quit closes every open workspace, so stamp
            // `last_closed_at` on each — the picker's next-launch order is "last closed".
            // One write for all of them; best-effort like the rest of this teardown.
            config_store::commands::record_closed_best_effort(
                app,
                paths.iter().map(std::path::PathBuf::from).collect(),
            );
        }
    }
    // M17 WP7: drop every remote poll subscription BEFORE the links stop, so no worker starts a
    // tick against a dying master. Never joins a worker: each exits at its next wake.
    if let Some(poller) = app.try_state::<remote_fs::poller::RemotePoller>() {
        poller.unsubscribe_all();
    }
    // M17 WP3: stop every remote host link. AFTER `kill_all`, whose remote close path still
    // needs the master. Kills each master's process group directly, without waiting on its
    // worker, so an orphaned `ssh -M` never outlives the app.
    if let Some(links) = app.try_state::<remote_link::commands::SharedLinks>() {
        links.stop_all();
    }
    // M3 WP3: unlink the hook socket on close (mirror the kill_all reaping discipline).
    // Belt to bind_listener's stale-file removal.
    if let Some(state) = app.try_state::<hook_socket::commands::HookSocketState>() {
        hook_socket::commands::cleanup_socket(&state.socket_path);
    }
    // M5: tear down the PiP panel if it's open — otherwise the all-Spaces/floating panel
    // orphans on screen after the main window closes. MUST go through to_window()→close():
    // the crate's to_window() un-swizzles the NSPanel + sets released_when_closed safely;
    // closing the live panel object is a use-after-free abort (tauri-nspanel #22).
    pip::commands::teardown(app);
}

/// M10.5-WP2 — the confirmed-quit command. The frontend calls this after the operator
/// resolves the active-workspace quit confirm with "Quit Anyway" (or immediately, with
/// no confirm, when no workspace is active). Runs the shared teardown, then exits.
///
/// `app.exit(0)` terminates the process AFTER teardown — it does NOT re-enter
/// `CloseRequested` (that event fires on a window *close request*, which we've already
/// consumed via `prevent_close`; `exit` is a direct process termination). So teardown
/// runs exactly once.
#[tauri::command]
fn quit_now(app: tauri::AppHandle) {
    perform_quit_teardown(&app);
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // `claudesk export-week …` is a CLI subcommand, not the app: dispatched BEFORE the Builder
    // exists, so no window, plugin, socket or tracking writer ever starts. The identifier comes
    // from the one embedded config, so a dev build reads the dev DB. See `time_store::export`.
    let argv: Vec<String> = std::env::args().collect();
    if time_store::export::is_export_invocation(&argv) {
        std::process::exit(time_store::export::main(
            &context.config().identifier,
            &argv[2..],
        ));
    }

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // M10 (in-app auto-updater): the updater engine + the process plugin for the
        // post-install relaunch(). Registered unconditionally (unlike the dev-only MCP
        // bridge) since the updater is a shipping capability. The `updater` module wires
        // the check→download→install→self-clear→relaunch flow (updater_check /
        // updater_apply). See docs/product/wbs.md → M10 WP2 + arch.md "Milestone 10".
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // M5: tauri-nspanel plugin — required for the NSPanel conversion the
        // `pip` module's PanelBuilder performs.
        .plugin(tauri_nspanel::init())
        // M13.5 WP1: persist + restore the MAIN window's size/position/maximized state.
        // Flags and denylist come from `window_state` (pure fns the registration calls,
        // so tests drive the real values rather than a re-implementation). The PiP panel
        // is excluded there; `window_state::denylist`'s doc says why.
        .plugin(window_state::register());

    // M5 WP2 (PROBE): the MCP bridge plugin drives the real WKWebView over a local
    // WebSocket so an agent UI-driver can mount + inspect a live workspace (the
    // adopt/reject probe for agent-side verify-self on status surfaces). DEV-ONLY:
    // registered under `debug_assertions` so it is wholly absent from `tauri build`
    // release binaries (the SURFACE-2026-06-23 hard requirement). `localhost_only()`
    // keeps the default 0.0.0.0:9223 bind on the loopback so the dev bridge never
    // exposes the webview on the LAN.
    #[cfg(debug_assertions)]
    {
        // `localhost_only()` is the constructor for a loopback-bound Config (the
        // default Config binds 0.0.0.0); it returns a Config, not a builder method.
        builder = builder.plugin(tauri_plugin_mcp_bridge::init_with_config(
            tauri_plugin_mcp_bridge::Config::localhost_only(),
        ));
    }

    builder
        // Native menu clicks: predefined items (Edit/Window/About/Quit) are handled
        // by macOS directly and never reach here; our custom items broadcast their id
        // on the `menu` event for the frontend bridge to act on (app_menu).
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            // M7 WP2: tray actuator items (Show Claudesk / Toggle PiP) are handled
            // backend-side and consume the event; everything else falls through to the
            // app_menu frontend bridge. (This closure fires for tray menu events too.)
            if tray::commands::handle_tray_menu_event(app, id) {
                return;
            }
            app_menu::handle_menu_event(app, id);
        })
        // WP7: the live CC sessions live here, reachable from the cc_* commands.
        .manage(Mutex::new(SessionRegistry::new()))
        // M19 WP4 — which agent CLIs are usable, resolved once (warmed at `.setup()` below).
        .manage(std::sync::Arc::new(agent::availability::AgentAvailability::default()))
        // M5 WP5 Phase 2 (rework): the PiP auto-summon debounce bookkeeping (just the
        // pending-summon token; the regime is the persisted PipMode, read fresh). Mutated
        // by pip_set_mode + the main-window focus handler; read by the debounce timer.
        .manage(pip::PipAutoStateLock::default())
        // M7: the menu-bar tray state (built tray handle + per-workspace alarm map). Managed
        // before `init_tray` runs in setup so the `workspace-status` listener can reach it.
        .manage(tray::commands::TrayState::default())
        // M10.9 WP3.5a — the in-flight install's cancel flag + single-run lock. Shared between
        // the IPC thread (which sets cancel) and the worker thread (which polls it).
        .manage(std::sync::Arc::new(
            workflow_install::commands::InstallControl::default(),
        ))
        // M9 WP2.5: the active-context signal (which workspace/right-panel surface is
        // active) — set by the frontend's time_set_active_context, read by the focus
        // handler + keystroke path to attribute native-signal rows. Managed early so the
        // focus handler can reach it from the first Focused event.
        .manage(time_store::commands::init_active_context())
        // M3 WP2: register Claudesk's CC hook in ~/.claude/settings.json on launch
        // (deploy the bundled script to app-data, chmod +x, additive-merge the three
        // M3 events). Idempotent + additive + reversible (see hook_install). A
        // failure is surfaced, never swallowed (the WP6/WP7-M2 IPC-error lesson):
        // `channel_problems::report` logs it and keeps it for the webview to show, since
        // nothing listens yet here. Status would silently break otherwise.
        .manage(channel_problems::ChannelProblems::default())
        .setup(|app| {
            let handle = app.handle().clone();
            // GUI-PATH fix (2026-06-24): a Finder/Dock-launched app inherits the
            // minimal launchd PATH (/usr/bin:/bin:/usr/sbin:/sbin), so user-installed
            // CLIs (claude in ~/.local/bin, etc.) aren't found and `cc_spawn` fails
            // with "No viable candidates found in PATH". Capture the login-shell PATH
            // and set it process-wide — MUST run before any spawn below. Best-effort:
            // a capture failure leaves the inherited PATH untouched.
            env_path::apply_login_path_to_process();
            // M19 WP4 — warm the agent-availability cache on a worker, now that PATH is the
            // login shell's: the probe execs `<cli> --version`, which must never run on the main
            // thread, and the picker's one read then usually finds it resolved.
            // M19 WP6 — then, on the same worker, register the status hook of every agent CLI
            // that is available (`agy`'s `~/.gemini/config/hooks.json` entry). An unavailable
            // agent gets no file. Failures go through `channel_problems::report`.
            {
                let availability = std::sync::Arc::clone(
                    &app.state::<std::sync::Arc<agent::availability::AgentAvailability>>(),
                );
                let worker_handle = handle.clone();
                std::thread::spawn(move || {
                    let resolved = availability.get_or_resolve();
                    hook_install::commands::install_agent_hooks_on_launch(&worker_handle, resolved);
                });
            }
            // Native application menu (the menu bar). Build + set app-wide (macOS
            // ignores per-window menus). A failure is surfaced, never swallowed — the
            // app would fall back to no/default menu, which we want to see in logs.
            match app_menu::build_menu(&handle) {
                Ok(menu) => {
                    if let Err(e) = app.set_menu(menu) {
                        eprintln!("[claudesk] set_menu failed: {e}");
                    }
                }
                Err(e) => eprintln!("[claudesk] build_menu failed: {e}"),
            }
            // Keep the View-menu PiP-mode checkmarks in sync with the backend. The three
            // CheckMenuItems are seeded once in build_menu, but the active mode changes at
            // runtime (icon button OR a menu click → pip_set_mode → `pip-mode` broadcast).
            // Re-check them on every broadcast so the radio always matches the persisted
            // mode (the single source of truth) — there is no menu-rebuild path.
            {
                let menu_handle = handle.clone();
                handle.listen(pip::commands::PIP_MODE_EVENT, move |event| {
                    match serde_json::from_str::<pip::layout::PipMode>(event.payload()) {
                        Ok(mode) => app_menu::apply_pip_mode_to_menu(&menu_handle, mode),
                        Err(e) => eprintln!(
                            "[claudesk] pip-mode menu sync: could not parse payload {:?}: {e}",
                            event.payload()
                        ),
                    }
                });
            }
            // Keep the View-menu CC permission-mode radio in sync with the backend. The
            // CheckMenuItems are seeded once in build_menu, but the value changes at runtime
            // (menu click / picker dropdown → cc_set_permission_mode → `cc-permission-mode`
            // broadcast). Re-check on every broadcast so exactly the active mode is checked
            // (single source of truth).
            {
                let menu_handle = handle.clone();
                handle.listen(
                    cc_session::commands::CC_PERMISSION_MODE_EVENT,
                    move |event| {
                        match serde_json::from_str::<cc_session::CcPermissionMode>(event.payload())
                        {
                            Ok(mode) => {
                                app_menu::apply_cc_permission_mode_to_menu(&menu_handle, mode)
                            }
                            Err(e) => eprintln!(
                                "[claudesk] cc-permission-mode menu sync: could not parse payload {:?}: {e}",
                                event.payload()
                            ),
                        }
                    },
                );
            }
            // Dev/prod isolation (2026-06-24): on a DEV build's first launch, seed
            // its projects.json from the prod list so dogfooding starts with the
            // operator's real projects. Best-effort + idempotent + no-op on prod.
            config_store::commands::seed_dev_projects_from_prod(&handle);
            if let Err(e) = hook_install::commands::install_on_launch(&handle) {
                channel_problems::report(&handle, &e);
            }
            // M3 WP4: the workspace registry the broadcaster maps each event's cwd
            // against. Empty at launch — WP6 wires workspace-open → register /
            // close → deregister; until then every event is dropped (no match), so
            // nothing is emitted. Managed before start_broadcaster so the drain
            // thread can read it via try_state.
            app.manage(status_broadcaster::commands::init_registry());
            // QoL-WP0: the filesystem-watcher registry (workspace_id → live debouncer).
            // Empty at launch — the frontend calls workspace_watch_start on open /
            // workspace_watch_stop on close (mirroring workspace_register/deregister).
            // Managed here so the start/stop commands can reach it via State.
            app.manage(fs_watch::commands::init_watcher_registry());
            // M21 WP2: the companion link (the paired phone's pinned mutual-TLS listener). Needs the
            // status registry above (its connect snapshot). With the link off it reads only
            // `link.json`: no key-store read, no socket (arch `companion-link.md` §B).
            companion_link::commands::install(app);
            // M3 WP3: bind the AF_UNIX listener that RECEIVES the hook's JSON lines
            // and spawn its accept-loop thread (the receive side of the status
            // channel WP2's hook writes to). A bind failure is surfaced, never
            // swallowed — status then defaults to Unknown, never PTY-inferred.
            match hook_socket::commands::start_on_launch(&handle) {
                Ok(state) => {
                    // M3 WP4: hand the held status-receiver to the status broadcaster's
                    // drain thread — it maps each event to a WorkspaceStatusUpdate and
                    // emits it on `workspace-status`. Take it out of the HookSocketState
                    // holder (the WP3→WP4 seam); a double-start (receiver already taken)
                    // is a bug, so we log and skip rather than panic.
                    match state.status_receiver.lock() {
                        Ok(mut guard) => {
                            if let Some(rx) = guard.take() {
                                status_broadcaster::commands::start_broadcaster(
                                    handle.clone(),
                                    rx,
                                );
                            } else {
                                channel_problems::report(&handle, "the status broadcaster did not start: its event stream was already taken");
                            }
                        }
                        Err(e) => channel_problems::report(&handle, &format!("the status broadcaster did not start: {e}")),
                    }
                    // M9 WP2 Phase 3: the SECOND, gated consumer of the SAME fan-out
                    // stream — the time-analytics writer. Open the per-identity SQLite
                    // DB, manage it, and drain the time-receiver into it (write_gated,
                    // default OFF until WP5's toggle). INDEPENDENT of the status path:
                    // a DB-open failure is surfaced but must NOT take down the dots —
                    // if the store fails to open we simply don't start the writer, and
                    // the status broadcaster above is entirely unaffected.
                    match time_store::commands::open_and_bootstrap(&handle) {
                        Ok(store) => {
                            app.manage(store);
                            // M9 WP6.5 Phase 4: startup reconciliation. Close out sessions
                            // left dangling by a prior crash / power-loss / force-quit / ⌘Q
                            // that never wrote a session-end marker (the P3 finding: a
                            // force-quit bypasses CloseRequested, so the marker is the read-
                            // time cap's safety net here). Gated on tracking_enabled (zero
                            // work OFF) + best-effort (a reconcile failure must not block
                            // launch or perturb status).
                            if time_store::commands::tracking_enabled(&handle) {
                                if let Some(store) =
                                    handle.try_state::<time_store::commands::TimeStore>()
                                {
                                    let now = time_store::now_ms();
                                    let cap = crate::reclassify::constants::SESSION_IDLE_CAP_MS;
                                    match store.reconcile_dangling(now, cap) {
                                        Ok(0) => {}
                                        Ok(n) => eprintln!(
                                            "[claudesk] time-store: reconciled {n} dangling session(s) at startup"
                                        ),
                                        Err(e) => eprintln!(
                                            "[claudesk] time-store: startup reconciliation failed (dropped): {e}"
                                        ),
                                    }
                                }
                            }
                            match state.time_receiver.lock() {
                                Ok(mut guard) => {
                                    if let Some(rx) = guard.take() {
                                        time_store::commands::start_writer(handle.clone(), rx);
                                    } else {
                                        eprintln!("[claudesk] time-store: time receiver already taken; not starting writer thread");
                                    }
                                }
                                Err(e) => eprintln!(
                                    "[claudesk] time-store: could not lock time receiver: {e}"
                                ),
                            }
                        }
                        // Surfaced, never fatal — the status path keeps working.
                        Err(e) => eprintln!(
                            "[claudesk] time-store: could not open analytics DB (writer not started, status unaffected): {e}"
                        ),
                    }
                    app.manage(state);
                }
                Err(e) => channel_problems::report(&handle, &format!("hook-socket listener failed to start: {e}")),
            }
            // M17 WP3 — the remote host links (one ssh master per host, started on demand).
            // Managed even when the hook socket failed: the link resolves the socket PATH, and a
            // remote terminal is still useful without live status.
            match remote_link::commands::init(&handle) {
                Ok(links) => {
                    // M17 WP7 — the remote docs poller (one worker per host, started by the
                    // frontend's `remote_poll_start`), over the same links.
                    match remote_fs::poller::commands::init(&handle, std::sync::Arc::clone(&links)) {
                        Ok(poller) => {
                            app.manage(poller);
                        }
                        Err(e) => eprintln!("[claudesk] remote poller unavailable: {e}"),
                    }
                    app.manage(links);
                }
                Err(e) => eprintln!("[claudesk] remote links unavailable: {e}"),
            }
            // M5 WP5 Phase 2 (rework): the persisted PiP MODE governs the panel at rest.
            // M6 WP9 Phase 2: we do NOT show the `On` panel here at launch — the registry is
            // always empty at launch (the frontend webview hasn't mounted, so no
            // `workspace_register` has fired), so an unconditional `On`-show would render an
            // EMPTY pinned panel (operator vh.4: "no PiP when there's nothing to mirror").
            // Instead, `On`-mode visibility is REACTIVE: the first `workspace_register` calls
            // `reconcile_pip_for_workspace_count`, which shows the pinned panel once ≥1
            // workspace is open (and hides it when the count returns to 0). So launch does
            // nothing here — `Auto`/`Off` rest hidden, and `On` rests hidden-until-first-open.
            //
            // M7: build the menu-bar tray item (neutral template glyph) and subscribe it to
            // the `workspace-status` broadcast so its glyph lights up when any workspace is
            // AwaitingInput. A build failure is surfaced, never swallowed (the IPC-error
            // discipline) — the app still runs, just without the ambient alarm.
            // Keep a shown PiP on every Space: re-join it if a Space change finds it left
            // behind (pip-stuck-on-one-desktop; WHY at the fn). `.setup()` is main-thread.
            pip::commands::install_space_change_rejoin(&handle);
            if let Err(e) = tray::commands::init_tray(&handle) {
                eprintln!("[claudesk] tray init failed: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            config_store::commands::list_projects,
            config_store::commands::add_project,
            remote_cmd::commands::remote_preflight,
            remote_cmd::commands::add_remote_project,
            remote_link::commands::remote_open_check,
            remote_link::commands::remote_end_session,
            remote_link::commands::remote_hook_warning,
            remote_link::commands::remote_open_notice,
            remote_link::commands::remote_host_substrates,
            remote_link::commands::remote_hosts,
            remote_link::commands::remote_substrate_refresh,
            remote_link::commands::remote_bypass_refresh,
            cc_session::commands::cc_spawn_remote,
            cc_session::commands::cc_inject,
            config_store::commands::record_open,
            config_store::commands::remove_project,
            // WP9: prune projects whose folder was deleted between sessions.
            config_store::commands::prune_missing_projects,
            // M11.5 WP1: per-project CC model override (read at spawn → `--model`).
            config_store::commands::project_set_default_model,
            config_store::commands::project_set_default_drive_mode,
            config_store::commands::project_set_supervisor_enabled,
            config_store::commands::project_get_supervisor_enabled,
            // M13.5 WP4 P2.1: the STORED mode for one project (what the next spawn will use).
            // ⚠️ Pairs with `cc_drive_mode`, which reports what the RUNNING session actually
            // spawned under — the two disagree after a mid-session change, which is the point.
            config_store::commands::project_get_default_drive_mode,
            // F-b Phase 1: profiles (named CLAUDE_CONFIG_DIRs) + the per-project reference.
            config_store::commands::profiles_list,
            config_store::commands::profile_adopt,
            config_store::commands::profile_remove,
            config_store::commands::profile_adoption_suggestions,
            config_store::commands::set_project_profile,
            config_store::commands::project_set_agent,
            agent::availability::agent_availability,
            config_store::commands::project_get_profile,
            // F-b Phase 5: the New-profile wizard + Delete-to-Trash.
            config_store::commands::profile_wizard_defaults,
            config_store::commands::profile_dir_status,
            config_store::commands::profile_create,
            config_store::commands::profile_delete,
            // M12 WP2: clear the unclean-exit flag on a CLEAN close. There is deliberately
            // no `mark_unclean` counterpart — setting is owned by the spawn path, where it
            // is co-located with the `?` guaranteeing a failed spawn leaves no flag.
            session_state::commands::session_state_mark_clean,
            transcript::commands::transcript_tail,
            // paydown-2026-11-08 WP5: one boolean for the auto-resume fire gate (`shouldInject`).
            folder_trust::commands::folder_trusted,
            // M18 WP2: the second fire-gate boolean — can this session open on CC's bypass warning?
            bypass_prompt::commands::bypass_dialog_cleared,
            // M15 WP4: the active WIP file's raw text, for the phase-boundary check. Returns
            // TEXT, never a decision — the parse is TS-side (R-4).
            wip::commands::wip_read,
            adjudicator::commands::supervisor_adjudicate,
            // The supervisor activity record: an opaque-line append and a raw-line read (R-4).
            supervisor_activity::commands::supervisor_activity_append,
            supervisor_activity::commands::supervisor_activity_read,
            // M12 WP3: the batched auto-resume announcement. ONE call for the whole list (at
            // picker open, and after an agent or profile change) returning every project's
            // predicted action; gate-checked server-side, so an OFF gate returns {} without
            // statting any project dir. Deliberately a sibling of `list_projects` rather than a
            // widening of it: two of that command's three consumers use only `projects.length`,
            // and widening would make them pay N filesystem stats to learn a number (WP1
            // Verdict (b)).
            announce::commands::picker_announce_actions,
            cc_session::commands::cc_spawn,
            // WP9: second-terminal panel — spawns the user's login shell (not claude)
            // into the same SessionRegistry; reuses cc_input/cc_resize/cc_kill.
            cc_session::commands::term_spawn,
            cc_session::commands::cc_input,
            cc_session::commands::cc_resize,
            cc_session::commands::cc_kill,
            cc_session::commands::cc_detach,
            // WP9: frontend-ready signal — flushes the pre-subscription output backlog
            // (closes the shell-prompt race where a shell's one-shot prompt emitted
            // before the frontend's listener attached).
            cc_session::commands::cc_ready,
            // M13.5 WP4: the RUNNING session's effective drive mode (post-gate), so the
            // workspace readout can tell "stored ≠ running" and offer the turn-level respawn
            // only when it would actually change something. NOT the stored value — see the
            // command's doc comment.
            cc_session::commands::cc_drive_mode,
            // F-b Phase 2: the profile a live session spawned under (workflow applicability).
            cc_session::commands::cc_session_profile,
            // Read/persist the CC permission mode (the friend-requested dropdown).
            // get seeds the picker dropdown + View-menu radio on mount; set persists +
            // broadcasts `cc-permission-mode` so both re-render. Read at spawn time →
            // takes effect next spawn.
            cc_session::commands::cc_get_permission_mode,
            cc_session::commands::cc_set_permission_mode,
            // WP8: Sublime Text pop. Invoked from the frontend right-panel button with
            // the focused workspace's path. PERMANENT (WP8 redefinition 2026-06-20) — the
            // in-app editor is the primary surface, but Sublime Text stays as a one-click
            // escape hatch (the ⌘⇧O keydown hotkey was dropped; the button is the sole
            // affordance now).
            sublime::commands::sublime_open,
            // WP5: Sublime Merge open. Permanent companion surface (NOT removed by
            // WP8) — staging/blame/history/blob-at-rev the inline diff viewer omits.
            sublime::commands::smerge_open,
            // Reveal-in-Finder: open the focused workspace's project dir in the
            // macOS Finder (`open <dir>`), the third tab-row launcher button.
            finder::commands::finder_open,
            // WP2: lite-editor file IO, confined to the workspace project root.
            // (write_file is exercised by the save keybinding in Phase 2.)
            editor_fs::commands::read_file,
            editor_fs::commands::write_file,
            // WP12: file disk-marker (mtime + size) for the tab strip's disk-change
            // detection — checked on tab-activate + pre-save to spot a file CC edited.
            editor_fs::commands::stat_file,
            // M16 WP2: media viewer transport (root-confined stat + runtime asset-scope admit)
            // and the tab-row "Open in default app" launcher (`/usr/bin/open`, root-confined).
            editor_fs::commands::stat_media,
            editor_fs::commands::open_in_default_app,
            // QoL-WP5: delete a single file under the workspace root (root-confined,
            // hard remove_file, no recursive directory delete). Create reuses write_file
            // (empty contents).
            editor_fs::commands::delete_file,
            // QoL-WP5b: move a path (file OR dir) under the workspace root to the macOS
            // Trash (root-confined, recoverable). Wired to folder-delete; the blast radius
            // of a recursive delete makes Trash the safe default over a hard remove_dir_all.
            editor_fs::commands::trash_path,
            // M18 WP2.5: the terminal's OSC 52 handler writes a remote copy to the Mac clipboard
            // (write-only; async, it waits on `pbcopy`).
            clipboard::clipboard_write,
            // QoL-WP5b: create a directory (+ missing intermediates) under the workspace
            // root (root-confined via a parent-tolerant lexical guard, idempotent). Backs
            // the "new folder" affordance + the nested-file create's mkdir -p of the parent.
            editor_fs::commands::create_dir,
            // M11 WP2: workflow-docs discovery + read for the Docs panel. `docs_list`
            // returns the conventional docs actually present under a workspace root;
            // `docs_read` returns one doc's raw text (WP3 renders it). Both reuse the
            // editor's root-authentication + path-confinement guard rather than adding
            // a second one — the doc set is a strict subset of the project tree.
            docs::commands::docs_list,
            docs::commands::docs_read,
            // M17 WP7 — routed doc stat (Recycle's `.session.md` baseline, local and remote).
            docs::commands::docs_stat,
            // WP4: git diff viewer data (Sublime-Merge-style). The backend computes
            // the real git hunks + commit history; the frontend renders styled +/-
            // lines (no @codemirror/merge). (The superseded git_file_base command
            // from WP4's first attempt was removed in PB.7 once the old DiffPanel
            // that called it was deleted — tauri-command-removal-needs-invoke-sweep.)
            git_diff::commands::git_changed_files,
            git_diff::commands::git_file_hunks,
            git_diff::commands::git_recent_commits,
            git_diff::commands::git_commit_diff,
            // WP11: per-path working-tree status map for the file-tree row indicators
            // (Sublime-sidebar style). Reuses git_diff's git2 plumbing; a non-git
            // workspace returns an empty map (not an error) so the tree still renders.
            git_status::commands::git_file_statuses,
            // WP6: Cmd+P fuzzy file finder. Walks the workspace project dir honoring
            // .gitignore (ignore crate) and returns the file list the finder overlay
            // fuzzy-matches over. Errors surface to the overlay, never empty-on-fail.
            fs_index::commands::fs_index,
            // WP10: file-tree navigator. Same gitignore-honoring walk as fs_index but
            // returns files + directories (tagged) so the frontend can nest a tree.
            fs_index::commands::fs_tree,
            // WP7: project-wide content search ("Find in Files", ⌘⇧F overlay). Reuses
            // fs_index's `ignore` walker (one shared .gitignore contract with the
            // finder + tree) and matches per-line with the `regex` crate. Errors
            // (bad root, invalid regex) surface to the overlay, never empty-on-fail.
            project_search::commands::project_search,
            // WP7 Phase 3: project-wide Replace All — reuses the same composed regex +
            // shared walk as search, writes via editor_fs's atomic root-confined writer.
            project_search::commands::project_replace,
            // M3 WP2: remove Claudesk's CC hook from ~/.claude/settings.json (only
            // ours). Exposed for a future settings toggle / clean teardown. The
            // install runs once at launch (WP2 Phase 2 setup wiring), not via IPC.
            hook_install::commands::hook_uninstall,
            channel_problems::status_channel_problems,
            // M3 WP6: workspace-open → register the project path with the status
            // broadcaster's WorkspaceRegistry (so cwd→workspace matching resolves
            // hook events), workspace-close → deregister. The frontend invokes these
            // on open/close; until a path is registered the broadcaster drops every
            // event (no match) so nothing is emitted.
            status_broadcaster::commands::workspace_register,
            status_broadcaster::commands::workspace_deregister,
            status_broadcaster::commands::workspace_status_promote,
            status_broadcaster::commands::workspace_status_clear_attention,
            status_broadcaster::commands::workspace_status_snapshot,
            companion_link::commands::companion_link_state,
            companion_link::commands::companion_set_enabled,
            companion_link::commands::companion_pairing_open,
            companion_link::commands::companion_address_code,
            companion_link::commands::companion_pairing_confirm,
            companion_link::commands::companion_pairing_cancel,
            companion_link::commands::companion_pairing_close,
            companion_link::commands::companion_unpair,
            companion_link::commands::companion_key_retry,
            companion_link::commands::companion_key_reset,
            companion_link::commands::companion_network_trust,
            companion_link::commands::companion_network_trust_until_leave,
            companion_link::commands::companion_network_label,
            companion_link::commands::companion_network_forget,
            companion_link::commands::companion_publish,
            companion_link::commands::companion_reply,
            companion_link::commands::companion_remote_session,
            companion_link::commands::companion_projects,
            companion_link::commands::companion_create_folder,
            companion_link::commands::companion_list_folders,
            companion_link::commands::companion_await_ready,
            companion_link::commands::companion_push,
            // QoL-WP0: start/stop a per-workspace filesystem watcher. The frontend
            // invokes start on workspace-open (alongside workspace_register) and stop
            // on close; the watcher emits debounced, gitignore-filtered `fs-change`
            // events the FileTree + editor consumers subscribe to.
            fs_watch::commands::workspace_watch_start,
            fs_watch::commands::workspace_watch_stop,
            // M17 WP7: the REMOTE twin of the watcher. A remote workspace's docs are polled over
            // the host's master (one batched exec per host every 5 s) and changes go out as the
            // same `fs-change` event.
            remote_fs::poller::commands::remote_poll_start,
            remote_fs::poller::commands::remote_poll_stop,
            // P3.verify-human.2: polled only while centre stage + Docs fronted; a return asks for an
            // immediate catch-up (its answer drives the panel's toast).
            remote_fs::poller::commands::remote_poll_catch_up,
            remote_fs::poller::commands::remote_poll_pause,
            // M5 WP5 Phase 2 (rework): the PiP visibility MODE (Off/On/Auto) — the single
            // user-facing control. set persists + applies the side-effect + broadcasts
            // `pip-mode`; get seeds the icon button + View-menu radio on mount. Replaces
            // the old pip_toggle + pip_*_auto_summon (the inferred-regime dead-end).
            pip::commands::pip_get_mode,
            pip::commands::pip_set_mode,
            // M5 WP4: read/persist the PiP layout. set broadcasts `pip-layout` to all
            // webviews (PiP re-renders; main ticker gates serialize); get seeds the
            // PiP's layout on mount from the persisted value (app-settings store).
            pip::commands::pip_get_layout,
            pip::commands::pip_set_layout,
            // M5 WP4 Phase 3: content-driven panel resize — the PiP computes its size
            // (layout × workspace count, screen-capped + wrapped) and calls this to apply it.
            pip::commands::pip_resize,
            // M5 WP4 Phase 5: panel drag — the PiP tracks the pointer during a body drag and
            // calls this with each frame's (dx, dy); moves the swizzled panel via AppKit
            // setFrameOrigin: (the Tauri move path + movableByWindowBackground are both inert
            // on this borderless NonactivatingPanel — see pip_move's doc comment).
            pip::commands::pip_move,
            // M9 WP2.5: the frontend reports the active workspace + right-panel surface
            // (editor/diff/terminal) here on center-stage promote AND surface switch, so
            // the focus handler + keystroke path attribute native-signal rows to the
            // right workspace/surface (OQ1 + OQ4). Pure state-set; the WRITES it feeds are
            // gated on the tracking toggle.
            time_store::commands::time_set_active_context,
            // M9 WP4: the segment-model query command — reads the events rows for a
            // window (day/week/custom), runs the WP3 reclassifier + WP4 transform, and
            // returns the DayPayload/WeekPayload the dashboard (WP6) will render.
            time_store::commands::time_analytics_query,
            // M9 WP5: the tracking toggle (universal-vs-workflow-coupled feature flag,
            // default OFF). get seeds the picker checkbox + the WP6 empty-state; set
            // persists + broadcasts `time-tracking-enabled` and takes effect on the next
            // event (the write-gate reads the persisted flag per event).
            time_store::commands::time_get_tracking_enabled,
            time_store::commands::time_set_tracking_enabled,
            // M10 (in-app auto-updater): the production update flow. `updater_check`
            // reports current→available versions; `updater_apply` executes the full
            // check→download(minisign-verified)→install→relaunch (no quarantine clear —
            // the bundle is notarized as of M14 WP2). One self-update path for every
            // install — the brew detect-and-defer gate was removed at M10 WP6 (decision
            // reversed). See workflow-system/product/arch/build-update-release.md.
            updater::commands::updater_check,
            updater::commands::updater_apply,
            // M10 WP4 (user-control prefs): the notification toggle (default ON) + the
            // skipped-version tag, persisted per bundle-identity in config_store. The
            // skip/disable FILTERING is frontend-side; these just get/set the raw values.
            updater::commands::updater_get_notifications_enabled,
            updater::commands::updater_set_notifications_enabled,
            // M10.9 WP2: the workflow-features gate (default OFF for everyone). get seeds
            // the frontend consumption seam every gated surface reads; set persists +
            // broadcasts `workflow-features-enabled`. The setter touches Claudesk's own
            // settings.json ONLY — never `~/.claude/` (the milestone invariant).
            workflow_gate::commands::workflow_get_features_enabled,
            workflow_gate::commands::workflow_set_features_enabled,
            workflow_install::commands::workflow_install_default_location,
            workflow_install::commands::workflow_install_state,
            workflow_install::commands::workflow_install_start,
            workflow_install::commands::workflow_install_cancel,
            workflow_install::commands::workflow_remote_install_start,
            workflow_install::commands::workflow_remote_run_cancel,
            workflow_install::commands::workflow_remote_run_state,
            workflow_install::commands::workflow_remote_uninstall_preview,
            workflow_install::commands::workflow_remote_uninstall_start,
            workflow_install::commands::workflow_remote_update_start,
            // WP3.5b: the uninstall path. dry_run drives the 3-intent dialog's preview
            // (the script's own output — one source of truth); start runs the guarded
            // removal (refuse-guard structurally in the call path, record deleted LAST).
            workflow_install::commands::workflow_uninstall_dry_run,
            workflow_install::commands::workflow_uninstall_start,
            workflow_install::commands::workflow_uninstall_cancel,
            workflow_substrate::commands::workflow_substrate_installed,
            workflow_substrate::commands::workflow_get_invite,
            workflow_substrate::commands::workflow_set_invite,
            updater::commands::updater_get_skipped_version,
            updater::commands::updater_set_skipped_version,
            // M10.5-WP2: the confirmed-quit command. The FE calls this after the
            // active-workspace quit confirm resolves "Quit Anyway" (or immediately when
            // nothing is active). Runs the shared teardown, then app.exit(0).
            quit_now,
            // paydown-2026-11-27 WP7: the tray's alarm + per-workspace map for the MCP bridge.
            // DEBUG BUILDS ONLY, like the bridge itself: a release build has no such command.
            #[cfg(debug_assertions)]
            tray::commands::tray_debug_state,
        ])
        .on_window_event(|window, event| {
            // M5 WP5 Phase 2 — auto-summon/dismiss state machine, driven by the MAIN
            // window's focus transitions (the Phase-1 probe proved the seam fires
            // reliably for cross-app blur + every return path, and that the
            // non-activating PiP show/hide does NOT itself emit a Focused event — so no
            // suppression guard is needed). Scoped to "main": the PiP panel is a separate
            // window whose events must not be read as main-window focus.
            if window.label() == MAIN_WINDOW_LABEL {
                if let WindowEvent::Focused(focused) = event {
                    // Quiet probe trail (was a temporary eprintln! in Phase 1; kept as a
                    // low-noise breadcrumb for live focus debugging).
                    eprintln!("[claudesk] focus-probe: main window focused={focused}");
                    pip::commands::pip_on_main_focus_changed(window.app_handle(), *focused);
                    // M9 WP2.5: record the focus/blur transition as a native-signal row,
                    // gated + attributed to the active context. Independent of the PiP
                    // path above — best-effort, zero-IO when the tracking gate is OFF
                    // (the WP2 default). Must not perturb focus handling or PiP.
                    time_store::commands::record_focus_change(window.app_handle(), *focused);
                }
            }
            // M10.5-WP2 — app-quit-while-active confirm. On any window-close request
            // (⌘Q, the red button, both fire CloseRequested in single-window Tauri) we
            // HOLD the close (`prevent_close`) and hand the decision to the frontend:
            // the FE already owns `isActiveState(stateFor(id))` (Phase 1) + the workspace
            // display names, so it computes the busy set and either quits immediately
            // (nothing active → `invoke("quit_now")`) or shows the enumerated
            // "N workspaces still working — quit anyway?" confirm. On "Quit Anyway" it
            // calls `quit_now`, which runs `perform_quit_teardown` + `app.exit(0)`.
            //
            // This REPLACES the old inline teardown (WP7 kill_all + M9 WP6.5 markers +
            // M3 socket unlink + M5 PiP teardown) — that body now lives in
            // `perform_quit_teardown`, invoked exactly once via `quit_now`. Holding the
            // close here means teardown no longer races the FE round-trip.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Err(e) = window.app_handle().emit("quit-requested", ()) {
                    // If we somehow can't reach the webview to ask, don't strand the user
                    // in an unquittable app — fall back to the direct teardown + exit.
                    eprintln!("[claudesk] quit-requested emit failed ({e}); quitting directly");
                    perform_quit_teardown(window.app_handle());
                    window.app_handle().exit(0);
                }
            }
        })
        .run(context)
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke() {
        assert_eq!(1 + 1, 2);
    }
}
