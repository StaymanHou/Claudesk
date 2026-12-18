//! Protocol v1 as Claudesk implements it (arch §E): newline-delimited JSON over the TLS stream,
//! `snake_case`, unknown fields ignored both ways, a `type` field on every message.
//!
//! ⚠️ **A line over 64 KiB closes the connection** ([`read_line_capped`]): the reader never
//! buffers more than the cap plus one read chunk, so a peer cannot make Claudesk hold an
//! unbounded line in memory.

use serde::Serialize;
use serde_json::{Map, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

/// Protocol version carried in `hello`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const PROTOCOL_VERSION: u32 = 1;

/// The longest line accepted, in bytes, excluding the `\n`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// `result.error.code` (protocol delta 1): the phone branches on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum ErrorCode {
    UnknownWorkspace,
    SurfaceAbsent,
    TooLarge,
    BadRequest,
    Timeout,
    PairingDeclined,
    NotInPairingMode,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct ErrorBody {
    pub code: ErrorCode,
    /// Plain words the phone may display. ⚠️ Never an address, fingerprint, code or label.
    pub message: String,
}

/// Messages Claudesk sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum OutMsg {
    Hello {
        protocol: u32,
        claudesk_version: String,
        identity: String,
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
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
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

    /// The `type` name, for count-only logging.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn kind(&self) -> &'static str {
        match self {
            OutMsg::Hello { .. } => "hello",
            OutMsg::Result { .. } => "result",
            OutMsg::Ping => "ping",
            OutMsg::Pong => "pong",
            OutMsg::Raw(_) => "raw",
        }
    }
}

/// The phone → Claudesk requests WP4 implements. WP2 parses them and answers `bad_request`
/// "not supported yet" (never a silent drop).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const WP4_REQUESTS: &[&str] = &[
    "focus_workspace",
    "deliver_text",
    "send_prompt",
    "run_command",
    "scroll",
    "keys",
    "activate",
    "new_workspace",
    "picker",
];

/// A parsed incoming line.
#[derive(Debug, Clone, PartialEq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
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
    /// A known request whose handler is not built yet (WP4).
    NotYet {
        req_id: Value,
        kind: String,
    },
    /// Valid JSON object with an unknown or missing `type`, or a known type with bad fields.
    Bad {
        req_id: Value,
    },
}

impl InMsg {
    /// The `type` name, for count-only logging (a fixed vocabulary, never peer text).
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn kind(&self) -> &'static str {
        match self {
            InMsg::Pair { .. } => "pair",
            InMsg::Ping => "ping",
            InMsg::Pong => "pong",
            InMsg::Unpair { .. } => "unpair",
            InMsg::NotYet { .. } => "not_yet",
            InMsg::Bad { .. } => "bad",
        }
    }
}

/// Parse one line. Unknown fields are ignored; anything that is not a JSON object is `Bad`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn parse_line(line: &[u8]) -> InMsg {
    let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(line) else {
        return InMsg::Bad {
            req_id: Value::Null,
        };
    };
    let req_id = obj.get("req_id").cloned().unwrap_or(Value::Null);
    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "pair" => {
            let code = obj.get("code").and_then(Value::as_str);
            let label = obj.get("phone_label").and_then(Value::as_str);
            match (code, label) {
                (Some(code), Some(label)) => InMsg::Pair {
                    req_id,
                    code: code.to_string(),
                    phone_label: label.to_string(),
                },
                _ => InMsg::Bad { req_id },
            }
        }
        "ping" => InMsg::Ping,
        "pong" => InMsg::Pong,
        "unpair" => InMsg::Unpair { req_id },
        k if WP4_REQUESTS.contains(&k) => InMsg::NotYet {
            req_id,
            kind: k.to_string(),
        },
        _ => InMsg::Bad { req_id },
    }
}

/// What [`read_line_capped`] produced.
#[derive(Debug, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum LineRead {
    /// One line, without its `\n`.
    Line(Vec<u8>),
    /// The peer closed the stream (a partial last line is dropped).
    Eof,
    /// More than [`MAX_LINE_BYTES`] arrived without a `\n`: close the connection.
    TooLong,
}

/// Read one `\n`-terminated line, refusing anything longer than `cap` bytes.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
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
        };
        let v: Value = serde_json::from_str(hello.to_line().trim()).expect("json");
        assert_eq!(v["type"], "hello");
        assert_eq!(v["identity"], "dev");
        assert_eq!(v["protocol"], 1);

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
            parse_line(br#"{"type":"deliver_text","req_id":2,"workspace_id":"ws-1","text":"hi"}"#),
            InMsg::NotYet {
                req_id: Value::from(2),
                kind: "deliver_text".into()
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
