//! The request bridge (arch §F): a phone command that touches frontend state is handed to the
//! main webview as `companion-request { req_id, request }` and answered by
//! `companion_reply { req_id, result }`, or by `timeout` after [`super::server::Timings`]'s
//! `reply_timeout` (5 s).
//!
//! - **`req_id` here is Claudesk's own** (a counter), never the phone's: the server keeps the
//!   phone's id and echoes it, so nothing the phone chose is ever a key in this map.
//! - **One answer per request.** A reply after the timeout (or for an id never issued) finds no
//!   waiter and is dropped; the waiter's entry is removed however its future ends (answered,
//!   timed out, or the session dropped mid-wait).
//! - [`Bridge::reply`] is called from a SYNC Tauri command: it only takes a lock and completes a
//!   oneshot, never waits (`sync_commands_do_not_block.rs`).
//!
//! ⚠️ Log lines carry the request TYPE only (the request carries text the operator dictated).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::oneshot;

use super::log::event as log;
use super::protocol::{ErrorBody, ErrorCode, Request};

/// Emits `companion-request` to the main webview. `false` when the emit failed.
pub type RequestEmit = Arc<dyn Fn(&BridgeRequest) -> bool + Send + Sync>;

/// The `companion-request` payload.
#[derive(Debug, Clone, Serialize)]
pub struct BridgeRequest {
    pub req_id: u64,
    pub request: Request,
    /// The token `companion_push` hands back with the outcome, for a request that owes one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push: Option<u64>,
}

/// The webview's answer, as `companion_reply` receives it.
#[derive(Debug, Clone, Deserialize)]
pub struct WebReply {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<WebError>,
    /// A message to send the phone right after an ok `result` (a list). It names its own `type`;
    /// the controller adds the phone's `req_id`.
    #[serde(default)]
    pub push: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebError {
    pub code: String,
    #[serde(default)]
    pub message: String,
}

pub const TIMEOUT_WORDS: &str = "Claudesk did not answer in time.";
const NO_WEBVIEW_WORDS: &str = "Claudesk's window could not take the request.";
const BAD_REPLY_WORDS: &str = "Claudesk answered with an error it could not describe.";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub struct Bridge {
    pending: Mutex<HashMap<u64, oneshot::Sender<WebReply>>>,
    next: AtomicU64,
    emit: RequestEmit,
    timeout: Duration,
}

/// Removes a waiter's entry when its future ends any way at all.
struct Waiting<'a> {
    bridge: &'a Bridge,
    id: u64,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        lock(&self.bridge.pending).remove(&self.id);
    }
}

impl Bridge {
    pub fn new(emit: RequestEmit, timeout: Duration) -> Self {
        Bridge {
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            emit,
            timeout,
        }
    }

    /// Hand `request` to the webview and wait for its answer (at most the reply timeout).
    /// `push`: the token of a push the request will owe once accepted. Answers the message to send
    /// right after the `result`, if the webview gave one.
    pub async fn ask(
        &self,
        request: Request,
        push: Option<u64>,
    ) -> Result<Option<Map<String, Value>>, ErrorBody> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        let _waiting = Waiting { bridge: self, id };
        let kind = request.kind();
        if !(self.emit)(&BridgeRequest {
            req_id: id,
            request,
            push,
        }) {
            log(&format!("request not delivered to the window: {kind}"));
            return Err(ErrorBody {
                code: ErrorCode::Internal,
                message: NO_WEBVIEW_WORDS.to_string(),
            });
        }
        match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(reply)) => into_result(reply),
            Ok(Err(_)) => Err(ErrorBody {
                code: ErrorCode::Internal,
                message: NO_WEBVIEW_WORDS.to_string(),
            }),
            Err(_) => {
                log(&format!("request timed out: {kind}"));
                Err(ErrorBody {
                    code: ErrorCode::Timeout,
                    message: TIMEOUT_WORDS.to_string(),
                })
            }
        }
    }

    /// `companion_reply`: complete the waiter for `req_id`. `false` when none waits (a late
    /// reply after the timeout, or an id never issued): the reply is dropped.
    pub fn reply(&self, req_id: u64, reply: WebReply) -> bool {
        match lock(&self.pending).remove(&req_id) {
            Some(tx) => tx.send(reply).is_ok(),
            None => {
                log("a reply arrived for no waiting request (late or unknown); dropped");
                false
            }
        }
    }

    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        lock(&self.pending).len()
    }
}

fn into_result(reply: WebReply) -> Result<Option<Map<String, Value>>, ErrorBody> {
    if reply.ok {
        return Ok(reply.push);
    }
    match reply.error {
        Some(WebError { code, message }) => match ErrorCode::from_wire(&code) {
            Some(code) => Err(ErrorBody { code, message }),
            None => Err(ErrorBody {
                code: ErrorCode::Internal,
                message: BAD_REPLY_WORDS.to_string(),
            }),
        },
        None => Err(ErrorBody {
            code: ErrorCode::Internal,
            message: BAD_REPLY_WORDS.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capturing() -> (RequestEmit, Arc<Mutex<Vec<BridgeRequest>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let emit: RequestEmit = Arc::new(move |r: &BridgeRequest| {
            lock(&s).push(r.clone());
            true
        });
        (emit, seen)
    }

    fn ok() -> WebReply {
        WebReply {
            ok: true,
            push: None,
            error: None,
        }
    }

    #[tokio::test]
    async fn an_answer_completes_the_waiter_and_clears_its_entry() {
        let (emit, seen) = capturing();
        let b = Arc::new(Bridge::new(emit, Duration::from_secs(5)));
        let b2 = b.clone();
        let wait = tokio::spawn(async move { b2.ask(Request::NewWorkspace, None).await });
        for _ in 0..100 {
            if !lock(&seen).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let id = lock(&seen)[0].req_id;
        assert!(b.reply(id, ok()));
        assert_eq!(wait.await.expect("join"), Ok(None));
        assert_eq!(b.waiting(), 0);
    }

    #[tokio::test]
    async fn no_answer_is_a_timeout_and_a_late_reply_is_dropped() {
        let (emit, seen) = capturing();
        let b = Bridge::new(emit, Duration::from_millis(50));
        let err = b.ask(Request::Activate, None).await.expect_err("timeout");
        assert_eq!(err.code, ErrorCode::Timeout);
        assert_eq!(b.waiting(), 0, "the timed-out entry is gone");
        let id = lock(&seen)[0].req_id;
        assert!(!b.reply(id, ok()), "a late reply finds no waiter");
    }

    #[tokio::test]
    async fn a_webview_error_keeps_its_code_and_an_unknown_code_is_internal() {
        for (code, want) in [
            ("surface_absent", ErrorCode::SurfaceAbsent),
            ("unknown_workspace", ErrorCode::UnknownWorkspace),
            ("made_up", ErrorCode::Internal),
        ] {
            let (emit, seen) = capturing();
            let b = Arc::new(Bridge::new(emit, Duration::from_secs(5)));
            let b2 = b.clone();
            let wait = tokio::spawn(async move { b2.ask(Request::NewWorkspace, None).await });
            for _ in 0..100 {
                if !lock(&seen).is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let id = lock(&seen)[0].req_id;
            b.reply(
                id,
                WebReply {
                    ok: false,
                    push: None,
                    error: Some(WebError {
                        code: code.into(),
                        message: "plain".into(),
                    }),
                },
            );
            assert_eq!(wait.await.expect("join").expect_err("err").code, want);
        }
    }

    #[tokio::test]
    async fn a_failed_emit_answers_internal_at_once() {
        let b = Bridge::new(Arc::new(|_: &BridgeRequest| false), Duration::from_secs(5));
        let err = b
            .ask(Request::NewWorkspace, None)
            .await
            .expect_err("internal");
        assert_eq!(err.code, ErrorCode::Internal);
        assert_eq!(b.waiting(), 0);
    }

    #[test]
    fn the_request_payload_is_the_normalised_shape_with_its_type() {
        let v = serde_json::to_value(BridgeRequest {
            req_id: 3,
            push: None,
            request: Request::Keys {
                workspace_id: "ws-1".into(),
                panel: None,
                keys: vec![
                    super::super::protocol::KeyEntry::Key("up".into()),
                    super::super::protocol::KeyEntry::Text("1".into()),
                ],
            },
        })
        .expect("json");
        assert_eq!(
            v,
            serde_json::json!({
                "req_id": 3,
                "request": {"type": "keys", "workspace_id": "ws-1",
                            "keys": [{"key": "up"}, {"text": "1"}]}
            })
        );
    }
}
