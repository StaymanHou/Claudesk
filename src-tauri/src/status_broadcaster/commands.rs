//! Runtime wiring for the status broadcaster: take WP3's held `mpsc::Receiver`,
//! drain it on a dedicated thread, and emit each mapped [`super::WorkspaceStatusUpdate`]
//! on the `workspace-status` Tauri event channel.
//!
//! The pure transform ([`super::to_update`], [`super::event_to_state`],
//! [`super::WorkspaceRegistry`]) lives in [`super`]; this module adds only the
//! runtime-dependent pieces — the `AppHandle`-bound `emit`, the drain thread, and
//! the managed [`SharedRegistry`]. Mirrors `hook_socket::commands`' split (pure
//! parse/IO-loop in the parent, launch wiring here).
//!
//! ## Receiver hand-off (the WP3→WP4 seam)
//! WP3's `HookSocketState.receiver` is a `Mutex<Option<Receiver<HookEvent>>>` — the
//! event stream parked there, undrained. [`start_broadcaster`] does
//! `receiver.lock().take()` to OWN the receiver, then spawns a `std::thread` that
//! loops `rx.recv()`. A blocking `mpsc::Receiver` is the same shape as WP3's
//! blocking `UnixListener` — a dedicated thread is the simplest correct owner (WP1's
//! listener verdict, applied to the consumer side). The thread holds a cloned
//! `AppHandle` for `emit`. A closed channel (`recv` `Err`) means the socket listener
//! shut down → the drain thread exits cleanly.

use std::path::Path;
use std::sync::mpsc::Receiver;
use std::thread;

use tauri::{AppHandle, Emitter, Manager, State};

use super::{
    canonical_key, event_to_state, state_label, Attention, SharedRegistry, WorkspaceRegistry,
};
use crate::hook_socket::HookEvent;
use crate::status_log::{
    format_agent_detail, format_event_detail, format_event_line, format_fully_idle_detail,
    StatusLog,
};

/// The Tauri event name every status surface (M4 filmstrip, M5 PiP, M6 menu-bar)
/// subscribes to. The single broadcast channel — defined here, mirrored verbatim by
/// WP6's frontend `listen("workspace-status", …)`.
pub const STATUS_EVENT: &str = "workspace-status";

/// One `status-channel.log` line for a drained hook event: the base line plus the
/// background-task tail on `Stop` (M16.5 WP1). Both drain-loop log sites call this, so the
/// tail cannot be dropped at one of them while every test stays green (M16.5 WP4).
///
/// M19 WP6: a TAGGED line (an `agy` hook line) also prints ` agent=<tag>`, and its `Stop` tail is
/// the one its vocabulary reads: CC's ` bg=… bg_types=…` for the native vocabulary, else
/// ` fully_idle=…` (an `agy` line carries no background count, so `bg=0` beside
/// `mapped=background_work` read as a contradiction). An untagged CC line is byte-identical.
pub(super) fn hook_event_line(
    event: &HookEvent,
    mapped: Option<&str>,
    resolved: Option<&str>,
) -> String {
    let native = crate::agent::event_agent(event.agent.as_deref())
        .is_some_and(|a| a.hook_vocabulary() == crate::agent::HookVocabulary::Native);
    let stop_tail = if native {
        format_event_detail(
            &event.hook_event_name,
            event.background_task_count,
            event.background_task_types.as_deref(),
        )
    } else {
        format_fully_idle_detail(&event.hook_event_name, event.fully_idle)
    };
    format_event_line(
        event.timestamp,
        &event.hook_event_name,
        &event.cwd,
        mapped,
        resolved,
    ) + &format_agent_detail(event.agent.as_deref())
        + &stop_tail
}

/// Start the broadcaster: own the `HookEvent` receiver and spawn the drain thread
/// that maps each event through the [`WorkspaceRegistry`] and emits the resulting
/// [`WorkspaceStatusUpdate`](super::WorkspaceStatusUpdate) on [`STATUS_EVENT`].
///
/// The `app` carries the managed [`SharedRegistry`] (registered via
/// [`init_registry`] before this is called); the drain thread reads it per event so
/// a future WP6 register/deregister command and the broadcaster share one instance.
/// Returns the drain thread's [`JoinHandle`](thread::JoinHandle) — the caller may
/// hold it (its lifetime is tied to the running app) or detach it. There is no error
/// channel: the spawn either succeeds or panics via `.expect`. The double-start guard
/// (the `Receiver` can only be taken once) lives at the `lib.rs` call site, not here.
pub fn start_broadcaster(app: AppHandle, receiver: Receiver<HookEvent>) -> thread::JoinHandle<()> {
    // M6 WP1: resolve the status-channel log path ONCE at thread start (not per event).
    // `app_data_dir()` is per-identity (`com.claudesk.app` vs `.dev`), so the log is
    // isolated like settings.json / hook.sock. A failure to resolve the dir → no
    // logger (None); telemetry is best-effort and must never block the drain thread.
    let status_log = app
        .path()
        .app_data_dir()
        .ok()
        .map(|dir| StatusLog::new(&dir));
    // Startup breadcrumb so the operator (and WP2's repro) knows exactly where to read,
    // including from the launchd-launched prod `.app` where stderr is invisible.
    if let Some(log) = &status_log {
        log.write_line(&format!(
            "- STATUS broadcaster-start log={}",
            log.path().display()
        ));
    }
    thread::Builder::new()
        .name("claudesk-status-broadcaster".into())
        .spawn(move || drain_loop(app, receiver, status_log))
        .expect("failed to spawn status-broadcaster drain thread")
}

/// The drain-loop body — extracted so it reads top-to-bottom and so the per-event
/// transform path is obvious. Blocks on `rx.recv()`; for each event, locks the
/// managed registry, runs the pure [`super::to_update`] transform, and emits the result if
/// the event mapped to a state AND its cwd resolved to an open workspace (otherwise
/// the event is silently dropped — not an error). A `recv` `Err` (sender dropped =
/// socket listener gone) ends the loop cleanly.
fn drain_loop(app: AppHandle, receiver: Receiver<HookEvent>, status_log: Option<StatusLog>) {
    while let Ok(event) = receiver.recv() {
        // Resolve + transform under a short registry lock, then drop the lock before
        // emitting (emit must not hold the registry mutex). The canonical `to_update`
        // is the single source of truth for the emit; M6 WP1 ALSO computes the two
        // decisions SEPARATELY (mapped state, resolved id) for telemetry, so a line
        // can distinguish a never-mapped event from a Stop that arrived but whose cwd
        // matched no open workspace (the cwd-match-miss prime suspect).
        let (mapped, resolved, update) = {
            let registry = match app.try_state::<SharedRegistry>() {
                Some(r) => r,
                None => {
                    // Registry not managed (should not happen — init_registry runs
                    // in setup before start_broadcaster). Drop the event rather
                    // than panic; status stays Unknown, never inferred.
                    eprintln!(
                        "[claudesk] status-broadcaster: registry not in state; dropping event"
                    );
                    if let Some(log) = &status_log {
                        log.write_line(&hook_event_line(
                            &event,
                            event_to_state(&event).map(state_label),
                            None,
                        ));
                    }
                    continue;
                }
            };
            let mut reg = match registry.lock() {
                Ok(r) => r,
                Err(poisoned) => poisoned.into_inner(), // a poisoned lock is still readable
            };
            // M16.5 WP4: recorded BEFORE emitting, under the same lock, so a promotion racing
            // this event compares against it; M17 WP4: stamped with any live link overlay.
            super::drain_step(&mut reg, &event)
        };

        // M6 WP1: one telemetry line per drained event (best-effort; never blocks).
        if let Some(log) = &status_log {
            log.write_line(&hook_event_line(
                &event,
                mapped.map(state_label),
                resolved.as_deref(),
            ));
        }

        if let Some(update) = update {
            if let Some(registry) = app.try_state::<SharedRegistry>() {
                if let Err(e) = super::emit_settled(&registry, update, &|u| emit_raw(&app, u)) {
                    eprintln!("[claudesk] status-broadcaster: emit failed: {e}");
                }
            }
        }
    }
    // recv returned Err: the hook-socket sender was dropped (listener shut down).
    // Exit cleanly — nothing more will arrive.
}

/// The app's [`super::LinkEdgeSink`] for the remote row keyed `key` on `host` (M17 WP4): apply the
/// edge to the managed registry ([`super::apply_link_edge`]) and emit the result on
/// [`STATUS_EVENT`], so the filmstrip, PiP and tray all see it on the one stream.
pub fn link_edge_sink(app: AppHandle, key: String, host: String) -> super::LinkEdgeSink {
    std::sync::Arc::new(move |edge| {
        let Some(registry) = app.try_state::<SharedRegistry>() else {
            return;
        };
        super::apply_link_edge(&registry, &key, &host, edge, &|u| {
            if let Err(e) = emit_raw(&app, u) {
                eprintln!("[claudesk] status-broadcaster: link overlay {e}");
            }
        });
    })
}

/// THE one `emit` of [`STATUS_EVENT`]. ⚠️ Every caller goes through [`super::emit_settled`]
/// (directly, or inside [`super::apply_link_edge`]), so the last update on the wire is always the
/// registry's current view (paydown-2026-11-27 WP10). Pinned by
/// `every_status_emit_is_settled`.
fn emit_raw(app: &AppHandle, update: &super::WorkspaceStatusUpdate) -> Result<(), String> {
    app.emit(STATUS_EVENT, update)
        .map_err(|e| format!("workspace-status emit failed: {e}"))
}

/// The managed [`SharedRegistry`] WP4 registers at launch. Empty until WP6 wires
/// workspace-open → `register` / close → `deregister`; the broadcaster emits nothing
/// until a workspace's project path is registered (an unmatched cwd is dropped). Kept
/// here so the registry's construction lives with its consumer.
pub fn init_registry() -> SharedRegistry {
    std::sync::Mutex::new(WorkspaceRegistry::new())
}

/// Register an open workspace's project path → `workspace_id` so the broadcaster's
/// cwd→workspace match can resolve hook events fired from that project dir. Called
/// by the frontend on workspace-open (M3 WP6). The path is canonicalized inside
/// [`WorkspaceRegistry::register`], matching how `resolve` canonicalizes the
/// incoming hook `cwd`.
///
/// A poisoned lock is surfaced as an error rather than swallowed (the never-swallow
/// IPC lesson) — a failed registration means status stays Unknown for that
/// workspace, which the frontend shows honestly.
#[tauri::command]
pub fn workspace_register(
    app: AppHandle,
    registry: State<'_, SharedRegistry>,
    project_path: String,
    workspace_id: String,
    agent: String,
) -> Result<(), String> {
    // M19 WP5: parse BEFORE touching the registry, so a refused value registers nothing.
    let agent = register_agent(&agent)?;
    // M6 WP1: log the canonical registry key on register so a later Stop's
    // resolved/missed cwd can be compared against the key actually stored — the
    // canonicalization seam is the cwd-match-miss prime suspect.
    log_registry_mutation(
        &app,
        "register",
        Some(&workspace_id),
        &project_path,
        Some(agent.as_wire()),
    );
    let open_count = {
        let mut reg = registry
            .lock()
            .map_err(|_| "workspace registry lock poisoned".to_string())?;
        reg.register(Path::new(&project_path), workspace_id, agent);
        reg.len()
    }; // drop the registry lock before the AppKit reconcile (don't hold it across a window op).
       // M6 WP9 Phase 2: a workspace just opened — reconcile the `On`-mode PiP visibility against
       // the new count (shows the pinned panel once ≥1 workspace is open). No-op in Auto/Off.
       // This command body runs on the main thread, so the AppKit show inside is safe.
    crate::pip::commands::reconcile_pip_for_workspace_count(&app, open_count);
    Ok(())
}

/// M19 WP5 — `workspace_register`'s `agent` argument, parsed STRICTLY (`Agent::from_wire`): the
/// frontend sends `Workspace.agent`, which the row's read rule already made a known agent, so an
/// unknown value is a caller bug and is refused by name rather than read as Claude Code (which
/// would route CC events to a workspace running something else).
fn register_agent(value: &str) -> Result<crate::agent::Agent, String> {
    crate::agent::Agent::from_wire(value).ok_or_else(|| {
        format!(
            "workspace_register: unknown agent {value:?} (expected {})",
            crate::agent::known_agents()
        )
    })
}

/// Deregister a closed workspace by its project path (M3 WP6, workspace-close). A
/// path not present is a no-op (the underlying `HashMap::remove`); a poisoned lock
/// is surfaced, never swallowed.
#[tauri::command]
pub fn workspace_deregister(
    app: AppHandle,
    registry: State<'_, SharedRegistry>,
    project_path: String,
) -> Result<(), String> {
    // M6 WP1: log the deregister canonical key (a workspace closing should remove the
    // mapping a subsequent Stop would have resolved against).
    log_registry_mutation(&app, "deregister", None, &project_path, None);
    let (open_count, closed_workspace_id) = {
        let mut reg = registry
            .lock()
            .map_err(|_| "workspace registry lock poisoned".to_string())?;
        // M7: resolve the closing workspace's id BEFORE removing it, so the tray can drop
        // it from the alarm map (else a workspace that was AwaitingInput at close keeps the
        // menu-bar glyph lit forever). An exact key lookup, so a remote row's id is found too
        // (M17 WP4: an event resolve never matches a remote key without an origin).
        let closed_id = reg.workspace_id_for(Path::new(&project_path));
        reg.deregister(Path::new(&project_path));
        (reg.len(), closed_id)
    }; // drop the registry lock before the AppKit reconcile (don't hold it across a window op).
       // M16.5 WP5 (5.7): the picker sorts by when a project was last CLOSED. Outside the
       // registry lock; best-effort, so a failed write never fails the close.
    crate::config_store::commands::record_closed_best_effort(
        &app,
        vec![std::path::PathBuf::from(&project_path)],
    );
    // M7: forget the closed workspace's last state so the aggregate alarm re-folds without it.
    if let Some(ws_id) = closed_workspace_id {
        crate::tray::commands::forget_workspace(&app, &ws_id);
    }
    // M6 WP9 Phase 2: a workspace just closed — reconcile the `On`-mode PiP visibility against
    // the new count (hides the pinned panel when the count returns to 0). No-op in Auto/Off.
    // This command body runs on the main thread, so the AppKit hide inside is safe.
    crate::pip::commands::reconcile_pip_for_workspace_count(&app, open_count);
    Ok(())
}

/// Show a workspace as needing the operator while its turn sits at a verify-human pause
/// (M16.5 WP4). The workflow-gated frontend calls this after its turn-end read; the
/// promotion travels back out on [`STATUS_EVENT`] so the filmstrip, PiP and tray agree.
///
/// Returns `true` if applied, `false` if refused because the workspace's latest event is no
/// longer the `Stop` named by `stop_event_at` (see [`WorkspaceRegistry::promote`]). A
/// refusal is a normal outcome, not an error.
///
/// Sync and non-blocking: no lock is held across an emit and nothing waits (`emit_settled` re-reads
/// the registry between emits) (`sync_commands_do_not_block`).
#[tauri::command]
pub fn workspace_status_promote(
    app: AppHandle,
    registry: State<'_, SharedRegistry>,
    workspace_id: String,
    stop_event_at: u64,
) -> Result<bool, String> {
    let promoted = registry
        .lock()
        .map_err(|_| "workspace registry lock poisoned".to_string())?
        .promote(&workspace_id, stop_event_at, Attention::VerifyHuman);
    // The lock is dropped at the end of the statement above, before the emit. The
    // compare-and-set orders the REGISTRY, not the emits: a newer hook event recorded and
    // emitted between that unlock and this emit can arrive first. `emit_settled` then re-reads
    // the registry after this emit and re-emits its current view, so the stale overlay never
    // stays on the wire (paydown-2026-11-27 WP10). ⚠️ Emitting under the lock is NOT the fix:
    // this is a main-thread command and the tray listener runs on `emit`, which is the
    // lock-held-across-a-marshal shape `sync_commands_do_not_block` cannot see.
    let Some(update) = promoted else {
        return Ok(false);
    };
    super::emit_settled(&registry, update, &|u| emit_raw(&app, u))?;
    Ok(true)
}

/// What every surface should show right now, for each open workspace with a record
/// ([`WorkspaceRegistry::snapshot`]). A surface that mounts late (the PiP webview: built on its
/// first show, reloaded if its WebKit process dies) folds this once after subscribing to
/// [`STATUS_EVENT`], so it agrees with the surfaces that saw every event (2026-12-15). Read-only:
/// one short lock, no emit, nothing waits (`sync_commands_do_not_block`).
#[tauri::command]
pub fn workspace_status_snapshot(
    registry: State<'_, SharedRegistry>,
) -> Result<Vec<super::WorkspaceStatusUpdate>, String> {
    Ok(registry
        .lock()
        .map_err(|_| "workspace registry lock poisoned".to_string())?
        .snapshot())
}

/// Clear every live display overlay at once (M16.5 WP4). The frontend calls this when the
/// M10.9 workflow gate turns OFF. Returns how many workspaces were cleared.
#[tauri::command]
pub fn workspace_status_clear_attention(
    app: AppHandle,
    registry: State<'_, SharedRegistry>,
) -> Result<usize, String> {
    let cleared = registry
        .lock()
        .map_err(|_| "workspace registry lock poisoned".to_string())?
        .clear_attention();
    let count = cleared.len();
    for update in cleared {
        super::emit_settled(&registry, update, &|u| emit_raw(&app, u))?;
    }
    Ok(count)
}

/// M6 WP1 helper: best-effort telemetry of a registry mutation — resolves the status
/// log from `app_data_dir()` and writes one `REGISTRY` line with the canonicalized key
/// (the same `canonical_key` the registry stores/resolves on). Swallows a missing
/// data-dir; never errors the command.
fn log_registry_mutation(
    app: &AppHandle,
    op: &str,
    workspace_id: Option<&str>,
    raw_path: &str,
    agent: Option<&str>,
) {
    if let Ok(dir) = app.path().app_data_dir() {
        let key = canonical_key(Path::new(raw_path));
        StatusLog::new(&dir).write_line(&crate::status_log::format_registry_line(
            crate::status_log::now_ms(),
            op,
            workspace_id,
            raw_path,
            &key,
            agent,
        ));
    }
}

#[cfg(test)]
mod tests {

    /// M19 WP6 — the register CALLER (an `AppHandle` command no unit test reaches) logs the
    /// parsed agent on its `REGISTRY` line; a deregister logs none.
    #[test]
    fn registry_log_callers_pass_the_agent() {
        let src = include_str!("commands.rs");
        let production = src.split("#[cfg(test)]").next().unwrap_or(src);
        let flat: String = production
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<String>()
            .split_whitespace()
            .collect();
        assert!(
            flat.contains(
                "log_registry_mutation(&app,\"register\",Some(&workspace_id),&project_path,Some(agent.as_wire()),);"
            ),
            "workspace_register no longer logs the registered agent"
        );
        assert!(
            flat.contains("log_registry_mutation(&app,\"deregister\",None,&project_path,None);"),
            "workspace_deregister's REGISTRY line changed shape"
        );
    }

    /// M19 WP5: `workspace_register`'s agent is parsed STRICTLY. A known wire value is that agent;
    /// anything else is refused with an error that names the value (never read as Claude Code).
    #[test]
    fn register_agent_parses_strictly_and_names_a_refused_value() {
        for a in crate::agent::Agent::ALL {
            assert_eq!(super::register_agent(a.as_wire()), Ok(a));
        }
        for bad in ["codex", "", "Agy", " claude"] {
            let err = super::register_agent(bad).unwrap_err();
            assert!(err.contains(&format!("{bad:?}")), "{err}");
            assert!(err.contains(&crate::agent::known_agents()), "{err}");
        }
    }

    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    use crate::hook_socket::{bind_listener, spawn_listener};
    use crate::status_broadcaster::{to_update, WorkspaceState};
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    /// How many calls in `dense` (whitespace-free code) emit the status event: every `Emitter`
    /// method (`emit`, `emit_to`, `emit_filter`, the `emit_str` forms), as a method or as
    /// `Emitter::emit(&app, …)`, naming the event by constant or by its literal. ⚠️ Blind to the
    /// constant imported under another name.
    fn status_emits(dense: &str) -> usize {
        regex::Regex::new(
            r#"\bemit(?:_str)?(?:_to|_filter)?\((?:[^;{}]*?,)?(?:(?:\w+::)*STATUS_EVENT|"workspace-status"),"#,
        )
        .unwrap()
        .find_iter(dense)
        .count()
    }

    /// Whether the code right after `before` sits INSIDE the parentheses of an `emit_settled(` or
    /// `apply_link_edge(` call. ⚠️ Not "after one in the same statement": the body of
    /// `if emit_settled(…).is_err() { … }` is after the call, and unsettled.
    fn inside_a_settle(before: &str) -> bool {
        ["emit_settled(", "apply_link_edge("].iter().any(|call| {
            before.rfind(call).is_some_and(|at| {
                let mut depth = 0i32;
                before[at + call.len() - 1..].chars().all(|c| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth > 0
                })
            })
        })
    }

    #[test]
    fn status_emits_counts_every_spelling_and_nothing_else() {
        for one in [
            "app.emit(STATUS_EVENT,u)",
            "app.emit(super::commands::STATUS_EVENT,u)",
            "app.emit(\"workspace-status\",u)",
            "app.emit_to(\"main\",STATUS_EVENT,u)",
            "app.emit_to(EventTarget::webview(\"main\"),STATUS_EVENT,u)",
            "app.emit_filter(STATUS_EVENT,u,|_|true)",
            "app.emit_str(STATUS_EVENT,u)",
            "Emitter::emit(&app,STATUS_EVENT,u)",
            "tauri::Emitter::emit_to(&app,\"main\",STATUS_EVENT,u)",
        ] {
            assert_eq!(status_emits(one), 1, "{one}");
        }
        for none in [
            "app.emit(PIP_MODE_EVENT,u)",
            "app.listen(STATUS_EVENT,move|e|{})",
            "emit_raw(&app,u)",
            "app.emit(OTHER,u);app.listen(STATUS_EVENT,f)",
        ] {
            assert_eq!(status_emits(none), 0, "{none}");
        }
    }

    #[test]
    fn inside_a_settle_means_an_argument_of_the_call() {
        assert!(inside_a_settle("super::emit_settled(&r,u,&|u|"));
        assert!(inside_a_settle(
            "super::apply_link_edge(&r,&k,&h,edge,&|u|{ifletErr(e)="
        ));
        assert!(!inside_a_settle("ifsuper::emit_settled(&r,u,&f).is_err(){"));
        assert!(!inside_a_settle("letu=x;"));
    }

    /// paydown-2026-11-27 WP10: [`emit_raw`] is THE `STATUS_EVENT` emit, and every use of it sits
    /// inside an `emit_settled(` or `apply_link_edge(` call (both settle), so no path can put a
    /// superseded update last on the wire. Any other emit of `STATUS_EVENT` in the crate's
    /// production code, in any spelling [`status_emits`] knows, fails this.
    #[test]
    fn every_status_emit_is_settled() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![root.clone()];
        let mut emits = Vec::new();
        while let Some(p) = files.pop() {
            if p.is_dir() {
                for e in std::fs::read_dir(&p).unwrap() {
                    files.push(e.unwrap().path());
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                let src = std::fs::read_to_string(&p).unwrap();
                let dense = crate::test_support::dense(crate::test_support::production_text(&src));
                for _ in 0..status_emits(&dense) {
                    emits.push(p.display().to_string());
                }
            }
        }
        assert_eq!(
            emits.len(),
            1,
            "exactly one STATUS_EVENT emit in the crate: {emits:?}"
        );
        assert!(
            emits[0].ends_with("status_broadcaster/commands.rs"),
            "{emits:?}"
        );

        let dense = crate::test_support::dense(crate::test_support::production_text(include_str!(
            "commands.rs"
        )));
        let def = dense.find("fnemit_raw(").expect("emit_raw is defined here");
        assert!(
            dense[def..].starts_with("fnemit_raw(app:&AppHandle,update:&super::WorkspaceStatusUpdate)->Result<(),String>{app.emit(STATUS_EVENT,update)"),
            "emit_raw holds the one emit: {}",
            &dense[def..def + 200]
        );
        let uses: Vec<usize> = dense
            .match_indices("emit_raw(")
            .map(|(i, _)| i)
            .filter(|&i| i != def + "fn".len())
            .collect();
        assert!(
            uses.len() >= 4,
            "the drain, the link edge, promote, clear: {uses:?}"
        );
        for i in uses {
            assert!(
                inside_a_settle(&dense[..i]),
                "an emit_raw use outside a settle: …{}",
                &dense[i.saturating_sub(160)..i]
            );
        }
        // And `apply_link_edge` itself settles.
        let edge = crate::test_support::dense_production_fn(
            include_str!("mod.rs"),
            "pub fn apply_link_edge(",
        );
        assert!(edge.contains("emit_settled(registry,u,"), "{edge}");
    }

    // The drain loop's emit is AppHandle-bound, so the end-to-end test exercises the
    // full WP3→WP4 transform PATH without a Tauri app: bind a real socket (WP3
    // plumbing), write hook lines, and assert the broadcaster's pure transform
    // (to_update over the registry) yields the expected updates. The emit itself is
    // a single `app.emit` line covered by the Tauri runtime, not unit-tested here
    // (the design property: to_update is the only logic, emit is plumbing).
    #[test]
    fn end_to_end_socket_to_transform_registered_emitted_unregistered_dropped() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = bind_listener(&sock).unwrap();
        let (tx, rx) = mpsc::channel::<HookEvent>();
        let _handle = spawn_listener(listener, tx);

        // Registry with one registered workspace (a real temp dir so canonicalize
        // succeeds on both register and resolve sides).
        let ws_dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            ws_dir.path(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let ws_cwd = ws_dir.path().to_string_lossy().to_string();

        // Write three lines through the real socket: a registered-cwd
        // UserPromptSubmit (→ Running, emitted), a registered-cwd Notification
        // (→ AwaitingInput, emitted), and an unregistered-cwd Stop (dropped).
        let mut client = UnixStream::connect(&sock).unwrap();
        client
            .write_all(
                format!(
                    "{{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"prompt\":\"go\"}}\n"
                )
                .as_bytes(),
            )
            .unwrap();
        client
            .write_all(
                format!(
                    "{{\"hook_event_name\":\"Notification\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"message\":\"perm?\"}}\n"
                )
                .as_bytes(),
            )
            .unwrap();
        client
            .write_all(b"{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"/unregistered/path\"}\n")
            .unwrap();
        client.shutdown(std::net::Shutdown::Both).unwrap();

        // Drain the receiver the way the broadcaster would (transform per event),
        // collecting the updates that WOULD be emitted.
        let mut emitted = Vec::new();
        // Expect exactly 3 events to arrive on the channel (all parse); the
        // transform drops the unregistered one.
        for _ in 0..3 {
            let ev = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("event should arrive");
            if let Some(update) = to_update(&ev, &reg) {
                emitted.push(update);
            }
        }
        // No fourth event.
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());

        // Exactly two updates emitted (the registered UPS + Notification); the
        // unregistered Stop produced no update.
        assert_eq!(
            emitted.len(),
            2,
            "two registered events should emit; the unregistered Stop is dropped"
        );
        assert_eq!(emitted[0].workspace_id, "ws-1");
        assert_eq!(emitted[0].state, WorkspaceState::Running);
        assert_eq!(emitted[0].last_output_snippet.as_deref(), Some("go"));
        assert_eq!(emitted[1].workspace_id, "ws-1");
        assert_eq!(emitted[1].state, WorkspaceState::AwaitingInput);
        assert_eq!(emitted[1].last_output_snippet.as_deref(), Some("perm?"));
    }

    /// M13.5 WP2 verify-codify: the **consuming-surface** regression test for the
    /// `agent_completed` fix. Codifies the verify-self run that was performed by hand
    /// through the live `AF_UNIX` socket — same shape, same seam (real socket →
    /// `to_update` over a registry), so it now runs on every `cargo test`.
    ///
    /// This test exists at THIS level, not only as a `event_to_state` unit test, because
    /// the fix's whole point is what the status *surfaces* render: `to_update` is the
    /// function the filmstrip / PiP / tray broadcast is built from, and a `None` from it
    /// is what makes a dot hold its prior colour. A unit test on the classifier alone
    /// cannot show that the event is dropped rather than emitted-as-something.
    ///
    /// ⚠️ **The negative control is the load-bearing half.** Asserting only that
    /// `agent_completed` is dropped would pass equally if the fix had over-suppressed
    /// *every* agent notification — so `agent_needs_input` is asserted to still emit
    /// `AwaitingInput` in the same stream. ⚠️ And an unknown type is asserted to STILL
    /// fall back to `AwaitingInput`: that conservative default is load-bearing (never
    /// silently swallow a future input-needed type) and must not be weakened to get the
    /// `agent_completed` behaviour.
    ///
    /// ⚠️ **Why this test is the primary evidence rather than a live capture:** a real
    /// backgrounded `Agent`-tool run at verify-human emitted NO `agent_completed` (its only
    /// notification was `idle_prompt`), so the defect could not be reproduced on demand.
    /// The type is real — 3 live captures in the corpus, one of them the reported defect —
    /// but the emitter appears to be a background CC *session*, not an in-turn subagent.
    /// See `SURFACE-2026-08-21-NOTIFICATION-TYPE-FALLBACK-IS-WRONG-FOR-COMPLETION-TYPES`.
    #[test]
    fn end_to_end_socket_agent_completed_is_dropped_while_agent_needs_input_still_emits() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = bind_listener(&sock).unwrap();
        let (tx, rx) = mpsc::channel::<HookEvent>();
        let _handle = spawn_listener(listener, tx);

        let ws_dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            ws_dir.path(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let ws_cwd = ws_dir.path().to_string_lossy().to_string();

        // The verify-self sequence, verbatim in shape: establish Idle, then deliver the
        // agent-completion notification (must be DROPPED — the fix), then the sibling
        // agent-needs-input notification (must still EMIT — the negative control), then
        // an unknown type (must still emit — the preserved honest fallback).
        let mut client = UnixStream::connect(&sock).unwrap();
        for line in [
            format!("{{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\"}}\n"),
            format!("{{\"hook_event_name\":\"Notification\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"notification_type\":\"agent_completed\"}}\n"),
            format!("{{\"hook_event_name\":\"Notification\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"notification_type\":\"agent_needs_input\"}}\n"),
            format!("{{\"hook_event_name\":\"Notification\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"notification_type\":\"a_type_cc_adds_later\"}}\n"),
        ] {
            client.write_all(line.as_bytes()).unwrap();
        }
        // Best-effort: the listener may already have closed its side, so `shutdown` can
        // fail with NotConnected. The assertions below are what matter, not the shutdown.
        let _ = client.shutdown(std::net::Shutdown::Both);

        // All 4 lines parse and arrive; the transform decides which produce updates.
        let mut emitted = Vec::new();
        for _ in 0..4 {
            let ev = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("event should arrive");
            if let Some(update) = to_update(&ev, &reg) {
                emitted.push(update);
            }
        }
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());

        // Stop → Idle, agent_completed → DROPPED, agent_needs_input → AwaitingInput,
        // unknown → AwaitingInput. Three updates from four events: the dropped one is
        // the fix, and its absence here is the whole assertion.
        let states: Vec<WorkspaceState> = emitted.iter().map(|u| u.state).collect();
        assert_eq!(
            states,
            vec![
                WorkspaceState::Idle,
                WorkspaceState::AwaitingInput,
                WorkspaceState::AwaitingInput,
            ],
            "agent_completed must be dropped (no update between Idle and the two \
             AwaitingInputs); agent_needs_input and an unknown type must both still emit"
        );
        // Pin the count explicitly too: 4 events in, 3 updates out.
        assert_eq!(
            emitted.len(),
            3,
            "exactly one of the four events (agent_completed) must produce no update"
        );
        assert!(emitted.iter().all(|u| u.workspace_id == "ws-1"));
    }

    #[test]
    fn hook_event_line_threads_each_wire_field_into_its_own_slot() {
        // M16.5 WP1, reshaped at WP4. Both drain-loop log sites call `hook_event_line`, and
        // the drain loop needs a live app, so this pins the threading at the builder: each
        // value lands in its own slot. Built from wire JSON, the shape the loop receives.
        let stop: HookEvent = serde_json::from_str(
            r#"{"hook_event_name":"Stop","session_id":"s","cwd":"/p","timestamp":7,"background_task_count":2,"background_task_types":["shell","monitor"]}"#,
        )
        .unwrap();
        assert_eq!(
            hook_event_line(&stop, Some("background_work"), Some("ws-1")),
            "7 STATUS event=Stop cwd=/p mapped=background_work resolved=ws-1 outcome=emitted bg=2 bg_types=shell,monitor"
        );

        // A non-Stop event carries no tail, so its line is byte-identical to the pre-WP1 one.
        let submit: HookEvent = serde_json::from_str(
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"s","cwd":"/p","timestamp":8,"prompt":"hi"}"#,
        )
        .unwrap();
        assert_eq!(
            hook_event_line(&submit, Some("running"), None),
            "8 STATUS event=UserPromptSubmit cwd=/p mapped=running resolved=none outcome=dropped"
        );

        // A pre-M16.5 wire line (no types) keeps its old tail exactly.
        let old_stop: HookEvent = serde_json::from_str(
            r#"{"hook_event_name":"Stop","session_id":"s","cwd":"/p","timestamp":9,"background_task_count":0}"#,
        )
        .unwrap();
        assert!(
            hook_event_line(&old_stop, Some("idle"), Some("ws-1")).ends_with(" bg=0 bg_types=-")
        );

        // M19 WP6: an `agy` line prints its agent, and its `Stop` prints `fully_idle`, never
        // CC's background count (which an `agy` line does not carry).
        let agy_stop: HookEvent = serde_json::from_str(
            r#"{"agent":"agy","hook_event_name":"Stop","session_id":"c","cwd":"/p","timestamp":10,"fully_idle":false}"#,
        )
        .unwrap();
        assert_eq!(
            hook_event_line(&agy_stop, Some("background_work"), Some("ws-2")),
            "10 STATUS event=Stop cwd=/p mapped=background_work resolved=ws-2 outcome=emitted agent=agy fully_idle=false"
        );
        let agy_start: HookEvent = serde_json::from_str(
            r#"{"agent":"agy","hook_event_name":"PreInvocation","session_id":"c","cwd":"/p","timestamp":11}"#,
        )
        .unwrap();
        assert_eq!(
            hook_event_line(&agy_start, Some("running"), Some("ws-2")),
            "11 STATUS event=PreInvocation cwd=/p mapped=running resolved=ws-2 outcome=emitted agent=agy"
        );
        // An EXPLICIT `claude` tag reads CC's vocabulary: the agent is printed, the tail is CC's.
        let tagged_cc_stop: HookEvent = serde_json::from_str(
            r#"{"agent":"claude","hook_event_name":"Stop","session_id":"s","cwd":"/p","timestamp":12,"background_task_count":1,"background_task_types":["shell"]}"#,
        )
        .unwrap();
        assert_eq!(
            hook_event_line(&tagged_cc_stop, Some("background_work"), Some("ws-1")),
            "12 STATUS event=Stop cwd=/p mapped=background_work resolved=ws-1 outcome=emitted agent=claude bg=1 bg_types=shell"
        );
        // An unknown tag (dropped everywhere) still logs what arrived, with the raw flag.
        let unknown: HookEvent = serde_json::from_str(
            r#"{"agent":"codex","hook_event_name":"Stop","session_id":"x","cwd":"/p","timestamp":13}"#,
        )
        .unwrap();
        assert_eq!(
            hook_event_line(&unknown, None, None),
            "13 STATUS event=Stop cwd=/p mapped=none resolved=none outcome=dropped agent=codex fully_idle=-"
        );
    }

    /// M13.5 WP2 Phase 3 — the **consuming-surface** test for the `BackgroundWork` state,
    /// at the same real-socket → `to_update` seam the other two end-to-end tests use.
    /// Codifies the live socket run performed by hand at verify-self: the emitted DTO is
    /// what the filmstrip / PiP / tray actually fold, so a unit test on `event_to_state`
    /// alone cannot show that the new state reaches a surface as `background_work`.
    ///
    /// ⚠️ The **clearing edge is the second half of the assertion**, not a bonus. This
    /// state has no completion event (CC emits nothing when a background job finishes —
    /// a `BackgroundTasksIdle` hook was requested upstream and closed as not planned), so
    /// the only thing that ever clears it is a later `Stop` with a zero count. If that
    /// stopped working the dot would stick purple forever — the same stuck-state class as
    /// the stale-blue defect Phase 1 fixed.
    #[test]
    fn end_to_end_socket_background_work_emits_then_clears_on_a_clean_stop() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = bind_listener(&sock).unwrap();
        let (tx, rx) = mpsc::channel::<HookEvent>();
        let _handle = spawn_listener(listener, tx);

        let ws_dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            ws_dir.path(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let ws_cwd = ws_dir.path().to_string_lossy().to_string();

        // The verify-self sequence verbatim: a turn ends with work outstanding (purple),
        // then a later turn ends clean (grey). The middle UserPromptSubmit is what makes
        // this a realistic two-turn stream rather than two adjacent Stops.
        let mut client = UnixStream::connect(&sock).unwrap();
        for line in [
            format!("{{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"background_task_count\":2}}\n"),
            format!("{{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"prompt\":\"next\"}}\n"),
            format!("{{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"background_task_count\":0}}\n"),
        ] {
            client.write_all(line.as_bytes()).unwrap();
        }
        // Best-effort: the listener may already have closed its side (NotConnected).
        let _ = client.shutdown(std::net::Shutdown::Both);

        let mut emitted = Vec::new();
        for _ in 0..3 {
            let ev = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("event should arrive");
            if let Some(update) = to_update(&ev, &reg) {
                emitted.push(update);
            }
        }
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());

        let states: Vec<WorkspaceState> = emitted.iter().map(|u| u.state).collect();
        assert_eq!(
            states,
            vec![
                WorkspaceState::BackgroundWork,
                WorkspaceState::Running,
                WorkspaceState::Idle,
            ],
            "a Stop with outstanding work must emit BackgroundWork to the surfaces, and a \
             later clean Stop must clear it back to Idle"
        );
        assert!(emitted.iter().all(|u| u.workspace_id == "ws-1"));
        // Pin the WIRE rendering too: the surfaces key on this string, so a serde drift
        // would leave every surface rendering the honest-but-wrong "unknown" grey dot.
        let wire = serde_json::to_value(emitted[0].state).unwrap();
        assert_eq!(wire, serde_json::Value::String("background_work".into()));
    }

    /// M16.5 WP4 Phase 1 — the consuming-surface test for the artifact-watch fix, at the
    /// same real-socket → `to_update` seam. Codifies the verify-self run, where hand-built
    /// `Stop` lines on the dev socket turned scratch-a's dot grey, then purple.
    ///
    /// The lines are the shape the real hook emits (`background_task_types` captured from
    /// `claudesk-hook.pl` at verify-self), so this also pins that the field survives the
    /// socket parse. A unit test on `event_to_state` builds the struct directly and cannot
    /// show that.
    #[test]
    fn end_to_end_socket_an_artifact_watch_emits_idle_and_real_work_still_emits_background_work() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = bind_listener(&sock).unwrap();
        let (tx, rx) = mpsc::channel::<HookEvent>();
        let _handle = spawn_listener(listener, tx);

        let ws_dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            ws_dir.path(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let ws_cwd = ws_dir.path().to_string_lossy().to_string();

        let mut client = UnixStream::connect(&sock).unwrap();
        for types in [
            r#"["monitor"]"#,
            r#"["shell"]"#,
            r#"["?"]"#,
            r#"["monitor"]"#,
        ] {
            let line = format!(
                "{{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"background_task_count\":1,\"background_task_types\":{types}}}\n"
            );
            client.write_all(line.as_bytes()).unwrap();
        }
        let _ = client.shutdown(std::net::Shutdown::Both);

        let mut emitted = Vec::new();
        for _ in 0..4 {
            let ev = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("event should arrive");
            if let Some(update) = to_update(&ev, &reg) {
                emitted.push(update);
            }
        }
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());

        let states: Vec<WorkspaceState> = emitted.iter().map(|u| u.state).collect();
        assert_eq!(
            states,
            vec![
                WorkspaceState::Idle,
                WorkspaceState::BackgroundWork,
                WorkspaceState::BackgroundWork,
                WorkspaceState::Idle,
            ],
            "a watch-only Stop must reach the surfaces as Idle, and a shell or unknown-type \
             task must still reach them as BackgroundWork"
        );
        assert!(emitted.iter().all(|u| u.workspace_id == "ws-1"));
    }

    /// **M13.5 WP3 — the turn-start discriminator, end-to-end through the real socket.**
    ///
    /// The consuming-surface test for this phase's integration boundary: the tray, PiP and
    /// filmstrip all read `WorkspaceStatusUpdate` off this emit path, so the DTO unit tests
    /// in `mod.rs` are necessary but not sufficient — they never exercise
    /// socket → parse → `to_update`.
    ///
    /// ⚠️ The stream is a **realistic multi-tool turn**, which is the shape that exposes the
    /// defect this field prevents. One turn contains ONE `UserPromptSubmit` and MANY
    /// `PostToolUse`s, and every one of them maps to `Running`. A consumer keying on
    /// `state == Running` would mark a turn start **four times here** (and hundreds of times
    /// in a real p95 turn); keying on `is_turn_start` marks it exactly once. Asserting the
    /// *count* — not just per-event values — is what makes that difference visible.
    #[test]
    fn end_to_end_socket_one_turn_start_per_turn_not_one_per_tool_call() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = bind_listener(&sock).unwrap();
        let (tx, rx) = mpsc::channel::<HookEvent>();
        let _handle = spawn_listener(listener, tx);

        let ws_dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            ws_dir.path(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let ws_cwd = ws_dir.path().to_string_lossy().to_string();

        // One turn: a prompt, three tool calls, then a clean end.
        let mut client = UnixStream::connect(&sock).unwrap();
        for line in [
            format!("{{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"prompt\":\"go\"}}\n"),
            format!("{{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\"}}\n"),
            format!("{{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\"}}\n"),
            format!("{{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\"}}\n"),
            format!("{{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"{ws_cwd}\",\"background_task_count\":0}}\n"),
        ] {
            client.write_all(line.as_bytes()).unwrap();
        }
        // Best-effort: the listener may already have closed its side (NotConnected).
        let _ = client.shutdown(std::net::Shutdown::Both);

        let mut emitted = Vec::new();
        for _ in 0..5 {
            let ev = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("event should arrive");
            if let Some(update) = to_update(&ev, &reg) {
                emitted.push(update);
            }
        }
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());

        // Four of the five events render as Running — this is the collision, on the wire.
        let running = emitted
            .iter()
            .filter(|u| u.state == WorkspaceState::Running)
            .count();
        assert_eq!(
            running, 4,
            "one UserPromptSubmit + three PostToolUse all map to Running — the collision \
             this field exists to disambiguate"
        );

        // ...but exactly ONE of them begins a turn.
        let turn_starts = emitted
            .iter()
            .filter(|u| u.is_turn_start == Some(true))
            .count();
        assert_eq!(
            turn_starts, 1,
            "a turn has exactly ONE start; keying a marker on state==Running would place {running} \
             markers in this single turn"
        );

        // And it is the FIRST event, not an arbitrary one of the four.
        assert_eq!(emitted[0].is_turn_start, Some(true));
        assert!(
            emitted[1..].iter().all(|u| u.is_turn_start == Some(false)),
            "no event after the prompt may claim a turn start"
        );

        // Pin the WIRE key too: the surfaces read this JSON, so a serde drift on the field
        // name would silently stop every marker from ever being placed.
        let wire = serde_json::to_value(&emitted[0]).unwrap();
        assert_eq!(wire["is_turn_start"], serde_json::Value::Bool(true));
        assert_eq!(wire["state"], serde_json::Value::String("running".into()));
    }

    #[test]
    fn init_registry_starts_empty() {
        let reg = init_registry();
        assert_eq!(reg.lock().unwrap().len(), 0);
    }

    // The workspace_register / workspace_deregister commands are thin lock+call
    // wrappers over WorkspaceRegistry::register/deregister (themselves tested in
    // mod.rs). State<'_, _> injection needs a live Tauri app, so these tests
    // exercise the exact lock-then-mutate path the commands run by operating on a
    // raw SharedRegistry (what init_registry returns + what the app manages),
    // proving the register→resolve→deregister→miss lifecycle through the same
    // Mutex<WorkspaceRegistry> the commands lock.
    #[test]
    fn register_then_resolve_then_deregister_lifecycle() {
        let dir = tempfile::TempDir::new().unwrap();
        let shared = init_registry();
        let cwd = dir.path().to_string_lossy().to_string();

        // Register (the workspace_register command body).
        {
            let mut reg = shared.lock().unwrap();
            reg.register(
                Path::new(&cwd),
                "ws-1".to_string(),
                crate::agent::Agent::Claude,
            );
        }
        // A hook event from that cwd now resolves to the workspace.
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .resolve(None, &cwd, crate::agent::Agent::Claude),
            Some("ws-1".to_string())
        );

        // Deregister (the workspace_deregister command body).
        {
            let mut reg = shared.lock().unwrap();
            reg.deregister(Path::new(&cwd));
        }
        // Now it misses — the event would be dropped (status stays Unknown).
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .resolve(None, &cwd, crate::agent::Agent::Claude),
            None
        );
    }

    #[test]
    fn hook_event_from_a_subdirectory_resolves_to_the_workspace() {
        // WP2 (stuck-Running dot) at the consuming-surface level: a hook event whose cwd
        // is a SUBDIRECTORY of the registered workspace root must resolve to that
        // workspace through the SAME Mutex<WorkspaceRegistry> the drain_loop +
        // workspace_register commands lock. Before the fix, resolve_cwd's exact-match
        // dropped a subdir-cwd Stop → the idle transition was lost → dot stuck Running.
        // This proves the fix end-to-end at the registry seam the live pipeline uses
        // (the full hook→socket→emit chain's live confirmation is DEFERRED-TO-RELEASE).
        let dir = tempfile::TempDir::new().unwrap();
        let subdir = dir.path().join("src-tauri");
        std::fs::create_dir(&subdir).unwrap();
        let shared = init_registry();
        {
            let mut reg = shared.lock().unwrap();
            reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        }
        // A Stop fired with the subdir as cwd resolves to ws-1 (was None before WP2).
        assert_eq!(
            shared.lock().unwrap().resolve(
                None,
                &subdir.to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-1".to_string()),
            "a hook event from a workspace subdir must resolve to that workspace"
        );
    }

    #[test]
    fn deregister_unknown_path_is_a_noop() {
        let shared = init_registry();
        // Deregistering a path that was never registered must not error/panic —
        // HashMap::remove on an absent key is a no-op (the command returns Ok).
        let mut reg = shared.lock().unwrap();
        reg.deregister(Path::new("/never/registered"));
        assert_eq!(reg.len(), 0);
    }
}
