//! The companion link's Tauri surface (WBS 2.7) and its wiring into the app (`install`).
//!
//! Every command but [`companion_remote_session`] is SYNC and does only short local work (a `link.json` write, a key-store read
//! with interaction disabled, a socket bind): nothing in it waits on the network or the phone.
//! `sync_commands_do_not_block.rs` checks that transitively. The accept loop and the 5 s poll
//! run on tokio workers, spawned inside `async move` blocks.
//!
//! ⚠️ The pairing code is a one-time secret: [`companion_pairing_open`] returns the QR as SVG,
//! rendered here, so the raw code never reaches a frontend store. The dev identity alone also
//! returns the URI, for the stand-in phone (`tooling/companion-client/`).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use tauri::{App, Emitter, Listener, Manager, State};

use super::bridge::{BridgeRequest, RequestEmit, WebReply};
use super::controller::{
    handle_status_payload, Activate, ControllerOptions, Emit, LinkController, LinkStateView,
};
use super::identity::LinkIdentity;
use super::log::event as log;
use super::protocol::ErrorBody;
use super::read_side::StatusSource;
use super::remote_session::{RemoteSessions, StatusRead};
use super::startup::{Look, Startup, Yes};
use super::store::keystore::key_store_for;
use super::tls::{fingerprint_hex, Fingerprint};
use crate::cc_session::{
    commands::{inject_bytes, InjectPurpose},
    SessionRegistry,
};
use crate::cc_status_file::Activity;
use crate::config_store::profiles::ConfigTarget;
use crate::config_store::Project;
use crate::status_broadcaster::commands::STATUS_EVENT;
use crate::status_broadcaster::SharedRegistry;

/// Emitted with a [`LinkStateView`] whenever anything the Phone sheet shows changed.
pub const LINK_STATE_EVENT: &str = "companion-link-state";

/// Emitted to the main webview with a [`BridgeRequest`] (WP4, arch §F); answered by
/// [`companion_reply`].
pub const REQUEST_EVENT: &str = "companion-request";

/// How often the poll follows the tailnet address, retries a locked keychain and retires an
/// expired code (arch §B).
const POLL_EVERY: Duration = Duration::from_secs(5);

/// The pairing QR's payload (the phone side's URI, arch §D). `ts=` only while the tailnet
/// listener is up, `lan=` only while the trusted-Wi-Fi one is (WP5; the phone side is told that
/// `ts=` may be absent while Tailscale is down). `code: None` = the address-only code: the phone
/// never pairs from it, it only takes the addresses if `fp=` is the certificate it has pinned.
pub fn pairing_uri(
    ts: Option<SocketAddr>,
    lan: Option<SocketAddr>,
    fp: &Fingerprint,
    code: Option<&str>,
) -> String {
    let mut uri = "claudesk-companion://pair?v=1".to_string();
    if let Some(ts) = ts {
        uri.push_str(&format!("&ts={ts}"));
    }
    if let Some(lan) = lan {
        uri.push_str(&format!("&lan={lan}"));
    }
    uri.push_str(&format!("&fp={}", fingerprint_hex(fp)));
    if let Some(code) = code {
        uri.push_str(&format!("&code={code}"));
    }
    uri
}

/// `text` as a QR code in SVG (black on white with a 4-module quiet zone, for any scanner).
pub fn qr_svg(text: &str) -> Result<String, String> {
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium)
        .map_err(|_| "the pairing details are too long for a QR code".to_string())?;
    let border = 4;
    let dim = qr.size() + border * 2;
    let mut path = String::new();
    for y in 0..qr.size() {
        for x in 0..qr.size() {
            if qr.get_module(x, y) {
                path.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {dim} {dim}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="#ffffff"/><path d="{path}" fill="#000000"/></svg>"##
    ))
}

#[derive(Debug, Clone, Serialize)]
pub struct PairingQr {
    pub svg: String,
    pub expires_in_secs: u64,
    /// Every `host:port` the QR carries (tailnet first, then Wi-Fi), shown as small text under
    /// it (the sheet, spec A4). Never logged, like every address.
    pub addresses: Vec<String>,
    /// The URI itself, under the DEV identity only (the stand-in phone reads it). Never logged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_uri: Option<String>,
}

#[tauri::command]
pub fn companion_link_state(link: State<'_, LinkController>) -> LinkStateView {
    link.state()
}

#[tauri::command]
pub fn companion_set_enabled(link: State<'_, LinkController>, enabled: bool) -> LinkStateView {
    link.set_enabled(enabled);
    link.state()
}

/// The Pair Phone sheet opened (or "New code"): turns the link on and returns a fresh QR.
/// `Err` in plain words when no code can be shown (no tailnet address, port taken, key
/// unreadable).
#[tauri::command]
pub fn companion_pairing_open(link: State<'_, LinkController>) -> Result<PairingQr, String> {
    pairing_qr(&link)
}

/// The body of [`companion_pairing_open`], extracted so a test drives it without Tauri state.
pub fn pairing_qr(link: &LinkController) -> Result<PairingQr, String> {
    let ticket = link.pairing_open()?;
    let addresses: Vec<String> = [ticket.ts_addr, ticket.lan_addr]
        .into_iter()
        .flatten()
        .map(|a| a.to_string())
        .collect();
    if addresses.is_empty() {
        return Err(link
            .state()
            .last_error
            .unwrap_or_else(|| "The phone link is not listening.".to_string()));
    }
    let uri = pairing_uri(
        ticket.ts_addr,
        ticket.lan_addr,
        &ticket.fingerprint,
        Some(&ticket.code),
    );
    Ok(PairingQr {
        svg: qr_svg(&uri)?,
        expires_in_secs: ticket.expires_in_secs,
        addresses,
        dev_uri: (link.identity() == LinkIdentity::Dev).then_some(uri),
    })
}

/// The address-only code: the pairing QR without `code=`, for a phone that is ALREADY paired and
/// lost the Mac's address (a network that blocks multicast DNS). Nothing in it expires.
#[derive(Debug, Clone, Serialize)]
pub struct AddressQr {
    pub svg: String,
    /// As [`PairingQr::addresses`].
    pub addresses: Vec<String>,
    /// As [`PairingQr::dev_uri`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_uri: Option<String>,
}

/// "Show address code" in the paired sheet. ⚠️ Read-only: it opens no pairing window and emits
/// no state event (the sheet calls it again on every one).
#[tauri::command]
pub fn companion_address_code(link: State<'_, LinkController>) -> Result<AddressQr, String> {
    address_qr(&link)
}

/// The body of [`companion_address_code`], extracted so a test drives it without Tauri state.
pub fn address_qr(link: &LinkController) -> Result<AddressQr, String> {
    let a = link.link_addresses()?;
    let uri = pairing_uri(a.ts_addr, a.lan_addr, &a.fingerprint, None);
    Ok(AddressQr {
        svg: qr_svg(&uri)?,
        addresses: [a.ts_addr, a.lan_addr]
            .into_iter()
            .flatten()
            .map(|a| a.to_string())
            .collect(),
        dev_uri: (link.identity() == LinkIdentity::Dev).then_some(uri),
    })
}

#[tauri::command]
pub fn companion_pairing_confirm(link: State<'_, LinkController>) -> bool {
    link.pairing_confirm()
}

#[tauri::command]
pub fn companion_pairing_cancel(link: State<'_, LinkController>) -> bool {
    link.pairing_cancel()
}

/// The sheet closed.
#[tauri::command]
pub fn companion_pairing_close(link: State<'_, LinkController>) -> LinkStateView {
    link.pairing_close();
    link.state()
}

#[tauri::command]
pub fn companion_unpair(link: State<'_, LinkController>) -> LinkStateView {
    link.unpair();
    link.state()
}

#[tauri::command]
pub fn companion_key_retry(link: State<'_, LinkController>) -> LinkStateView {
    link.key_retry();
    link.state()
}

#[tauri::command]
pub fn companion_key_reset(link: State<'_, LinkController>) -> LinkStateView {
    link.key_reset();
    link.state()
}

/// Trust or untrust a network (the sheet's Trust switch; no confirm). Unknown `id` → `Err`.
#[tauri::command]
pub fn companion_network_trust(
    link: State<'_, LinkController>,
    id: String,
    trusted: bool,
) -> Result<LinkStateView, String> {
    known_network(link.network_trust(&id, trusted))?;
    Ok(link.state())
}

/// "Trust until I leave" (the current network, nothing stored).
#[tauri::command]
pub fn companion_network_trust_until_leave(
    link: State<'_, LinkController>,
    id: String,
) -> Result<LinkStateView, String> {
    known_network(link.network_trust_until_leave(&id))?;
    Ok(link.state())
}

/// Name a network (the sheet's label field).
#[tauri::command]
pub fn companion_network_label(
    link: State<'_, LinkController>,
    id: String,
    label: String,
) -> Result<LinkStateView, String> {
    known_network(link.network_label(&id, &label))?;
    Ok(link.state())
}

/// Forget a stored network (no confirm).
#[tauri::command]
pub fn companion_network_forget(
    link: State<'_, LinkController>,
    id: String,
) -> Result<LinkStateView, String> {
    known_network(link.network_forget(&id))?;
    Ok(link.state())
}

fn known_network(known: bool) -> Result<(), String> {
    known
        .then_some(())
        .ok_or_else(|| "That network is no longer known. Reopen the phone sheet.".to_string())
}

/// The webview's latest `workspaces` or `focus` (arch §F). Stores it and forwards it to the
/// connected phone; nothing waits.
#[tauri::command]
pub fn companion_publish(
    link: State<'_, LinkController>,
    kind: String,
    body: serde_json::Value,
) -> Result<(), String> {
    link.publish(&kind, body)
}

/// The webview's answer to a `companion-request` (arch §F). Completes the waiting request, or
/// drops a late / unknown reply (`false`). Takes one lock; never waits.
#[tauri::command]
pub fn companion_reply(link: State<'_, LinkController>, req_id: u64, result: WebReply) -> bool {
    link.reply(req_id, result)
}

/// The pid whose status file says whether Remote Control is on in `session_id`, or why that session
/// cannot have it.
fn remote_control_pid(reg: &SessionRegistry, session_id: &str) -> Result<Option<u32>, String> {
    let agent = reg.agent_of(session_id).map_err(|e| e.to_string())?;
    let remote = reg.remote_of(session_id).map_err(|e| e.to_string())?;
    let capable = agent.is_some_and(|a| crate::agent::agent_caps(a).remote_control);
    if !capable || remote.is_some() {
        return Err("Remote Control is not available in that workspace.".to_string());
    }
    reg.pid(session_id).map_err(|e| e.to_string())
}

/// `run_command remote_session` for one workspace (the webview maps it to its live session): turn
/// on Remote Control there unless it is on already. `null` = accepted, and the controller pushes
/// the ID or a failure once the request is answered; else the refusal for the phone.
///
/// Refused here too, not only in the webview, for a session with no `remote_control` cap (another
/// agent, a login shell) and for a remote one (its status file is on the host).
#[tauri::command]
pub async fn companion_remote_session(
    app: tauri::AppHandle,
    workspace_id: String,
    session_id: String,
    project_path: String,
) -> Result<Option<ErrorBody>, String> {
    crate::blocking::on_blocking_worker("turning on Remote Control", move || {
        let registry = app.state::<Mutex<SessionRegistry>>();
        begin_remote_session(
            &registry,
            &app.state::<LinkController>().remote_sessions(),
            &workspace_id,
            &session_id,
            app.path().home_dir().ok().as_deref(),
            || {
                crate::config_store::commands::live_config_target(
                    &app,
                    &registry,
                    Path::new(&project_path),
                    Some(&session_id),
                )
            },
            |n| crate::time_store::commands::record_keystroke_activity(&app, &session_id, n),
        )
    })
    .await
}

/// What `list_projects` is made from, for the webview: it hands the phone ids for the paths, and
/// each `shown` to display.
#[derive(Serialize)]
pub struct PhoneProjects {
    /// The project list in its own order, without the local ones whose folder is gone.
    listed: Vec<Listed>,
    /// The folders a new project may be made in ([`super::projects::roots`]).
    roots: Vec<ProjectRoot>,
}

#[derive(Serialize)]
struct Listed {
    project: Project,
    shown: String,
}

#[derive(Serialize)]
struct ProjectRoot {
    path: PathBuf,
    shown: String,
}

#[tauri::command]
pub async fn companion_projects(app: tauri::AppHandle) -> Result<PhoneProjects, String> {
    crate::blocking::on_blocking_worker("reading the project folders", move || {
        let home = app.path().home_dir().ok();
        let shown = |path: &Path| super::projects::shown(home.as_deref(), path);
        let projects = project_list(&app)?;
        Ok(PhoneProjects {
            roots: super::projects::roots(&projects)
                .into_iter()
                .map(|path| ProjectRoot {
                    shown: shown(&path),
                    path,
                })
                .collect(),
            listed: super::projects::present(projects)
                .into_iter()
                .map(|project| Listed {
                    shown: shown(&project.path),
                    project,
                })
                .collect(),
        })
    })
    .await
}

fn project_list(app: &tauri::AppHandle) -> Result<Vec<Project>, String> {
    // ⚠️ Fixed words: these errors reach the phone, and a store error may name a path.
    crate::config_store::commands::resolve_data_dir(app)
        .ok()
        .and_then(|dir| crate::config_store::read_projects(&dir).ok())
        .ok_or_else(|| "Claudesk could not read its project list.".to_string())
}

/// Make `name` in `root` (one of [`companion_projects`]' roots, asked again here). `Err` is in words
/// for the phone and names no path.
#[tauri::command]
pub async fn companion_create_folder(
    app: tauri::AppHandle,
    root: PathBuf,
    name: String,
) -> Result<PathBuf, String> {
    crate::blocking::on_blocking_worker("making a project folder", move || {
        let roots = super::projects::roots(&project_list(&app)?);
        super::projects::create_in(&roots, &root, &name)
    })
    .await
}

/// The folders directly in `root` (one of [`companion_projects`]' roots, asked again here) that are
/// not listed projects. `Err` is in words for the phone and names no path.
#[tauri::command]
pub async fn companion_list_folders(
    app: tauri::AppHandle,
    root: PathBuf,
) -> Result<Vec<PathBuf>, String> {
    crate::blocking::on_blocking_worker("reading a project folder", move || {
        super::projects::unlisted_folders(&project_list(&app)?, &root)
    })
    .await
}

/// Wait up to `within_ms` until the session a phone request just opened takes input, or say what
/// it is stuck on ([`super::startup`]). `yes` names the startup questions to answer Yes: ⚠️ only trust
/// for a folder the request itself created, or what the phone itself answered.
///
/// A session with no local status file (another agent, a remote one) is ready once it runs.
#[tauri::command]
pub async fn companion_await_ready(
    app: tauri::AppHandle,
    session_id: String,
    project_path: PathBuf,
    yes: Yes,
    within_ms: u64,
) -> Result<Startup, String> {
    crate::blocking::on_blocking_worker("waiting for the session to start", move || {
        let registry = app.state::<Mutex<SessionRegistry>>();
        let (pid, permission) = {
            let reg = registry
                .lock()
                .map_err(|_| "session registry lock poisoned".to_string())?;
            let Ok(pid) = remote_control_pid(&reg, &session_id) else {
                return reg
                    .pid(&session_id)
                    .map(|_| Startup::Ready)
                    .map_err(|e| e.to_string());
            };
            (pid, reg.spawn_permission(&session_id).ok())
        };
        let target = crate::config_store::commands::live_config_target(
            &app,
            &registry,
            &project_path,
            Some(&session_id),
        );
        let (Some(pid), Some(home), Some(target)) = (pid, app.path().home_dir().ok(), target)
        else {
            return Err("that session cannot be watched".to_string());
        };
        let look = startup_look(&home, &target, &project_path, pid, permission);
        let answer = || {
            let done = inject_bytes(
                &registry,
                &session_id,
                super::startup::YES,
                InjectPurpose::Core,
                |_| {},
            );
            if let Err(e) = done {
                log(&format!("answering a startup question failed: {e}"));
            }
        };
        let within = Duration::from_millis(within_ms);
        Ok(super::startup::wait(look, answer, yes, within))
    })
    .await
}

/// One look at the records that say how far session `pid` has come.
fn startup_look(
    home: &Path,
    target: &ConfigTarget,
    project_path: &Path,
    pid: u32,
    permission: Option<crate::cc_session::SpawnPermission>,
) -> impl FnMut() -> Look {
    let root = crate::transcript::commands::transcript_root(home, target.clone());
    let status = crate::cc_status_file::status_file_path(&root, pid);
    let trust = crate::folder_trust::claude_json_path(home, target);
    let settings = crate::bypass_prompt::settings_path(home, target);
    let project = project_path.to_path_buf();
    move || Look {
        started: crate::cc_status_file::read_status(&status, pid)
            .is_ok_and(|s| s.activity != Activity::Unknown),
        alive: process_runs(pid),
        trusted: crate::folder_trust::is_trusted_on_disk(&trust, &project),
        bypass_due: !crate::bypass_prompt::dialog_cleared(
            permission,
            crate::bypass_prompt::facts_on_disk(&settings),
        ),
    }
}

/// Whether process `pid` still exists (signal 0 checks, and sends nothing).
fn process_runs(pid: u32) -> bool {
    i32::try_from(pid).is_ok_and(|pid| unsafe { libc::kill(pid, 0) } == 0)
}

/// The outcome of a request that owes the phone a `project_open`. `false` = too late, or already
/// told. Takes one lock; never waits.
#[tauri::command]
pub fn companion_push(
    link: State<'_, LinkController>,
    token: u64,
    body: serde_json::Map<String, serde_json::Value>,
) -> bool {
    link.deliver_push(token, body)
}

/// [`companion_remote_session`] without its `AppHandle`: which status file, whose Ctrl+S time, and
/// the write. `target` is the config dir the session runs under (`None` = unknown, so no file).
fn begin_remote_session(
    registry: &Mutex<SessionRegistry>,
    sessions: &RemoteSessions,
    workspace_id: &str,
    session_id: &str,
    home: Option<&Path>,
    target: impl FnOnce() -> Option<ConfigTarget>,
    record: impl FnOnce(usize),
) -> Result<Option<ErrorBody>, String> {
    let (pid, ctrl_s_at_ms) = {
        let reg = registry
            .lock()
            .map_err(|_| "session registry lock poisoned".to_string())?;
        let pid = remote_control_pid(&reg, session_id)?;
        (pid, reg.ctrl_s_at_ms(session_id))
    };
    let root = home
        .and_then(|home| target().map(|t| crate::transcript::commands::transcript_root(home, t)));
    let read: StatusRead = match (root, pid) {
        (Some(root), Some(pid)) => {
            let path = crate::cc_status_file::status_file_path(&root, pid);
            Arc::new(move || crate::cc_status_file::read_status(&path, pid))
        }
        _ => Arc::new(|| Err(crate::cc_status_file::StatusUnread::Missing)),
    };
    sessions.begin(workspace_id, session_id, ctrl_s_at_ms, read, |bytes| {
        inject_bytes(registry, session_id, bytes, InjectPurpose::Core, record)
    })
}

/// Build the controller, apply the bind decision once (a link left on and paired comes back up),
/// subscribe to the status broadcast, and start the 5 s poll. Called from `.setup()`.
///
/// With the link off this touches only `link.json`: no key-store read, no socket.
pub fn install(app: &App) {
    let identifier = app.config().identifier.clone();
    let Ok(dir) = app.path().app_data_dir() else {
        log("not started: no app-data dir");
        return;
    };
    let key_store = key_store_for(&identifier, dir.clone());
    let rt = tauri::async_runtime::handle().inner().clone();

    let registry_handle = app.handle().clone();
    let status_source: StatusSource = Arc::new(move || {
        registry_handle
            .try_state::<SharedRegistry>()
            .and_then(|r| r.lock().ok().map(|g| g.snapshot()))
            .unwrap_or_default()
    });
    let emit_handle = app.handle().clone();
    let emit: Emit = Arc::new(move || {
        if let Some(link) = emit_handle.try_state::<LinkController>() {
            let _ = emit_handle.emit(LINK_STATE_EVENT, link.state());
        }
    });

    // WP4: the bridge's emit (to the main webview only) and `activate` (arch §F: show +
    // unhide + unminimize + focus, ENQUEUED on the main thread; the caller is a tokio task).
    let request_handle = app.handle().clone();
    let request_emit: RequestEmit = Arc::new(move |req: &BridgeRequest| {
        request_handle
            .emit_to(crate::MAIN_WINDOW_LABEL, REQUEST_EVENT, req)
            .is_ok()
    });
    let activate_handle = app.handle().clone();
    let activate: Activate = Arc::new(move || {
        let h = activate_handle.clone();
        Box::pin(async move { super::window::bring_to_front(h).await })
    });
    let mut opts =
        ControllerOptions::production(app.package_info().version.to_string(), status_source);
    opts.request_emit = request_emit;
    opts.activate = activate;

    let link = LinkController::new(&identifier, &dir, key_store, rt, opts, emit);
    app.manage(link.clone());
    link.start_link();

    // The 4th status subscriber (arch §F), the tray's pattern: parse the broadcast payload as
    // emitted and push it to the connected phone. Runs inside the emit; does no waiting.
    let status_handle = app.handle().clone();
    app.listen(STATUS_EVENT, move |event| {
        if let Some(link) = status_handle.try_state::<LinkController>() {
            handle_status_payload(&link, event.payload());
        }
    });

    // The poll spawns `scutil` (WP5), so each tick runs on a BLOCKING worker, never on
    // a runtime worker or the main thread.
    let poll = link.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(POLL_EVERY).await;
            let p = poll.clone();
            let _ = tokio::task::spawn_blocking(move || p.tick()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A local session (pid 42) that records what is typed into it.
    struct Typing(Arc<Mutex<Vec<u8>>>);
    impl crate::cc_session::CcSession for Typing {
        fn send_input(&self, b: &[u8]) -> Result<(), crate::cc_session::CcError> {
            self.0.lock().expect("lock").extend_from_slice(b);
            Ok(())
        }
        fn resize(&self, _: u16, _: u16) -> Result<(), crate::cc_session::CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), crate::cc_session::CcError> {
            Ok(())
        }
        fn mark_ready(&self) {}
        fn pid(&self) -> Option<u32> {
            Some(42)
        }
    }

    fn put_status(root: &Path, json: &str) {
        std::fs::create_dir_all(root.join("sessions")).expect("mkdir");
        std::fs::write(root.join("sessions/42.json"), json).expect("write");
    }

    #[test]
    fn a_tap_reads_the_sessions_own_status_file_and_types_there() {
        use super::super::remote_session::{Outcome, ENABLE_BYTES};
        const OFF: &str = r#"{"pid":42,"status":"idle"}"#;
        const ON: &str = r#"{"pid":42,"status":"idle","bridgeSessionId":"session_01"}"#;
        let home = tempfile::tempdir().expect("home");
        let profile = tempfile::tempdir().expect("profile");
        // The two roots disagree, so reading the wrong one shows.
        for profile_is_on in [false, true] {
            let (p, d) = if profile_is_on { (ON, OFF) } else { (OFF, ON) };
            put_status(profile.path(), p);
            put_status(&home.path().join(".claude"), d);
            for target in [
                ConfigTarget::Dir(profile.path().to_path_buf()),
                ConfigTarget::Default,
            ] {
                let on = profile_is_on == matches!(target, ConfigTarget::Dir(_));
                let sent = Arc::new(Mutex::new(Vec::new()));
                let mut reg = SessionRegistry::new();
                let sink = sent.clone();
                let id = reg.insert_for_test(move |_| Box::new(Typing(sink)));
                let sessions = RemoteSessions::default();
                let mut recorded = 0;
                let refused = begin_remote_session(
                    &Mutex::new(reg),
                    &sessions,
                    "ws-1",
                    &id,
                    Some(home.path()),
                    || Some(target),
                    |n| recorded = n,
                );
                assert_eq!(refused, Ok(None));
                let want: &[u8] = if on { b"" } else { ENABLE_BYTES };
                assert_eq!(*sent.lock().expect("lock"), want);
                assert_eq!(recorded, want.len());
                match sessions.take("ws-1") {
                    Outcome::On(got) => assert!(on && got == "session_01"),
                    Outcome::Watch { session_id, .. } => assert!(!on && session_id == id),
                    Outcome::Failed(why) => panic!("{why}"),
                }
            }
        }
    }

    #[test]
    fn a_tap_after_the_operators_ctrl_s_is_refused_and_types_nothing_more() {
        let home = tempfile::tempdir().expect("home");
        put_status(
            &home.path().join(".claude"),
            r#"{"pid":42,"status":"idle"}"#,
        );
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut reg = SessionRegistry::new();
        let sink = sent.clone();
        let id = reg.insert_for_test(move |_| Box::new(Typing(sink)));
        reg.operator_input(&id, b"\x13").expect("ctrl+s");
        let refused = begin_remote_session(
            &Mutex::new(reg),
            &RemoteSessions::default(),
            "ws-1",
            &id,
            Some(home.path()),
            || Some(ConfigTarget::Default),
            |_| panic!("nothing is typed"),
        );
        let code = refused.expect("begin").expect("refused").code;
        assert_eq!(code, super::super::protocol::ErrorCode::SurfaceAbsent);
        assert_eq!(*sent.lock().expect("lock"), b"\x13");
    }

    #[test]
    fn remote_control_is_for_a_local_claude_session_only() {
        let fake =
            |_| -> Box<dyn crate::cc_session::CcSession> { Box::new(Typing(Arc::default())) };
        let mut reg = SessionRegistry::new();
        let claude = reg.insert_for_test(fake);
        let agy = reg.insert_agy_for_test(fake);
        let ssh = reg.insert_remote_for_test("host", fake);
        assert_eq!(remote_control_pid(&reg, &claude), Ok(Some(42)));
        for refused in [agy.as_str(), ssh.as_str(), "cc-nope"] {
            assert!(remote_control_pid(&reg, refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn pairing_uri_carries_ts_and_lan_exactly_when_each_listener_is_up() {
        let fp = [0xabu8; 32];
        let ts = Some("100.64.0.7:47824".parse().expect("addr"));
        let lan = Some("192.0.2.7:47824".parse().expect("addr"));
        let fps = "ab".repeat(32);
        assert_eq!(
            pairing_uri(ts, None, &fp, Some("CODE123")),
            format!("claudesk-companion://pair?v=1&ts=100.64.0.7:47824&fp={fps}&code=CODE123")
        );
        assert_eq!(
            pairing_uri(ts, lan, &fp, Some("CODE123")),
            format!("claudesk-companion://pair?v=1&ts=100.64.0.7:47824&lan=192.0.2.7:47824&fp={fps}&code=CODE123")
        );
        assert_eq!(
            pairing_uri(None, lan, &fp, Some("CODE123")),
            format!("claudesk-companion://pair?v=1&lan=192.0.2.7:47824&fp={fps}&code=CODE123")
        );
        assert_eq!(
            pairing_uri(ts, lan, &fp, None),
            format!(
                "claudesk-companion://pair?v=1&ts=100.64.0.7:47824&lan=192.0.2.7:47824&fp={fps}"
            )
        );
    }

    #[test]
    fn qr_svg_is_a_square_svg_with_modules_and_a_white_quiet_zone() {
        let svg = qr_svg("claudesk-companion://pair?v=1&ts=192.0.2.7:47824&code=X").expect("svg");
        assert!(svg.starts_with("<svg "), "{svg}");
        assert!(svg.contains(r##"fill="#ffffff""##));
        assert!(svg.contains("h1v1h-1z"), "dark modules drawn");
        let dim = svg
            .split("viewBox=\"0 0 ")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .and_then(|n| n.parse::<i32>().ok())
            .expect("dim");
        assert!(
            dim >= 21 + 8,
            "a QR is at least 21 modules plus the quiet zone: {dim}"
        );
    }
}
