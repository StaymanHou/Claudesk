//! M17 WP3 — **the host link**: one ssh ControlMaster per remote host (`arch/remote-workspaces.md`
//! §B).
//!
//! Every remote terminal (`ssh -S <ctl> -tt …`) and every side-channel exec (`ssh -S <ctl> …`)
//! rides one master per host, and the master carries the `-R` forward of the hook socket. The
//! forward belongs to the HOST, not to a workspace: two workspaces forwarding the same remote
//! socket would collide with each other, and a reconnect would collide with its own stale bind
//! (both probed in research).
//!
//! ## The worker
//!
//! Each link is one thread looping `Connecting → Up → Lost(reason) → Connecting …` until it is
//! stopped (`Down`). Every transition is reported through the registry's event sink (the app
//! emits it as `remote-link`). Before EVERY master connect it runs the **pre-connect exec**
//! ([`pre_connect_script`]): `mkdir -p` the state dir, `rm -f` the remote hook socket (the probed
//! fix for a stale bind; it needs no sshd change, so `StreamLocalBindUnlink` is deliberately NOT
//! used), write `tmux.conf`, the `cc-launch` launcher and the hook script (M17 WP4), and print the
//! remote `$HOME`.
//!
//! ## The remote hook (M17 WP4, AC-1)
//!
//! Once the master answers and BEFORE the link is reported Up, the worker registers Claudesk's hook
//! in the remote `~/.claude/settings.json` ([`install_remote_hook`]): fetch the file over the
//! master, merge LOCALLY with the same `hook_install::merge_claudesk_hooks` the local install uses,
//! and write it back atomically only when the merge changed something. A failure never fails the
//! link (status simply stays dark); it is kept on the link in plain words ([`LinkRegistry::hook_warning`])
//! for the remote workspace to show. Doing it before Up means every `ensure_and_hold` caller sees
//! the result of the connect it waited for.
//!
//! ⚠️ **Blocking, always off the main thread.** Every function here that touches ssh waits on a
//! process. The worker is its own thread, and the commands are `async` on a blocking worker
//! (`commands.rs`; `tests/sync_commands_do_not_block.rs`).
//!
//! ## The launcher (arch §C's (a)/(b) ruling: **(b)**, WP3 plan)
//!
//! `~/.claudesk/<identifier>/cc-launch` exports the token, sets the inline TUI, unsets `TMUX`,
//! then `exec claude "$@"`. The spawn's tmux command therefore contains no shell expansion at
//! all: every part of it is a constant or goes through `remote_cmd::quote`, and the token's
//! `$(cat …)` lives only in this file on the remote.

pub mod commands;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::hook_install::commands::remote_script_basename;
use crate::remote_cmd::preflight::{
    connect_failure, ExecResult, RemoteExec, SshExec, CONNECT_TIMEOUT_S,
};
use crate::remote_cmd::{hook_origin, quote, ValidTarget, TOKEN_FILE};
use crate::remote_substrate::{HostSubstrate, SubstrateEvent};
use crate::subprocess::{in_own_group, kill_and_reap, kill_group, run_captured, RunError};

/// How long [`LinkRegistry::ensure_and_hold`] waits for a link to come Up.
pub const LINK_UP_TIMEOUT: Duration = Duration::from_secs(15);
/// The reconnect backoff: doubles from [`BACKOFF_MIN`] after each failed attempt, capped here.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// The first retry delay, and the delay after a link that WAS up drops.
pub const BACKOFF_MIN: Duration = Duration::from_secs(1);
/// `ServerAliveInterval` (seconds) × [`SERVER_ALIVE_COUNT`]: a dead network is noticed in ~45 s.
pub const SERVER_ALIVE_INTERVAL: u32 = 15;
pub const SERVER_ALIVE_COUNT: u32 = 3;
/// How often the worker polls `-O check` while connecting, and the master's exit while Up.
const POLL: Duration = Duration::from_millis(200);
/// How often [`LinkRegistry::wait_up`] re-checks its cancel flag between link-state changes.
const WAIT_UP_SLICE: Duration = Duration::from_millis(250);
/// A side-channel exec's default deadline (a `test -d`, a `send-keys`): 0.14 s measured warm.
pub const EXEC_TIMEOUT_MS: u64 = 10_000;

/// macOS `sun_path` is 104 bytes INCLUDING the terminating NUL, so a socket path may be at most
/// 103 bytes. ssh refuses a longer ControlPath as "Bad … specification" (probed: `%C` in the
/// app-data dir overflowed at ~107).
pub const SUN_PATH_MAX_LEN: usize = 103;

/// The first line of the pre-connect script's own output, so rc-file noise from the remote's
/// `.zshenv` can never be mistaken for `$HOME` (the WP2 review's `…-PRINT-HOME-INTOLERANT-OF-RC-NOISE`).
pub const HOME_SENTINEL: &str = "CLAUDESK-REMOTE-HOME:";

/// The shell command that prints [`HOME_SENTINEL`]`$HOME` on a line of its own: the ONE writer of
/// the line [`parse_home`] reads. The link's pre-connect script ends with it, and the add-time
/// preflight (`remote_cmd::preflight`) runs it as its connect exec, so rc-file noise is ignored
/// the same way on both paths (paydown-2026-11-27 WP6).
pub fn print_home_command() -> String {
    format!("printf '%s%s\\n' '{HOME_SENTINEL}' \"$HOME\"")
}

/// The tmux config every Claudesk session starts with (arch §C.1, ratified 2026-11-14), loaded
/// with `-f` because `-L` isolates the socket but NOT `~/.tmux.conf`.
///
/// M18 WP2.5 (probed on tmux 3.8, `m18-wp2-5-…` WIP → "Probe evidence"):
/// - `set-clipboard on` lets an app INSIDE the pane (remote CC's `/copy`) reach the Mac via OSC 52.
///   A tmux copy (a drag) already emits OSC 52 under the default `external`, so a drag doesn't need
///   it. Side effect: tmux then answers an in-pane clipboard READ from its OWN buffer. The read never
///   reaches Claudesk, which never answers one (`osc52.ts`).
/// - The RGB feature is set at a FIXED index, never `-as` (append), because [`pre_connect_script`]
///   re-sources this file into a running server on every connect: `-as` stacked a duplicate entry
///   per source. No `clipboard` feature line (tmux's default `xterm*` entry has it), and no
///   `MouseDragEnd` rebinding: `copy-pipe-no-clear` left the pane in copy-mode and SWALLOWED the next
///   typed keys, so the default `copy-pipe-and-cancel` stays (operator, 2026-11-18).
pub const TMUX_CONF: &str = "set -g status off\n\
set -g mouse on\n\
set -s terminal-features[100] 'xterm*:RGB'\n\
set -g set-clipboard on\n";

/// One link's state, as broadcast on `remote-link`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum LinkState {
    Connecting,
    Up,
    /// The last attempt failed, or an Up link dropped; the worker is retrying. `reason` is in
    /// plain words.
    Lost {
        reason: String,
    },
    /// Stopped on purpose (no sessions left, or the app is quitting).
    Down,
}

/// The `remote-link` event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkEvent {
    pub host: String,
    #[serde(flatten)]
    pub state: LinkState,
}

/// What a caller needs from an Up link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkInfo {
    /// The local ControlPath every `ssh -S` uses.
    pub control_path: PathBuf,
    /// The remote `$HOME`, absolute (from the pre-connect exec).
    pub home: String,
}

pub use crate::remote_cmd::hash8;

/// `<app_data>/ssh`: every ControlPath of this app lives directly under it. Dev and prod have
/// different app-data dirs, so each app's dir names only its own masters ([`orphaned_masters`]).
pub fn ssh_dir(app_data: &Path) -> PathBuf {
    app_data.join("ssh")
}

/// `<app_data>/ssh/<hash8(host)>`. Short on purpose: see [`SUN_PATH_MAX_LEN`].
pub fn control_path(app_data: &Path, host: &str) -> PathBuf {
    ssh_dir(app_data).join(hash8(host))
}

/// The `ps` columns [`orphaned_masters`] reads: `-axww` (every process, full command lines).
pub const PS_ARGS: [&str; 3] = ["-axww", "-o", "pid=,ppid=,pgid=,command="];

/// The pids of this app's ORPHANED link masters in a `ps` dump ([`PS_ARGS`]): the masters a
/// previous run left behind when it died without its quit teardown (SIGTERM, SIGKILL, a crash).
/// A master runs in its own process group, so nothing else kills it, and it would hold its
/// connection, its remote sshd session and its `-R` forward until the network drops.
///
/// A line is selected only when ALL of these hold:
/// - `ppid == 1`: reparented to launchd, so its app is gone. ⚠️ A master whose parent is alive
///   (prod, or a second dev instance) is never selected;
/// - `pgid == pid`: it leads its own group, as [`in_own_group`] makes every master, so
///   [`kill_group`] reaches it and nothing else;
/// - it is `/usr/bin/ssh` with `-M`, so a `-S … -O check` or a terminal is never selected;
/// - its `-S` names a path under `ssh_dir/` (at any depth; real ControlPaths sit one level down). The trailing `/` keeps a sibling such as
///   `ssh2/` out. `com.claudesk.app` vs `com.claudesk.app.dev` is decided before it, by the `/ssh`
///   that follows the identifier in both dirs.
pub fn orphaned_masters(ps_out: &str, ssh_dir: &Path) -> Vec<u32> {
    let dir = ssh_dir.display().to_string();
    let needle = format!(" -S {}/", dir.trim_end_matches('/'));
    ps_out
        .lines()
        .filter_map(parse_ps_line)
        .filter(|&(pid, ppid, pgid, cmd)| {
            pid > 1
                && ppid == 1
                && pgid == pid
                && cmd.starts_with("/usr/bin/ssh ")
                && cmd.split(' ').any(|a| a == "-M")
                && cmd.contains(&needle)
        })
        .map(|(pid, ..)| pid)
        .collect()
}

/// `(pid, ppid, pgid, command)` from one [`PS_ARGS`] line; `None` for anything else.
fn parse_ps_line(line: &str) -> Option<(u32, u32, u32, &str)> {
    let mut rest = line.trim_start();
    let mut nums = [0u32; 3];
    for n in &mut nums {
        let end = rest.find(char::is_whitespace)?;
        *n = rest[..end].parse().ok()?;
        rest = rest[end..].trim_start();
    }
    Some((nums[0], nums[1], nums[2], rest))
}

/// Kill this app's orphaned link masters ([`orphaned_masters`]) and return their pids. Run once
/// at launch, BEFORE the registry exists, so no link of this run can start first. A `ps` failure
/// reaps nothing (said on stderr); the next connect still works, as it always did.
pub fn reap_orphaned_masters(app_data: &Path) -> Vec<u32> {
    let mut cmd = Command::new("/bin/ps");
    cmd.args(PS_ARGS);
    let out = match run_captured(cmd, "", 3_000) {
        Ok(out) => out,
        Err(e) => {
            eprintln!("[claudesk] could not list processes to reap orphaned ssh links: {e}");
            return Vec::new();
        }
    };
    let pids = orphaned_masters(&out, &ssh_dir(app_data));
    for &pid in &pids {
        eprintln!("[claudesk] reaping orphaned ssh link master {pid} (left by a previous run)");
        kill_group(pid);
    }
    pids
}

/// `<home>/.claudesk/<identifier>`, the remote state dir (dev and prod stay distinct).
pub fn remote_state_dir(home: &str, identifier: &str) -> String {
    format!("{}/.claudesk/{identifier}", home.trim_end_matches('/'))
}

/// The remote end of the hook-socket forward.
pub fn remote_socket(home: &str, identifier: &str) -> String {
    format!("{}/hook.sock", remote_state_dir(home, identifier))
}

/// The deployed `cc-launch` (option (b)). Constant data: no variable value enters it. The token
/// path is [`TOKEN_FILE`] with its `~/` written as `$HOME/` (a `#!/bin/sh` script).
pub fn cc_launcher() -> String {
    let token = TOKEN_FILE.replacen("~/", "$HOME/", 1);
    format!(
        "#!/bin/sh\n\
# Deployed by Claudesk and rewritten on every link connect. Do not edit.\n\
CLAUDE_CODE_OAUTH_TOKEN=\"$(cat \"{token}\")\" || exit 1\n\
export CLAUDE_CODE_OAUTH_TOKEN\n\
export CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1\n\
unset TMUX\n\
{fallback}\n\
exec claude \"$@\"\n",
        fallback = crate::remote_cmd::CLAUDE_PATH_FALLBACK,
    )
}

/// The bundled hook script. Deployed to every remote host UNCHANGED, apart from its name: one
/// script for local and remote (AC-2), whose `CLAUDESK_ORIGIN` arm is the only remote difference.
pub const HOOK_SCRIPT: &str = include_str!("../../resources/claudesk-hook.pl");

/// The delimiter of every quoted heredoc in [`pre_connect_script`]. ⚠️ No deployed file may contain
/// a line equal to it, or the heredoc would end there (TC-4): each one is pinned by a test.
#[cfg(test)]
pub(crate) const HEREDOC_DELIMITER: &str = "CLAUDESK_EOF";

/// The pre-connect exec, run (by the remote login shell) before every master connect. The
/// identifier is the only variable value and enters through [`quote`]; the file contents are
/// written through QUOTED heredocs (`<<'EOF'`), so nothing in them is expanded by this script.
/// Each file is written to a temp name and renamed, so a concurrent spawn never reads half of
/// one. Prints [`HOME_SENTINEL`]`$HOME` last ([`print_home_command`]).
///
/// M18 WP2.5: tmux reads `-f` only when its server STARTS, so a server already running on the host
/// (a detached workspace keeps it up) would keep the old options forever. After writing the conf,
/// the script sources it into this build's `-L` server when one is up. It is a no-op when tmux is
/// absent or no server runs, and a source error never fails the connect. [`TMUX_CONF`] must stay safe
/// to re-apply.
pub fn pre_connect_script(identifier: &str) -> String {
    format!(
        "set -e\n\
umask 077\n\
d=\"$HOME/.claudesk/\"{id}\n\
mkdir -p \"$d\"\n\
rm -f \"$d/hook.sock\"\n\
cat > \"$d/tmux.conf.tmp\" <<'CLAUDESK_EOF'\n\
{conf}CLAUDESK_EOF\n\
mv -f \"$d/tmux.conf.tmp\" \"$d/tmux.conf\"\n\
{reload} claudesk \"$d/tmux.conf\" >/dev/null 2>&1 || :\n\
cat > \"$d/cc-launch.tmp\" <<'CLAUDESK_EOF'\n\
{launcher}CLAUDESK_EOF\n\
chmod 700 \"$d/cc-launch.tmp\"\n\
mv -f \"$d/cc-launch.tmp\" \"$d/cc-launch\"\n\
h=\"$d/\"{hook}\n\
cat > \"$h.tmp\" <<'CLAUDESK_EOF'\n\
{script}CLAUDESK_EOF\n\
mv -f \"$h.tmp\" \"$h\"\n\
{print_home}\n",
        id = quote(identifier),
        conf = TMUX_CONF,
        reload = conf_reload(identifier),
        launcher = cc_launcher(),
        hook = quote(remote_script_basename(identifier)),
        script = with_final_newline(HOOK_SCRIPT),
        print_home = print_home_command(),
    )
}

/// M18 WP2.5 — the live re-source, as one [`crate::remote_cmd::login_shell`] command that takes the
/// conf path as `$1`. ⚠️ It must run under the LOGIN shell: the pre-connect script itself is a
/// plain ssh exec, and `tmux` is not on the mini's NON-login PATH. The first version tested
/// `command -v tmux` in the outer shell, so it skipped silently on the real host while a stub
/// `tmux` on PATH kept the tests green (Phase 2 verify-self, P2.vs.1).
fn conf_reload(identifier: &str) -> String {
    let srv = quote(crate::remote_cmd::tmux_server(identifier));
    crate::remote_cmd::login_shell(&format!(
        "tmux -L {srv} has-session 2>/dev/null || exit 0; exec tmux -L {srv} source-file \"$1\""
    ))
}

/// A heredoc body must end in a newline, or the delimiter would not start a line.
fn with_final_newline(s: &str) -> String {
    if s.ends_with('\n') {
        s.to_string()
    } else {
        format!("{s}\n")
    }
}

/// The hook `command` registered in the REMOTE `~/.claude/settings.json` (AC-1.4): the forwarded
/// socket, the origin (`hook_origin(host)`, TC-3) and the deployed script, each through [`quote`].
/// Also the idempotency marker: [`install_remote_hook`] re-merging it is a no-op.
pub fn remote_hook_command(home: &str, identifier: &str, host: &str) -> String {
    format!(
        "CLAUDESK_HOOK_SOCK={} CLAUDESK_ORIGIN={} /usr/bin/perl {}",
        quote(&remote_socket(home, identifier)),
        quote(&hook_origin(host)),
        quote(&format!(
            "{}/{}",
            remote_state_dir(home, identifier),
            remote_script_basename(identifier)
        )),
    )
}

/// The first line of [`READ_SETTINGS`]'s own output, followed by `present` or `absent`.
pub const SETTINGS_SENTINEL: &str = "CLAUDESK-SETTINGS:";

/// Print [`SETTINGS_SENTINEL`]`present` and the remote `~/.claude/settings.json`, or
/// [`SETTINGS_SENTINEL`]`absent`. Constant: no variable value enters it. A file that exists but
/// cannot be read fails the exec (non-zero), which is never mistaken for "absent".
pub const READ_SETTINGS: &str = "f=\"$HOME/.claude/settings.json\"\n\
if [ -e \"$f\" ]; then printf '%s\\n' 'CLAUDESK-SETTINGS:present'; cat \"$f\"; \
else printf '%s\\n' 'CLAUDESK-SETTINGS:absent'; fi\n";

/// Replace the remote `~/.claude/settings.json` with stdin, atomically: a temp file in the same
/// folder (a copy of the old file first, so it keeps its mode), then `mv`. Constant: the new
/// content arrives on stdin, never inside the command text.
pub const WRITE_SETTINGS: &str = "set -e\n\
mkdir -p \"$HOME/.claude\"\n\
f=\"$HOME/.claude/settings.json\"\n\
t=\"$f.claudesk.tmp\"\n\
rm -f \"$t\"\n\
if [ -e \"$f\" ]; then cp -p \"$f\" \"$t\"; fi\n\
cat > \"$t\"\n\
mv -f \"$t\" \"$f\"\n";

/// The remote settings file from [`READ_SETTINGS`]'s output: `None` when absent, else everything
/// after the sentinel line. ⚠️ The FIRST sentinel line counts: rc-file noise comes before it, and
/// a later one would be part of the file itself.
pub fn parse_settings_read(out: &str) -> Result<Option<String>, String> {
    let mut lines = out.split_inclusive('\n');
    for line in lines.by_ref() {
        match line
            .trim_end_matches(['\n', '\r'])
            .strip_prefix(SETTINGS_SENTINEL)
        {
            Some("absent") => return Ok(None),
            Some("present") => return Ok(Some(lines.collect())),
            _ => {}
        }
    }
    Err("the host did not report its settings file".to_string())
}

/// Register Claudesk's hook in `host`'s `~/.claude/settings.json` over the master at `ctl`
/// (AC-1.2/1.3). Fetch, merge LOCALLY with [`crate::hook_install::merge_claudesk_hooks`], and
/// write back only when the merge changed something. ⚠️ A file that does not parse, or has the
/// wrong shape, is NEVER written: the reason comes back in plain words instead. Every key and
/// hook group Claudesk did not write survives as a JSON value (the merge is additive and matches
/// only the exact remote basename). ⚠️ Not atomic against CC writing the same file between the
/// fetch and the `mv` (TC-6, ~one round trip); accepted, as the local install accepts it.
pub fn install_remote_hook(
    transport: &dyn Transport,
    ctl: &Path,
    host: &str,
    home: &str,
    identifier: &str,
) -> Result<(), String> {
    let out = transport.exec(&exec_argv(ctl, host, READ_SETTINGS), "")?;
    let mut settings = match parse_settings_read(&out)? {
        None => serde_json::Value::Object(serde_json::Map::new()),
        Some(text) => serde_json::from_str(&text).map_err(|e| {
            format!("~/.claude/settings.json is not valid JSON ({e}), so it was left untouched")
        })?,
    };
    let command = remote_hook_command(home, identifier, host);
    let changed = crate::hook_install::merge_claudesk_hooks(&mut settings, &command)
        .map_err(|e| format!("~/.claude/settings.json was left untouched: {e}"))?;
    if !changed {
        return Ok(());
    }
    let mut json = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("could not write the settings: {e}"))?;
    json.push('\n');
    transport.exec(&exec_argv(ctl, host, WRITE_SETTINGS), &json)?;
    Ok(())
}

/// The plain-words form of a failed [`install_remote_hook`], as the workspace shows it.
pub fn hook_warning_text(host: &str, reason: &str) -> String {
    format!("couldn't register the Claudesk hook on {host}: {reason}. Its status will stay grey.")
}

/// Read `$HOME` from the pre-connect output: the LAST line starting with [`HOME_SENTINEL`].
/// Refused unless absolute and free of whitespace, `:` and control characters, because it
/// becomes part of the `-R <remote>:<local>` argument (ssh splits on `:`).
pub fn parse_home(out: &str) -> Result<String, String> {
    let home = out
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix(HOME_SENTINEL))
        .ok_or_else(|| "the host did not report its home folder".to_string())?
        .trim_end_matches('\r');
    if !home.starts_with('/')
        || home
            .chars()
            .any(|c| c == ':' || c.is_whitespace() || c.is_control())
    {
        return Err(format!(
            "the host's home folder {home:?} can't carry a socket forward (it must be absolute, \
             with no spaces or ':')"
        ));
    }
    Ok(home.trim_end_matches('/').to_string())
}

/// The master's argv (arch §B). `--` ends ssh's options, so even a host that slipped past
/// validation cannot become one.
pub fn master_argv(ctl: &Path, remote_sock: &str, local_sock: &Path, host: &str) -> Vec<String> {
    let mut v: Vec<String> = [
        "/usr/bin/ssh",
        "-M",
        "-N",
        "-o",
        "ControlPersist=no",
        "-o",
        "BatchMode=yes",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.extend([
        "-o".into(),
        format!("ConnectTimeout={CONNECT_TIMEOUT_S}"),
        "-o".into(),
        format!("ServerAliveInterval={SERVER_ALIVE_INTERVAL}"),
        "-o".into(),
        format!("ServerAliveCountMax={SERVER_ALIVE_COUNT}"),
        "-o".into(),
        "ExitOnForwardFailure=yes".into(),
        "-S".into(),
        ctl.display().to_string(),
        "-R".into(),
        format!("{remote_sock}:{}", local_sock.display()),
        "--".into(),
        host.to_string(),
    ]);
    v
}

/// `ssh -S <ctl> -O check -- <host>`: exit 0 iff the master is up and answering.
pub fn check_argv(ctl: &Path, host: &str) -> Vec<String> {
    vec![
        "/usr/bin/ssh".into(),
        "-S".into(),
        ctl.display().to_string(),
        "-O".into(),
        "check".into(),
        "--".into(),
        host.to_string(),
    ]
}

/// A side-channel exec over the master. `ControlMaster=no` so it never tries to become a master
/// itself; if the master is gone it connects directly (BatchMode, bounded by ConnectTimeout).
pub fn exec_argv(ctl: &Path, host: &str, remote_command: &str) -> Vec<String> {
    vec![
        "/usr/bin/ssh".into(),
        "-S".into(),
        ctl.display().to_string(),
        "-o".into(),
        "ControlMaster=no".into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        format!("ConnectTimeout={CONNECT_TIMEOUT_S}"),
        "--".into(),
        host.to_string(),
        remote_command.to_string(),
    ]
}

/// A side-channel exec that ONLY rides the master: [`exec_argv`] plus [`NO_DIRECT_FALLBACK`], so a
/// dead master fails it at once (255) instead of a direct connect waiting out `ConnectTimeout`.
/// For the close path ([`LinkRegistry::cancel_copy_mode`], [`LinkRegistry::end_session`]), which
/// a sync quit joins on the main thread (`SURFACE-2026-11-16-QUALITY-M17WP4-QUIT-FREEZE-BOUND-
/// UNDERSTATED`).
pub fn master_only_exec_argv(ctl: &Path, host: &str, remote_command: &str) -> Vec<String> {
    let mut argv = exec_argv(ctl, host, remote_command);
    let dd = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
    argv.splice(dd..dd, ["-o".to_string(), NO_DIRECT_FALLBACK.to_string()]);
    argv
}

/// Why a close-path exec did not succeed.
#[derive(Debug)]
pub enum CloseExecError {
    /// The host's link is not Up (Lost, Connecting, Down, or no link): nothing was run. A close in
    /// this state leaves the remote session running (an end-intent for it is WP5's R-4 work).
    LinkNotUp,
    /// The exec ran and failed.
    Run(RunError),
}

impl std::fmt::Display for CloseExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LinkNotUp => f.write_str("the link is not up, so nothing was sent"),
            Self::Run(e) => write!(f, "{e}"),
        }
    }
}

fn command_from(argv: &[String]) -> Command {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    cmd
}

/// A running master process.
pub trait Master: Send {
    /// `Some(reason)` once it has exited (in plain words), `None` while it runs.
    fn try_exit(&mut self) -> Option<String>;
    /// Kill its process group and reap it.
    fn kill(&mut self);
    /// Its pid (= its process group, [`in_own_group`]), so [`halt`] can kill it
    /// without waiting for the worker.
    fn pid(&self) -> Option<u32>;
}

/// Everything the worker does to the outside world. Injectable so the state machine is tested
/// without a network.
pub trait Transport: Send + Sync {
    /// Run the pre-connect script on `host`; stdout, or the failure in plain words.
    fn pre_connect(&self, host: &str, script: &str) -> Result<String, String>;
    fn spawn_master(&self, host: &str, argv: &[String]) -> Result<Box<dyn Master>, String>;
    /// Whether `-O check` answers.
    fn check(&self, argv: &[String]) -> bool;
    /// Run a side-channel exec (`argv` from [`exec_argv`]) with `stdin` as its input; stdout, or
    /// the failure in plain words (M17 WP4: the remote hook install).
    fn exec(&self, argv: &[String], stdin: &str) -> Result<String, String>;
}

/// The real transport: `/usr/bin/ssh`.
pub struct SshTransport;

struct SshMaster {
    host: String,
    child: Child,
    stderr: Arc<Mutex<String>>,
}

impl Master for SshMaster {
    fn try_exit(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => {
                // Give the stderr reader a moment to take the last line.
                std::thread::sleep(Duration::from_millis(50));
                let stderr = self.stderr.lock().map(|s| s.clone()).unwrap_or_default();
                // A master killed by a signal, or a network that went quiet, often leaves no
                // stderr at all; "ssh … was killed: " would then end on nothing.
                if stderr.trim().is_empty() {
                    return Some(format!("the link to {} dropped", self.host));
                }
                Some(connect_failure(
                    &self.host,
                    &ExecResult::Failed {
                        code: status.code(),
                        stderr,
                    },
                ))
            }
            Err(e) => Some(format!("lost track of the ssh link: {e}")),
        }
    }

    fn kill(&mut self) {
        kill_and_reap(&mut self.child);
    }

    fn pid(&self) -> Option<u32> {
        Some(self.child.id())
    }
}

impl Transport for SshTransport {
    fn pre_connect(&self, host: &str, script: &str) -> Result<String, String> {
        match SshExec.exec(host, script) {
            ExecResult::Ok(out) => Ok(out),
            other => Err(connect_failure(host, &other)),
        }
    }

    fn spawn_master(&self, host: &str, argv: &[String]) -> Result<Box<dyn Master>, String> {
        let mut cmd = command_from(argv);
        in_own_group(&mut cmd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("could not run ssh: {e}"))?;
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(mut pipe) = child.stderr.take() {
            let sink = Arc::clone(&stderr);
            // Keeps only the tail: ssh's last words are the reason a link died.
            let spawned = std::thread::Builder::new().spawn(move || {
                use std::io::Read;
                let mut buf = [0u8; 4096];
                while let Ok(n) = pipe.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    if let Ok(mut s) = sink.lock() {
                        s.push_str(&String::from_utf8_lossy(&buf[..n]));
                        if s.len() > 8192 {
                            let cut = s.len() - 4096;
                            let cut = (cut..s.len()).find(|i| s.is_char_boundary(*i)).unwrap_or(0);
                            s.drain(..cut);
                        }
                    }
                }
            });
            if let Err(e) = spawned {
                kill_and_reap(&mut child);
                return Err(format!("could not watch the ssh link: {e}"));
            }
        }
        Ok(Box::new(SshMaster {
            host: host.to_string(),
            child,
            stderr,
        }))
    }

    fn check(&self, argv: &[String]) -> bool {
        run_captured(command_from(argv), "", 5_000).is_ok()
    }

    fn exec(&self, argv: &[String], stdin: &str) -> Result<String, String> {
        run_captured(command_from(argv), stdin, EXEC_TIMEOUT_MS).map_err(|e| e.to_string())
    }
}

/// State shared between a link's worker and its callers.
struct Shared {
    inner: Mutex<SharedInner>,
    cv: Condvar,
    stop: AtomicBool,
}

struct SharedInner {
    state: LinkState,
    home: Option<String>,
    /// Bumped on every `Lost`, so a waiter can tell "an attempt failed since I started".
    failures: u64,
    /// The live master's pid, while one runs.
    master_pid: Option<u32>,
    /// The last connect's remote hook install failure, in plain words (`None` when it worked).
    /// Sticky across `Lost`: it describes the host, not the connection.
    hook_warning: Option<String>,
}

impl Shared {
    fn new() -> Self {
        Self {
            inner: Mutex::new(SharedInner {
                state: LinkState::Connecting,
                home: None,
                failures: 0,
                master_pid: None,
                hook_warning: None,
            }),
            cv: Condvar::new(),
            stop: AtomicBool::new(false),
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Sleep up to `d`, waking early if the link is stopped.
    fn nap(&self, d: Duration) {
        let deadline = Instant::now() + d;
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        while !self.stopped() {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            guard = match self.cv.wait_timeout(guard, deadline - now) {
                Ok((g, _)) => g,
                Err(_) => return,
            };
        }
    }
}

type Sink = Arc<dyn Fn(LinkEvent) + Send + Sync>;

/// M18 WP4 — where [`LinkRegistry::set_substrate`] reports a change.
pub type SubstrateSink = Arc<dyn Fn(SubstrateEvent) + Send + Sync>;

/// Everything a link worker needs, fixed at start.
struct WorkerCfg {
    host: String,
    control_path: PathBuf,
    local_socket: PathBuf,
    identifier: String,
    transport: Arc<dyn Transport>,
    sink: Sink,
    up_timeout: Duration,
    backoff_min: Duration,
    backoff_max: Duration,
}

fn set_state(cfg: &WorkerCfg, shared: &Shared, state: LinkState, home: Option<String>) {
    if let Ok(mut g) = shared.inner.lock() {
        if matches!(state, LinkState::Lost { .. }) {
            g.failures += 1;
        }
        if home.is_some() || !matches!(state, LinkState::Up) {
            g.home = home;
        }
        g.state = state.clone();
    }
    shared.cv.notify_all();
    (cfg.sink)(LinkEvent {
        host: cfg.host.clone(),
        state,
    });
}

/// The link worker: connect, hold, reconnect, until stopped.
fn run_worker(cfg: WorkerCfg, shared: Arc<Shared>) {
    let mut backoff = cfg.backoff_min;
    let script = pre_connect_script(&cfg.identifier);
    'outer: while !shared.stopped() {
        set_state(&cfg, &shared, LinkState::Connecting, None);
        let attempt = (|| -> Result<(Box<dyn Master>, String), String> {
            let home = parse_home(&cfg.transport.pre_connect(&cfg.host, &script)?)?;
            let rsock = remote_socket(&home, &cfg.identifier);
            if rsock.len() > SUN_PATH_MAX_LEN {
                return Err(format!(
                    "the remote socket path is too long for macOS ({} bytes): {rsock}",
                    rsock.len()
                ));
            }
            // A master killed hard leaves its ControlPath behind, and ssh then refuses to
            // create one ("ControlSocket … already exists").
            let _ = std::fs::remove_file(&cfg.control_path);
            let argv = master_argv(&cfg.control_path, &rsock, &cfg.local_socket, &cfg.host);
            // ⚠️ Re-checked HERE: the pre-connect exec can take seconds, and a link stopped
            // meanwhile must not start a master nobody will kill.
            if shared.stopped() {
                return Err(String::new());
            }
            let master = cfg.transport.spawn_master(&cfg.host, &argv)?;
            if let Ok(mut g) = shared.inner.lock() {
                g.master_pid = master.pid();
            }
            Ok((master, home))
        })();
        let (mut master, home) = match attempt {
            Ok(m) => m,
            Err(_) if shared.stopped() => break 'outer,
            Err(reason) => {
                set_state(&cfg, &shared, LinkState::Lost { reason }, None);
                shared.nap(backoff);
                backoff = (backoff * 2).min(cfg.backoff_max);
                continue;
            }
        };

        // Wait for the master to answer `-O check`, to die, or to be stopped.
        let check = check_argv(&cfg.control_path, &cfg.host);
        let started = Instant::now();
        let up = loop {
            if shared.stopped() {
                master.kill();
                break 'outer;
            }
            if let Some(reason) = master.try_exit() {
                break Err(reason);
            }
            if cfg.transport.check(&check) {
                break Ok(());
            }
            if started.elapsed() >= cfg.up_timeout {
                master.kill();
                break Err(format!(
                    "the link to {} did not come up within {}s",
                    cfg.host,
                    cfg.up_timeout.as_secs()
                ));
            }
            shared.nap(POLL);
        };
        if let Err(reason) = up {
            // The master exited or was killed: its pid must not stay published through the
            // back-off, where a `stop()` would `killpg` it (a reused pid's group).
            forget_master(&shared);
            if shared.stopped() {
                break 'outer;
            }
            set_state(&cfg, &shared, LinkState::Lost { reason }, None);
            shared.nap(backoff);
            backoff = (backoff * 2).min(cfg.backoff_max);
            continue;
        }
        // M17 WP4 (AC-1.2): register the hook BEFORE reporting Up, so a caller waiting for Up
        // reads this connect's result. Never fails the link.
        let warning = install_remote_hook(
            &*cfg.transport,
            &cfg.control_path,
            &cfg.host,
            &home,
            &cfg.identifier,
        )
        .err()
        .map(|reason| hook_warning_text(&cfg.host, &reason));
        if let Some(w) = &warning {
            eprintln!("[claudesk] {w}");
        }
        if let Ok(mut g) = shared.inner.lock() {
            g.hook_warning = warning;
        }
        set_state(&cfg, &shared, LinkState::Up, Some(home));
        backoff = cfg.backoff_min;

        // Hold until the master dies or the link is stopped.
        loop {
            if shared.stopped() {
                master.kill();
                break 'outer;
            }
            if let Some(reason) = master.try_exit() {
                forget_master(&shared);
                set_state(&cfg, &shared, LinkState::Lost { reason }, None);
                break;
            }
            shared.nap(POLL);
        }
        shared.nap(backoff);
    }
    // ⚠️ The ControlPath is NOT removed here: a new link for the same host may already own it
    // (stop does not wait for this worker). The next connect removes a stale one itself.
    forget_master(&shared);
    set_state(&cfg, &shared, LinkState::Down, None);
}

/// Unpublish the master's pid: it has been reaped or killed, so [`halt`] must not signal it.
///
/// ⚠️ This narrows the window, it does not close it. It runs AFTER `try_exit` (which reaps, then
/// waits briefly for stderr) or `kill` has returned, so a [`halt`] in between can still signal a
/// group id the OS has freed. Accepted: the window is tens of milliseconds and needs the pid reused
/// inside it. Closing it means clearing the pid inside the `Master` impl, around its reap.
fn forget_master(shared: &Shared) {
    if let Ok(mut g) = shared.inner.lock() {
        g.master_pid = None;
    }
}

struct Link {
    shared: Arc<Shared>,
    control_path: PathBuf,
    /// How many [`LinkHold`]s count on this link.
    refs: usize,
    /// Which link this is: unique per registry, so a hold taken on a link that was later stopped
    /// can never release a NEWER link for the same host (M17 WP4 AC-0).
    gen: u64,
}

/// Flag the worker to stop, wake it, and kill its master's process group if one runs.
fn halt(l: &Link) {
    l.shared.stop.store(true, Ordering::SeqCst);
    let pid = l.shared.inner.lock().ok().and_then(|g| g.master_pid);
    l.shared.cv.notify_all();
    if let Some(pid) = pid {
        kill_group(pid);
    }
}

/// One link per host. Owned by the app as managed state (`commands::init`).
pub struct LinkRegistry {
    links: Mutex<HashMap<String, Link>>,
    /// The tmux sessions Claudesk is closing right now, by name, with how many closes are in
    /// flight (M17 WP4). A spawn of the same session waits on `closing_cv` until its close ends
    /// ([`Self::wait_not_closing`]): `cc_kill` returns before its teardown does, and a respawn's
    /// `new -A` would otherwise attach to the session that is being ended.
    closing: Mutex<HashMap<String, usize>>,
    closing_cv: Condvar,
    /// M17 WP5 (AC-2.3): what an open check found that the picker's label did not predict (the
    /// label is read from the local record and may be stale), by row key. Taken once by the
    /// workspace that the open created (`remote_open_notice`), so it is seen where the operator
    /// lands: the picker is gone by then.
    open_notices: Mutex<HashMap<String, String>>,
    /// M17 WP5 Phase 2: whether the remote CC trusts each row's folder, as the last open check
    /// found it (by row key). The fire-time trust read (`folder_trusted`) answers a remote row from
    /// here: an `ssh://` key never matches the LOCAL `~/.claude.json`.
    open_trust: Mutex<HashMap<String, bool>>,
    /// M18 WP2: whether the remote account has accepted CC's bypass-permissions warning, as the
    /// last open check found it (by row key). The fire-time read (`bypass_dialog_cleared`) answers a
    /// remote row from here: the LOCAL `settings.json` says nothing about the remote account.
    open_bypass: Mutex<HashMap<String, bool>>,
    /// M18 WP4 (§R.2): each HOST's workflow substrate, as the last open check that probed it found
    /// it (by host, not row: one account serves every row on it). Absent = never probed in this app
    /// session = [`HostSubstrate::Unknown`], which the funnel reads as closed.
    substrates: Mutex<HashMap<String, HostSubstrate>>,
    /// Where a substrate CHANGE is reported (the app's `remote-substrate` emit, installed by
    /// `commands::init`). `None` in a test that does not watch it.
    substrate_sink: Mutex<Option<SubstrateSink>>,
    /// The next [`Link::gen`].
    next_gen: AtomicU64,
    transport: Arc<dyn Transport>,
    app_data: PathBuf,
    local_socket: PathBuf,
    identifier: String,
    sink: Sink,
    up_timeout: Duration,
    backoff_min: Duration,
    backoff_max: Duration,
    /// Test seam: how long [`Self::ensure`] pauses between starting a link and reading its
    /// state, so a test can make the worker's first failure land in exactly that window (the F1
    /// race) every time instead of ~1 run in 4.
    #[cfg(test)]
    pause_after_start: Duration,
}

impl LinkRegistry {
    pub fn new(
        transport: Arc<dyn Transport>,
        app_data: PathBuf,
        local_socket: PathBuf,
        identifier: String,
        sink: Sink,
    ) -> Self {
        Self {
            links: Mutex::new(HashMap::new()),
            closing: Mutex::new(HashMap::new()),
            closing_cv: Condvar::new(),
            open_notices: Mutex::new(HashMap::new()),
            open_trust: Mutex::new(HashMap::new()),
            open_bypass: Mutex::new(HashMap::new()),
            substrates: Mutex::new(HashMap::new()),
            substrate_sink: Mutex::new(None),
            next_gen: AtomicU64::new(1),
            transport,
            app_data,
            local_socket,
            identifier,
            sink,
            up_timeout: LINK_UP_TIMEOUT,
            backoff_min: BACKOFF_MIN,
            backoff_max: BACKOFF_MAX,
            #[cfg(test)]
            pause_after_start: Duration::ZERO,
        }
    }

    #[cfg(test)]
    fn with_timings(mut self, up: Duration, min: Duration, max: Duration) -> Self {
        self.up_timeout = up;
        self.backoff_min = min;
        self.backoff_max = max;
        self
    }

    /// The link for `host`, started if absent. Returns its shared state, its ControlPath, and
    /// the failure count AT THIS MOMENT.
    ///
    /// ⚠️ The baseline is read here, under the registry lock and BEFORE a new worker exists
    /// (so 0 for a new link). Read after the worker started, it could already include that
    /// worker's first failure, and [`Self::ensure_and_hold`] would then miss it and wait through
    /// the next attempt (seen as a flake in a live check).
    ///
    /// ⚠️ Takes the caller's `links` guard: [`Self::start_and_hold`] must find-or-start AND count
    /// its hold under ONE lock (`SURFACE-2026-11-16-QUALITY-M17WP3-ENSURE-THEN-HOLD-IS-NOT-ATOMIC`).
    fn get_or_start_locked(
        &self,
        links: &mut HashMap<String, Link>,
        host: &str,
    ) -> Result<(Arc<Shared>, PathBuf, u64), String> {
        if let Some(l) = links.get(host) {
            let failures = l
                .shared
                .inner
                .lock()
                .map_err(|_| "link state poisoned")?
                .failures;
            return Ok((Arc::clone(&l.shared), l.control_path.clone(), failures));
        }
        let ctl = control_path(&self.app_data, host);
        if ctl.as_os_str().len() > SUN_PATH_MAX_LEN {
            return Err(format!(
                "the local control socket path is too long for macOS: {}",
                ctl.display()
            ));
        }
        if let Some(dir) = ctl.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        let shared = Arc::new(Shared::new());
        let cfg = WorkerCfg {
            host: host.to_string(),
            control_path: ctl.clone(),
            local_socket: self.local_socket.clone(),
            identifier: self.identifier.clone(),
            transport: Arc::clone(&self.transport),
            sink: Arc::clone(&self.sink),
            up_timeout: self.up_timeout,
            backoff_min: self.backoff_min,
            backoff_max: self.backoff_max,
        };
        let worker_shared = Arc::clone(&shared);
        std::thread::Builder::new()
            .name(format!("remote-link-{}", hash8(host)))
            .spawn(move || run_worker(cfg, worker_shared))
            .map_err(|e| format!("could not start the link worker: {e}"))?;
        links.insert(
            host.to_string(),
            Link {
                shared: Arc::clone(&shared),
                control_path: ctl.clone(),
                refs: 0,
                gen: self.next_gen.fetch_add(1, Ordering::SeqCst),
            },
        );
        Ok((shared, ctl, 0))
    }

    /// [`Self::get_or_start_locked`] under its own lock, holding nothing. Tests only: production
    /// code always holds what it starts ([`Self::start_and_hold`]).
    #[cfg(test)]
    fn get_or_start(&self, host: &str) -> Result<(Arc<Shared>, PathBuf, u64), String> {
        let mut links = self.links.lock().map_err(|_| "link registry poisoned")?;
        self.get_or_start_locked(&mut links, host)
    }

    /// The link for `host`, started if absent, with one more hold counted on it: found-or-started
    /// and counted under ONE `links` lock, so no stop can land between the two. Returns the
    /// link's shared state, ControlPath, the failure baseline (see [`Self::get_or_start_locked`])
    /// and the hold.
    fn start_and_hold(
        self: &Arc<Self>,
        host: &str,
    ) -> Result<(Arc<Shared>, PathBuf, u64, LinkHold), String> {
        let mut links = self.links.lock().map_err(|_| "link registry poisoned")?;
        let (shared, ctl, failures) = self.get_or_start_locked(&mut links, host)?;
        let link = links
            .get_mut(host)
            .ok_or("the link vanished while it was being started")?;
        link.refs += 1;
        let hold = LinkHold {
            links: Arc::clone(self),
            host: host.to_string(),
            gen: link.gen,
            linger: None,
        };
        Ok((shared, ctl, failures, hold))
    }

    /// Start the link for `target`'s host if needed, take a hold on it, and wait (up to the Up
    /// timeout) until it is Up. ⚠️ Blocks: call from a worker, never a sync command.
    ///
    /// The hold is counted BEFORE the wait, under the same lock that found or started the link
    /// (M17 WP4 AC-0). The old `ensure`-then-`hold` pair left a window in which the host's last
    /// other session could stop the link, so the new session's hold counted nothing and its later
    /// drop decremented a different link.
    ///
    /// The first FAILED attempt after the call returns `Err(reason)` in plain words rather than
    /// waiting through the backoff, so the picker can say "could not resolve hostname" at once.
    /// The hold is dropped on every `Err`: if nothing else holds the link, it stops, so a failed
    /// open leaves nothing retrying in the background.
    pub fn ensure_and_hold(
        self: &Arc<Self>,
        target: &ValidTarget,
    ) -> Result<(LinkInfo, LinkHold), String> {
        let host = target.host();
        let (shared, ctl, failures_at_start, hold) = self.start_and_hold(host)?;
        #[cfg(test)]
        std::thread::sleep(self.pause_after_start);
        // On `Err` the hold drops here, after the state lock inside is released.
        let info = self.wait_first_up(host, &shared, ctl, failures_at_start)?;
        Ok((info, hold))
    }

    /// Wait until `shared` is Up, or until an attempt fails AFTER `failures_at_start`, or the Up
    /// timeout passes.
    fn wait_first_up(
        &self,
        host: &str,
        shared: &Shared,
        ctl: PathBuf,
        failures_at_start: u64,
    ) -> Result<LinkInfo, String> {
        let deadline =
            Instant::now() + self.up_timeout + Duration::from_secs(CONNECT_TIMEOUT_S as u64);
        let mut g = shared.inner.lock().map_err(|_| "link state poisoned")?;
        loop {
            match &g.state {
                LinkState::Up => {
                    if let Some(home) = &g.home {
                        return Ok(LinkInfo {
                            control_path: ctl,
                            home: home.clone(),
                        });
                    }
                }
                LinkState::Lost { reason } if g.failures > failures_at_start => {
                    return Err(reason.clone());
                }
                LinkState::Down => return Err(format!("the link to {host} was stopped")),
                _ => {}
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("the link to {host} did not come up in time"));
            }
            g = shared
                .cv
                .wait_timeout(g, deadline - now)
                .map_err(|_| "link state poisoned")?
                .0;
        }
    }

    /// One hold on `host`'s link `gen` ended. When it was the last, the link is stopped: at once,
    /// or, for a lingering hold, after `linger` if nothing has taken a new hold by then.
    ///
    /// ⚠️ A hold whose link is gone, or was replaced by a newer one (another `gen`), releases
    /// NOTHING. The count and the stop are decided under one lock, so a hold taken meanwhile on
    /// the same link always keeps it.
    fn release(self: &Arc<Self>, host: &str, gen: u64, linger: Option<Duration>) {
        let last = match self.links.lock() {
            Ok(mut links) => match links.get_mut(host) {
                Some(l) if l.gen == gen => {
                    l.refs = l.refs.saturating_sub(1);
                    l.refs == 0
                }
                _ => false,
            },
            Err(_) => false,
        };
        if !last {
            return;
        }
        match linger {
            None => self.stop_if_unheld(host, gen),
            Some(after) => {
                let weak = Arc::downgrade(self);
                let owned = host.to_string();
                let spawned = std::thread::Builder::new()
                    .name(format!("remote-link-linger-{}", hash8(host)))
                    .spawn(move || {
                        std::thread::sleep(after);
                        if let Some(reg) = weak.upgrade() {
                            reg.stop_if_unheld(&owned, gen);
                        }
                    });
                if spawned.is_err() {
                    // No timer thread: stop now rather than leave an unheld link running.
                    self.stop_if_unheld(host, gen);
                }
            }
        }
    }

    /// How many holds count on `host`'s link. Tests only.
    #[cfg(test)]
    pub fn refs(&self, host: &str) -> usize {
        self.links
            .lock()
            .ok()
            .and_then(|l| l.get(host).map(|l| l.refs))
            .unwrap_or(0)
    }

    /// M18 WP6 — the local argv of a long streaming run over `host`'s master (a remote install):
    /// [`master_only_exec_argv`], so a dead master fails it at once instead of a direct connect.
    /// The caller runs it through `run_streaming_abortable`, never [`Self::exec`]'s 10 s capture.
    pub fn master_run_argv(&self, host: &str, remote_command: &str) -> Vec<String> {
        master_only_exec_argv(&control_path(&self.app_data, host), host, remote_command)
    }

    /// M18 WP6 (D8): take a hold on `host`'s link ONLY if it is Up now, with the remote `$HOME` the
    /// link printed at connect. `None` when there is no link, it is not Up, or its home is not
    /// known yet. It never starts or waits for a link (§R.5: Settings never brings one up), so it
    /// is a pair of short lock reads, safe on the main thread.
    ///
    /// For a run that must outlive the workspace that brought the link up (a remote install): the
    /// hold keeps the link from stopping under it when that workspace closes mid-run.
    pub fn hold_if_up(self: &Arc<Self>, host: &str) -> Option<(LinkHold, String)> {
        let mut links = self.links.lock().ok()?;
        let link = links.get_mut(host)?;
        let home = {
            let g = link.shared.inner.lock().ok()?;
            match (&g.state, &g.home) {
                (LinkState::Up, Some(home)) => home.clone(),
                _ => return None,
            }
        };
        link.refs += 1;
        let hold = LinkHold {
            links: Arc::clone(self),
            host: host.to_string(),
            gen: link.gen,
            linger: None,
        };
        Some((hold, home))
    }

    /// `host`'s current link state, if a link exists.
    pub fn state(&self, host: &str) -> Option<LinkState> {
        let links = self.links.lock().ok()?;
        let l = links.get(host)?;
        let state = l.shared.inner.lock().ok()?.state.clone();
        Some(state)
    }

    /// Block until `host`'s link is Up again, for a remote session that lost its terminal (M17
    /// WP3 Phase 5). Unlike [`Self::ensure_and_hold`] this waits THROUGH failed attempts: the worker
    /// keeps retrying with backoff while a session holds the link, and a passive drop must reconnect
    /// (R-2). Returns `Err` when the link is stopped (no link, or Down) or `cancelled()` turns
    /// true (the workspace was closed meanwhile).
    ///
    /// ⚠️ Waits on the link's own condvar (every state change notifies it); the slice only bounds
    /// how late a cancel is noticed. ⚠️ Blocks: call from a worker thread.
    pub fn wait_up(&self, host: &str, cancelled: &dyn Fn() -> bool) -> Result<LinkInfo, String> {
        let stopped = || format!("the link to {host} was stopped");
        let (shared, ctl) = {
            let links = self.links.lock().map_err(|_| "link registry poisoned")?;
            let l = links.get(host).ok_or_else(stopped)?;
            (Arc::clone(&l.shared), l.control_path.clone())
        };
        let mut g = shared.inner.lock().map_err(|_| "link state poisoned")?;
        loop {
            match &g.state {
                LinkState::Up => {
                    if let Some(home) = &g.home {
                        return Ok(LinkInfo {
                            control_path: ctl,
                            home: home.clone(),
                        });
                    }
                }
                LinkState::Down => return Err(stopped()),
                _ => {}
            }
            if cancelled() || shared.stopped() {
                return Err(stopped());
            }
            g = shared
                .cv
                .wait_timeout(g, WAIT_UP_SLICE)
                .map_err(|_| "link state poisoned")?
                .0;
        }
    }

    /// Stop `host`'s link `gen` if no hold counts on it. Decided and removed under one lock.
    fn stop_if_unheld(&self, host: &str, gen: u64) {
        let link = match self.links.lock() {
            Ok(mut links) => match links.get(host) {
                Some(l) if l.gen == gen && l.refs == 0 => links.remove(host),
                _ => None,
            },
            Err(_) => None,
        };
        if let Some(l) = link {
            halt(&l);
        }
    }

    /// Stop `host`'s link: its master is killed NOW (by process group), and the worker winds
    /// down on its own and reports Down.
    ///
    /// ⚠️ Does not join the worker. The worker may be inside a pre-connect exec (up to its 30 s
    /// deadline), and a join would hold the caller, at quit the whole teardown, that long. Killing
    /// the master's group here is what guarantees nothing outlives the app.
    ///
    /// Tests only since WP4 AC-0: production stops a link through its last hold
    /// ([`Self::stop_if_unheld`]) or at quit ([`Self::stop_all`]), never regardless of holds.
    #[cfg(test)]
    pub fn stop(&self, host: &str) {
        let link = self.links.lock().ok().and_then(|mut l| l.remove(host));
        if let Some(l) = link {
            halt(&l);
        }
    }

    /// Stop every link (app quit).
    pub fn stop_all(&self) {
        let all: Vec<Link> = match self.links.lock() {
            Ok(mut l) => l.drain().map(|(_, v)| v).collect(),
            Err(_) => return,
        };
        for l in &all {
            halt(l);
        }
    }

    /// The last connect's remote hook install failure for `host`, in plain words (M17 WP4), or
    /// `None` when it worked or no link exists. A short lock read: safe on the main thread.
    pub fn hook_warning(&self, host: &str) -> Option<String> {
        let links = self.links.lock().ok()?;
        let l = links.get(host)?;
        let g = l.shared.inner.lock().ok()?;
        g.hook_warning.clone()
    }

    /// Run `remote_command` (shell text for the remote login shell, built by `remote_cmd`) over
    /// `target`'s master. ⚠️ Blocks for up to `timeout_ms`.
    pub fn exec(
        &self,
        target: &ValidTarget,
        remote_command: &str,
        timeout_ms: u64,
    ) -> Result<String, RunError> {
        let ctl = control_path(&self.app_data, target.host());
        run_captured(
            command_from(&exec_argv(&ctl, target.host(), remote_command)),
            "",
            timeout_ms,
        )
    }

    /// A close-path exec: run `remote_command` only when `target`'s link is Up, and only over the
    /// master ([`master_only_exec_argv`]). A quit joins these on the main thread, so a link that
    /// is not Up must cost nothing, and a stale Up (the master died inside the worker's poll) must
    /// fail fast rather than connect directly. ⚠️ With the link Up it still blocks up to
    /// `timeout_ms` (a master alive over a dead network, until keep-alive notices).
    fn close_exec(
        &self,
        target: &ValidTarget,
        remote_command: &str,
        timeout_ms: u64,
    ) -> Result<String, CloseExecError> {
        if self.state(target.host()) != Some(LinkState::Up) {
            return Err(CloseExecError::LinkNotUp);
        }
        let ctl = control_path(&self.app_data, target.host());
        run_captured(
            command_from(&master_only_exec_argv(&ctl, target.host(), remote_command)),
            "",
            timeout_ms,
        )
        .map_err(CloseExecError::Run)
    }

    /// M17 WP7 — a READ over the master (`crate::remote_fs`: the Docs panel, Recycle's baseline, the
    /// poller). The close path's shape, deliberately: Up-only and master-only, so a read while the
    /// link is down costs nothing and NEVER connects directly ([`NO_DIRECT_FALLBACK`]; a poll every
    /// few seconds through [`Self::exec`] would turn a drop into a direct ssh each tick).
    /// ⚠️ Blocks up to `timeout_ms` while the link is Up.
    pub fn master_exec(
        &self,
        target: &ValidTarget,
        remote_command: &str,
        timeout_ms: u64,
    ) -> Result<String, CloseExecError> {
        self.close_exec(target, remote_command, timeout_ms)
    }
}

/// `ssh`'s answer to "connect without the master": a proxy that exits at once. ssh only runs a
/// ProxyCommand for a NEW connection, never for a mux session, so with a live master this is
/// inert and with a dead one the terminal fails fast (255) instead of connecting directly.
pub const NO_DIRECT_FALLBACK: &str = "ProxyCommand=/usr/bin/false";

/// The local argv of a remote TERMINAL: `ssh -tt` over the host's master, running
/// `remote_command` (built by `remote_cmd::tmux_new_command` or, on a reconnect,
/// `tmux_attach_command`). The PTY runs this in place of `claude`, so a remote workspace runs no
/// local CC at all.
///
/// ⚠️ Terminals ONLY ride the master ([`NO_DIRECT_FALLBACK`]). With `ControlMaster=no` alone, ssh
/// silently connects DIRECTLY when the master's socket is stale or gone (WP3 Phase 5 verify-self:
/// a reconnect raced the link worker's 200 ms poll, read a stale Up and re-attached over its own
/// connection, outside the link and with no keep-alive). Failing instead lets the reconnect wait
/// for the link like everything else. Side-channel execs ([`exec_argv`]) keep the fallback on
/// purpose: they are short and bounded by `ConnectTimeout`. The close path's are the exception
/// ([`master_only_exec_argv`]): a quit joins them on the main thread.
pub fn terminal_argv(ctl: &Path, host: &str, remote_command: &str) -> Vec<String> {
    vec![
        "/usr/bin/ssh".into(),
        "-S".into(),
        ctl.display().to_string(),
        "-o".into(),
        "ControlMaster=no".into(),
        "-o".into(),
        NO_DIRECT_FALLBACK.into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-tt".into(),
        "--".into(),
        host.to_string(),
        remote_command.to_string(),
    ]
}

/// A hold on a host's link: a remote session's (taken at spawn), or the open check's (for its own
/// duration). Taken only through [`LinkRegistry::ensure_and_hold`], released when dropped, so the
/// last hold to go stops the link without any caller remembering to.
pub struct LinkHold {
    links: Arc<LinkRegistry>,
    host: String,
    /// The link this hold counted on ([`Link::gen`]).
    gen: u64,
    /// `None`: when this is the last hold, the link stops at once (a session's close, R-1).
    /// `Some(d)`: it stops `d` later unless a new hold arrived meanwhile (a successful open check,
    /// whose open follows within a second; see [`Self::linger`]).
    linger: Option<Duration>,
}

impl LinkHold {
    /// When this hold is the last to go, keep the link up for `after` before stopping it, so a
    /// hold taken in that window (the open that follows a successful open check) finds it Up
    /// instead of tearing it down and connecting again.
    pub fn linger(mut self, after: Duration) -> Self {
        self.linger = Some(after);
        self
    }
}

impl Drop for LinkHold {
    fn drop(&mut self) {
        self.links.release(&self.host, self.gen, self.linger);
    }
}

impl LinkRegistry {
    /// Take `session`'s pane out of tmux copy-mode over the master (arch §C.1/§E), so the next
    /// keys Claudesk types reach CC. A close-path exec ([`Self::close_exec`]): nothing runs unless
    /// the link is Up. ⚠️ Blocks up to [`EXEC_TIMEOUT_MS`] when it is.
    pub fn cancel_copy_mode(
        &self,
        target: &ValidTarget,
        session: &str,
    ) -> Result<(), CloseExecError> {
        let cmd = crate::remote_cmd::tmux_cancel_copy_mode_command(
            crate::remote_cmd::tmux_server(&self.identifier),
            session,
        );
        self.close_exec(target, &cmd, EXEC_TIMEOUT_MS).map(|_| ())
    }

    /// Before an injection into `session`'s pane: wait for the pane's bracketed-paste mode,
    /// then leave copy-mode, in one exec. `Err` in plain words when the pane never got ready or
    /// the exec failed; the caller then sends NOTHING (a split send or a swallowed command would
    /// be worse than a refusal). ⚠️ Blocks up to `max_polls` × 0.2 s + [`EXEC_TIMEOUT_MS`].
    pub fn prepare_inject(
        &self,
        target: &ValidTarget,
        session: &str,
        max_polls: u32,
    ) -> Result<(), String> {
        let cmd = crate::remote_cmd::tmux_prepare_inject_command(
            crate::remote_cmd::tmux_server(&self.identifier),
            session,
            max_polls,
        );
        let wait_ms = u64::from(max_polls) * 200;
        match self.exec(target, &cmd, wait_ms + EXEC_TIMEOUT_MS) {
            Ok(out) => match crate::remote_cmd::parse_ready(&out) {
                Some(true) => Ok(()),
                Some(false) => Err(format!(
                    "Claude Code on {} isn't ready for input yet (waited {}s)",
                    target.host(),
                    wait_ms / 1000
                )),
                None => Err(format!("{} gave no readiness answer", target.host())),
            },
            Err(e) => Err(format!("could not reach {}: {e}", target.host())),
        }
    }

    /// Mark `session` as being closed until the returned guard drops (M17 WP4). Taken by a remote
    /// session's `kill` for its whole teardown, the remote end included.
    pub fn begin_close(self: &Arc<Self>, session: &str) -> ClosingGuard {
        if let Ok(mut c) = self.closing.lock() {
            *c.entry(session.to_string()).or_insert(0) += 1;
        }
        ClosingGuard {
            links: Arc::clone(self),
            session: session.to_string(),
        }
    }

    /// Wait until no close of `session` is in flight, up to `timeout`. `true` when none is (at once
    /// or in time). ⚠️ Blocks: the spawn calls it on its blocking worker.
    pub fn wait_not_closing(&self, session: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let Ok(mut c) = self.closing.lock() else {
            return false;
        };
        loop {
            if !c.contains_key(session) {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            c = match self.closing_cv.wait_timeout(c, deadline - now) {
                Ok((g, _)) => g,
                Err(_) => return false,
            };
        }
    }

    /// End `session` on the remote (R-1, M17 WP4): wait for it to exit after the close's `/exit`,
    /// then kill it if it did not. A close-path exec ([`Self::close_exec`]): with the link not Up
    /// nothing runs and the remote session keeps running (WP5's end-intent). ⚠️ Blocks up to
    /// `END_POLLS` × 0.2 s + [`EXEC_TIMEOUT_MS`] when it is Up.
    pub fn end_session(
        &self,
        target: &ValidTarget,
        session: &str,
    ) -> Result<String, CloseExecError> {
        let cmd = crate::remote_cmd::tmux_end_session_command(
            crate::remote_cmd::tmux_server(&self.identifier),
            session,
        );
        let wait_ms = u64::from(crate::remote_cmd::END_POLLS) * 200;
        self.close_exec(target, &cmd, wait_ms + EXEC_TIMEOUT_MS)
    }

    /// Leave `notice` for the workspace the open of `key` creates (replacing an older one), or
    /// clear it (`None`).
    pub fn set_open_notice(&self, key: &str, notice: Option<String>) {
        if let Ok(mut n) = self.open_notices.lock() {
            match notice {
                Some(text) => {
                    n.insert(key.to_string(), text);
                }
                None => {
                    n.remove(key);
                }
            }
        }
    }

    /// Record whether the remote trusts `key`'s folder (the open check's answer).
    pub fn set_open_trust(&self, key: &str, trusted: bool) {
        if let Ok(mut t) = self.open_trust.lock() {
            t.insert(key.to_string(), trusted);
        }
    }

    /// Whether the last open check found `key`'s folder trusted. No answer is `false` (D4). A
    /// short lock read: safe on the main thread.
    pub fn open_trust(&self, key: &str) -> bool {
        self.open_trust
            .lock()
            .is_ok_and(|t| t.get(key).copied().unwrap_or(false))
    }

    /// M18 WP2: record whether the remote account accepted the bypass warning (the open check's
    /// answer for `key`).
    pub fn set_open_bypass(&self, key: &str, accepted: bool) {
        if let Ok(mut t) = self.open_bypass.lock() {
            t.insert(key.to_string(), accepted);
        }
    }

    /// M18 WP2: whether the last open check found the bypass warning accepted for `key`'s account.
    /// No answer is `false` (D4). A short lock read: safe on the main thread.
    pub fn open_bypass(&self, key: &str) -> bool {
        self.open_bypass
            .lock()
            .is_ok_and(|t| t.get(key).copied().unwrap_or(false))
    }

    /// Take `key`'s open notice (once). A short lock read: safe on the main thread.
    pub fn take_open_notice(&self, key: &str) -> Option<String> {
        self.open_notices.lock().ok()?.remove(key)
    }

    /// M18 WP4: report every substrate change to `sink` (the app's `remote-substrate` emit).
    ///
    /// ⚠️ Ordering invariant: install the sink BEFORE the first `set_substrate`. A change reported
    /// while no sink is installed is dropped silently. Today `init` installs it synchronously,
    /// before any link can probe a host, so nothing is lost.
    pub fn set_substrate_sink(&self, sink: SubstrateSink) {
        if let Ok(mut s) = self.substrate_sink.lock() {
            *s = Some(sink);
        }
    }

    /// M18 WP4 (D5): record `host`'s substrate from an open check that probed it. Reports a CHANGE
    /// (and only a change) to the sink, after the lock is released. Returns whether it changed.
    pub fn set_substrate(&self, host: &str, value: HostSubstrate) -> bool {
        let changed = match self.substrates.lock() {
            Ok(mut m) => {
                if m.get(host) == Some(&value) {
                    false
                } else {
                    m.insert(host.to_string(), value.clone());
                    true
                }
            }
            Err(_) => false,
        };
        if changed {
            let sink = self.substrate_sink.lock().ok().and_then(|s| s.clone());
            if let Some(sink) = sink {
                sink(SubstrateEvent {
                    host: host.to_string(),
                    substrate: value,
                });
            }
        }
        changed
    }

    /// M18 WP4: `host`'s substrate, or [`HostSubstrate::Unknown`] when never probed. A short lock
    /// read: safe on the main thread.
    pub fn substrate(&self, host: &str) -> HostSubstrate {
        self.substrates
            .lock()
            .ok()
            .and_then(|m| m.get(host).cloned())
            .unwrap_or(HostSubstrate::Unknown)
    }

    /// M18 WP4: every probed host's substrate (the picker's one seed). A short lock read.
    pub fn substrates(&self) -> HashMap<String, HostSubstrate> {
        self.substrates
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default()
    }

    /// The identifier this registry deploys under (`~/.claudesk/<identifier>/`).
    pub fn identifier(&self) -> &str {
        &self.identifier
    }
}

/// A close in flight ([`LinkRegistry::begin_close`]); dropping it ends the mark and wakes waiters.
pub struct ClosingGuard {
    links: Arc<LinkRegistry>,
    session: String,
}

impl Drop for ClosingGuard {
    fn drop(&mut self) {
        if let Ok(mut c) = self.links.closing.lock() {
            if let Some(n) = c.get_mut(&self.session) {
                *n -= 1;
                if *n == 0 {
                    c.remove(&self.session);
                }
            }
        }
        self.links.closing_cv.notify_all();
    }
}

/// Dropping the registry stops every link, so a master never outlives its owner: at app exit
/// (belt to `perform_quit_teardown`), and in a test that panics mid-way (a failing live test once
/// left an `ssh -M` running).
impl Drop for LinkRegistry {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[cfg(test)]
mod tests;
