//! The companion link's Tauri surface (WBS 2.7) and its wiring into the app (`install`).
//!
//! Every command is SYNC and does only short local work (a `link.json` write, a key-store read
//! with interaction disabled, a socket bind): nothing in it waits on the network or the phone.
//! `sync_commands_do_not_block.rs` checks that transitively. The accept loop and the 5 s poll
//! run on tokio workers, spawned inside `async move` blocks.
//!
//! ⚠️ The pairing code is a one-time secret: [`companion_pairing_open`] returns the QR as SVG,
//! rendered here, so the raw code never reaches a frontend store. The dev identity alone also
//! returns the URI, for the stand-in phone (`tooling/companion-client/`).

use std::net::SocketAddr;
use std::sync::Arc;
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
use super::read_side::StatusSource;
use super::store::keystore::key_store_for;
use super::tls::{fingerprint_hex, Fingerprint};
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

/// The pairing QR's payload (the phone side's URI, arch §D).
pub fn pairing_uri(addr: SocketAddr, fp: &Fingerprint, code: &str) -> String {
    format!(
        "claudesk-companion://pair?v=1&ts={addr}&fp={}&code={code}",
        fingerprint_hex(fp)
    )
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
    /// The `host:port` the QR carries, shown as small text under it (the sheet, spec A4).
    /// Never logged, like every address.
    pub address: String,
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
    let Some(addr) = ticket.listen_addr else {
        return Err(link
            .state()
            .last_error
            .unwrap_or_else(|| "The phone link is not listening.".to_string()));
    };
    let uri = pairing_uri(addr, &ticket.fingerprint, &ticket.code);
    Ok(PairingQr {
        svg: qr_svg(&uri)?,
        expires_in_secs: ticket.expires_in_secs,
        address: addr.to_string(),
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

    let poll = link.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(POLL_EVERY).await;
            poll.tick();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_uri_carries_exactly_the_four_fields() {
        let fp = [0xabu8; 32];
        let uri = pairing_uri("192.0.2.7:47824".parse().expect("addr"), &fp, "CODE123");
        assert_eq!(
            uri,
            format!(
                "claudesk-companion://pair?v=1&ts=192.0.2.7:47824&fp={}&code=CODE123",
                "ab".repeat(32)
            )
        );
        assert!(!uri.contains("lan="), "no Wi-Fi address before WP5");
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
