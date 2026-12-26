//! `LinkController`: the one owner of the link's state (arch §B, §C, §D).
//!
//! It holds `link.json`, the key-store read outcome, whether the Pair Phone sheet is open, the
//! last local network read, and the running listeners (tailnet + trusted Wi-Fi, WP5), and it
//! applies THE bind decision ([`net::should_listen`], [`net::should_listen_wifi`]) every time any
//! of those changes ([`Inner::apply_bind_decision`]). The server reaches back into it through
//! [`LinkHooks`] (pin on confirm, unpair over the link).
//!
//! ⚠️ The local network is read by the POLL ([`LinkController::tick`], on a blocking worker),
//! never while the state lock is held: sync commands take that lock on the main thread.
//!
//! ⚠️ With the link off the controller touches nothing outside `link.json`: no key-store read,
//! no socket. The key is read only once a listener is actually wanted.

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use tokio::runtime::Handle;
use tokio::task::JoinHandle;

use super::bridge::{Bridge, RequestEmit, WebReply};
use super::identity::LinkIdentity;
use super::log::event as log;
use super::net::{self, LocalNetwork, NetworkUnread};
use super::networks::{self, NetworkView};
use super::pairing;
use super::protocol::{ErrorBody, ErrorCode, OutMsg, Request, RunCommandName};
use super::pushes::Pushes;
use super::read_side::{status_message, PublishKind, ReadSide, StatusSource};
use super::remote_session::RemoteSessions;
use super::server::{accept_loop, LinkHooks, RouteFuture, ServerShared, Timings};
use super::store::keystore::{ensure_link_key, rotate, EnsuredKey, KeyRead, KeyStore, Unreadable};
use super::store::{
    link_file_path, read_link_file, write_link_file, LinkFile, PairedPhone, ResetReason,
};
use super::tls::{
    fingerprint_hex, parse_fingerprint_hex, server_config, Fingerprint, LinkCert, PinPolicy,
};

/// Where the listener may bind: the tailnet address in production, loopback in tests.
pub type AddrSource = Arc<dyn Fn() -> Option<IpAddr> + Send + Sync>;
/// A stand-in for the local-network reader (tests). Production leaves it `None` and calls
/// [`net::read_local_network`] BY NAME, so `sync_commands_do_not_block.rs` can follow the poll
/// down to its subprocess wait (a closure called through a field is invisible to that guard).
pub type NetworkSource = Arc<dyn Fn() -> Result<Option<LocalNetwork>, NetworkUnread> + Send + Sync>;

/// How many network reads in a row may fail before the network counts as gone. Below it the last
/// reading stands (one slow `scutil` must not drop the phone); at it the link fails CLOSED, since
/// trust on a network nobody can read any more cannot be checked.
const MAX_FAILED_READS: u32 = 3;

/// Called after every state change (Phase 3: the `companion-link-state` event).
pub type Emit = Arc<dyn Fn() + Send + Sync>;
/// Brings the main window to the front (WP4 `activate`, and `focus_workspace`'s window half) and
/// answers whether it got there ([`super::window::bring_to_front`]). ⚠️ The AppKit work is ENQUEUED on
/// the main thread inside the returned future; it is awaited on a tokio task.
pub type Activate = Arc<dyn Fn() -> RouteFuture + Send + Sync>;

pub struct ControllerOptions {
    pub addr_source: AddrSource,
    /// `None` in production (see [`NetworkSource`]).
    pub network_source: Option<NetworkSource>,
    /// Tests bind port 0 (an ephemeral port); production uses `link.json`'s port.
    pub port_override: Option<u16>,
    pub timings: Timings,
    pub claudesk_version: String,
    /// The status registry's snapshot, replayed to a phone on connect.
    pub status_source: StatusSource,
    /// Emits `companion-request` to the main webview (WP4 bridge).
    pub request_emit: RequestEmit,
    pub activate: Activate,
}

impl ControllerOptions {
    pub fn production(claudesk_version: String, status_source: StatusSource) -> Self {
        ControllerOptions {
            addr_source: Arc::new(net::current_tailnet_addr),
            network_source: None,
            port_override: None,
            timings: Timings::default(),
            claudesk_version,
            status_source,
            // `install` replaces both with the app's own; until then both FAIL, so a missing
            // override never reports a no-op as done.
            request_emit: Arc::new(|_| false),
            activate: Arc::new(|| Box::pin(async { Err(super::window::unreachable_window()) })),
        }
    }
}

/// The key store's state as the controller last read it.
#[derive(Clone)]
enum KeyState {
    /// Not read yet (the link has not needed a listener since launch, or a retry is due).
    Unknown,
    Ready(LinkCert),
    NotFound,
    Unreadable(Unreadable),
    /// A new key could not be saved (the OS code). ⚠️ Retried only on an operator action (link
    /// on, sheet open, Try again), never on the 5 s tick (WP2 review MINOR: every tick generated
    /// a key and retried the write).
    WriteFailed(i32),
}

/// Which listener (arch §B): each binds one address and runs on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListenerKind {
    Tailnet,
    Wifi,
}

impl ListenerKind {
    fn words(self) -> &'static str {
        match self {
            ListenerKind::Tailnet => "tailnet",
            ListenerKind::Wifi => "Wi-Fi",
        }
    }
}

struct Running {
    addr: SocketAddr,
    /// The port this listener was ASKED to bind (0 in tests = any): the "already listening"
    /// check compares this, never the bound port (WP2 review MINOR: no test-only branch).
    requested_port: u16,
    cert_fp: Fingerprint,
    epoch: u64,
    task: JoinHandle<()>,
}

struct CtrlState {
    link: LinkFile,
    reset_reason: Option<ResetReason>,
    key: KeyState,
    sheet_open: bool,
    tailnet: Option<Running>,
    wifi: Option<Running>,
    /// Each listener's bind error (port taken, no tailnet address, …): the bind decision clears
    /// and re-sets these whenever it decides again.
    tailnet_error: Option<String>,
    wifi_error: Option<String>,
    /// No tailnet address while the Wi-Fi listener is up: a note, not a failure (WP5).
    tailnet_missing: bool,
    /// The local network as the poll last read it (`None`: none, or not read: the link is off).
    network: Option<LocalNetwork>,
    /// The last failed `link.json` write. ⚠️ Its OWN slot so the bind decision can never clear
    /// it (WP2 review MAJOR): a failed save of "link off" would otherwise vanish while the file
    /// still says `enabled: true`. Cleared only by the next successful write.
    persist_error: Option<String>,
    /// "Trust until I leave" (WP5, operator 2026-12-21): the CURRENT network's id, trusted for
    /// now WITHOUT a `link.json` row. ⚠️ Never persisted (so it ends on restart), and changed
    /// ONLY through [`networks::Networks`] (via [`Inner::networks`]), which owns its exits.
    temp_trust: Option<String>,
}

struct Inner {
    identity: LinkIdentity,
    link_path: PathBuf,
    key_store: Arc<dyn KeyStore>,
    rt: Handle,
    opts: ControllerOptions,
    emit: Emit,
    server: Arc<ServerShared>,
    read_side: Arc<ReadSide>,
    bridge: Arc<Bridge>,
    remote_sessions: Arc<RemoteSessions>,
    pushes: Arc<Pushes>,
    st: Mutex<CtrlState>,
    /// The network reads failed in a row ([`MAX_FAILED_READS`]). Held by [`LinkController::tick`]
    /// from its network read until that reading is applied, so the poll and an on-demand read
    /// never apply an older reading over a newer one. ⚠️ Only a blocking worker may take it: it
    /// is held while `scutil` runs.
    failed_reads: Mutex<u32>,
}

/// What the Phone sheet reads (`companion_link_state` and the `companion-link-state` event).
/// ⚠️ Carries the phone's label (the sheet shows it) but never a fingerprint, code or address.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LinkStateView {
    pub enabled: bool,
    pub paired_label: Option<String>,
    pub paired_at: Option<i64>,
    pub connected: bool,
    /// Any listener is up.
    pub listening: bool,
    /// The trusted-Wi-Fi listener is up (WP5).
    pub wifi_listening: bool,
    /// No tailnet address, but the Wi-Fi listener is up: shown as a note, not an error.
    pub tailnet_missing: bool,
    /// The local network the Mac is on now (`None`: none, or the link is off).
    pub network: Option<NetworkView>,
    /// Every other stored network (trusted or labelled once), in stored order.
    pub networks: Vec<NetworkView>,
    /// `None` when the key is fine (or not needed yet).
    pub key_problem: Option<String>,
    pub key_waiting_for_unlock: bool,
    pub last_error: Option<String>,
    /// A failed `link.json` write ("Could not save …"), shown until a later write succeeds.
    pub persist_error: Option<String>,
    pub reset_reason: Option<String>,
    pub sheet_open: bool,
    pub pairing: Option<PairingStateView>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PairingStateView {
    /// A pair attempt already used this code ("a pairing attempt failed, new code").
    pub consumed: bool,
    pub expired: bool,
    /// The phone waiting for Confirm / Cancel.
    pub pending_label: Option<String>,
    pub expires_in_secs: u64,
}

/// What `pairing_open` hands the sheet for the QR. ⚠️ The code is a one-time secret: Phase 3
/// renders the QR in Rust from this and never passes the raw code to the webview.
#[derive(Clone)]
pub struct PairingTicket {
    pub code: String,
    pub fingerprint: Fingerprint,
    /// The tailnet listener's address, if it is up (the QR's `ts=`).
    pub ts_addr: Option<SocketAddr>,
    /// The trusted-Wi-Fi listener's address, if it is up (the QR's `lan=`).
    pub lan_addr: Option<SocketAddr>,
    pub expires_in_secs: u64,
}

impl std::fmt::Debug for PairingTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PairingTicket { .. }")
    }
}

/// Where the paired phone can reach Claudesk now ([`LinkController::link_addresses`]). No secret.
pub struct LinkAddresses {
    pub fingerprint: Fingerprint,
    pub ts_addr: Option<SocketAddr>,
    pub lan_addr: Option<SocketAddr>,
}

#[derive(Clone)]
pub struct LinkController {
    inner: Arc<Inner>,
}

struct CtrlHooks {
    inner: Weak<Inner>,
}

const OPEN_TIMED_OUT: &str = "The project did not open in time.";

/// The `project_open` push: the webview's outcome, or a failure when none came in time.
fn project_open(
    req_id: serde_json::Value,
    body: Option<serde_json::Map<String, serde_json::Value>>,
) -> OutMsg {
    let mut m = body.unwrap_or_else(|| {
        log("a project open ran out of time");
        serde_json::Map::from_iter([
            ("state".to_string(), "failed".into()),
            ("message".to_string(), OPEN_TIMED_OUT.into()),
        ])
    });
    m.insert("type".into(), "project_open".into());
    m.insert("req_id".into(), req_id);
    OutMsg::Raw(m)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn persist_error_words(e: &impl std::fmt::Display) -> String {
    format!("Could not save the phone link settings: {e}")
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl LinkHooks for CtrlHooks {
    fn state_changed(&self) {
        if let Some(inner) = self.inner.upgrade() {
            (inner.emit)();
        }
    }

    fn paired(&self, cert: Fingerprint, label: &str) -> Result<(), String> {
        let inner = self.inner.upgrade().ok_or("link stopped")?;
        {
            let mut st = lock(&inner.st);
            // ⚠️ Write FIRST, from a copy; only a saved pairing reaches memory and the pin
            // (WP2 review MAJOR). Committing before the write left a pairing reported as
            // failed in memory, where the next `persist` wrote it to disk.
            let mut next = st.link.clone();
            next.phone = Some(PairedPhone {
                cert_sha256: fingerprint_hex(&cert),
                label: label.to_string(),
                paired_at: unix_now(),
            });
            if let Err(e) = write_link_file(&inner.link_path, &next) {
                st.persist_error = Some(persist_error_words(&e));
                drop(st);
                (inner.emit)();
                return Err(e.to_string());
            }
            st.link = next;
            st.persist_error = None;
            inner.server.policy.set_pin(Some(cert));
            st.sheet_open = false;
            inner.server.close_pairing();
            inner.apply_bind_decision(&mut st);
        }
        (inner.emit)();
        Ok(())
    }

    fn unpair_requested(&self) {
        if let Some(inner) = self.inner.upgrade() {
            LinkController { inner }.unpair();
        }
    }

    fn connect_snapshot(&self) -> Vec<OutMsg> {
        self.inner
            .upgrade()
            .map(|inner| inner.read_side.connect_messages())
            .unwrap_or_default()
    }

    /// Arch §F: `activate` is Rust's own (the window op, enqueued on the main thread); every
    /// other command goes to the webview, and `focus_workspace` activates the window once the
    /// webview has promoted the workspace.
    fn route(&self, req_id: &serde_json::Value, req: Request) -> RouteFuture {
        let Some(inner) = self.inner.upgrade() else {
            return Box::pin(async {
                Err(ErrorBody {
                    code: ErrorCode::Internal,
                    message: "The phone link stopped.".to_string(),
                })
            });
        };
        let activate = inner.opts.activate.clone();
        if req == Request::Activate {
            return activate();
        }
        let then_activate = matches!(req, Request::FocusWorkspace { .. });
        let bridge = inner.bridge.clone();
        let remote = match &req {
            Request::RunCommand {
                workspace_id,
                command: RunCommandName::RemoteSession,
            } => {
                inner.remote_sessions.forget(workspace_id);
                Some((
                    req_id.clone(),
                    workspace_id.clone(),
                    inner.remote_sessions.clone(),
                ))
            }
            _ => None,
        };
        let owed = req.owes_project_open().then(|| inner.pushes.owe());
        let within = inner.opts.timings.push_within;
        let phone_req_id = req_id.clone();
        let server = inner.server.clone();
        Box::pin(async move {
            let follow_up = bridge.ask(req, owed.as_ref().map(|o| o.token)).await?;
            // ⚠️ Both spawned in the poll that completes this future, as below: the `result` is
            // written before the session loop looks at the outbound queue.
            if let Some(mut body) = follow_up {
                body.insert("req_id".into(), phone_req_id.clone());
                super::projects::fit_line(&mut body);
                let server = server.clone();
                tokio::spawn(async move { server.push(OutMsg::Raw(body)) });
            }
            if let Some(owed) = owed {
                let server = server.clone();
                tokio::spawn(async move {
                    let body = owed.body(within).await;
                    server.push(project_open(phone_req_id, body));
                });
            }
            if let Some((req_id, workspace_id, sessions)) = remote {
                // ⚠️ Spawned in the poll that completes this future: the session loop writes the
                // `result` before it looks at the outbound queue, so the push always follows it.
                let outcome = sessions.take(&workspace_id);
                tokio::spawn(async move {
                    let push = sessions.push_outcome(req_id, &workspace_id, outcome).await;
                    server.push(push);
                });
            }
            if then_activate {
                // The workspace is promoted either way; the answer says whether the window
                // actually came forward (decision A's honesty).
                activate().await?;
            }
            Ok(())
        })
    }
}

impl LinkController {
    pub fn new(
        identifier: &str,
        app_data_dir: &Path,
        key_store: Arc<dyn KeyStore>,
        rt: Handle,
        opts: ControllerOptions,
        emit: Emit,
    ) -> Self {
        let identity = LinkIdentity::from_identifier(identifier);
        let link_path = link_file_path(app_data_dir);
        let (link, reset_reason) = read_link_file(&link_path, identity);
        let pin = link
            .phone
            .as_ref()
            .and_then(|p| parse_fingerprint_hex(&p.cert_sha256));
        let inner = Arc::new_cyclic(|weak: &Weak<Inner>| {
            let hooks: Arc<dyn LinkHooks> = Arc::new(CtrlHooks {
                inner: weak.clone(),
            });
            let server = Arc::new(ServerShared::new(
                Arc::new(PinPolicy::new(pin)),
                hooks,
                opts.claudesk_version.clone(),
                identity.wire(),
                opts.timings,
            ));
            let read_side = Arc::new(ReadSide::new(opts.status_source.clone()));
            let bridge = Arc::new(Bridge::new(
                opts.request_emit.clone(),
                opts.timings.reply_timeout,
            ));
            Inner {
                read_side,
                bridge,
                remote_sessions: Arc::default(),
                pushes: Arc::default(),
                identity,
                link_path,
                key_store,
                rt,
                opts,
                emit,
                server,
                st: Mutex::new(CtrlState {
                    link,
                    reset_reason,
                    key: KeyState::Unknown,
                    sheet_open: false,
                    tailnet: None,
                    wifi: None,
                    tailnet_error: None,
                    wifi_error: None,
                    tailnet_missing: false,
                    network: None,
                    persist_error: None,
                    temp_trust: None,
                }),
                failed_reads: Mutex::new(0),
            }
        });
        LinkController { inner }
    }

    /// Apply the bind decision once at launch (a link left on and paired comes back up).
    pub fn start_link(&self) {
        self.change_and_rebind(|_, _| {});
    }

    /// Run `f` on the state, then re-apply the bind decision and notify.
    fn change_and_rebind(&self, f: impl FnOnce(&Inner, &mut CtrlState)) {
        {
            let mut st = lock(&self.inner.st);
            f(&self.inner, &mut st);
            self.inner.apply_bind_decision(&mut st);
        }
        (self.inner.emit)();
    }

    fn persist(inner: &Inner, st: &mut CtrlState) {
        st.persist_error = write_link_file(&inner.link_path, &st.link)
            .err()
            .map(|e| persist_error_words(&e));
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.change_and_rebind(|inner, st| {
            st.link.enabled = enabled;
            if enabled {
                Inner::retry_key_write(st);
            } else {
                st.sheet_open = false;
                inner.server.close_pairing();
                // Not read while off (AC 4): a stale network must never decide a later bind.
                // No network ends a temporary trust too.
                st.network = None;
                Inner::networks(st).follow_current();
            }
            st.reset_reason = None;
            Self::persist(inner, st);
        });
        if enabled {
            self.refresh_network_soon();
        }
    }

    /// Read the local network now on a blocking worker (the link just came on; the 5 s poll
    /// would otherwise be the first read). Never on the caller's thread.
    fn refresh_network_soon(&self) {
        let ctrl = self.clone();
        // The closure runs on a blocking worker: `sync_commands_do_not_block.rs` cuts the walk
        // at `spawn_blocking`'s closure argument, and only there.
        drop(self.inner.rt.spawn_blocking(move || ctrl.tick()));
    }

    /// The Pair Phone sheet opened, or "New code": turns the link on (arch §B), makes sure a
    /// key exists, and shows a fresh code. `Err` in plain words when no code can be shown.
    pub fn pairing_open(&self) -> Result<PairingTicket, String> {
        let mut out = Err("The phone link could not start.".to_string());
        let was_on = lock(&self.inner.st).link.enabled;
        self.change_and_rebind(|inner, st| {
            if !st.link.enabled {
                st.link.enabled = true;
                Self::persist(inner, st);
            }
            Inner::retry_key_write(st);
            st.sheet_open = true;
            st.reset_reason = None;
            // Make sure the key and listener exist before a code is shown.
            inner.apply_bind_decision(st);
            let KeyState::Ready(cert) = &st.key else {
                out = Err(inner
                    .key_problem(st)
                    .or_else(|| inner.last_error(st))
                    .unwrap_or_else(|| "The link key is not ready.".to_string()));
                return;
            };
            // ⚠️ No listener, no window (WP2 review MINOR): a window opened here would admit
            // unpinned certificates as soon as an address appeared, for a code nobody saw.
            if st.tailnet.is_none() && st.wifi.is_none() {
                out = Err(inner
                    .last_error(st)
                    .unwrap_or_else(|| "The phone link is not listening.".to_string()));
                return;
            }
            let Some(code) = pairing::new_code() else {
                out = Err("Claudesk could not generate a pairing code.".to_string());
                return;
            };
            let expires = inner.server.open_pairing(code.clone());
            out = Ok(PairingTicket {
                code,
                fingerprint: cert.fingerprint,
                ts_addr: st.tailnet.as_ref().map(|l| l.addr),
                lan_addr: st.wifi.as_ref().map(|l| l.addr),
                expires_in_secs: expires
                    .saturating_duration_since(std::time::Instant::now())
                    .as_secs(),
            });
        });
        if !was_on {
            self.refresh_network_soon();
        }
        out
    }

    /// The addresses for a phone that is already paired. ⚠️ Reads only: no pairing window, no
    /// key generation, no bind, no emit, so the verifier stays strict (pinned certificate only).
    pub fn link_addresses(&self) -> Result<LinkAddresses, String> {
        let st = lock(&self.inner.st);
        if st.link.phone.is_none() {
            return Err("No phone is paired.".to_string());
        }
        let KeyState::Ready(cert) = &st.key else {
            return Err("The link key is not ready.".to_string());
        };
        if st.tailnet.is_none() && st.wifi.is_none() {
            return Err("The phone link is not listening.".to_string());
        }
        Ok(LinkAddresses {
            fingerprint: cert.fingerprint,
            ts_addr: st.tailnet.as_ref().map(|l| l.addr),
            lan_addr: st.wifi.as_ref().map(|l| l.addr),
        })
    }

    /// The sheet closed.
    pub fn pairing_close(&self) {
        self.change_and_rebind(|inner, st| {
            st.sheet_open = false;
            inner.server.close_pairing();
        });
    }

    pub fn pairing_confirm(&self) -> bool {
        let r = self.inner.server.decide_pairing(true);
        (self.inner.emit)();
        r
    }

    pub fn pairing_cancel(&self) -> bool {
        let r = self.inner.server.decide_pairing(false);
        (self.inner.emit)();
        r
    }

    /// Unpair (Claudesk's button or the phone's `unpair`): drop the connection, the pin, and
    /// Claudesk's key (delete-or-advance, arch §C).
    pub fn unpair(&self) {
        self.change_and_rebind(|inner, st| {
            inner.server.close_live();
            inner.server.policy.set_pin(None);
            rotate(inner.key_store.as_ref(), &mut st.link);
            st.key = KeyState::Unknown;
            Self::persist(inner, st);
            log("unpaired; link key rotated");
        });
    }

    /// "Try again" on an unreadable key.
    pub fn key_retry(&self) {
        self.change_and_rebind(|_, st| st.key = KeyState::Unknown);
    }

    // --- trusted networks (WP5, arch §B / §G) --------------------------------------------

    /// Trust or untrust a network by `id` ([`networks::Networks::trust`]). Untrusting drops the
    /// Wi-Fi listener and its session at once. `false` for an id that is neither stored nor
    /// current.
    pub fn network_trust(&self, id: &str, trusted: bool) -> bool {
        self.network_action(|n| n.trust(id, trusted))
    }

    /// Name a network ([`networks::Networks::label`]).
    pub fn network_label(&self, id: &str, label: &str) -> bool {
        self.network_action(|n| n.label(id, label))
    }

    /// "Trust until I leave" ([`networks::Networks::trust_until_leave`]). `false` for an id that
    /// is not the current network, or one already trusted for good.
    pub fn network_trust_until_leave(&self, id: &str) -> bool {
        self.network_action(|n| n.trust_until_leave(id))
    }

    /// Forget a stored network (no confirm: one switch brings it back;
    /// [`networks::Networks::forget`]). `false` when nothing was stored or trusted under `id`.
    pub fn network_forget(&self, id: &str) -> bool {
        self.network_action(|n| n.forget(id))
    }

    /// One operator action on the networks: apply it, save when the stored rows changed, then
    /// run the bind decision again. Answers whether the id was known.
    fn network_action(
        &self,
        act: impl FnOnce(&mut networks::Networks<'_>) -> networks::Outcome,
    ) -> bool {
        let mut known = false;
        self.change_and_rebind(|inner, st| {
            let outcome = act(&mut Inner::networks(st));
            if outcome.save {
                Self::persist(inner, st);
            }
            known = outcome.known;
        });
        known
    }

    /// "Reset link key" (arch §C): the way out of a permanent refusal. Same effect as Unpair.
    pub fn key_reset(&self) {
        self.unpair();
    }

    /// The 5 s poll: read the local network (only while the link is on), follow the tailnet
    /// address, retry a locked keychain, retire an expired code. ⚠️ Spawns `scutil` in
    /// production: run it on a blocking worker (`commands::install`), never on the main thread.
    pub fn tick(&self) {
        let mut failed = lock(&self.inner.failed_reads);
        let on = lock(&self.inner.st).link.enabled;
        // Read OUTSIDE the lock: sync commands take it on the main thread.
        let observed = match on.then(|| self.inner.read_network()) {
            None => {
                *failed = 0;
                None
            }
            Some(Ok(network)) => {
                *failed = 0;
                Some(network)
            }
            Some(Err(NetworkUnread)) => {
                *failed = failed.saturating_add(1);
                (*failed >= MAX_FAILED_READS).then_some(None)
            }
        };
        self.tick_with(observed);
    }

    /// The poll's state half. `observed`: `None` = no reading (the link is off, or the read failed);
    /// `Some(n)` = the network now. On a change the Wi-Fi listener is dropped FIRST, then the
    /// bind decision runs again (arch §B).
    fn tick_with(&self, observed: Option<Option<LocalNetwork>>) {
        let changed = {
            let mut st = lock(&self.inner.st);
            if let KeyState::Unreadable(why) = st.key {
                if why.is_waiting_for_unlock() {
                    st.key = KeyState::Unknown;
                }
            }
            self.inner.server.expire_pairing_if_due();
            let before = self.inner.view_key(&st);
            if let Some(now) = observed {
                if st.link.enabled && net::network_changed(st.network.as_ref(), now.as_ref()) {
                    self.inner.stop_listener(&mut st, ListenerKind::Wifi);
                    log("network changed");
                    st.network = now;
                    // Leaving the network ends a temporary trust; its stored row takes the subnet.
                    if Inner::networks(&mut st).follow_current() {
                        Self::persist(&self.inner, &mut st);
                    }
                }
            }
            self.inner.apply_bind_decision(&mut st);
            before != self.inner.view_key(&st)
        };
        if changed {
            (self.inner.emit)();
        }
    }

    pub fn state(&self) -> LinkStateView {
        let mut st = lock(&self.inner.st);
        let now = std::time::Instant::now();
        let (network, networks) = {
            let n = Inner::networks(&mut st);
            (n.current_view(), n.other_views())
        };
        LinkStateView {
            enabled: st.link.enabled,
            paired_label: st.link.phone.as_ref().map(|p| p.label.clone()),
            paired_at: st.link.phone.as_ref().map(|p| p.paired_at),
            connected: self.inner.server.connected(),
            listening: st.tailnet.is_some() || st.wifi.is_some(),
            wifi_listening: st.wifi.is_some(),
            tailnet_missing: st.tailnet_missing,
            network,
            networks,
            key_problem: self.inner.key_problem(&st),
            key_waiting_for_unlock: matches!(st.key, KeyState::Unreadable(w) if w.is_waiting_for_unlock()),
            last_error: self.inner.last_error(&st),
            persist_error: st.persist_error.clone(),
            reset_reason: st.reset_reason.as_ref().map(|r| r.plain_words()),
            sheet_open: st.sheet_open,
            pairing: self.inner.server.pairing_view().map(|p| PairingStateView {
                consumed: p.consumed,
                expired: p.expired,
                pending_label: p.pending_label,
                expires_in_secs: p.expires_at.saturating_duration_since(now).as_secs(),
            }),
        }
    }

    /// `companion_publish`: the webview's latest `workspaces` / `focus`, stored for the next
    /// connect and forwarded to the connected phone.
    pub fn publish(&self, kind: &str, body: serde_json::Value) -> Result<(), String> {
        let kind = PublishKind::parse(kind)
            .ok_or_else(|| "companion_publish: kind must be workspaces or focus".to_string())?;
        let msg = self.inner.read_side.publish(kind, body)?;
        self.inner.server.push(msg);
        Ok(())
    }

    /// `companion_reply`: the webview's answer to a routed request. `false` when nothing waits
    /// for `req_id` (late or unknown: dropped).
    pub fn reply(&self, req_id: u64, reply: WebReply) -> bool {
        self.inner.bridge.reply(req_id, reply)
    }

    /// `companion_remote_session`'s state (what was typed where, and what is left to push).
    /// `companion_push`: the outcome of a request that owes a `project_open`.
    pub fn deliver_push(
        &self,
        token: u64,
        body: serde_json::Map<String, serde_json::Value>,
    ) -> bool {
        self.inner.pushes.deliver(token, body)
    }

    pub fn remote_sessions(&self) -> Arc<RemoteSessions> {
        self.inner.remote_sessions.clone()
    }

    /// One status-broadcaster update → the connected phone (dropped when none is connected; the
    /// next connect replays the registry's snapshot instead).
    pub fn on_status(&self, update: &crate::status_broadcaster::WorkspaceStatusUpdate) {
        self.inner.server.push(status_message(update));
    }

    #[cfg(test)]
    pub fn server(&self) -> Arc<ServerShared> {
        self.inner.server.clone()
    }

    pub fn identity(&self) -> LinkIdentity {
        self.inner.identity
    }

    /// The tailnet listener's address (tests).
    #[cfg(test)]
    pub fn listen_addr(&self) -> Option<SocketAddr> {
        lock(&self.inner.st).tailnet.as_ref().map(|l| l.addr)
    }

    /// The Wi-Fi listener's address (tests).
    #[cfg(test)]
    pub fn wifi_addr(&self) -> Option<SocketAddr> {
        lock(&self.inner.st).wifi.as_ref().map(|l| l.addr)
    }

    /// Run the poll's state half with a given reading (tests).
    #[cfg(test)]
    pub fn tick_observing(&self, network: Option<LocalNetwork>) {
        self.tick_with(Some(network));
    }

    #[cfg(test)]
    pub(crate) fn server_cert(&self) -> Option<LinkCert> {
        match &lock(&self.inner.st).key {
            KeyState::Ready(c) => Some(c.clone()),
            _ => None,
        }
    }
}

/// THE body of the Rust-side `workspace-status` subscriber (registered in `lib.rs`, the tray's
/// pattern): parse the broadcast payload exactly as emitted and forward it. Extracted so a test
/// drives it with the real wire shape.
pub fn handle_status_payload(ctrl: &LinkController, payload: &str) {
    if let Ok(update) =
        serde_json::from_str::<crate::status_broadcaster::WorkspaceStatusUpdate>(payload)
    {
        ctrl.on_status(&update);
    }
}

impl Inner {
    fn key_problem(&self, st: &CtrlState) -> Option<String> {
        match st.key {
            KeyState::Unreadable(why) => Some(format!(
                "Claudesk could not read the link key ({}).",
                why.plain_words()
            )),
            _ => None,
        }
    }

    /// Read the key if it has not been read (never generates: see [`Inner::ensure_key`]).
    fn read_key(&self, st: &mut CtrlState) {
        if !matches!(st.key, KeyState::Unknown) {
            return;
        }
        st.key = match self.key_store.read(st.link.key_generation) {
            KeyRead::Found(blob) => match LinkCert::from_blob(&blob) {
                Ok(c) => KeyState::Ready(c),
                Err(_) => KeyState::Unreadable(Unreadable::Corrupt),
            },
            KeyRead::NotFound => KeyState::NotFound,
            KeyRead::Unreadable(why) => KeyState::Unreadable(why),
        };
    }

    /// Generate a key ONLY from `NotFound` (arch §C), via the one rule in `ensure_link_key`.
    fn ensure_key(&self, st: &mut CtrlState) {
        if !matches!(st.key, KeyState::NotFound) {
            return;
        }
        let identity = self.identity;
        let generated = ensure_link_key(self.key_store.as_ref(), st.link.key_generation, || {
            LinkCert::generate(identity).ok().map(|c| c.to_blob())
        });
        st.key = match generated {
            EnsuredKey::Ready { blob, .. } => match LinkCert::from_blob(&blob) {
                Ok(c) => KeyState::Ready(c),
                Err(_) => KeyState::Unreadable(Unreadable::Corrupt),
            },
            EnsuredKey::Unreadable(why) => KeyState::Unreadable(why),
            EnsuredKey::WriteFailed(code) => KeyState::WriteFailed(code),
        };
    }

    /// The local network now. ⚠️ Spawns `scutil` in production: only the poll calls it.
    fn read_network(&self) -> Result<Option<LocalNetwork>, NetworkUnread> {
        match &self.opts.network_source {
            Some(stand_in) => stand_in(),
            None => net::read_local_network(),
        }
    }

    /// An operator action (link on, sheet open) retries a key write that failed.
    fn retry_key_write(st: &mut CtrlState) {
        if matches!(st.key, KeyState::WriteFailed(_)) {
            st.key = KeyState::NotFound;
        }
    }

    /// Every error the sheet shows, in plain words, in one line.
    fn last_error(&self, st: &CtrlState) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let KeyState::WriteFailed(code) = st.key {
            parts.push(format!(
                "Claudesk could not save a new link key (error {code})."
            ));
        }
        parts.extend(st.tailnet_error.iter().cloned());
        parts.extend(st.wifi_error.iter().cloned());
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// What a tick compares to decide whether the sheet needs an update.
    fn view_key(
        &self,
        st: &CtrlState,
    ) -> (
        Option<SocketAddr>,
        Option<SocketAddr>,
        Option<String>,
        Option<LocalNetwork>,
        bool,
    ) {
        (
            st.tailnet.as_ref().map(|l| l.addr),
            st.wifi.as_ref().map(|l| l.addr),
            self.last_error(st),
            st.network.clone(),
            st.tailnet_missing,
        )
    }

    /// The networks, borrowed from `st` for one operation: the ONE way the stored rows, the
    /// temporary trust and the current network are read or changed together.
    fn networks(st: &mut CtrlState) -> networks::Networks<'_> {
        networks::Networks {
            rows: &mut st.link.trusted_networks,
            temporary: &mut st.temp_trust,
            current: st.network.as_ref(),
        }
    }

    fn slot(st: &mut CtrlState, kind: ListenerKind) -> &mut Option<Running> {
        match kind {
            ListenerKind::Tailnet => &mut st.tailnet,
            ListenerKind::Wifi => &mut st.wifi,
        }
    }

    fn error_slot(st: &mut CtrlState, kind: ListenerKind) -> &mut Option<String> {
        match kind {
            ListenerKind::Tailnet => &mut st.tailnet_error,
            ListenerKind::Wifi => &mut st.wifi_error,
        }
    }

    /// Stop one listener: its socket, and the session IT accepted (never the other's).
    fn stop_listener(&self, st: &mut CtrlState, kind: ListenerKind) {
        if let Some(r) = Self::slot(st, kind).take() {
            r.task.abort();
            self.server.stop_serving(r.epoch);
            if kind == ListenerKind::Wifi {
                self.server.set_lan(None);
            }
            log(&format!("{} listener stopped", kind.words()));
        }
    }

    fn stop_all(&self, st: &mut CtrlState) {
        self.stop_listener(st, ListenerKind::Tailnet);
        self.stop_listener(st, ListenerKind::Wifi);
        st.tailnet_missing = false;
    }

    /// THE bind decision, applied (arch §B) to both listeners.
    fn apply_bind_decision(&self, st: &mut CtrlState) {
        let paired = st.link.phone.is_some();
        // The cheap half first: with the link off (or nothing to listen for) the key store is
        // never touched.
        if !net::should_listen(st.link.enabled, paired, st.sheet_open, true) {
            self.stop_all(st);
            st.tailnet_error = None;
            st.wifi_error = None;
            return;
        }
        self.read_key(st);
        let key_readable = !matches!(st.key, KeyState::Unreadable(_));
        let listen = net::should_listen(st.link.enabled, paired, st.sheet_open, key_readable);
        if !listen {
            self.stop_all(st);
            return;
        }
        self.ensure_key(st);
        let KeyState::Ready(cert) = st.key.clone() else {
            self.stop_all(st);
            return;
        };
        let port = self.opts.port_override.unwrap_or(st.link.port);

        let ts_ip = (self.opts.addr_source)();
        self.place(st, ListenerKind::Tailnet, ts_ip, port, &cert);

        let wifi_ip = net::should_listen_wifi(listen, Self::networks(st).is_current_trusted())
            .then(|| st.network.as_ref().map(|n| IpAddr::V4(n.addr)))
            .flatten();
        self.place(st, ListenerKind::Wifi, wifi_ip, port, &cert);

        // No tailnet address: a note while Wi-Fi carries the link, the failure otherwise.
        st.tailnet_missing = ts_ip.is_none() && st.wifi.is_some();
        if ts_ip.is_none() && st.wifi.is_none() {
            st.tailnet_error = Some(
                "No tailnet address, so the phone link is not listening. Is Tailscale running? (Or trust this network below.)"
                    .to_string(),
            );
        }
    }

    /// One listener to `ip:port` (or none when `ip` is `None`), reusing it when it already
    /// listens there with this key.
    fn place(
        &self,
        st: &mut CtrlState,
        kind: ListenerKind,
        ip: Option<IpAddr>,
        port: u16,
        cert: &LinkCert,
    ) {
        *Self::error_slot(st, kind) = None;
        let Some(ip) = ip else {
            self.stop_listener(st, kind);
            return;
        };
        if let Some(r) = Self::slot(st, kind).as_ref() {
            if r.addr.ip() == ip && r.requested_port == port && r.cert_fp == cert.fingerprint {
                return; // already listening where it should
            }
        }
        self.stop_listener(st, kind);
        match self.bind(ip, port, cert) {
            Ok((addr, epoch, task)) => {
                *Self::slot(st, kind) = Some(Running {
                    addr,
                    requested_port: port,
                    cert_fp: cert.fingerprint,
                    epoch,
                    task,
                });
                if kind == ListenerKind::Wifi {
                    self.server.set_lan(Some(addr));
                }
                log(&format!("{} listener started", kind.words()));
            }
            Err(words) => *Self::error_slot(st, kind) = Some(words),
        }
    }

    /// Bind `ip:port` and start its accept loop. `Err` in plain words naming the port.
    fn bind(
        &self,
        ip: IpAddr,
        port: u16,
        cert: &LinkCert,
    ) -> Result<(SocketAddr, u64, JoinHandle<()>), String> {
        let std_listener = match std::net::TcpListener::bind(SocketAddr::new(ip, port)) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                return Err(format!(
                    "Port {port} is already in use, so the phone link cannot listen. Quit the other program using it."
                ));
            }
            Err(e) => return Err(format!("The phone link could not listen: {e}")),
        };
        let addr = std_listener
            .local_addr()
            .unwrap_or(SocketAddr::new(ip, port));
        std_listener
            .set_nonblocking(true)
            .map_err(|e| format!("The phone link could not listen: {e}"))?;
        let config = server_config(cert, self.server.policy.clone()).map_err(|e| e.to_string())?;
        let listener = {
            let _guard = self.rt.enter();
            tokio::net::TcpListener::from_std(std_listener)
        }
        .map_err(|e| format!("The phone link could not listen: {e}"))?;
        // An `async move` block: the accept loop runs on a tokio worker, never on the (possibly
        // main) thread that applied the bind decision. `sync_commands_do_not_block.rs` cuts the
        // walk at a spawn's async-block argument, and only there.
        let acceptor = tokio_rustls::TlsAcceptor::from(config);
        let shared = self.server.clone();
        let epoch = self.server.start_serving();
        let task = self
            .rt
            .spawn(async move { accept_loop(listener, acceptor, shared, epoch).await });
        Ok((addr, epoch, task))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion_link::networks::NETWORK_LABEL_MAX_CHARS;
    use crate::companion_link::store::keystore::FakeKeyStore;
    use crate::companion_link::store::TrustedNetwork;
    use crate::companion_link::tls::test_support::{client_config, ClientAuth};
    use serde_json::Value;
    use std::net::Ipv4Addr;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    type Client = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

    fn fast() -> Timings {
        Timings {
            code_ttl: Duration::from_secs(30),
            first_message: Duration::from_millis(300),
            ping_every: Duration::from_secs(30),
            silence_drop: Duration::from_secs(30),
            handshake: Duration::from_secs(5),
            reply_timeout: Duration::from_secs(5),
            write_deadline: Duration::from_secs(5),
            request_deadline: Duration::from_secs(5),
            push_within: Duration::from_secs(5),
        }
    }

    struct Rig {
        ctrl: LinkController,
        store: Arc<FakeKeyStore>,
        dir: tempfile::TempDir,
        /// What the tailnet finder returns (default 127.0.0.1).
        ts: Arc<Mutex<Option<IpAddr>>>,
        /// What the local-network reader returns (default none).
        net: Arc<Mutex<Option<LocalNetwork>>>,
        /// Makes that reader fail, as a timed-out `scutil` does.
        net_unreadable: Arc<std::sync::atomic::AtomicBool>,
    }

    fn rig_with(timings: Timings, store: Arc<FakeKeyStore>, dir: tempfile::TempDir) -> Rig {
        rig_full(timings, store, dir, Arc::new(Vec::new))
    }

    fn rig_full(
        timings: Timings,
        store: Arc<FakeKeyStore>,
        dir: tempfile::TempDir,
        status_source: StatusSource,
    ) -> Rig {
        rig_routed(
            timings,
            store,
            dir,
            status_source,
            Arc::new(|_| false),
            Arc::new(|| Box::pin(async { Ok(()) })),
        )
    }

    fn rig_routed(
        timings: Timings,
        store: Arc<FakeKeyStore>,
        dir: tempfile::TempDir,
        status_source: StatusSource,
        request_emit: RequestEmit,
        activate: Activate,
    ) -> Rig {
        let ts = Arc::new(Mutex::new(Some(IpAddr::V4(Ipv4Addr::LOCALHOST))));
        let net: Arc<Mutex<Option<LocalNetwork>>> = Arc::new(Mutex::new(None));
        let net_unreadable = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (ts_src, net_src, unreadable) = (ts.clone(), net.clone(), net_unreadable.clone());
        let ctrl = LinkController::new(
            "com.claudesk.app.dev",
            dir.path(),
            store.clone(),
            Handle::current(),
            ControllerOptions {
                addr_source: Arc::new(move || *lock(&ts_src)),
                network_source: Some(Arc::new(move || {
                    if unreadable.load(std::sync::atomic::Ordering::SeqCst) {
                        return Err(NetworkUnread);
                    }
                    Ok(lock(&net_src).clone())
                })),
                port_override: Some(0),
                timings,
                claudesk_version: "0.0.0-test".into(),
                status_source,
                request_emit,
                activate,
            },
            Arc::new(|| {}),
        );
        Rig {
            ctrl,
            store,
            dir,
            ts,
            net,
            net_unreadable,
        }
    }

    fn rig(timings: Timings) -> Rig {
        rig_with(
            timings,
            Arc::new(FakeKeyStore::new()),
            tempfile::tempdir().expect("tempdir"),
        )
    }

    fn phone() -> LinkCert {
        LinkCert::generate(LinkIdentity::Dev).expect("cert")
    }

    /// Connect as `who`. `None` when the server refused the handshake (the client sees EOF
    /// before any byte; TLS 1.3 reports a client-cert refusal only on the first read).
    async fn connect(r: &Rig, who: &LinkCert) -> BufReader<Client> {
        connect_at(r, who, r.ctrl.listen_addr().expect("listening")).await
    }

    /// [`connect`] to a given listener (the Wi-Fi one, WP5).
    async fn connect_at(r: &Rig, who: &LinkCert, addr: SocketAddr) -> BufReader<Client> {
        let server_cert = r.ctrl.server_cert().expect("key ready");
        let connector = tokio_rustls::TlsConnector::from(client_config(
            &server_cert,
            ClientAuth::Cert(who),
            false,
        ));
        let tcp = tokio::net::TcpStream::connect(addr).await.expect("tcp");
        let name = rustls::pki_types::ServerName::try_from("claudesk.invalid").expect("name");
        let tls = connector
            .connect(name, tcp)
            .await
            .expect("client handshake");
        BufReader::new(tls)
    }

    /// The next JSON line, or `None` on EOF / error / 2 s of nothing.
    async fn next(c: &mut BufReader<Client>) -> Option<Value> {
        match read(c).await {
            Read::Msg(v) => Some(v),
            Read::Closed | Read::Silent => None,
        }
    }

    /// One read, telling a CLOSED connection (EOF, or the TLS error a refused handshake
    /// surfaces as) apart from a SILENT one. ⚠️ "Closed" assertions must use [`closed`]: an
    /// open-but-quiet connection also yields no message, and a test that cannot tell the two
    /// apart passes when Claudesk forgets to close (the WP2 Phase 2 replace mutant did).
    async fn read(c: &mut BufReader<Client>) -> Read {
        let mut line = String::new();
        match tokio::time::timeout(Duration::from_secs(2), c.read_line(&mut line)).await {
            Ok(Ok(0)) | Ok(Err(_)) => Read::Closed,
            Ok(Ok(_)) => match serde_json::from_str(line.trim()) {
                Ok(v) => Read::Msg(v),
                Err(_) => Read::Closed,
            },
            Err(_) => Read::Silent,
        }
    }

    enum Read {
        Msg(Value),
        Closed,
        Silent,
    }

    /// True only if Claudesk CLOSED the connection (pings before the close are skipped; any
    /// other message, or 2 s of silence, is `false`).
    async fn closed(c: &mut BufReader<Client>) -> bool {
        loop {
            match read(c).await {
                Read::Closed => return true,
                Read::Silent => return false,
                Read::Msg(v) if v["type"] == "ping" => continue,
                Read::Msg(_) => return false,
            }
        }
    }

    /// The next non-ping message.
    async fn next_msg(c: &mut BufReader<Client>) -> Option<Value> {
        loop {
            let v = next(c).await?;
            if v["type"] != "ping" {
                return Some(v);
            }
        }
    }

    async fn send(c: &mut BufReader<Client>, line: &str) {
        let s = c.get_mut();
        s.write_all(line.as_bytes()).await.expect("write");
        s.write_all(b"\n").await.expect("write");
        s.flush().await.expect("flush");
    }

    fn pair_line(code: &str) -> String {
        format!(r#"{{"type":"pair","req_id":1,"code":"{code}","phone_label":"placeholder-phone"}}"#)
    }

    async fn wait_for(cond: impl Fn() -> bool) -> bool {
        for _ in 0..100 {
            if cond() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    /// Pair `who` end to end; returns the still-open authenticated connection after `hello`.
    async fn pair(r: &Rig, who: &LinkCert) -> BufReader<Client> {
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(r, who).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|p| p.pending_label)
                .is_some())
            .await
        );
        assert!(r.ctrl.pairing_confirm());
        let res = next_msg(&mut c).await.expect("result");
        assert_eq!(res["type"], "result");
        assert_eq!(res["ok"], true, "{res}");
        let hello = next_msg(&mut c).await.expect("hello");
        assert_eq!(hello["type"], "hello");
        c
    }

    // ---- listener lifecycle ---------------------------------------------------------------

    #[tokio::test]
    async fn link_off_binds_nothing_and_never_reads_the_key() {
        let r = rig(fast());
        r.ctrl.start_link();
        assert_eq!(r.ctrl.listen_addr(), None);
        // On but unpaired with the sheet closed: still nothing.
        r.ctrl.set_enabled(true);
        assert_eq!(r.ctrl.listen_addr(), None);
        assert!(
            r.store.writes.lock().expect("lock").is_empty(),
            "no key generated"
        );
        assert!(!r.ctrl.state().listening);
    }

    #[tokio::test]
    async fn opening_the_sheet_turns_the_link_on_generates_a_key_and_listens() {
        let r = rig(fast());
        let t = r.ctrl.pairing_open().expect("ticket");
        assert!(r.ctrl.state().enabled);
        assert!(r.ctrl.listen_addr().is_some());
        assert_eq!(t.ts_addr, r.ctrl.listen_addr());
        assert_eq!(t.lan_addr, None, "no trusted network");
        assert_eq!(*r.store.writes.lock().expect("lock"), vec![0]);
        assert_eq!(t.code.len(), 26);
        // Closing the sheet while unpaired stops the listener.
        r.ctrl.pairing_close();
        assert_eq!(r.ctrl.listen_addr(), None);
    }

    #[tokio::test]
    async fn an_unreadable_key_binds_nothing_writes_nothing_and_says_why() {
        let store = Arc::new(FakeKeyStore::new());
        store
            .items
            .lock()
            .expect("lock")
            .insert(0, b"release-key".to_vec());
        store
            .unreadable
            .lock()
            .expect("lock")
            .insert(0, Unreadable::Os(-25293));
        let r = rig_with(fast(), store, tempfile::tempdir().expect("tempdir"));
        let err = r.ctrl.pairing_open().expect_err("no ticket without a key");
        assert!(err.contains("could not read the link key"), "{err}");
        assert_eq!(r.ctrl.listen_addr(), None);
        assert!(r.store.writes.lock().expect("lock").is_empty());
        assert!(r.ctrl.state().key_problem.is_some());
    }

    #[tokio::test]
    async fn a_locked_keychain_recovers_on_the_tick_and_then_listens() {
        let store = Arc::new(FakeKeyStore::new());
        let cert = LinkCert::generate(LinkIdentity::Dev).expect("cert");
        store.items.lock().expect("lock").insert(0, cert.to_blob());
        store.unreadable.lock().expect("lock").insert(
            0,
            Unreadable::Os(super::super::store::keystore::ERR_SEC_INTERACTION_NOT_ALLOWED),
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let mut link = LinkFile::default_for(LinkIdentity::Dev);
        link.enabled = true;
        link.phone = Some(PairedPhone {
            cert_sha256: fingerprint_hex(&phone().fingerprint),
            label: "placeholder-phone".into(),
            paired_at: 1,
        });
        write_link_file(&link_file_path(dir.path()), &link).expect("write");
        let r = rig_with(fast(), store, dir);
        r.ctrl.start_link();
        assert_eq!(r.ctrl.listen_addr(), None);
        assert!(r.ctrl.state().key_waiting_for_unlock);

        r.store.unreadable.lock().expect("lock").clear(); // the keychain unlocked
        r.ctrl.tick();
        assert!(r.ctrl.listen_addr().is_some());
        assert_eq!(
            r.ctrl.server_cert().expect("cert").fingerprint,
            cert.fingerprint
        );
        assert!(
            r.store.writes.lock().expect("lock").is_empty(),
            "the existing key was used"
        );
    }

    #[tokio::test]
    async fn a_taken_port_is_reported_in_plain_words_naming_the_port() {
        let taken = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        let port = taken.local_addr().expect("addr").port();
        let store = Arc::new(FakeKeyStore::new());
        let dir = tempfile::tempdir().expect("tempdir");
        let ctrl = LinkController::new(
            "com.claudesk.app.dev",
            dir.path(),
            store,
            Handle::current(),
            ControllerOptions {
                addr_source: Arc::new(|| Some(IpAddr::V4(Ipv4Addr::LOCALHOST))),
                network_source: Some(Arc::new(|| Ok(None))),
                port_override: Some(port),
                timings: fast(),
                claudesk_version: "0.0.0-test".into(),
                status_source: Arc::new(Vec::new),
                request_emit: Arc::new(|_| false),
                activate: Arc::new(|| Box::pin(async { Ok(()) })),
            },
            Arc::new(|| {}),
        );
        let _ = ctrl.pairing_open();
        let err = ctrl.state().last_error.expect("an error");
        assert!(err.contains(&port.to_string()), "{err}");
        assert_eq!(ctrl.listen_addr(), None);
    }

    #[tokio::test]
    async fn no_tailnet_address_means_no_listener_and_a_plain_reason() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctrl = LinkController::new(
            "com.claudesk.app.dev",
            dir.path(),
            Arc::new(FakeKeyStore::new()),
            Handle::current(),
            ControllerOptions {
                addr_source: Arc::new(|| None),
                network_source: Some(Arc::new(|| Ok(None))),
                port_override: Some(0),
                timings: fast(),
                claudesk_version: "0.0.0-test".into(),
                status_source: Arc::new(Vec::new),
                request_emit: Arc::new(|_| false),
                activate: Arc::new(|| Box::pin(async { Ok(()) })),
            },
            Arc::new(|| {}),
        );
        let _ = ctrl.pairing_open();
        assert_eq!(ctrl.listen_addr(), None);
        assert!(ctrl
            .state()
            .last_error
            .expect("error")
            .contains("Tailscale"));
    }

    // ---- pairing ----------------------------------------------------------------------------

    #[tokio::test]
    async fn confirm_pins_the_phone_in_link_json_and_continues_the_same_connection() {
        let r = rig(fast());
        let p = phone();
        let mut c = pair(&r, &p).await;
        let (link, _) = read_link_file(&link_file_path(r.dir.path()), LinkIdentity::Dev);
        let saved = link.phone.expect("pinned");
        assert_eq!(saved.cert_sha256, fingerprint_hex(&p.fingerprint));
        assert_eq!(saved.label, "placeholder-phone");
        assert!(r.ctrl.state().connected);
        assert!(!r.ctrl.state().sheet_open, "the sheet closes on confirm");
        // Still the same, now authenticated, connection.
        send(&mut c, r#"{"type":"ping"}"#).await;
        assert_eq!(next_msg(&mut c).await.expect("pong")["type"], "pong");
    }

    // ---- WP2 review MAJORs (WBS 3.0) ---------------------------------------------------------

    /// Make the app-data dir unwritable (`link.json`'s temp file cannot be created) or writable.
    fn set_writable(dir: &Path, writable: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if writable { 0o700 } else { 0o500 };
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).expect("chmod");
    }

    #[tokio::test]
    async fn a_failed_save_stays_visible_after_the_bind_decision_for_link_off_and_unpair() {
        let r = rig(fast());
        r.ctrl.pairing_open().expect("ticket");
        assert_eq!(r.ctrl.state().persist_error, None);

        set_writable(r.dir.path(), false);
        r.ctrl.set_enabled(false);
        let st = r.ctrl.state();
        set_writable(r.dir.path(), true);
        assert!(!st.listening, "the bind decision ran (nothing listens)");
        let err = st
            .persist_error
            .expect("link off's failed save is reported");
        assert!(err.contains("Could not save"), "{err}");

        set_writable(r.dir.path(), false);
        r.ctrl.unpair();
        let st = r.ctrl.state();
        set_writable(r.dir.path(), true);
        assert!(
            st.persist_error.is_some(),
            "unpair's failed save is reported"
        );

        // The next successful write clears it.
        r.ctrl.set_enabled(false);
        assert_eq!(r.ctrl.state().persist_error, None);
    }

    #[tokio::test]
    async fn a_failed_save_while_pairing_pins_nothing_in_memory_or_on_disk() {
        let r = rig(fast());
        let p = phone();
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &p).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|p| p.pending_label)
                .is_some())
            .await
        );
        set_writable(r.dir.path(), false);
        assert!(r.ctrl.pairing_confirm());
        let res = next_msg(&mut c).await.expect("result");
        set_writable(r.dir.path(), true);
        assert_eq!(res["ok"], false, "{res}");
        assert_eq!(res["error"]["code"], "internal", "{res}");

        let st = r.ctrl.state();
        assert_eq!(st.paired_label, None, "the failed pairing is not in memory");
        assert!(st.persist_error.is_some(), "the failed save is reported");
        assert!(
            st.listening,
            "the sheet is still open, so the listener is up"
        );

        // No pin installed: the same phone is refused (pairing is closed after the attempt).
        let mut again = connect(&r, &p).await;
        assert!(closed(&mut again).await, "an unpinned phone is refused");

        // And a later successful write does not save the phone that failed.
        r.ctrl.set_enabled(true);
        let (link, _) = read_link_file(&link_file_path(r.dir.path()), LinkIdentity::Dev);
        assert_eq!(link.phone, None);
    }

    #[tokio::test]
    async fn a_handshake_in_flight_when_the_link_turns_off_never_becomes_a_session() {
        let r = rig(fast());
        let p = phone();
        drop(pair(&r, &p).await); // paired; the link is on and listening
        assert!(wait_for(|| !r.ctrl.state().connected).await);
        let server_cert = r.ctrl.server_cert().expect("key ready");
        let addr = r.ctrl.listen_addr().expect("listening");

        // The TCP connection is accepted, then the link goes off before the TLS handshake.
        let tcp = tokio::net::TcpStream::connect(addr).await.expect("tcp");
        tokio::time::sleep(Duration::from_millis(100)).await; // the accept loop spawns its task
        r.ctrl.set_enabled(false);
        assert!(!r.ctrl.state().listening);

        let connector = tokio_rustls::TlsConnector::from(client_config(
            &server_cert,
            ClientAuth::Cert(&p),
            false,
        ));
        let name = rustls::pki_types::ServerName::try_from("claudesk.invalid").expect("name");
        // ⚠️ Positive control: the handshake must COMPLETE (the in-flight connection really was
        // accepted before the stop), else this test would pass on a reset socket.
        let tls = connector
            .connect(name, tcp)
            .await
            .expect("the accepted connection finishes its handshake");
        let mut c = BufReader::new(tls);
        assert!(closed(&mut c).await, "no hello: the session never began");
        assert!(!r.ctrl.state().connected);
    }

    #[tokio::test]
    async fn the_pairing_qr_carries_the_listener_address_for_the_sheet() {
        let r = rig(fast());
        let qr = super::super::commands::pairing_qr(&r.ctrl).expect("qr");
        let addr = r.ctrl.listen_addr().expect("listening");
        assert_eq!(qr.addresses, vec![addr.to_string()]);
        assert!(qr.svg.starts_with("<svg"));
        assert!(qr
            .dev_uri
            .expect("dev identity")
            .contains(&addr.to_string()));
    }

    #[tokio::test]
    async fn hello_carries_protocol_version_and_identity() {
        let r = rig(fast());
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &phone()).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|p| p.pending_label)
                .is_some())
            .await
        );
        r.ctrl.pairing_confirm();
        let _ = next_msg(&mut c).await;
        let hello = next_msg(&mut c).await.expect("hello");
        assert_eq!(hello["protocol"], 1);
        assert_eq!(hello["identity"], "dev");
        assert_eq!(hello["claudesk_version"], "0.0.0-test");
        assert_eq!(
            hello["features"],
            serde_json::json!(["key_panel", "projects"])
        );
    }

    #[tokio::test]
    async fn a_wrong_code_is_refused_closes_and_consumes_the_code() {
        let r = rig(fast());
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &phone()).await;
        send(&mut c, &pair_line("WRONGWRONGWRONGWRONGWRONG0")).await;
        let res = next_msg(&mut c).await.expect("result");
        assert_eq!(res["ok"], false);
        assert_eq!(res["error"]["code"], "pairing_declined");
        assert!(closed(&mut c).await, "closed after a wrong code");
        assert!(r.ctrl.state().pairing.expect("window").consumed);

        // The right code is now useless: no unpinned certificate gets past the handshake.
        let mut c2 = connect(&r, &phone()).await;
        send(&mut c2, &pair_line(&ticket.code)).await;
        assert!(closed(&mut c2).await, "consumed code: refused");
        assert!(r.ctrl.state().paired_label.is_none());
    }

    #[tokio::test]
    async fn an_expired_code_is_refused() {
        let mut t = fast();
        t.code_ttl = Duration::from_millis(150);
        let r = rig(t);
        let ticket = r.ctrl.pairing_open().expect("ticket");
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut c = connect(&r, &phone()).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        let res = next_msg(&mut c).await.expect("result");
        assert_eq!(res["ok"], false);
        assert_eq!(res["error"]["code"], "pairing_declined");
        assert!(r.ctrl.state().paired_label.is_none());
    }

    #[tokio::test]
    async fn an_expired_code_stops_admitting_unpinned_certificates_after_the_tick() {
        let mut t = fast();
        t.code_ttl = Duration::from_millis(100);
        let r = rig(t);
        let ticket = r.ctrl.pairing_open().expect("ticket");
        tokio::time::sleep(Duration::from_millis(200)).await;
        r.ctrl.tick();
        let mut c = connect(&r, &phone()).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(closed(&mut c).await, "handshake refused after expiry");
    }

    #[tokio::test]
    async fn a_used_code_is_refused_after_a_successful_pairing() {
        let r = rig(fast());
        let first = phone();
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &first).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|p| p.pending_label)
                .is_some())
            .await
        );
        assert!(r.ctrl.pairing_confirm());
        assert_eq!(next_msg(&mut c).await.expect("result")["ok"], true);

        // A second phone replaying the SAME code (used, window closed) gets nowhere, and the
        // pin stays the first phone's.
        let mut c2 = connect(&r, &phone()).await;
        send(&mut c2, &pair_line(&ticket.code)).await;
        assert!(closed(&mut c2).await);
        let (link, _) = read_link_file(&link_file_path(r.dir.path()), LinkIdentity::Dev);
        assert_eq!(
            link.phone.expect("pinned").cert_sha256,
            fingerprint_hex(&first.fingerprint)
        );
    }

    #[tokio::test]
    async fn a_non_pair_first_message_on_a_pairing_connection_closes_it() {
        let r = rig(fast());
        let _ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &phone()).await;
        send(&mut c, r#"{"type":"ping"}"#).await;
        assert!(closed(&mut c).await, "closed with no reply");
    }

    #[tokio::test]
    async fn a_pairing_connection_that_says_nothing_is_closed_at_the_deadline() {
        let r = rig(fast()); // first_message = 300 ms
        let _ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &phone()).await;
        let started = std::time::Instant::now();
        assert!(closed(&mut c).await);
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "closed by the deadline"
        );
    }

    #[tokio::test]
    async fn cancel_declines_and_pins_nothing() {
        let r = rig(fast());
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &phone()).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|p| p.pending_label)
                .is_some())
            .await
        );
        assert!(r.ctrl.pairing_cancel());
        let res = next_msg(&mut c).await.expect("result");
        assert_eq!(res["ok"], false);
        assert_eq!(res["error"]["code"], "pairing_declined");
        assert!(closed(&mut c).await);
        assert!(r.ctrl.state().paired_label.is_none());
    }

    // ---- the authenticated session -----------------------------------------------------------

    #[tokio::test]
    async fn a_second_authenticated_connection_replaces_the_first() {
        let r = rig(fast());
        let p = phone();
        let mut first = pair(&r, &p).await;
        let mut second = connect(&r, &p).await;
        assert_eq!(next_msg(&mut second).await.expect("hello")["type"], "hello");
        assert!(closed(&mut first).await, "the first connection is closed");
        send(&mut second, r#"{"type":"ping"}"#).await;
        assert_eq!(next_msg(&mut second).await.expect("pong")["type"], "pong");
    }

    #[tokio::test]
    async fn a_line_over_64_kib_closes_the_connection() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        let big = format!(r#"{{"type":"ping","pad":"{}"}}"#, "x".repeat(64 * 1024));
        send(&mut c, &big).await;
        assert!(closed(&mut c).await, "closed, no pong");
    }

    #[tokio::test]
    async fn a_line_at_the_cap_is_accepted() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        let shell = r#"{"type":"ping","pad":""}"#;
        let pad = "x".repeat(64 * 1024 - shell.len());
        send(&mut c, &format!(r#"{{"type":"ping","pad":"{pad}"}}"#)).await;
        assert_eq!(next_msg(&mut c).await.expect("pong")["type"], "pong");
    }

    /// A rig whose webview is a channel the test answers (or ignores), and whose `activate`
    /// counts its calls.
    struct Routed {
        r: Rig,
        asked: tokio::sync::mpsc::UnboundedReceiver<crate::companion_link::bridge::BridgeRequest>,
        activations: Arc<std::sync::atomic::AtomicUsize>,
    }

    fn routed(timings: Timings) -> Routed {
        let (tx, asked) = tokio::sync::mpsc::unbounded_channel();
        let activations = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let a = activations.clone();
        let r = rig_routed(
            timings,
            Arc::new(FakeKeyStore::new()),
            tempfile::tempdir().expect("tempdir"),
            Arc::new(Vec::new),
            Arc::new(move |req: &crate::companion_link::bridge::BridgeRequest| {
                tx.send(req.clone()).is_ok()
            }),
            Arc::new(move || {
                a.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Box::pin(async { Ok(()) }) as RouteFuture
            }),
        );
        Routed {
            r,
            asked,
            activations,
        }
    }

    fn web_ok() -> WebReply {
        serde_json::from_value(serde_json::json!({"ok": true})).expect("reply")
    }

    async fn next_asked(rt: &mut Routed) -> crate::companion_link::bridge::BridgeRequest {
        tokio::time::timeout(Duration::from_secs(2), rt.asked.recv())
            .await
            .expect("the webview was asked in time")
            .expect("asked")
    }

    /// The next `result`, skipping pings and pushes.
    async fn next_result(c: &mut BufReader<Client>) -> Option<Value> {
        loop {
            let v = next_msg(c).await?;
            if v["type"] == "result" {
                return Some(v);
            }
        }
    }

    /// `companion_remote_session` as the webview calls it before answering: a session already on.
    fn begin_on(ctrl: &LinkController, id: &str) {
        let status = crate::cc_status_file::CcStatus {
            activity: crate::cc_status_file::Activity::TakesInput,
            remote_id: Some(id.to_string()),
            prompted_at_ms: None,
        };
        let refused = ctrl
            .remote_sessions()
            .begin(
                "ws-2",
                "cc-1",
                None,
                Arc::new(move || Ok(status.clone())),
                |_| panic!("nothing is typed when it is on"),
            )
            .expect("begin");
        assert_eq!(refused, None);
    }

    const REMOTE_SESSION: &str =
        r#"{"type":"run_command","req_id":"r","workspace_id":"ws-2","command":"remote_session"}"#;

    #[tokio::test]
    async fn remote_session_answers_first_then_pushes_once_and_logs_no_id() {
        let cap = crate::companion_link::log::capture();
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        for (req_id, id) in [("r1", "cse_secretA"), ("r2", "session_secretB")] {
            let line =
                REMOTE_SESSION.replace(r#""req_id":"r""#, &format!(r#""req_id":"{req_id}""#));
            send(&mut c, &line).await;
            let asked = next_asked(&mut rt).await;
            begin_on(&rt.r.ctrl, id);
            assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
            // The very next messages, in order: nothing is skipped over (besides `hello`).
            let mut got = Vec::new();
            while got.len() < 2 {
                let v = next_msg(&mut c).await.expect("a message");
                if v["type"] != "hello" {
                    got.push(v);
                }
            }
            assert_eq!(
                (&got[0]["type"], &got[0]["ok"]),
                (&"result".into(), &true.into())
            );
            assert_eq!(
                got[1],
                serde_json::json!({"type":"remote_session","req_id":req_id,"workspace_id":"ws-2","state":"on","session_id":id})
            );
        }
        let lines = cap.take();
        assert!(lines.iter().any(|l| l.contains("request: run_command")));
        assert!(!lines.iter().any(|l| l.contains("secret")), "{lines:?}");
    }

    #[tokio::test]
    async fn a_refused_remote_session_pushes_nothing_and_a_stale_outcome_is_never_sent() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        // Left behind by a request whose ok came too late.
        begin_on(&rt.r.ctrl, "cse_stale");
        send(&mut c, REMOTE_SESSION).await;
        let asked = next_asked(&mut rt).await;
        let refusal = serde_json::from_value(serde_json::json!(
            {"ok": false, "error": {"code": "waiting_for_answer", "message": "a question"}}
        ));
        assert!(rt.r.ctrl.reply(asked.req_id, refusal.expect("reply")));
        let res = next_result(&mut c).await.expect("result");
        assert_eq!(res["error"]["code"], "waiting_for_answer");
        send(&mut c, r#"{"type":"ping"}"#).await;
        assert_eq!(next_msg(&mut c).await.expect("pong")["type"], "pong");

        // An ok with no outcome (a bug) still owes its push: failed, not the stale ID.
        begin_on(&rt.r.ctrl, "cse_stale");
        send(&mut c, REMOTE_SESSION).await;
        let asked = next_asked(&mut rt).await;
        assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
        assert_eq!(next_result(&mut c).await.expect("result")["ok"], true);
        let push = next_msg(&mut c).await.expect("push");
        assert_eq!(
            (&push["state"], &push["req_id"]),
            (&"failed".into(), &"r".into())
        );
    }

    #[tokio::test]
    async fn a_routed_request_is_asked_of_the_webview_and_its_answer_reaches_the_phone() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(
            &mut c,
            r#"{"type":"run_command","req_id":"p-9","workspace_id":"ws-2","command":"clear","extra":1}"#,
        )
        .await;
        let asked = next_asked(&mut rt).await;
        assert_eq!(
            serde_json::to_value(&asked.request).expect("json"),
            serde_json::json!({"type":"run_command","workspace_id":"ws-2","command":"clear"}),
            "the webview gets the normalised request, never the phone's raw line"
        );
        assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
        let res = next_result(&mut c).await.expect("result");
        assert_eq!(res["req_id"], "p-9", "the phone's own id is echoed");
        assert_eq!(res["ok"], true);
        assert_eq!(rt.activations.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    fn body(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().expect("object").clone()
    }

    const CREATE: &str =
        r#"{"type":"create_folder","req_id":"c-1","root_id":"r-1","name":" my idea "}"#;

    /// The next message that is not a ping, exactly as it comes: nothing is skipped over.
    async fn next_raw(c: &mut BufReader<Client>) -> Value {
        loop {
            let v = next_msg(c).await.expect("a message");
            if v["type"] != "hello" {
                return v;
            }
        }
    }

    #[tokio::test]
    async fn a_created_project_is_answered_first_then_pushed_exactly_once() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, CREATE).await;
        let asked = next_asked(&mut rt).await;
        assert_eq!(
            serde_json::to_value(&asked.request).expect("json"),
            serde_json::json!({"type":"create_folder","root_id":"r-1","name":"my idea"}),
        );
        let token = asked.push.expect("a token to push with");
        // The outcome is ready BEFORE the answer: the result still goes first.
        let opened = || body(serde_json::json!({"state":"opened","workspace_id":"ws-4"}));
        assert!(rt.r.ctrl.deliver_push(token, opened()));
        assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
        assert_eq!(next_raw(&mut c).await["type"], "result");
        assert_eq!(
            next_raw(&mut c).await,
            serde_json::json!({
                "type":"project_open","req_id":"c-1","state":"opened","workspace_id":"ws-4"
            }),
        );
        assert!(!rt.r.ctrl.deliver_push(token, opened()), "only once");
    }

    #[tokio::test]
    async fn opening_a_listed_project_owes_the_same_push_and_needs_an_id() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"open_project","req_id":1}"#).await;
        assert_eq!(next_raw(&mut c).await["error"]["code"], "bad_request");
        send(
            &mut c,
            r#"{"type":"open_project","req_id":"o-1","project_id":"project-1-0"}"#,
        )
        .await;
        let asked = next_asked(&mut rt).await;
        assert_eq!(
            serde_json::to_value(&asked.request).expect("json"),
            serde_json::json!({"type":"open_project","project_id":"project-1-0"}),
        );
        let failed = body(serde_json::json!({"state":"failed","message":"no"}));
        assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
        assert!(rt.r.ctrl.deliver_push(asked.push.expect("a token"), failed));
        assert_eq!(next_raw(&mut c).await["type"], "result");
        assert_eq!(
            next_raw(&mut c).await,
            serde_json::json!({
                "type":"project_open","req_id":"o-1","state":"failed","message":"no"
            }),
        );
    }

    #[tokio::test]
    async fn only_a_yes_owes_a_push_and_an_answer_must_be_a_plain_yes_or_no() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        for (line, owes) in [
            (r#"{"type":"open_folder","req_id":1,"folder_id":"f"}"#, true),
            (r#"{"type":"list_folders","req_id":1,"root_id":"r"}"#, false),
            (
                r#"{"type":"answer_trust","req_id":1,"workspace_id":"w","trust":true}"#,
                true,
            ),
            (
                r#"{"type":"answer_trust","req_id":1,"workspace_id":"w","trust":false}"#,
                false,
            ),
            (
                r#"{"type":"answer_bypass","req_id":1,"workspace_id":"w","accept":true}"#,
                true,
            ),
            (
                r#"{"type":"answer_bypass","req_id":1,"workspace_id":"w","accept":false}"#,
                false,
            ),
        ] {
            send(&mut c, line).await;
            let asked = next_asked(&mut rt).await;
            assert_eq!(asked.push.is_some(), owes, "{line}");
            let mut sent = serde_json::to_value(&asked.request).expect("json");
            sent["req_id"] = 1.into();
            assert_eq!(sent, serde_json::from_str::<Value>(line).expect("json"));
            rt.r.ctrl.reply(asked.req_id, web_ok());
            assert_eq!(next_raw(&mut c).await["type"], "result");
            if let Some(token) = asked.push {
                let done = body(serde_json::json!({"state":"failed","message":"x"}));
                assert!(rt.r.ctrl.deliver_push(token, done));
                assert_eq!(next_raw(&mut c).await["type"], "project_open");
            }
        }
        for line in [
            r#"{"type":"answer_trust","req_id":1,"workspace_id":"w"}"#,
            r#"{"type":"answer_trust","req_id":1,"workspace_id":"w","trust":"yes"}"#,
            r#"{"type":"answer_bypass","req_id":1,"workspace_id":"w","trust":true}"#,
            r#"{"type":"answer_trust","req_id":1,"trust":true}"#,
            r#"{"type":"list_folders","req_id":1}"#,
            r#"{"type":"open_folder","req_id":1,"root_id":"r"}"#,
        ] {
            send(&mut c, line).await;
            assert_eq!(
                next_raw(&mut c).await["error"]["code"],
                "bad_request",
                "{line}"
            );
        }
    }

    #[tokio::test]
    async fn a_list_longer_than_a_line_is_cut_before_it_is_sent() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"list_projects","req_id":"l-1"}"#).await;
        let asked = next_asked(&mut rt).await;
        let items = vec![serde_json::json!({"name": "x".repeat(100)}); 1000];
        let reply = serde_json::json!({
            "ok":true,"push":{"type":"projects","items":items,"roots":[],"truncated":false}
        });
        rt.r.ctrl
            .reply(asked.req_id, serde_json::from_value(reply).expect("reply"));
        assert_eq!(next_raw(&mut c).await["type"], "result");
        let list = next_raw(&mut c).await;
        assert_eq!(list["truncated"], true);
        assert!(list.to_string().len() <= super::super::protocol::MAX_LINE_BYTES);
    }

    #[tokio::test]
    async fn an_open_nobody_finishes_is_pushed_as_failed_and_a_late_outcome_is_refused() {
        let mut rt = routed(Timings {
            push_within: Duration::from_millis(150),
            ..fast()
        });
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, CREATE).await;
        let asked = next_asked(&mut rt).await;
        assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
        assert_eq!(next_raw(&mut c).await["ok"], true);
        let push = next_raw(&mut c).await;
        assert_eq!(
            (&push["type"], &push["req_id"], &push["state"]),
            (&"project_open".into(), &"c-1".into(), &"failed".into())
        );
        assert!(push["message"].as_str().is_some_and(|m| !m.is_empty()));
        let late = body(serde_json::json!({"state":"opened"}));
        assert!(!rt.r.ctrl.deliver_push(asked.push.expect("token"), late));
    }

    #[tokio::test]
    async fn a_refused_create_owes_no_push_and_a_bad_name_never_reaches_the_webview() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, CREATE).await;
        let asked = next_asked(&mut rt).await;
        let no = serde_json::json!({"ok":false,"error":{"code":"bad_request","message":"taken"}});
        rt.r.ctrl
            .reply(asked.req_id, serde_json::from_value(no).expect("reply"));
        assert_eq!(next_raw(&mut c).await["error"]["message"], "taken");
        let token = asked.push.expect("token");
        assert!(!rt.r.ctrl.deliver_push(token, body(serde_json::json!({}))));
        for name in ["../x", "a/b", ".x", " ", &"x".repeat(101)] {
            let line = serde_json::json!({
                "type":"create_folder","req_id":1,"root_id":"r-1","name":name
            });
            send(&mut c, &line.to_string()).await;
            assert_eq!(
                next_raw(&mut c).await["error"]["code"],
                "bad_request",
                "{name}"
            );
        }
        assert!(rt.asked.try_recv().is_err(), "nothing was routed");
    }

    #[tokio::test]
    async fn a_list_follows_its_result_with_the_phones_own_req_id() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"list_projects","req_id":"l-1"}"#).await;
        let asked = next_asked(&mut rt).await;
        assert_eq!(asked.push, None, "a list owes nothing later");
        let reply = serde_json::json!({
            "ok":true,"push":{"type":"projects","items":[],"roots":[],"truncated":false}
        });
        rt.r.ctrl
            .reply(asked.req_id, serde_json::from_value(reply).expect("reply"));
        assert_eq!(next_raw(&mut c).await["type"], "result");
        let list = next_raw(&mut c).await;
        assert_eq!(
            (&list["type"], &list["req_id"]),
            (&"projects".into(), &"l-1".into())
        );
    }

    /// The phone sends these around a prompt, with another app in front.
    #[tokio::test]
    async fn show_docs_and_show_prompt_are_routed_to_the_webview_and_never_activate_the_window() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        for command in ["show_docs", "show_prompt"] {
            send(
                &mut c,
                &format!(
                    r#"{{"type":"run_command","req_id":"p-10","workspace_id":"ws-2","command":"{command}"}}"#
                ),
            )
            .await;
            let asked = next_asked(&mut rt).await;
            assert_eq!(
                serde_json::to_value(&asked.request).expect("json"),
                serde_json::json!({"type":"run_command","workspace_id":"ws-2","command":command}),
            );
            assert!(rt.r.ctrl.reply(asked.req_id, web_ok()));
            let res = next_result(&mut c).await.expect("result");
            assert_eq!(res["ok"], true, "{command}");
        }
        assert_eq!(rt.activations.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_webview_refusal_reaches_the_phone_with_its_code_and_words() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(
            &mut c,
            r#"{"type":"send_prompt","req_id":4,"workspace_id":"ws-7"}"#,
        )
        .await;
        let asked = next_asked(&mut rt).await;
        rt.r.ctrl.reply(
            asked.req_id,
            serde_json::from_value(serde_json::json!({
                "ok": false,
                "error": {"code": "unknown_workspace", "message": "That workspace is not open."}
            }))
            .expect("reply"),
        );
        let res = next_result(&mut c).await.expect("result");
        assert_eq!(res["ok"], false);
        assert_eq!(res["error"]["code"], "unknown_workspace");
        assert_eq!(res["error"]["message"], "That workspace is not open.");
    }

    #[tokio::test]
    async fn no_answer_is_a_timeout_and_a_late_reply_sends_nothing_more() {
        let mut t = fast();
        t.reply_timeout = Duration::from_millis(200);
        let mut rt = routed(t);
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"new_workspace","req_id":5}"#).await;
        let asked = next_asked(&mut rt).await;
        let res = next_result(&mut c).await.expect("result");
        assert_eq!(res["req_id"], 5);
        assert_eq!(res["error"]["code"], "timeout");
        assert!(!rt.r.ctrl.reply(asked.req_id, web_ok()), "late: no waiter");
        assert!(
            matches!(read(&mut c).await, Read::Silent),
            "no second result for one request"
        );
    }

    #[tokio::test]
    async fn while_a_request_waits_pings_pushes_and_later_requests_are_not_lost() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"new_workspace","req_id":1}"#).await;
        let first = next_asked(&mut rt).await;
        // A second request queues behind the first; it is not asked yet (one at a time).
        send(&mut c, r#"{"type":"new_workspace","req_id":2}"#).await;
        send(&mut c, r#"{"type":"ping"}"#).await;
        assert_eq!(
            next_msg(&mut c).await.expect("pong")["type"],
            "pong",
            "a ping is answered while a request waits"
        );
        handle_status_payload(&rt.r.ctrl, &status_update("ws-1", "running", false));
        assert_eq!(
            next_msg(&mut c).await.expect("status")["type"],
            "status",
            "a push goes out while a request waits"
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(200), rt.asked.recv())
                .await
                .is_err(),
            "the queued request waits for the first to answer"
        );
        rt.r.ctrl.reply(first.req_id, web_ok());
        assert_eq!(next_result(&mut c).await.expect("r1")["req_id"], 1);
        let second = next_asked(&mut rt).await;
        rt.r.ctrl.reply(second.req_id, web_ok());
        assert_eq!(next_result(&mut c).await.expect("r2")["req_id"], 2);
    }

    #[tokio::test]
    async fn link_off_while_a_request_waits_ends_the_session() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"new_workspace","req_id":1}"#).await;
        let _asked = next_asked(&mut rt).await;
        rt.r.ctrl.set_enabled(false);
        assert!(closed(&mut c).await);
    }

    #[tokio::test]
    async fn activate_is_answered_in_rust_and_asks_nothing_of_the_webview() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        send(&mut c, r#"{"type":"activate","req_id":3}"#).await;
        assert_eq!(next_result(&mut c).await.expect("result")["ok"], true);
        assert_eq!(rt.activations.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(rt.asked.try_recv().is_err(), "nothing routed");
    }

    #[tokio::test]
    async fn a_window_that_did_not_come_forward_is_an_error_for_activate_and_focus() {
        let (tx, mut asked) = tokio::sync::mpsc::unbounded_channel();
        let r = rig_routed(
            fast(),
            Arc::new(FakeKeyStore::new()),
            tempfile::tempdir().expect("tempdir"),
            Arc::new(Vec::new),
            Arc::new(move |req: &crate::companion_link::bridge::BridgeRequest| {
                tx.send(req.clone()).is_ok()
            }),
            // Decision A's honesty: the window did not come forward (an app in front, or locked).
            Arc::new(|| {
                Box::pin(async { crate::companion_link::window::activation_result(false) })
                    as RouteFuture
            }),
        );
        let mut c = pair(&r, &phone()).await;
        send(&mut c, r#"{"type":"activate","req_id":1}"#).await;
        let res = next_result(&mut c).await.expect("result");
        assert_eq!(res["ok"], false);
        assert_eq!(res["error"]["code"], "surface_absent");
        assert_eq!(
            res["error"]["message"],
            crate::companion_link::window::NOT_IN_FRONT_WORDS
        );
        send(
            &mut c,
            r#"{"type":"focus_workspace","req_id":2,"workspace_id":"ws-1"}"#,
        )
        .await;
        let a = tokio::time::timeout(Duration::from_secs(2), asked.recv())
            .await
            .expect("asked")
            .expect("asked");
        r.ctrl.reply(a.req_id, web_ok());
        let res = next_result(&mut c).await.expect("result");
        assert_eq!(res["req_id"], 2);
        assert_eq!(res["ok"], false, "promoted, but the window stayed behind");
    }

    #[tokio::test]
    async fn focus_workspace_activates_only_after_the_webview_promoted_it() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        let activations = rt.activations.clone();
        let count = move || activations.load(std::sync::atomic::Ordering::SeqCst);
        send(
            &mut c,
            r#"{"type":"focus_workspace","req_id":1,"workspace_id":"ws-1"}"#,
        )
        .await;
        let a = next_asked(&mut rt).await;
        assert_eq!(count(), 0, "not before the webview answers");
        rt.r.ctrl.reply(a.req_id, web_ok());
        assert_eq!(next_result(&mut c).await.expect("r")["ok"], true);
        assert_eq!(count(), 1);
        // A refused focus (unknown workspace) does not bring the window forward.
        send(
            &mut c,
            r#"{"type":"focus_workspace","req_id":2,"workspace_id":"ws-9"}"#,
        )
        .await;
        let a = next_asked(&mut rt).await;
        rt.r.ctrl.reply(
            a.req_id,
            serde_json::from_value(serde_json::json!({
                "ok": false, "error": {"code": "unknown_workspace", "message": "x"}
            }))
            .expect("reply"),
        );
        assert_eq!(next_result(&mut c).await.expect("r")["ok"], false);
        assert_eq!(count(), 1);
    }

    #[tokio::test]
    async fn every_limit_is_refused_in_rust_and_nothing_reaches_the_webview() {
        let mut rt = routed(fast());
        let mut c = pair(&rt.r, &phone()).await;
        let over = "é".repeat(8 * 1024 + 1); // 16 KiB + 2 BYTES, only 8193 characters
        let cases: Vec<(String, &str)> = vec![
            (
                format!(
                    r#"{{"type":"deliver_text","req_id":1,"workspace_id":"ws-1","text":"{over}"}}"#
                ),
                "too_large",
            ),
            (
                format!(
                    r#"{{"type":"keys","req_id":2,"workspace_id":"ws-1","keys":{}}}"#,
                    serde_json::to_string(&vec!["up"; 65]).expect("json")
                ),
                "too_large",
            ),
            (
                r#"{"type":"keys","req_id":3,"workspace_id":"ws-1","keys":["123456789"]}"#.into(),
                "too_large",
            ),
            (
                r#"{"type":"keys","req_id":4,"workspace_id":"ws-1","keys":[""]}"#.into(),
                "bad_request",
            ),
            (
                r#"{"type":"run_command","req_id":5,"workspace_id":"ws-1","command":"rm"}"#.into(),
                "bad_request",
            ),
            (r#"{"type":"send_prompt","req_id":6}"#.into(), "bad_request"),
            (
                r#"{"type":"scroll","req_id":7,"workspace_id":"ws-1","panel":"up","lines":1}"#
                    .into(),
                "bad_request",
            ),
            (
                r#"{"type":"picker","req_id":8,"action":"sideways"}"#.into(),
                "bad_request",
            ),
            (r#"{"type":"teleport","req_id":9}"#.into(), "bad_request"),
        ];
        for (line, code) in &cases {
            send(&mut c, line).await;
            let res = next_result(&mut c).await.expect("result");
            assert_eq!(res["ok"], false, "{line}");
            assert_eq!(res["error"]["code"], *code, "{line}");
        }
        assert!(rt.asked.try_recv().is_err(), "nothing was routed");
        // At the limits exactly: routed.
        let exact = "é".repeat(8 * 1024); // 16 KiB of bytes
        send(
            &mut c,
            &format!(
                r#"{{"type":"deliver_text","req_id":10,"workspace_id":"ws-1","text":"{exact}"}}"#
            ),
        )
        .await;
        let a = next_asked(&mut rt).await;
        rt.r.ctrl.reply(a.req_id, web_ok());
        assert_eq!(next_result(&mut c).await.expect("r")["ok"], true);
        // scroll is clamped, not refused.
        send(
            &mut c,
            r#"{"type":"scroll","req_id":11,"workspace_id":"ws-1","panel":"left","lines":-9999}"#,
        )
        .await;
        let a = next_asked(&mut rt).await;
        assert_eq!(
            serde_json::to_value(&a.request).expect("json")["lines"],
            -500
        );
    }

    #[tokio::test]
    async fn a_full_outbound_queue_closes_the_session() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        let server = r.ctrl.server();
        // The session task cannot run while this loop holds the (current-thread) runtime, so
        // the queue fills: the push that finds it full closes the session.
        let mut accepted = 0;
        for _ in 0..(crate::companion_link::server::OUTBOUND_CAP + 10) {
            if server.push(OutMsg::Ping) {
                accepted += 1;
            }
        }
        assert_eq!(accepted, crate::companion_link::server::OUTBOUND_CAP);
        // Drain what was queued; the connection then closes.
        assert!(closed(&mut c).await);
    }

    #[tokio::test]
    async fn a_phone_that_stops_reading_is_dropped_at_the_write_deadline() {
        let mut t = fast();
        t.write_deadline = Duration::from_millis(150);
        let r = rig(t);
        let c = pair(&r, &phone()).await;
        let server = r.ctrl.server();
        let mut big = serde_json::Map::new();
        big.insert("type".into(), Value::from("status"));
        big.insert("pad".into(), Value::from("x".repeat(60 * 1024)));
        // Never read from `c`: the socket buffers fill and a write stalls past the deadline.
        let mut dropped = false;
        for _ in 0..600 {
            server.push(OutMsg::Raw(big.clone()));
            tokio::time::sleep(Duration::from_millis(5)).await;
            if !r.ctrl.state().connected {
                dropped = true;
                break;
            }
        }
        assert!(dropped, "a stalled write must end the session");
        drop(c);
    }

    #[tokio::test]
    async fn a_long_phone_label_is_kept_to_64_characters() {
        let r = rig(fast());
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &phone()).await;
        let label = "長".repeat(200);
        send(
            &mut c,
            &format!(
                r#"{{"type":"pair","req_id":1,"code":"{}","phone_label":"{label}"}}"#,
                ticket.code
            ),
        )
        .await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|x| x.pending_label)
                .is_some())
            .await
        );
        r.ctrl.pairing_confirm();
        assert_eq!(next_msg(&mut c).await.expect("result")["ok"], true);
        assert_eq!(r.ctrl.state().paired_label.expect("label"), "長".repeat(64));
    }

    #[tokio::test]
    async fn requests_are_answered_in_order() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        for id in 1..=5 {
            send(&mut c, &format!(r#"{{"type":"keys","req_id":{id}}}"#)).await;
        }
        for id in 1..=5 {
            assert_eq!(next_msg(&mut c).await.expect("result")["req_id"], id);
        }
    }

    #[tokio::test]
    async fn a_silent_connection_is_pinged_then_dropped() {
        let mut t = fast();
        t.ping_every = Duration::from_millis(100);
        t.silence_drop = Duration::from_millis(400);
        let r = rig(t);
        let mut c = pair(&r, &phone()).await;
        let mut pings = 0;
        let started = std::time::Instant::now();
        let end = loop {
            match read(&mut c).await {
                Read::Msg(v) if v["type"] == "ping" => pings += 1,
                Read::Msg(_) => continue,
                other => break other,
            }
        };
        assert!(
            matches!(end, Read::Closed),
            "Claudesk closed it (not just went quiet)"
        );
        assert!(pings >= 2, "Claudesk pings: {pings}");
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "dropped by the silence deadline"
        );
        assert!(wait_for(|| !r.ctrl.state().connected).await);
    }

    #[tokio::test]
    async fn unpair_over_the_link_answers_then_closes_rotates_the_key_and_stops_listening() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        send(&mut c, r#"{"type":"unpair","req_id":"u"}"#).await;
        let res = next_msg(&mut c).await.expect("result");
        assert_eq!(res["req_id"], "u");
        assert_eq!(res["ok"], true);
        assert!(closed(&mut c).await, "closed after the answer");
        assert!(
            wait_for(|| r.ctrl.listen_addr().is_none()).await,
            "unpaired + sheet closed"
        );
        let (link, _) = read_link_file(&link_file_path(r.dir.path()), LinkIdentity::Dev);
        assert!(link.phone.is_none(), "the pin is gone from link.json");
        assert_eq!(
            *r.store.deletes.lock().expect("lock"),
            vec![0],
            "the key was retired"
        );
        assert!(r.store.items.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn the_unpaired_phone_can_no_longer_connect() {
        let r = rig(fast());
        let p = phone();
        let _c = pair(&r, &p).await;
        r.ctrl.unpair();
        // Re-open the sheet so a listener exists again; the old phone is not pinned any more
        // and the new code was never sent, so a plain authenticated connect gets nothing.
        let _t = r.ctrl.pairing_open().expect("ticket");
        r.ctrl.server().policy.set_pairing_open(false);
        let mut c = connect(&r, &p).await;
        assert!(closed(&mut c).await);
    }

    #[tokio::test]
    async fn link_off_closes_the_connection_and_the_listener() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        r.ctrl.set_enabled(false);
        assert!(closed(&mut c).await);
        assert_eq!(r.ctrl.listen_addr(), None);
        assert!(
            r.ctrl.state().paired_label.is_some(),
            "off keeps the pairing"
        );
    }

    // ---- the read side (Phase 3) ---------------------------------------------------------

    fn status_update(id: &str, state: &str, verify_human: bool) -> String {
        let mut v = serde_json::json!({ "workspace_id": id, "state": state });
        if verify_human {
            v["attention"] = Value::from("verify_human");
        }
        v.to_string()
    }

    #[tokio::test]
    async fn connect_replays_published_workspaces_and_focus_then_every_registry_row() {
        let source: StatusSource = Arc::new(|| {
            vec![
                serde_json::from_str(&status_update("ws-1", "running", false)).expect("u"),
                serde_json::from_str(&status_update("ws-2", "idle", true)).expect("u"),
            ]
        });
        let r = rig_full(
            fast(),
            Arc::new(FakeKeyStore::new()),
            tempfile::tempdir().expect("tempdir"),
            source,
        );
        r.ctrl
            .publish(
                "workspaces",
                serde_json::json!({"items": [{"workspace_id": "ws-1"}, {"workspace_id": "ws-2"}]}),
            )
            .expect("publish");
        r.ctrl
            .publish(
                "focus",
                serde_json::json!({"panel": "terminal", "claudesk_active": true}),
            )
            .expect("publish");
        let mut c = pair(&r, &phone()).await;
        let w = next_msg(&mut c).await.expect("workspaces");
        assert_eq!(w["type"], "workspaces");
        assert_eq!(w["items"][1]["workspace_id"], "ws-2");
        assert_eq!(next_msg(&mut c).await.expect("focus")["type"], "focus");
        let s1 = next_msg(&mut c).await.expect("status");
        let s2 = next_msg(&mut c).await.expect("status");
        assert_eq!(
            (s1["workspace_id"].clone(), s1["display_state"].clone()),
            (Value::from("ws-1"), Value::from("running"))
        );
        assert_eq!(
            (s2["workspace_id"].clone(), s2["display_state"].clone()),
            (Value::from("ws-2"), Value::from("awaiting_input")),
            "the registry's held verify-human pause replays as awaiting_input"
        );
    }

    #[tokio::test]
    async fn a_broadcast_status_payload_reaches_the_phone_through_the_display_funnel() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        // The payload exactly as `workspace-status` carries it.
        handle_status_payload(&r.ctrl, &status_update("ws-7", "idle", true));
        handle_status_payload(&r.ctrl, "not json at all"); // ignored, not fatal
        handle_status_payload(&r.ctrl, &status_update("ws-7", "running", false));
        let a = next_msg(&mut c).await.expect("status");
        assert_eq!(a["type"], "status");
        assert_eq!(a["workspace_id"], "ws-7");
        assert_eq!(a["display_state"], "awaiting_input");
        assert_eq!(
            next_msg(&mut c).await.expect("status")["display_state"],
            "running"
        );
    }

    #[tokio::test]
    async fn publish_forwards_to_the_connected_phone_and_refuses_an_unknown_kind() {
        let r = rig(fast());
        let mut c = pair(&r, &phone()).await;
        r.ctrl
            .publish("focus", serde_json::json!({"panel": "prompt"}))
            .expect("publish");
        let f = next_msg(&mut c).await.expect("focus");
        assert_eq!(
            (f["type"].clone(), f["panel"].clone()),
            (Value::from("focus"), Value::from("prompt"))
        );
        assert!(r.ctrl.publish("status", serde_json::json!({})).is_err());
    }

    /// Arch §H: counts and message types only. Drives a failed attempt, a pairing, a publish, a
    /// status burst and an unpair through the real server with the log captured, then searches
    /// every line for each secret the flow handled.
    #[tokio::test]
    async fn no_address_fingerprint_code_label_or_name_reaches_the_log() {
        let cap = crate::companion_link::log::capture();
        // Positive control: the capture sees a line logged through the funnel.
        crate::companion_link::log::event("planted-control-line");
        assert!(cap
            .take()
            .iter()
            .any(|l| l.contains("planted-control-line")));

        // A ROUTED rig (a webview that answers), so a dictated text passes the bridge's own log
        // sites too: the routing line, the answer, and a timeout (WP4 verify-self caveat: a
        // webview-less rig answered `internal` before the bridge ever saw the text).
        let mut t = fast();
        t.reply_timeout = Duration::from_millis(200);
        let (tx, mut asked) = tokio::sync::mpsc::unbounded_channel();
        let r = rig_routed(
            t,
            Arc::new(FakeKeyStore::new()),
            tempfile::tempdir().expect("tempdir"),
            Arc::new(Vec::new),
            Arc::new(move |req: &crate::companion_link::bridge::BridgeRequest| {
                tx.send(req.clone()).is_ok()
            }),
            Arc::new(|| Box::pin(async { Ok(()) }) as RouteFuture),
        );
        let p = phone();
        // A failed attempt first (its code is a secret too).
        let first = r.ctrl.pairing_open().expect("ticket");
        let mut bad = connect(&r, &p).await;
        let wrong = "ZZZZZZZZZZZZZZZZZZZZZZZZZZ";
        send(&mut bad, &pair_line(wrong)).await;
        assert_eq!(next_msg(&mut bad).await.expect("result")["ok"], false);
        assert!(closed(&mut bad).await);
        // Then a real pairing on a fresh code.
        let ticket = r.ctrl.pairing_open().expect("ticket");
        let mut c = connect(&r, &p).await;
        send(&mut c, &pair_line(&ticket.code)).await;
        assert!(
            wait_for(|| r
                .ctrl
                .state()
                .pairing
                .and_then(|x| x.pending_label)
                .is_some())
            .await
        );
        r.ctrl.pairing_confirm();
        assert_eq!(next_msg(&mut c).await.expect("result")["ok"], true);
        r.ctrl
            .publish(
                "workspaces",
                serde_json::json!({"items": [{"workspace_id": "ws-1", "name": "secret-project-name"}]}),
            )
            .expect("publish");
        for _ in 0..10 {
            let mut u: serde_json::Value =
                serde_json::from_str(&status_update("ws-1", "running", false)).expect("u");
            u["last_output_snippet"] = Value::from("secret-snippet-text");
            handle_status_payload(&r.ctrl, &u.to_string());
        }
        // A dictated text travels the whole request path: routed to the webview and answered,
        // then a second one that the webview never answers (the timeout's log line).
        send(
            &mut c,
            r#"{"type":"deliver_text","req_id":"d1","workspace_id":"ws-1","text":"secret-dictated-text"}"#,
        )
        .await;
        let a = tokio::time::timeout(Duration::from_secs(2), asked.recv())
            .await
            .expect("routed in time")
            .expect("routed");
        assert!(
            serde_json::to_string(&a.request)
                .expect("json")
                .contains("secret-dictated-text"),
            "positive control: the text really crossed the bridge"
        );
        r.ctrl.reply(a.req_id, web_ok());
        let res = next_result(&mut c).await.expect("the deliver_text answer");
        assert_eq!(
            (res["req_id"].clone(), res["ok"].clone()),
            ("d1".into(), true.into())
        );
        send(
            &mut c,
            r#"{"type":"deliver_text","req_id":"d2","workspace_id":"ws-1","text":"secret-dictated-text"}"#,
        )
        .await;
        let res = next_result(&mut c).await.expect("the timed-out answer");
        assert_eq!(res["error"]["code"], "timeout");
        send(&mut c, r#"{"type":"unpair","req_id":1}"#).await;
        // hello, the published workspaces and the status burst are queued ahead of the answer.
        loop {
            let v = next_msg(&mut c).await.expect("the unpair answer");
            if v["type"] == "result" {
                assert_eq!(v["ok"], true);
                break;
            }
        }
        assert!(closed(&mut c).await);

        let addr = r.ctrl.listen_addr();
        let lines = cap.take();
        assert!(
            lines.iter().any(|l| l.contains("paired")),
            "the flow's own lines were captured: {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("request: deliver_text"))
                && lines
                    .iter()
                    .any(|l| l.contains("request timed out: deliver_text")),
            "the bridge's own log sites ran: {lines:?}"
        );
        let server_fp = first.fingerprint;
        let mut secrets = vec![
            first.code.clone(),
            ticket.code.clone(),
            wrong.to_string(),
            fingerprint_hex(&p.fingerprint),
            fingerprint_hex(&server_fp),
            "placeholder-phone".to_string(),
            "secret-project-name".to_string(),
            "secret-snippet-text".to_string(),
            "secret-dictated-text".to_string(),
            "127.0.0.1".to_string(),
        ];
        if let Some(a) = addr {
            secrets.push(a.to_string());
        }
        for line in &lines {
            for secret in &secrets {
                assert!(
                    !line.contains(secret.as_str()),
                    "a secret reached the log: {line}"
                );
            }
        }
    }

    // ---- WP5: trusted Wi-Fi ---------------------------------------------------------------

    const WIFI_MAC: &str = "02:00:5e:00:53:01"; // locally administered: a placeholder

    /// A "local network" the tests can bind: loopback v4 stands in for the Wi-Fi address while
    /// the tailnet listener sits on loopback v6, so the two listeners are distinct sockets.
    fn wifi_net(mac: &str, subnet: &str) -> LocalNetwork {
        LocalNetwork {
            iface: "lo0".into(),
            addr: Ipv4Addr::LOCALHOST,
            subnet: subnet.into(),
            id: net::network_id(mac),
        }
    }

    /// A paired rig with the tailnet on `::1`, the Mac on an UNTRUSTED network, and no
    /// connection left open.
    async fn wifi_rig() -> (Rig, LinkCert, String) {
        let r = rig(fast());
        *lock(&r.ts) = Some(IpAddr::V6(std::net::Ipv6Addr::LOCALHOST));
        let p = phone();
        drop(pair(&r, &p).await);
        assert!(wait_for(|| !r.ctrl.state().connected).await);
        let n = wifi_net(WIFI_MAC, "127.0.0.0/8");
        *lock(&r.net) = Some(n.clone());
        r.ctrl.tick();
        (r, p, n.id)
    }

    fn stored_networks(r: &Rig) -> Vec<TrustedNetwork> {
        read_link_file(&link_file_path(r.dir.path()), LinkIdentity::Dev)
            .0
            .trusted_networks
    }

    /// True while the session still answers a ping.
    async fn alive(c: &mut BufReader<Client>) -> bool {
        send(c, r#"{"type":"ping"}"#).await;
        loop {
            match read(c).await {
                Read::Msg(v) if v["type"] == "pong" => return true,
                Read::Msg(_) => continue,
                Read::Closed | Read::Silent => return false,
            }
        }
    }

    #[tokio::test]
    async fn an_untrusted_network_binds_no_wifi_listener_and_stores_nothing() {
        let (r, _p, id) = wifi_rig().await;
        let st = r.ctrl.state();
        let n = st.network.expect("the current network is shown");
        assert_eq!(
            (n.id.as_str(), n.trusted, n.label.as_str()),
            (id.as_str(), false, "")
        );
        assert_eq!(n.subnet, "127.0.0.0/8");
        assert!(r.ctrl.listen_addr().is_some(), "tailnet up");
        assert_eq!(r.ctrl.wifi_addr(), None);
        assert!(!st.wifi_listening);
        assert!(
            stored_networks(&r).is_empty(),
            "visiting a network writes nothing"
        );
    }

    #[tokio::test]
    async fn trusting_binds_the_wifi_address_and_hello_carries_lan_only_while_it_is_up() {
        let (r, p, id) = wifi_rig().await;
        // Before: a tailnet hello has no `lan` key at all.
        let mut c = connect(&r, &p).await;
        let hello = next_msg(&mut c).await.expect("hello");
        assert!(hello.get("lan").is_none(), "{hello}");
        drop(c);

        assert!(r.ctrl.network_trust(&id, true));
        let wifi = r.ctrl.wifi_addr().expect("the Wi-Fi listener is up");
        assert_eq!(wifi.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(r.ctrl.state().wifi_listening);
        let rows = stored_networks(&r);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].trusted && rows[0].gateway_mac_sha256 == id);
        assert!(!rows[0].subnet.is_empty());

        // A tailnet hello now names the Wi-Fi listener; a Wi-Fi connection works too.
        let mut c = connect(&r, &p).await;
        let hello = next_msg(&mut c).await.expect("hello");
        assert_eq!(hello["lan"], wifi.to_string());
        drop(c);
        let mut w = connect_at(&r, &p, wifi).await;
        assert_eq!(next_msg(&mut w).await.expect("hello")["type"], "hello");
        drop(w);

        // Untrusted again: no listener, and `lan` is gone from the next hello.
        assert!(r.ctrl.network_trust(&id, false));
        assert_eq!(r.ctrl.wifi_addr(), None);
        let mut c = connect(&r, &p).await;
        let hello = next_msg(&mut c).await.expect("hello");
        assert!(hello.get("lan").is_none(), "{hello}");
    }

    #[tokio::test]
    async fn untrust_closes_a_wifi_session_at_once_but_never_a_tailnet_one() {
        let (r, p, id) = wifi_rig().await;
        assert!(r.ctrl.network_trust(&id, true));
        let wifi = r.ctrl.wifi_addr().expect("wifi");

        // A session that came in over Wi-Fi ends when the network is untrusted (no tick).
        let mut w = connect_at(&r, &p, wifi).await;
        next_msg(&mut w).await.expect("hello");
        assert!(r.ctrl.state().connected);
        r.ctrl.network_trust(&id, false);
        assert!(closed(&mut w).await, "the Wi-Fi session closed");

        // A tailnet session survives the Wi-Fi listener stopping.
        r.ctrl.network_trust(&id, true);
        let mut c = connect(&r, &p).await;
        next_msg(&mut c).await.expect("hello");
        r.ctrl.network_trust(&id, false);
        assert!(alive(&mut c).await, "the tailnet session is untouched");
        assert!(r.ctrl.state().connected);
    }

    #[tokio::test]
    async fn a_network_change_drops_the_wifi_listener_and_its_session_and_trust_follows_the_mac() {
        let (r, p, id) = wifi_rig().await;
        r.ctrl.network_trust(&id, true);
        let wifi = r.ctrl.wifi_addr().expect("wifi");
        let mut w = connect_at(&r, &p, wifi).await;
        next_msg(&mut w).await.expect("hello");

        // The Mac left the network: listener and session gone on the tick.
        r.ctrl.tick_observing(None);
        assert_eq!(r.ctrl.wifi_addr(), None);
        assert!(closed(&mut w).await);
        assert!(r.ctrl.state().network.is_none());

        // Another gateway: untrusted, nothing bound.
        r.ctrl
            .tick_observing(Some(wifi_net("02:00:5e:00:53:02", "127.0.0.0/8")));
        assert_eq!(r.ctrl.wifi_addr(), None);

        // The same gateway on a NEW subnet (a hotspot restarted) is still trusted, and its
        // stored subnet follows.
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/16")));
        assert!(
            r.ctrl.wifi_addr().is_some(),
            "trust is by the gateway MAC alone"
        );
        assert_eq!(stored_networks(&r)[0].subnet, "127.0.0.0/16");
    }

    #[tokio::test]
    async fn a_changed_network_drops_the_wifi_listener_before_rebinding() {
        let (r, p, id) = wifi_rig().await;
        r.ctrl.network_trust(&id, true);
        let wifi = r.ctrl.wifi_addr().expect("wifi");
        let mut w = connect_at(&r, &p, wifi).await;
        next_msg(&mut w).await.expect("hello");
        // Same gateway, a different reading (the subnet moved): the old listener and its
        // session go FIRST, even though the network is still trusted and rebinds at once.
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/24")));
        assert!(
            closed(&mut w).await,
            "the session on the old listener closed"
        );
        assert!(
            r.ctrl.wifi_addr().is_some(),
            "and the trusted network rebinds"
        );
    }

    #[tokio::test]
    async fn a_handshake_in_flight_on_the_wifi_listener_never_becomes_a_session_after_untrust() {
        let (r, p, id) = wifi_rig().await;
        r.ctrl.network_trust(&id, true);
        let wifi = r.ctrl.wifi_addr().expect("wifi");
        let server_cert = r.ctrl.server_cert().expect("key ready");
        let tcp = tokio::net::TcpStream::connect(wifi).await.expect("tcp");
        tokio::time::sleep(Duration::from_millis(100)).await; // the accept loop spawns its task
        r.ctrl.network_trust(&id, false);
        assert!(
            r.ctrl.listen_addr().is_some(),
            "the tailnet listener still serves"
        );
        let connector = tokio_rustls::TlsConnector::from(client_config(
            &server_cert,
            ClientAuth::Cert(&p),
            false,
        ));
        let name = rustls::pki_types::ServerName::try_from("claudesk.invalid").expect("name");
        // Positive control: the in-flight handshake completes, so the refusal is the epoch's.
        let tls = connector
            .connect(name, tcp)
            .await
            .expect("the accepted connection finishes its handshake");
        let mut c = BufReader::new(tls);
        assert!(closed(&mut c).await, "no hello: the session never began");
        assert!(!r.ctrl.state().connected);
    }

    #[tokio::test]
    async fn no_tailnet_and_a_trusted_network_listens_on_wifi_alone_with_a_note() {
        let (r, _p, id) = wifi_rig().await;
        *lock(&r.ts) = None;
        r.ctrl.tick();
        let st = r.ctrl.state();
        assert!(!st.listening);
        assert!(st.last_error.expect("an error").contains("Tailscale"));

        r.ctrl.network_trust(&id, true);
        let st = r.ctrl.state();
        assert!(st.wifi_listening && st.listening);
        assert_eq!(r.ctrl.listen_addr(), None);
        assert!(st.tailnet_missing, "a note");
        assert_eq!(st.last_error, None, "not a failure");

        // The QR carries `lan=` without `ts=`.
        let qr = super::super::commands::pairing_qr(&r.ctrl).expect("qr");
        let uri = qr.dev_uri.expect("dev identity");
        assert!(uri.contains("&lan=") && !uri.contains("ts="), "{uri}");
        assert_eq!(
            qr.addresses,
            vec![r.ctrl.wifi_addr().expect("wifi").to_string()]
        );
    }

    #[tokio::test]
    async fn the_pairing_qr_carries_both_addresses_tailnet_first() {
        let (r, _p, id) = wifi_rig().await;
        r.ctrl.network_trust(&id, true);
        let ts = r.ctrl.listen_addr().expect("ts").to_string();
        let lan = r.ctrl.wifi_addr().expect("lan").to_string();
        let qr = super::super::commands::pairing_qr(&r.ctrl).expect("qr");
        assert_eq!(qr.addresses, vec![ts.clone(), lan.clone()]);
        let uri = qr.dev_uri.expect("dev identity");
        assert!(uri.contains(&format!("ts={ts}&lan={lan}&fp=")), "{uri}");
    }

    #[tokio::test]
    async fn the_address_code_carries_no_code_and_opens_no_pairing() {
        let (r, p, _id) = wifi_rig().await;
        // The sheet closed after pairing, as the operator leaves it.
        r.ctrl.pairing_close();
        let mut c = connect(&r, &p).await;
        assert!(alive(&mut c).await);
        let file = link_file_path(r.dir.path());
        let before = std::fs::read(&file).expect("link.json");
        let cert = r.ctrl.server_cert().expect("cert").fingerprint;

        let qr = super::super::commands::address_qr(&r.ctrl).expect("qr");
        let ts = r.ctrl.listen_addr().expect("ts").to_string();
        assert_eq!(qr.addresses, vec![ts.clone()]);
        assert_eq!(
            qr.dev_uri.expect("dev identity"),
            format!(
                "claudesk-companion://pair?v=1&ts={ts}&fp={}",
                super::super::tls::fingerprint_hex(&cert)
            )
        );

        let st = r.ctrl.state();
        assert!(st.pairing.is_none(), "no pairing window");
        assert!(!st.sheet_open);
        let mut stranger = connect(&r, &phone()).await;
        assert!(
            closed(&mut stranger).await,
            "an unpinned phone is still refused"
        );
        assert!(
            alive(&mut c).await,
            "the paired phone's session is untouched"
        );
        assert_eq!(std::fs::read(&file).expect("link.json"), before);
        assert_eq!(r.ctrl.server_cert().expect("cert").fingerprint, cert);
    }

    #[tokio::test]
    async fn the_address_code_follows_the_listeners() {
        let (r, _p, id) = wifi_rig().await;
        let uri = || {
            super::super::commands::address_qr(&r.ctrl)
                .expect("qr")
                .dev_uri
                .expect("dev identity")
        };
        assert!(!uri().contains("lan="), "an untrusted network is not named");
        r.ctrl.network_trust(&id, true);
        let ts = r.ctrl.listen_addr().expect("ts");
        let lan = r.ctrl.wifi_addr().expect("lan");
        assert!(uri().contains(&format!("&ts={ts}&lan={lan}&fp=")));
        *lock(&r.ts) = None;
        r.ctrl.tick();
        assert!(uri().contains(&format!("?v=1&lan={lan}&fp=")));
    }

    #[tokio::test]
    async fn no_address_code_without_a_phone_or_a_listener() {
        let r = rig(fast());
        r.ctrl.pairing_open().expect("ticket");
        let err = |r: &Rig| super::super::commands::address_qr(&r.ctrl).expect_err("refused");
        assert_eq!(err(&r), "No phone is paired.");

        let (r, _p, _id) = wifi_rig().await;
        r.ctrl.set_enabled(false);
        assert_eq!(err(&r), "The phone link is not listening.");
        assert!(!r.ctrl.state().enabled, "asking never turns the link on");
    }

    #[tokio::test]
    async fn label_and_forget_store_only_what_the_operator_acted_on() {
        let (r, _p, id) = wifi_rig().await;
        let long = format!("  {}  ", "n".repeat(100));
        assert!(r.ctrl.network_label(&id, &long));
        let rows = stored_networks(&r);
        assert_eq!(rows.len(), 1, "labelling stores the current network");
        assert_eq!(rows[0].label.chars().count(), NETWORK_LABEL_MAX_CHARS);
        assert!(!rows[0].trusted, "labelled, not trusted");
        assert_eq!(r.ctrl.wifi_addr(), None);

        // Off this network, it is listed among the others.
        r.ctrl
            .tick_observing(Some(wifi_net("02:00:5e:00:53:02", "127.0.0.0/8")));
        let st = r.ctrl.state();
        assert_eq!(st.networks.len(), 1);
        assert_eq!(st.networks[0].id, id);
        assert!(
            stored_networks(&r).len() == 1,
            "the new current network is not stored"
        );

        assert!(!r.ctrl.network_trust("not-a-known-id", true));
        assert!(!r.ctrl.network_label("not-a-known-id", "x"));
        assert!(r.ctrl.network_forget(&id));
        assert!(stored_networks(&r).is_empty());
        assert!(r.ctrl.state().networks.is_empty());
        assert!(!r.ctrl.network_forget(&id), "nothing left to forget");
    }

    #[tokio::test]
    async fn the_current_network_is_forgettable_once_stored_and_forgetting_it_untrusts_it() {
        // WP5 verify-human (operator): the network you are on must be forgettable too, not only
        // the others; the sheet shows Forget on it exactly when `stored`.
        let (r, _p, id) = wifi_rig().await;
        let cur = |r: &Rig| r.ctrl.state().network.expect("current");
        assert!(!cur(&r).stored, "visiting stores nothing");
        assert!(r.ctrl.network_trust(&id, true));
        assert!(cur(&r).stored && cur(&r).trusted);
        assert!(r.ctrl.wifi_addr().is_some());
        assert!(r.ctrl.network_forget(&id));
        let now = cur(&r);
        assert!(!now.stored && !now.trusted, "forgotten: back to unknown");
        assert_eq!(r.ctrl.wifi_addr(), None, "and the listener is gone at once");
        assert!(stored_networks(&r).is_empty());
        // Named (not trusted) is stored too.
        assert!(r.ctrl.network_label(&id, "placeholder-home"));
        assert!(cur(&r).stored && !cur(&r).trusted);
    }

    #[tokio::test]
    async fn trust_until_i_leave_listens_stores_nothing_and_ends_when_the_mac_leaves() {
        // WP5 (operator, 2026-12-21): a Pixel hotspot gets a new MAC every start, so a stored
        // trust would never match again; "trust until I leave" leaves nothing to forget.
        let (r, _p, id) = wifi_rig().await;
        let cur = |r: &Rig| r.ctrl.state().network.expect("current");
        assert!(r.ctrl.network_trust_until_leave(&id));
        let n = cur(&r);
        assert!(n.trusted && n.temporary && !n.stored, "{n:?}");
        assert!(r.ctrl.wifi_addr().is_some(), "the Wi-Fi listener is up");
        assert!(
            stored_networks(&r).is_empty(),
            "nothing written to link.json"
        );
        // The same network re-read with a new subnet: still here, still trusted for now.
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/16")));
        assert!(cur(&r).temporary && r.ctrl.wifi_addr().is_some());
        // The Mac leaves: it ends, and coming back finds the network untrusted.
        r.ctrl.tick_observing(None);
        assert_eq!(r.ctrl.wifi_addr(), None);
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/8")));
        let back = cur(&r);
        assert!(!back.trusted && !back.temporary, "{back:?}");
        assert_eq!(r.ctrl.wifi_addr(), None);
        // A different network in between ends it too.
        assert!(r.ctrl.network_trust_until_leave(&id));
        r.ctrl
            .tick_observing(Some(wifi_net("02:00:5e:00:53:02", "127.0.0.0/8")));
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/8")));
        assert!(!cur(&r).trusted);
        assert!(stored_networks(&r).is_empty());
    }

    #[tokio::test]
    async fn a_temporary_trust_ends_on_link_off_or_untrust_and_keep_or_a_name_saves_it() {
        let (r, _p, id) = wifi_rig().await;
        let cur = |r: &Rig| r.ctrl.state().network.expect("current");
        // Link off ends it (the network is re-read on the next enable, untrusted).
        assert!(r.ctrl.network_trust_until_leave(&id));
        r.ctrl.set_enabled(false);
        r.ctrl.set_enabled(true);
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/8")));
        assert!(!cur(&r).trusted && !cur(&r).temporary);
        assert_eq!(r.ctrl.wifi_addr(), None);
        // Untick ends it early, and stores nothing.
        assert!(r.ctrl.network_trust_until_leave(&id));
        assert!(r.ctrl.network_trust(&id, false));
        assert!(!cur(&r).trusted && !cur(&r).stored);
        assert_eq!(r.ctrl.wifi_addr(), None);
        assert!(stored_networks(&r).is_empty(), "unticking stored nothing");
        // Keep saves it as a normal trusted network.
        assert!(r.ctrl.network_trust_until_leave(&id));
        assert!(r.ctrl.network_trust(&id, true));
        let kept = cur(&r);
        assert!(kept.trusted && kept.stored && !kept.temporary, "{kept:?}");
        assert!(stored_networks(&r)[0].trusted);
        // Already trusted for good: nothing to do "for now".
        assert!(!r.ctrl.network_trust_until_leave(&id));
        // A name saves a temporary trust, still trusted.
        assert!(r.ctrl.network_forget(&id));
        assert!(r.ctrl.network_trust_until_leave(&id));
        assert!(r.ctrl.network_label(&id, "placeholder-temp"));
        let named = cur(&r);
        assert!(
            named.trusted && named.stored && !named.temporary,
            "{named:?}"
        );
        assert_eq!(stored_networks(&r)[0].label, "placeholder-temp");
        // Only the network the Mac is on can be trusted for now.
        assert!(!r.ctrl.network_trust_until_leave("not-the-current-network"));
    }

    #[tokio::test]
    async fn turning_the_link_off_forgets_the_reading_and_binds_nothing() {
        let (r, _p, id) = wifi_rig().await;
        r.ctrl.network_trust(&id, true);
        r.ctrl.set_enabled(false);
        assert_eq!((r.ctrl.listen_addr(), r.ctrl.wifi_addr()), (None, None));
        assert!(r.ctrl.state().network.is_none());
        // While off, the tick does not read the network at all.
        *lock(&r.net) = Some(wifi_net(WIFI_MAC, "127.0.0.0/8"));
        r.ctrl.tick();
        assert!(r.ctrl.state().network.is_none());
        assert_eq!(r.ctrl.wifi_addr(), None);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn turning_the_link_on_reads_the_network_at_once_not_at_the_next_poll() {
        // Live-verified at WP5 verify-self: re-enabling logged "network changed" with no tick.
        // No `tick()` is called here: only the read `set_enabled(true)` schedules can fill it.
        let r = rig(fast());
        *lock(&r.net) = Some(wifi_net(WIFI_MAC, "127.0.0.0/8"));
        r.ctrl.set_enabled(true);
        assert!(
            wait_for(|| r.ctrl.state().network.is_some()).await,
            "the enable itself read the network"
        );
        // Opening the sheet from OFF is the same operator action.
        let r = rig(fast());
        *lock(&r.net) = Some(wifi_net(WIFI_MAC, "127.0.0.0/8"));
        r.ctrl.pairing_open().expect("ticket");
        assert!(wait_for(|| r.ctrl.state().network.is_some()).await);
    }

    #[tokio::test]
    async fn the_production_placeholders_fail_rather_than_report_a_no_op_as_done() {
        let o = ControllerOptions::production("0".into(), Arc::new(Vec::new));
        let err = (o.activate)().await.expect_err("nothing was activated");
        assert_eq!(
            err.code,
            crate::companion_link::protocol::ErrorCode::Internal
        );
    }

    #[tokio::test]
    async fn a_failed_network_read_is_not_a_network_change_until_it_keeps_failing() {
        use std::sync::atomic::Ordering::SeqCst;
        let (r, p, id) = wifi_rig().await;
        assert!(r.ctrl.network_trust_until_leave(&id));
        let wifi = r.ctrl.wifi_addr().expect("Wi-Fi listener");
        let mut c = connect_at(&r, &p, wifi).await;
        assert!(alive(&mut c).await);

        // Failures short of the limit, a good read, then as many again: nothing moves, because
        // only failures IN A ROW count.
        for _ in 0..2 {
            r.net_unreadable.store(true, SeqCst);
            for _ in 1..MAX_FAILED_READS {
                r.ctrl.tick();
            }
            r.net_unreadable.store(false, SeqCst);
            r.ctrl.tick();
        }
        assert_eq!(r.ctrl.wifi_addr(), Some(wifi), "same listener");
        assert!(alive(&mut c).await, "the phone's session survives");
        assert!(r.ctrl.state().network.expect("current").temporary);

        // It keeps failing: the link fails closed.
        r.net_unreadable.store(true, SeqCst);
        for _ in 0..MAX_FAILED_READS {
            r.ctrl.tick();
        }
        assert_eq!(r.ctrl.wifi_addr(), None);
        assert!(!alive(&mut c).await);
        // The network reads again, but a temporary trust that ended stays ended.
        r.net_unreadable.store(false, SeqCst);
        r.ctrl.tick();
        assert!(!r.ctrl.state().network.expect("current").trusted);
        assert_eq!(r.ctrl.wifi_addr(), None);
    }

    #[tokio::test]
    async fn overlapping_ticks_keep_the_newer_reading() {
        // The first read hangs until released and answers with the OLD network; a second tick
        // starts meanwhile and reads the NEW one. The new one must be what is kept.
        let (old, new) = (
            wifi_net("02:00:5e:00:53:01", "127.0.0.0/8"),
            wifi_net("02:00:5e:00:53:02", "127.0.0.0/8"),
        );
        let (started_tx, started) = std::sync::mpsc::channel();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let slow = Mutex::new(Some((started_tx, gate)));
        let (old2, new2) = (old.clone(), new.clone());
        let mut opts = ControllerOptions::production("0".into(), Arc::new(Vec::new));
        opts.addr_source = Arc::new(|| None);
        opts.port_override = Some(0);
        opts.network_source = Some(Arc::new(move || {
            let first = lock(&slow).take();
            match first {
                Some((started, gate)) => {
                    started.send(()).expect("test waits");
                    let _ = gate.recv_timeout(Duration::from_secs(5));
                    Ok(Some(old2.clone()))
                }
                None => Ok(Some(new2.clone())),
            }
        }));
        let dir = tempfile::tempdir().expect("tempdir");
        let ctrl = LinkController::new(
            "com.claudesk.app.dev",
            dir.path(),
            Arc::new(FakeKeyStore::new()),
            Handle::current(),
            opts,
            Arc::new(|| {}),
        );
        // On without `set_enabled`, which would schedule a read of its own.
        lock(&ctrl.inner.st).link.enabled = true;

        let c1 = ctrl.clone();
        let first = std::thread::spawn(move || c1.tick());
        started
            .recv_timeout(Duration::from_secs(5))
            .expect("the first read started");
        let c2 = ctrl.clone();
        let (done_tx, done) = std::sync::mpsc::channel();
        let second = std::thread::spawn(move || {
            c2.tick();
            let _ = done_tx.send(());
        });
        // Unserialized, the second tick finishes here, before the first is released.
        let _ = done.recv_timeout(Duration::from_millis(300));
        release.send(()).expect("the first read waits");
        first.join().expect("first tick");
        second.join().expect("second tick");
        assert_eq!(
            lock(&ctrl.inner.st).network.as_ref().map(|n| n.id.clone()),
            Some(new.id),
            "the older reading landed last"
        );
    }

    // ---- WP5 ride-alongs: the WP2 MINORs and the WP4 request-deadline MAJOR ----------------

    #[tokio::test]
    async fn a_listener_is_reused_across_ticks_when_asked_for_the_same_port() {
        let r = rig(fast());
        r.ctrl.pairing_open().expect("ticket");
        let first = r.ctrl.listen_addr().expect("listening");
        r.ctrl.tick();
        r.ctrl.tick();
        assert_eq!(r.ctrl.listen_addr(), Some(first), "same socket, no rebind");
    }

    #[tokio::test]
    async fn a_failed_key_write_is_retried_on_an_operator_action_never_on_the_tick() {
        let r = rig(fast());
        *lock(&r.store.refuse_write) = Some(-61);
        let err = r.ctrl.pairing_open().expect_err("no key, no code");
        assert!(err.contains("could not save a new link key"), "{err}");
        assert_eq!(r.store.writes.lock().expect("lock").len(), 1);
        for _ in 0..3 {
            r.ctrl.tick();
        }
        assert_eq!(
            r.store.writes.lock().expect("lock").len(),
            1,
            "the tick retries nothing"
        );
        assert!(r.ctrl.state().last_error.expect("shown").contains("-61"));
        // Try again (an operator action): one more write, which now succeeds.
        *lock(&r.store.refuse_write) = None;
        r.ctrl.key_retry();
        assert_eq!(r.store.writes.lock().expect("lock").len(), 2);
        assert!(r.ctrl.listen_addr().is_some());
        assert_eq!(r.ctrl.state().last_error, None);
        // Opening the sheet is an operator action too.
        let r = rig(fast());
        *lock(&r.store.refuse_write) = Some(-61);
        let _ = r.ctrl.pairing_open();
        *lock(&r.store.refuse_write) = None;
        r.ctrl.tick();
        assert_eq!(r.store.writes.lock().expect("lock").len(), 1);
        r.ctrl
            .pairing_open()
            .expect("ticket after reopening the sheet");
        assert_eq!(r.store.writes.lock().expect("lock").len(), 2);
    }

    #[tokio::test]
    async fn pairing_with_no_listener_opens_no_window_even_if_an_address_appears_later() {
        let r = rig(fast());
        *lock(&r.ts) = None;
        let err = r.ctrl.pairing_open().expect_err("nothing listens");
        assert!(err.contains("Tailscale"), "{err}");
        assert!(!r.ctrl.server().policy.pairing_open(), "no window");
        // The tailnet comes up on the tick: a listener, but still no window (no code was seen).
        *lock(&r.ts) = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
        r.ctrl.tick();
        assert!(r.ctrl.listen_addr().is_some());
        assert!(!r.ctrl.server().policy.pairing_open());
        assert!(r.ctrl.state().pairing.is_none());
    }

    #[tokio::test]
    async fn a_request_past_the_overall_deadline_answers_timeout_and_the_next_one_runs() {
        let mut t = fast();
        t.request_deadline = Duration::from_millis(300);
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c2 = calls.clone();
        // The first `activate` never finishes (a hung main thread); the second answers.
        let activate: Activate = Arc::new(move || {
            if c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                Box::pin(std::future::pending())
            } else {
                Box::pin(async { Ok(()) })
            }
        });
        let r = rig_routed(
            t,
            Arc::new(FakeKeyStore::new()),
            tempfile::tempdir().expect("tempdir"),
            Arc::new(Vec::new),
            Arc::new(|_| false),
            activate,
        );
        let p = phone();
        let mut c = pair(&r, &p).await;
        send(&mut c, r#"{"type":"activate","req_id":"a1"}"#).await;
        send(&mut c, r#"{"type":"activate","req_id":"a2"}"#).await;
        let first = next_result(&mut c).await.expect("a1");
        assert_eq!(first["req_id"], "a1");
        assert_eq!(first["ok"], false);
        assert_eq!(first["error"]["code"], "timeout", "{first}");
        let second = next_result(&mut c).await.expect("a2");
        assert_eq!(
            (second["req_id"].clone(), second["ok"].clone()),
            ("a2".into(), true.into())
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn no_lan_address_mac_hash_subnet_or_network_label_reaches_the_log() {
        let cap = crate::companion_link::log::capture();
        crate::companion_link::log::event("planted-control-line");
        assert!(cap
            .take()
            .iter()
            .any(|l| l.contains("planted-control-line")));

        let (r, p, id) = wifi_rig().await;
        r.ctrl.network_label(&id, "secret-network-label");
        r.ctrl.network_trust(&id, true);
        let wifi = r.ctrl.wifi_addr().expect("wifi");
        let mut c = connect(&r, &p).await;
        assert_eq!(
            next_msg(&mut c).await.expect("hello")["lan"],
            wifi.to_string()
        );
        drop(c);
        let mut w = connect_at(&r, &p, wifi).await;
        next_msg(&mut w).await.expect("hello");
        r.ctrl
            .tick_observing(Some(wifi_net(WIFI_MAC, "127.0.0.0/16")));
        r.ctrl.network_trust(&id, false);
        r.ctrl.network_forget(&id);

        let lines = cap.take();
        assert!(
            lines.iter().any(|l| l.contains("Wi-Fi listener started"))
                && lines.iter().any(|l| l.contains("network changed")),
            "the Wi-Fi flow's own lines were captured: {lines:?}"
        );
        let secrets = [
            WIFI_MAC.to_string(),
            WIFI_MAC.replace(":0", ":"),
            id.clone(),
            id[..16].to_string(),
            "127.0.0.0/8".to_string(),
            "127.0.0.0/16".to_string(),
            "secret-network-label".to_string(),
            wifi.to_string(),
            "127.0.0.1".to_string(),
            "::1".to_string(),
        ];
        for line in &lines {
            for s in &secrets {
                assert!(!line.contains(s.as_str()), "log line carries {s:?}: {line}");
            }
        }
    }
}
