//! Protocol v1 as Claudesk implements it (arch §E): newline-delimited JSON over the TLS stream,
//! `snake_case`, unknown fields ignored both ways, a `type` field on every message.
//!
//! ⚠️ **A line over 64 KiB closes the connection** ([`read_line_capped`]): the reader never
//! buffers more than the cap plus one read chunk, so a peer cannot make Claudesk hold an
//! unbounded line in memory.

use serde::de::IntoDeserializer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

/// Protocol version carried in `hello`.
pub const PROTOCOL_VERSION: u32 = 1;

/// `hello.features` (arch §E delta 14): what this build adds to v1 beyond the per-workspace
/// `commands`, so the phone can tell. `key_panel` = `keys.panel` + `focus.right_tab`; `projects` =
/// listing, opening and creating projects.
pub const FEATURES: &[&str] = &["key_panel", "projects"];

/// The longest line accepted, in bytes, excluding the `\n`.
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// `result.error.code` (protocol delta 1): the phone branches on it.
///
/// `not_in_pairing_mode` from arch §E's list has no user yet (a `pair` on an authenticated
/// connection answers `bad_request`), so it is not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    PairingDeclined,
    Internal,
    UnknownWorkspace,
    SurfaceAbsent,
    TooLarge,
    Timeout,
    /// A question, a permission prompt or a menu is open in the session, so nothing was typed.
    WaitingForAnswer,
}

impl ErrorCode {
    /// The webview's reply names its code by wire string; anything else is `None` (the bridge
    /// answers `internal` then: a code the phone cannot branch on is a Claudesk bug).
    pub fn from_wire(s: &str) -> Option<Self> {
        let name: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
            s.into_deserializer();
        Self::deserialize(name).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    /// Plain words the phone may display. ⚠️ Never an address, fingerprint, code or label.
    pub message: String,
}

/// Messages Claudesk sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OutMsg {
    Hello {
        protocol: u32,
        claudesk_version: String,
        identity: String,
        /// The trusted-Wi-Fi listener's `host:port` (arch §E delta 12), present ONLY while it
        /// is up: absent from the line otherwise, never `null`.
        #[serde(skip_serializing_if = "Option::is_none")]
        lan: Option<String>,
        features: &'static [&'static str],
    },
    Result {
        req_id: Value,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<ErrorBody>,
    },
    Ping,
    Pong,
    /// A pre-shaped message (Phase 3's `status` / `workspaces` / `focus`): the object already
    /// carries its own `type`.
    #[serde(untagged)]
    Raw(Map<String, Value>),
}

impl OutMsg {
    pub fn ok(req_id: Value) -> Self {
        OutMsg::Result {
            req_id,
            ok: true,
            error: None,
        }
    }

    pub fn err(req_id: Value, code: ErrorCode, message: &str) -> Self {
        OutMsg::Result {
            req_id,
            ok: false,
            error: Some(ErrorBody {
                code,
                message: message.to_string(),
            }),
        }
    }

    /// One NDJSON line, `\n`-terminated.
    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string());
        s.push('\n');
        s
    }
}

/// The longest `deliver_text` (protocol delta 8), in UTF-8 BYTES.
pub const MAX_DELIVER_BYTES: usize = 16 * 1024;
/// The most entries in one `keys` call (delta 7).
pub const MAX_KEYS: usize = 64;
/// The longest text token in a `keys` call, in characters (delta 7).
pub const MAX_TOKEN_CHARS: usize = 8;
/// `scroll.lines` is clamped to ±this (delta 9).
pub const MAX_SCROLL_LINES: i64 = 500;
/// The longest phone label kept, in characters (WP2 review MINOR): longer ones are truncated,
/// never refused, so a long device name cannot strand the operator mid-pair.
pub const MAX_LABEL_CHARS: usize = 64;

/// The named keys of `keys` (delta 7). A string equal to one of these IS that key; any other
/// string of ≤ [`MAX_TOKEN_CHARS`] characters is text.
pub const NAMED_KEYS: &[&str] = &[
    "up",
    "down",
    "left",
    "right",
    "enter",
    "esc",
    "tab",
    "backspace",
];

/// One `keys` entry, normalised for the webview: `{"key":"up"}` or `{"text":"1"}`, so the
/// webview never has to guess which a string was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyEntry {
    Key(String),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunCommandName {
    Clear,
    SessionRestore,
    /// Front the workspace's Docs tab (what ⌘⇧K does there). Never activates the window.
    ShowDocs,
    /// Front the workspace's Prompt tab and point its keys there, with no text. Never activates
    /// the window.
    ShowPrompt,
    /// Type `/product-vision` (phone only: the Mac has no button for it).
    ProductVision,
    /// The header row's `/session-start` button.
    SessionStart,
    /// Turn on Claude Code Remote Control; the ID follows in a push ([`super::remote_session`]).
    RemoteSession,
}

/// A half of the workspace: left = the CC terminal, right = the right panel (for `keys`, the Prompt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PickerAction {
    Up,
    Down,
    Enter,
    Cancel,
}

/// A validated phone → Claudesk command (arch §F). Every limit that needs no frontend state is
/// enforced here, before anything reaches the webview; the webview gets this normalised shape
/// (serialised with its `type`), never the phone's raw line.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    FocusWorkspace {
        workspace_id: String,
    },
    DeliverText {
        workspace_id: String,
        text: String,
    },
    SendPrompt {
        workspace_id: String,
    },
    RunCommand {
        workspace_id: String,
        command: RunCommandName,
    },
    Scroll {
        workspace_id: String,
        panel: Panel,
        lines: i64,
    },
    Keys {
        workspace_id: String,
        /// Which half they go to; absent = the workspace's focus record decides.
        #[serde(skip_serializing_if = "Option::is_none")]
        panel: Option<Panel>,
        keys: Vec<KeyEntry>,
    },
    /// The places a new project may go (and the listed projects). Answered with one `projects`.
    ListProjects,
    /// Open a listed project, as its picker row does. One `project_open` follows.
    OpenProject {
        project_id: String,
    },
    /// The folders in one of those places that are not listed projects. One `folders` follows.
    ListFolders {
        root_id: String,
    },
    /// Add one of those folders and open it. One `project_open` follows.
    OpenFolder {
        folder_id: String,
    },
    /// The operator's answer to a startup question a `project_open` said is up. Yes: one more
    /// `project_open` follows. No: the workspace is closed.
    AnswerTrust {
        workspace_id: String,
        trust: bool,
    },
    AnswerBypass {
        workspace_id: String,
        accept: bool,
    },
    /// Make a folder in one of those places, add it and open it. One `project_open` follows.
    CreateFolder {
        root_id: String,
        name: String,
    },
    Activate,
    NewWorkspace,
    Picker {
        action: PickerAction,
    },
}

impl Request {
    /// Whether an ok `result` promises a later `project_open` push.
    pub fn owes_project_open(&self) -> bool {
        matches!(
            self,
            Request::CreateFolder { .. }
                | Request::OpenProject { .. }
                | Request::OpenFolder { .. }
                | Request::AnswerTrust { trust: true, .. }
                | Request::AnswerBypass { accept: true, .. }
        )
    }

    /// The wire name, for log lines (a TYPE, never a field value).
    pub fn kind(&self) -> &'static str {
        match self {
            Request::FocusWorkspace { .. } => "focus_workspace",
            Request::DeliverText { .. } => "deliver_text",
            Request::SendPrompt { .. } => "send_prompt",
            Request::RunCommand { .. } => "run_command",
            Request::Scroll { .. } => "scroll",
            Request::Keys { .. } => "keys",
            Request::ListProjects => "list_projects",
            Request::OpenProject { .. } => "open_project",
            Request::ListFolders { .. } => "list_folders",
            Request::OpenFolder { .. } => "open_folder",
            Request::AnswerTrust { .. } => "answer_trust",
            Request::AnswerBypass { .. } => "answer_bypass",
            Request::CreateFolder { .. } => "create_folder",
            Request::Activate => "activate",
            Request::NewWorkspace => "new_workspace",
            Request::Picker { .. } => "picker",
        }
    }
}

/// A parsed incoming line.
#[derive(Debug, Clone, PartialEq)]
pub enum InMsg {
    Pair {
        req_id: Value,
        code: String,
        phone_label: String,
    },
    Ping,
    Pong,
    Unpair {
        req_id: Value,
    },
    /// A valid command (arch §F).
    Request {
        req_id: Value,
        req: Request,
    },
    /// A known command that fails validation: answered with this code, nothing done.
    Refused {
        req_id: Value,
        code: ErrorCode,
        message: &'static str,
    },
    /// Valid JSON object with an unknown or missing `type`, or a known type with bad fields.
    Bad {
        req_id: Value,
    },
}

const TOO_LARGE_TEXT: &str = "That text is too long to deliver (16 KB at most).";
const TOO_MANY_KEYS: &str = "Too many keys in one call (64 at most).";
const TOKEN_TOO_LONG: &str = "One of the texts in that call is too long (8 characters at most).";
const BAD_FIELDS: &str = "Claudesk did not understand that request.";

fn refused(req_id: Value, code: ErrorCode, message: &'static str) -> InMsg {
    InMsg::Refused {
        req_id,
        code,
        message,
    }
}

/// Truncate to at most `max` characters (on a char boundary).
fn cap_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn parse_panel(v: &Value) -> Option<Panel> {
    match v.as_str() {
        Some("left") => Some(Panel::Left),
        Some("right") => Some(Panel::Right),
        _ => None,
    }
}

/// Parse one line. Unknown fields are ignored; anything that is not a JSON object is `Bad`.
pub fn parse_line(line: &[u8]) -> InMsg {
    let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(line) else {
        return InMsg::Bad {
            req_id: Value::Null,
        };
    };
    let req_id = obj.get("req_id").cloned().unwrap_or(Value::Null);
    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
    let str_field = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
    let bad = |req_id: Value| refused(req_id, ErrorCode::BadRequest, BAD_FIELDS);
    match kind {
        "pair" => {
            let code = obj.get("code").and_then(Value::as_str);
            let label = obj.get("phone_label").and_then(Value::as_str);
            match (code, label) {
                (Some(code), Some(label)) => InMsg::Pair {
                    req_id,
                    code: code.to_string(),
                    phone_label: cap_chars(label, MAX_LABEL_CHARS),
                },
                _ => InMsg::Bad { req_id },
            }
        }
        "ping" => InMsg::Ping,
        "pong" => InMsg::Pong,
        "unpair" => InMsg::Unpair { req_id },
        "activate" => InMsg::Request {
            req_id,
            req: Request::Activate,
        },
        "new_workspace" => InMsg::Request {
            req_id,
            req: Request::NewWorkspace,
        },
        "list_projects" => InMsg::Request {
            req_id,
            req: Request::ListProjects,
        },
        "open_project" => match str_field("project_id") {
            Some(project_id) => InMsg::Request {
                req_id,
                req: Request::OpenProject { project_id },
            },
            None => bad(req_id),
        },
        "list_folders" => match str_field("root_id") {
            Some(root_id) => InMsg::Request {
                req_id,
                req: Request::ListFolders { root_id },
            },
            None => bad(req_id),
        },
        "open_folder" => match str_field("folder_id") {
            Some(folder_id) => InMsg::Request {
                req_id,
                req: Request::OpenFolder { folder_id },
            },
            None => bad(req_id),
        },
        "answer_trust" | "answer_bypass" => {
            let yes = |k: &str| obj.get(k).and_then(Value::as_bool);
            let workspace = str_field("workspace_id");
            let req = match (kind, workspace) {
                ("answer_trust", Some(workspace_id)) => {
                    yes("trust").map(|trust| Request::AnswerTrust {
                        workspace_id,
                        trust,
                    })
                }
                (_, Some(workspace_id)) => yes("accept").map(|accept| Request::AnswerBypass {
                    workspace_id,
                    accept,
                }),
                (_, None) => None,
            };
            match req {
                Some(req) => InMsg::Request { req_id, req },
                None => bad(req_id),
            }
        }
        "create_folder" => {
            let (Some(root_id), Some(name)) = (str_field("root_id"), str_field("name")) else {
                return bad(req_id);
            };
            // The name's own rules, before anything reaches the webview.
            match super::projects::folder_name(&name) {
                Ok(name) => InMsg::Request {
                    req_id,
                    req: Request::CreateFolder {
                        root_id,
                        name: name.to_string(),
                    },
                },
                Err(why) => refused(req_id, ErrorCode::BadRequest, why),
            }
        }
        "picker" => {
            let action = match obj.get("action").and_then(Value::as_str) {
                Some("up") => PickerAction::Up,
                Some("down") => PickerAction::Down,
                Some("enter") => PickerAction::Enter,
                Some("cancel") => PickerAction::Cancel,
                _ => return bad(req_id),
            };
            InMsg::Request {
                req_id,
                req: Request::Picker { action },
            }
        }
        "focus_workspace" | "deliver_text" | "send_prompt" | "run_command" | "scroll" | "keys" => {
            let Some(workspace_id) = str_field("workspace_id") else {
                return bad(req_id);
            };
            let req = match kind {
                "focus_workspace" => Request::FocusWorkspace { workspace_id },
                "send_prompt" => Request::SendPrompt { workspace_id },
                "deliver_text" => {
                    let Some(text) = str_field("text") else {
                        return bad(req_id);
                    };
                    if text.len() > MAX_DELIVER_BYTES {
                        return refused(req_id, ErrorCode::TooLarge, TOO_LARGE_TEXT);
                    }
                    Request::DeliverText { workspace_id, text }
                }
                "run_command" => {
                    let command = match obj.get("command").and_then(Value::as_str) {
                        Some("clear") => RunCommandName::Clear,
                        Some("session_restore") => RunCommandName::SessionRestore,
                        Some("show_docs") => RunCommandName::ShowDocs,
                        Some("show_prompt") => RunCommandName::ShowPrompt,
                        Some("product_vision") => RunCommandName::ProductVision,
                        Some("session_start") => RunCommandName::SessionStart,
                        Some("remote_session") => RunCommandName::RemoteSession,
                        _ => return bad(req_id),
                    };
                    Request::RunCommand {
                        workspace_id,
                        command,
                    }
                }
                "scroll" => {
                    let Some(panel) = obj.get("panel").and_then(parse_panel) else {
                        return bad(req_id);
                    };
                    let Some(lines) = obj.get("lines").and_then(Value::as_i64) else {
                        return bad(req_id);
                    };
                    Request::Scroll {
                        workspace_id,
                        panel,
                        lines: lines.clamp(-MAX_SCROLL_LINES, MAX_SCROLL_LINES),
                    }
                }
                _ => {
                    // keys. An unreadable `panel` is refused, never treated as absent: the keys
                    // would land somewhere the phone did not name.
                    let panel = match obj.get("panel") {
                        None => None,
                        Some(p) => match parse_panel(p) {
                            Some(p) => Some(p),
                            None => return bad(req_id),
                        },
                    };
                    let Some(Value::Array(raw)) = obj.get("keys") else {
                        return bad(req_id);
                    };
                    if raw.len() > MAX_KEYS {
                        return refused(req_id, ErrorCode::TooLarge, TOO_MANY_KEYS);
                    }
                    let mut keys = Vec::with_capacity(raw.len());
                    for k in raw {
                        let Some(k) = k.as_str() else {
                            return bad(req_id);
                        };
                        if k.is_empty() {
                            return bad(req_id);
                        }
                        if NAMED_KEYS.contains(&k) {
                            keys.push(KeyEntry::Key(k.to_string()));
                        } else if k.chars().count() > MAX_TOKEN_CHARS {
                            return refused(req_id, ErrorCode::TooLarge, TOKEN_TOO_LONG);
                        } else {
                            keys.push(KeyEntry::Text(k.to_string()));
                        }
                    }
                    Request::Keys {
                        workspace_id,
                        panel,
                        keys,
                    }
                }
            };
            InMsg::Request { req_id, req }
        }
        _ => InMsg::Bad { req_id },
    }
}

/// What [`read_line_capped`] produced.
#[derive(Debug, PartialEq, Eq)]
pub enum LineRead {
    /// One line, without its `\n`.
    Line(Vec<u8>),
    /// The peer closed the stream (a partial last line is dropped).
    Eof,
    /// More than [`MAX_LINE_BYTES`] arrived without a `\n`: close the connection.
    TooLong,
}

/// Read one `\n`-terminated line, refusing anything longer than `cap` bytes.
pub async fn read_line_capped<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    cap: usize,
) -> std::io::Result<LineRead> {
    let mut line = Vec::new();
    loop {
        let buf = reader.fill_buf().await?;
        if buf.is_empty() {
            return Ok(LineRead::Eof);
        }
        if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
            if line.len() + pos > cap {
                return Ok(LineRead::TooLong);
            }
            line.extend_from_slice(&buf[..pos]);
            reader.consume(pos + 1);
            return Ok(LineRead::Line(line));
        }
        let n = buf.len();
        if line.len() + n > cap {
            return Ok(LineRead::TooLong);
        }
        line.extend_from_slice(buf);
        reader.consume(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_messages_serialize_snake_case_with_a_type() {
        let hello = OutMsg::Hello {
            protocol: 1,
            claudesk_version: "0.0.0".into(),
            identity: "dev".into(),
            lan: None,
            features: FEATURES,
        };
        let v: Value = serde_json::from_str(hello.to_line().trim()).expect("json");
        assert_eq!(v["type"], "hello");
        assert_eq!(v["identity"], "dev");
        assert_eq!(v["protocol"], 1);
        // `lan` is ABSENT (not null) while the Wi-Fi listener is down, present while up.
        assert!(v.as_object().expect("obj").get("lan").is_none(), "{v}");
        let with_lan = OutMsg::Hello {
            protocol: 1,
            claudesk_version: "0.0.0".into(),
            identity: "dev".into(),
            lan: Some("192.0.2.10:47824".into()),
            features: FEATURES,
        };
        let v: Value = serde_json::from_str(with_lan.to_line().trim()).expect("json");
        assert_eq!(v["lan"], "192.0.2.10:47824");

        let err = OutMsg::err(Value::from(7), ErrorCode::PairingDeclined, "no");
        let v: Value = serde_json::from_str(err.to_line().trim()).expect("json");
        assert_eq!(v["type"], "result");
        assert_eq!(v["req_id"], 7);
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"]["code"], "pairing_declined");

        let ok = OutMsg::ok(Value::from("a"));
        let v: Value = serde_json::from_str(ok.to_line().trim()).expect("json");
        assert_eq!(v["ok"], true);
        assert!(v.get("error").is_none());
        assert_eq!(
            serde_json::to_string(&OutMsg::Ping).expect("json"),
            r#"{"type":"ping"}"#
        );
    }

    #[test]
    fn incoming_lines_parse_and_ignore_unknown_fields() {
        assert_eq!(
            parse_line(
                br#"{"type":"pair","req_id":1,"code":"ABC","phone_label":"p","extra":true}"#
            ),
            InMsg::Pair {
                req_id: Value::from(1),
                code: "ABC".into(),
                phone_label: "p".into()
            }
        );
        assert_eq!(parse_line(br#"{"type":"ping"}"#), InMsg::Ping);
        assert_eq!(
            parse_line(br#"{"type":"unpair","req_id":"u"}"#),
            InMsg::Unpair {
                req_id: Value::from("u")
            }
        );
        assert_eq!(
            parse_line(
                br#"{"type":"deliver_text","req_id":2,"workspace_id":"ws-1","text":"hi","x":1}"#
            ),
            InMsg::Request {
                req_id: Value::from(2),
                req: Request::DeliverText {
                    workspace_id: "ws-1".into(),
                    text: "hi".into()
                }
            }
        );
        assert_eq!(
            parse_line(br#"{"type":"teleport","req_id":3}"#),
            InMsg::Bad {
                req_id: Value::from(3)
            }
        );
        assert_eq!(
            parse_line(br#"{"type":"pair","req_id":4}"#),
            InMsg::Bad {
                req_id: Value::from(4)
            }
        );
        assert_eq!(
            parse_line(b"not json"),
            InMsg::Bad {
                req_id: Value::Null
            }
        );
    }

    #[test]
    fn keys_normalise_named_keys_and_text_tokens() {
        let m = parse_line(
            r#"{"type":"keys","req_id":1,"workspace_id":"ws-1","keys":["up","enter","1","A","中","backspace","Up"]}"#
                .as_bytes(),
        );
        let InMsg::Request {
            req: Request::Keys { keys, .. },
            ..
        } = m
        else {
            panic!("keys: {m:?}");
        };
        assert_eq!(
            keys,
            vec![
                KeyEntry::Key("up".into()),
                KeyEntry::Key("enter".into()),
                KeyEntry::Text("1".into()),
                KeyEntry::Text("A".into()),
                KeyEntry::Text("中".into()),
                KeyEntry::Key("backspace".into()),
                // Named keys are exact: "Up" is the text "Up".
                KeyEntry::Text("Up".into()),
            ]
        );
    }

    #[test]
    fn keys_panel_is_optional_forwarded_and_never_guessed() {
        let line = |panel: &str| {
            format!(r#"{{"type":"keys","req_id":1,"workspace_id":"w",{panel}"keys":["up"]}}"#)
        };
        let forwarded = |panel: &str| match parse_line(line(panel).as_bytes()) {
            InMsg::Request { req, .. } => serde_json::to_value(req).expect("json"),
            other => panic!("request: {other:?}"),
        };
        assert_eq!(forwarded(r#""panel":"left","#)["panel"], "left");
        assert_eq!(forwarded(r#""panel":"right","#)["panel"], "right");
        // Absent stays ABSENT (not null) for the webview: today's rule.
        assert!(forwarded("").get("panel").is_none());
        for bad in [r#""panel":"up","#, r#""panel":null,"#, r#""panel":1,"#] {
            assert!(
                matches!(
                    parse_line(line(bad).as_bytes()),
                    InMsg::Refused {
                        code: ErrorCode::BadRequest,
                        ..
                    }
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn token_and_text_limits_count_the_right_units() {
        // 8 CHARACTERS of a 3-byte script is a token; 9 is too large.
        let ok = format!(
            r#"{{"type":"keys","req_id":1,"workspace_id":"w","keys":["{}"]}}"#,
            "中".repeat(8)
        );
        assert!(matches!(parse_line(ok.as_bytes()), InMsg::Request { .. }));
        let over = format!(
            r#"{{"type":"keys","req_id":1,"workspace_id":"w","keys":["{}"]}}"#,
            "中".repeat(9)
        );
        assert!(matches!(
            parse_line(over.as_bytes()),
            InMsg::Refused {
                code: ErrorCode::TooLarge,
                ..
            }
        ));
        // deliver_text counts BYTES: 5462 × 3 bytes = 16386 > 16384.
        let text = "中".repeat(5462);
        let line =
            format!(r#"{{"type":"deliver_text","req_id":1,"workspace_id":"w","text":"{text}"}}"#);
        assert!(matches!(
            parse_line(line.as_bytes()),
            InMsg::Refused {
                code: ErrorCode::TooLarge,
                ..
            }
        ));
        let empty = br#"{"type":"deliver_text","req_id":1,"workspace_id":"w","text":""}"#;
        assert!(matches!(parse_line(empty), InMsg::Request { .. }));
    }

    #[test]
    fn each_keys_limit_is_refused_in_its_own_words() {
        let words = |keys: Vec<String>| {
            let line = serde_json::json!({
                "type": "keys", "req_id": 1, "workspace_id": "w", "keys": keys,
            });
            match parse_line(line.to_string().as_bytes()) {
                InMsg::Refused { message, .. } => message,
                other => panic!("refused: {other:?}"),
            }
        };
        let token = words(vec!["x".repeat(MAX_TOKEN_CHARS + 1)]);
        assert!(
            token.contains("too long") && token.contains(&format!("{MAX_TOKEN_CHARS} characters")),
            "{token}"
        );
        let many = words(vec!["up".into(); MAX_KEYS + 1]);
        assert!(
            many.contains("Too many keys") && many.contains(&format!("{MAX_KEYS} at most")),
            "{many}"
        );
    }

    #[test]
    fn every_error_code_survives_the_wire_and_an_unknown_one_is_none() {
        for code in [
            ErrorCode::BadRequest,
            ErrorCode::PairingDeclined,
            ErrorCode::Internal,
            ErrorCode::UnknownWorkspace,
            ErrorCode::SurfaceAbsent,
            ErrorCode::TooLarge,
            ErrorCode::Timeout,
        ] {
            let wire = serde_json::to_value(code).expect("serializes");
            let wire = wire.as_str().expect("a string");
            assert_eq!(ErrorCode::from_wire(wire), Some(code), "{wire}");
        }
        for bad in ["", "TooLarge", "no_such_code"] {
            assert_eq!(ErrorCode::from_wire(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_pair_label_is_truncated_to_64_characters() {
        let line = format!(
            r#"{{"type":"pair","req_id":1,"code":"C","phone_label":"{}"}}"#,
            "é".repeat(70)
        );
        let InMsg::Pair { phone_label, .. } = parse_line(line.as_bytes()) else {
            panic!("pair");
        };
        assert_eq!(phone_label, "é".repeat(64));
    }

    #[tokio::test]
    async fn read_line_capped_accepts_the_cap_and_refuses_one_byte_more() {
        let exact = format!("{}\n", "a".repeat(16));
        let mut r = tokio::io::BufReader::with_capacity(4, exact.as_bytes());
        assert_eq!(
            read_line_capped(&mut r, 16).await.expect("io"),
            LineRead::Line(vec![b'a'; 16])
        );
        assert_eq!(
            read_line_capped(&mut r, 16).await.expect("io"),
            LineRead::Eof
        );

        let over = format!("{}\n", "a".repeat(17));
        let mut r = tokio::io::BufReader::with_capacity(4, over.as_bytes());
        assert_eq!(
            read_line_capped(&mut r, 16).await.expect("io"),
            LineRead::TooLong
        );

        // A line that NEVER ends (a peer streaming bytes with no newline) is refused once it
        // passes the cap, not buffered until EOF: the memory guard the across-chunk check is.
        let endless = "a".repeat(17);
        let mut r = tokio::io::BufReader::with_capacity(4, endless.as_bytes());
        assert_eq!(
            read_line_capped(&mut r, 16).await.expect("io"),
            LineRead::TooLong
        );

        // The cap also holds when the newline arrives in the same chunk as the overflow.
        let mut r = tokio::io::BufReader::with_capacity(64, over.as_bytes());
        assert_eq!(
            read_line_capped(&mut r, 16).await.expect("io"),
            LineRead::TooLong
        );
    }
}
