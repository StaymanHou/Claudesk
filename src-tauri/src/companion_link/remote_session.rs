//! `run_command {command: "remote_session"}`: turn on Claude Code Remote Control in a live local
//! session and send the phone its ID.
//!
//! Two halves, because the `result` must not wait for the connection (seconds):
//! - [`RemoteSessions::begin`] runs on a blocking worker inside the webview's answer: it reads
//!   CC's status file, then refuses, types `/rc`, or does nothing, and leaves an [`Outcome`].
//! - [`RemoteSessions::push_outcome`] is spawned by the controller once the request is answered ok. It sends exactly
//!   ONE `remote_session` push per accepted request: at once when the answer is known, else after
//!   watching the status file for at most [`WATCH_FOR`].
//!
//! ⚠️ Rules, each from a live probe (CC 2.1.358):
//! - Never type while a question or menu is open: `/rc` + Enter is submitted as the ANSWER.
//! - Never type while Remote Control is on, or is connecting from an earlier tap: `/rc` then opens a
//!   menu that holds the terminal.
//! - [`ENABLE_BYTES`] starts with Ctrl+S, CC's "stash the draft": the draft comes back by itself
//!   after the command, instead of being submitted in front of it.
//! - Never type while the operator may hold a stash of their own ([`stash_may_be_held`]): Ctrl+S on
//!   an empty input brings it BACK, and it is then submitted in front of `/rc`.
//! - The ID is private: no log line carries it (arch §H), nor any URL holding it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use super::protocol::{ErrorBody, ErrorCode, OutMsg};
use crate::cc_status_file::{Activity, CcStatus, StatusUnread};

/// Ctrl+S (stash the draft), `/rc`, Enter, in ONE write.
pub const ENABLE_BYTES: &[u8] = b"\x13/rc\r";

/// How long after typing the connection may take. The phone is promised its push within 20 s.
pub const WATCH_FOR: Duration = Duration::from_secs(19);
const WATCH_EVERY: Duration = Duration::from_millis(250);

/// How often the first read is tried before its failure is final, and the gap between tries: CC
/// rewrites the file, and a tap can land in the middle. Short, because the phone's `result` waits.
const FIRST_READ_TRIES: u32 = 4;
const FIRST_READ_GAP: Duration = Duration::from_millis(100);

const WAITING_WORDS: &str =
    "Claude Code is showing a question or a menu there. Answer it first, then try again.";
const STASH_WORDS: &str =
    "You may have a draft set aside with Ctrl+S in that terminal. Send a prompt there, then try again.";
const MISSING_WORDS: &str =
    "Claudesk could not find that session's status. It may still be starting, or have ended.";
const UNRECOGNISED_WORDS: &str =
    "Claudesk could not read that session's status. Claude Code may have changed; type /rc there.";
const TIMED_OUT_WORDS: &str =
    "Remote Control did not connect in time. Look at that terminal in Claudesk.";
const NO_OUTCOME_WORDS: &str = "Claudesk could not turn on Remote Control there.";

/// Reads the session's status now. A closure so tests drive it without a process.
pub type StatusRead = Arc<dyn Fn() -> Result<CcStatus, StatusUnread> + Send + Sync>;

/// What an accepted request left to push.
pub enum Outcome {
    On(String),
    Failed(&'static str),
    Watch {
        session_id: String,
        read: StatusRead,
        until: Instant,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum Decision {
    On(String),
    Watch,
    Type,
    Refuse(ErrorCode, &'static str),
    Fail(&'static str),
}

/// Whether the operator's last Ctrl+S (`ctrl_s_at_ms`, as Claudesk saw it typed) may still hold a
/// stashed draft. CC puts the stash back when a prompt is submitted, and `promptedAt` moves only
/// then. ⚠️ It errs towards "held": a stash also comes back after a slash command or a second
/// Ctrl+S, which nothing reports, so one tap may be refused needlessly.
fn stash_may_be_held(ctrl_s_at_ms: Option<u64>, prompted_at_ms: Option<u64>) -> bool {
    ctrl_s_at_ms.is_some_and(|stashed| prompted_at_ms.is_none_or(|sent| sent <= stashed))
}

/// `connecting`: `/rc` was typed here less than [`WATCH_FOR`] ago and no ID has been seen since.
fn decide(
    read: &Result<CcStatus, StatusUnread>,
    connecting: bool,
    ctrl_s_at_ms: Option<u64>,
) -> Decision {
    match read {
        Err(StatusUnread::Missing) => Decision::Fail(MISSING_WORDS),
        Err(StatusUnread::Unrecognised) => Decision::Fail(UNRECOGNISED_WORDS),
        Ok(CcStatus {
            remote_id: Some(id),
            ..
        }) => Decision::On(id.clone()),
        // Before `connecting`: the question may be `/rc`'s own first-use consent dialog.
        Ok(s) if s.activity == Activity::Waiting => {
            Decision::Refuse(ErrorCode::WaitingForAnswer, WAITING_WORDS)
        }
        Ok(_) if connecting => Decision::Watch,
        Ok(s) => match s.activity {
            Activity::TakesInput if stash_may_be_held(ctrl_s_at_ms, s.prompted_at_ms) => {
                Decision::Refuse(ErrorCode::SurfaceAbsent, STASH_WORDS)
            }
            Activity::TakesInput => Decision::Type,
            Activity::Waiting | Activity::Unknown => Decision::Fail(UNRECOGNISED_WORDS),
        },
    }
}

/// The status now, read again a few times while it cannot be read.
fn first_read(read: &StatusRead) -> Result<CcStatus, StatusUnread> {
    let mut got = read();
    for _ in 1..FIRST_READ_TRIES {
        if got.is_ok() {
            break;
        }
        std::thread::sleep(FIRST_READ_GAP);
        got = read();
    }
    got
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Per-session "typed at" times and the outcomes waiting for their request's answer.
#[derive(Default)]
pub struct RemoteSessions {
    /// PTY session id → its gate, held by [`Self::begin`] across the check AND the write, so two
    /// requests for one session can never both type. Only `begin` (a blocking worker) takes one.
    gates: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// PTY session id → when `/rc` was typed there. ⚠️ Never held across a read or a write:
    /// [`Self::push_outcome`] takes it on a tokio worker.
    typed: Mutex<HashMap<String, Instant>>,
    /// Workspace id → what its accepted request left to push.
    outcomes: Mutex<HashMap<String, Outcome>>,
}

impl RemoteSessions {
    /// Check, then type at most once. `Ok(None)` = accepted, with an outcome left for
    /// [`Self::take`]; `Ok(Some(_))` = refused, nothing typed. `Err` = the write itself failed.
    pub fn begin(
        &self,
        workspace_id: &str,
        session_id: &str,
        ctrl_s_at_ms: Option<u64>,
        read: StatusRead,
        type_it: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<Option<ErrorBody>, String> {
        let gate = self.gate(session_id);
        let _one_at_a_time = lock(&gate);
        // ⚠️ Taken BEFORE the read. The other way round, a connection that lands in between clears
        // the mark after a read that still said "off", and `/rc` would be typed into it.
        let connecting = self.connecting(session_id);
        let status = first_read(&read);
        let now = Instant::now();
        let outcome = match decide(&status, connecting, ctrl_s_at_ms) {
            Decision::Refuse(code, why) => {
                return Ok(Some(ErrorBody {
                    code,
                    message: why.to_string(),
                }))
            }
            Decision::On(id) => {
                lock(&self.typed).remove(session_id);
                Outcome::On(id)
            }
            Decision::Fail(why) => Outcome::Failed(why),
            Decision::Type => {
                type_it(ENABLE_BYTES)?;
                lock(&self.typed).insert(session_id.to_string(), Instant::now());
                Outcome::Watch {
                    session_id: session_id.to_string(),
                    read,
                    until: now + WATCH_FOR,
                }
            }
            Decision::Watch => Outcome::Watch {
                session_id: session_id.to_string(),
                read,
                until: now + WATCH_FOR,
            },
        };
        lock(&self.outcomes).insert(workspace_id.to_string(), outcome);
        Ok(None)
    }

    /// `session_id`'s gate. Gates nobody holds are dropped here, so ended sessions leave nothing.
    fn gate(&self, session_id: &str) -> Arc<Mutex<()>> {
        let mut gates = lock(&self.gates);
        gates.retain(|_, g| Arc::strong_count(g) > 1);
        gates.entry(session_id.to_string()).or_default().clone()
    }

    /// Whether `/rc` was typed there less than [`WATCH_FOR`] ago and no ID has been seen since.
    fn connecting(&self, session_id: &str) -> bool {
        let mut typed = lock(&self.typed);
        typed.retain(|_, at| at.elapsed() < WATCH_FOR);
        typed.contains_key(session_id)
    }

    /// The outcome the answered request left. None left = a Claudesk bug, but the phone was told
    /// ok and is owed its push, so it is a failure, never silence.
    pub fn take(&self, workspace_id: &str) -> Outcome {
        lock(&self.outcomes)
            .remove(workspace_id)
            .unwrap_or(Outcome::Failed(NO_OUTCOME_WORDS))
    }

    /// Drop an outcome a request that never got its ok answer (a timeout) left behind.
    pub fn forget(&self, workspace_id: &str) {
        lock(&self.outcomes).remove(workspace_id);
    }

    /// The one push for an accepted request. It echoes that request's `req_id`, so a push that
    /// arrives after the phone gave up is never taken for the answer to a later tap.
    pub async fn push_outcome(
        &self,
        req_id: Value,
        workspace_id: &str,
        outcome: Outcome,
    ) -> OutMsg {
        let done = match outcome {
            Outcome::On(id) => Ok(id),
            Outcome::Failed(why) => Err(why),
            Outcome::Watch {
                session_id,
                read,
                until,
            } => {
                let seen = watch(read, until).await;
                if seen.is_ok() {
                    // Connected: a later "off" is a disconnect, so the next tap must type again.
                    lock(&self.typed).remove(&session_id);
                }
                seen
            }
        };
        match done {
            Ok(id) => push(req_id, workspace_id, "on", "session_id", id),
            Err(why) => push(req_id, workspace_id, "failed", "message", why.to_string()),
        }
    }
}

fn push(req_id: Value, workspace_id: &str, state: &str, field: &str, value: String) -> OutMsg {
    let mut m = Map::new();
    m.insert("type".into(), Value::from("remote_session"));
    m.insert("req_id".into(), req_id);
    m.insert("workspace_id".into(), Value::from(workspace_id));
    m.insert("state".into(), Value::from(state));
    m.insert(field.into(), Value::from(value));
    OutMsg::Raw(m)
}

/// Poll the status file until it holds an ID. A read that fails on the way is not final (CC
/// rewrites the file); what the LAST read said words the failure.
async fn watch(read: StatusRead, until: Instant) -> Result<String, &'static str> {
    loop {
        let r = read.clone();
        let now = tokio::task::spawn_blocking(move || r())
            .await
            .unwrap_or(Err(StatusUnread::Unrecognised));
        let why = match now {
            Ok(CcStatus {
                remote_id: Some(id),
                ..
            }) => return Ok(id),
            Ok(s) if s.activity == Activity::Waiting => WAITING_WORDS,
            Ok(_) => TIMED_OUT_WORDS,
            Err(StatusUnread::Missing) => MISSING_WORDS,
            Err(StatusUnread::Unrecognised) => UNRECOGNISED_WORDS,
        };
        if Instant::now() + WATCH_EVERY > until {
            return Err(why);
        }
        tokio::time::sleep(WATCH_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(activity: Activity, id: Option<&str>) -> Result<CcStatus, StatusUnread> {
        Ok(CcStatus {
            activity,
            remote_id: id.map(str::to_string),
            prompted_at_ms: None,
        })
    }

    fn reads(r: Result<CcStatus, StatusUnread>) -> StatusRead {
        Arc::new(move || r.clone())
    }

    /// `begin` with a recorder for what was typed.
    fn begin(
        s: &RemoteSessions,
        r: Result<CcStatus, StatusUnread>,
    ) -> (Option<ErrorBody>, Vec<Vec<u8>>) {
        let mut typed = Vec::new();
        let refused = s
            .begin("ws-1", "cc-1", None, reads(r), |b| {
                typed.push(b.to_vec());
                Ok(())
            })
            .expect("begin");
        (refused, typed)
    }

    fn json(m: OutMsg) -> Value {
        serde_json::from_str(&m.to_line()).expect("json")
    }

    #[tokio::test]
    async fn off_and_idle_types_once_and_a_second_tap_only_watches() {
        let s = RemoteSessions::default();
        let (refused, typed) = begin(&s, status(Activity::TakesInput, None));
        assert_eq!(refused, None);
        assert_eq!(typed, vec![b"\x13/rc\r".to_vec()]);
        assert!(matches!(s.take("ws-1"), Outcome::Watch { .. }));

        let (refused, typed) = begin(&s, status(Activity::TakesInput, None));
        assert_eq!(
            (refused, typed.len()),
            (None, 0),
            "the second tap types nothing"
        );
        assert!(matches!(s.take("ws-1"), Outcome::Watch { .. }));
    }

    #[tokio::test]
    async fn already_on_types_nothing_even_with_a_question_open() {
        for a in [Activity::TakesInput, Activity::Waiting, Activity::Unknown] {
            let s = RemoteSessions::default();
            let (refused, typed) = begin(&s, status(a, Some("cse_1")));
            assert_eq!((refused, typed.len()), (None, 0), "{a:?}");
            assert_eq!(
                json(s.push_outcome("r".into(), "ws-1", s.take("ws-1")).await),
                serde_json::json!({"type":"remote_session","req_id":"r","workspace_id":"ws-1","state":"on","session_id":"cse_1"})
            );
        }
    }

    #[test]
    fn an_open_question_is_refused_and_leaves_nothing_to_push() {
        let s = RemoteSessions::default();
        let (refused, typed) = begin(&s, status(Activity::Waiting, None));
        assert_eq!(refused.expect("refused").code, ErrorCode::WaitingForAnswer);
        assert!(typed.is_empty());
        assert!(lock(&s.outcomes).is_empty());
    }

    #[test]
    fn an_open_question_is_refused_while_connecting_too() {
        let s = RemoteSessions::default();
        begin(&s, status(Activity::TakesInput, None));
        s.forget("ws-1");
        let (refused, typed) = begin(&s, status(Activity::Waiting, None));
        assert_eq!(refused.expect("refused").code, ErrorCode::WaitingForAnswer);
        assert!(typed.is_empty());
        assert!(lock(&s.outcomes).is_empty());
        // Answered: still connecting from the first tap, so still nothing typed.
        let (refused, typed) = begin(&s, status(Activity::TakesInput, None));
        assert_eq!((refused, typed.len()), (None, 0));
        // An unknown status while connecting is watched, not failed.
        begin(&s, status(Activity::Unknown, None));
        assert!(matches!(s.take("ws-1"), Outcome::Watch { .. }));
    }

    #[test]
    fn a_first_read_that_lands_mid_rewrite_is_tried_again() {
        for bad in [StatusUnread::Missing, StatusUnread::Unrecognised] {
            let n = std::sync::atomic::AtomicUsize::new(0);
            let read: StatusRead =
                Arc::new(
                    move || match n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                        0 => Err(bad),
                        _ => status(Activity::TakesInput, None),
                    },
                );
            let s = RemoteSessions::default();
            let mut typed = 0;
            s.begin("ws-1", "cc-1", None, read, |_| {
                typed += 1;
                Ok(())
            })
            .expect("begin");
            assert_eq!(typed, 1, "{bad:?}");
            assert!(matches!(s.take("ws-1"), Outcome::Watch { .. }), "{bad:?}");
        }
    }

    #[test]
    fn a_stalled_write_holds_up_its_own_session_only() {
        use std::sync::mpsc::channel;
        const SOON: Duration = Duration::from_secs(5);
        let s = Arc::new(RemoteSessions::default());
        let (writing, is_writing) = channel();
        let (release, released) = channel::<()>();
        let stalled = s.clone();
        let first = std::thread::spawn(move || {
            let off = reads(status(Activity::TakesInput, None));
            stalled.begin("ws-1", "cc-1", None, off, |_| {
                writing.send(()).expect("send");
                let _ = released.recv_timeout(SOON * 2);
                Ok(())
            })
        });
        is_writing.recv_timeout(SOON).expect("the first is writing");

        // Another session goes through, and the mark `push_outcome` needs is free.
        let (done, is_done) = channel();
        let other = s.clone();
        std::thread::spawn(move || {
            let off = reads(status(Activity::TakesInput, None));
            let mut typed = 0;
            let r = other.begin("ws-2", "cc-2", None, off, |_| {
                typed += 1;
                Ok(())
            });
            lock(&other.typed).remove("cc-2");
            let _ = done.send((r, typed));
        });
        assert_eq!(is_done.recv_timeout(SOON), Ok((Ok(None), 1)));

        // The same session waits, and then types nothing.
        let (done, is_done) = channel();
        let same = s.clone();
        std::thread::spawn(move || {
            let mut typed = 0;
            let off = reads(status(Activity::TakesInput, None));
            let r = same.begin("ws-1", "cc-1", None, off, |_| {
                typed += 1;
                Ok(())
            });
            let _ = done.send((r, typed));
        });
        assert!(is_done.recv_timeout(Duration::from_millis(200)).is_err());
        release.send(()).expect("release");
        assert_eq!(first.join().expect("join"), Ok(None));
        assert_eq!(is_done.recv_timeout(SOON), Ok((Ok(None), 0)));
    }

    #[test]
    fn a_connection_that_lands_during_the_read_is_not_typed_into() {
        let s = Arc::new(RemoteSessions::default());
        begin(&s, status(Activity::TakesInput, None));
        let watcher = s.clone();
        // The read says "off", and the first tap's watch sees the ID right after it.
        let read: StatusRead = Arc::new(move || {
            lock(&watcher.typed).remove("cc-1");
            status(Activity::TakesInput, None)
        });
        let mut typed = 0;
        s.begin("ws-1", "cc-1", None, read, |_| {
            typed += 1;
            Ok(())
        })
        .expect("begin");
        assert_eq!(typed, 0);
    }

    #[test]
    fn a_stash_the_operator_may_hold_is_refused_until_a_prompt_is_sent() {
        let tap = |ctrl_s: Option<u64>, prompted: Option<u64>, id: Option<&str>| {
            let mut st = status(Activity::TakesInput, id).expect("status");
            st.prompted_at_ms = prompted;
            let mut typed = 0;
            let refused = RemoteSessions::default()
                .begin("ws-1", "cc-1", ctrl_s, reads(Ok(st)), |_| {
                    typed += 1;
                    Ok(())
                })
                .expect("begin");
            (refused.map(|r| r.code), typed)
        };
        let held = (Some(ErrorCode::SurfaceAbsent), 0);
        assert_eq!(
            tap(Some(200), Some(100), None),
            held,
            "stashed after the last prompt"
        );
        assert_eq!(
            tap(Some(200), Some(200), None),
            held,
            "a tie is not proof it was sent"
        );
        assert_eq!(
            tap(Some(200), None, None),
            held,
            "no prompt yet, or the field moved"
        );
        assert_eq!(
            tap(Some(200), Some(300), None),
            (None, 1),
            "a prompt brought it back"
        );
        assert_eq!(tap(None, Some(100), None), (None, 1), "no Ctrl+S here");
        assert_eq!(
            tap(Some(200), Some(100), Some("cse_1")),
            (None, 0),
            "on: nothing to type"
        );
    }

    #[tokio::test]
    async fn an_unreadable_or_unknown_status_types_nothing_and_pushes_failed() {
        for r in [
            Err(StatusUnread::Missing),
            Err(StatusUnread::Unrecognised),
            status(Activity::Unknown, None),
        ] {
            let s = RemoteSessions::default();
            let (refused, typed) = begin(&s, r.clone());
            assert_eq!((refused, typed.len()), (None, 0), "{r:?}");
            let m = json(s.push_outcome("r".into(), "ws-1", s.take("ws-1")).await);
            assert_eq!(m["state"], "failed", "{r:?}");
            assert!(m["message"].as_str().is_some_and(|w| !w.is_empty()));
        }
    }

    #[test]
    fn a_disconnect_right_after_connecting_lets_the_next_tap_type_again() {
        let s = RemoteSessions::default();
        begin(&s, status(Activity::TakesInput, None));
        begin(&s, status(Activity::TakesInput, Some("cse_1")));
        let (_, typed) = begin(&s, status(Activity::TakesInput, None));
        assert_eq!(typed.len(), 1);
    }

    #[tokio::test]
    async fn a_disconnect_after_the_push_lets_the_next_tap_type_again() {
        // Found live: only `begin` cleared "connecting", so connect → disconnect → tap within
        // WATCH_FOR watched for an ID nothing was going to bring.
        let s = RemoteSessions::default();
        let on = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = on.clone();
        let read: StatusRead = Arc::new(move || {
            let id = seen.load(std::sync::atomic::Ordering::SeqCst);
            status(Activity::TakesInput, id.then_some("cse_1"))
        });
        s.begin("ws-1", "cc-1", None, read.clone(), |_| Ok(()))
            .expect("begin");
        on.store(true, std::sync::atomic::Ordering::SeqCst);
        let m = json(s.push_outcome("r".into(), "ws-1", s.take("ws-1")).await);
        assert_eq!(m["state"], "on");
        on.store(false, std::sync::atomic::Ordering::SeqCst);
        let mut typed = 0;
        s.begin("ws-1", "cc-1", None, read, |_| {
            typed += 1;
            Ok(())
        })
        .expect("begin");
        assert_eq!(typed, 1);
    }

    #[test]
    fn a_failed_write_is_an_error_and_does_not_count_as_typed() {
        let s = RemoteSessions::default();
        let r = s.begin(
            "ws-1",
            "cc-1",
            None,
            reads(status(Activity::TakesInput, None)),
            |_| Err("closed".to_string()),
        );
        assert_eq!(r, Err("closed".to_string()));
        assert_eq!(begin(&s, status(Activity::TakesInput, None)).1.len(), 1);
    }

    #[tokio::test]
    async fn the_watch_pushes_the_id_once_it_appears_and_failed_at_its_deadline() {
        let n = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = n.clone();
        let read: StatusRead = Arc::new(move || {
            // The first reads fail or hold no ID, as while CC rewrites the file and connects.
            match seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                0 => Err(StatusUnread::Missing),
                1 => status(Activity::TakesInput, None),
                _ => status(Activity::TakesInput, Some("cse_9")),
            }
        });
        let until = Instant::now() + Duration::from_secs(5);
        let m = json(
            RemoteSessions::default()
                .push_outcome(
                    "r".into(),
                    "ws-1",
                    Outcome::Watch {
                        session_id: "cc-1".into(),
                        read,
                        until,
                    },
                )
                .await,
        );
        assert_eq!(m["session_id"], "cse_9");

        let read = reads(status(Activity::TakesInput, None));
        let until = Instant::now() + Duration::from_millis(300);
        let m = json(
            RemoteSessions::default()
                .push_outcome(
                    "r".into(),
                    "ws-1",
                    Outcome::Watch {
                        session_id: "cc-1".into(),
                        read,
                        until,
                    },
                )
                .await,
        );
        assert_eq!(
            (&m["state"], &m["message"]),
            (&"failed".into(), &TIMED_OUT_WORDS.into())
        );
    }

    #[tokio::test]
    async fn an_answered_request_with_no_outcome_still_gets_a_failed_push() {
        let s = RemoteSessions::default();
        assert_eq!(
            json(s.push_outcome("r".into(), "ws-1", s.take("ws-1")).await)["state"],
            "failed"
        );
    }
}
