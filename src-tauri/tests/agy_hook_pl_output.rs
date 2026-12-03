//! End-to-end behavioral tests for `resources/claudesk-agy-hook.pl` (M19 WP6 Phase 2).
//!
//! The script is the producer half of `agy` status (`arch/agent-clis.md` §C, "The script"):
//! `agy` runs it from the GLOBAL `~/.gemini/config/hooks.json` for every session on the Mac,
//! and a `PreToolUse` hook there FAILS CLOSED (R-9: exit != 0 or a timeout denies the tool
//! call). These tests drive the REAL script as a subprocess, the way `agy` does (the payload on
//! stdin, the event name as `argv[1]`, the two socket vars in the env), with the REAL captured
//! payloads from the WP1 (1.5.21) and WP6 P1 (1.5.22) probes, and assert:
//!   - the line it writes to a real socket (the §C shape, and nothing private);
//!   - the two filters (ownership by socket-env equality; root conversation, except the
//!     `ask_question` pair);
//!   - the stdout no-op per event on every path, and exit 0;
//!   - the safety contract: the no-op is printed BEFORE stdin is read, and the process ends on
//!     its own within the `alarm` bound even when stdin is never closed. Under the registered
//!     `… || true` form that is exit 0 with `allow` on stdout.
//!
//! The 1.5.21 replay through `status_broadcaster::event_to_state` lives beside the table it
//! drives (`status_broadcaster` tests, `real_agy_hook_line`); this file owns the script.

use std::io::{BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const ALLOW: &str = r#"{"decision":"allow"}"#;
const STOP_NOOP: &str = r#"{"decision":""}"#;
const EMPTY: &str = "{}";

/// The keys §C allows on the line. Anything else is a leak or a drift.
const LINE_KEYS: [&str; 7] = [
    "agent",
    "hook_event_name",
    "cwd",
    "session_id",
    "timestamp",
    "tool_name",
    "fully_idle",
];

/// SIGALRM on macOS (and Linux).
const SIGALRM: i32 = 14;

fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/claudesk-agy-hook.pl")
}

fn fixture(version: &str, file: &str) -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/agy-hooks-{version}/{file}"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn all_1_5_21() -> Vec<serde_json::Value> {
    [
        "plain-turn.jsonl",
        "ask-question.jsonl",
        "background-task.jsonl",
    ]
    .iter()
    .flat_map(|f| fixture("1.5.21", f))
    .collect()
}

fn event_of(raw: &serde_json::Value) -> String {
    raw["hookEventName"].as_str().unwrap().to_string()
}

/// What a socket env var is set to for one run. `Absent` REMOVES the var: a test run from
/// inside a Claudesk `agy` workspace would otherwise inherit `CLAUDESK_AGY_SOCK`.
#[derive(Clone)]
enum Env {
    Absent,
    Empty,
    Listener,
    Path(String),
}

struct Run {
    status: ExitStatus,
    stdout: String,
    line: Option<String>,
    /// Every connection the script made (0 or 1 for a correct script).
    connections: usize,
    elapsed: Duration,
}

/// What the wake-up connection sends. No script line can equal it (every line is JSON).
const WAKE: &str = "claudesk-test-wake";

/// A real listener that records EVERY connection the run made, so "never connected" (the
/// ownership filter's claim) is told apart from "connected and wrote nothing". It accepts on a
/// thread until `finish` sends a [`WAKE`] connection: the script connects before it exits, so
/// any connection of its is earlier in the backlog and recorded first.
struct Listener {
    dir: tempfile::TempDir,
    reader: thread::JoinHandle<Vec<String>>,
}

impl Listener {
    fn start() -> Listener {
        let dir = tempfile::TempDir::new().unwrap();
        let listener = UnixListener::bind(dir.path().join("hook.sock")).unwrap();
        let reader = thread::spawn(move || {
            let mut seen = Vec::new();
            while let Ok((stream, _)) = listener.accept() {
                // ⚠️ Ignore the error: macOS refuses `setsockopt` (EINVAL) on a socket whose peer
                // has already closed, and the script writes its line and closes in milliseconds.
                // `.ok()?` here once dropped the line on exactly the fast, correct runs.
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut text = String::new();
                let _ = BufReader::new(stream).read_to_string(&mut text);
                if text == WAKE {
                    break;
                }
                seen.push(text);
            }
            seen
        });
        Listener { dir, reader }
    }

    fn sock(&self) -> PathBuf {
        self.dir.path().join("hook.sock")
    }

    /// `(connections the run made, the dir)`; each entry is everything that connection sent.
    fn finish(self) -> (Vec<String>, tempfile::TempDir) {
        if let Ok(mut wake) = std::os::unix::net::UnixStream::connect(self.sock()) {
            let _ = wake.write_all(WAKE.as_bytes());
        }
        (self.reader.join().unwrap(), self.dir)
    }
}

fn set_env(cmd: &mut Command, name: &str, value: &Env, sock: &Path) {
    match value {
        Env::Absent => {
            cmd.env_remove(name);
        }
        Env::Empty => {
            cmd.env(name, "");
        }
        Env::Listener => {
            cmd.env(name, sock);
        }
        Env::Path(p) => {
            cmd.env(name, p);
        }
    }
}

/// Run the real script once: `argv[1]` = `arg`, `stdin` = `payload` (then closed), the two
/// socket vars as given, against a fresh listener.
fn run(arg: &str, payload: &str, agy_sock: Env, hook_sock: Env) -> Run {
    let listener = Listener::start();
    let mut cmd = Command::new("/usr/bin/perl");
    cmd.arg(script())
        .arg(arg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    set_env(&mut cmd, "CLAUDESK_AGY_SOCK", &agy_sock, &listener.sock());
    set_env(&mut cmd, "CLAUDESK_HOOK_SOCK", &hook_sock, &listener.sock());
    let start = Instant::now();
    let mut child = cmd.spawn().expect("spawn perl");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().expect("the hook exits");
    let elapsed = start.elapsed();
    let (seen, _dir) = listener.finish();
    assert!(
        seen.len() <= 1,
        "one connection at most per event, got {seen:?}"
    );
    let line = seen
        .first()
        .map(|t| t.trim_end().to_string())
        .filter(|t| !t.is_empty());
    Run {
        status: out.status,
        stdout: String::from_utf8(out.stdout).unwrap(),
        line,
        connections: seen.len(),
        elapsed,
    }
}

/// [`run`] as Claudesk's own session: both vars name the listener.
fn run_ours(arg: &str, payload: &serde_json::Value) -> Run {
    run(arg, &payload.to_string(), Env::Listener, Env::Listener)
}

fn noop_for(arg: &str) -> &'static str {
    match arg {
        "PreToolUse" => ALLOW,
        "Stop" => STOP_NOOP,
        _ => EMPTY,
    }
}

/// Wait for `child` at most `limit`; `None` (and the child killed) if it is still running.
fn wait_bounded(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Every WP1 payload, run as Claudesk's own session, gives exactly one §C line: the right
/// values, only the allowed keys, `tool_name` only on tool events, `fully_idle` only on `Stop`,
/// and no private text. The stdout no-op is the event's, and the exit is 0.
#[test]
fn every_fixture_payload_forwards_the_section_c_shape_and_nothing_private() {
    let payloads = all_1_5_21();
    assert_eq!(payloads.len(), 21, "the three WP1 scenarios");
    for raw in payloads {
        let event = event_of(&raw);
        let r = run_ours(&event, &raw);
        assert!(r.status.success(), "{event}: exit {:?}", r.status);
        assert_eq!(r.stdout, noop_for(&event), "{event}: stdout");
        let line = r
            .line
            .unwrap_or_else(|| panic!("{event}: no line was written"));
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        let obj = v.as_object().unwrap();
        for key in obj.keys() {
            assert!(
                LINE_KEYS.contains(&key.as_str()),
                "{event}: extra key {key}"
            );
        }
        assert_eq!(v["agent"], "agy");
        assert_eq!(v["hook_event_name"], raw["hookEventName"]);
        assert_eq!(v["cwd"], raw["cwd"]);
        assert_eq!(v["session_id"], raw["conversationId"]);
        assert!(v["timestamp"].is_u64(), "{event}: timestamp is epoch ms");
        match raw["toolCall"]["name"].as_str() {
            Some(name) => assert_eq!(v["tool_name"], name, "{event}: tool_name"),
            None => assert!(!obj.contains_key("tool_name"), "{event}: tool_name"),
        }
        if event == "Stop" {
            assert_eq!(v["fully_idle"], raw["fullyIdle"], "Stop: fully_idle");
        } else {
            assert!(!obj.contains_key("fully_idle"), "{event}: fully_idle");
        }
        // Privacy: the prompt, the tool arguments and the transcript never cross.
        if let Some(input) = raw["lastUserInput"].as_str().filter(|s| !s.is_empty()) {
            assert!(!line.contains(input), "{event}: lastUserInput leaked");
        }
        assert!(
            !line.contains("transcript"),
            "{event}: transcriptPath leaked"
        );
        if let Some(args) = raw["toolCall"].get("args") {
            assert!(!line.contains(&args.to_string()), "{event}: args leaked");
        }
    }
}

/// R-1: only Claudesk's own session is forwarded. `CLAUDESK_AGY_SOCK` absent (the App, the IDE,
/// an outside terminal), empty, or naming another socket (the other identity) → no connection
/// at all; stdout and exit are unchanged. The positive control is the same payload, ours.
#[test]
fn the_ownership_filter_forwards_only_this_apps_own_session() {
    let ask = fixture("1.5.21", "ask-question.jsonl")
        .into_iter()
        .find(|r| event_of(r) == "PreToolUse")
        .unwrap();
    let control = run_ours("PreToolUse", &ask);
    assert!(
        control.line.is_some(),
        "positive control: ours is forwarded"
    );

    for (label, agy) in [
        ("absent", Env::Absent),
        ("empty", Env::Empty),
        (
            "another socket",
            Env::Path("/tmp/claudesk-other-identity/hook.sock".into()),
        ),
    ] {
        let r = run("PreToolUse", &ask.to_string(), agy, Env::Listener);
        assert_eq!(
            r.connections, 0,
            "CLAUDESK_AGY_SOCK {label}: must not connect"
        );
        assert_eq!(r.line, None);
        assert_eq!(r.stdout, ALLOW, "CLAUDESK_AGY_SOCK {label}: stdout");
        assert!(r.status.success(), "CLAUDESK_AGY_SOCK {label}: exit");
    }
    // And the command-side var missing (a hand-edited entry): nothing to compare, nothing sent.
    let r = run("PreToolUse", &ask.to_string(), Env::Listener, Env::Absent);
    assert_eq!(
        r.connections, 0,
        "CLAUDESK_HOOK_SOCK absent: must not connect"
    );
    assert_eq!(r.line, None);
    assert_eq!(r.stdout, ALLOW);
    assert!(r.status.success());
}

/// WP6 P1: hooks also fire inside `agy` subagents. Replaying the captured 1.5.22 subagent
/// sequence, exactly the root-conversation events are forwarded, so the subagent's mid-turn
/// `Stop{fullyIdle:true}` never reaches the dot.
#[test]
fn subagent_events_are_dropped_and_root_events_forwarded() {
    let lines = fixture("1.5.22", "subagent.jsonl");
    let mut forwarded_root = 0;
    let mut subagent_stops = 0;
    for raw in &lines {
        let event = event_of(raw);
        let is_root = raw["conversationId"] == raw["rootConversationId"];
        let r = run_ours(&event, raw);
        assert!(r.status.success(), "{event}: exit");
        assert_eq!(r.stdout, noop_for(&event), "{event}: stdout");
        assert_eq!(
            r.line.is_some(),
            is_root,
            "{event} (root={is_root}): forwarded iff root"
        );
        if is_root {
            forwarded_root += 1;
        } else if event == "Stop" {
            subagent_stops += 1;
        }
    }
    assert_eq!(forwarded_root, 8, "the main conversation's events");
    assert_eq!(subagent_stops, 1, "the fixture holds the subagent's Stop");
}

/// The exception: a SUBAGENT's `ask_question` pair is forwarded (a subagent waiting on the
/// operator must read blue), while the same subagent payload for another tool is not.
#[test]
fn a_subagents_ask_question_pair_is_still_forwarded() {
    let lines = fixture("1.5.22", "subagent.jsonl");
    for event in ["PreToolUse", "PostToolUse"] {
        let mut raw = lines
            .iter()
            .find(|r| event_of(r) == event && r["conversationId"] != r["rootConversationId"])
            .unwrap()
            .clone();
        let other_tool = run_ours(event, &raw);
        assert_eq!(
            other_tool.line, None,
            "{event}(run_command) from a subagent: dropped"
        );

        raw["toolCall"]["name"] = "ask_question".into();
        let ask = run_ours(event, &raw);
        let line = ask
            .line
            .unwrap_or_else(|| panic!("{event}(ask_question) from a subagent: forwarded"));
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["tool_name"], "ask_question");
        assert_eq!(v["session_id"], raw["conversationId"]);
    }
}

/// 1.5.22 added `result` (the tool's OUTPUT) to `PostToolUse`. Made a root event so the filter
/// lets it through, its line carries no `result` and none of the output text.
#[test]
fn a_post_tool_use_result_never_reaches_the_line() {
    let mut raw = fixture("1.5.22", "subagent.jsonl")
        .into_iter()
        .find(|r| event_of(r) == "PostToolUse")
        .unwrap();
    let result = raw["result"].as_str().unwrap().to_string();
    assert!(
        result.contains("sub-ok"),
        "the fixture carries the tool output"
    );
    raw["rootConversationId"] = raw["conversationId"].clone();
    let line = run_ours("PostToolUse", &raw)
        .line
        .expect("a root event is forwarded");
    assert!(!line.contains("result"), "the key never crosses");
    assert!(!line.contains("sub-ok"), "nor the output text");
}

/// The stdout no-op is per event and holds on EVERY path, including the degraded ones; the exit
/// is 0 and fast on each. A dead socket, malformed or empty stdin, or a missing socket var
/// must never change what `agy` reads.
#[test]
fn stdout_is_the_per_event_noop_on_every_path() {
    let stop = fixture("1.5.21", "plain-turn.jsonl")
        .into_iter()
        .find(|r| event_of(r) == "Stop")
        .unwrap()
        .to_string();
    let dead = tempfile::TempDir::new().unwrap();
    let dead_sock = dead
        .path()
        .join("nobody-listens.sock")
        .display()
        .to_string();
    for arg in [
        "PreToolUse",
        "PostToolUse",
        "PreInvocation",
        "Stop",
        "SessionStart",
        "",
    ] {
        let paths: [(&str, String, Env, Env); 5] = [
            ("happy", stop.clone(), Env::Listener, Env::Listener),
            (
                "dead socket",
                stop.clone(),
                Env::Path(dead_sock.clone()),
                Env::Path(dead_sock.clone()),
            ),
            (
                "malformed stdin",
                "{not json".into(),
                Env::Listener,
                Env::Listener,
            ),
            ("empty stdin", String::new(), Env::Listener, Env::Listener),
            ("no socket vars", stop.clone(), Env::Absent, Env::Absent),
        ];
        for (label, payload, agy, hook) in paths {
            let r = run(arg, &payload, agy, hook);
            assert_eq!(r.stdout, noop_for(arg), "argv {arg:?}, {label}: stdout");
            assert!(
                r.status.success(),
                "argv {arg:?}, {label}: exit {:?}",
                r.status
            );
            assert!(
                r.elapsed < Duration::from_secs(1),
                "argv {arg:?}, {label}: took {:?}",
                r.elapsed
            );
        }
    }
}

/// Claudesk's own event that cannot reach the listener leaves the CC hook's write-failed trace
/// in the socket's dir (the per-identity `status-channel.log`), tagged `agent=agy`. A foreign
/// session leaves nothing.
#[test]
fn a_dead_socket_leaves_the_write_failed_trace_for_our_session_only() {
    let stop = fixture("1.5.21", "plain-turn.jsonl")
        .into_iter()
        .find(|r| event_of(r) == "Stop")
        .unwrap()
        .to_string();
    let dir = tempfile::TempDir::new().unwrap();
    let sock = dir.path().join("hook.sock").display().to_string();
    let log = dir.path().join("status-channel.log");

    let foreign = run("Stop", &stop, Env::Absent, Env::Path(sock.clone()));
    assert!(foreign.status.success());
    assert!(!log.exists(), "a foreign session writes no trace");

    let ours = run("Stop", &stop, Env::Path(sock.clone()), Env::Path(sock));
    assert!(ours.status.success());
    let trace = std::fs::read_to_string(&log).expect("our session leaves a trace");
    assert!(
        trace.contains(
            "- HOOK write-failed agent=agy event=Stop cwd=/tmp/claudesk-scratch/scratch-a"
        ),
        "trace: {trace}"
    );
    // Privacy: the trace is the instrument that rebuilds dot timelines, and it is as public as
    // the line: never the prompt, nor the conversation id beyond what the line itself carries.
    let raw: serde_json::Value = serde_json::from_str(&stop).unwrap();
    let prompt = raw["lastUserInput"].as_str().unwrap();
    assert!(!prompt.is_empty(), "the fixture carries a prompt to leak");
    assert!(
        !trace.contains(prompt),
        "the trace never carries the prompt"
    );
    assert!(!trace.contains("transcript"), "nor the transcript path");
}

/// Who the held-stdin runs are: Claudesk's own session, and a FOREIGN one (no
/// `CLAUDESK_AGY_SOCK`: the Antigravity App, an outside terminal). The bound must hold for both,
/// because the hooks file is global: an alarm armed only for "ours" would leave every other `agy`
/// session on the Mac free to hang and be denied (WP6 Phase 2 re-verify #3, escape M1).
const IDENTITIES: [(&str, Option<&str>); 2] = [
    ("ours", Some("/tmp/claudesk-unused.sock")),
    ("foreign", None),
];

/// Spawn `program args…` with stdin held open (never written, never closed) and stdout piped;
/// return the child, the held stdin and a thread reading stdout to EOF (with when EOF came).
fn spawn_held(
    program: &str,
    args: &[&str],
    agy_sock: Option<&str>,
) -> (
    Child,
    std::process::ChildStdin,
    thread::JoinHandle<(String, Duration)>,
) {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("CLAUDESK_HOOK_SOCK", "/tmp/claudesk-unused.sock")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    match agy_sock {
        Some(sock) => cmd.env("CLAUDESK_AGY_SOCK", sock),
        None => cmd.env_remove("CLAUDESK_AGY_SOCK"),
    };
    let mut child = cmd.spawn().unwrap();
    let held = child.stdin.take().unwrap();
    let mut out = child.stdout.take().unwrap();
    let start = Instant::now();
    let reader = thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        (s, start.elapsed())
    });
    (child, held, reader)
}

/// THE R-9 CONTRACT. With stdin never closed (a payload that never finishes, or a wedged
/// writer), the no-op is already on stdout (printed before the read), and the script ends on its
/// own within the `alarm` bound, killed by SIGALRM: for our session AND a foreign one.
#[test]
fn print_first_and_the_alarm_bounds_a_stdin_that_never_closes() {
    let script = script().display().to_string();
    for (who, agy_sock) in IDENTITIES {
        let (mut child, held, reader) =
            spawn_held("/usr/bin/perl", &[script.as_str(), "PreToolUse"], agy_sock);
        // The script closes its stdout right after the print, so EOF arrives long before the alarm.
        let (stdout, at) = reader.join().unwrap();
        assert_eq!(
            stdout, ALLOW,
            "{who}: allow is printed before stdin is read"
        );
        assert!(
            at < Duration::from_millis(800),
            "{who}: stdout closed early, at {at:?}"
        );
        let status = wait_bounded(&mut child, Duration::from_millis(2500))
            .unwrap_or_else(|| panic!("{who}: the alarm must end the script, stdin still open"));
        assert_eq!(
            status.signal(),
            Some(SIGALRM),
            "{who}: ended by the alarm: {status:?}"
        );
        drop(held);
    }
}

/// The same contract through the REGISTERED command form (`sh -c '… || true'`, as `agy` runs
/// it): with stdin never closed, `agy` sees `allow` and exit 0 within the bound, for our session
/// and a foreign one.
#[test]
fn the_registered_form_turns_the_alarm_into_exit_0_with_allow() {
    let command = format!(
        "CLAUDESK_HOOK_SOCK='/tmp/claudesk-unused.sock' /usr/bin/perl '{}' PreToolUse || true",
        script().display()
    );
    for (who, agy_sock) in IDENTITIES {
        let (mut child, held, reader) = spawn_held("/bin/sh", &["-c", &command], agy_sock);
        let status = wait_bounded(&mut child, Duration::from_millis(2500))
            .unwrap_or_else(|| panic!("{who}: the registered form must end within the bound"));
        assert!(
            status.success(),
            "{who}: `|| true` makes it exit 0: {status:?}"
        );
        assert_eq!(reader.join().unwrap().0, ALLOW, "{who}: stdout");
        drop(held);
    }
}

/// An "ignore" disposition for SIGALRM survives fork + exec, so a parent that ignores it (an
/// `agy`, or a shell with `trap '' ALRM`) would silently disable the bound. The script resets it
/// to DEFAULT first; without that line this run hangs past the window (WP6 Phase 2 re-verify #3).
#[test]
fn an_inherited_ignored_sigalrm_does_not_disable_the_bound() {
    let command = format!(
        "trap '' ALRM; exec /usr/bin/perl '{}' PreToolUse",
        script().display()
    );
    let (mut child, held, reader) = spawn_held(
        "/bin/sh",
        &["-c", &command],
        Some("/tmp/claudesk-unused.sock"),
    );
    let status = wait_bounded(&mut child, Duration::from_millis(2500))
        .expect("an inherited SIG_IGN must not disable the alarm");
    assert_eq!(
        status.signal(),
        Some(SIGALRM),
        "ended by the alarm: {status:?}"
    );
    assert_eq!(reader.join().unwrap().0, ALLOW);
    drop(held);
}

/// A static backstop for the R-9 bound: the first executable statements are the SIGALRM
/// `DEFAULT` reset and ONE `alarm(1)` (so nothing, now or added later, runs outside the bound),
/// never disarmed or re-armed (any second use of the WORD `alarm`, in any spelling, fails it), and
/// no other signal or timer machinery (`SIG` beyond that one reset, `POSIX`, `sigtrap`, `ualarm`,
/// `setitimer`: they share the one timer or defer the default action). Comments are stripped
/// first, so the header's own mentions cannot satisfy or trip it.
///
/// ⚠️ It is NOT the authority. A source guard can be fooled (its comment stripper cuts a line at
/// `$#ARGV` or an `s###`), and the first two versions missed real escapes (`alarm 0;`, then
/// `Time::HiRes::ualarm`/`setitimer`: WP6 Phase 2 re-verifies). The BEHAVIORAL authorities are
/// the held-stdin tests above and `a_wedged_socket_write_is_cut_off_by_the_alarm`, which catch an
/// escape by its effect. What only this guard pins: the alarm is exactly 1 s (a stretch to 2 s
/// still fits the behavioral 2.5 s window).
#[test]
fn the_alarm_is_armed_once_before_every_wait_and_never_disarmed() {
    let src = std::fs::read_to_string(script()).unwrap();
    let code: String = src
        .lines()
        .map(|l| match l.find('#') {
            // The script has no `#` inside a string before a code token on any line that matters;
            // whole-line and trailing comments are what this strips.
            Some(i) if !l[..i].contains('\'') && !l[..i].contains('"') => &l[..i],
            _ => l,
        })
        .collect::<Vec<_>>()
        .join("\n");
    // The bound comes FIRST: after the `use` pragmas, the first code is the reset and the alarm.
    const START: &str = "$SIG{ALRM} = 'DEFAULT';\nalarm(1);";
    let after_pragmas = code
        .rfind("use warnings;")
        .map(|i| i + "use warnings;".len())
        .expect("the script keeps `use warnings;`");
    assert!(
        code[after_pragmas..].trim_start().starts_with(START),
        "the first statements are the DEFAULT reset and `alarm(1);`"
    );
    // ⚠️ Match the WORD, never one spelling. The first version matched `alarm(` and
    // `$SIG{ALRM}` and missed `alarm 0;` (perldoc's own idiom), `alarm (0);`, `alarm 5;`,
    // `$SIG{'ALRM'}` and `$SIG{ ALRM }`: every one a real escape (WP6 Phase 2 re-verify).
    let word = |w: &str| regex::Regex::new(&format!(r"\b{w}\b")).unwrap();
    assert_eq!(
        word("alarm").find_iter(&code).count(),
        1,
        "the word `alarm` once in code: never a disarm or re-arm, in any spelling"
    );
    // The one allowed `SIG` is the reset; with it removed, no signal or timer word remains.
    assert_eq!(code.matches(START).count(), 1, "one reset + alarm");
    let rest = code.replacen(START, "", 1);
    for banned in [
        "SIG",
        "POSIX",
        "sigaction",
        "sigprocmask",
        "sigtrap",
        "ualarm",
        "setitimer",
        "ITIMER_REAL",
    ] {
        assert!(
            !word(banned).is_match(&rest),
            "no `{banned}`: SIGALRM keeps its default action"
        );
    }
}

/// THE R-9 CONTRACT at the socket step, by its EFFECT. A payload whose `cwd` is ~300 KB makes the
/// forwarded line far larger than the AF_UNIX send buffer, and a listener that accepts and never
/// reads then wedges the script's `print $sock` (WP6 Phase 2 verify-self found this; a plain
/// never-reading listener does NOT wedge, because one small line fits the buffer). The alarm must
/// still kill the script at ~1 s, for EVERY registered event (an alarm armed only for
/// `PreToolUse` would leave `Stop` hanging), with the no-op already on stdout. So any edit that
/// disarms, re-arms or narrows the bound fails here, in whatever spelling, and so does a stretch
/// past the 2.5 s window (a stretch below it is pinned by the static guard's exact `alarm(1);`).
#[test]
fn a_wedged_socket_write_is_cut_off_by_the_alarm() {
    let base = fixture("1.5.21", "ask-question.jsonl");
    for arg in ["PreToolUse", "PostToolUse", "PreInvocation", "Stop"] {
        let mut raw = base.iter().find(|r| event_of(r) == arg).unwrap().clone();
        raw["cwd"] = format!("/tmp/{}", "w".repeat(300_000)).into();

        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        // Accept and HOLD the connection without reading, until the test is done with it.
        let (release, held_until) = std::sync::mpsc::channel::<()>();
        let holder = thread::spawn(move || {
            let held = listener.accept().ok();
            let _ = held_until.recv_timeout(Duration::from_secs(10));
            drop(held);
        });

        let mut child = Command::new("/usr/bin/perl")
            .arg(script())
            .arg(arg)
            .env("CLAUDESK_AGY_SOCK", &sock)
            .env("CLAUDESK_HOOK_SOCK", &sock)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(raw.to_string().as_bytes()).unwrap();
        drop(stdin);
        let mut out = child.stdout.take().unwrap();
        let reader = thread::spawn(move || {
            let mut s = String::new();
            let _ = out.read_to_string(&mut s);
            s
        });
        let start = Instant::now();
        let status = wait_bounded(&mut child, Duration::from_millis(2500)).unwrap_or_else(|| {
            panic!("{arg}: the wedged socket write was not cut off within the bound")
        });
        let took = start.elapsed();
        assert_eq!(
            status.signal(),
            Some(SIGALRM),
            "{arg}: ended by the alarm, not by finishing the write: {status:?} after {took:?}"
        );
        assert_eq!(reader.join().unwrap(), noop_for(arg), "{arg}: stdout");
        let _ = release.send(());
        holder.join().unwrap();
    }
}
