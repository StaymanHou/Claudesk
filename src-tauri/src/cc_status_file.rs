//! Claude Code's own per-process status file, `<config root>/sessions/<pid>.json`: whether the
//! session is showing a question or a menu, and its Remote Control ID.
//!
//! ⚠️ **Undocumented by Claude Code.** The shape was probed live on 2.1.358 (2026-12-24, the table
//! in the `companion-remote-session` WIP). This module is the ONE place that knows it, and anything
//! it does not recognise is an error or [`Activity::Unknown`], never a guess: the caller types
//! into a live session on the strength of this answer.
//!
//! | Situation | `status` |
//! |---|---|
//! | idle, with or without a draft | `idle` |
//! | idle with a background shell running | `shell` |
//! | working | `busy` |
//! | a question, a permission prompt, any menu (`/model`, `/rc`, rewind) | `waiting` |
//! | the folder-trust dialog | no file yet |
//!
//! `bridgeSessionId` is absent before the first `/rc`, `session_…` while Remote Control is on, and
//! `null` after a disconnect. It survives `/clear`. `promptedAt` is the last prompt's submit time.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// What the session is doing, reduced to what decides whether a command may be typed into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// Idle or working: a typed command goes to the input box.
    TakesInput,
    /// A question, a permission prompt or a menu is open: a typed command would answer it.
    Waiting,
    /// A `status` this build does not know (or none): unsafe to type into.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CcStatus {
    pub activity: Activity,
    /// The Remote Control session's ID (`session_…`), while it is on.
    pub remote_id: Option<String>,
    /// When the last prompt was SUBMITTED (epoch ms; a queued one counts from its submit, not its
    /// start). Answering a question, an Enter on an empty input and a slash command leave it alone.
    pub prompted_at_ms: Option<u64>,
}

/// Why there is no [`CcStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusUnread {
    /// No file: the session has not finished starting, has ended, or CC moved the file.
    Missing,
    /// The file exists but is not the shape above.
    Unrecognised,
}

pub fn status_file_path(config_root: &Path, pid: u32) -> PathBuf {
    config_root.join("sessions").join(format!("{pid}.json"))
}

pub fn read_status(path: &Path, pid: u32) -> Result<CcStatus, StatusUnread> {
    match std::fs::read_to_string(path) {
        Ok(json) => parse_status(&json, pid),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(StatusUnread::Missing),
        Err(_) => Err(StatusUnread::Unrecognised),
    }
}

fn parse_status(json: &str, pid: u32) -> Result<CcStatus, StatusUnread> {
    let v: Value = serde_json::from_str(json).map_err(|_| StatusUnread::Unrecognised)?;
    if v.get("pid").and_then(Value::as_u64) != Some(u64::from(pid)) {
        return Err(StatusUnread::Unrecognised);
    }
    let activity = match v.get("status").and_then(Value::as_str) {
        Some("idle" | "shell" | "busy") => Activity::TakesInput,
        Some("waiting") => Activity::Waiting,
        _ => Activity::Unknown,
    };
    let remote_id = match v.get("bridgeSessionId") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(Value::String(s)) => Some(app_id(s).ok_or(StatusUnread::Unrecognised)?),
        Some(_) => return Err(StatusUnread::Unrecognised),
    };
    Ok(CcStatus {
        activity,
        remote_id,
        prompted_at_ms: v.get("promptedAt").and_then(Value::as_u64),
    })
}

/// The ID as CC wrote it, if it has a known form. The Claude app opens both `session_…` (this file)
/// and `cse_…` (the transcript's `bridge-session` line); the phone side tried each (2026-12-24).
fn app_id(raw: &str) -> Option<String> {
    let suffix = raw
        .strip_prefix("session_")
        .or_else(|| raw.strip_prefix("cse_"))?;
    let plain = !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_alphanumeric());
    plain.then(|| raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(extra: &str) -> Result<CcStatus, StatusUnread> {
        parse_status(&format!(r#"{{"pid":42,"version":"2.1.358"{extra}}}"#), 42)
    }

    #[test]
    fn every_probed_status_maps_and_an_unknown_one_is_never_typeable() {
        for (status, want) in [
            ("idle", Activity::TakesInput),
            ("shell", Activity::TakesInput),
            ("busy", Activity::TakesInput),
            ("waiting", Activity::Waiting),
            ("compacting", Activity::Unknown),
            ("", Activity::Unknown),
        ] {
            let got = parse(&format!(r#","status":"{status}""#)).expect("parses");
            assert_eq!(got.activity, want, "{status}");
        }
        assert_eq!(parse("").expect("parses").activity, Activity::Unknown);
    }

    #[test]
    fn the_remote_id_is_off_when_absent_null_or_empty_and_kept_as_read_when_on() {
        for off in ["", r#","bridgeSessionId":null"#, r#","bridgeSessionId":"""#] {
            assert_eq!(parse(off).expect("parses").remote_id, None, "{off:?}");
        }
        for on in ["session_01AbC", "cse_01AbC"] {
            let got = parse(&format!(r#","bridgeSessionId":"{on}""#)).expect("parses");
            assert_eq!(got.remote_id.as_deref(), Some(on));
        }
    }

    #[test]
    fn prompted_at_is_read_and_an_odd_value_is_none() {
        let at = |extra: &str| parse(extra).expect("parses").prompted_at_ms;
        assert_eq!(at(r#","promptedAt":1798143064023"#), Some(1798143064023));
        assert_eq!(at(""), None);
        assert_eq!(at(r#","promptedAt":"2026-12-24""#), None);
    }

    #[test]
    fn a_changed_shape_is_unrecognised_never_off() {
        // Reading any of these as "off" would type `/rc` into a session that may already be on,
        // which opens a menu that holds the terminal.
        for odd in [
            r#","bridgeSessionId":"env_01AbC""#,
            r#","bridgeSessionId":"session_""#,
            r#","bridgeSessionId":"session_a/b""#,
            r#","bridgeSessionId":7"#,
            r#","bridgeSessionId":{"id":"session_01AbC"}"#,
        ] {
            assert_eq!(parse(odd), Err(StatusUnread::Unrecognised), "{odd}");
        }
        assert_eq!(
            parse_status("not json", 42),
            Err(StatusUnread::Unrecognised)
        );
        assert_eq!(
            parse_status(r#"{"pid":43,"status":"idle"}"#, 42),
            Err(StatusUnread::Unrecognised),
            "another process's file"
        );
    }

    #[test]
    fn read_status_tells_a_missing_file_from_a_broken_one() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = status_file_path(dir.path(), 42);
        assert!(path.ends_with("sessions/42.json"));
        assert_eq!(read_status(&path, 42), Err(StatusUnread::Missing));
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, "{").expect("write");
        assert_eq!(read_status(&path, 42), Err(StatusUnread::Unrecognised));
        std::fs::write(&path, r#"{"pid":42,"status":"idle"}"#).expect("write");
        assert_eq!(
            read_status(&path, 42).expect("reads").activity,
            Activity::TakesInput
        );
    }
}
