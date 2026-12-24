//! The one harness that runs the REAL bundled `agy` hook script and reads what it writes to a real
//! socket. Test-only: `#[cfg(test)]` in `lib.rs` (the `status_broadcaster` replay) and included by
//! path from `tests/agy_hook_pl_output.rs`, so it uses nothing from the crate. It replaced a second,
//! simpler copy that lacked the closed-peer handling below.
//!
//! ⚠️ [`run`] drives a copy whose ONLY difference is a longer `alarm`. The shipped `alarm(1)` is a
//! wall-clock bound, and on a loaded machine `require JSON::PP` alone can outlast it: the script then
//! dies by SIGALRM, correctly, and a test about FORWARDING goes red (the flake of 2026-12-19). What
//! the bound itself does is tested on the shipped script, in `tests/agy_hook_pl_output.rs`.

use std::io::{BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

/// The shipped script.
pub fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/claudesk-agy-hook.pl")
}

/// The shipped script's text with its one `alarm(1);` statement made `alarm(60);`.
pub fn patient_text() -> String {
    let src = std::fs::read_to_string(script()).unwrap();
    assert_eq!(
        src.matches("\nalarm(1);\n").count(),
        1,
        "the script's one bound"
    );
    src.replacen("\nalarm(1);\n", "\nalarm(60);\n", 1)
}

/// [`patient_text`] on disk, written once per test process.
pub fn patient_script() -> &'static Path {
    static FILE: OnceLock<(tempfile::TempDir, PathBuf)> = OnceLock::new();
    &FILE
        .get_or_init(|| {
            let dir = tempfile::TempDir::new().unwrap();
            let path = dir.path().join("claudesk-agy-hook.pl");
            std::fs::write(&path, patient_text()).unwrap();
            (dir, path)
        })
        .1
}

/// What a socket env var is set to for one run. `Absent` REMOVES the var: a test run from
/// inside a Claudesk `agy` workspace would otherwise inherit `CLAUDESK_AGY_SOCK`.
#[derive(Clone)]
pub enum Env {
    Absent,
    Empty,
    Listener,
    Path(String),
}

pub struct Run {
    pub status: ExitStatus,
    pub stdout: String,
    pub line: Option<String>,
    /// Every connection the script made (0 or 1 for a correct script).
    pub connections: usize,
    /// The names of the files the run left in its working directory (a fresh, empty one).
    pub cwd_files: Vec<String>,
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
pub fn run(arg: &str, payload: &str, agy_sock: Env, hook_sock: Env) -> Run {
    let listener = Listener::start();
    let mut cmd = Command::new("/usr/bin/perl");
    let cwd = tempfile::TempDir::new().unwrap();
    cmd.arg(patient_script())
        .arg(arg)
        .current_dir(cwd.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    set_env(&mut cmd, "CLAUDESK_AGY_SOCK", &agy_sock, &listener.sock());
    set_env(&mut cmd, "CLAUDESK_HOOK_SOCK", &hook_sock, &listener.sock());
    let mut child = cmd.spawn().expect("spawn perl");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().expect("the hook exits");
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
        cwd_files: std::fs::read_dir(cwd.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
    }
}

/// [`run`] as Claudesk's own session: both vars name the listener.
pub fn run_ours(arg: &str, payload: &serde_json::Value) -> Run {
    run(arg, &payload.to_string(), Env::Listener, Env::Listener)
}
