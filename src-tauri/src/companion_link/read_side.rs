//! The read side (arch §F): what the phone SEES.
//!
//! - **`status`** comes straight from the status broadcaster: a Rust-side subscriber to the same
//!   `workspace-status` event the filmstrip, PiP and tray consume (the tray's pattern), mapped
//!   through [`display_state`] so a verify-human pause reads `awaiting_input` exactly as the
//!   filmstrip's dot does (protocol delta 11). It never depends on the webview.
//! - **`workspaces`** and **`focus`** are frontend state, so the webview publishes them
//!   (`companion_publish`); Rust keeps the last copy for the next connect and forwards each one to
//!   the connected phone.
//! - **On connect**, after `hello`: the last `workspaces`, the last `focus`, then one `status` per
//!   workspace in the registry's snapshot, so the phone's tiles agree with the filmstrip from the
//!   first frame.

use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};

use super::protocol::OutMsg;
use crate::status_broadcaster::{display_state, WorkspaceStatusUpdate};

/// The registry's current per-workspace view (`WorkspaceRegistry::snapshot`).
pub type StatusSource = Arc<dyn Fn() -> Vec<WorkspaceStatusUpdate> + Send + Sync>;

/// The `status` message for one update (protocol delta 11).
///
/// ⚠️ Reads [`display_state`], never `update.state`: the raw state would show a held verify-human
/// pause as idle on the phone while the filmstrip shows it blue.
pub fn status_message(update: &WorkspaceStatusUpdate) -> OutMsg {
    let mut m = Map::new();
    m.insert("type".into(), Value::from("status"));
    m.insert(
        "workspace_id".into(),
        Value::from(update.workspace_id.clone()),
    );
    m.insert(
        "display_state".into(),
        serde_json::to_value(display_state(update)).unwrap_or(Value::from("unknown")),
    );
    if let Some(link) = &update.link {
        if let Ok(v) = serde_json::to_value(link) {
            m.insert("link".into(), v);
        }
    }
    OutMsg::Raw(m)
}

/// What the webview may publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishKind {
    Workspaces,
    Focus,
}

impl PublishKind {
    pub fn parse(kind: &str) -> Option<Self> {
        match kind {
            "workspaces" => Some(PublishKind::Workspaces),
            "focus" => Some(PublishKind::Focus),
            _ => None,
        }
    }

    fn wire(self) -> &'static str {
        match self {
            PublishKind::Workspaces => "workspaces",
            PublishKind::Focus => "focus",
        }
    }
}

pub struct ReadSide {
    workspaces: Mutex<Option<Map<String, Value>>>,
    focus: Mutex<Option<Map<String, Value>>>,
    status_source: StatusSource,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl ReadSide {
    pub fn new(status_source: StatusSource) -> Self {
        ReadSide {
            workspaces: Mutex::new(None),
            focus: Mutex::new(None),
            status_source,
        }
    }

    /// Store the webview's latest copy and return the message to forward. `body` must be a JSON
    /// object; its `type` is set here (the webview cannot publish a message of another type).
    pub fn publish(&self, kind: PublishKind, body: Value) -> Result<OutMsg, String> {
        let Value::Object(mut m) = body else {
            return Err(format!("{} must be a JSON object", kind.wire()));
        };
        m.insert("type".into(), Value::from(kind.wire()));
        let slot = match kind {
            PublishKind::Workspaces => &self.workspaces,
            PublishKind::Focus => &self.focus,
        };
        *lock(slot) = Some(m.clone());
        Ok(OutMsg::Raw(m))
    }

    /// The messages that follow `hello` on a new connection.
    pub fn connect_messages(&self) -> Vec<OutMsg> {
        let mut out = Vec::new();
        if let Some(w) = lock(&self.workspaces).clone() {
            out.push(OutMsg::Raw(w));
        }
        if let Some(f) = lock(&self.focus).clone() {
            out.push(OutMsg::Raw(f));
        }
        out.extend((self.status_source)().iter().map(status_message));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status_broadcaster::{Attention, WorkspaceState};

    pub(crate) fn update(id: &str, state: WorkspaceState) -> WorkspaceStatusUpdate {
        serde_json::from_value(serde_json::json!({
            "workspace_id": id,
            "state": serde_json::to_value(state).expect("state"),
        }))
        .expect("update")
    }

    fn body(m: &OutMsg) -> Value {
        serde_json::from_str(m.to_line().trim()).expect("json")
    }

    #[test]
    fn status_reads_the_display_funnel_so_a_held_verify_human_pause_is_awaiting_input() {
        let mut u = update("ws-1", WorkspaceState::Idle);
        u.attention = Some(Attention::VerifyHuman);
        let v = body(&status_message(&u));
        assert_eq!(v["type"], "status");
        assert_eq!(v["workspace_id"], "ws-1");
        assert_eq!(v["display_state"], "awaiting_input");
        assert!(
            v.get("link").is_none(),
            "link only while the overlay is live"
        );
    }

    #[test]
    fn status_uses_the_wire_strings() {
        for (s, wire) in [
            (WorkspaceState::Idle, "idle"),
            (WorkspaceState::Running, "running"),
            (WorkspaceState::AwaitingInput, "awaiting_input"),
            (WorkspaceState::BackgroundWork, "background_work"),
            (WorkspaceState::Unknown, "unknown"),
        ] {
            assert_eq!(
                body(&status_message(&update("ws-2", s)))["display_state"],
                wire
            );
        }
    }

    #[test]
    fn publish_sets_the_type_keeps_the_last_copy_and_refuses_a_non_object() {
        let rs = ReadSide::new(Arc::new(Vec::new));
        let first = rs
            .publish(
                PublishKind::Workspaces,
                serde_json::json!({"items": [{"workspace_id": "ws-1"}], "type": "focus"}),
            )
            .expect("publish");
        assert_eq!(
            body(&first)["type"],
            "workspaces",
            "the webview cannot pick the type"
        );
        rs.publish(
            PublishKind::Workspaces,
            serde_json::json!({"items": [{"workspace_id": "ws-9"}]}),
        )
        .expect("publish");
        let msgs = rs.connect_messages();
        assert_eq!(msgs.len(), 1);
        assert_eq!(
            body(&msgs[0])["items"][0]["workspace_id"],
            "ws-9",
            "last copy wins"
        );
        assert!(rs.publish(PublishKind::Focus, Value::from("x")).is_err());
        assert_eq!(PublishKind::parse("status"), None);
    }

    #[test]
    fn connect_replays_workspaces_then_focus_then_every_status_row() {
        let rs = ReadSide::new(Arc::new(|| {
            vec![
                update("ws-1", WorkspaceState::Running),
                update("ws-2", WorkspaceState::Idle),
            ]
        }));
        rs.publish(PublishKind::Focus, serde_json::json!({"panel": "terminal"}))
            .expect("publish");
        rs.publish(PublishKind::Workspaces, serde_json::json!({"items": []}))
            .expect("publish");
        let kinds: Vec<String> = rs
            .connect_messages()
            .iter()
            .map(|m| body(m)["type"].as_str().unwrap_or("").to_string())
            .collect();
        assert_eq!(kinds, ["workspaces", "focus", "status", "status"]);
    }
}
