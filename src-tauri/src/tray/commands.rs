//! Runtime wiring for the M7 menu-bar tray item: build the `TrayIconBuilder` with the
//! neutral template glyph at launch, subscribe to the existing M3 `workspace-status`
//! broadcast, and swap the glyph lit↔neutral whenever the [`super::aggregate_alarm`] fold
//! changes.
//!
//! The pure reduction ([`super::aggregate_alarm`] + [`super::AlarmState`]) lives in the
//! parent; this module adds only the runtime-dependent pieces — the `AppHandle`-bound
//! tray build, the per-workspace state map, and the icon swap. Mirrors the `pip::commands`
//! split (pure decisions in the parent, the AppKit-bound ops here).
//!
//! ## Per-workspace state accumulation
//! The `workspace-status` event carries ONE workspace's [`WorkspaceStatusUpdate`] at a
//! time (the M3 design — see `status_broadcaster`). The tray therefore keeps the latest
//! state per `workspace_id` in [`TrayState::states`] and re-folds the whole map on every
//! event. A workspace that closes is dropped from the map via [`forget_workspace`] (wired
//! into `workspace_deregister`) — otherwise a workspace that was `AwaitingInput` when
//! closed would keep the alarm lit forever.
//!
//! ## Main-thread safety
//! The icon swap goes through Tauri's [`TrayIcon::set_icon_with_as_template`], which wraps
//! the AppKit op in `run_item_main_thread!` *internally* — so it is safe to call from the
//! `workspace-status` listener (which runs on Tauri's event thread) without a manual
//! `run_on_main_thread` hop (the M5 run-on-main-thread rule is satisfied by the API here,
//! unlike the raw NSPanel ops in `pip`). `set_icon_with_as_template` is also the
//! blink-free atomic setter — it sets the icon + template flag in one call, avoiding the
//! `tauri#6527` template-flag-reset flicker that a `set_icon` + `set_icon_as_template`
//! pair would cause (confirmed in the tauri 2.11.2 source doc comment).

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::image::Image;
use tauri::menu::MenuBuilder;
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Listener, Manager};

use super::{aggregate_alarm, is_tray_menu_id, menu_ids, toggle_pip_mode, AlarmState};
use crate::status_broadcaster::commands::STATUS_EVENT;
use crate::status_broadcaster::{display_state, WorkspaceState, WorkspaceStatusUpdate};
use crate::MAIN_WINDOW_LABEL;

/// The bundled template glyphs, embedded in the binary (no install-path file IO — robust
/// for the launchd-launched prod `.app`). Both are black-on-transparent PNGs used as macOS
/// template images: only the alpha/shape matters; the system tints them to the adaptive
/// menu-bar color. "Lit/attention" is conveyed by FORM (filled disc) vs "neutral" (hollow
/// ring), NOT by color — a template image cannot carry color.
const NEUTRAL_GLYPH: &[u8] = include_bytes!("../../icons/tray/neutral.png");
const ATTENTION_GLYPH: &[u8] = include_bytes!("../../icons/tray/attention.png");

/// A stable id for the tray icon (one per running identity — dev/prod isolation holds
/// because each identity is a separate process with its own tray). Nothing looks the tray
/// up by this id today (the handle is stashed in `TrayState.icon`); it exists for future
/// `TrayIcon::with_id` / `get_by_id` reachability.
const TRAY_ID: &str = "claudesk-tray";

/// Managed state for the tray: the built [`TrayIcon`] handle (so the listener can swap its
/// icon) plus the per-workspace latest-state map the alarm folds over. Registered via
/// `.manage(...)` in [`init_tray`].
pub struct TrayState {
    /// The live tray icon handle — `set_icon_with_as_template` is called on it to swap the
    /// glyph. `None` only if the tray failed to build (surfaced, never panicked).
    icon: Mutex<Option<TrayIcon>>,
    /// workspace_id → latest observed [`WorkspaceState`]. Updated on each `workspace-status`
    /// event; an entry removed on workspace close (`forget_workspace`).
    states: Mutex<HashMap<String, WorkspaceState>>,
    /// The last alarm state we applied to the glyph — so we only call the (AppKit) icon
    /// swap when the fold actually CHANGES, not on every event. Starts `Neutral` to match
    /// the initial neutral glyph built below.
    applied: Mutex<AlarmState>,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            icon: Mutex::new(None),
            states: Mutex::new(HashMap::new()),
            applied: Mutex::new(AlarmState::Neutral),
        }
    }
}

/// Build the menu-bar tray icon (neutral glyph, template-mode) and subscribe to the
/// `workspace-status` broadcast so the glyph tracks the aggregate alarm live. Called once
/// from `.setup()`.
///
/// A build failure is surfaced (returned `Err`) rather than swallowed — the M3/M5 IPC-error
/// discipline — so the caller logs it; the app still runs, just without the menu-bar alarm.
/// The `TrayState` must already be managed (`.manage(TrayState::default())`) before this is
/// called so the listener can reach it.
pub fn init_tray(app: &AppHandle) -> tauri::Result<()> {
    let neutral = Image::from_bytes(NEUTRAL_GLYPH)?;

    // WP2: the native actuator menu — Show Claudesk / Toggle PiP / Quit. Default
    // click-to-show (we do NOT set show_menu_on_left_click(false) — there's no popover to
    // free the left click for). Show/Toggle are custom items handled BACKEND-side via the
    // app-level on_menu_event (which fires for tray menu events too — tauri 2.11.2); Quit
    // is a native PredefinedMenuItem. NO accelerators (the app_menu discipline: accelerators
    // steal webview keystrokes).
    let menu = MenuBuilder::new(app)
        .text(menu_ids::SHOW_CLAUDESK, "Show Claudesk")
        .text(menu_ids::TOGGLE_PIP, "Toggle PiP")
        .separator()
        .quit()
        .build()?;

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(neutral)
        .icon_as_template(true)
        .menu(&menu)
        .build(app)?;

    // Stash the handle so the listener can swap the icon.
    if let Some(state) = app.try_state::<TrayState>() {
        *state.icon.lock().unwrap_or_else(|p| p.into_inner()) = Some(tray);
    }

    // Subscribe to the single status broadcast every surface consumes. Each event is ONE
    // workspace's update; we fold the accumulated map and swap the glyph on a change.
    let listen_handle = app.clone();
    app.listen(STATUS_EVENT, move |event| {
        match serde_json::from_str::<WorkspaceStatusUpdate>(event.payload()) {
            Ok(update) => apply_update(&listen_handle, update),
            Err(e) => eprintln!(
                "[claudesk] tray: could not parse workspace-status payload {:?}: {e}",
                event.payload()
            ),
        }
    });

    Ok(())
}

/// Handle a tray actuator-menu click (WP2). Called from the app-level `on_menu_event` in
/// `lib.rs` (which fires for tray menu events too — tauri 2.11.2). Returns `true` if the id
/// was a tray actuator we consumed, `false` otherwise (so the caller falls through to the
/// `app_menu` bridge for the app menu's own ids). These run BACKEND-side — the operator may
/// click the tray while the main window is hidden / the webview is unresponsive, so Show and
/// Toggle must not route through the frontend. `on_menu_event` runs on the main thread, so the
/// window ops + the (main-thread-marshaled) PiP path are safe to call synchronously here.
pub fn handle_tray_menu_event(app: &AppHandle, id: &str) -> bool {
    // The pure `is_tray_menu_id` predicate is the routing contract (unit-tested); this
    // match dispatches the recognized ids to their backend action.
    if !is_tray_menu_id(id) {
        return false;
    }
    match id {
        menu_ids::SHOW_CLAUDESK => show_main_window(app),
        menu_ids::TOGGLE_PIP => toggle_pip(app),
        _ => return false, // unreachable given the predicate, but keeps the match total
    }
    true
}

/// Bring the main Claudesk window forward: unminimize if needed, show, and focus. Each step
/// is best-effort + surfaced (never swallowed — the IPC-error discipline); a hidden/minimized
/// window is exactly the case this actuator exists for.
pub(crate) fn show_main_window(app: &AppHandle) {
    let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        eprintln!("[claudesk] tray: main window not found for Show Claudesk");
        return;
    };
    // unminimize is a no-op if not minimized, but guard the read defensively.
    if win.is_minimized().unwrap_or(false) {
        if let Err(e) = win.unminimize() {
            eprintln!("[claudesk] tray: unminimize failed: {e}");
        }
    }
    if let Err(e) = win.show() {
        eprintln!("[claudesk] tray: show failed: {e}");
    }
    if let Err(e) = win.set_focus() {
        eprintln!("[claudesk] tray: set_focus failed: {e}");
    }
}

/// Flip the PiP mode via the pure [`toggle_pip_mode`] decision, then apply it through the
/// existing `pip_set_mode` path (so the `pip-mode` broadcast + View-menu radio stay coherent —
/// the single source of truth). Reads the current mode first; a read failure falls back to the
/// default so the toggle still does something sensible.
fn toggle_pip(app: &AppHandle) {
    let current = crate::pip::commands::pip_get_mode(app.clone()).unwrap_or_default();
    let next = toggle_pip_mode(current);
    if let Err(e) = crate::pip::commands::pip_set_mode(app.clone(), next) {
        eprintln!("[claudesk] tray: toggle PiP (pip_set_mode {next:?}) failed: {e}");
    }
}

/// What [`tray_debug_state`] returns: the alarm the glyph shows and the per-workspace map it was
/// folded from (the overlay-aware `display_state` values, as the tray stores them).
#[cfg(debug_assertions)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TrayDebugState {
    /// The alarm last APPLIED to the glyph (`TrayState::applied`), i.e. what the menu bar shows.
    pub applied: AlarmState,
    /// workspace_id → the state the tray folded, sorted by id.
    pub workspaces: std::collections::BTreeMap<String, WorkspaceState>,
}

/// Read the tray's state without touching it. Pure over `&TrayState`, so a unit test drives it.
#[cfg(debug_assertions)]
fn debug_snapshot(state: &TrayState) -> TrayDebugState {
    let workspaces = {
        let states = state.states.lock().unwrap_or_else(|p| p.into_inner());
        states.iter().map(|(id, s)| (id.clone(), *s)).collect()
    };
    let applied = *state.applied.lock().unwrap_or_else(|p| p.into_inner());
    TrayDebugState {
        applied,
        workspaces,
    }
}

/// DEBUG BUILDS ONLY (paydown-2026-11-27 WP7): the tray's alarm and per-workspace map, so an agent
/// can observe the menu-bar glyph over the MCP bridge (`screencapture` fails in agent sessions, and
/// the glyph has no other readout). `None` when the tray failed to build. Registered in
/// `generate_handler!` under the same `#[cfg(debug_assertions)]`, so a release build has neither.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn tray_debug_state(app: AppHandle) -> Option<TrayDebugState> {
    app.try_state::<TrayState>().map(|s| debug_snapshot(&s))
}

/// Record one workspace's new state and reconcile the glyph. Pulled out of the listener so
/// the map-update + fold + swap path reads top-to-bottom. (Runtime path is AppHandle-bound;
/// the pure fold it drives — `aggregate_alarm` — is what's unit-tested, not this wrapper.)
fn apply_update(app: &AppHandle, update: WorkspaceStatusUpdate) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    {
        let mut states = state.states.lock().unwrap_or_else(|p| p.into_inner());
        // M16.5 WP4: the tray is a DISPLAY consumer, so it folds the overlay-aware state.
        let shown = display_state(&update);
        states.insert(update.workspace_id, shown);
    } // drop the states lock before the (AppKit) icon swap.
    reconcile(&state);
}

/// Drop a closed workspace from the alarm map and reconcile the glyph (wired into
/// `workspace_deregister`). Without this, a workspace that was `AwaitingInput` at close
/// would keep the alarm lit forever. A workspace_id not present is a no-op.
pub fn forget_workspace(app: &AppHandle, workspace_id: &str) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    {
        let mut states = state.states.lock().unwrap_or_else(|p| p.into_inner());
        states.remove(workspace_id);
    }
    reconcile(&state);
}

/// Fold the accumulated per-workspace states to the 2-state alarm and, IF it changed since
/// the last applied value, swap the tray glyph (blink-free atomic setter). The change-guard
/// keeps us off the AppKit path on every no-op event (most events don't flip the alarm).
fn reconcile(state: &TrayState) {
    let alarm = {
        let states = state.states.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot: Vec<WorkspaceState> = states.values().copied().collect();
        aggregate_alarm(&snapshot)
    };

    {
        let mut applied = state.applied.lock().unwrap_or_else(|p| p.into_inner());
        if *applied == alarm {
            return; // no change — don't touch the icon.
        }
        *applied = alarm;
    }

    // Swap to the glyph for the new alarm state. set_icon_with_as_template is the
    // blink-free atomic setter AND marshals to the main thread internally.
    let glyph = match alarm {
        AlarmState::Attention => ATTENTION_GLYPH,
        AlarmState::Neutral => NEUTRAL_GLYPH,
    };
    let image = match Image::from_bytes(glyph) {
        Ok(img) => img,
        Err(e) => {
            eprintln!("[claudesk] tray: failed to decode glyph: {e}");
            return;
        }
    };
    // ⚠️⚠️ CLONE THE HANDLE, THEN DROP THE LOCK — do NOT call `set_icon_*` while holding it.
    //
    // `set_icon_with_as_template` "marshals to the main thread internally", which means it
    // BLOCKS this thread until the main thread services it (`Thread::park` →
    // `semaphore_wait`). Holding `state.icon` across that wait is a lock-ordering deadlock:
    //
    //   this thread  : holds `state.icon`      → waits for the MAIN THREAD
    //   main thread  : wants `state.icon`      (workspace_deregister → forget_workspace →
    //                                           reconcile) → waits for this lock
    //
    // Measured in the 2026-08-25 P1 capture: this thread sat in
    // `set_icon_with_as_template` → `park` → `semaphore_wait` for **1362 samples (~1.8s)**
    // while the main thread was blocked in `__psynch_mutexwait` (654 samples) on the very
    // lock this call was holding. The main thread was ALSO asleep in `cc_kill`'s
    // `poll_reaped`, which is what made the window long enough to collide.
    //
    // `TrayIcon` is a cheap cloneable handle, so cloning it out and releasing the guard costs
    // nothing and removes this thread from the cycle entirely.
    let tray = {
        let icon = state.icon.lock().unwrap_or_else(|p| p.into_inner());
        icon.as_ref().cloned()
    };
    if let Some(tray) = tray {
        if let Err(e) = tray.set_icon_with_as_template(Some(image), true) {
            eprintln!("[claudesk] tray: set_icon failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    // The runtime path here (init_tray / apply_update / reconcile) is AppHandle- and
    // AppKit-bound, so it needs a live Tauri app — exercised by the MCP-bridge verify-self
    // (drive a status transition on a scratch workspace, confirm the swap doesn't abort the
    // process) and operator-carried for the native glyph color (DEFERRED-TO-RELEASE). The
    // bulk of the LOGIC — the lit/neutral reduction — is the pure `aggregate_alarm` fold
    // unit-tested in the parent `mod.rs`. The glyph PNGs are embedded via include_bytes!, so
    // a decode test confirms they're valid (and the feature flags are wired) without an app.
    use tauri::image::Image;

    // ⚠️ REGRESSION GUARD — P1 close-hang, 2026-08-25 (incident:codify), the SECOND defect.
    //
    // THE DEFECT: `reconcile` held the `state.icon` mutex across
    // `set_icon_with_as_template`, which "marshals to the main thread internally" — i.e. it
    // BLOCKS until the main thread services it. That is a lock-ordering cycle:
    //   status-broadcaster thread : holds `icon` → waits for the MAIN THREAD
    //   main thread               : wants `icon` (workspace_deregister → forget_workspace
    //                               → reconcile) → waits for that lock
    // Measured: 1362 samples (~1.8s) parked in `set_icon` while the main thread sat in
    // `__psynch_mutexwait` (654 samples) on the very lock it held.
    //
    // ⚠️ WHY A SOURCE GUARD AND NOT A BEHAVIOURAL TEST. `reconcile` needs a live `TrayIcon`
    // (AppKit + AppHandle), which is why this module's own header says the runtime path is
    // verify-self territory. A deadlock also cannot be asserted by a passing test — a test that
    // deadlocks HANGS rather than fails. So the guard asserts the structural property whose
    // violation *is* the bug: the icon guard must not be alive at the call.
    //
    // ⚠️ Comments are STRIPPED via `production_code` — mandatory here, because the prose above
    // and at the fix site both mention `state.icon.lock()`, and a naive substring scan would be
    // satisfied by its own explanation (`docs/lessons/source-text-guards.md`).
    // Mutation-proven 2026-08-25: reverting the fix to `let icon = state.icon.lock()...;` with
    // the `set_icon` call inside that scope fails this test.
    #[test]
    fn reconcile_does_not_hold_the_icon_lock_across_the_appkit_marshal() {
        let code =
            crate::workflow_install::source_guard::production_code(include_str!("commands.rs"));
        let body = code
            .split_once("fn reconcile(")
            .expect("reconcile still exists — rename means this guard needs re-anchoring")
            .1;

        // The lock must be taken into a scope that ENDS before the marshal: the fix clones the
        // handle out (`icon.as_ref().cloned()`) so the guard drops at the end of that block.
        assert!(
            body.contains("icon.as_ref().cloned()"),
            "reconcile must clone the TrayIcon handle out of the mutex and drop the guard \
             BEFORE calling set_icon_with_as_template. Holding it across that (main-thread) \
             marshal is the 2026-08-25 P1 deadlock."
        );

        // And the marshal must not appear inside a live `icon.lock()` binding. Anchor on the
        // ordering: the cloned-out binding has to come before the set_icon call.
        let clone_at = body.find("icon.as_ref().cloned()").expect("checked above");
        let set_icon_at = body
            .find("set_icon_with_as_template")
            .expect("reconcile still swaps the glyph");
        assert!(
            clone_at < set_icon_at,
            "the icon handle must be cloned out (and the lock released) BEFORE \
             set_icon_with_as_template is called, not after."
        );

        // The lock must be released before the marshal, so no `lock()` call may appear between
        // the clone-out and the marshal — that would be a re-acquire spanning the wait.
        let between = &body[clone_at..set_icon_at];
        assert!(
            !between.contains(".lock()"),
            "a mutex is acquired between cloning the icon handle and the main-thread marshal: \
             {between:?} — that re-creates the deadlock this guard exists to prevent."
        );
    }

    /// The readout reports what the fold APPLIED and the map it folded, and follows a removal
    /// (the `forget_workspace` path) back to neutral. Driven through the real `reconcile`; with no
    /// tray icon built it changes `applied` and skips the AppKit swap.
    #[cfg(debug_assertions)]
    #[test]
    fn the_debug_readout_reports_the_applied_alarm_and_the_folded_map() {
        use super::{debug_snapshot, reconcile, AlarmState, TrayState};
        use crate::status_broadcaster::WorkspaceState;

        let state = TrayState::default();
        let empty = debug_snapshot(&state);
        assert_eq!(empty.applied, AlarmState::Neutral);
        assert!(empty.workspaces.is_empty());

        {
            let mut m = state.states.lock().unwrap();
            m.insert("ws-b".into(), WorkspaceState::Running);
            m.insert("ws-a".into(), WorkspaceState::AwaitingInput);
        }
        reconcile(&state);
        let lit = debug_snapshot(&state);
        assert_eq!(lit.applied, AlarmState::Attention);
        assert_eq!(
            lit.workspaces
                .iter()
                .map(|(k, v)| (k.as_str(), *v))
                .collect::<Vec<_>>(),
            [
                ("ws-a", WorkspaceState::AwaitingInput),
                ("ws-b", WorkspaceState::Running)
            ],
            "every workspace, sorted by id, with the state the tray folded"
        );

        state.states.lock().unwrap().remove("ws-a");
        reconcile(&state);
        let after = debug_snapshot(&state);
        assert_eq!(
            after.applied,
            AlarmState::Neutral,
            "closing the awaiting one clears it"
        );
        assert_eq!(after.workspaces.len(), 1);

        // The wire shape the bridge reads.
        let json = serde_json::to_value(&lit).unwrap();
        assert_eq!(json["applied"], "attention");
        assert_eq!(json["workspaces"]["ws-a"], "awaiting_input");
    }

    #[test]
    fn embedded_glyphs_decode() {
        // Confirms image-png is enabled + the two bundled glyphs are valid PNGs (the swap
        // path's Image::from_bytes will succeed at runtime).
        assert!(Image::from_bytes(super::NEUTRAL_GLYPH).is_ok());
        assert!(Image::from_bytes(super::ATTENTION_GLYPH).is_ok());
    }
}
