//! The link server (arch §A, §D, §E): accept → TLS (the pinned verifier) → one task per
//! connection.
//!
//! - **One live connection.** A new authenticated connection replaces the old one (the phone
//!   reconnected); the old one is closed.
//! - **Requests in order, one at a time** on a connection: a line is read, handled and answered
//!   before the next is taken. The phone side relies on it (a `keys` sent after a
//!   `deliver_text` lands after the text).
//! - **Liveness:** Claudesk pings every 10 s and drops a connection silent for 25 s.
//! - **The pairing path** accepts exactly one message, `pair`, within 10 s, and consumes the code
//!   on any attempt ([`super::pairing`]).
//!
//! ⚠️ Log lines carry message TYPES and counts only: never an address, a fingerprint, a code, a
//! phone label or any request text (arch §H).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::TlsAcceptor;

use super::pairing::{Attempt, PairingWindow};
use super::protocol::{
    parse_line, read_line_capped, ErrorCode, InMsg, LineRead, OutMsg, MAX_LINE_BYTES,
    PROTOCOL_VERSION,
};
use super::tls::{classify_peer, Fingerprint, PeerClass, PinPolicy};

/// The link's timings (arch §D, §E). Injectable so tests use short ones.
#[derive(Debug, Clone, Copy)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct Timings {
    /// How long a shown pairing code lives.
    pub code_ttl: Duration,
    /// How long a pairing connection has to send its `pair`.
    pub first_message: Duration,
    /// Claudesk's ping interval.
    pub ping_every: Duration,
    /// Silence after which a connection is dropped.
    pub silence_drop: Duration,
    /// How long a TLS handshake may take.
    pub handshake: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Timings {
            code_ttl: Duration::from_secs(120),
            first_message: Duration::from_secs(10),
            ping_every: Duration::from_secs(10),
            silence_drop: Duration::from_secs(25),
            handshake: Duration::from_secs(10),
        }
    }
}

/// What the server asks of its owner (the [`super::controller`]).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub trait LinkHooks: Send + Sync {
    /// Anything the Phone sheet shows changed (a pairing attempt, a confirm pending, a
    /// connection up or down).
    fn state_changed(&self);
    /// The operator confirmed: pin `cert` and persist it with `label`. `Err` fails the pairing.
    fn paired(&self, cert: Fingerprint, label: &str) -> Result<(), String>;
    /// The phone sent `unpair {}`: same effect as Unpair in Claudesk.
    fn unpair_requested(&self);
    /// Messages to send right after `hello` (Phase 3: the snapshot).
    fn connect_snapshot(&self) -> Vec<OutMsg> {
        Vec::new()
    }
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
struct LiveConn {
    id: u64,
    tx: mpsc::UnboundedSender<OutMsg>,
    close: Option<oneshot::Sender<()>>,
}

/// State shared by the accept loop, every connection task and the controller. Lives as long as
/// the controller (a listener restart keeps the pairing window and the live connection slot).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct ServerShared {
    pub policy: Arc<PinPolicy>,
    pairing: Mutex<Option<PairingWindow>>,
    hooks: Arc<dyn LinkHooks>,
    live: Mutex<Option<LiveConn>>,
    next_id: AtomicU64,
    claudesk_version: String,
    identity: &'static str,
    pub timings: Timings,
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn log(event: &str) {
    eprintln!("[claudesk] companion-link: {event}");
}

impl ServerShared {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn new(
        policy: Arc<PinPolicy>,
        hooks: Arc<dyn LinkHooks>,
        claudesk_version: String,
        identity: &'static str,
        timings: Timings,
    ) -> Self {
        ServerShared {
            policy,
            pairing: Mutex::new(None),
            hooks,
            live: Mutex::new(None),
            next_id: AtomicU64::new(1),
            claudesk_version,
            identity,
            timings,
        }
    }

    // --- pairing window (driven by the controller) ---------------------------------------

    /// Show a new code (the sheet opened, or "New code"). Any earlier pending confirm is
    /// declined. Returns the code and its expiry.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn open_pairing(&self, code: String) -> std::time::Instant {
        let mut g = lock(&self.pairing);
        if let Some(old) = g.as_mut() {
            old.decide(false);
        }
        let w = PairingWindow::new(code, self.timings.code_ttl);
        let expires = w.expires_at();
        *g = Some(w);
        self.policy.set_pairing_open(true);
        expires
    }

    /// The sheet closed: no code, no unpinned certificates, any pending confirm declined.
    pub fn close_pairing(&self) {
        let mut g = lock(&self.pairing);
        if let Some(w) = g.as_mut() {
            w.decide(false);
        }
        *g = None;
        self.policy.set_pairing_open(false);
    }

    /// The operator's Confirm / Cancel. `false` when nothing was pending.
    pub fn decide_pairing(&self, confirm: bool) -> bool {
        lock(&self.pairing)
            .as_mut()
            .map(|w| w.decide(confirm))
            .unwrap_or(false)
    }

    /// Stop admitting unpinned certificates once the code is no longer live (the 5 s tick).
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn expire_pairing_if_due(&self) {
        let g = lock(&self.pairing);
        if let Some(w) = g.as_ref() {
            if !w.live() && self.policy.pairing_open() {
                self.policy.set_pairing_open(false);
            }
        }
    }

    /// What the sheet shows about the window: `(code, consumed, pending label, expires_at)`.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn pairing_view(&self) -> Option<PairingView> {
        lock(&self.pairing).as_ref().map(|w| PairingView {
            code: w.code().to_string(),
            consumed: w.consumed(),
            expired: w.expired(),
            pending_label: w.pending_label().map(str::to_string),
            expires_at: w.expires_at(),
        })
    }

    // --- the live connection -------------------------------------------------------------

    fn install_live(&self) -> (u64, mpsc::UnboundedReceiver<OutMsg>, oneshot::Receiver<()>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::unbounded_channel();
        let (close_tx, close_rx) = oneshot::channel();
        let old = lock(&self.live).replace(LiveConn {
            id,
            tx,
            close: Some(close_tx),
        });
        if let Some(mut old) = old {
            if let Some(c) = old.close.take() {
                let _ = c.send(());
            }
            log("connection replaced by a newer one");
        }
        (id, rx, close_rx)
    }

    fn remove_live(&self, id: u64) -> bool {
        let mut g = lock(&self.live);
        if g.as_ref().map(|l| l.id) == Some(id) {
            *g = None;
            true
        } else {
            false
        }
    }

    /// Close the live connection, if any (unpair, link off, listener stop).
    pub fn close_live(&self) {
        if let Some(mut l) = lock(&self.live).take() {
            if let Some(c) = l.close.take() {
                let _ = c.send(());
            }
        }
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn connected(&self) -> bool {
        lock(&self.live).is_some()
    }

    /// Send a message to the connected phone. `false` when none is connected.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn push(&self, msg: OutMsg) -> bool {
        lock(&self.live)
            .as_ref()
            .map(|l| l.tx.send(msg).is_ok())
            .unwrap_or(false)
    }
}

/// What the Phone sheet shows about an open pairing window.
#[derive(Debug, Clone)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct PairingView {
    pub code: String,
    pub consumed: bool,
    pub expired: bool,
    pub pending_label: Option<String>,
    pub expires_at: std::time::Instant,
}

/// Accept connections until the task is aborted (listener stop).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub async fn accept_loop(listener: TcpListener, acceptor: TlsAcceptor, shared: Arc<ServerShared>) {
    loop {
        let tcp = match listener.accept().await {
            Ok((tcp, _)) => tcp,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let acceptor = acceptor.clone();
        let shared = shared.clone();
        tokio::spawn(async move { handle_connection(tcp, acceptor, shared).await });
    }
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
async fn write_msg<W: AsyncWrite + Unpin>(w: &mut W, msg: &OutMsg) -> bool {
    w.write_all(msg.to_line().as_bytes()).await.is_ok() && w.flush().await.is_ok()
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
async fn handle_connection(tcp: TcpStream, acceptor: TlsAcceptor, shared: Arc<ServerShared>) {
    let tls = match tokio::time::timeout(shared.timings.handshake, acceptor.accept(tcp)).await {
        Ok(Ok(tls)) => tls,
        _ => {
            log("handshake refused");
            return;
        }
    };
    let class = {
        let (_, conn) = tls.get_ref();
        conn.peer_certificates()
            .and_then(|c| c.first())
            .map(|peer| classify_peer(&shared.policy, peer.as_ref()))
    };
    let (rd, wr) = tokio::io::split(tls);
    let reader = BufReader::new(rd);
    match class {
        Some(PeerClass::Pinned) => authenticated(reader, wr, shared).await,
        Some(PeerClass::Pairing { cert_sha256 }) => {
            pairing_connection(reader, wr, shared, cert_sha256).await
        }
        _ => log("connection refused after handshake (pairing closed)"),
    }
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
type Reader = BufReader<tokio::io::ReadHalf<tokio_rustls::server::TlsStream<TcpStream>>>;
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
type Writer = tokio::io::WriteHalf<tokio_rustls::server::TlsStream<TcpStream>>;

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
const DECLINED_CODE: &str = "The pairing code was not accepted. Ask for a new code on the Mac.";
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
const DECLINED_BY_OPERATOR: &str = "The pairing was declined on the Mac.";

/// The one unpinned window (arch §D): exactly one `pair`, within the first-message deadline.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
async fn pairing_connection(
    mut reader: Reader,
    mut writer: Writer,
    shared: Arc<ServerShared>,
    cert: Fingerprint,
) {
    let first = tokio::time::timeout(
        shared.timings.first_message,
        read_line_capped(&mut reader, MAX_LINE_BYTES),
    )
    .await;
    let Ok(Ok(LineRead::Line(line))) = first else {
        log("pairing connection closed: no message in time");
        return;
    };
    let InMsg::Pair {
        req_id,
        code,
        phone_label,
    } = parse_line(&line)
    else {
        log("pairing connection closed: first message was not pair");
        return;
    };

    // ⚠️ The attempt consumes the code whatever it says; from here on no unpinned certificate
    // is admitted until the operator shows a new code.
    let (attempt, expires_at) = {
        let mut g = lock(&shared.pairing);
        let out = match g.as_mut() {
            Some(w) => (w.attempt(&code, &phone_label), Some(w.expires_at())),
            None => (Attempt::Refused, None),
        };
        shared.policy.set_pairing_open(false);
        out
    };
    shared.hooks.state_changed();

    let rx = match attempt {
        Attempt::Pending(rx) => rx,
        Attempt::Refused | Attempt::Expired => {
            log("pairing attempt refused");
            let _ = write_msg(
                &mut writer,
                &OutMsg::err(req_id, ErrorCode::PairingDeclined, DECLINED_CODE),
            )
            .await;
            let _ = writer.shutdown().await;
            return;
        }
    };

    let deadline = expires_at
        .map(tokio::time::Instant::from_std)
        .unwrap_or_else(tokio::time::Instant::now);
    let confirmed = matches!(tokio::time::timeout_at(deadline, rx).await, Ok(Ok(true)));
    if !confirmed {
        // Clear a still-pending confirm (the code ran out before the operator decided).
        shared.decide_pairing(false);
        shared.hooks.state_changed();
        log("pairing declined");
        let _ = write_msg(
            &mut writer,
            &OutMsg::err(req_id, ErrorCode::PairingDeclined, DECLINED_BY_OPERATOR),
        )
        .await;
        let _ = writer.shutdown().await;
        return;
    }

    if shared.hooks.paired(cert, &phone_label).is_err() {
        log("pairing failed: could not save the pin");
        let _ = write_msg(
            &mut writer,
            &OutMsg::err(
                req_id,
                ErrorCode::Internal,
                "Claudesk could not save the pairing. Try again.",
            ),
        )
        .await;
        let _ = writer.shutdown().await;
        return;
    }
    log("paired");
    if !write_msg(&mut writer, &OutMsg::ok(req_id)).await {
        return;
    }
    // Protocol delta 6: the same connection continues as authenticated.
    authenticated(reader, writer, shared).await;
}

/// Lines from the peer, read on their own task: `read_line_capped` is not cancel-safe, so it
/// never sits inside the session's `select!`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
enum Incoming {
    Line(Vec<u8>),
    End,
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn spawn_reader(mut reader: Reader) -> (mpsc::Receiver<Incoming>, tokio::task::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel(16);
    let task = tokio::spawn(async move {
        loop {
            match read_line_capped(&mut reader, MAX_LINE_BYTES).await {
                Ok(LineRead::Line(l)) => {
                    if tx.send(Incoming::Line(l)).await.is_err() {
                        return;
                    }
                }
                Ok(LineRead::TooLong) => {
                    log("connection closed: line over 64 KiB");
                    let _ = tx.send(Incoming::End).await;
                    return;
                }
                Ok(LineRead::Eof) | Err(_) => {
                    let _ = tx.send(Incoming::End).await;
                    return;
                }
            }
        }
    });
    (rx, task)
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
const NOT_YET: &str = "This request is not supported by this Claudesk yet.";
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
const BAD_REQUEST: &str = "Claudesk did not understand that request.";

/// An authenticated session: `hello`, the snapshot, then requests in order + pushes + liveness.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
async fn authenticated(reader: Reader, mut writer: Writer, shared: Arc<ServerShared>) {
    let (id, mut outbound, mut close) = shared.install_live();
    shared.hooks.state_changed();
    log("phone connected");

    let hello = OutMsg::Hello {
        protocol: PROTOCOL_VERSION,
        claudesk_version: shared.claudesk_version.clone(),
        identity: shared.identity.to_string(),
    };
    let mut ok = write_msg(&mut writer, &hello).await;
    for m in shared.hooks.connect_snapshot() {
        if !ok {
            break;
        }
        ok = write_msg(&mut writer, &m).await;
    }

    let (mut incoming, reader_task) = spawn_reader(reader);
    let t = shared.timings;
    let mut ping =
        tokio::time::interval_at(tokio::time::Instant::now() + t.ping_every, t.ping_every);
    let mut last_heard = tokio::time::Instant::now();

    while ok {
        tokio::select! {
            biased;
            _ = &mut close => break,
            line = incoming.recv() => {
                let Some(Incoming::Line(line)) = line else { break };
                last_heard = tokio::time::Instant::now();
                let reply = match parse_line(&line) {
                    InMsg::Ping => Some(OutMsg::Pong),
                    InMsg::Pong => None,
                    InMsg::Unpair { req_id } => {
                        // Answered BEFORE the close (protocol delta 5).
                        let _ = write_msg(&mut writer, &OutMsg::ok(req_id)).await;
                        log("phone asked to unpair");
                        shared.hooks.unpair_requested();
                        break;
                    }
                    InMsg::NotYet { req_id, .. } => {
                        Some(OutMsg::err(req_id, ErrorCode::BadRequest, NOT_YET))
                    }
                    InMsg::Pair { req_id, .. } | InMsg::Bad { req_id } => {
                        Some(OutMsg::err(req_id, ErrorCode::BadRequest, BAD_REQUEST))
                    }
                };
                if let Some(r) = reply {
                    ok = write_msg(&mut writer, &r).await;
                }
            }
            Some(m) = outbound.recv() => {
                ok = write_msg(&mut writer, &m).await;
            }
            _ = tokio::time::sleep_until(last_heard + t.silence_drop) => {
                log("connection dropped: silent too long");
                break;
            }
            _ = ping.tick() => {
                ok = write_msg(&mut writer, &OutMsg::Ping).await;
            }
        }
    }

    reader_task.abort();
    let _ = writer.shutdown().await;
    if shared.remove_live(id) {
        log("phone disconnected");
        shared.hooks.state_changed();
    }
}
