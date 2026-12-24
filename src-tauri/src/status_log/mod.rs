//! M6 WP1 — file-based status-channel telemetry (the stuck-`Running` dot probe).
//!
//! The status path (`hook_socket` → `status_broadcaster::drain_loop` → `app.emit`)
//! today logs ONLY on the error path (`eprintln!`), and the installed/prod `.app` is
//! launchd-launched with **no visible stderr** — so the prior stuck-dot investigation
//! hit a no-logs wall. This module adds a best-effort append-mode file log under the
//! per-identity `app_data_dir()` (the same dir as `settings.json` + `hook.sock`, so it
//! is automatically `com.claudesk.app/` vs `com.claudesk.app.dev/` isolated) that is
//! **readable from the launchd-launched `.app`**.
//!
//! ## What it captures (the learning objective)
//! Per drained status event: event name + raw `cwd` + whether it mapped to a state
//! ([`event_to_state`](crate::status_broadcaster::event_to_state)) + whether its `cwd`
//! resolved to a registered workspace (id or `None`) + the final emitted/dropped
//! outcome. Plus the registry register/deregister canonical keys. Logging
//! `event_to_state` and `resolve_cwd` **separately** is the whole point: it
//! distinguishes a never-mapped non-lifecycle event from a `Stop` that arrived but
//! whose `cwd` matched no open workspace (the prime cwd-normalization-miss suspect).
//!
//! ## Discipline (mirrors the never-block-CC posture of the Perl hook)
//! - **Best-effort:** an IO failure (unwritable dir, full disk) is swallowed-and-
//!   continued — it NEVER panics and NEVER propagates into the drain loop. A probe
//!   that can break the status path is worse than no probe.
//! - **Append-mode:** one line per event, opened-and-closed per write (no held handle
//!   to leak across the drain thread's lifetime; the volume is one line per CC turn,
//!   not a hot loop).
//! - **Concurrency-safe:** each log has more than one writer thread (the status log: the
//!   drain thread, the register/deregister commands, the hook-listener thread and
//!   `channel_problems::report`; the supervisor activity record: an
//!   `async` command on runtime workers). So each line goes out as ONE `write_all`, and
//!   rotation + write run under the process-wide [`APPEND_LOCK`]. A torn line would merge
//!   two records into one that readers silently drop.
//! - **KEPT as a standing prod diagnostic, size-capped** (debt-paydown D3, 2026-06-30).
//!   The earlier note here predicted WP2 would demote this to debug-only; the operator
//!   instead chose to KEEP it in prod (it's the channel that self-confirms a future
//!   status bug) but BOUND its growth so it can't grow forever. Before each append, if
//!   the live file exceeds [`MAX_LOG_BYTES`] it is rotated (`status-channel.log` →
//!   `status-channel.log.1`, replacing any prior `.1`) and a fresh live file started, so
//!   on-disk usage stays bounded to ~2× the cap (one live + one rotated generation). The
//!   rotation is itself best-effort — a rotate failure falls through to a normal append
//!   (a too-large log beats a broken status path).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Basename of the status-channel log within the app-data directory.
pub const STATUS_LOG_FILE: &str = "status-channel.log";

/// Size cap (bytes) for the live status log before it rotates (D3 keep+cap). 5 MiB —
/// generous for the one-line-per-CC-turn volume (tens of thousands of events), small
/// enough that the worst case (live + one rotated generation) stays ~10 MiB on disk.
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Serializes every append (rotation + write) across ALL `StatusLog` instances in the
/// process. One lock for both logs is enough: the volume is about one line per CC turn
/// event, and dev and prod are separate processes writing separate data dirs.
static APPEND_LOCK: Mutex<()> = Mutex::new(());

/// A best-effort append-mode logger bound to a resolved log path. Constructed once at
/// drain-thread start from the `AppHandle`'s `app_data_dir()`; cloned cheaply (it is
/// just a `PathBuf`) into any call site that needs to log.
#[derive(Debug, Clone)]
pub struct StatusLog {
    path: PathBuf,
}

impl StatusLog {
    /// Bind the logger to `<data_dir>/status-channel.log`. Does no IO — the file is
    /// created lazily on the first [`write_line`](Self::write_line) (append + create).
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(STATUS_LOG_FILE),
        }
    }

    /// Bind the same best-effort, size-capped append discipline to an arbitrary log path.
    /// The supervisor activity record (`supervisor_activity`) reuses this rather than growing
    /// a second rotation scheme. The rotated generation is always `<path>.1`.
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// The resolved log-file path (for documenting it to the operator).
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The rotated-generation path (`<live>.1`) — the single prior generation kept after
    /// a size-cap rotation.
    pub fn rotated_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".1");
        self.path.with_file_name(name)
    }

    /// Append one already-formatted line (a trailing newline is added). **Best-effort:**
    /// any IO error is swallowed — never panics, never propagates. The drain loop must
    /// not be slowed or broken by a logging failure.
    pub fn write_line(&self, line: &str) {
        // Open-append-close per write: low volume (one line per CC lifecycle event),
        // and not holding a handle keeps the failure surface to this one call.
        let _ = self.append(line);
    }

    /// [`write_line`](Self::write_line) without the swallow, for a caller that reports a
    /// failed append rather than ignoring it (the supervisor record's IPC command).
    pub fn try_write_line(&self, line: &str) -> std::io::Result<()> {
        self.append(line)
    }

    /// The fallible inner write, kept separate so the swallow happens in exactly one
    /// place ([`write_line`](Self::write_line)) and the formatting/IO is unit-testable
    /// against a real (temp) path.
    fn append(&self, line: &str) -> std::io::Result<()> {
        self.append_with_cap(line, MAX_LOG_BYTES)
    }

    /// [`append`](Self::append) with an injectable rotation cap, so the concurrent-rotation
    /// test can rotate often without writing 5 MiB.
    fn append_with_cap(&self, line: &str, cap_bytes: u64) -> std::io::Result<()> {
        // ⚠️ Held across the rotate AND the write. Without it, two appenders that both see an
        // oversized file both rename: the second rename moves the fresh live file (holding
        // the first appender's line) over the generation just rotated, discarding it.
        // A poisoned lock still guards the file, and logging must not stop on a panic
        // elsewhere, so the poison is ignored.
        let _guard = APPEND_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        // Size-cap (D3 keep+cap): rotate BEFORE the append if the live file is already
        // at/over the cap, so the file we open is fresh (or under-cap) and growth stays
        // bounded to ~one cap per generation. Rotation is best-effort — a failure here
        // falls through to a normal append (a too-large log beats a dropped status line).
        self.rotate_at(cap_bytes);
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        // ⚠️ ONE write of the whole line. `writeln!` writes the body and the `\n` as separate
        // syscalls, and `O_APPEND` makes only each single write atomic, so a concurrent
        // writer could land between them and merge two records into one unparseable line.
        f.write_all(format!("{line}\n").as_bytes())
    }

    /// If the live log is at/over `cap_bytes`, move it to the single rotated generation
    /// (`<live>.1`), replacing any prior one, so the next append starts a fresh live file.
    /// Best-effort: a stat or rename failure is swallowed (the caller's append then just
    /// grows the existing file — never a panic, never a dropped event). The cap is
    /// injectable so tests drive a tiny one rather than writing 5 MiB. `>=` so a file
    /// exactly at the cap rotates. A missing/unstattable live file is a no-op.
    ///
    /// ⚠️ Not synchronized on its own: callers other than tests go through
    /// [`append_with_cap`](Self::append_with_cap), which holds [`APPEND_LOCK`].
    fn rotate_at(&self, cap_bytes: u64) {
        let oversized = std::fs::metadata(&self.path)
            .map(|m| m.len() >= cap_bytes)
            .unwrap_or(false);
        if oversized {
            // `rename` replaces an existing `.1` atomically on the same volume; a failure
            // (e.g. a transient lock) is swallowed — the append below still proceeds.
            let _ = std::fs::rename(&self.path, self.rotated_path());
        }
    }
}

/// Format one drained-event telemetry line. Pure (no IO) so it unit-tests directly.
///
/// Shape (single line, pipe-delimited, greppable):
/// `<ts_ms> STATUS event=<name> cwd=<raw> mapped=<state|none> resolved=<id|none> outcome=<emitted|dropped>`
///
/// - `mapped` is the [`event_to_state`](crate::status_broadcaster::event_to_state)
///   result rendered (`running`/`idle`/`awaiting_input`/`background_work`) or `none`
///   (non-lifecycle /
///   informational notification).
/// - `resolved` is the workspace id the `cwd` matched, or `none` (no open workspace —
///   the cwd-miss case).
/// - `outcome` is `emitted` iff BOTH mapped AND resolved are present (the event would
///   produce a `WorkspaceStatusUpdate`); otherwise `dropped`.
///
/// `ts_ms` is the hook-side send time when present (telemetry only), else `-`.
pub fn format_event_line(
    ts_ms: Option<u64>,
    event_name: &str,
    raw_cwd: &str,
    mapped_state: Option<&str>,
    resolved_id: Option<&str>,
) -> String {
    let ts = ts_ms
        .map(|t| t.to_string())
        .unwrap_or_else(|| "-".to_string());
    let mapped = mapped_state.unwrap_or("none");
    let resolved = resolved_id.unwrap_or("none");
    let outcome = if mapped_state.is_some() && resolved_id.is_some() {
        "emitted"
    } else {
        "dropped"
    };
    format!(
        "{ts} STATUS event={event_name} cwd={raw_cwd} mapped={mapped} resolved={resolved} outcome={outcome}"
    )
}

/// The optional tail appended to a [`format_event_line`] line (M16.5 WP1). Pure.
///
/// - On `Stop`: ` bg=<count> bg_types=<t1,t2|->` (the outstanding background tasks, types
///   only; a missing count reads as 0).
/// - Otherwise the empty string, so every other line stays byte-identical to before.
pub fn format_event_detail(
    event_name: &str,
    bg_count: Option<u64>,
    bg_types: Option<&[String]>,
) -> String {
    if event_name != "Stop" {
        return String::new();
    }
    let types = match bg_types {
        Some(t) if !t.is_empty() => t.join(","),
        _ => "-".to_string(),
    };
    format!(" bg={} bg_types={types}", bg_count.unwrap_or(0))
}

/// M19 WP6 — the agent tail of a STATUS line: ` agent=<tag>` for a line that carries an agent tag
/// (an `agy` hook line), the empty string for an untagged one (every CC line), so a CC line stays
/// byte-identical. Pure.
pub fn format_agent_detail(agent_tag: Option<&str>) -> String {
    agent_tag.map_or_else(String::new, |tag| format!(" agent={tag}"))
}

/// M19 WP6 — the `Stop` tail for an agent whose turn end carries `fully_idle` instead of CC's
/// background-task count: ` fully_idle=<true|false|->` (`-` when the line has none, which reads
/// as Idle). The empty string off `Stop`. Pure.
pub fn format_fully_idle_detail(event_name: &str, fully_idle: Option<bool>) -> String {
    if event_name != "Stop" {
        return String::new();
    }
    let value = fully_idle.map_or_else(|| "-".to_string(), |v| v.to_string());
    format!(" fully_idle={value}")
}

/// Format one registry-mutation telemetry line (register / deregister). Pure.
///
/// Shape: `<ts_ms> REGISTRY op=<register|deregister> id=<workspace_id|-> raw=<path> key=<canonical_key>[ agent=<wire>]`
///
/// M19 WP6: a register line carries the registered agent, because routing is agent-matched
/// (WP5): `STATUS … resolved=none` then has three causes (no workspace, a cwd miss, an agent
/// mismatch), and only the agent on the register line tells the third apart. A deregister has
/// none to print.
///
/// The `key` is the canonicalized registry key — surfacing it on the register side
/// (and the resolve side via [`format_event_line`]'s `resolved`) makes a
/// canonicalization divergence in the launchd environment visible: a `register` key
/// that doesn't match a later `Stop`'s `cwd` is the cwd-match-miss smoking gun.
///
/// `ts_ms` is the wall-clock time of the mutation. It was `-` until 2026-11-27, which hid
/// WHEN a deregister happened: a backlog of `STATUS` lines (stamped with the hook's SEND
/// time) drained after a quit's deregisters read as a routing failure an hour earlier.
pub fn format_registry_line(
    ts_ms: i64,
    op: &str,
    workspace_id: Option<&str>,
    raw_path: &str,
    key: &str,
    agent: Option<&str>,
) -> String {
    let id = workspace_id.unwrap_or("-");
    let agent = agent.map_or_else(String::new, |a| format!(" agent={a}"));
    format!("{ts_ms} REGISTRY op={op} id={id} raw={raw_path} key={key}{agent}")
}

/// Which limit ended a hook connection (`hook_socket`'s `Limits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HooksockLimit {
    /// Silent for `HOOK_READ_TIMEOUT`.
    Idle,
    /// A forwarded channel still open `HOOK_FORWARDED_IDLE` after its line.
    Forwarded,
    /// Open for `HOOK_CONNECTION_CAP`, whatever it sent.
    Total,
}

/// Format the line the hook listener writes when it closes a connection at one of its limits.
/// Pure.
///
/// Shape: `<ts_ms> HOOKSOCK read-timeout limit=<idle|forwarded|total> peer_pid=<pid|?>
/// peer=<name|?> lines=<n> idle_ms=<ms>` (one line)
///
/// `peer` is the client process name: `perl` for a local hook, `ssh` for a channel forwarded
/// from a remote host. `lines` is how many non-blank lines were RECEIVED on that connection,
/// counting any that failed to parse (a forwarded hook that sent its line but never closed
/// shows `lines=1`).
pub fn format_hooksock_timeout_line(
    ts_ms: i64,
    limit: HooksockLimit,
    peer_pid: Option<i32>,
    peer_name: Option<&str>,
    lines: u64,
    idle_ms: u128,
) -> String {
    let limit = match limit {
        HooksockLimit::Idle => "idle",
        HooksockLimit::Forwarded => "forwarded",
        HooksockLimit::Total => "total",
    };
    let pid = peer_pid.map_or_else(|| "?".to_string(), |p| p.to_string());
    let name = match peer_name {
        Some(n) if !n.is_empty() => n,
        _ => "?",
    };
    format!(
        "{ts_ms} HOOKSOCK read-timeout limit={limit} peer_pid={pid} peer={name} lines={lines} idle_ms={idle_ms}"
    )
}

/// Format the line for a failure that leaves the status dots dark
/// ([`crate::channel_problems::report`]). Pure; one line whatever `problem` holds.
///
/// Shape: `<ts_ms> CHANNEL problem=<words>`
pub fn format_channel_problem_line(ts_ms: i64, problem: &str) -> String {
    let words = problem.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{ts_ms} CHANNEL problem={words}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn format_event_detail_on_stop_carries_count_and_types() {
        let types = vec!["shell".to_string(), "monitor".to_string()];
        assert_eq!(
            format_event_detail("Stop", Some(2), Some(&types)),
            " bg=2 bg_types=shell,monitor"
        );
        // Nothing outstanding, or a degraded payload with no count: `bg=0 bg_types=-`.
        assert_eq!(
            format_event_detail("Stop", Some(0), Some(&[])),
            " bg=0 bg_types=-"
        );
        assert_eq!(format_event_detail("Stop", None, None), " bg=0 bg_types=-");
    }

    #[test]
    fn format_event_detail_is_empty_off_stop_without_keys() {
        // Every non-Stop line must stay byte-identical to the pre-M16.5 format.
        for name in [
            "UserPromptSubmit",
            "Notification",
            "PostToolUse",
            "PreToolUse",
        ] {
            assert_eq!(format_event_detail(name, Some(3), None), "", "{name}");
        }
    }

    #[test]
    fn format_event_line_emitted_when_mapped_and_resolved() {
        let line = format_event_line(
            Some(1_718_000_000_000),
            "Stop",
            "/Users/x/proj",
            Some("idle"),
            Some("ws-1"),
        );
        assert_eq!(
            line,
            "1718000000000 STATUS event=Stop cwd=/Users/x/proj mapped=idle resolved=ws-1 outcome=emitted"
        );
    }

    #[test]
    fn format_event_line_dropped_on_cwd_miss() {
        // The prime suspect: a Stop arrived + mapped to idle, but its cwd resolved to
        // NO open workspace → dropped. This is the line WP2 needs to see.
        let line = format_event_line(None, "Stop", "/launchd/cwd", Some("idle"), None);
        assert_eq!(
            line,
            "- STATUS event=Stop cwd=/launchd/cwd mapped=idle resolved=none outcome=dropped"
        );
    }

    #[test]
    fn format_event_line_dropped_on_unmapped_event() {
        // A non-lifecycle event (or an informational notification) never maps to a
        // state → dropped, distinct from the cwd-miss case above by `mapped=none`.
        let line = format_event_line(None, "PreToolUse", "/p", None, Some("ws-1"));
        assert_eq!(
            line,
            "- STATUS event=PreToolUse cwd=/p mapped=none resolved=ws-1 outcome=dropped"
        );
    }

    #[test]
    fn format_registry_line_register_and_deregister() {
        assert_eq!(
            format_registry_line(
                1_795_791_069_425,
                "register",
                Some("ws-1"),
                "/raw/path",
                "/canon/path",
                Some("agy")
            ),
            "1795791069425 REGISTRY op=register id=ws-1 raw=/raw/path key=/canon/path agent=agy"
        );
        assert_eq!(
            format_registry_line(7, "deregister", None, "/raw/path", "/canon/path", None),
            "7 REGISTRY op=deregister id=- raw=/raw/path key=/canon/path"
        );
    }

    #[test]
    /// M19 WP6 — the agent and `fully_idle` tails: present only when the line carries them, so
    /// an untagged CC line gains nothing.
    fn agent_and_fully_idle_details() {
        assert_eq!(format_agent_detail(None), "");
        assert_eq!(format_agent_detail(Some("agy")), " agent=agy");
        assert_eq!(
            format_fully_idle_detail("Stop", Some(false)),
            " fully_idle=false"
        );
        assert_eq!(
            format_fully_idle_detail("Stop", Some(true)),
            " fully_idle=true"
        );
        assert_eq!(format_fully_idle_detail("Stop", None), " fully_idle=-");
        assert_eq!(format_fully_idle_detail("PreInvocation", Some(true)), "");
    }

    #[test]
    fn format_hooksock_timeout_line_names_the_peer_or_marks_it_unknown() {
        assert_eq!(
            format_hooksock_timeout_line(
                5,
                HooksockLimit::Forwarded,
                Some(4242),
                Some("ssh"),
                1,
                250
            ),
            "5 HOOKSOCK read-timeout limit=forwarded peer_pid=4242 peer=ssh lines=1 idle_ms=250"
        );
        // An unreadable peer (no pid, or an empty name) is `?`, never an empty field.
        assert_eq!(
            format_hooksock_timeout_line(5, HooksockLimit::Idle, None, Some(""), 0, 2000),
            "5 HOOKSOCK read-timeout limit=idle peer_pid=? peer=? lines=0 idle_ms=2000"
        );
    }

    #[test]
    fn rotated_path_is_path_generic_and_keeps_the_status_log_name() {
        // `at` generalized the rotated name to `<live>.1`; the status log's own `.1` name
        // must be unchanged by that.
        let dir = TempDir::new().unwrap();
        assert_eq!(
            StatusLog::new(dir.path()).rotated_path(),
            dir.path().join("status-channel.log.1")
        );
        let other = StatusLog::at(dir.path().join("other.log"));
        assert_eq!(other.rotated_path(), dir.path().join("other.log.1"));
    }

    #[test]
    fn write_line_appends_and_creates() {
        let dir = TempDir::new().unwrap();
        let log = StatusLog::new(dir.path());
        assert_eq!(log.path(), dir.path().join(STATUS_LOG_FILE));
        // File does not exist until the first write.
        assert!(!log.path().exists());

        log.write_line("line one");
        log.write_line("line two");

        let contents = std::fs::read_to_string(log.path()).unwrap();
        assert_eq!(contents, "line one\nline two\n");
    }

    #[test]
    fn rotate_at_is_a_noop_below_the_cap() {
        let dir = TempDir::new().unwrap();
        let log = StatusLog::new(dir.path());
        log.write_line("small"); // "small\n" = 6 bytes
                                 // Cap well above the current size → no rotation, live file untouched, no .1.
        log.rotate_at(1000);
        assert!(log.path().exists());
        assert!(!log.rotated_path().exists());
        assert_eq!(std::fs::read_to_string(log.path()).unwrap(), "small\n");
    }

    #[test]
    fn rotate_at_moves_live_to_rotated_when_at_or_over_cap() {
        let dir = TempDir::new().unwrap();
        let log = StatusLog::new(dir.path());
        log.write_line("0123456789"); // "0123456789\n" = 11 bytes
                                      // Cap below the current size → rotate: live becomes .1, live no longer exists.
        log.rotate_at(11);
        assert!(!log.path().exists());
        assert!(log.rotated_path().exists());
        assert_eq!(
            std::fs::read_to_string(log.rotated_path()).unwrap(),
            "0123456789\n"
        );
    }

    #[test]
    fn append_rotates_then_writes_fresh_when_over_cap() {
        // The integrated path through write_line: an oversized live file is rotated and
        // the new line lands in a FRESH live file (so growth is bounded per generation).
        let dir = TempDir::new().unwrap();
        let log = StatusLog::new(dir.path());
        // Seed the live file at/over the 5 MiB cap with one big line.
        let big = "x".repeat(MAX_LOG_BYTES as usize);
        log.write_line(&big);
        assert!(log.path().exists());
        // Next write sees the over-cap file, rotates it, and writes fresh.
        log.write_line("after rotate");
        // Live file now holds ONLY the post-rotation line; the big line is in .1.
        assert_eq!(
            std::fs::read_to_string(log.path()).unwrap(),
            "after rotate\n"
        );
        assert!(log.rotated_path().exists());
        assert!(std::fs::metadata(log.rotated_path()).unwrap().len() >= MAX_LOG_BYTES);
    }

    #[test]
    fn rotate_replaces_a_prior_rotated_generation() {
        // Only ONE rotated generation is kept — a second rotation overwrites .1 (so disk
        // stays bounded to ~2× the cap, never an unbounded .1/.2/.3 chain).
        let dir = TempDir::new().unwrap();
        let log = StatusLog::new(dir.path());
        std::fs::write(log.rotated_path(), b"OLD rotated\n").unwrap();
        log.write_line("0123456789");
        log.rotate_at(5); // over the tiny cap → rotate, replacing the OLD .1
        assert_eq!(
            std::fs::read_to_string(log.rotated_path()).unwrap(),
            "0123456789\n"
        );
    }

    /// The ids every `(thread, i)` pair should produce, sorted, for set comparison.
    fn expected_ids(threads: usize, per_thread: usize) -> Vec<String> {
        let mut ids: Vec<String> = (0..threads)
            .flat_map(|t| (0..per_thread).map(move |i| format!("t{t}-{i}")))
            .collect();
        ids.sort();
        ids
    }

    /// Parse a log body into its record ids, failing on any line that is not exactly one
    /// `<id> <payload>` record (a merged or split line fails here).
    fn record_ids(body: &str, payload: &str) -> Vec<String> {
        let mut ids: Vec<String> = body
            .split('\n')
            .filter(|l| !l.is_empty())
            .map(|l| {
                let (id, rest) = l.split_once(' ').expect("record has an id");
                assert_eq!(rest, payload, "malformed record line: {l:?}");
                id.to_owned()
            })
            .collect();
        ids.sort();
        ids
    }

    #[test]
    fn concurrent_appends_never_tear_a_line() {
        // The supervisor record's `async` append command and the status log's two writer
        // threads can append at the same time. Each line must land whole: a body and its
        // `\n` written as separate syscalls can interleave with another writer and merge
        // two records into one line.
        const THREADS: usize = 16;
        const PER_THREAD: usize = 200;
        let payload = "x".repeat(64);
        let dir = TempDir::new().unwrap();
        let log = StatusLog::at(dir.path().join("concurrent.log"));
        let start = std::sync::Barrier::new(THREADS);
        std::thread::scope(|s| {
            for t in 0..THREADS {
                let (log, start, payload) = (&log, &start, &payload);
                s.spawn(move || {
                    start.wait();
                    for i in 0..PER_THREAD {
                        log.try_write_line(&format!("t{t}-{i} {payload}")).unwrap();
                    }
                });
            }
        });
        let body = std::fs::read_to_string(log.path()).unwrap();
        assert!(body.ends_with('\n'));
        assert_eq!(
            record_ids(&body, &payload),
            expected_ids(THREADS, PER_THREAD)
        );
    }

    #[test]
    fn concurrent_appends_at_the_cap_rotate_exactly_once() {
        // Several appenders arriving together at an at-cap file must rotate it ONCE. If two
        // of them both rename, the second moves the fresh live file over the generation the
        // first just rotated, and that whole generation is lost. Repeated, because each round
        // is one chance for the race.
        const THREADS: usize = 16;
        const ROUNDS: usize = 40;
        let payload = "y".repeat(16);
        let seed = "SEED\n".repeat(256);
        // The post-rotation lines (THREADS × ~23 bytes) stay well under this cap, so exactly
        // one rotation is correct and a second one is the race.
        let cap = seed.len() as u64;
        for round in 0..ROUNDS {
            let dir = TempDir::new().unwrap();
            let log = StatusLog::at(dir.path().join("rotating.log"));
            std::fs::write(log.path(), &seed).unwrap();
            let start = std::sync::Barrier::new(THREADS);
            std::thread::scope(|s| {
                for t in 0..THREADS {
                    let (log, start, payload) = (&log, &start, &payload);
                    s.spawn(move || {
                        start.wait();
                        log.append_with_cap(&format!("t{t}-0 {payload}"), cap)
                            .unwrap();
                    });
                }
            });
            assert_eq!(
                std::fs::read_to_string(log.rotated_path()).unwrap(),
                seed,
                "round {round}: the rotated generation must be the seed, intact"
            );
            let live = std::fs::read_to_string(log.path()).unwrap();
            assert_eq!(
                record_ids(&live, &payload),
                expected_ids(THREADS, 1),
                "round {round}: every post-rotation line must be in the live file"
            );
        }
    }

    #[test]
    fn write_line_swallows_io_failure_without_panicking() {
        // Best-effort discipline: an unwritable path must NOT panic or propagate. Point
        // the logger at a path whose parent is a FILE (so create/open fails), and assert
        // write_line returns normally (the drain loop must never be broken by logging).
        let dir = TempDir::new().unwrap();
        let not_a_dir = dir.path().join("iam_a_file");
        std::fs::write(&not_a_dir, b"x").unwrap();
        // <file>/status-channel.log — opening under a file-as-parent fails (ENOTDIR).
        let log = StatusLog::new(&not_a_dir);
        // Must not panic.
        log.write_line("this should be swallowed");
        // And nothing was created at the bogus path.
        assert!(!log.path().exists());
    }
}
