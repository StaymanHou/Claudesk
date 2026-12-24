//! Embedded Claude Code session — PTY-backed CC running inside a workspace.
//!
//! WP7. Replaces the WP5 mock terminal with a real `claude --dangerously-skip-permissions`
//! process spawned in a `portable-pty` (the WP2-proven mechanism), bridged to the
//! frontend xterm.js pane via Tauri events.
//!
//! ## Layout (mirrors `config_store/`'s pure-core / IPC-shell split)
//! - **[`CcSession`] trait** — Claudesk's stable seam for "how we drive CC"
//!   (`docs/product/arch.md:110`, `CLAUDE.md` → "`CcSession` trait is a stable
//!   seam"). Phase 1 has the one impl, [`PtyCcSession`]; Phase 2 will add
//!   `state_events()` + `recycle()`; a future `SdkCcSession` could swap in.
//! - **[`PtyCcSession`]** — the concrete `portable-pty` impl. A reader thread pumps
//!   PTY output → base64 → a `cc-output-<sid>` Tauri event; on EOF it emits
//!   `cc-exit-<sid>`. Input/resize/kill go through the master handle.
//! - **[`SessionRegistry`]** — owns the live sessions keyed by id. Its id-minting
//!   and insert/get/remove logic is unit-testable without spawning a real `claude`.
//! - **[`commands`]** — thin Tauri command wrappers (the only IPC surface); resolve
//!   the registry from `State`, map [`CcError`] → `String` for IPC.
//!
//! ## Load-bearing constraint (`SURFACE-2026-06-16-CC-SLASH-COMMANDS-NEED-CR-NOT-LF`)
//! CC's TUI runs in raw mode: `\n` (LF) is a literal character, `\r` (CR, `0x0d`)
//! is Enter. Every Claudesk-originated slash command MUST end in `\r`.
//! [`slash_command_bytes`] is the single helper that enforces this; the shutdown
//! path (`/exit\r`) and any Phase 2 injection go through it.

pub mod commands;
mod remote;

use remote::{on_inner_exit, RemoteShared};
pub use remote::{
    remote_cap_refusal, short_host, RemoteCcSession, RemoteExit, RemoteOpen, RemoteSpawn,
};

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use thiserror::Error;

use crate::agent::{agent_caps, Agent, AgentCli, PermissionFlag, ResumeFlag};

/// CC's `--permission-mode` flag. A CC session's permission behavior is chosen once
/// per process via this flag (see [`build_agent_argv`]); the value is one of
/// [`CcPermissionMode`]'s wire strings.
const CC_ARG_PERMISSION_MODE: &str = "--permission-mode";
/// CC's `--model` flag (M11.5 WP1). Passed ONLY when a project sets an override — see
/// the asymmetry note on [`build_agent_argv`]. `claude --help`: *"Provide an alias for the
/// latest model (e.g. 'fable', 'opus', or 'sonnet') or a model's full name (e.g.
/// 'claude-fable-5')."*
const CC_ARG_MODEL: &str = "--model";
/// CC's `-c`/`--continue` flag — **M12 WP3 Phase 4, the auto-resume argv arm.**
///
/// ⚠️ **This is deliberately a SPAWN FLAG and not an injected slash command.** Phase 1's
/// probe established that a bare `/resume` typed into the TUI opens an **interactive modal
/// session picker** ("Resume session", "1 of 17", a search box, "Esc to cancel") rather than
/// resuming anything, which would strand the user in a keyboard modal on every unclean
/// re-open — strictly worse than firing nothing. There is no `/continue` slash command
/// either; CC's autocomplete lists one entry, `/resume (continue)`, for the same picker.
///
/// `--continue` was verified live to restore the prior conversation **non-interactively** and
/// land at a ready prompt. Because it is present at `execvp` time, this arm needs **no
/// injection and no settle delay** — which is why it is the *safe* arm and why the
/// milestone's riskiest mechanism (composing input on the app's own initiative) covers only
/// the `/session-restore` arm.
const CC_ARG_CONTINUE: &str = "--continue";

/// The Claude Code permission mode a spawned CC session runs under — the full
/// `--permission-mode` choice set from `claude --help` (friend-requested, replacing the
/// earlier yolo on/off boolean). The setting is app-global, persisted in
/// `AppSettings.cc_permission_mode`, read at spawn time (a change takes effect on the
/// NEXT `cc_spawn`, since the flag is fixed once per CC process).
///
/// Serializes camelCase to match CC's own `--permission-mode` values **byte-for-byte**
/// (`"default"`, `"plan"`, `"acceptEdits"`, `"auto"`, `"dontAsk"`, `"bypassPermissions"`)
/// — the serialized string is passed straight to the CLI, and the TS union in
/// `src/cc/permissionMode.ts` mirrors these same strings across the IPC boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CcPermissionMode {
    /// Normal permission prompts (CC's out-of-the-box behavior). The Claudesk default
    /// when unset / first run.
    #[default]
    #[serde(rename = "default")]
    Default,
    /// Plan mode — CC plans without making edits until approved.
    #[serde(rename = "plan")]
    Plan,
    /// Auto-accept file edits; still prompts for other actions.
    #[serde(rename = "acceptEdits")]
    AcceptEdits,
    /// Auto mode — CC auto-selects permission decisions without prompting (broader than
    /// `acceptEdits`, which only auto-accepts edits; still bounded by CC's own policy, unlike
    /// `bypassPermissions`).
    #[serde(rename = "auto")]
    Auto,
    /// Suppress permission prompts — CC proceeds without asking. Narrower than
    /// `bypassPermissions` (which removes the checks entirely); this just stops the prompting.
    #[serde(rename = "dontAsk")]
    DontAsk,
    /// Bypass all permission checks — the old "yolo" behavior
    /// (`--dangerously-skip-permissions` equivalent).
    #[serde(rename = "bypassPermissions")]
    BypassPermissions,
}

impl CcPermissionMode {
    /// The wire string CC's `--permission-mode` flag expects (identical to the serde
    /// rename). Kept as an explicit method so [`build_agent_argv`] doesn't round-trip through
    /// serde just to get the CLI token.
    pub fn as_flag_value(self) -> &'static str {
        match self {
            CcPermissionMode::Default => "default",
            CcPermissionMode::Plan => "plan",
            CcPermissionMode::AcceptEdits => "acceptEdits",
            CcPermissionMode::Auto => "auto",
            CcPermissionMode::DontAsk => "dontAsk",
            CcPermissionMode::BypassPermissions => "bypassPermissions",
        }
    }
}
/// Chunk size for the PTY reader. WP2 saw multi-KB redraws; 4 KB matches the probe.
const READ_CHUNK: usize = 4096;
/// Fallback shell for the WP9 second-terminal panel when `$SHELL` is unset (macOS
/// default login shell since Catalina). Used by [`resolve_shell_argv`].
const DEFAULT_SHELL: &str = "/bin/zsh";

/// Timing + signal policy for [`PtyCcSession::kill`] (M10.5 WP3). Extracted as a value
/// so the *sequence* — how long we wait for a clean exit, then which signals in what
/// order — is asserted in a unit test without a real PTY or wall-clock (`Instant`).
///
/// **Why SIGHUP, not SIGTERM (the load-bearing choice):** an interactive login shell
/// (`zsh -l -i`, the WP9 terminal) writes its command history to `HISTFILE` only on a
/// *clean or hangup* exit — the operator's zsh has `SHARE_HISTORY`/`INC_APPEND_HISTORY`
/// off (system-default `/etc/zshrc`), so history is NOT saved incrementally. Verified
/// (M10.5 WP3) against a real `zsh -l -i` idle at the prompt: **SIGHUP saves history**
/// (its default hangup handler runs the save, ~20ms); **SIGTERM / SIGINT / SIGKILL lose
/// it**. So closing a workspace/app without typing `exit` must deliver **SIGHUP** (with a
/// grace window for the save) — otherwise the user silently loses their shell history
/// (the primary bug this WP fixes). SIGHUP is also the semantically-correct "your
/// terminal closed" signal every login shell (zsh, bash) is built to handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KillTiming {
    /// How long to poll `try_wait` after writing `exit_command\r`, giving an *idle*
    /// interactive session a chance to exit cleanly on its own (the fastest, nicest path
    /// — and the shell saves its own history). A *busy* session won't read the command;
    /// we fall through to signals fast. Was 3000ms pre-WP3 (wasted on every busy close).
    exit_poll: Duration,
    /// How long to poll `try_wait` after `killpg(SIGHUP)` before escalating to SIGKILL.
    /// Sized for the ~20ms history save + generous margin.
    hup_grace: Duration,
}

/// The default kill timing. `exit_poll` 500ms (down from 3000ms — a busy session never
/// reads the exit command, so the old full 3s grace was pure latency on every close);
/// `hup_grace` 300ms (~15× the observed ~20ms zsh history-save). Worst-case forced path
/// is ~800ms, well under the ≤~1s target.
const DEFAULT_KILL_TIMING: KillTiming = KillTiming {
    exit_poll: Duration::from_millis(500),
    hup_grace: Duration::from_millis(300),
};

/// One step in the [`PtyCcSession::kill`] sequence — the *pure* description the executor
/// walks, so the ordered sequence is unit-testable without spawning a process. See
/// [`kill_steps`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KillStep {
    /// Write `exit_command\r` and poll `try_wait` for `exit_poll` — return on reap.
    CleanExitAttempt(Duration),
    /// `killpg(pgid, SIGHUP)` to the whole process group, then poll `try_wait` for
    /// `hup_grace` — return on reap. Saves shell history + reaps subagents.
    HupGroupThenGrace(Duration),
    /// `killpg(pgid, SIGKILL)` to the whole process group — anything that ignored SIGHUP.
    KillGroup,
    /// Final `try_wait`/`wait` to reap the leader zombie so the reader thread hits EOF and
    /// `cc-exit-<id>` fires.
    ReapLeader,
}

/// The ordered kill sequence for a given timing (pure — no I/O). The executor in
/// [`PtyCcSession::kill`] walks exactly this, short-circuiting on an early reap. Kept
/// separate from the executor so a test can assert the *policy* (order + durations)
/// independent of any real PTY.
fn kill_steps(timing: KillTiming) -> [KillStep; 4] {
    [
        KillStep::CleanExitAttempt(timing.exit_poll),
        KillStep::HupGroupThenGrace(timing.hup_grace),
        KillStep::KillGroup,
        KillStep::ReapLeader,
    ]
}

/// M17 WP5 (Detach) — the kill sequence WITHOUT the clean-exit step: the terminal's process group
/// is hung up, never asked to `/exit`. For a remote terminal that ends the local `ssh` client only,
/// so the tmux client detaches and the remote CC keeps running (AC-4.1). Pure, like
/// [`kill_steps`], and derived from it so the two can only differ by that one step.
fn hang_up_steps(timing: KillTiming) -> [KillStep; 3] {
    let [clean, hup, kill, reap] = kill_steps(timing);
    debug_assert!(matches!(clean, KillStep::CleanExitAttempt(_)));
    [hup, kill, reap]
}

/// How one spawned process is asked to exit, and how long each teardown step waits for it.
/// M19 WP3: per agent ([`AgentCli`]), because shutdown times differ (an `agy` needs longer than
/// Claude Code on both `/exit` and SIGHUP); the login shell keeps [`DEFAULT_KILL_TIMING`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExitSpec {
    /// Typed (plus CR) as the clean-exit attempt.
    command: &'static str,
    timing: KillTiming,
    /// The message when the program is not on PATH ([`classify_spawn_error`]).
    not_found: &'static str,
}

impl ExitSpec {
    /// An agent's exit, from its CLI descriptor.
    const fn for_agent(cli: &AgentCli) -> ExitSpec {
        ExitSpec {
            command: cli.exit_command,
            timing: KillTiming {
                exit_poll: cli.exit_window,
                hup_grace: cli.hup_grace,
            },
            not_found: cli.not_found,
        }
    }
}

/// The login shell's exit: `exit` (a shell would print "command not found" for `/exit`) with the
/// M10.5 timing, sized for zsh's ~20 ms history save.
const SHELL_EXIT: ExitSpec = ExitSpec {
    command: "exit",
    timing: DEFAULT_KILL_TIMING,
    not_found: SHELL_NOT_FOUND_MSG,
};

/// Send `sig` to the **process group** led by `pgid` (a `killpg`, i.e. `kill(-pgid, sig)`).
/// `pgid` is the child's PID, which equals its PGID because portable-pty spawns the child
/// as a `setsid` session/group leader — so this reaches CC/the shell AND every descendant
/// in the group (subagents, backgrounded jobs) in one signal. Best-effort: a failure
/// (e.g. the group already gone — ESRCH) is ignored, matching the kill path's best-effort
/// contract; the subsequent `try_wait`/SIGKILL step resolves the outcome. macOS-only.
fn signal_group(pgid: libc::pid_t, sig: libc::c_int) {
    // Negative pid => the process group whose id is |pid| (POSIX `kill(2)` / `killpg(3)`).
    unsafe {
        libc::kill(-pgid, sig);
    }
}

/// User-facing guidance shown when `claude` is not on `PATH`. The frontend overlay
/// renders this verbatim, so it must read as actionable help, not an OS error code.
/// The not-found message for the right-panel login shell. Before M19 WP3 the shell reused Claude
/// Code's message, which named the wrong program; the agent messages now live on
/// [`AgentCli::not_found`], so the shell gets its own.
const SHELL_NOT_FOUND_MSG: &str = "Your login shell ($SHELL) was not found. \
Check that $SHELL points at an installed shell, then reopen the terminal.";

/// Errors crossing the `cc_session` boundary. Tauri commands map these to `String`.
#[derive(Debug, Error)]
pub enum CcError {
    /// `claude` is not on `PATH`. Carries the friendly, actionable guidance the
    /// frontend overlay shows verbatim (NOT a raw `os error 2`). The single
    /// most-common spawn failure on a fresh machine, so it gets its own variant.
    #[error("{0}")]
    CcNotFound(String),
    /// `claude` could not be spawned for some other reason (pty open failed, etc.).
    #[error("failed to spawn Claude Code: {0}")]
    Spawn(String),
    /// No live session with the given id (already exited, or never existed).
    #[error("no such session: {0}")]
    UnknownSession(String),
    /// A write/resize/kill on the PTY failed.
    #[error("PTY I/O error: {0}")]
    Io(String),
    /// The registry mutex was poisoned (a holder panicked).
    #[error("session registry lock poisoned")]
    Lock,
    /// F-b A.6 — the project names a profile that cannot be used: not listed, its directory is
    /// gone, or the profile list is unreadable. ⚠️ Refused BEFORE any PTY opens and before the
    /// unclean-exit flag is consumed; never degraded to the default profile. Carries the
    /// user-facing message verbatim.
    #[error("{0}")]
    Profile(String),
    /// M17 WP5 — the session cannot do what was asked (a local session has no Detach). Carries
    /// the user-facing message verbatim.
    #[error("{0}")]
    Unsupported(String),
    /// M19 WP3 — the row's agent cannot be started here: an agent value this build does not
    /// know, or an agent the target does not support (a basic-tier agent on a remote host).
    /// ⚠️ Refused BEFORE any PTY opens and before the unclean-exit flag is consumed; never
    /// degraded to another agent. Carries the user-facing message verbatim.
    #[error("{0}")]
    Agent(String),
}

/// Map a raw spawn-failure string to the right [`CcError`].
///
/// `portable_pty::spawn_command` surfaces a missing binary as an opaque error whose
/// message embeds the underlying OS "not found" text (on macOS: `No such file or
/// directory (os error 2)`). Showing that raw string to the user is useless; this
/// classifier promotes the not-found case to [`CcError::CcNotFound`] with actionable
/// guidance, and leaves every other spawn failure as [`CcError::Spawn`]. Pure (string
/// in, error out) so it is unit-testable without spawning a real `claude`.
///
/// `not_found` is the message for the program this spawn ran (M19 WP3: [`AgentCli::not_found`]
/// for an agent, [`SHELL_NOT_FOUND_MSG`] for the login shell), so a missing `agy` never says
/// "Claude Code was not found".
fn classify_spawn_error(raw: &str, not_found: &str) -> CcError {
    let lower = raw.to_lowercase();
    // The to_lowercase() is what makes the lowercase literal markers below safe — they
    // match case-insensitively against the lowered string, not by coincidence of the
    // raw message's casing.
    // macOS/Linux: "No such file or directory" / "os error 2"; be liberal so a
    // portable-pty message-shape change doesn't silently regress to the raw string.
    if lower.contains("no such file or directory")
        || lower.contains("os error 2")
        || lower.contains("not found")
        || lower.contains("cannot find")
    {
        CcError::CcNotFound(not_found.to_string())
    } else {
        CcError::Spawn(raw.to_string())
    }
}

/// Compose the bytes for a slash command, enforcing the CR-not-LF rule.
///
/// CC's raw-mode TUI treats `\n` as a literal character and `\r` (CR, `0x0d`) as
/// Enter — so a command must end in CR to actually execute. Writing `/cmd\n`
/// silently types-but-doesn't-run (`SURFACE-2026-06-16-CC-SLASH-COMMANDS-NEED-CR-NOT-LF`).
/// This is the single chokepoint for that rule; callers never hand-append the
/// terminator.
pub fn slash_command_bytes(command: &str) -> Vec<u8> {
    // Strip any caller-supplied trailing newline/CR so we don't double-terminate,
    // then append exactly one CR.
    let trimmed = command.trim_end_matches(['\r', '\n']);
    let mut bytes = trimmed.as_bytes().to_vec();
    bytes.push(b'\r');
    bytes
}

/// The explicit environment both the CC and shell spawns set. Shared so the two
/// spawn paths can't drift.
///
/// Two concerns, both driven by the fact that a Tauri app inherits a bare env:
/// - **Color TTY** (`TERM`/`COLORTERM`): a Tauri app has no inherited `TERM`, so the
///   spawned process must be told it's on a color-capable TTY (the WP2 finding —
///   `wp2-cc-pty-probe.md:67,176`).
/// - **UTF-8 locale** (`LANG`/`LC_ALL`): a Finder/Dock-launched `.app` inherits the
///   minimal **launchd** env, where `LANG` is **unset** → the spawned `claude`/shell
///   (and any child TUI) defaults to `LC_CTYPE=C` (ASCII/POSIX), which mangles UTF-8
///   output as `�` (M10.5 WP4, root cause C — confirmed via `launchctl getenv LANG`
///   returning empty). This only bites the installed build — `pnpm tauri:dev` inherits
///   the launching terminal's login-shell `LANG`, so it never reproduces in dev.
///   `LC_ALL` forces the locale over any inherited `LC_*`; `en_US.UTF-8` is present on
///   all macOS.
///
/// ⚠️ **DO NOT append to this array — it is deliberately fixed-size and SHARED with the raw
/// login shell.** Three callers: the CC spawn, [`PtyCcSession::spawn_shell`], and a test.
/// Widening it to carry a CC-only variable (the M12 WP4b trap) leaks that variable into the
/// user's interactive shell, which is not a CC session. CC-only environment is composed at
/// the CC call site by [`cc_spawn_env`] instead. Pinned by
/// `tests::color_tty_env_carries_nothing_beyond_color_and_locale`.
fn color_tty_env() -> [(&'static str, &'static str); 4] {
    [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("LANG", "en_US.UTF-8"),
        ("LC_ALL", "en_US.UTF-8"),
    ]
}

/// Resolve the argv for the WP9 second-terminal panel's login shell.
///
/// Prefers the user's `$SHELL` (so they get their normal prompt, aliases, and
/// rc files); falls back to [`DEFAULT_SHELL`] when it is unset or blank. The
/// shell is launched as an **interactive login** shell (`-l -i`) so it sources
/// the login + interactive rc chain (`.zprofile`/`.zshrc`, `.bash_profile`/`.bashrc`)
/// — without this an interactive panel would have a bare environment and no aliases.
///
/// Pure (env string in → argv out) so it is unit-testable without spawning a real
/// shell; the env read happens at the call site (`spawn_shell`) and is injected here.
pub fn resolve_shell_argv(env_shell: Option<String>) -> Vec<String> {
    let shell = match env_shell {
        Some(s) if !s.trim().is_empty() => s,
        _ => DEFAULT_SHELL.to_string(),
    };
    vec![shell, "-l".to_string(), "-i".to_string()]
}

/// Build the argv for an agent spawn from the persisted permission mode + per-project model.
///
/// ⚠️ **M19 WP3 — agent-parameterized, and it never compares agents.** It reads the agent's
/// [`AgentCli`] descriptor (binary, how a permission and a resume are spelled) and its caps
/// (`model_override`). Claude Code's argv is pinned byte-identical to the pre-M19 builder by
/// `claude_spawn_golden`. For the basic tier (`arch/agent-clis.md` §B): the bypass flag iff the
/// mode is `BypassPermissions`, no model ever, and a resume only as an explicit conversation id.
/// Everything below about `--permission-mode` and `--model` is the Claude ([`PermissionFlag::
/// ModeValue`]) arm.
///
/// Every mode maps to an explicit `--permission-mode <value>` pair (including
/// `Default` — passing `--permission-mode default` keeps the mapping uniform and makes
/// the chosen mode visible in the process args).
///
/// ⚠️ **ASSUMPTION, not a verified fact: that `--permission-mode default` is a harmless
/// no-op rather than distinct from omitting the flag.** It rests on `default` being one of
/// `claude --help`'s own listed values, never on an observed comparison of the two spawns.
/// It is load-bearing — every `Default`-mode session ships the flag — so if a CC release
/// ever makes explicit-`default` differ from absent, this uniformity becomes a behavior
/// change and the fix is the `--model` shape below (omit entirely when unset). Not pinned
/// by a test, because a test here would assert our own mapping, not CC's response to it.
///
/// Pure
/// (mode in → argv out) so the mapping is unit-testable without spawning a real
/// `claude`; the setting read happens at the call site ([`SessionRegistry::spawn`]).
///
/// **⚠️ `--model` is deliberately ASYMMETRIC with `--permission-mode`: it is omitted
/// ENTIRELY when unset, never passed with a placeholder value.** This is not an
/// oversight or an inconsistency to "fix". `--permission-mode` can be uniform because
/// every one of its states — `default` included — has a spellable flag value. The model
/// override's unset state means *"whatever CC itself is configured to use"*, and there
/// is no flag value that expresses deference: `--model default` would name a model that
/// does not exist, and `--model ""` is an invalid value. Omission is the only encoding
/// of "don't override", so an unset project must produce argv with no `--model` token at
/// all. Pinned by tests in this module.
///
/// A blank/whitespace value is treated as unset (defense in depth — `set_default_model`
/// already normalizes on the way in, but a hand-edited or older-build `projects.json`
/// could still carry one, and it must never become an argv token CC would reject).
///
/// ⚠️ **F-b — `mode: None` omits `--permission-mode` entirely**, and that is how a
/// non-default PROFILE spawns (operator ruling 2026-09-23, Phase 1 verify-human): the flag
/// overrides the profile's own `settings.json` `permissions.defaultMode`, and choosing that
/// posture is part of what a profile *is*. The "uniform" note above holds for the DEFAULT
/// profile only. See [`spawn_permission_mode`].
fn build_agent_argv(
    agent: Agent,
    mode: Option<CcPermissionMode>,
    model: Option<&str>,
    resume: &ResumeArg,
) -> Vec<String> {
    let cli = agent.cli();
    let mut argv = vec![cli.binary.to_string()];
    match cli.permission {
        PermissionFlag::ModeValue => {
            if let Some(mode) = mode {
                argv.push(CC_ARG_PERMISSION_MODE.to_string());
                argv.push(mode.as_flag_value().to_string());
            }
        }
        PermissionFlag::BypassOnly(flag) => {
            if mode == Some(CcPermissionMode::BypassPermissions) {
                argv.push(flag.to_string());
            }
        }
    }
    // The cap decides, not the row: an agent without `model_override` never gets the flag, even
    // if a stale or hand-edited row carries a model.
    if agent_caps(agent).model_override {
        if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
            argv.push(CC_ARG_MODEL.to_string());
            argv.push(model.to_string());
        }
    }
    // M12 WP3 Phase 4 — the auto-resume argv arm. Appended LAST so the flags that shape the
    // session (permission mode, model) are unaffected by whether this open resumes.
    // ⚠️ M19: a resume the agent does not speak spawns FRESH. In particular `Continue` never
    // reaches an agent whose resume is a conversation id (`agy -c` falls back to an ANCESTOR
    // directory's conversation, WP1 P3).
    match (cli.resume, resume) {
        (ResumeFlag::Continue, ResumeArg::Continue) => argv.push(CC_ARG_CONTINUE.to_string()),
        (ResumeFlag::ConversationId { flag_prefix, .. }, ResumeArg::Conversation(id))
            if !id.is_empty() =>
        {
            argv.push(format!("{flag_prefix}{id}"));
        }
        _ => {}
    }
    argv
}

/// M19 WP3 — what the argv resumes, after the per-agent resolution. [`ResumeArm`] is the
/// agent-neutral AUTHORIZATION (did this open earn a resume); this is what the agent's CLI is
/// told. Claude maps `ResumeArm::Continue` → [`ResumeArg::Continue`] (`--continue`); a
/// conversation-id agent maps it → [`ResumeArg::Conversation`] from the exact-key lookup
/// ([`exact_conversation_id`]), or [`ResumeArg::Fresh`] when there is no exact key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeArg {
    Fresh,
    Continue,
    Conversation(String),
}

/// M19 WP3 — the per-agent resume step, AFTER the agent-neutral [`resolve_resume_arm`]. Both
/// lookups are closures so a test can prove each agent asks only its own: the `--continue`
/// agent asks `has_transcript`; the conversation-id agent asks `conversation` and NEVER resumes
/// without an exact key. Neither is asked when the open earned no resume.
///
/// Why the transcript check (F-b probe P1.1 (2)): `claude --continue` in a config dir holding no
/// conversation for the cwd prints "No conversation found to continue" and **exits**, killing the
/// pane, so without a transcript the open degrades to a fresh session.
fn resolve_agent_resume(
    resume: ResumeFlag,
    arm: ResumeArm,
    has_transcript: impl FnOnce() -> bool,
    conversation: impl FnOnce() -> Option<String>,
) -> ResumeArg {
    if arm == ResumeArm::Fresh {
        return ResumeArg::Fresh;
    }
    match resume_target(resume, conversation) {
        Some(ResumeArg::Continue) if !has_transcript() => ResumeArg::Fresh,
        target => target.unwrap_or(ResumeArg::Fresh),
    }
}

/// What an agent resumes once an open has EARNED a resume, or `None` when it has nothing to
/// resume: the `--continue` agent always has its `--continue`; a conversation-id agent needs an
/// exact key (`conversation`, asked only for such an agent).
///
/// THE one copy of this rule. The spawn ([`resolve_agent_resume`]) and the picker's label
/// (`announce::announce_actions_with`) both call it, so the label cannot promise a resume the
/// click would refuse for want of a key. ⚠️ One difference is deliberate: the spawn also opens
/// fresh when the `--continue` agent has no transcript, which the label does not check (it would
/// cost a directory read per row; the click decides).
pub(crate) fn resume_target(
    resume: ResumeFlag,
    conversation: impl FnOnce() -> Option<String>,
) -> Option<ResumeArg> {
    match resume {
        ResumeFlag::Continue => Some(ResumeArg::Continue),
        ResumeFlag::ConversationId { .. } => conversation()
            .filter(|id| !id.is_empty())
            .map(ResumeArg::Conversation),
    }
}

/// Whether the `--continue` agent has a conversation to continue: [`resolve_agent_resume`]'s
/// `has_transcript`.
///
/// A REMOTE session's transcripts live on the remote, so its answer (`remote`, asked over the link
/// by the caller) is final and the local disk is never read. Locally the transcripts are under the
/// spawn's own config root: a profile's dir, else the default one under `home`. With neither there
/// is nowhere to look, so keep the arm rather than second-guess it.
fn has_transcript_to_continue(
    remote: Option<bool>,
    profile_dir: Option<&Path>,
    home: Option<&Path>,
    project_path: &Path,
) -> bool {
    if let Some(has) = remote {
        return has;
    }
    let root = match (profile_dir, home) {
        (Some(dir), _) => dir.to_path_buf(),
        (None, Some(home)) => crate::transcript::default_config_root(home),
        (None, None) => return true,
    };
    crate::transcript::has_any_transcript(&crate::transcript::transcript_dir_for(
        &root,
        project_path,
    ))
}

/// M19 WP3 — the conversation id for `project_path` in a `{ "<path>": "<id>" }` JSON cache, by
/// **EXACT key only** (`arch/agent-clis.md` §D): never an ancestor, never a prefix. `agy -c`'s
/// ancestor fallback (WP1 P3) is the defect this exists to avoid.
///
/// Two keys name the project directory itself, and both are tried, the REAL path first:
/// - the real path (`canonicalize`): what `agy` writes when its `$PWD` does not name its cwd,
///   which is every Claudesk spawn (the spawn sets the cwd, never `PWD`, so the child inherits
///   the app's own `$PWD`);
/// - the row's path as written: what `agy` writes when `$PWD` DOES name its cwd through a
///   symlink, e.g. the operator's own `cd <symlink> && agy`. `agy` is a Go binary, and Go's
///   `os.Getwd` returns `$PWD` when it names the same directory.
///
/// ✅ Both measured live at WP3 Phase 3 (agy 1.5.21): a Claudesk spawn keyed the real path; a
/// spawn with `PWD=<symlink to the dir>` keyed the symlink path.
///
/// Every degraded read (no file, unreadable, malformed JSON, not an object, a non-string or empty
/// value) is `None`: a fresh session, the safe direction.
fn exact_conversation_id(cache: &Path, project_path: &Path) -> Option<String> {
    let real = std::fs::canonicalize(project_path).unwrap_or_else(|_| project_path.to_path_buf());
    let text = std::fs::read_to_string(cache).ok()?;
    let map: serde_json::Value = serde_json::from_str(&text).ok()?;
    let map = map.as_object()?;
    let id = [real.as_path(), project_path]
        .into_iter()
        .filter_map(Path::to_str)
        .find_map(|key| map.get(key)?.as_str().filter(|id| !id.is_empty()))
        .map(str::to_string);
    id
}

/// M19 WP3 — `agent`'s resumable conversation for `project_path` under `home`, or `None` for an
/// agent that does not resume by conversation id (it has no cache to read). Shared by the spawn
/// and the picker announcement, so the label and the argv read the same key.
pub(crate) fn agent_conversation_id(
    agent: Agent,
    home: &Path,
    project_path: &Path,
) -> Option<String> {
    match agent.cli().resume {
        ResumeFlag::ConversationId {
            cache_from_home, ..
        } => exact_conversation_id(&home.join(cache_from_home), project_path),
        ResumeFlag::Continue => None,
    }
}

/// Whether this spawn should continue the project's previous conversation.
///
/// ⚠️ **A named type rather than a `bool` parameter, deliberately.** `build_agent_argv(mode,
/// model, true)` at a call site says nothing about what is true, and this codebase has
/// already paid for a silently-wrong argument once in this milestone (M12 WP3 Phase 3's
/// `onOpen` arity: a dropped action that **type-checked cleanly**, because TS parameter counts
/// are contravariant). A two-variant enum cannot be passed the wrong way round without
/// naming the variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeArm {
    /// Pass `--continue`: resume the project's previous conversation.
    Continue,
    /// Ordinary spawn — no resume flag.
    Fresh,
}

/// Which picker door opened this workspace — i.e. whether the spawn is **authorized** to fire
/// the auto-resume argv arm.
///
/// ⚠️ **This exists because the frontend's no-fire decision did not reach the backend, and the
/// `⏵` door fired `--continue` anyway** (found live at M12 WP3 Phase 4 verify-self, reproduced
/// 3×). The frontend was entirely correct — `actionForIntent(action, "no-fire")` returns `null`
/// and is mutation-proven — but `cc_spawn` took only `project_path`, so [`SessionRegistry::spawn`]
/// re-derived the arm from the flag alone and had no way to know which door was used. A user who
/// deliberately chose *"open without resuming"* got a resumed conversation.
///
/// ⚠️ **The decision is passed IN, never re-decided here.** It would be tempting to let the
/// frontend resolve the whole argv arm and send a flag — that is wrong: firing must **consume**
/// the flag (read-and-clear), and a frontend-resolved arm would make the consume a separate call
/// that could diverge from what actually spawned. So the backend still owns *resolution*; the
/// frontend owns only *authorization*.
///
/// A named type rather than a `bool`, for the reason [`ResumeArm`] documents at length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenIntent {
    /// The row (title box) was clicked — fire the announced auto-resume command.
    Fire,
    /// The `⏵` second door was clicked — open the workspace and fire **nothing**.
    NoFire,
    /// **M13.5 WP4 — the turn-level respawn.** Not a picker door at all: an already-open
    /// workspace asking to replace its CC *process* while keeping its *conversation*, so a
    /// spawn-time value (today: the drive mode) can be re-read.
    ///
    /// ⚠️ **This is the TURN-level counterpart to Recycle, and the distinction is the whole
    /// reason the variant exists.** Recycle is a **session boundary**: `/session-handoff` →
    /// kill → respawn → `/session-restore`, which writes `.session.md` and restores
    /// *reconstructed context from a handoff document*. This arm writes no handoff, injects no
    /// slash command, and resumes the **actual conversation** via `--continue`. Using Recycle to
    /// change one env var would pay a full context-reconstruction tax and land the operator in a
    /// restored-from-notes session rather than the one they were in. The codebase already draws
    /// this line twice — M12's two signals (flag → `--continue` vs `.session.md` →
    /// `/session-restore`) and the workflow system's turn-vs-session vocabulary.
    ///
    /// ⚠️ **It resumes WITHOUT consuming the unclean-exit flag** — the one property that
    /// separates it from [`OpenIntent::Fire`], and the reason `should_consume_for_resume` and
    /// [`authorizes_resume`] are no longer the same predicate. The flag is the *reopen* path's
    /// signal; spending it here would silently disable auto-resume on the next real open, the
    /// failure `should_consume_for_resume`'s doc comment warns about.
    TurnRespawn,
    /// **M17 WP5 — a reconnect on open.** The picker's open check found the remote workspace's
    /// session still running and left by Claudesk (R-2), so the open ATTACHES to it: nothing
    /// resumes (the conversation never ended) and the unclean flag is not spent (the session is
    /// still the one it marks). Only a remote spawn acts on it; a local one treats it as `NoFire`.
    Reconnect,
}

impl Default for OpenIntent {
    /// Absent intent means **fire**, preserving every pre-M12 caller's behavior.
    ///
    /// ⚠️ Defaulting to `NoFire` would be the safer-looking choice and is wrong: it would
    /// silently disable auto-resume for any caller that forgot the parameter, which is the
    /// failure mode this milestone's own WP1 verdict calls out as *"losing the flag silently
    /// disables auto-resume"* — a defect with no error and no symptom except a feature that
    /// stopped working.
    fn default() -> Self {
        Self::Fire
    }
}

/// Whether this spawn should **consume the unclean flag** on its way to `--continue`.
///
/// Extracted as a pure function for the reason this phase learned the hard way: the property
/// *"the no-fire door does not fire the argv arm"* was **proven in TypeScript and unenforced at
/// the boundary**, so the suite was green exactly where the feature was broken. A source-order
/// or frontend-side assertion cannot express this; a value can.
///
/// ⚠️ **`NoFire` must short-circuit BEFORE the consume, not after.** Deciding the arm and then
/// discarding it would still spend the flag, so the announcement would vanish and the *next*
/// open — the one the user actually wanted to resume — would find nothing. The no-fire door must
/// leave the signal exactly as it found it.
///
/// ⚠️ **M13.5 WP4 — this is NO LONGER the same question as "does this spawn resume?"** Until
/// WP4 the two were one boolean, because every resuming spawn was a *reopen* acting on the
/// unclean flag. [`OpenIntent::TurnRespawn`] resumes **without** consuming: it is an already-open
/// workspace replacing its process, not a reopen acting on a crash signal. Consuming there would
/// spend a flag this spawn is not acting on and silently disable auto-resume on the next real
/// open. See [`authorizes_resume`] for the other half of the split, and keep them separate —
/// collapsing them back into one predicate reintroduces exactly that bug.
fn should_consume_for_resume(intent: OpenIntent) -> bool {
    intent == OpenIntent::Fire
}

/// Whether this spawn is **authorized to pass `--continue`** at all.
///
/// ⚠️ **M13.5 WP4 — the other half of the split described on [`should_consume_for_resume`].**
/// Authorization and consumption used to be one predicate; they are now two because
/// [`OpenIntent::TurnRespawn`] is authorized to resume but must not spend the unclean flag.
/// The spawn path composes them: authorization gates the arm, consumption gates the flag.
///
/// ⚠️ **`NoFire` is the one intent that authorizes nothing** — the `⏵` door means "open this
/// workspace and resume nothing", and it is the door whose bypass shipped as a live defect
/// (found at M12 WP3 Phase 4 verify-self, reproduced 3×). Keep it excluded here as well as in
/// the consume predicate: a future arm that resumes without consuming must still not resurrect
/// the behavior the second door exists to refuse.
fn authorizes_resume(intent: OpenIntent) -> bool {
    match intent {
        OpenIntent::Fire | OpenIntent::TurnRespawn => true,
        // M17 WP5: a reconnect attaches to the live conversation; `--continue` would be ignored by
        // the attach anyway, and resolving it would spend nothing but must not be read as a resume.
        OpenIntent::NoFire | OpenIntent::Reconnect => false,
    }
}

/// Compose [`authorizes_resume`] and [`should_consume_for_resume`] into the spawn's actual
/// [`ResumeArm`], calling `consume` **only** on the arm that is supposed to spend the flag.
///
/// ⚠️ **EXTRACTED AT VERIFY-CODIFY BECAUSE THE INLINE VERSION WAS UNTESTABLE, AND THE GAP WAS
/// REAL — not hypothetical.** With the decision inline in [`SessionRegistry::spawn`], a mutant
/// that deleted the `TurnRespawn` arm (so a turn-level respawn fell through to the consume path
/// and resolved `Fresh`) left **all 862 tests green**. Both predicates still returned the right
/// values; the *caller* composing them did not honor them. That is `arch.md`'s most-repeated
/// defect shape — *"a mechanism correct in itself sitting behind a caller that does not honor
/// it"* — whose documented structural fix is exactly this: extract the decision so a test drives
/// the real thing rather than a re-implementation
/// (`[[extract-for-import-when-a-raw-guard-cant-express-the-property]]`).
///
/// ⚠️ **`consume` is injected as a closure so a test can observe WHETHER IT WAS CALLED**, which
/// is the property that matters and which a return-value-only assertion cannot express. A
/// `TurnRespawn` that resumed correctly but *also* spent the unclean flag would be a silent
/// regression: the flag is the reopen path's signal, and spending it here disables auto-resume
/// on the next real open. `spawn` passes a closure that consumes-and-persists; tests pass one
/// that records the call.
///
/// The three arms, and why each is what it is:
/// - **`NoFire`** — authorized for nothing. Returns `Fresh` **without** calling `consume`, so
///   the `⊘` door leaves the signal exactly as it found it. (This is the property that shipped
///   broken once: M12 WP3 Phase 4, reproduced 3×.)
/// - **`TurnRespawn`** — resumes on its own authority, **without** calling `consume`. An
///   already-open workspace replacing its process is not a reopen acting on a crash signal.
/// - **`Fire`** — resumes *only if* `consume` returns true, so a crash signal fires at most once.
fn resolve_resume_arm(intent: OpenIntent, consume: impl FnOnce() -> bool) -> ResumeArm {
    if !authorizes_resume(intent) {
        return ResumeArm::Fresh;
    }
    if !should_consume_for_resume(intent) {
        // Authorized, but this arm does not spend the flag — `consume` is never called.
        return ResumeArm::Continue;
    }
    if consume() {
        ResumeArm::Continue
    } else {
        ResumeArm::Fresh
    }
}

/// M19 WP3 — resolve the agent a spawn runs, from the outcome of reading the row's `agent`.
///
/// - no data dir, or an UNREADABLE / unparseable `projects.json` → the absent-key agent (Claude).
///   Nothing names an agent we can see, and a broken list already shows an empty picker: the
///   profile read's posture ([`resolve_spawn_profile`]).
/// - a readable row → its agent by the read rule. M19 WP4 (operator ruling): a value this build
///   does not know reads as Claude Code there ([`Agent::from_stored`]), so it is no refusal here.
fn resolve_spawn_agent(read: Option<Result<Agent, crate::config_store::ConfigError>>) -> Agent {
    match read {
        Some(Ok(agent)) => agent,
        None | Some(Err(_)) => Agent::from_stored(None),
    }
}

/// M19 WP3 — refuse an agent on a target it has no capability for. Only the remote case exists:
/// the `remote` cap. The `config_store` invariants already keep such a row from being saved and
/// the picker never offers it, so this is the spawn's own backstop, not the primary rule.
fn check_agent_target(agent: Agent, remote: bool) -> Result<(), CcError> {
    if remote && !agent_caps(agent).remote {
        return Err(CcError::Agent(format!(
            "The agent \"{}\" runs on this Mac only, not on a remote host. Nothing was started.",
            agent.as_wire()
        )));
    }
    Ok(())
}

/// F-b — the listed profile a CC spawn runs under (`None` at the call site = default).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SpawnProfile {
    name: String,
    dir: PathBuf,
}

/// F-b — resolve the config dir a CC spawn runs under: `Ok(None)` = the default profile
/// (`~/.claude`), `Ok(Some(SpawnProfile))` = a listed profile, `Err` = refuse the spawn.
///
/// ⚠️ **The asymmetry with [`resolve_spawn_model`] is deliberate.** A degraded model read costs
/// "CC's default model" — a mild surprise. A degraded *profile* read would cost the wrong
/// `CLAUDE.md`, permissions, memory and history, silently. So:
/// - no data dir, or an unreadable `projects.json` → default (nothing names a profile we can
///   see; a broken `projects.json` already shows the operator an empty picker);
/// - a row that NAMES a profile, when the list is unreadable, the name is unlisted, or the dir
///   is gone → **refuse**, with a message naming the profile.
fn resolve_spawn_profile(
    reads: Option<(
        Result<Option<String>, crate::config_store::ConfigError>,
        impl FnOnce() -> Result<
            Vec<crate::config_store::profiles::Profile>,
            crate::config_store::ConfigError,
        >,
    )>,
) -> Result<Option<SpawnProfile>, CcError> {
    use crate::config_store::profiles::{resolve, ResolvedProfile};
    let Some((reference, read_list)) = reads else {
        return Ok(None);
    };
    let Ok(reference) = reference else {
        return Ok(None);
    };
    let Some(name) = reference else {
        return Ok(None);
    };
    let list = read_list().map_err(|e| {
        CcError::Profile(format!(
            "This project runs under the profile \"{name}\", but the profile list could not be \
             read ({e}). Nothing was started."
        ))
    })?;
    match resolve(&list, Some(&name)) {
        ResolvedProfile::Default => Ok(None),
        ResolvedProfile::Missing(n) => Err(CcError::Profile(format!(
            "This project runs under the profile \"{n}\", which is no longer in Claudesk's \
             profile list. Pick a profile for it in the project picker. Nothing was started."
        ))),
        ResolvedProfile::Listed(p) if !p.config_dir.is_dir() => Err(CcError::Profile(format!(
            "The profile \"{}\" points at {}, which no longer exists. Nothing was started.",
            p.name,
            p.config_dir.display()
        ))),
        ResolvedProfile::Listed(p) => Ok(Some(SpawnProfile {
            name: p.name,
            dir: p.config_dir,
        })),
    }
}

/// F-b — the CC spawn env for a resolved profile: the existing gate/mode resolution, plus
/// `CLAUDE_CONFIG_DIR` when the spawn runs under a listed profile. The default profile adds
/// nothing here; the INHERITED value is stripped at the `CommandBuilder` (A.8).
///
/// ⚠️ **Ruling 4 — the gate is passed through `workflow_applicable` BEFORE it reaches the
/// drive-mode resolution**, so a profile spawn gets no `CLAUDESK_DRIVE_MODE` (and reports no
/// effective mode) even with the gate ON. M18 WP4: so does a remote spawn whose host has no
/// workflow substrate (`host`, the funnel's third input; unknown fails closed). A read ERROR is
/// preserved as an error — the existing fail-closed handling downstream still owns it.
fn resolve_profile_spawn_env(
    gate_read: Option<Result<bool, crate::config_store::ConfigError>>,
    mode_read: Option<
        Result<Option<crate::config_store::DriveMode>, crate::config_store::ConfigError>,
    >,
    profile: Option<&SpawnProfile>,
    host: crate::config_store::profiles::HostInput<'_>,
    agent: Agent,
) -> ResolvedCcSpawnEnv {
    let reference = profile.map(|p| p.name.as_str());
    let gate_read = gate_read.map(|read| {
        read.map(|gate| {
            crate::config_store::profiles::workflow_applicable(gate, reference, host, agent)
        })
    });
    let mut resolved = resolve_cc_spawn_env(gate_read, mode_read);
    if let Some(p) = profile {
        resolved.env.push((
            crate::config_store::profiles::CONFIG_DIR_ENV.to_string(),
            p.dir.to_string_lossy().into_owned(),
        ));
    }
    resolved
}

/// M19 WP3 — the spawn env for `agent`: [`resolve_profile_spawn_env`] plus the agent's own
/// additions, with the agent's caps applied HERE rather than at the call site.
///
/// - The gate and drive-mode reads are CLOSURES, called only when the agent has the `workflow`
///   cap. Without it neither file is read; the missing gate read fails CLOSED
///   ([`resolve_gate_enabled`]), so no `CLAUDESK_DRIVE_MODE` is set and the session reports no
///   effective mode. A test passes closures that panic to prove they are never called.
/// - [`AgentCli::hook_socket_env`] carries `hook_socket` (this app's socket) for an agent whose
///   hook needs it (`agy`, `arch/agent-clis.md` §C). No socket → no var: it costs the status dot,
///   never the session.
///
/// Claude's output is pinned byte-identical to the pre-M19 composition by `claude_spawn_golden`.
fn resolve_agent_spawn_env(
    agent: Agent,
    gate_read: Option<impl FnOnce() -> Result<bool, crate::config_store::ConfigError>>,
    mode_read: Option<
        impl FnOnce()
            -> Result<Option<crate::config_store::DriveMode>, crate::config_store::ConfigError>,
    >,
    profile: Option<&SpawnProfile>,
    host: crate::config_store::profiles::HostInput<'_>,
    hook_socket: Option<&Path>,
) -> ResolvedCcSpawnEnv {
    let workflow = agent_caps(agent).workflow;
    let gate_read = gate_read.filter(|_| workflow).map(|read| read());
    let mode_read = mode_read.filter(|_| workflow).map(|read| read());
    let mut resolved = resolve_profile_spawn_env(gate_read, mode_read, profile, host, agent);
    if let (Some(var), Some(sock)) = (agent.cli().hook_socket_env, hook_socket) {
        resolved
            .env
            .push((var.to_string(), sock.to_string_lossy().into_owned()));
    }
    resolved
}

/// Env vars a CC spawn must NOT inherit from Claudesk's own process — each is Claudesk's to set:
/// - `CLAUDE_CONFIG_DIR` (F-b A.8): set explicitly for a profile; the default profile must reach
///   `~/.claude` even if Claudesk itself was launched with one exported;
/// - `CLAUDESK_DRIVE_MODE`: the drive-mode signal is Claudesk's OWN value (gated, per project,
///   per profile). ⚠️ Found live at F-b Phase 2 verify-self: a dev build launched from inside a
///   Claudesk CC session inherited the PARENT's mode and passed it to every child, whatever the
///   gate, the stored mode, or the profile said
///   (`SURFACE-2026-09-24-SPAWNED-CC-INHERITS-A-PARENT-CLAUDESK-DRIVE-MODE`).
const CC_SPAWN_ENV_REMOVE: &[&str] = &[
    crate::config_store::profiles::CONFIG_DIR_ENV,
    DRIVE_MODE_ENV,
];

/// Env vars the login-shell pane must not inherit. ⚠️ `CLAUDESK_DRIVE_MODE` only — the shell
/// "must never receive" it (`shell_spawn_env`), and an inherited copy broke that promise the same
/// way. `CLAUDE_CONFIG_DIR` is deliberately NOT stripped: the shell is the operator's own terminal,
/// not a CC spawn, and the value is theirs.
const SHELL_SPAWN_ENV_REMOVE: &[&str] = &[DRIVE_MODE_ENV];

/// Apply argv, cwd and env to a `CommandBuilder` that already carries the inherited base env.
///
/// ⚠️ **Removal runs BEFORE `env` is applied** — F-b A.8: a CC spawn strips an inherited
/// `CLAUDE_CONFIG_DIR`, and a profile's explicit value (in `env`) must then win. Extracted from
/// `spawn_argv` so a test can assert the resulting child env as a VALUE (`get_env`), which a
/// source-text guard cannot express.
fn compose_command(
    mut cmd: CommandBuilder,
    args: &[String],
    cwd: &str,
    env: &[(&str, &str)],
    env_remove: &[&str],
) -> CommandBuilder {
    for arg in args {
        cmd.arg(arg);
    }
    cmd.cwd(cwd);
    for k in env_remove {
        cmd.env_remove(k);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd
}

/// F-b — the `--permission-mode` a spawn passes: Claudesk's app-global mode for the default
/// profile, **none** for a listed profile, whose own `settings.json` `permissions.defaultMode`
/// then governs (operator ruling 2026-09-23). ⚠️ Passing the flag to a profile would silently
/// override the posture the profile was created with — observed live: a `defaultMode: "plan"`
/// profile spawned as `bypassPermissions`.
fn spawn_permission_mode(
    app_mode: CcPermissionMode,
    profile_dir: Option<&Path>,
) -> Option<CcPermissionMode> {
    match profile_dir {
        Some(_) => None,
        None => Some(app_mode),
    }
}

/// Decide the model a spawn should use, given the *outcome* of trying to read it.
///
/// Extracted from [`SessionRegistry::spawn`] specifically so this decision is testable:
/// `spawn` needs a live `AppHandle` and a real PTY, so nothing in it can be unit-tested,
/// and "degrades to inherit-the-default on ANY failure" is exactly the kind of fallback
/// rule that must be asserted as a **value** rather than left where only a running app
/// can observe it. (Same lesson as M10.9 WP2: extract the decision, assert the value.)
///
/// The input encodes every reachable state at the call site:
/// - `None` — the app-data dir could not be resolved, so no read was attempted;
/// - `Some(Err(_))` — `projects.json` is present but unreadable, malformed, or otherwise
///   failed to parse;
/// - `Some(Ok(None))` — read fine; this project has no override (or has no record);
/// - `Some(Ok(Some(m)))` — read fine; this project overrides the model.
///
/// Only the last yields an override. **Every** degraded state collapses to `None` =
/// inherit CC's own default, because a config problem must never block a spawn: opening
/// with CC's default model is a mild surprise, whereas a workspace that refuses to open
/// is a dead click.
fn resolve_spawn_model(
    read: Option<Result<Option<String>, crate::config_store::ConfigError>>,
) -> Option<String> {
    read.and_then(Result::ok).flatten()
}

/// The env var carrying the workspace's drive mode to the `UserPromptSubmit` hook (M12 WP4b).
///
/// ⚠️ **The model cannot read environment variables** — this var is not "telling CC the mode."
/// It is a *gate* on Claudesk's own hook script, which reads it and emits an
/// `additionalContext` line. That indirection is the whole mechanism, and it is also what
/// makes a plain-terminal `claude` byte-identical: no var → the hook emits nothing.
pub const DRIVE_MODE_ENV: &str = "CLAUDESK_DRIVE_MODE";

/// Compose the environment for a **CC** spawn: the shared color/locale set, plus the M12
/// drive-mode var **only when the gate is on and the project has a mode**.
///
/// Extracted as a pure function for the same reason as [`resolve_spawn_model`] and
/// [`should_set_unclean_flag`] below: `SessionRegistry::spawn` needs a real `AppHandle`, so
/// the gate×mode matrix cannot be asserted where it happens. A property no test can go red on
/// is one a future tidy-up silently breaks — and here the property protects *every plain-CLI
/// user of Claude Code*, not just this app.
///
/// **Inertness is by ABSENCE, which is deliberate** (WP4a Verdict (c)): the gate is enforced
/// here, spawn-side, and never in the hook. Gate off → the var is simply not set, so the hook
/// stays silent through the exact same path that keeps it silent for someone who has never
/// heard of Claudesk. Rejected alternative: having the hook read the gate itself — a settings
/// read per turn on CC's critical path, plus a second source of truth that can disagree with
/// this one.
///
/// ⚠️ **Returns an owned `Vec`, and must NOT be folded into [`color_tty_env`]** — that array
/// is shared with the raw login-shell spawn, which must never receive this var.
///
/// ⚠️ **CONTAINMENT, STATED PRECISELY (corrected 2026-08-18, paydown WP3 / ruling D2).** The
/// boundary this function draws is between the **CC spawn and the sibling login-shell spawn** —
/// NOT around CC itself. There is no `env_clear` anywhere in this crate, so once the var is on
/// the CC process it is inherited by CC's **entire descendant chain**: a nested `claude`, a
/// `claude` typed inside CC's own shell, anything CC execs.
///
/// **That is intended, not a leak.** A nested `claude` running inside a workspace *is* working on
/// that project, so the workspace's drive mode is the right answer for it. The inertness argument
/// above is unaffected: a plain-terminal `claude` outside Claudesk still has no var and the hook
/// still emits nothing.
///
/// ⚠️ **Do NOT "tighten" this with `env_clear()`.** It would strip `PATH`/`LANG`/`TERM` and break
/// both the M10.5 mojibake fix and the GUI-PATH spawn fix (`env_path/`) — a real regression traded
/// for a containment nobody needs. The only boundary worth enforcing is the shell-spawn one, and
/// [`shell_spawn_env`] already enforces it structurally.
fn cc_spawn_env(
    drive_mode: Option<crate::config_store::DriveMode>,
    gate_enabled: bool,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = color_tty_env()
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();

    // Both conditions, in one place. An unset mode and an off gate are the same outcome —
    // no var — so there is exactly one inert path to reason about rather than two.
    if gate_enabled {
        // ⚠️ `DriveMode::wire`, never a hand-written match: that would be a second vocabulary to
        // keep in sync with what the hook's allowlist accepts.
        if let Some(wire) = drive_mode.and_then(crate::config_store::DriveMode::wire) {
            env.push((DRIVE_MODE_ENV.to_string(), wire));
        }
    }

    env
}

/// The drive mode a composed spawn env carries ([`cc_spawn_env`]'s output), as its wire string.
/// The ONE lookup: the mode [`record_remote_spawn`] records and the mode
/// [`RemoteCcSession::spawn_cc`] puts on the remote command line must be the same value.
fn env_drive_mode(env: &[(String, String)]) -> Option<&str> {
    env.iter()
        .find(|(k, _)| k == DRIVE_MODE_ENV)
        .map(|(_, v)| v.as_str())
}

/// Resolve the M12 gate from the spawn site's settings read, **failing closed**.
///
/// Extracted for the same reason as [`resolve_spawn_model`]: the read happens inside
/// `SessionRegistry::spawn`, which needs a real `AppHandle`, so "an unreadable settings file
/// gates OFF" cannot be asserted where it happens.
///
/// ⚠️ **The failure direction is the point, and it is the opposite of the model read's.** A
/// missing model degrades to "CC's default" because the cost is a mild surprise. A missing
/// gate must degrade to **OFF** because the cost of guessing wrong the other way is injecting
/// workflow context into a session that never opted into the workflow layer. `unwrap_or(false)`
/// on **both** the outer `Option` (no app-data dir) and the inner `Result` (unreadable or
/// malformed settings). Copied from `announce/commands.rs:33`, the established fail-closed
/// precedent for this same gate.
fn resolve_gate_enabled(read: Option<Result<bool, crate::config_store::ConfigError>>) -> bool {
    read.and_then(Result::ok).unwrap_or(false)
}

/// Resolve the **exact env a CC spawn will receive** from the two raw settings reads.
///
/// This is the single function the spawn path calls, and it exists to make the *wiring* — not
/// just the composition — drivable by a test.
///
/// ⚠️ **Why this shape, and it is worth reading before "simplifying" it.** The wiring was first
/// guarded by a source-text scan, and that guard was **measured vacuous three times in a row**:
/// `contains("cc_spawn_env(")` is satisfied by the function's own `fn` declaration; a
/// whitespace-exact match stopped biting the moment the signature was refactored; and the
/// literal-argument form was satisfied by **the assertion line inside the guard itself** (the
/// needle appears in the test's own source, which survives comment-stripping). Each version
/// passed while a mutant routed the CC spawn around the gate and the var never reached CC.
///
/// A source-text predicate can only encode shapes you thought of
/// (`[[extract-for-import-when-a-raw-guard-cant-express-the-property]]`), so the property is
/// expressed structurally instead: **there is exactly one path from the raw reads to the env**,
/// and `tests::the_resolved_cc_env_honors_the_gate_end_to_end` drives it with real degraded
/// inputs. `SessionRegistry::spawn` calls only this.
fn resolve_cc_spawn_env(
    gate_read: Option<Result<bool, crate::config_store::ConfigError>>,
    mode_read: Option<
        Result<Option<crate::config_store::DriveMode>, crate::config_store::ConfigError>,
    >,
) -> ResolvedCcSpawnEnv {
    let gate_enabled = resolve_gate_enabled(gate_read);
    // Degrades to `None` on any read error, matching the model posture: a config problem must
    // never block a spawn, so an unparseable mode costs the signal, not the workspace.
    let drive_mode = mode_read.and_then(Result::ok).flatten();
    // ⚠️ M13.5 WP4 P1.1 — the EFFECTIVE mode is the gate applied to the stored mode, not the
    // stored mode itself. Gate off ⇒ no var reaches CC ⇒ the session is running under NO
    // Claudesk-supplied mode, and reporting the stored value here would claim otherwise.
    // Derived from the same two inputs `cc_spawn_env` gates on, in the same function, so the
    // reported mode cannot disagree with the var that was actually set.
    let effective = if gate_enabled { drive_mode } else { None };
    ResolvedCcSpawnEnv {
        env: cc_spawn_env(drive_mode, gate_enabled),
        drive_mode: effective,
    }
}

/// What a CC spawn resolved from the two raw settings reads: the env it will receive, and the
/// drive mode that env actually encodes.
///
/// ⚠️ **M13.5 WP4 P1.1 — `drive_mode` exists because the spawn used to compose the var and
/// forget it.** Nothing downstream could then answer *"what mode is this session running
/// under?"*, so a workspace-side readout had no truthful source and could only echo the
/// **stored** value — which drifts the moment the operator changes it mid-session. Retaining
/// the resolved value is what makes "stored ≠ running" computable, and therefore what makes
/// the apply-now affordance honest rather than always-on.
///
/// ⚠️ **`drive_mode` is the EFFECTIVE mode, already gated.** `None` means "this session got no
/// `CLAUDESK_DRIVE_MODE`" — whether because the gate is off, the project has no mode, or a
/// read degraded. Do **not** re-apply the gate to this field; it is post-gate by construction.
///
/// ⚠️ **Returned as one struct, deliberately.** [`resolve_cc_spawn_env`]'s doc comment records
/// that three successive source-text guards over its call site were each measured vacuous, and
/// that the property is now expressed structurally: **exactly one path from the raw reads to
/// the env**. Splitting the mode out into a second resolver the spawn also calls would recreate
/// two paths that can disagree — the precise shape that was removed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedCcSpawnEnv {
    /// The env vars for the CC spawn, including `CLAUDESK_DRIVE_MODE` when the gate is on and
    /// the project has a mode.
    env: Vec<(String, String)>,
    /// The drive mode that env encodes — `None` when no var was set. Post-gate.
    drive_mode: Option<crate::config_store::DriveMode>,
}

/// The env the **raw WP9 login shell** is spawned with — the color/locale set, and nothing else.
///
/// ⚠️ **This exists to make the SHELL side's env source assertable, mirroring [`borrow_env`] on
/// the CC side.** Before M12 WP4b, `spawn_shell` called [`color_tty_env`] inline, and the only
/// protection against the CC-side `CLAUDESK_DRIVE_MODE` reaching a login shell was
/// `tests::color_tty_env_carries_nothing_beyond_color_and_locale` — which pins what is *in*
/// that array but says nothing about **which** env `spawn_shell` passes. A change routing the
/// CC env here (exactly the leak constraint 5 forbids, and the one verified live at
/// P2.verify-human.3) would have passed the entire suite. Same caller-vs-primitive gap that
/// P2.7 closed for the CC spawn, closed here for the shell.
///
/// Keep this returning [`color_tty_env`] verbatim. It is a **seam, not a policy point** — if a
/// var ever genuinely belongs on both spawns it goes in `color_tty_env` (deliberately, with
/// that guard's expected list updated); if it is CC-only it goes in [`cc_spawn_env`]. Composing
/// anything *here* is the leak this function was added to make visible.
fn shell_spawn_env() -> [(&'static str, &'static str); 4] {
    color_tty_env()
}

/// Borrow an owned env for [`PtyCcSession::spawn_argv`], which takes `&[(&str, &str)]`.
///
/// ⚠️ **Exists to make the CC spawn's env observable, and that is its whole point.** It is the
/// last transformation the composed env undergoes before reaching `CommandBuilder`, so
/// asserting on its input pins **which** env the CC spawn actually hands to the PTY — the
/// property that three retired source-text guards over this call site each failed to express
/// (see [`resolve_cc_spawn_env`]'s doc comment). Inlining this back into
/// [`PtyCcSession::spawn`] re-hides the seam and makes the caller unprovable again; a test can
/// then only re-assert the primitive, which was never the thing in doubt.
///
/// Kept deliberately dumb — it must have no opinion about *what* is in the env, so that
/// "the CC spawn receives `cc_spawn_env`'s output, not [`color_tty_env`]'s" stays a statement
/// about the **caller** rather than something this function could accidentally launder.
fn borrow_env(env: &[(String, String)]) -> Vec<(&str, &str)> {
    env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

/// M17 WP5 (A9) — the drive mode a session RUNS under, for `cc_drive_mode`'s readout. A local
/// spawn or a remote start (`open` is `None` or [`RemoteOpen::Start`]) runs under the mode its env
/// carries (`resolved`). An attach runs under the live session's own spawn mode, read over the
/// link: a known mode is that mode, "spawned with none" or an UNKNOWN mode (a pre-WP5 session) is
/// none, never the row's stored mode, which the session never received.
fn running_drive_mode(
    open: Option<RemoteOpen>,
    resolved: Option<crate::config_store::DriveMode>,
) -> Option<crate::config_store::DriveMode> {
    match open {
        Some(RemoteOpen::Attach(running)) => running.mode(),
        Some(RemoteOpen::Start) | None => resolved,
    }
}

/// M17 WP5 (AC-1.2) — after a spawn, write the remote session's LOCAL record: `running`, so a
/// Claudesk crash (which runs no code) leaves it, like the unclean flag. Nothing for a failed spawn
/// (no session exists) or a local one (`open` is `None`). The mode recorded is the one the session
/// runs under: a start's inner-command mode (the `CLAUDESK_DRIVE_MODE` its env `cc_env` carries),
/// or for an attach the live session's own, where an unknown one keeps what was recorded. Returns
/// whether it wrote.
///
/// Takes the whole composed env, not the mode picked out of it, so the lookup is inside the
/// function a test drives (paydown-2026-11-27 WP9: picking it out at the call site left the
/// B6 mutant, a `None` there, killable only by an exact-text guard).
fn record_remote_spawn(
    data_dir: Option<&Path>,
    project_path: &str,
    spawn_ok: bool,
    open: Option<RemoteOpen>,
    cc_env: &[(String, String)],
) -> bool {
    use crate::remote_cmd::SessionMode;
    let (Some(dir), Some(open)) = (data_dir.filter(|_| spawn_ok), open) else {
        return false;
    };
    let written = match open {
        // An attach whose session's mode is known.
        RemoteOpen::Attach(SessionMode::Mode(m)) => {
            crate::remote_record::record_running(dir, project_path, m.wire().as_deref())
        }
        RemoteOpen::Attach(SessionMode::NoMode) => {
            crate::remote_record::record_running(dir, project_path, None)
        }
        // An attach whose mode is unknown (a pre-WP5 session): keep what was recorded.
        RemoteOpen::Attach(SessionMode::Unknown) => crate::remote_record::record_state(
            dir,
            project_path,
            crate::remote_record::SessionRecordState::Running,
        ),
        // A start: the mode its inner command carries.
        RemoteOpen::Start => {
            crate::remote_record::record_running(dir, project_path, env_drive_mode(cc_env))
        }
    };
    if !written {
        eprintln!("[claudesk] remote record: could not record {project_path} as running");
    }
    written
}

/// Whether a spawn attempt should DEFAULT-SET the M12 unclean-exit flag (P2.7).
///
/// Extracted for one reason: **the ordering guarantee has to be provable, not just true.**
/// `SessionRegistry::spawn` needs a real `AppHandle`, so "a failed spawn leaves no flag"
/// cannot be asserted where it happens — and a property that no test can go red on is one
/// a future tidy-up silently breaks. Grouping the flag write with the config reads a few
/// lines above looks like harmless cleanup and would invert this. Same shape, and the same
/// motivation, as [`resolve_spawn_model`] directly above.
///
/// The inputs encode every reachable state at the call site:
/// - `spawn_ok == false` — the PTY spawn returned `Err`, so **no flag**, whatever else is
///   true. Marking a project unclean for a session that never existed would fire a
///   `/resume` on the next open for work nobody started.
/// - `data_dir.is_none()` — no app-data dir resolved, so there is nowhere to write.
///
/// ⚠️ The `spawn_ok` term is load-bearing and must be checked FIRST-class rather than
/// relied upon implicitly via an early `?` return: the `?` is correct today, but it makes
/// the guarantee a property of *statement order* — invisible to tests, and exactly what
/// `tests::spawn_failure_must_not_set_the_flag`
/// mutation-proves.
///
/// M19 WP3 (operator ruling, Phase 2 verify-human) — `consumed`: this open SPENT a set flag
/// (`resolve_resume_arm` called `consume_and_persist` and it returned true). If the spawn then
/// fails (a missing binary, most likely for a basic-tier agent), the flag is RESTORED: it is the
/// previous session's crash signal, and losing it would make the next, working open start fresh
/// instead of resuming. That is not "a flag for a session that never existed" (the rule above),
/// it is the old flag put back. A failed spawn that consumed nothing still sets nothing.
fn should_set_unclean_flag(spawn_ok: bool, consumed: bool, data_dir: Option<&Path>) -> bool {
    (spawn_ok || consumed) && data_dir.is_some()
}

/// Claudesk's seam for driving a Claude Code session. Never bypass this trait when
/// talking to CC (`CLAUDE.md`). Phase 2 extends it with `state_events()` (hook-channel
/// status fan-out) and `recycle()` (Recycle Session) — reserved here, not implemented.
pub trait CcSession: Send {
    /// Write raw bytes to the PTY (xterm keystrokes, or `slash_command_bytes(..)`).
    fn send_input(&self, bytes: &[u8]) -> Result<(), CcError>;
    /// Resize the PTY (propagates SIGWINCH; CC redraws). WP2-confirmed.
    fn resize(&self, cols: u16, rows: u16) -> Result<(), CcError>;
    /// Terminate the session (M10.5 WP3): brief clean-exit attempt (`exit_command\r`),
    /// then a SIGHUP-first **process-group** teardown — `killpg(SIGHUP)` (saves an
    /// interactive shell's history + reaps subagents) → short grace → `killpg(SIGKILL)`
    /// → reap. NOT an immediate SIGKILL (the pre-WP3 comment claimed that; the library's
    /// `child.kill()` was really SIGHUP→SIGKILL to a single PID). See [`KillTiming`].
    fn kill(&self) -> Result<(), CcError>;
    /// Frontend has attached its output listener: flush any pre-subscription backlog and
    /// switch to live streaming (closes the WP9 shell-prompt race). Idempotent.
    fn mark_ready(&self);
    /// The local agent process's pid. `None` when there is none to name: a remote session (its
    /// child here is `ssh`) or an exited child.
    fn pid(&self) -> Option<u32> {
        None
    }
    /// M17 WP5 (AC-4.4) — whether [`Self::detach`] is supported. Only a remote session can
    /// detach; `cc_detach` asks this BEFORE it takes the session out of the registry, so a local
    /// session is never removed without its kill.
    fn can_detach(&self) -> bool {
        false
    }
    /// M17 WP5 (AC-4.1) — leave the session running and let go of it: no `exit_command`, no
    /// remote end. Unsupported unless overridden (a local session has nowhere to keep running).
    fn detach(&self) -> Result<(), CcError> {
        Err(CcError::Unsupported(
            "only a remote workspace can be detached".into(),
        ))
    }

    // --- Phase 2 forward-look (NOT implemented in Phase 1) ---
    // fn state_events(&self) -> Receiver<WorkspaceStatusUpdate>;  // hook-channel status
    // fn recycle(&self) -> Result<(), CcError>;                   // Recycle Session
}

/// Shared between a session and its reader thread. `Some(buf)` = pre-subscription
/// BUFFERING mode (the frontend hasn't attached its `cc-output-<sid>` listener yet, so
/// the reader appends here instead of emitting into the void); `None` = LIVE mode (emit
/// straight to the Tauri event). [`PtyCcSession::mark_ready`] flips Some→None and flushes.
///
/// This closes the WP9 shell-prompt race: a shell emits its prompt exactly ONCE at
/// startup, before the frontend can subscribe (it only learns the session id after
/// `term_spawn` returns). Without buffering those bytes are lost and the pane stays blank.
/// CC happened to survive only because it emits continuously.
type OutputBacklog = Arc<Mutex<Option<Vec<String>>>>;

/// Per-chunk routing decision for the reader thread (pure, lock-scoped here so it is
/// unit-testable without a real PTY or AppHandle). If the backlog is `Some` (buffering),
/// append `chunk` there and return `None` (nothing to emit live yet). If `None` (live),
/// return `Some(chunk)` for the caller to emit. A poisoned lock returns `None` (drop).
fn route_chunk(backlog: &Mutex<Option<Vec<String>>>, chunk: String) -> Option<String> {
    match backlog.lock() {
        Ok(mut guard) => match guard.as_mut() {
            Some(pending) => {
                pending.push(chunk);
                None
            }
            None => Some(chunk),
        },
        Err(_) => None,
    }
}

/// Flip the session to live mode AND flush the buffered chunks **while still holding the
/// lock**, calling `emit` for each in order. Holding the lock across the flush closes the
/// ordering window the plain drain-then-emit had: with the guard held, a reader-thread
/// chunk can't acquire the lock to take the `None`/live path and emit AHEAD of a buffered
/// chunk still being flushed. The reader simply blocks on `route_chunk`'s `lock()` until
/// the flush completes, then emits after — preserving produce order at the seam. The flush
/// is microseconds (a handful of startup chunks), so the brief reader stall is immaterial.
/// (m2-wp9 MINOR #1.) A poisoned lock drops the flush, matching `route_chunk`/`drain`.
fn drain_backlog_emitting(backlog: &Mutex<Option<Vec<String>>>, mut emit: impl FnMut(String)) {
    if let Ok(mut guard) = backlog.lock() {
        if let Some(pending) = guard.take() {
            for chunk in pending {
                emit(chunk);
            }
        }
    }
}

/// What a PTY's reader thread does once its output ends (EOF). Fired ON the reader thread by
/// [`ExitHook::finish_output`].
///
/// ⚠️ A VALUE, not a closure. A closure built where the PTY is spawned made
/// `tests/sync_commands_do_not_block.rs` attribute the remote classifier's waits to every sync
/// command that reaches a `spawn` (the guard walks closures except those handed to a spawn
/// boundary). As a value, the only call to the hook's work is inside the reader thread's
/// `thread::spawn` closure, which is where it runs.
enum ExitHook {
    /// A local session: tell the frontend it ended (`cc-exit-<id>`).
    Emit { app: AppHandle, exit_event: String },
    /// M17 WP3 Phase 5 — a remote terminal: classify first ([`on_inner_exit`]).
    Remote(Arc<RemoteShared>),
}

impl ExitHook {
    // ⚠️ A deliberately unique name: the blocking guard resolves calls by name, so a common one
    // (`run`) would make every caller of any other `run` look like it reaches the classifier.
    fn finish_output(self) {
        match self {
            ExitHook::Emit { app, exit_event } => {
                let _ = app.emit(&exit_event, ());
            }
            ExitHook::Remote(shared) => on_inner_exit(shared),
        }
    }
}

/// The default [`ExitHook`]: tell the frontend the session ended (`cc-exit-<id>`).
fn emit_exit_hook(app: &AppHandle, id: &str) -> ExitHook {
    ExitHook::Emit {
        app: app.clone(),
        exit_event: format!("cc-exit-{id}"),
    }
}

/// A live PTY-backed process (CC, or a WP9 shell). Holds the master end (for resize),
/// a single writer (for input), the child handle (for kill), and the clean-exit
/// command to attempt before the SIGHUP-first process-group teardown (M10.5 WP3).
pub struct PtyCcSession {
    master: Box<dyn MasterPty + Send>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
    /// The command `kill()` writes (CR-terminated) to ask the process to exit cleanly
    /// before escalating to signals. `/exit` for CC's TUI; `exit` for a shell (a shell
    /// would print "command not found" for `/exit" — the WP9 P1.5 per-session-kind
    /// decision). An *idle* session exits on this; a busy one falls through to the
    /// SIGHUP-first group teardown fast (M10.5 WP3 shortened the poll from 3s → 500ms).
    exit_command: &'static str,
    /// M19 WP3 — this process's teardown timing ([`ExitSpec::timing`]): per agent, so an agent
    /// with a slower clean shutdown is not hung up (or killed) before it finishes.
    kill_timing: KillTiming,
    /// Pre-subscription output backlog (see [`OutputBacklog`]). Shared with the reader
    /// thread; flushed + switched to live by [`Self::mark_ready`].
    backlog: OutputBacklog,
    /// The `cc-output-<id>` event name (for flushing the backlog in `mark_ready`).
    output_event: String,
    /// Handle to emit the flushed backlog on `mark_ready`.
    app: AppHandle,
    /// M17 WP3 — a remote session's pane leaves tmux copy-mode before [`CcSession::kill`] types
    /// `exit_command`: typed into a scrolled-up pane, `/exit` is swallowed and the remote session
    /// keeps running (WP1; R-1). `None` locally.
    remote_exit: Option<RemoteExit>,
}

/// M17 WP3 — WHERE a CC session runs (arch §C: the seam is `SessionRegistry::spawn`'s target,
/// below `CcSession`; `PtyCcSession` owns everything a remote terminal needs). The dispatch on it
/// is in `SessionRegistry::spawn` itself: `Local` → [`PtyCcSession::spawn`], `Remote` →
/// [`RemoteCcSession::spawn_cc`], both given the same `build_agent_argv` output.
pub enum SpawnTarget {
    /// A local PTY running `claude` in the project folder. Unchanged from before M17.
    Local,
    /// A local PTY running `ssh -tt` into the host's master, which attaches to (or starts) the
    /// workspace's tmux session on the remote.
    /// Boxed: it carries the link hold and the target, so it dwarfs `Local` (clippy
    /// `large_enum_variant`).
    Remote(Box<RemoteSpawn>),
}

impl PtyCcSession {
    /// Walk a teardown sequence ([`kill_steps`] for a close, [`hang_up_steps`] for a Detach),
    /// short-circuiting the moment the child is reaped.
    fn run_teardown(&self, steps: &[KillStep]) -> Result<(), CcError> {
        // SIGHUP-first, process-GROUP teardown (M10.5 WP3). The ordered policy is the pure
        // `kill_steps(DEFAULT_KILL_TIMING)` value (unit-tested independently); this executor
        // WALKS that exact sequence, short-circuiting the moment the child is reaped. The
        // old path claimed "SIGKILL fallback" but `child.kill()` was actually
        // SIGHUP→250ms→SIGKILL to a SINGLE PID after a wasted 3s grace — which (a) took ~5s
        // on every busy close, (b) couldn't reap a subagent in the group, and (c) too-often
        // lost the shell's history (see the per-step notes in `KillStep` / `KillTiming`).
        //
        // The child is a `setsid` session/process-group leader (portable-pty), so its PID
        // == PGID; we signal the whole group. `process_id()` is `Some` for a live child; if
        // somehow `None` (near-unreachable post-spawn), the SIGKILL step falls back to the
        // library's single-PID kill — best-effort, never worse than pre-WP3 for REAPING. Note
        // the None path skips the SIGHUP-with-grace step, so an interactive shell's on-exit
        // history save would be lost on that (near-unreachable) branch.
        let pgid = {
            let child = self.child.lock().map_err(|_| CcError::Lock)?;
            child.process_id().map(|p| p as libc::pid_t)
        };

        for &step in steps {
            match step {
                // 1) Ask to exit cleanly, poll briefly. An IDLE interactive session exits
                //    here (fastest, and the shell saves its own history); a BUSY one won't
                //    read it and we fall through.
                KillStep::CleanExitAttempt(window) => {
                    // M17 WP3 — a remote pane leaves copy-mode first, or `/exit` is swallowed.
                    if let Some(remote) = &self.remote_exit {
                        remote.cancel_before_exit();
                    }
                    let _ = self.send_input(&slash_command_bytes(self.exit_command));
                    if self.poll_reaped(window)? {
                        return Ok(());
                    }
                }
                // 2) SIGHUP the group (saves an interactive shell's history — SIGTERM/SIGKILL
                //    don't — AND reaches subagents/children a single-PID kill can't), then
                //    grace so the save lands.
                KillStep::HupGroupThenGrace(grace) => {
                    if let Some(pgid) = pgid {
                        signal_group(pgid, libc::SIGHUP);
                    }
                    if self.poll_reaped(grace)? {
                        return Ok(());
                    }
                }
                // 3) SIGKILL the group (force) for anything that trapped/ignored SIGHUP.
                KillStep::KillGroup => match pgid {
                    Some(pgid) => signal_group(pgid, libc::SIGKILL),
                    None => {
                        let mut child = self.child.lock().map_err(|_| CcError::Lock)?;
                        let _ = child.kill();
                    }
                },
                // 4) Reap the leader so the reader thread hits EOF (→ `cc-exit-<id>`) and no
                //    zombie lingers. Bounded; SIGKILL makes it quick.
                KillStep::ReapLeader => {
                    // Still `Ok`: the wait is bounded and the kill is best-effort. But a survivor
                    // of SIGKILL + the grace window may mean `cc-exit-<id>` never fires (the
                    // wedged-workspace case), so it must not degrade SILENTLY (paydown WP8, U1).
                    if !self.poll_reaped(DEFAULT_KILL_TIMING.hup_grace)? {
                        eprintln!(
                            "[claudesk] cc kill: leader not reaped within {:?} of SIGKILL",
                            DEFAULT_KILL_TIMING.hup_grace
                        );
                    }
                }
            }
        }
        Ok(())
    }

    /// M17 WP5 (Detach) — end this terminal WITHOUT asking it to exit ([`hang_up_steps`]): for a
    /// remote terminal only the local `ssh` client ends, and the remote session keeps running.
    pub(crate) fn hang_up(&self) -> Result<(), CcError> {
        self.run_teardown(&hang_up_steps(self.kill_timing))
    }

    /// Poll `child.try_wait()` for up to `window`, returning `Ok(true)` the moment the
    /// child is reaped, `Ok(false)` if the window elapses first. A `try_wait` error or a
    /// poisoned lock propagates. Shared by the [`CcSession::kill`] steps so the poll
    /// cadence (100ms) lives in one place. Inherent (not a trait method) — the kill
    /// executor uses it internally.
    fn poll_reaped(&self, window: Duration) -> Result<bool, CcError> {
        let deadline = Instant::now() + window;
        loop {
            {
                let mut child = self.child.lock().map_err(|_| CcError::Lock)?;
                match child.try_wait() {
                    Ok(Some(_)) => return Ok(true),
                    Ok(None) => {}
                    Err(e) => return Err(CcError::Io(e.to_string())),
                }
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Spawn CC LOCALLY: `cc_argv` (built by [`build_agent_argv`] in `SessionRegistry::spawn`,
    /// which maps the permission mode to `--permission-mode`, an override to `--model` and the
    /// resume arm) with `cwd = project_path`, through the generic [`Self::spawn_argv`] core.
    /// A remote session never comes here: `SessionRegistry::spawn` dispatches on
    /// [`SpawnTarget`] and sends it to [`RemoteCcSession::spawn_cc`] (paydown-2026-11-27 WP9:
    /// the dispatch used to live inside this constructor).
    ///
    /// The `TERM`/`COLORTERM` overrides in `env` are required because WP2 ran under a terminal
    /// that exported `TERM`, but a Tauri app has none, so CC would not detect a color TTY
    /// without them (`wp2-cc-pty-probe.md:67,176`).
    /// `env` (M12 WP4b) is the **already-composed** CC environment — build it with
    /// [`cc_spawn_env`], which decides whether `CLAUDESK_DRIVE_MODE` is present.
    ///
    /// ⚠️ **Takes the composed env rather than `(drive_mode, gate_enabled)` deliberately.**
    /// Two parameters that are one concept give a caller a way to supply the mode and forget
    /// the gate. With the composition done by one function, "gate off ⇒ no var" cannot be
    /// re-decided here — and
    /// `tests::the_cc_spawn_wires_the_gate_through_the_fail_closed_resolver` guards that this
    /// receives `cc_spawn_env`'s output rather than the shell-shared [`color_tty_env`] array.
    fn spawn(
        app: AppHandle,
        id: String,
        project_path: &str,
        cc_argv: &[String],
        env: &[(String, String)],
        cli: &'static AgentCli,
    ) -> Result<Self, CcError> {
        Self::spawn_argv(
            app,
            id,
            cc_argv,
            project_path,
            &borrow_env(env),
            // M19 WP3 — the agent's own exit command, teardown timing and not-found message.
            ExitSpec::for_agent(cli),
            // F-b A.8 — a CC spawn never INHERITS a config dir or a drive mode. See
            // `CC_SPAWN_ENV_REMOVE`. Removal runs before `env` is applied, so Claudesk's own
            // values (a profile's dir, the gated drive mode) win. The same list for every agent:
            // an `agy` spawn inheriting a parent CC's drive mode was seen live (WP1 P1).
            CC_SPAWN_ENV_REMOVE,
        )
    }

    /// Spawn the WP9 second-terminal panel's interactive login shell with
    /// `cwd = project_path`. Resolves the argv from `$SHELL` (via
    /// [`resolve_shell_argv`]) and reuses the same color-TTY env + generic
    /// [`Self::spawn_argv`] core as the CC spawn — the shared "drive a PTY process"
    /// path, so the `CcSession` seam is not bypassed (`CLAUDE.md`).
    ///
    /// **M10.5-WP2 — deliberately NO "running command" signal on this raw shell.** The
    /// active-close / active-quit guard (design prior
    /// `explicit-selectable-mode-over-inferred-mode`) keys "active" off the reliable M3
    /// CC status ONLY. Detecting whether *this* raw PTY shell has a foreground command
    /// running would need job-control introspection (`tcgetpgrp` vs the shell's pgid,
    /// backgrounded-job edge cases) — a broad, fragile surface for a low-certainty
    /// payoff. So a raw terminal's busyness is intentionally out of scope for v1: do NOT
    /// add foreground-process detection here by reflex. (If ever wanted, it's a new
    /// signal, not a bug fix.) See `workflow-system/state/archive/m10.5-wp2-active-close-confirmation.md` Phase 3.
    /// (Path corrected at the 2026-08-12 paydown sweep: the `workflow/` root moved to
    /// `workflow-system/state/` in the 2026-07-28 layout migration, breaking this pointer.)
    fn spawn_shell(app: AppHandle, id: String, project_path: &str) -> Result<Self, CcError> {
        let argv = resolve_shell_argv(std::env::var("SHELL").ok());
        Self::spawn_argv(
            app,
            id,
            &argv,
            project_path,
            &shell_spawn_env(),
            SHELL_EXIT,
            SHELL_SPAWN_ENV_REMOVE,
        )
    }

    /// Generic PTY-process spawn core: open a pty, launch `argv` with `cwd` + `env`,
    /// and start the reader thread that streams output to `cc-output-<id>` events.
    ///
    /// This is the single chokepoint both [`Self::spawn`] (CC) and
    /// [`Self::spawn_shell`] (WP9 terminal) delegate to; the (a)-vs-(c) decision
    /// (spec WP9) was (b) — keep the public `cc_spawn` command + tests untouched while
    /// giving the internals a generic argv core. `argv[0]` is the program; the rest
    /// are args. A missing program is classified via [`classify_spawn_error`].
    fn spawn_argv(
        app: AppHandle,
        id: String,
        argv: &[String],
        cwd: &str,
        env: &[(&str, &str)],
        exit: ExitSpec,
        env_remove: &[&str],
    ) -> Result<Self, CcError> {
        let on_exit = emit_exit_hook(&app, &id);
        Self::spawn_argv_with_exit(app, id, argv, cwd, env, exit, env_remove, on_exit)
    }

    /// [`Self::spawn_argv`] with the reader thread's END-OF-OUTPUT action supplied by the caller.
    /// Local sessions (via `spawn_argv`) emit `cc-exit-<id>`; a remote session's terminal decides
    /// first whether its pane merely lost the link (M17 WP3 Phase 5, [`RemoteCcSession`]).
    #[allow(clippy::too_many_arguments)]
    fn spawn_argv_with_exit(
        app: AppHandle,
        id: String,
        argv: &[String],
        cwd: &str,
        env: &[(&str, &str)],
        exit: ExitSpec,
        env_remove: &[&str],
        on_exit: ExitHook,
    ) -> Result<Self, CcError> {
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| CcError::Spawn("empty argv".to_string()))?;

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| CcError::Spawn(e.to_string()))?;

        let cmd = compose_command(CommandBuilder::new(program), args, cwd, env, env_remove);

        let child = pair
            .slave
            .spawn_command(cmd)
            // The "claude not on PATH" (or shell-not-found) case lands here — classify
            // so the user sees actionable guidance, not a bare `os error 2`.
            .map_err(|e| classify_spawn_error(&e.to_string(), exit.not_found))?;
        // The child owns the slave end now; drop ours so EOF propagates on exit.
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| CcError::Spawn(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| CcError::Spawn(e.to_string()))?;

        // Start in BUFFERING mode (Some(empty)) — output accumulates here until the
        // frontend attaches its listener and calls `cc_ready` (→ mark_ready), which
        // flushes + switches to live. Closes the shell-prompt race.
        let backlog: OutputBacklog = Arc::new(Mutex::new(Some(Vec::new())));
        let output_event = format!("cc-output-{id}");

        Self::spawn_reader_thread(
            app.clone(),
            reader,
            Arc::clone(&backlog),
            output_event.clone(),
            on_exit,
        );

        Ok(Self {
            master: pair.master,
            writer: Mutex::new(writer),
            child: Mutex::new(child),
            exit_command: exit.command,
            kill_timing: exit.timing,
            backlog,
            output_event,
            app,
            remote_exit: None,
        })
    }

    /// Pump PTY → `cc-output-<id>` (base64) until EOF, then run `on_exit` (for a local session:
    /// emit `cc-exit-<id>`, see [`emit_exit_hook`]).
    ///
    /// Reader-thread lifecycle (same invariant the WP2 harness documents): the loop
    /// ends on `read() == 0` (EOF), which the master delivers once the child exits
    /// and the last slave handle is dropped. The thread self-terminates; no join.
    ///
    /// Per chunk: if `backlog` is still `Some` (frontend not yet subscribed), APPEND the
    /// encoded chunk there; once `mark_ready` has set it to `None`, emit live. This
    /// guarantees no output is lost between spawn and the frontend's `listen()` attaching.
    fn spawn_reader_thread(
        app: AppHandle,
        mut reader: Box<dyn std::io::Read + Send>,
        backlog: OutputBacklog,
        output_event: String,
        on_exit: ExitHook,
    ) {
        thread::spawn(move || {
            let engine = base64::engine::general_purpose::STANDARD;
            let mut buf = [0u8; READ_CHUNK];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let encoded = engine.encode(&buf[..n]);
                        // Buffer until the frontend is ready, then emit live (route_chunk
                        // is the pure decision; mark_ready takes the same lock to flush+
                        // flip, so there's no lost/duplicated chunk at the seam). A failed
                        // emit means the frontend went away; keep draining the PTY anyway.
                        if let Some(live) = route_chunk(&backlog, encoded) {
                            let _ = app.emit(&output_event, live);
                        }
                    }
                    Err(_) => break,
                }
            }
            on_exit.finish_output();
        });
    }

    /// The child's exit code once it has been reaped, polling for up to `window`; `None` if it
    /// has not exited by then (or the lock is poisoned). Used after EOF, when the child is
    /// exiting, by a remote session's classifier ([`remote::classify_inner_exit`]).
    fn exit_code_within(&self, window: Duration) -> Option<u32> {
        let deadline = Instant::now() + window;
        loop {
            {
                let mut child = self.child.lock().ok()?;
                if let Ok(Some(status)) = child.try_wait() {
                    return Some(status.exit_code());
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl CcSession for PtyCcSession {
    fn pid(&self) -> Option<u32> {
        if self.remote_exit.is_some() {
            return None;
        }
        self.child.lock().ok()?.process_id()
    }

    fn send_input(&self, bytes: &[u8]) -> Result<(), CcError> {
        let mut writer = self.writer.lock().map_err(|_| CcError::Lock)?;
        writer
            .write_all(bytes)
            .map_err(|e| CcError::Io(e.to_string()))?;
        writer.flush().map_err(|e| CcError::Io(e.to_string()))?;
        Ok(())
    }

    fn resize(&self, cols: u16, rows: u16) -> Result<(), CcError> {
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| CcError::Io(e.to_string()))
    }

    fn kill(&self) -> Result<(), CcError> {
        self.run_teardown(&kill_steps(self.kill_timing))
    }

    /// Frontend has attached its `cc-output-<id>` listener and is ready to receive.
    /// Flush the buffered backlog (emit each chunk in order) and switch the reader thread
    /// to live mode (`backlog` → `None`). Idempotent: a second call is a no-op (backlog
    /// already taken). The consumer of the spawn-time buffering — closes the shell race.
    fn mark_ready(&self) {
        // Flip Some→None (reader switches to live) and flush the buffered chunks in order,
        // ALL under one backlog-lock hold (drain_backlog_emitting) so a reader-thread chunk
        // produced during the flush can't emit ahead of a buffered one (m2-wp9 MINOR #1 —
        // the prior drain-then-emit released the lock before flushing, leaving that window).
        drain_backlog_emitting(&self.backlog, |chunk| {
            let _ = self.app.emit(&self.output_event, chunk);
        });
    }
}

/// A live session plus the spawn-time facts a caller may need to read back.
///
/// ⚠️ **M13.5 WP4 P1.2 — one map entry, not two parallel maps.** The obvious shape was a
/// sibling `HashMap<String, Option<DriveMode>>` beside `sessions`, and it is wrong here: every
/// removal path (`take`, `kill_all`, and the test-only `insert`) would have to remove from both,
/// so a future path that forgets one leaves a stale mode readable for a session that no longer
/// exists. That is precisely the defect shape `arch.md` names as this repo's most-repeated —
/// *"a mechanism correct in itself sitting behind a caller that does not honor it"* — whose
/// structural fix is to funnel shared-state writes through ONE place rather than add assertions.
/// Bundling the value into the map's entry makes desync unrepresentable instead of merely
/// tested-for.
///
/// ⚠️ **Not on the [`CcSession`] trait, deliberately.** That trait is the "how to drive CC"
/// seam (`arch.md`: never bypass it when calling CC), and a display-only spawn fact is not part
/// of driving anything. Putting it there would also force every impl — including test fakes and
/// the shell sessions, which have no drive mode at all — to answer a question that is not theirs.
struct RegisteredSession {
    session: Box<dyn CcSession>,
    /// M18 WP2 — what this session's spawn told CC about permissions, for the bypass-warning
    /// read ([`crate::bypass_prompt`]). Recorded from the argv the spawn actually built, so the
    /// fire-time read never re-derives it from a setting that may have changed since.
    permission: SpawnPermission,
    /// The EFFECTIVE drive mode this session spawned under — post-gate, so `None` means it
    /// received no `CLAUDESK_DRIVE_MODE` at all. See [`ResolvedCcSpawnEnv::drive_mode`].
    ///
    /// ⚠️ Always `None` for shell sessions: [`SessionRegistry::spawn_shell`] passes no drive
    /// mode because the login shell must never receive that var ([`shell_spawn_env`]).
    drive_mode: Option<crate::config_store::DriveMode>,
    /// F-b — the name of the profile this CC session SPAWNED under (`None` = default). The
    /// frontend reads it back (`cc_session_profile`) because a respawn re-reads `projects.json`,
    /// so the row's value at open is not the truth for the running process.
    profile: Option<String>,
    /// M17 WP3 — a REMOTE session's handle (`None` locally): what `cc_inject` needs to prepare
    /// its pane, and its host, for the per-host cap ([`RemoteExit::host`]).
    remote: Option<RemoteExit>,
    /// M19 WP4 — the agent CLI this session SPAWNED (`resolve_spawn_agent`'s answer), read by
    /// `cc_inject`'s caps gate ([`SessionRegistry::agent_of`]). `None` for the login-shell pane:
    /// it runs no agent, so no agent's caps apply to it.
    agent: Option<Agent>,
    /// When the OPERATOR last typed Ctrl+S here (epoch ms): CC's "stash the draft". Read by the
    /// phone's `remote_session`, which must not type while a stash may be held.
    ctrl_s_at_ms: Option<u64>,
}

/// M18 WP2 — the permission posture a session STARTED CC with, which decides whether CC can open
/// on its "Bypass Permissions mode" warning (probe table: `crate::bypass_prompt`'s module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnPermission {
    /// CC started with `--permission-mode <mode>`.
    Flag(CcPermissionMode),
    /// CC started with NO `--permission-mode` (a listed profile, F-b): the profile's own
    /// `settings.json` `permissions.defaultMode` governs.
    Unflagged,
    /// No CC process started here: a remote reattach (the session was already running), or a
    /// login shell. No startup dialog is possible.
    NoStart,
}

/// M18 WP2 — the [`SpawnPermission`] a CC spawn records: what [`spawn_permission_mode`] chose for
/// the argv, or [`SpawnPermission::NoStart`] for a remote reattach (which runs no `claude`).
///
/// M19 WP3: an agent whose CLI does not take `--permission-mode` (`PermissionFlag::BypassOnly`)
/// is not Claude Code and cannot show CC's bypass warning, so it records `NoStart` too. That keeps
/// [`crate::bypass_prompt`]'s CC-only reasoning from ever being applied to it.
fn recorded_spawn_permission(
    argv_mode: Option<CcPermissionMode>,
    reattach: bool,
    permission: PermissionFlag,
) -> SpawnPermission {
    match (reattach, permission, argv_mode) {
        (true, _, _) | (_, PermissionFlag::BypassOnly(_), _) => SpawnPermission::NoStart,
        (false, PermissionFlag::ModeValue, Some(mode)) => SpawnPermission::Flag(mode),
        (false, PermissionFlag::ModeValue, None) => SpawnPermission::Unflagged,
    }
}

/// Owns the live sessions. Registered as `State<Mutex<SessionRegistry>>` in `lib.rs`;
/// command handlers lock it to reach a session. Id minting and the map operations are
/// pure enough to unit-test without spawning `claude`.
pub struct SessionRegistry {
    next_id: usize,
    sessions: HashMap<String, RegisteredSession>,
}

impl SessionRegistry {
    pub fn new() -> Self {
        Self {
            next_id: 0,
            sessions: HashMap::new(),
        }
    }

    /// Mint the next session id (monotonic, deterministic — test-friendly, matches the
    /// `cc-<n>` shape the frontend expects, no `Date`/`random`).
    fn mint_id(&mut self) -> String {
        self.next_id += 1;
        format!("cc-{}", self.next_id)
    }

    /// Insert an already-constructed session under a fresh id, returning the id.
    /// Test-only: lets tests register a fake session without spawning a real PTY.
    #[cfg(test)]
    fn insert(&mut self, make: impl FnOnce(String) -> Box<dyn CcSession>) -> String {
        let id = self.mint_id();
        self.sessions.insert(
            id.clone(),
            RegisteredSession {
                session: make(id.clone()),
                permission: SpawnPermission::NoStart,
                drive_mode: None,
                profile: None,
                remote: None,
                agent: Some(Agent::Claude),
                ctrl_s_at_ms: None,
            },
        );
        id
    }

    /// Test-only, visible to `commands.rs`'s tests: register a fake local session running a
    /// basic-tier agent (no `workflow` cap), for `cc_inject`'s caps gate.
    #[cfg(test)]
    pub(crate) fn insert_agy_for_test(
        &mut self,
        make: impl FnOnce(String) -> Box<dyn CcSession>,
    ) -> String {
        let id = self.insert(make);
        if let Some(s) = self.sessions.get_mut(&id) {
            s.agent = Some(Agent::Agy);
        }
        id
    }

    /// Test-only, visible to `commands.rs`'s tests: register a fake local session.
    #[cfg(test)]
    pub(crate) fn insert_for_test(
        &mut self,
        make: impl FnOnce(String) -> Box<dyn CcSession>,
    ) -> String {
        self.insert(make)
    }

    /// Test-only: register a fake REMOTE session on `host`, returning its id.
    #[cfg(test)]
    pub(crate) fn insert_remote_for_test(
        &mut self,
        host: &str,
        make: impl FnOnce(String) -> Box<dyn CcSession>,
    ) -> String {
        self.insert_remote(host, make);
        format!("cc-{}", self.next_id)
    }

    /// Test-only: register a fake REMOTE session on `host` (for the per-host cap).
    #[cfg(test)]
    fn insert_remote(&mut self, host: &str, make: impl FnOnce(String) -> Box<dyn CcSession>) {
        let id = self.mint_id();
        self.sessions.insert(
            id.clone(),
            RegisteredSession {
                session: make(id),
                permission: SpawnPermission::NoStart,
                drive_mode: None,
                profile: None,
                remote: Some(RemoteExit::for_test(host)),
                agent: Some(Agent::Claude),
                ctrl_s_at_ms: None,
            },
        );
    }

    /// The remote handle of session `id` (`None` for a local session), for `cc_inject`.
    pub fn remote_of(&self, id: &str) -> Result<Option<RemoteExit>, CcError> {
        self.sessions
            .get(id)
            .map(|s| s.remote.clone())
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    /// M19 WP4 — the agent session `id` spawned (`None` for the login-shell pane), for
    /// `cc_inject`'s caps gate.
    pub fn agent_of(&self, id: &str) -> Result<Option<Agent>, CcError> {
        self.sessions
            .get(id)
            .map(|s| s.agent)
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    /// Session `id`'s local agent process ([`CcSession::pid`]).
    pub fn pid(&self, id: &str) -> Result<Option<u32>, CcError> {
        Ok(self.get(id)?.pid())
    }

    /// How many live REMOTE sessions run on `host`.
    pub fn remote_count(&self, host: &str) -> usize {
        self.sessions
            .values()
            .filter(|s| s.remote.as_ref().map(RemoteExit::host) == Some(host))
            .count()
    }

    /// M17 WP3 — refuse a remote session past [`remote::MAX_REMOTE_SESSIONS_PER_HOST`] with a plain
    /// message rather than failing in ssh (arch §B).
    fn admit_remote(&self, host: &str) -> Result<(), CcError> {
        match remote_cap_refusal(host, self.remote_count(host)) {
            Some(msg) => Err(CcError::Spawn(msg)),
            None => Ok(()),
        }
    }

    /// Spawn a real CC session for `project_path` and register it.
    ///
    /// Reads TWO persisted settings at spawn time, both of which take effect on the
    /// *next* spawn rather than retroactively (argv is fixed once per process):
    /// - the **app-global** `cc_permission_mode` (default [`CcPermissionMode::Default`])
    ///   → CC's `--permission-mode`;
    /// - the **per-project** `default_model` for `project_path` (M11.5 WP1) → CC's
    ///   `--model`, omitted entirely when unset so CC applies its own default.
    ///
    /// **Both reads degrade to the inherit-the-default value on ANY failure** (no
    /// app-data dir, unreadable or malformed `projects.json`, no record for this path).
    /// A config problem must never block a spawn: a workspace that opens with CC's
    /// default model is a mild surprise, whereas a workspace that refuses to open is a
    /// dead click. This is why the store's reader returns `Result` and the degradation
    /// decision lives *here*, at the call site, rather than being swallowed downstream.
    ///
    /// `intent` is which picker door opened the workspace (M12 WP3 P4.6). The auto-resume argv
    /// arm fires only for [`OpenIntent::Fire`]; the `⏵` door neither resumes **nor consumes the
    /// flag**, so the announcement survives for the next open.
    pub fn spawn(
        &mut self,
        app: AppHandle,
        project_path: &str,
        intent: OpenIntent,
        target: SpawnTarget,
    ) -> Result<String, CcError> {
        let data_dir = app.path().app_data_dir().ok();
        // The remote half of the target (`None` = local): every remote fact below reads this.
        let remote = match &target {
            SpawnTarget::Local => None,
            SpawnTarget::Remote(r) => Some(r.as_ref()),
        };
        // M19 WP3 — THE AGENT, resolved before any other decision: an agent the target has no
        // capability for is refused before the remote cap is counted, the profile is resolved or
        // the unclean flag is consumed, so a refused open spends nothing. Every later step asks
        // `caps` / `cli`, never the agent value (the funnel rule). (WP4: an unknown stored value
        // reads as Claude Code, operator ruling; it is no longer a refusal.)
        let agent = resolve_spawn_agent(
            data_dir
                .as_deref()
                .map(|dir| crate::config_store::read_project_agent(dir, Path::new(project_path))),
        );
        check_agent_target(agent, remote.is_some())?;
        let caps = agent_caps(agent);
        let cli = agent.cli();
        // M17 WP3 — a ninth remote session on one host is refused FIRST: before the profile is
        // resolved and before the unclean flag is consumed, so a refused open spends nothing.
        if let Some(r) = remote {
            self.admit_remote(r.target.host())?;
        }
        // M17 WP5: how a remote session opens. An attach runs under the mode it was SPAWNED with
        // (read over the link by the caller), not the row's stored one. `None` = local.
        let remote_open = remote.map(|r| r.open);
        // M17 WP4: a remote session's transcript answer, asked over the link by the caller.
        let remote_transcript = remote.map(|r| r.has_transcript);
        let remote_handle = remote.map(RemoteSpawn::exit_handle);
        // F-b — THE PROFILE, resolved FIRST. ⚠️ Before the unclean-exit consume below and before
        // any PTY opens: a refused spawn (unlisted profile, dir gone, unreadable list) must leave
        // the crash signal exactly as it found it and start nothing. See `resolve_spawn_profile`
        // for why this degrades differently from the model read.
        // M19: an agent without the `profiles` cap reads no profile at all (its row cannot name
        // one: the `config_store` invariant), so it can never be given a `CLAUDE_CONFIG_DIR`.
        let profile =
            resolve_spawn_profile(data_dir.as_deref().filter(|_| caps.profiles).map(|dir| {
                (
                    crate::config_store::read_project_profile(dir, Path::new(project_path)),
                    move || crate::config_store::profiles::read_profiles(dir),
                )
            }))?;
        let mode = data_dir
            .as_deref()
            .and_then(|dir| crate::config_store::settings::read_cc_permission_mode(dir).ok())
            .unwrap_or_default();
        // M12 WP4b — THE DRIVE-MODE SIGNAL. Both raw reads happen HERE (this is where
        // `data_dir` lives, same reason as the model read below) and are handed to ONE resolver
        // that owns every decision: fail-closed gate, degrade-to-None mode, and whether the
        // `CLAUDESK_DRIVE_MODE` var is present at all.
        //
        // ⚠️ Do NOT inline the gate/mode resolution back into this function. It lives in
        // `resolve_cc_spawn_env` so a test can drive the WIRING with real degraded inputs —
        // three successive source-text guards over this call site were each measured vacuous
        // (see that function's doc comment). One resolver = one path to assert.
        //
        // ⚠️ The gate is FAIL-CLOSED: an unreadable settings file gates OFF, never on. A missed
        // signal costs one re-asked question; leaking the var into a session that never opted
        // into the workflow layer is the failure that matters. Drive mode is on the GATED side
        // of WP3's per-arm split — `--continue` is a stock CC flag and stays ungated, but this
        // arm names a companion-workflow concept.
        // M18 WP4 — the funnel's host input: a remote spawn reads its host's cached substrate
        // (the open check that preceded this spawn wrote it); unknown fails closed.
        let host_substrate = remote.map(|r| r.links.substrate(r.target.host()));
        let host = match &host_substrate {
            None => crate::config_store::profiles::HostInput::Local,
            Some(s) => crate::config_store::profiles::HostInput::Remote(s),
        };
        // M19 WP3 — the agent's spawn env, composed by ONE resolver a test drives with the real
        // agent (`resolve_agent_spawn_env`): it reads the gate and the mode only for an agent
        // with the `workflow` cap, and adds the agent's hook-socket var.
        let hook_socket = crate::hook_socket::commands::hook_socket_path(&app).ok();
        let resolved_env = resolve_agent_spawn_env(
            agent,
            data_dir.as_deref().map(|dir| {
                move || crate::config_store::settings::read_workflow_features_enabled(dir)
            }),
            data_dir.as_deref().map(|dir| {
                move || crate::config_store::read_default_drive_mode(dir, Path::new(project_path))
            }),
            profile.as_ref(),
            host,
            hook_socket.as_deref(),
        );
        // M13.5 WP4 P1.2 — retain the EFFECTIVE mode this session is about to spawn under, so
        // a workspace-side readout can answer "stored ≠ running" truthfully. Read back via
        // `session_drive_mode`. See `ResolvedCcSpawnEnv` for why the value is post-gate.
        let spawned_drive_mode = running_drive_mode(remote_open, resolved_env.drive_mode);
        let cc_env = resolved_env.env;
        // M19: an agent without the `model_override` cap reads no model (and `build_agent_argv`
        // would drop one anyway).
        let model = resolve_spawn_model(
            data_dir
                .as_deref()
                .filter(|_| caps.model_override)
                .map(|dir| crate::config_store::read_default_model(dir, Path::new(project_path))),
        );
        // M12 WP3 Phase 4 — THE AUTO-RESUME ARGV ARM. Resolved HERE, in the backend, and
        // resolved by CONSUMING the flag rather than merely reading it.
        //
        // ⚠️ Why the backend decides and not the frontend, which already computed a
        // `pending_action`: the fire must **consume** the flag (read-and-clear, so a
        // `--continue` fires at most once per unclean exit). If the frontend decided, the
        // consume would be a separate call that could diverge from what actually spawned —
        // the flag cleared for a spawn that failed, or a spawn resuming on a flag that was
        // never cleared. One function reads, decides, clears, and spawns.
        //
        // ⚠️ ORDERING vs the DEFAULT-SET below is subtle and load-bearing: this consume runs
        // BEFORE `should_set_unclean_flag` re-sets the flag for the session being started.
        // That sequence is correct and intentional — consume clears the PREVIOUS session's
        // flag (the signal we are acting on), then the set marks THIS session as in-flight.
        // Reversing them would consume the flag this very spawn just set, so nothing would
        // ever resume. `consume_before_set_or_nothing_ever_resumes` pins it.
        //
        // ⚠️ `consume_and_persist` canonicalizes via `key_for` internally. A reader that
        // skips that silently matches nothing — no error, just a flag that never fires.
        // ⚠️ P4.6 — GATED ON THE OPEN INTENT. The `⏵` no-fire door reaches this same function,
        // and before the gate existed it resumed anyway: the frontend's `pending_action` governs
        // only the *inject* arm, so an unauthorized argv arm was invisible to it. The gate is
        // checked BEFORE `consume_and_persist` (via the `&&` short-circuit) so a no-fire open
        // leaves the flag intact — spending it here would delete the very announcement the user
        // declined to act on, and the NEXT open would find nothing to resume.
        // ⚠️ M13.5 WP4 — the whole decision lives in `resolve_resume_arm`, NOT inline here.
        // See that function's doc comment for why the extraction is load-bearing rather than
        // tidy: an inline version left a mutant that dropped the `TurnRespawn` arm green across
        // all 862 tests, because the predicates were proven and the CALLER was not.
        // M19 WP3: remember whether this open spent a set flag, so a spawn that then fails can
        // put it back (`should_set_unclean_flag`'s `consumed` term).
        let consumed = std::cell::Cell::new(false);
        let resume = resolve_resume_arm(intent, || {
            let spent = data_dir
                .as_deref()
                .is_some_and(|dir| crate::session_state::consume_and_persist(dir, project_path));
            consumed.set(spent);
            spent
        });
        // F-b probe P1.1 (2): `--continue` with nothing to continue EXITS CC. Checked against the
        // profile's own config root — a profile's transcripts are not under `~/.claude`.
        // M19 WP3: this guard is the `--continue` (Claude) arm. A conversation-id agent never
        // reaches it, and never gets `--continue` at all.
        let home = app.path().home_dir().ok();
        let resume = resolve_agent_resume(
            cli.resume,
            resume,
            || {
                has_transcript_to_continue(
                    remote_transcript,
                    profile.as_ref().map(|p| p.dir.as_path()),
                    home.as_deref(),
                    Path::new(project_path),
                )
            },
            // M19 WP3 — the conversation-id agent's EXACT-key lookup (never `-c`). No home → no
            // lookup → fresh.
            || {
                home.as_deref()
                    .and_then(|h| agent_conversation_id(agent, h, Path::new(project_path)))
            },
        );

        let id = self.mint_id();
        let argv_mode = spawn_permission_mode(mode, profile.as_ref().map(|p| p.dir.as_path()));
        let permission = recorded_spawn_permission(
            argv_mode,
            matches!(remote_open, Some(RemoteOpen::Attach(_))),
            cli.permission,
        );
        // ONE argv for either target. The dispatch on WHERE the session runs lives here, beside
        // the `SpawnTarget` it reads (paydown-2026-11-27 WP9: it lived inside the PTY constructor).
        let cc_argv = build_agent_argv(agent, argv_mode, model.as_deref(), &resume);
        let spawned: Result<Box<dyn CcSession>, CcError> = match target {
            SpawnTarget::Local => {
                PtyCcSession::spawn(app, id.clone(), project_path, &cc_argv, &cc_env, cli)
                    .map(|s| Box::new(s) as Box<dyn CcSession>)
            }
            SpawnTarget::Remote(r) => {
                RemoteCcSession::spawn_cc(app, id.clone(), &cc_argv, &cc_env, cli, *r)
                    .map(|s| Box::new(s) as Box<dyn CcSession>)
            }
        };

        // M12 WP2 — DEFAULT-SET the unclean-exit flag, so a crash (which runs no code at
        // all) leaves it set for free and the next open can offer `/resume`. Only a clean
        // exit clears it.
        //
        // ⚠️ ORDERING IS LOAD-BEARING: a flag set for a spawn that then FAILED would fire a
        // `/resume` on the next open for a session that never existed. The spawn result is
        // therefore passed to `should_set_unclean_flag` as an explicit term and the `?` is
        // deferred to *after* this block — so the guarantee is a property of the predicate
        // (which a test can drive) rather than of statement order (which it cannot). See
        // P2.7 / the verify-auto F9 back-loop: the earlier version was correct but nothing
        // would have gone red if someone moved it above the `?`.
        //
        // Best-effort, matching the `read_cc_permission_mode` / `read_default_model`
        // degradation posture documented above: a workspace that opens without its flag
        // recorded costs one missed auto-resume, whereas a workspace that refuses to open
        // is a dead click. The failure direction is deliberately "no auto-fire".
        if should_set_unclean_flag(spawned.is_ok(), consumed.get(), data_dir.as_deref()) {
            if let Some(dir) = data_dir.as_deref() {
                crate::session_state::set_and_persist(dir, project_path);
            }
        }
        // M17 WP5 — a remote session's local record says Claudesk started it (default-set like the
        // flag above, so a crash leaves `running`). The decision lives in `record_remote_spawn`,
        // which a test drives; `a_remote_spawn_records_running_through_record_remote_spawn` pins
        // this call and its arguments.
        record_remote_spawn(
            data_dir.as_deref(),
            project_path,
            spawned.is_ok(),
            remote_open,
            &cc_env,
        );

        let session = spawned?;
        self.sessions.insert(
            id.clone(),
            RegisteredSession {
                session,
                permission,
                drive_mode: spawned_drive_mode,
                profile: profile.map(|p| p.name),
                remote: remote_handle,
                agent: Some(agent),
                ctrl_s_at_ms: None,
            },
        );
        Ok(id)
    }

    /// Spawn the WP9 second-terminal panel's shell for `project_path` and register it
    /// in the SAME registry (so `cc_input`/`cc_resize`/`cc_kill` + the window-close
    /// `kill_all` reaping all apply unchanged — the shell session is just another
    /// `CcSession`).
    pub fn spawn_shell(&mut self, app: AppHandle, project_path: &str) -> Result<String, CcError> {
        let id = self.mint_id();
        let session = PtyCcSession::spawn_shell(app, id.clone(), project_path)?;
        self.sessions.insert(
            id.clone(),
            RegisteredSession {
                session: Box::new(session),
                // A login shell starts no CC, so it can show no CC startup dialog.
                permission: SpawnPermission::NoStart,
                // ⚠️ Structurally `None`, not merely unset: the login shell must never receive
                // `CLAUDESK_DRIVE_MODE` (`shell_spawn_env` enforces the boundary), so there is
                // no mode for a shell session to be running under.
                drive_mode: None,
                // A login shell is not CC; it runs under no profile.
                profile: None,
                remote: None,
                // ...and no agent: no agent's caps apply to what is typed into it.
                agent: None,
                ctrl_s_at_ms: None,
            },
        );
        Ok(id)
    }

    pub fn input(&self, id: &str, bytes: &[u8]) -> Result<(), CcError> {
        self.get(id)?.send_input(bytes)
    }

    /// [`Self::input`] for the operator's OWN keystrokes (`cc_input`), noting a Ctrl+S. Bytes
    /// Claudesk types itself go through `input`: its own stash comes back with its own command.
    pub fn operator_input(&mut self, id: &str, bytes: &[u8]) -> Result<(), CcError> {
        self.input(id, bytes)?;
        // A paste arrives whole, bracketed; a 0x13 inside it is text, not the key.
        if bytes.contains(&0x13) && !bytes.starts_with(b"\x1b[200~") {
            if let Some(s) = self.sessions.get_mut(id) {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                s.ctrl_s_at_ms = now.ok().and_then(|d| u64::try_from(d.as_millis()).ok());
            }
        }
        Ok(())
    }

    /// When the operator last typed Ctrl+S into session `id` (epoch ms).
    pub fn ctrl_s_at_ms(&self, id: &str) -> Option<u64> {
        self.sessions.get(id)?.ctrl_s_at_ms
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), CcError> {
        self.get(id)?.resize(cols, rows)
    }

    /// Mark a session ready (frontend listener attached): flush its output backlog.
    pub fn ready(&self, id: &str) -> Result<(), CcError> {
        self.get(id)?.mark_ready();
        Ok(())
    }

    // ⚠️ THERE IS DELIBERATELY NO `kill(&mut self, id)` HERE — DO NOT RE-ADD ONE.
    //
    // It existed until 2026-08-25 and was removed as part of the P1 close-hang fix. Its whole
    // body was `self.take(id)?.kill()`, which reads as harmless but BLOCKS for the full
    // `PtyCcSession::kill` window (~800ms, unbounded when the leader resists reaping) — and its
    // only caller was the synchronous `#[tauri::command] cc_kill`, which Tauri dispatches on the
    // MAIN THREAD. The result was a frozen single-window app on every slow-reaping close.
    //
    // A convenience wrapper that hides a multi-hundred-millisecond sleep behind a one-line call
    // is exactly how that defect got written, so the convenience is not restored. Callers use
    // `take()` and own the decision of WHERE to run the teardown. `kill_all` keeps its own
    // (already-threaded) path.

    /// M17 WP5 (Detach) — take session `id` out ONLY if it can detach. A session that cannot (a
    /// local one) stays registered and the call fails, so a Detach never removes a session that
    /// then has no kill (it would leak its process).
    pub fn take_detachable(&mut self, id: &str) -> Result<Box<dyn CcSession>, CcError> {
        match self.sessions.get(id) {
            None => Err(CcError::UnknownSession(id.to_string())),
            Some(entry) if !entry.session.can_detach() => Err(CcError::Unsupported(
                "only a remote workspace can be detached".into(),
            )),
            Some(_) => self.take(id),
        }
    }

    /// Remove a session from the registry and hand back ownership **without killing it**.
    ///
    /// The caller becomes responsible for calling `kill()` on it — the point being that the
    /// caller can do so *off* the main thread while this method's registry-lock hold stays
    /// O(1). [`CcSession`] is `Send` (the supertrait), so the returned box moves into a worker
    /// freely; this is the same ownership move [`Self::kill_all`] already makes per session.
    ///
    /// ⚠️ Removal is the commit point: once this returns `Ok`, the session is out of the map
    /// and nothing else can reach it, so a caller that drops the box without calling `kill()`
    /// leaks the child process. Kill it or hand it to something that will.
    pub fn take(&mut self, id: &str) -> Result<Box<dyn CcSession>, CcError> {
        self.sessions
            .remove(id)
            .map(|entry| entry.session)
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    /// The EFFECTIVE drive mode session `id` spawned under, or `None` if it received no
    /// `CLAUDESK_DRIVE_MODE` (gate off, no project mode, a degraded read, or a shell session).
    ///
    /// ⚠️ **M13.5 WP4 P1.2 — this is the RUNNING value, and it is deliberately not the stored
    /// one.** `projects.json` answers *"what will the next spawn use"*; this answers *"what is
    /// this session actually running under"*. They diverge the moment the operator changes the
    /// mode mid-session, because a live process's environment is fixed — which is the entire
    /// reason the workspace surface needs both.
    ///
    /// Returns `Err(UnknownSession)` rather than `Ok(None)` for an id that is not registered:
    /// "no such session" and "a session running under no mode" are different answers, and
    /// collapsing them would let a caller render a confident readout for a dead workspace.
    pub fn drive_mode(&self, id: &str) -> Result<Option<crate::config_store::DriveMode>, CcError> {
        self.sessions
            .get(id)
            .map(|entry| entry.drive_mode)
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    /// M18 WP2 — the permission posture session `id` started CC with ([`SpawnPermission`]).
    pub fn spawn_permission(&self, id: &str) -> Result<SpawnPermission, CcError> {
        self.sessions
            .get(id)
            .map(|entry| entry.permission)
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    /// F-b — the profile a live session spawned under (`None` = default).
    pub fn profile(&self, id: &str) -> Result<Option<String>, CcError> {
        self.sessions
            .get(id)
            .map(|entry| entry.profile.clone())
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    /// Kill every live session (window-close shutdown). Best-effort: a failure on one
    /// session does not stop the others. Returns the **ids of the sessions killed OK**
    /// (M9 WP6.5: the `CloseRequested` handler writes an explicit session-end marker per
    /// killed id; callers wanting the count use `.len()`).
    ///
    /// PARALLELIZED (M4 WP2): each `kill()` blocks up to a ~800ms forced-kill window
    /// ([`PtyCcSession::kill`] — 500ms exit-poll + 300ms SIGHUP grace, per `DEFAULT_KILL_TIMING`).
    /// At N>1 a sequential loop would serialize to N×800ms of window-close latency. Instead we
    /// drain every session out of the map, spawn one thread per session to run its `kill()`, and
    /// join them — so the N grace windows OVERLAP and total close latency is ~one window
    /// (~800ms), not N×. The registry's own
    /// `Mutex` (held by the `CloseRequested` caller) is released the moment this returns;
    /// the threads are joined inside this call so no kill is orphaned. Sessions are
    /// `Send` (the [`CcSession`] supertrait), so moving each `Box` into its thread is sound.
    pub fn kill_all(&mut self) -> Vec<String> {
        // Drain ownership of every session out of the map first (so the threads own
        // them outright — no shared borrow of `self` across threads). Keep the id paired
        // with its session so we can report which ids killed OK.
        let sessions: Vec<(String, Box<dyn CcSession>)> = self
            .sessions
            .drain()
            .map(|(id, entry)| (id, entry.session))
            .collect();

        let handles: Vec<thread::JoinHandle<Option<String>>> = sessions
            .into_iter()
            .map(|(id, session)| thread::spawn(move || session.kill().is_ok().then_some(id)))
            .collect();

        // Join all — the slowest grace window bounds the total, not the sum. A thread that
        // panicked (join Err) or whose kill failed contributes no id (best-effort).
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    }

    fn get(&self, id: &str) -> Result<&dyn CcSession, CcError> {
        self.sessions
            .get(id)
            .map(|entry| entry.session.as_ref())
            .ok_or_else(|| CcError::UnknownSession(id.to_string()))
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.sessions.len()
    }
}

impl Default for SessionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod claude_spawn_golden;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_store::profiles::HostInput;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// M19 WP3 — the pre-M19 `build_agent_argv(mode, model, resume)` shape, for the many tests
    /// that pin Claude's argv: the new builder with the Claude agent.
    fn claude_argv(
        mode: Option<CcPermissionMode>,
        model: Option<&str>,
        resume: ResumeArm,
    ) -> Vec<String> {
        let resume = resolve_agent_resume(
            Agent::Claude.cli().resume,
            resume,
            || true,
            || None::<String>,
        );
        build_agent_argv(Agent::Claude, mode, model, &resume)
    }

    // --- M19 WP3 P2.2–P2.5: the basic-tier agent's spawn -----------------------------------

    const ALL_MODES: [CcPermissionMode; 6] = [
        CcPermissionMode::Default,
        CcPermissionMode::Plan,
        CcPermissionMode::AcceptEdits,
        CcPermissionMode::Auto,
        CcPermissionMode::DontAsk,
        CcPermissionMode::BypassPermissions,
    ];

    #[test]
    fn agy_argv_is_the_bypass_flag_iff_bypass_and_never_a_model_or_continue() {
        for mode in ALL_MODES.map(Some).into_iter().chain([None]) {
            for resume in [ResumeArg::Fresh, ResumeArg::Continue] {
                for model in [None, Some("opus"), Some("  ")] {
                    let argv = build_agent_argv(Agent::Agy, mode, model, &resume);
                    let want: Vec<&str> = if mode == Some(CcPermissionMode::BypassPermissions) {
                        vec!["agy", "--dangerously-skip-permissions"]
                    } else {
                        vec!["agy"]
                    };
                    assert_eq!(
                        argv, want,
                        "mode={mode:?} resume={resume:?} model={model:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn claude_argv_still_takes_continue_and_the_model() {
        // The positive control for the test above: the same inputs DO move Claude's argv, so the
        // agy assertions are not vacuous.
        let argv = build_agent_argv(
            Agent::Claude,
            Some(CcPermissionMode::BypassPermissions),
            Some("opus"),
            &ResumeArg::Continue,
        );
        assert_eq!(
            argv,
            [
                "claude",
                "--permission-mode",
                "bypassPermissions",
                "--model",
                "opus",
                "--continue"
            ]
        );
    }

    #[test]
    fn agy_spawn_env_reads_no_workflow_setting_and_carries_the_hook_socket() {
        use crate::config_store::{profiles::CONFIG_DIR_ENV, ConfigError, DriveMode};
        // ⚠️ Closures that PANIC: an agent without the `workflow` cap must not even read the
        // gate or the mode.
        let gate = Some(|| -> Result<bool, ConfigError> { panic!("gate read for agy") });
        let mode = Some(|| -> Result<Option<DriveMode>, ConfigError> { panic!("mode read") });
        let sock = Path::new("/app-data/hook.sock");
        let r = resolve_agent_spawn_env(Agent::Agy, gate, mode, None, HostInput::Local, Some(sock));
        let keys: Vec<&str> = r.env.iter().map(|(k, _)| k.as_str()).collect();
        assert!(r
            .env
            .iter()
            .any(|(k, v)| k == "CLAUDESK_AGY_SOCK" && v == "/app-data/hook.sock"));
        assert!(!keys.contains(&DRIVE_MODE_ENV), "{keys:?}");
        assert!(!keys.contains(&CONFIG_DIR_ENV), "{keys:?}");
        assert!(
            keys.contains(&"TERM") && keys.contains(&"LC_ALL"),
            "{keys:?}"
        );
        assert_eq!(r.drive_mode, None);

        // No socket resolved → no var (the dot is lost, the session is not).
        let none = resolve_agent_spawn_env(
            Agent::Agy,
            None::<fn() -> Result<bool, ConfigError>>,
            None::<fn() -> Result<Option<DriveMode>, ConfigError>>,
            None,
            HostInput::Local,
            None,
        );
        assert!(!none.env.iter().any(|(k, _)| k == "CLAUDESK_AGY_SOCK"));

        // Positive control: the SAME reads reach Claude (gate on + a mode → the var), and Claude
        // never gets the agy socket var even when a socket is offered.
        let claude = resolve_agent_spawn_env(
            Agent::Claude,
            Some(|| Ok(true)),
            Some(|| Ok(Some(DriveMode::Autopilot))),
            None,
            HostInput::Local,
            Some(sock),
        );
        assert!(claude
            .env
            .iter()
            .any(|(k, v)| k == DRIVE_MODE_ENV && v == "autopilot"));
        assert!(!claude.env.iter().any(|(k, _)| k == "CLAUDESK_AGY_SOCK"));
        assert_eq!(claude.drive_mode, Some(DriveMode::Autopilot));
    }

    #[test]
    fn spawn_agent_resolution_reads_the_row_and_degrades_an_unreadable_list() {
        use crate::config_store::ConfigError;
        assert_eq!(resolve_spawn_agent(None), Agent::Claude);
        assert_eq!(resolve_spawn_agent(Some(Ok(Agent::Agy))), Agent::Agy);
        assert_eq!(resolve_spawn_agent(Some(Ok(Agent::Claude))), Agent::Claude);
        // (decision, WP3 Phase 2 alignment question) an unreadable list names no agent we can see.
        let io = ConfigError::Io(std::io::Error::other("unreadable"));
        assert_eq!(resolve_spawn_agent(Some(Err(io))), Agent::Claude);
        // M19 WP4 (operator ruling): an unknown stored value is read as Claude Code BEFORE this
        // point (`Agent::from_stored`), so the whole spawn path sees a known agent.
    }

    #[test]
    fn an_agent_without_the_remote_cap_is_refused_on_a_remote_target_only() {
        let err = check_agent_target(Agent::Agy, true).unwrap_err();
        assert!(matches!(err, CcError::Agent(_)));
        // The message is the bare text (the CcNotFound precedent): the overlay shows it as is.
        assert!(err
            .to_string()
            .starts_with("The agent \"agy\" runs on this Mac only"));
        assert!(check_agent_target(Agent::Agy, false).is_ok());
        assert!(check_agent_target(Agent::Claude, true).is_ok());
        assert!(check_agent_target(Agent::Claude, false).is_ok());
    }

    #[test]
    fn a_bypass_only_agent_records_no_cc_start_so_no_bypass_dialog_logic_applies() {
        let agy = Agent::Agy.cli().permission;
        for mode in ALL_MODES.map(Some).into_iter().chain([None]) {
            for reattach in [false, true] {
                assert_eq!(
                    recorded_spawn_permission(mode, reattach, agy),
                    SpawnPermission::NoStart
                );
            }
        }
    }

    #[test]
    fn a_missing_agy_says_agy_never_claude() {
        let err = classify_spawn_error(
            "No such file or directory (os error 2)",
            Agent::Agy.cli().not_found,
        );
        let msg = err.to_string();
        assert!(matches!(err, CcError::CcNotFound(_)));
        assert!(msg.contains("`agy`") && !msg.contains("`claude`"), "{msg}");
        // And the shell's own message no longer blames Claude Code.
        let shell = classify_spawn_error("os error 2", SHELL_NOT_FOUND_MSG).to_string();
        assert!(!shell.contains("Claude"), "{shell}");
    }

    /// ⚠️ The CALLER guard (`[[extracted-machine-needs-a-live-caller-guard]]`): the tests above
    /// prove the pure pieces; this proves `SessionRegistry::spawn` uses them, in the order that
    /// makes a refused open spend nothing.
    #[test]
    fn registry_spawn_resolves_the_agent_first_and_routes_through_its_cli() {
        let code = registry_spawn_code();
        let at = |n: &str| code.find(n).unwrap_or_else(|| panic!("`{n}` not in spawn"));
        assert!(at("resolve_spawn_agent(") < at("check_agent_target("));
        assert!(at("check_agent_target(") < at("self.admit_remote("));
        assert!(at("check_agent_target(") < at("resolve_spawn_profile("));
        assert!(at("check_agent_target(") < at("consume_and_persist("));
        let dense = crate::test_support::dense(&code);
        assert!(dense.contains("check_agent_target(agent,remote.is_some())?;"));
        // The env comes from the agent resolver, never the agent-blind one directly.
        assert!(dense.contains("letresolved_env=resolve_agent_spawn_env(agent,"));
        assert!(
            !code.contains("resolve_profile_spawn_env("),
            "spawn must compose its env through the agent resolver only: {code}"
        );
        // The profile and model reads are gated on the caps.
        assert!(dense.contains(".filter(|_|caps.profiles)"));
        assert!(dense.contains(".filter(|_|caps.model_override)"));
    }

    // --- M19 WP3 Phase 3: the agy exact-key resume ------------------------------------------

    fn write_cache(dir: &Path, json: &str) -> PathBuf {
        let cache = dir.join("last_conversations.json");
        std::fs::write(&cache, json).unwrap();
        cache
    }

    #[test]
    fn exact_conversation_id_matches_only_the_exact_real_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let project = root.join("work").join("proj");
        std::fs::create_dir_all(&project).unwrap();
        let p = project.to_str().unwrap();
        let parent = root.join("work");
        let parent = parent.to_str().unwrap();

        // Exact key → its id.
        let c = write_cache(
            &root,
            &format!(r#"{{"{p}": "conv-exact", "{parent}": "conv-parent"}}"#),
        );
        assert_eq!(
            exact_conversation_id(&c, &project).as_deref(),
            Some("conv-exact")
        );
        // ⚠️ Only an ANCESTOR has a key (the WP1 P3 trap `-c` falls into) → nothing.
        let c = write_cache(&root, &format!(r#"{{"{parent}": "conv-parent"}}"#));
        assert_eq!(exact_conversation_id(&c, &project), None);
        // A key that is a string PREFIX of the path, and one the path is a prefix of → nothing.
        let c = write_cache(
            &root,
            &format!(r#"{{"{p}x": "a", "{}": "b"}}"#, &p[..p.len() - 1]),
        );
        assert_eq!(exact_conversation_id(&c, &project), None);
        // A trailing slash is a different key, not a match.
        let c = write_cache(&root, &format!(r#"{{"{p}/": "slash"}}"#));
        assert_eq!(exact_conversation_id(&c, &project), None);
    }

    #[test]
    fn exact_conversation_id_keys_by_the_real_path_through_a_symlink() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let real = root.join("real");
        std::fs::create_dir_all(&real).unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let c = write_cache(
            &root,
            &format!(
                r#"{{"{}": "via-real", "{}": "via-link"}}"#,
                real.display(),
                link.display()
            ),
        );
        // Opened through the symlink, the REAL path wins when both keys exist (a Claudesk spawn
        // writes the real path)...
        assert_eq!(
            exact_conversation_id(&c, &link).as_deref(),
            Some("via-real")
        );
        // ...and the symlink form, written by `cd <symlink> && agy` (`$PWD` names the dir), is
        // found when it is the only key.
        let c = write_cache(&root, &format!(r#"{{"{}": "via-link"}}"#, link.display()));
        assert_eq!(
            exact_conversation_id(&c, &link).as_deref(),
            Some("via-link")
        );
        // A symlink key does NOT satisfy a row whose path is the real one (a different string,
        // and not an ancestor either).
        assert_eq!(exact_conversation_id(&c, &real), None);
    }

    #[test]
    fn exact_conversation_id_degrades_to_none_on_every_bad_read() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let p = root.to_str().unwrap();
        assert_eq!(
            exact_conversation_id(&root.join("missing.json"), &root),
            None
        );
        for bad in [
            "not json".to_string(),
            "[]".to_string(),
            format!(r#"{{"{p}": 42}}"#),
            format!(r#"{{"{p}": ""}}"#),
            format!(r#"{{"{p}": null}}"#),
        ] {
            let c = write_cache(&root, &bad);
            assert_eq!(exact_conversation_id(&c, &root), None, "{bad}");
        }
    }

    #[test]
    fn agent_conversation_id_reads_only_a_conversation_id_agents_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = std::fs::canonicalize(tmp.path()).unwrap();
        let project = home.join("p");
        std::fs::create_dir_all(&project).unwrap();
        let ResumeFlag::ConversationId {
            cache_from_home, ..
        } = Agent::Agy.cli().resume
        else {
            panic!("agy resumes by conversation id");
        };
        let cache = home.join(cache_from_home);
        std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
        std::fs::write(&cache, format!(r#"{{"{}": "conv-1"}}"#, project.display())).unwrap();
        assert_eq!(
            agent_conversation_id(Agent::Agy, &home, &project).as_deref(),
            Some("conv-1")
        );
        // Claude resumes with `--continue`; it has no cache and reads none.
        assert_eq!(agent_conversation_id(Agent::Claude, &home, &project), None);
    }

    #[test]
    fn the_resume_step_asks_each_agent_only_its_own_lookup() {
        let agy = Agent::Agy.cli().resume;
        let claude = Agent::Claude.cli().resume;
        let no_transcript = || -> bool { panic!("agy must never ask the transcript guard") };
        let no_conversation = || -> Option<String> { panic!("claude must never read a cache") };
        // agy: an earned resume + an exact key → that conversation; no key → fresh.
        assert_eq!(
            resolve_agent_resume(agy, ResumeArm::Continue, no_transcript, || Some("c".into())),
            ResumeArg::Conversation("c".into())
        );
        assert_eq!(
            resolve_agent_resume(agy, ResumeArm::Continue, no_transcript, || None),
            ResumeArg::Fresh
        );
        // agy: no earned resume → fresh, and the cache is not even read.
        assert_eq!(
            resolve_agent_resume(
                agy,
                ResumeArm::Fresh,
                no_transcript,
                || -> Option<String> { panic!("no resume was earned; the cache must not be read") }
            ),
            ResumeArg::Fresh
        );
        // claude: unchanged — the transcript guard decides between `--continue` and fresh.
        assert_eq!(
            resolve_agent_resume(claude, ResumeArm::Continue, || true, no_conversation),
            ResumeArg::Continue
        );
        assert_eq!(
            resolve_agent_resume(claude, ResumeArm::Continue, || false, no_conversation),
            ResumeArg::Fresh
        );
        // claude: no earned resume → fresh, and the disk is not even asked.
        assert_eq!(
            resolve_agent_resume(
                claude,
                ResumeArm::Fresh,
                || -> bool { panic!("a fresh arm must not probe the filesystem") },
                no_conversation
            ),
            ResumeArg::Fresh
        );
    }

    #[test]
    fn agy_never_gets_continue_and_gets_the_conversation_only_from_an_exact_key() {
        let agy = Agent::Agy.cli().resume;
        for arm in [ResumeArm::Fresh, ResumeArm::Continue] {
            for key in [None, Some("conv-9".to_string())] {
                for mode in ALL_MODES.map(Some).into_iter().chain([None]) {
                    let resume =
                        resolve_agent_resume(agy, arm, || panic!("no transcript"), || key.clone());
                    let argv = build_agent_argv(Agent::Agy, mode, None, &resume);
                    assert!(
                        !argv.iter().any(|a| a == "-c" || a == "--continue"),
                        "{argv:?}"
                    );
                    let want = (arm == ResumeArm::Continue && key.is_some())
                        .then(|| "--conversation=conv-9".to_string());
                    assert_eq!(
                        argv.iter()
                            .find(|a| a.starts_with("--conversation"))
                            .cloned(),
                        want,
                        "arm={arm:?} key={key:?}"
                    );
                }
            }
        }
        // An empty id is no id.
        assert_eq!(
            build_agent_argv(
                Agent::Agy,
                None,
                None,
                &ResumeArg::Conversation(String::new())
            ),
            ["agy"]
        );
        // And Claude never gets a conversation flag, even if handed one.
        assert_eq!(
            build_agent_argv(
                Agent::Claude,
                None,
                None,
                &ResumeArg::Conversation("x".into())
            ),
            ["claude"]
        );
    }

    /// The CALLER guard: `SessionRegistry::spawn` routes the resume through
    /// `resolve_agent_resume` with the exact-key lookup, never a bare `--continue` decision.
    #[test]
    fn registry_spawn_resolves_the_resume_per_agent() {
        let dense = crate::test_support::dense(&registry_spawn_code());
        assert!(
            dense.contains("letresume=resolve_agent_resume(cli.resume,resume,"),
            "spawn must resolve its resume through the per-agent step: {dense}"
        );
        assert!(dense.contains("agent_conversation_id(agent,h,Path::new(project_path))"));
        assert!(dense.contains("build_agent_argv(agent,argv_mode,model.as_deref(),&resume)"));
    }

    // --- M19 WP3 P2.1: the Claude spawn characterization adapter ---------------------------

    /// One input combination for `claude_spawn_golden`.
    #[derive(Clone, Copy)]
    pub(super) struct ClaudeSpawnCase {
        pub mode: CcPermissionMode,
        pub model: Option<&'static str>,
        pub resume: ResumeArm,
        /// A listed (non-default) profile.
        pub profile: bool,
        pub gate: GateRead,
        pub drive: Option<crate::config_store::DriveMode>,
        pub host: HostAxis,
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) enum GateRead {
        On,
        Off,
        Unreadable,
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) enum HostAxis {
        Local,
        RemoteUnknown,
    }

    /// ⚠️ THE ADAPTER: the one place the characterization calls production functions. It may
    /// change across the agent refactor (a renamed builder, a new argument); the golden file and
    /// the `.txt` may not. Composes a Claude spawn exactly as `SessionRegistry::spawn` does from
    /// already-read inputs.
    pub(super) fn observe_claude_spawn(c: &ClaudeSpawnCase) -> String {
        let profile = c.profile.then(|| SpawnProfile {
            name: "work".to_string(),
            dir: PathBuf::from("/profiles/work"),
        });
        let gate_read = Some(match c.gate {
            GateRead::On => Ok(true),
            GateRead::Off => Ok(false),
            GateRead::Unreadable => Err(crate::config_store::ConfigError::Io(
                std::io::Error::other("unreadable"),
            )),
        });
        let unknown = crate::remote_substrate::HostSubstrate::Unknown;
        let host = match c.host {
            HostAxis::Local => HostInput::Local,
            HostAxis::RemoteUnknown => HostInput::Remote(&unknown),
        };
        // M19 WP3: through the agent-parameterized resolver, with a hook socket offered, so the
        // golden also proves Claude never picks up an agent-only env var.
        let drive = c.drive;
        let resolved = resolve_agent_spawn_env(
            Agent::Claude,
            gate_read.map(|r| move || r),
            Some(move || Ok(drive)),
            profile.as_ref(),
            host,
            Some(Path::new("/app-data/hook.sock")),
        );
        let argv_mode = spawn_permission_mode(c.mode, profile.as_ref().map(|p| p.dir.as_path()));
        let argv = claude_argv(argv_mode, c.model, c.resume);
        let env: Vec<String> = resolved
            .env
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        format!(
            "mode={:?} model={:?} resume={:?} profile={} gate={:?} drive={:?} host={:?} \
             | argv={} | env={} | remove={} | effective={:?}",
            c.mode,
            c.model,
            c.resume,
            c.profile,
            c.gate,
            c.drive,
            c.host,
            argv.join(" "),
            env.join(","),
            CC_SPAWN_ENV_REMOVE.join(","),
            resolved.drive_mode,
        )
    }

    // --- slash_command_bytes: the load-bearing CR-not-LF rule ---

    #[test]
    fn slash_command_appends_cr_not_lf() {
        let bytes = slash_command_bytes("/exit");
        assert_eq!(bytes, b"/exit\r");
        // The terminator is CR (0x0d), never LF (0x0a).
        assert_eq!(*bytes.last().unwrap(), 0x0d);
        assert!(!bytes.contains(&0x0a));
    }

    #[test]
    fn slash_command_does_not_double_terminate() {
        // A caller that already appended a newline must not produce `/exit\n\r`.
        assert_eq!(slash_command_bytes("/exit\n"), b"/exit\r");
        assert_eq!(slash_command_bytes("/exit\r"), b"/exit\r");
        assert_eq!(slash_command_bytes("/exit\r\n"), b"/exit\r");
    }

    #[test]
    fn slash_command_preserves_arguments() {
        // ⚠️ `/session-restore`, NOT `/session-resume` (fixed M12 WP2). The skill was
        // renamed at WP5/M9 *specifically* to avoid colliding with the built-in `/resume`
        // that M12's other decision arm fires. The old name read as authoritative about a
        // command that does not exist — exactly the kind of stale reference a future
        // reader would copy. `ls ~/.claude/skills/` → session-capture, session-handoff,
        // session-reflect, session-restore, session-start.
        assert_eq!(
            slash_command_bytes("/session-restore"),
            b"/session-restore\r"
        );
        assert_eq!(slash_command_bytes("/model opus"), b"/model opus\r");
    }

    // --- color_tty_env: the shared spawn env (color TTY + UTF-8 locale) ---

    #[test]
    fn color_tty_env_carries_color_tty_and_utf8_locale() {
        // Both spawn paths (CC + WP9 shell) share this; a maintainer must not silently
        // drop the locale (M10.5 WP4 root cause C — a launchd `.app` has no `LANG`, so
        // without this the spawned process gets `LC_CTYPE=C` and mangles UTF-8 → `�`).
        let env = color_tty_env();
        let get = |k: &str| {
            env.iter()
                .find(|(name, _)| *name == k)
                .map(|(_, v)| *v)
                .unwrap_or_else(|| panic!("color_tty_env missing {k}"))
        };
        // Color-TTY concern (WP2).
        assert_eq!(get("TERM"), "xterm-256color");
        assert_eq!(get("COLORTERM"), "truecolor");
        // UTF-8 locale concern (WP4): both LANG and LC_ALL, both UTF-8.
        assert!(
            get("LANG").to_uppercase().contains("UTF-8"),
            "LANG must be a UTF-8 locale, got {:?}",
            get("LANG")
        );
        assert!(
            get("LC_ALL").to_uppercase().contains("UTF-8"),
            "LC_ALL must be a UTF-8 locale (forces the locale over inherited LC_*), got {:?}",
            get("LC_ALL")
        );
    }

    /// `color_tty_env()` is SHARED BY BOTH SPAWN PATHS — the CC session (`spawn`, :612) and
    /// the WP9 raw login shell (`spawn_shell`, :634). Anything added here reaches **both**.
    ///
    /// ⚠️ **This test exists because M12 WP4a predicted the exact wrong fix a WP4b builder
    /// will reach for, and measured that nothing catches it.** WP4b must set
    /// `CLAUDESK_DRIVE_MODE` on the CC spawn. The obvious move — append it to
    /// `color_tty_env()` — compiles, reads naturally, and **leaks the var into the raw
    /// login shell**, which is not a CC session and must never receive it. Measured
    /// 2026-08-06: injecting `CLAUDESK_DRIVE_MODE` into this array passed **all 809 tests**.
    ///
    /// The correct shape is to **compose a `Vec` at the CC call site**, leaving this
    /// function and the shell spawn untouched.
    ///
    /// The guard is an **exact-set** assertion rather than a "does not contain
    /// CLAUDESK_DRIVE_MODE" check on purpose: a denylist only catches the one name someone
    /// thought of, and the property is *"this env is exactly the color+locale concern"* —
    /// not *"this env lacks one particular var."* Adding a genuinely shared var here is
    /// legitimate; it just has to be a deliberate edit to this list, with the shell spawn
    /// considered.
    #[test]
    fn color_tty_env_carries_nothing_beyond_color_and_locale() {
        let mut names: Vec<&str> = color_tty_env().iter().map(|(k, _)| *k).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            vec!["COLORTERM", "LANG", "LC_ALL", "TERM"],
            "color_tty_env() reaches BOTH the CC spawn and the raw login shell. If you are \
             adding a CC-only var (e.g. M12's CLAUDESK_DRIVE_MODE), compose a Vec at the CC \
             call site instead — appending here leaks it into the shell. If the var really \
             is shared by both, add it to this expected list deliberately."
        );
    }

    // --- cc_spawn_env: the M12 WP4b drive-mode var (pure, gate × mode) ---

    /// Helper: look up a var in a composed env, or `None` if absent.
    fn env_var<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
        env.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    #[test]
    fn cc_spawn_env_sets_the_drive_mode_var_only_when_gate_on_and_mode_set() {
        use crate::config_store::DriveMode;

        // The full 2×2 of the two independent inputs. Both "off" arms and the no-mode arm are
        // the load-bearing half: they are what keeps a plain-CLI user's `claude` byte-identical.
        let cases = [
            (Some(DriveMode::Autopilot), true, Some("autopilot")),
            (Some(DriveMode::Autopilot), false, None),
            (None, true, None),
            (None, false, None),
        ];

        for (mode, gate, expected) in cases {
            let env = cc_spawn_env(mode, gate);
            assert_eq!(
                env_var(&env, DRIVE_MODE_ENV),
                expected,
                "cc_spawn_env(mode={mode:?}, gate={gate}) should yield {expected:?} for \
                 {DRIVE_MODE_ENV}. An off gate or an unset mode must produce NO var at all — \
                 inertness is by absence (WP4a Verdict (c)), which is the same mechanism that \
                 keeps a plain-terminal `claude` unaffected."
            );
        }
    }

    #[test]
    fn cc_spawn_env_emits_the_transitions_md_wire_value_for_all_four_modes() {
        use crate::config_store::DriveMode;

        // ⚠️ Expected values are the literal strings from `transitions.md:165`, NOT computed
        // from the enum — the same discipline as Phase 1's serializer pin. Two of these four
        // are not the kebab-case form of their variant name, so a value derived Rust-side can
        // be self-consistently wrong while this test still passes.
        for (mode, wire) in [
            (DriveMode::StepByStep, "stepping"),
            (DriveMode::Orchestrated, "orchestrated"),
            (DriveMode::Autopilot, "autopilot"),
            (DriveMode::FullAutopilot, "fsd"),
        ] {
            let env = cc_spawn_env(Some(mode), true);
            assert_eq!(
                env_var(&env, DRIVE_MODE_ENV),
                Some(wire),
                "{mode:?} must reach the hook as {wire:?} — the value the hook's known-mode \
                 allowlist accepts. A mismatch makes the feature silently do nothing for this \
                 mode (measured: 0 bytes)."
            );
            // No quoting artifacts: the var must carry a bare token, not a JSON string.
            let value = env_var(&env, DRIVE_MODE_ENV).unwrap();
            assert!(
                !value.contains('"'),
                "the var value {value:?} contains a quote — serde's JSON quoting leaked into \
                 the environment; the hook compares against bare tokens."
            );
        }
    }

    #[test]
    fn cc_spawn_env_always_carries_the_shared_color_and_locale_vars() {
        use crate::config_store::DriveMode;

        // The drive-mode var is ADDITIVE. A regression that replaced the env rather than
        // extending it would break color output and UTF-8 (the M10.5 WP4 mojibake bug) while
        // every drive-mode assertion above still passed.
        for (mode, gate) in [
            (Some(DriveMode::Autopilot), true),
            (Some(DriveMode::Autopilot), false),
            (None, true),
            (None, false),
        ] {
            let env = cc_spawn_env(mode, gate);
            for shared in ["TERM", "COLORTERM", "LANG", "LC_ALL"] {
                assert!(
                    env_var(&env, shared).is_some(),
                    "cc_spawn_env(mode={mode:?}, gate={gate}) dropped the shared var \
                     {shared:?}; the drive-mode var must EXTEND the color/locale env, not \
                     replace it."
                );
            }
        }
    }

    #[test]
    fn cc_spawn_env_with_gate_off_is_exactly_the_shared_env() {
        use crate::config_store::DriveMode;

        // The strongest statement of the OFF invariant: not merely "no drive-mode var", but
        // "byte-identical to what a build without this feature would compose." Asserted as a
        // whole-value comparison so a future third var cannot slip in behind an off gate.
        let baseline: Vec<(String, String)> = color_tty_env()
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();

        assert_eq!(
            cc_spawn_env(Some(DriveMode::Autopilot), false),
            baseline,
            "with the gate OFF the CC env must equal color_tty_env() exactly"
        );
        assert_eq!(
            cc_spawn_env(None, true),
            baseline,
            "with no mode set the CC env must equal color_tty_env() exactly"
        );
    }

    #[test]
    fn resolve_gate_enabled_fails_closed_on_every_degraded_read() {
        use crate::config_store::ConfigError;

        // The only arm that enables the feature is an explicit, successful `true`.
        assert!(resolve_gate_enabled(Some(Ok(true))), "explicit true → ON");

        // Everything else is OFF. ⚠️ Asserted arm-by-arm rather than as one loop so a future
        // reader sees each degraded input named: no app-data dir, an explicit false, an I/O
        // error, and a parse error (malformed settings.json).
        assert!(!resolve_gate_enabled(None), "no app-data dir → OFF");
        assert!(
            !resolve_gate_enabled(Some(Ok(false))),
            "explicit false → OFF"
        );
        assert!(
            !resolve_gate_enabled(Some(Err(ConfigError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "unreadable settings",
            ))))),
            "unreadable settings → OFF, never ON"
        );
        assert!(
            !resolve_gate_enabled(Some(Err(ConfigError::Parse(
                serde_json::from_str::<bool>("{oh no").unwrap_err()
            )))),
            "malformed settings → OFF, never ON"
        );
    }

    /// Drives the WIRING with real degraded inputs — the property three source-text guards
    /// each failed to express.
    ///
    /// ⚠️ **This test replaced a `?raw`-style scan that was measured vacuous three times**, and
    /// the history is the reason it looks like this. `contains("cc_spawn_env(")` was satisfied by
    /// that function's own `fn` declaration; a whitespace-exact match on the call site stopped
    /// biting the moment the signature was refactored; and the literal-argument form was
    /// satisfied by **this test's own assertion line** (the needle appears in the guard's source,
    /// which survives comment-stripping). All three passed while a mutant routed the CC spawn
    /// around the gate and `CLAUDESK_DRIVE_MODE` never reached CC.
    ///
    /// The fix is `[[extract-for-import-when-a-raw-guard-cant-express-the-property]]`: the
    /// resolution now lives in one importable function, and this asserts its **return value**
    /// for every degraded input the spawn site can actually produce. A source-text predicate can
    /// only encode shapes you thought of; a value assertion cannot be satisfied by prose.
    #[test]
    fn the_resolved_cc_env_honors_the_gate_end_to_end() {
        use crate::config_store::{ConfigError, DriveMode};

        // Two constructors, not one: the gate read is `Result<bool, _>` and the mode read is
        // `Result<Option<DriveMode>, _>`, so a single generic helper does not typecheck.
        let unreadable = || {
            ConfigError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "unreadable",
            ))
        };
        let gate_err = || Some(Err(unreadable()));
        let mode_err = || Some(Err(unreadable()));
        let has_var = |env: &[(String, String)]| env.iter().any(|(k, _)| k == DRIVE_MODE_ENV);

        // The one arm that emits: gate explicitly on, mode present.
        let on = resolve_cc_spawn_env(Some(Ok(true)), Some(Ok(Some(DriveMode::Autopilot))));
        assert_eq!(
            env_var(&on.env, DRIVE_MODE_ENV),
            Some("autopilot"),
            "gate ON + mode set must emit the var — this is the only arm that does"
        );
        // M13.5 WP4 P1.1 — the RETAINED mode must agree with the var on the same arm. Asserted
        // here rather than in a test of its own so the two can never be proven separately and
        // drift: one resolver, one matrix, both outputs checked per arm.
        assert_eq!(
            on.drive_mode,
            Some(DriveMode::Autopilot),
            "the emitting arm must also RETAIN the mode — a readout sourced from this field \
             would otherwise report 'no mode' for a session that received one"
        );

        // Every other reachable combination must be inert. Each is a real state of the two
        // reads at the spawn site: no app-data dir (None), a successful read, or an error.
        for (label, gate, mode) in [
            (
                "gate off, mode set",
                Some(Ok(false)),
                Some(Ok(Some(DriveMode::Autopilot))),
            ),
            (
                "gate unreadable, mode set",
                gate_err(),
                Some(Ok(Some(DriveMode::Autopilot))),
            ),
            (
                "no app-data dir for gate",
                None,
                Some(Ok(Some(DriveMode::Autopilot))),
            ),
            ("gate on, no mode", Some(Ok(true)), Some(Ok(None))),
            ("gate on, mode unreadable", Some(Ok(true)), mode_err()),
            ("gate on, no app-data dir for mode", Some(Ok(true)), None),
            ("both degraded", gate_err(), mode_err()),
        ] {
            let resolved = resolve_cc_spawn_env(gate, mode);
            assert!(
                !has_var(&resolved.env),
                "[{label}] must NOT carry {DRIVE_MODE_ENV}. Inertness is by absence (WP4a \
                 Verdict (c)); a degraded read must fail toward silence, never toward injecting \
                 workflow context into a session that did not opt in."
            );
            // M13.5 WP4 P1.1 — THE RETAINED MODE TRACKS THE VAR ON EVERY INERT ARM TOO.
            //
            // ⚠️ This half is what makes the field *post-gate* rather than a copy of the stored
            // value, and the "gate off, mode set" arm is the one that would catch the mistake:
            // the project HAS a mode, but the session never received it, so reporting
            // `Some(Autopilot)` here would tell a workspace readout that a session is running
            // under a mode it was never given — a confident, wrong answer rather than a missing
            // one.
            assert_eq!(
                resolved.drive_mode, None,
                "[{label}] set no {DRIVE_MODE_ENV} yet retained a mode. The retained value is \
                 EFFECTIVE (post-gate), so it must be None on exactly the arms that emit no var."
            );
            // And the spawn still gets a usable env — degradation must not blank color/locale.
            for shared in ["TERM", "COLORTERM", "LANG", "LC_ALL"] {
                assert!(
                    env_var(&resolved.env, shared).is_some(),
                    "[{label}] dropped the shared var {shared:?}; a config problem must cost \
                     the signal, not the workspace"
                );
            }
        }
    }

    /// **THE CROSS-LANGUAGE CALLER PROOF** (M12 WP4b P4.3) — constraint 9, discharged.
    ///
    /// Every other test in this feature proves ONE SIDE: Rust-side tests prove `cc_spawn_env`
    /// composes `CLAUDESK_DRIVE_MODE=<wire>`; `hook_pl_output.rs` proves the Perl script emits
    /// for hard-coded literals; and the vocabulary test compares the two lists by reading the
    /// allowlist as TEXT, without running anything.
    ///
    /// None of those runs the value Rust actually composes THROUGH the script Rust actually
    /// ships. They can all pass while the two halves never meet — the "proven module behind a
    /// caller that does not honor it" failure this milestone hit seven times. This is the
    /// single assertion that crosses the boundary: take the env **the real spawn path would
    /// hand the PTY**, feed it to the **real hook script** as a subprocess, and require the
    /// model-facing sentence to come back naming that mode.
    ///
    /// Both directions are asserted, because only the pair is meaningful: gate ON must produce
    /// the sentence, and gate OFF must produce **byte-empty stdout** through the same path. An
    /// ON-only test would pass against a hook that emits unconditionally.
    #[test]
    fn the_spawn_env_feeds_a_value_the_real_hook_accepts() {
        use crate::config_store::DriveMode;
        use std::io::Write as _;
        use std::process::{Command, Stdio};

        let hook =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/claudesk-hook.pl");
        if Command::new("perl").arg("--version").output().is_err() {
            return; // perl is macOS-bundled; skip cleanly if somehow absent
        }

        // Drive the REAL script with an env composed by the REAL spawn-env function.
        let run = |env: &[(String, String)]| -> String {
            let mut cmd = Command::new("perl");
            cmd.arg(&hook)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                // Remove BOTH vars first: this test runs inside a Claudesk workspace, so the
                // ambient environment already carries CLAUDESK_DRIVE_MODE. Inheriting it would
                // make the gate-OFF arm pass for the wrong reason.
                .env_remove("CLAUDESK_DRIVE_MODE")
                .env_remove("CLAUDESK_HOOK_SOCK");
            for (k, v) in env {
                cmd.env(k, v);
            }
            let mut child = cmd.spawn().expect("spawn perl hook");
            child
                .stdin
                .take()
                .unwrap()
                .write_all(
                    br#"{"hook_event_name":"UserPromptSubmit","session_id":"s","cwd":"/p","prompt":"hi"}"#,
                )
                .unwrap();
            let out = child.wait_with_output().expect("hook exits");
            assert!(out.status.success(), "the hook must always exit 0");
            String::from_utf8(out.stdout).expect("stdout is utf-8")
        };

        for mode in [
            DriveMode::StepByStep,
            DriveMode::Orchestrated,
            DriveMode::Autopilot,
            DriveMode::FullAutopilot,
        ] {
            let wire = serde_json::to_string(&mode)
                .unwrap()
                .trim_matches('"')
                .to_string();

            // GATE ON: the composed env must make the real hook emit, naming this mode.
            let stdout = run(&cc_spawn_env(Some(mode), true));
            let v: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| {
                panic!(
                    "the env the spawn path composes for {mode:?} did NOT make the real hook \
                     emit valid JSON ({e}). stdout was {stdout:?}. The Rust and Perl halves have \
                     stopped agreeing — each side's own tests would still pass."
                )
            });
            let ctx = v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .expect("additionalContext is a string");
            assert!(
                ctx.contains(&wire),
                "the hook emitted {ctx:?}, which does not name the wire value {wire:?} that \
                 cc_spawn_env composed for {mode:?}"
            );

            // GATE OFF, same path: byte-empty. Inertness must survive the round trip too.
            assert!(
                run(&cc_spawn_env(Some(mode), false)).is_empty(),
                "with the gate OFF the composed env must make the real hook emit NOTHING for \
                 {mode:?}"
            );
        }
    }

    #[test]
    fn the_cc_spawn_wires_the_gate_through_the_fail_closed_resolver() {
        use crate::config_store::DriveMode;

        // ⚠️ THE CALLER TEST (P2.7). Every other WP4b assertion proves a PRIMITIVE
        // (`cc_spawn_env`, `resolve_gate_enabled`, `resolve_cc_spawn_env`). None of them can
        // see whether `Registry::spawn` actually HANDS that env to the PTY — and this exact
        // call site has now produced the "proven module behind a caller that does not honor
        // it" failure THREE times, each behind a source-text guard that passed while a mutant
        // routed the spawn around the gate. Constraint 9 of this WP exists for it.
        //
        // ⚠️ This test was NAMED in `PtyCcSession::spawn`'s doc comment before it existed —
        // a rustdoc intra-doc link to a missing item does not fail `cargo test`, so the
        // reference passed every gate while pinning nothing. Found at the 2026-08-07
        // verify-self integration-boundary check. If this test is ever deleted, delete that
        // doc reference in the same commit rather than leaving it to lie again.
        //
        // Expressed as a VALUE assertion on what reaches the PTY, not a source-text scan, per
        // `[[extract-for-import-when-a-raw-guard-cant-express-the-property]]`: `borrow_env` is
        // the last hop before `CommandBuilder`, so its input IS the CC spawn's env.
        let resolved = resolve_cc_spawn_env(Some(Ok(true)), Some(Ok(Some(DriveMode::Autopilot))));
        let delivered = borrow_env(&resolved.env);

        // (a) The signal survives the caller's translation.
        assert!(
            delivered
                .iter()
                .any(|(k, v)| *k == DRIVE_MODE_ENV && *v == "autopilot"),
            "the CC spawn must deliver {DRIVE_MODE_ENV}=autopilot to the PTY; got {delivered:?}"
        );

        // (b) ⚠️ The mutant this exists to catch: reverting the spawn's argument to the
        // shell-shared `color_tty_env()`. That array can NEVER carry the var (its own guard
        // pins it to exactly 4 color/locale names), so a caller that reverts delivers an env
        // that fails (a) — which is precisely what the three retired source-text guards let
        // through.
        let shell_shared_owned: Vec<(String, String)> = color_tty_env()
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        let shell_shared = borrow_env(&shell_shared_owned);
        assert_ne!(
            delivered, shell_shared,
            "the CC spawn is delivering the raw color_tty_env() array — the drive-mode signal \
             never reaches CC. Compose via cc_spawn_env at the CC call site."
        );

        // (c) The OFF direction, same path: gate off must deliver the shell-shared env
        // EXACTLY, so a caller cannot leak the var past a closed gate.
        let off = resolve_cc_spawn_env(Some(Ok(false)), Some(Ok(Some(DriveMode::Autopilot))));
        assert_eq!(
            borrow_env(&off.env),
            shell_shared,
            "with the gate OFF the CC spawn must deliver exactly the color/locale env"
        );
    }

    #[test]
    fn the_raw_login_shell_never_receives_the_drive_mode_var() {
        use crate::config_store::DriveMode;

        // ⚠️ CODIFIES P2.verify-human.3, which was verified LIVE on 2026-08-07 (the operator ran
        // `echo "DRIVE_MODE=[$CLAUDESK_DRIVE_MODE]"` in the dev app's right-panel shell → `[]`,
        // in the SAME app instance whose CC process carried the var). That check is
        // **operator-only by instrument limitation**: macOS `ps -E` reports ZERO env tokens for
        // an interactive login shell, so an agent grepping the shell's environment gets an empty
        // result for BOTH "absent" and "unreadable" — which produced a false ABSENT during the
        // verify-human run, caught only by a token-count control. This test is the automated
        // stand-in that CI can actually run.
        //
        // ⚠️ Why the existing guard was NOT enough. `color_tty_env_carries_nothing_beyond_color_
        // and_locale` pins what is IN the shared array; it says nothing about WHICH env
        // `spawn_shell` passes. Routing the CC env to the shell — the precise leak constraint 5
        // forbids — passed the whole suite before this test existed. Asserting on
        // `shell_spawn_env()` makes it a statement about the SHELL CALL SITE's source.
        let shell = shell_spawn_env();
        assert!(
            !shell.iter().any(|(k, _)| *k == DRIVE_MODE_ENV),
            "the raw login shell must never receive {DRIVE_MODE_ENV}; got {shell:?}"
        );

        // ⚠️ …but the assertion above is about a FUNCTION'S OUTPUT, not about what the shell
        // spawn actually passes. `shell_spawn_env()` returns `color_tty_env()` verbatim, which
        // `color_tty_env_carries_nothing_beyond_color_and_locale` already pins — so on its own
        // this adds no information, and would stay green if `spawn_shell` were edited to hand
        // `cc_spawn_env(...)` to `spawn_argv` instead. The primitive is proven; the CALLER is
        // the seam. (`SURFACE-2026-08-07-QUALITY-WP4B-SHELL-SEAM-ASSERTS-THE-PRIMITIVE-NOT-THE-CALLER`.)
        //
        // Source-level because the call site's argument is not observable from a unit test:
        // `spawn_argv` reaches `CommandBuilder` and a real PTY. Whitespace is flattened so a
        // Prettier-equivalent rustfmt reflow cannot silently stop it matching.
        let src = include_str!("mod.rs");
        let production = crate::test_support::production_text(src);
        let flat = production.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains("&shell_spawn_env(), SHELL_EXIT,"),
            "spawn_shell must pass shell_spawn_env() to spawn_argv — if this call site now \
             composes or forwards a different env, the value assertion above is proving a \
             property of an unused function"
        );
        assert!(
            !flat.contains("&cc_spawn_env(") || flat.matches("&cc_spawn_env(").count() == 1,
            "cc_spawn_env is reaching more than one spawn call site — the shell spawn must \
             never be one of them"
        );

        // And the positive control, so this cannot pass by the var having vanished everywhere:
        // the CC spawn under the same conditions DOES carry it. Without this, deleting the
        // feature outright would leave the assertion above green.
        let cc = cc_spawn_env(Some(DriveMode::Autopilot), true);
        assert!(
            cc.iter().any(|(k, _)| k == DRIVE_MODE_ENV),
            "positive control failed: the CC spawn should carry {DRIVE_MODE_ENV} with gate ON \
             + mode set. If this fires, the test above proves nothing."
        );

        // The split itself, stated as one assertion: same moment, two spawns, different envs.
        assert_ne!(
            cc.len(),
            shell.len(),
            "CC and the login shell must not receive identical envs when a drive mode is set"
        );
    }

    // --- F-b: profile resolution at spawn (pure) ---

    fn listed_profile(name: &str, dir: &Path) -> crate::config_store::profiles::Profile {
        crate::config_store::profiles::Profile {
            name: name.to_string(),
            config_dir: dir.to_path_buf(),
            provenance: crate::config_store::profiles::Provenance::Adopted,
        }
    }

    type ProfileReads =
        Result<Vec<crate::config_store::profiles::Profile>, crate::config_store::ConfigError>;

    #[test]
    fn profile_spawn_default_when_nothing_names_a_profile() {
        let never = || -> ProfileReads { panic!("the list must not be read for a default row") };
        assert_eq!(
            resolve_spawn_profile(None::<(_, fn() -> ProfileReads)>).unwrap(),
            None
        );
        assert_eq!(
            resolve_spawn_profile(Some((Ok(None), never))).unwrap(),
            None
        );
        let io = crate::config_store::ConfigError::Io(std::io::Error::other("unreadable"));
        assert_eq!(resolve_spawn_profile(Some((Err(io), never))).unwrap(), None);
    }

    #[test]
    fn profile_spawn_listed_profile_yields_its_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let list = vec![listed_profile("neo", dir.path())];
        let got = resolve_spawn_profile(Some((Ok(Some("neo".to_string())), move || Ok(list))));
        assert_eq!(
            got.unwrap(),
            Some(SpawnProfile {
                name: "neo".to_string(),
                dir: dir.path().to_path_buf()
            })
        );
    }

    #[test]
    fn profile_spawn_refuses_unlisted_gone_or_unreadable_never_default() {
        let dir = tempfile::TempDir::new().unwrap();
        let gone = dir.path().join("deleted");
        for (name, reads) in [
            ("unlisted", Ok(vec![listed_profile("neo", dir.path())])),
            ("neo", Ok(vec![listed_profile("neo", &gone)])),
            (
                "neo",
                Err(crate::config_store::ConfigError::Io(std::io::Error::other(
                    "bad",
                ))),
            ),
        ] {
            let err = resolve_spawn_profile(Some((Ok(Some(name.to_string())), move || reads)))
                .expect_err("a named-but-unusable profile must refuse, not fall back");
            match err {
                CcError::Profile(msg) => assert!(msg.contains(name), "{msg}"),
                other => panic!("wrong error variant: {other:?}"),
            }
        }
    }

    #[test]
    fn profile_spawn_env_carries_config_dir_only_for_a_profile() {
        let key = crate::config_store::profiles::CONFIG_DIR_ENV;
        let default = resolve_profile_spawn_env(
            Some(Ok(false)),
            Some(Ok(None)),
            None,
            HostInput::Local,
            Agent::Claude,
        );
        assert!(
            !default.env.iter().any(|(k, _)| k == key),
            "{:?}",
            default.env
        );
        let neo = SpawnProfile {
            name: "neo".to_string(),
            dir: PathBuf::from("/u/.config/claude-neo"),
        };
        let profile = resolve_profile_spawn_env(
            Some(Ok(false)),
            Some(Ok(None)),
            Some(&neo),
            HostInput::Local,
            Agent::Claude,
        );
        assert!(
            profile
                .env
                .iter()
                .any(|(k, v)| k == key && v == "/u/.config/claude-neo"),
            "{:?}",
            profile.env
        );
    }

    #[test]
    fn profile_spawn_env_withholds_the_drive_mode_from_a_profile_even_with_the_gate_on() {
        // Ruling 4: the workflow layer is ALWAYS off for a non-default profile.
        let neo = SpawnProfile {
            name: "neo".to_string(),
            dir: PathBuf::from("/u/.config/claude-neo"),
        };
        let on = || Some(Ok(true));
        let mode = || Some(Ok(Some(crate::config_store::DriveMode::Autopilot)));
        let profile =
            resolve_profile_spawn_env(on(), mode(), Some(&neo), HostInput::Local, Agent::Claude);
        assert!(
            !profile.env.iter().any(|(k, _)| k == DRIVE_MODE_ENV),
            "{:?}",
            profile.env
        );
        assert_eq!(
            profile.drive_mode, None,
            "a profile session reports no effective mode"
        );
        // Positive control: the default profile under the same inputs DOES carry it.
        let default =
            resolve_profile_spawn_env(on(), mode(), None, HostInput::Local, Agent::Claude);
        assert!(default.env.iter().any(|(k, _)| k == DRIVE_MODE_ENV));
        assert_eq!(
            default.drive_mode,
            Some(crate::config_store::DriveMode::Autopilot)
        );
    }

    /// M19 WP4 — the workflow funnel's FOURTH input at the spawn: an agent without the
    /// `workflow` cap gets no `CLAUDESK_DRIVE_MODE` even when the gate and mode reads are handed
    /// in (`resolve_agent_spawn_env` also skips those reads for it; this pins the funnel itself,
    /// so neither control can silently stand in for the other).
    #[test]
    fn the_spawn_env_funnel_withholds_the_drive_mode_from_an_agent_without_the_workflow_cap() {
        let on = || Some(Ok(true));
        let mode = || Some(Ok(Some(crate::config_store::DriveMode::Autopilot)));
        let env = resolve_profile_spawn_env(on(), mode(), None, HostInput::Local, Agent::Agy);
        assert!(
            !env.env.iter().any(|(k, _)| k == DRIVE_MODE_ENV),
            "{:?}",
            env.env
        );
        assert_eq!(env.drive_mode, None);
        // Positive control: Claude under the same inputs carries it.
        let claude = resolve_profile_spawn_env(on(), mode(), None, HostInput::Local, Agent::Claude);
        assert!(claude.env.iter().any(|(k, _)| k == DRIVE_MODE_ENV));
    }

    /// M18 WP4 — a REMOTE spawn whose host has no workflow substrate (absent, or never probed)
    /// gets no `CLAUDESK_DRIVE_MODE` even with the gate ON; a host that has it does.
    #[test]
    fn a_remote_spawn_withholds_the_drive_mode_unless_its_host_has_the_substrate() {
        use crate::remote_substrate::HostSubstrate;
        let on = || Some(Ok(true));
        let mode = || Some(Ok(Some(crate::config_store::DriveMode::Autopilot)));
        for host in [HostSubstrate::Absent, HostSubstrate::Unknown] {
            let env = resolve_profile_spawn_env(
                on(),
                mode(),
                None,
                HostInput::Remote(&host),
                Agent::Claude,
            );
            assert!(
                !env.env.iter().any(|(k, _)| k == DRIVE_MODE_ENV),
                "{host:?}: {:?}",
                env.env
            );
            assert_eq!(env.drive_mode, None, "{host:?}");
        }
        // Positive control: a Developer host under the same inputs carries it.
        let dev = HostSubstrate::Developer {
            root: None,
            head: None,
        };
        let env =
            resolve_profile_spawn_env(on(), mode(), None, HostInput::Remote(&dev), Agent::Claude);
        assert!(env.env.iter().any(|(k, _)| k == DRIVE_MODE_ENV));
        assert_eq!(
            env.drive_mode,
            Some(crate::config_store::DriveMode::Autopilot)
        );
    }

    #[test]
    fn profile_spawn_passes_no_permission_mode_for_a_profile() {
        // Ruling 2026-09-23: a profile's own `permissions.defaultMode` governs.
        let dir = Path::new("/u/.config/claude-neo");
        assert_eq!(
            spawn_permission_mode(CcPermissionMode::BypassPermissions, Some(dir)),
            None
        );
        let argv = claude_argv(
            spawn_permission_mode(CcPermissionMode::BypassPermissions, Some(dir)),
            None,
            ResumeArm::Fresh,
        );
        assert_eq!(argv, vec!["claude".to_string()]);
        assert!(!argv.iter().any(|a| a == CC_ARG_PERMISSION_MODE));
    }

    #[test]
    fn profile_default_spawn_keeps_the_app_global_permission_mode() {
        for mode in [
            CcPermissionMode::Default,
            CcPermissionMode::BypassPermissions,
        ] {
            assert_eq!(spawn_permission_mode(mode, None), Some(mode));
            let argv = claude_argv(spawn_permission_mode(mode, None), None, ResumeArm::Fresh);
            assert_eq!(
                &argv[1..3],
                &[
                    CC_ARG_PERMISSION_MODE.to_string(),
                    mode.as_flag_value().to_string()
                ]
            );
        }
    }

    #[test]
    fn profile_spawn_strips_an_inherited_config_dir_from_the_cc_call_site_only() {
        // Source-level: `CommandBuilder` is not observable from a unit test. The CC spawn must
        // pass CONFIG_DIR_ENV as the removal list; the shell spawn must pass an empty one.
        let src = include_str!("mod.rs");
        let production = crate::test_support::production_text(src);
        // Trailing commas are normalized away: rustfmt adds or drops one when it reflows a call
        // between one line and many, and a guard that depends on which it chose breaks silently
        // on the next `cargo fmt` (it did, once, in this very test).
        let flat = production
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace(", )", ")");
        // M19 WP3: the exit command, timing and not-found message come from the agent's
        // `AgentCli` (an `ExitSpec`); the shell's from `SHELL_EXIT`.
        assert!(
            flat.contains("ExitSpec::for_agent(cli), // F-b A.8"),
            "the CC spawn_argv call no longer carries its env_remove argument"
        );
        assert!(flat.contains("CC_SPAWN_ENV_REMOVE)"));
        assert!(flat.contains("&shell_spawn_env(), SHELL_EXIT, SHELL_SPAWN_ENV_REMOVE)"));
        // The removal loop itself is asserted as a VALUE in
        // `profile_compose_strips_an_inherited_config_dir_and_lets_a_profile_win`.
        assert!(flat
            .contains("compose_command(CommandBuilder::new(program), args, cwd, env, env_remove)"));
    }

    fn env_of(cmd: &CommandBuilder, key: &str) -> Option<String> {
        cmd.get_env(key).map(|v| v.to_string_lossy().into_owned())
    }

    #[test]
    fn profile_compose_strips_an_inherited_config_dir_and_lets_a_profile_win() {
        let key = crate::config_store::profiles::CONFIG_DIR_ENV;
        let inherited = || {
            let mut c = CommandBuilder::new("claude");
            c.env(key, "/inherited/from/the/app");
            c.env("KEEP_ME", "1");
            c
        };
        // Default profile: removal list, no explicit value → gone; unrelated env untouched.
        let default = compose_command(inherited(), &[], "/p", &[], &[key]);
        assert_eq!(env_of(&default, key), None);
        assert_eq!(env_of(&default, "KEEP_ME").as_deref(), Some("1"));
        // Profile: removal list AND an explicit value → the explicit value wins.
        let profile = compose_command(inherited(), &[], "/p", &[(key, "/u/claude-neo")], &[key]);
        assert_eq!(env_of(&profile, key).as_deref(), Some("/u/claude-neo"));
        // Shell: its own list → the inherited config dir is left alone (the shell is not CC).
        let shell = compose_command(inherited(), &[], "/p", &[], SHELL_SPAWN_ENV_REMOVE);
        assert_eq!(
            env_of(&shell, key).as_deref(),
            Some("/inherited/from/the/app")
        );
    }

    #[test]
    fn neither_spawn_inherits_a_parent_drive_mode() {
        // F-b Phase 2 verify-self: a dev build launched from a Claudesk CC session inherited
        // the parent's CLAUDESK_DRIVE_MODE and passed it to every child.
        let inherited = || {
            let mut c = CommandBuilder::new("claude");
            c.env(DRIVE_MODE_ENV, "autopilot");
            c
        };
        let cc_quiet = compose_command(inherited(), &[], "/p", &[], CC_SPAWN_ENV_REMOVE);
        assert_eq!(
            env_of(&cc_quiet, DRIVE_MODE_ENV),
            None,
            "CC: inherited mode must go"
        );
        let shell = compose_command(inherited(), &[], "/p", &[], SHELL_SPAWN_ENV_REMOVE);
        assert_eq!(
            env_of(&shell, DRIVE_MODE_ENV),
            None,
            "shell must never receive it"
        );
        // Claudesk's OWN value still wins when it sets one (the gated arm).
        let cc_own = compose_command(
            inherited(),
            &[],
            "/p",
            &[(DRIVE_MODE_ENV, "stepping")],
            CC_SPAWN_ENV_REMOVE,
        );
        assert_eq!(env_of(&cc_own, DRIVE_MODE_ENV).as_deref(), Some("stepping"));
    }

    /// The pure decisions above prove the MACHINE; this pins the CALLER (the recurring defect
    /// shape: a correct mechanism behind a caller that does not honor it). In
    /// `SessionRegistry::spawn`, comment-stripped:
    /// - the profile is resolved BEFORE the unclean flag is consumed (a refused spawn must not
    ///   spend the crash signal), and before any PTY spawn;
    /// - the `--continue` guard runs AFTER the resume arm is resolved and BEFORE the spawn;
    /// - the spawn receives `spawn_permission_mode(…)`, never the raw app mode.
    #[test]
    fn profile_spawn_caller_orders_its_profile_decisions() {
        let src = include_str!("mod.rs");
        let production = crate::test_support::production_text(src);
        let start = production
            .find("    pub fn spawn(\n        &mut self,")
            .expect("SessionRegistry::spawn moved; re-scope this guard");
        let body = &production[start..];
        let body = &body[..body
            .find("\n    pub fn spawn_shell(")
            .expect("spawn_shell follows spawn")];
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let at = |needle: &str| {
            code.find(needle)
                .unwrap_or_else(|| panic!("`{needle}` is not in SessionRegistry::spawn"))
        };
        assert!(at("resolve_spawn_profile(") < at("consume_and_persist("));
        assert!(at("resolve_spawn_profile(") < at("build_agent_argv("));
        // M19 WP3: the per-agent resume step (`resolve_agent_resume`, which owns the transcript
        // guard for the `--continue` agent) runs after the arm and before the argv.
        assert!(at("resolve_resume_arm(") < at("resolve_agent_resume("));
        assert!(at("resolve_agent_resume(") < at("build_agent_argv("));
        // F-b Phase 2: the env resolver receives the RESOLVED profile (so ruling 4 withholds the
        // drive mode), and the registered session records its name (what `cc_session_profile`
        // reports to the workspace's workflow gate). M19 WP3: the call is the agent-parameterized
        // resolver, which hands the same profile and host to `resolve_profile_spawn_env`.
        let env_call = &code[at("resolve_agent_spawn_env(")..];
        let env_call = &env_call[..env_call.find(");").unwrap()];
        assert!(env_call.contains("profile.as_ref()"), "{env_call}");
        // M18 WP4: and the host input, bound from the target's cached substrate.
        assert!(env_call.contains("host,"), "{env_call}");
        assert!(
            code.contains(
                "let host_substrate = remote.map(|r| r.links.substrate(r.target.host()));"
            ),
            "a remote spawn reads its host's cached substrate"
        );
        assert!(code.contains("profile: profile.map(|p| p.name),"));
        // M18 WP2: ONE binding of the profile-aware mode feeds BOTH the argv and the recorded
        // `SpawnPermission`, so the bypass-warning read sees exactly what CC was started with.
        assert!(
            code.contains(
                "let argv_mode = spawn_permission_mode(mode, profile.as_ref().map(|p| p.dir.as_path()));"
            ),
            "the spawn must bind the profile-aware permission mode once"
        );
        let dense = crate::test_support::dense(&code);
        assert!(
            dense.contains(
                "letpermission=recorded_spawn_permission(argv_mode,matches!(remote_open,Some(RemoteOpen::Attach(_))),cli.permission,);"
            ),
            "the recorded permission must come from the same argv mode"
        );
        // ONE argv, from that mode, feeds BOTH targets' spawns (paydown-2026-11-27 WP9).
        assert!(
            dense
                .contains("letcc_argv=build_agent_argv(agent,argv_mode,model.as_deref(),&resume);"),
            "the spawn must pass the profile-aware permission mode: {code}"
        );
        assert!(
            dense.contains("PtyCcSession::spawn(app,id.clone(),project_path,&cc_argv,&cc_env,cli)"),
            "a local spawn must receive the one argv and the resolved env: {code}"
        );
        assert!(
            dense.contains("RemoteCcSession::spawn_cc(app,id.clone(),&cc_argv,&cc_env,cli,*r)"),
            "a remote spawn must receive the one argv and the resolved env: {code}"
        );
        // Anchored INSIDE the `RegisteredSession { … }` literal (not indentation-bound across the
        // whole body): another struct literal gaining a `permission,` field must not satisfy it.
        let registered = &code[at("RegisteredSession {")..];
        let registered = &registered[..registered
            .find("\n            },")
            .expect("the RegisteredSession literal closes")];
        assert!(
            registered.lines().any(|l| l.trim() == "permission,"),
            "the registered session must record the spawn's permission: {registered}"
        );
        // M19 WP4 — and the agent the spawn RESOLVED (`cc_inject`'s caps gate reads it): a
        // hardcoded or missing value would let a workflow command into an agy session.
        assert!(
            registered
                .lines()
                .any(|l| l.trim() == "agent: Some(agent),"),
            "the registered session must record the spawn's resolved agent: {registered}"
        );
    }

    #[test]
    fn recorded_spawn_permission_follows_the_argv_and_a_reattach_starts_nothing() {
        use CcPermissionMode::*;
        assert_eq!(
            recorded_spawn_permission(Some(BypassPermissions), false, PermissionFlag::ModeValue),
            SpawnPermission::Flag(BypassPermissions)
        );
        assert_eq!(
            recorded_spawn_permission(Some(Default), false, PermissionFlag::ModeValue),
            SpawnPermission::Flag(Default)
        );
        assert_eq!(
            recorded_spawn_permission(None, false, PermissionFlag::ModeValue),
            SpawnPermission::Unflagged
        );
        // A reattach runs no `claude`, whatever the setting says.
        assert_eq!(
            recorded_spawn_permission(Some(BypassPermissions), true, PermissionFlag::ModeValue),
            SpawnPermission::NoStart
        );
        assert_eq!(
            recorded_spawn_permission(None, true, PermissionFlag::ModeValue),
            SpawnPermission::NoStart
        );
    }

    // --- build_agent_argv: permission-mode mapping (pure) ---

    #[test]
    fn cc_argv_passes_permission_mode_for_every_variant() {
        // Each mode maps to `claude --permission-mode <wire-value>`, and the wire value
        // is exactly the CLI token CC accepts.
        for (mode, expected) in [
            (CcPermissionMode::Default, "default"),
            (CcPermissionMode::Plan, "plan"),
            (CcPermissionMode::AcceptEdits, "acceptEdits"),
            (CcPermissionMode::Auto, "auto"),
            (CcPermissionMode::DontAsk, "dontAsk"),
            (CcPermissionMode::BypassPermissions, "bypassPermissions"),
        ] {
            let argv = claude_argv(Some(mode), None, ResumeArm::Fresh);
            assert_eq!(
                argv,
                vec![
                    Agent::Claude.cli().binary.to_string(),
                    CC_ARG_PERMISSION_MODE.to_string(),
                    expected.to_string(),
                ],
                "argv for {mode:?} should pass --permission-mode {expected}"
            );
        }
    }

    // --- build_agent_argv: per-project --model override (M11.5 WP1, pure) ---
    //
    // The property under test is an ASYMMETRY, deliberately unlike --permission-mode:
    // unset must produce NO --model token at all, because "inherit CC's default" has no
    // spellable flag value. See build_agent_argv's doc comment.

    #[test]
    fn cc_argv_omits_model_entirely_when_unset() {
        let argv = claude_argv(Some(CcPermissionMode::Default), None, ResumeArm::Fresh);
        assert!(
            !argv.iter().any(|a| a == CC_ARG_MODEL),
            "unset must emit no --model token (not `--model default`, not an empty value), got {argv:?}"
        );
    }

    #[test]
    fn cc_argv_still_passes_permission_mode_when_model_is_unset() {
        // Guards the asymmetry from being "tidied up" in either direction: the model's
        // omit-when-unset rule must not be generalized onto --permission-mode, which is
        // uniform on purpose.
        let argv = claude_argv(Some(CcPermissionMode::Default), None, ResumeArm::Fresh);
        assert_eq!(
            argv,
            vec![
                Agent::Claude.cli().binary.to_string(),
                CC_ARG_PERMISSION_MODE.to_string(),
                "default".to_string(),
            ],
            "an unset model must leave the permission-mode argv exactly as it was pre-WP1"
        );
    }

    #[test]
    fn consume_before_set_or_nothing_ever_resumes() {
        // ⚠️ THE ORDERING PROPERTY, and it is genuinely subtle. `Registry::spawn` does two
        // opposite things to the same flag in one function: it CONSUMES the previous
        // session's flag (the signal we act on) and then DEFAULT-SETS the flag for the
        // session it is starting. Reversed, the consume would eat the flag this very spawn
        // just set — so `resume` would be `Continue` on every open AND nothing would ever be
        // a genuine resume signal. Both orders "work" in the sense of not crashing, which is
        // exactly why this needs a test rather than a comment.
        //
        // Source-position guard (CLAUDE.md: structure, never runtime) used narrowly, because
        // the alternative is spawning a real `claude` process. Comments are stripped so the
        // prose above cannot satisfy the assertion on the code's behalf — a hole this repo
        // has hit three times.
        // ⚠️ The anchor is the bare `pub fn spawn(` — NOT the full signature. P4.6 added an
        // `intent` parameter and reflowed the signature across lines, which broke the previous
        // full-signature literal. That failed LOUDLY (the `expect` below panics), which is the
        // good failure mode for a source guard — but the lesson is to anchor on the smallest
        // stable token, since a signature is exactly the thing a future change reflows.
        let src = include_str!("mod.rs");
        let body = src
            .split("pub fn spawn(")
            .nth(1)
            .expect("Registry::spawn must exist");
        let body = &body[..body.find("\n    }\n").expect("spawn must terminate")];
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");

        let consume_at = code
            .find("consume_and_persist(")
            .expect("the fire path must consume the flag");
        let set_at = code
            .find("should_set_unclean_flag(")
            .expect("the default-set must still be here");
        assert!(
            consume_at < set_at,
            "consume must precede the default-set, or the spawn eats the flag it just set \
             and no open is ever a genuine resume"
        );
    }

    // --- M12 WP3 Phase 4: the auto-resume ARGV arm ---

    #[test]
    fn the_continue_flag_is_absent_on_a_fresh_spawn() {
        let argv = claude_argv(Some(CcPermissionMode::Default), None, ResumeArm::Fresh);
        assert!(
            !argv.iter().any(|a| a == "--continue"),
            "a fresh spawn must not resume: {argv:?}"
        );
    }

    #[test]
    fn the_continue_flag_is_present_on_a_resuming_spawn() {
        let argv = claude_argv(Some(CcPermissionMode::Default), None, ResumeArm::Continue);
        assert!(
            argv.iter().any(|a| a == "--continue"),
            "the resume arm must pass --continue: {argv:?}"
        );
    }

    #[test]
    fn the_continue_flag_never_becomes_a_slash_command() {
        // ⚠️ Phase 1 Verdict 2: a bare `/resume` typed into the TUI opens an INTERACTIVE
        // session picker rather than resuming, and there is no `/continue` slash command at
        // all. This arm must stay a CLI flag. If someone "unifies" the two arms into one
        // injected string, this fails.
        let argv = claude_argv(Some(CcPermissionMode::Default), None, ResumeArm::Continue);
        for arg in &argv {
            assert!(
                !arg.starts_with('/'),
                "argv must contain no slash commands, found {arg:?} in {argv:?}"
            );
        }
        assert!(argv.contains(&"--continue".to_string()));
    }

    #[test]
    fn the_resume_arm_does_not_disturb_the_other_flags() {
        // The resume flag is appended LAST so permission mode + model are byte-identical
        // whether or not this open resumes. Without this, a regression that inserted the
        // flag mid-argv could shift `--model`'s value into the wrong position.
        let fresh = claude_argv(Some(CcPermissionMode::Auto), Some("opus"), ResumeArm::Fresh);
        let resuming = claude_argv(
            Some(CcPermissionMode::Auto),
            Some("opus"),
            ResumeArm::Continue,
        );
        assert_eq!(
            resuming[..fresh.len()],
            fresh[..],
            "the resuming argv must be the fresh argv plus a suffix"
        );
        assert_eq!(resuming.len(), fresh.len() + 1);
        assert_eq!(resuming.last().unwrap(), "--continue");
    }

    // --- M12 WP3 P4.6: the open INTENT gates the argv arm ---
    //
    // ⚠️ These exist because the property they assert was **proven in TypeScript and unenforced
    // here**, and the feature shipped broken with a fully green suite.
    // `actionForIntent(argv, "no-fire") === null` is mutation-proven in `announceRow.test.ts`, and
    // it was never the missing piece: `cc_spawn` took no intent, so `Registry::spawn` resolved the
    // arm from the flag alone and the `⏵` door resumed anyway. Reproduced live 3×.
    //
    // The lesson these tests encode: when a decision is made on one side of an IPC boundary and
    // acted on the other, **assert the boundary**. Re-asserting the pure function would have
    // passed before the fix.

    #[test]
    fn the_no_fire_door_does_not_consume_the_flag() {
        // The gate must short-circuit BEFORE `consume_and_persist`, not discard its result after.
        // Consuming on a no-fire open would spend the signal the user just declined to act on,
        // so the announcement would vanish and the NEXT open — the one they actually wanted to
        // resume — would find nothing.
        assert!(
            !should_consume_for_resume(OpenIntent::NoFire),
            "the no-fire door must neither resume nor consume the flag"
        );
        assert!(
            should_consume_for_resume(OpenIntent::Fire),
            "the row door must consume and resume"
        );
    }

    /// **M13.5 WP4 P1.3 — the turn-level respawn resumes WITHOUT consuming the flag.**
    ///
    /// ⚠️ This is the property the whole variant exists for, and it is the one a future
    /// "simplification" would delete by collapsing the two predicates back into one boolean.
    /// Asserted as the exact matrix rather than a single case, so neither predicate can be
    /// widened to cover `TurnRespawn` without failing here.
    #[test]
    fn the_turn_respawn_resumes_without_consuming_the_flag() {
        assert!(
            authorizes_resume(OpenIntent::TurnRespawn),
            "a turn-level respawn must reach --continue; that is what keeps the CONVERSATION \
             while the process is replaced"
        );
        assert!(
            !should_consume_for_resume(OpenIntent::TurnRespawn),
            "a turn-level respawn must NOT spend the unclean-exit flag. That flag is the REOPEN \
             path's signal; consuming it here silently disables auto-resume on the next real \
             open — a defect with no error and no symptom."
        );

        // The other two intents keep their existing meaning under the split. `Fire` needs BOTH
        // (it resumes only by consuming, so a crash signal fires at most once); `NoFire` needs
        // NEITHER (the ⏵ door refuses to resume, the property that shipped broken once).
        assert!(authorizes_resume(OpenIntent::Fire));
        assert!(should_consume_for_resume(OpenIntent::Fire));
        assert!(!authorizes_resume(OpenIntent::NoFire));
        assert!(!should_consume_for_resume(OpenIntent::NoFire));
    }

    /// **M13.5 WP4 verify-codify — the CALLER's composition, not just the predicates.**
    ///
    /// ⚠️ **This test exists because a mutant that deleted the `TurnRespawn` arm from the spawn
    /// path left ALL 862 TESTS GREEN.** Both predicates were proven and the caller that composes
    /// them was not — `arch.md`'s most-repeated defect shape. The decision was extracted to
    /// [`resolve_resume_arm`] so this test drives the real composition rather than a
    /// re-implementation of it (a re-implementing test would share the blind spot).
    ///
    /// ⚠️ **Asserts WHETHER `consume` WAS CALLED, not only the returned arm.** A `TurnRespawn`
    /// that returned `Continue` but also spent the unclean flag would be a silent regression
    /// invisible to a return-value-only assertion — and the flag is the reopen path's signal.
    #[test]
    fn the_spawn_path_composes_the_two_predicates_correctly() {
        use std::cell::Cell;

        // (intent, consume_returns, expected_arm, expected_consume_called)
        let cases: &[(OpenIntent, bool, ResumeArm, bool)] = &[
            // The ⊘ door: authorized for nothing, and must NOT touch the flag.
            (OpenIntent::NoFire, true, ResumeArm::Fresh, false),
            // Turn-level respawn: resumes WITHOUT consuming, whatever the flag says.
            (OpenIntent::TurnRespawn, true, ResumeArm::Continue, false),
            (OpenIntent::TurnRespawn, false, ResumeArm::Continue, false),
            // The row door: resumes ONLY by consuming, so a crash signal fires at most once.
            (OpenIntent::Fire, true, ResumeArm::Continue, true),
            (OpenIntent::Fire, false, ResumeArm::Fresh, true),
        ];

        for &(intent, consume_returns, want_arm, want_called) in cases {
            let called = Cell::new(false);
            let got = resolve_resume_arm(intent, || {
                called.set(true);
                consume_returns
            });
            assert_eq!(
                got, want_arm,
                "{intent:?} with consume()={consume_returns} must resolve {want_arm:?}"
            );
            assert_eq!(
                called.get(),
                want_called,
                "{intent:?} must {} call consume(). Spending the unclean flag on an arm that \
                 should not touch it silently disables auto-resume on the next real open; \
                 NOT spending it on the Fire arm makes a crash signal fire forever.",
                if want_called { "" } else { "NOT" }
            );
        }
    }

    /// **M13.5 WP4 P1.3 — the flag SURVIVES a turn-level respawn, end to end.**
    ///
    /// ⚠️ The predicate test above proves the decision; this proves the *effect*. They are not
    /// the same assertion — `arch.md`'s most-repeated defect shape is "a mechanism correct in
    /// itself sitting behind a caller that does not honor it", and a predicate returning `false`
    /// is worth nothing if the spawn path consumes anyway. Driven against a real temp dir so
    /// the flag's actual persisted state is the observable, not a mocked one.
    #[test]
    fn a_turn_respawn_leaves_the_unclean_flag_intact() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path();
        let project = "/tmp/scratch/turn-respawn-flag";

        crate::session_state::set_and_persist(path, project);
        assert!(
            crate::session_state::consume_and_persist(path, project),
            "precondition: the flag must be set before we test that it survives"
        );
        // Re-set it — the consume above cleared it.
        crate::session_state::set_and_persist(path, project);

        // A turn-respawn resolves its arm without ever calling the consume, so the flag is
        // still readable afterwards. (`consume_and_persist` returning true IS the read.)
        assert!(
            !should_consume_for_resume(OpenIntent::TurnRespawn),
            "the spawn path only consumes when this predicate says so"
        );
        assert!(
            crate::session_state::consume_and_persist(path, project),
            "the unclean flag must still be set after a turn-level respawn — if this fails, \
             the respawn spent the reopen path's signal and the next open will resume nothing"
        );
    }

    #[test]
    fn the_no_fire_door_never_reaches_the_consume_at_all() {
        // ⚠️ RENAMED + REWRITTEN AT VERIFY-CODIFY (was `the_intent_gate_is_evaluated_before_the_consume`).
        //
        // The original was a SOURCE-POSITION guard: it grepped `SessionRegistry::spawn`'s body
        // for `should_consume_for_resume(` appearing before `consume_and_persist(`, pinning the
        // `&&` short-circuit. Its own comment explained the compromise — *"used narrowly for the
        // same reason as `consume_before_set_or_nothing_ever_resumes`: the alternative is
        // spawning a real `claude`."*
        //
        // That constraint is gone. The decision now lives in `resolve_resume_arm`, which takes
        // the consume as a closure — so the property can be asserted as a VALUE, by observing
        // whether the consume was ever invoked. That is strictly stronger than the grep: a
        // source-position guard can only see that one identifier precedes another, and would
        // have passed on any refactor that kept both spellings in order while breaking the
        // behavior. (Triage record: WIP `## Test Triage`.)
        //
        // ⚠️ The property itself is UNCHANGED and load-bearing: the `⊘` no-fire door must leave
        // the unclean flag exactly as it found it. Spending it there deletes the announcement
        // the user declined to act on, and the NEXT open — the one they wanted — finds nothing.
        // Shipped broken once (M12 WP3 Phase 4, reproduced 3×).
        use std::cell::Cell;

        let called = Cell::new(false);
        let arm = resolve_resume_arm(OpenIntent::NoFire, || {
            called.set(true);
            true
        });

        assert_eq!(arm, ResumeArm::Fresh, "the no-fire door must not resume");
        assert!(
            !called.get(),
            "the no-fire door reached the consume. It must short-circuit BEFORE spending the \
             flag — deciding the arm and then discarding it still spends it, so the \
             announcement vanishes and the next open finds nothing to resume."
        );
    }

    #[test]
    fn a_remote_spawn_records_its_session_running_and_nothing_else_does() {
        // M17 WP5 (AC-1.2): the local record the picker's label and the open decision read.
        use crate::config_store::DriveMode::*;
        use crate::remote_cmd::SessionMode;
        use crate::remote_record::{get, record_running, SessionRecordState::*};
        let d = tempfile::TempDir::new().unwrap();
        let key = "ssh://me@mini/Users/me/p";
        let rec = || get(d.path(), key);
        let start = Some(RemoteOpen::Start);
        let attach = |m| Some(RemoteOpen::Attach(m));
        // The env a spawn really receives, from the real composer (gate on).
        let env = |m| cc_spawn_env(m, true);
        // A failed spawn, a local spawn, and no data dir write nothing.
        let any = env(Some(Orchestrated));
        assert!(!record_remote_spawn(
            Some(d.path()),
            key,
            false,
            start,
            &any
        ));
        assert!(!record_remote_spawn(Some(d.path()), key, true, None, &any));
        assert!(!record_remote_spawn(None, key, true, start, &any));
        assert_eq!(rec(), None);
        // A start records running under the mode its env carries...
        assert!(record_remote_spawn(Some(d.path()), key, true, start, &any));
        let r = rec().unwrap();
        // ...the one `spawn_cc` puts on the remote command line (it reads the same lookup).
        assert_eq!(r.drive_mode.as_deref(), env_drive_mode(&any));
        assert_eq!(
            (r.state, r.drive_mode.as_deref()),
            (Running, Some("orchestrated"))
        );
        // ...and none when its env carries none (no mode, or the gate off).
        assert!(record_remote_spawn(
            Some(d.path()),
            key,
            true,
            start,
            &env(None)
        ));
        assert_eq!(rec().unwrap().drive_mode, None, "a start with no mode");
        let gate_off = cc_spawn_env(Some(Autopilot), false);
        assert!(record_remote_spawn(
            Some(d.path()),
            key,
            true,
            start,
            &gate_off
        ));
        assert_eq!(
            rec().unwrap().drive_mode,
            None,
            "gate off: the var is absent"
        );
        // An attach records the LIVE session's mode, not the start's.
        let stepping = env(Some(StepByStep));
        let fsd = attach(SessionMode::Mode(FullAutopilot));
        assert!(record_remote_spawn(
            Some(d.path()),
            key,
            true,
            fsd,
            &stepping
        ));
        assert_eq!(rec().unwrap().drive_mode.as_deref(), Some("fsd"));
        let none = attach(SessionMode::NoMode);
        assert!(record_remote_spawn(
            Some(d.path()),
            key,
            true,
            none,
            &stepping
        ));
        assert_eq!(rec().unwrap().drive_mode, None, "spawned with no mode");
        // ...and an unknown one keeps what was recorded.
        record_running(d.path(), key, Some("autopilot"));
        crate::remote_record::record_state(d.path(), key, Ended);
        let unknown = attach(SessionMode::Unknown);
        assert!(record_remote_spawn(
            Some(d.path()),
            key,
            true,
            unknown,
            &stepping
        ));
        let r = rec().unwrap();
        assert_eq!(
            (r.state, r.drive_mode.as_deref()),
            (Running, Some("autopilot"))
        );
    }

    /// Caller guard for [`record_remote_spawn`] (its own test cannot see whether anything calls
    /// it; `[[extracted-machine-needs-a-live-caller-guard]]`): `SessionRegistry::spawn` calls it
    /// with the spawn's own result and remote-ness, BEFORE the `?` that returns a failed spawn.
    #[test]
    fn a_remote_spawn_records_running_through_record_remote_spawn() {
        use crate::test_support::{dense, production_text, span, without_comment_lines};
        let body = span(
            production_text(include_str!("mod.rs")),
            "    pub fn spawn(\n        &mut self,",
            "\n    pub fn spawn_shell(",
        );
        let dense = dense(&without_comment_lines(body));
        // Every argument. The mode a start records is looked up INSIDE `record_remote_spawn` from
        // `cc_env`, which its own test drives (paydown-2026-11-27 WP9); the call passing the real
        // env, not an empty one, is what this text pins.
        let call = dense
            .find(
                "record_remote_spawn(data_dir.as_deref(),project_path,spawned.is_ok(),remote_open,&cc_env,);",
            )
            .unwrap_or_else(|| panic!("the record write is not called with the spawn's result: {dense}"));
        assert!(call < dense.find("letsession=spawned?;").expect("the `?`"));
        // ...as a TOP-LEVEL statement of `spawn`'s body: its own line at the body's indentation,
        // after a line that closes a statement. A call wrapped in a branch (`if false { … }`
        // survived the dense match above) is indented deeper, or follows an opening `{`.
        let code: Vec<&str> = body
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"))
            .collect();
        let at = code
            .iter()
            .position(|l| *l == "        record_remote_spawn(")
            .unwrap_or_else(|| panic!("the call is not a top-level statement of spawn"));
        let before = code[at - 1].trim_end();
        assert!(
            before.ends_with(';') || before.ends_with('}'),
            "the call follows `{before}`, so it is inside a block"
        );
    }

    #[test]
    fn a_reconnect_registers_the_live_sessions_mode_never_the_stored_one() {
        // M17 WP5 (A9), verified live at Phase 1: stored `orchestrated`, session spawned `fsd`.
        use crate::config_store::DriveMode::*;
        use crate::remote_cmd::SessionMode;
        let attach = |m| Some(RemoteOpen::Attach(m));
        // A local spawn and a remote start run under the resolved mode.
        assert_eq!(
            running_drive_mode(None, Some(Orchestrated)),
            Some(Orchestrated)
        );
        assert_eq!(running_drive_mode(None, None), None);
        assert_eq!(
            running_drive_mode(Some(RemoteOpen::Start), Some(Autopilot)),
            Some(Autopilot)
        );
        // An attach runs under the live session's own mode.
        assert_eq!(
            running_drive_mode(attach(SessionMode::Mode(FullAutopilot)), Some(Orchestrated)),
            Some(FullAutopilot)
        );
        assert_eq!(
            running_drive_mode(attach(SessionMode::Mode(StepByStep)), None),
            Some(StepByStep)
        );
        // Spawned with none, or unknown (a pre-WP5 session, or not a mode): none, never the stored.
        assert_eq!(
            running_drive_mode(attach(SessionMode::NoMode), Some(Orchestrated)),
            None
        );
        assert_eq!(
            running_drive_mode(attach(SessionMode::Unknown), Some(Orchestrated)),
            None
        );
    }

    /// Caller guards for the reconnect's spawn path (M17 WP5): the spawn's argv comes from
    /// `remote::session_argv` driven by `RemoteSpawn::attach`, and the session registers
    /// `running_drive_mode`'s answer.
    #[test]
    fn a_reconnect_spawn_attaches_and_registers_its_running_mode() {
        use crate::test_support::{dense, production_text, without_comment_lines};
        let dense = dense(&without_comment_lines(production_text(include_str!(
            "mod.rs"
        ))));
        assert!(dense.contains(
            "letremote=match&target{SpawnTarget::Local=>None,SpawnTarget::Remote(r)=>Some(r.as_ref()),};"
        ));
        assert!(dense.contains("letremote_open=remote.map(|r|r.open);"));
        assert!(dense.contains(
            "letspawned_drive_mode=running_drive_mode(remote_open,resolved_env.drive_mode);"
        ));
        assert!(dense.contains("drive_mode:spawned_drive_mode,"));
        let remote = crate::test_support::dense(&without_comment_lines(production_text(
            include_str!("remote.rs"),
        )));
        assert!(remote.contains("letargv=session_argv(remote.open,"));
        // The mode on the remote command line is the env's own (`env_drive_mode`, the lookup
        // `record_remote_spawn` records from), handed on unchanged: dropping it here would start a
        // remote session with no mode while the record names one.
        assert!(
            remote.contains("letdrive_mode=super::env_drive_mode(env);letargv=session_argv(")
                && remote.contains("remote.target.path(),drive_mode,cc_argv,);"),
            "spawn_cc must put the env's drive mode on the remote command line"
        );
        let commands = crate::test_support::dense(&crate::test_support::without_comment_lines(
            crate::test_support::production_text(include_str!("commands.rs")),
        ));
        let reconnect = commands
            .find("letreconnect=intent==Some(OpenIntent::Reconnect);")
            .expect("cc_spawn_remote decides the open from the Reconnect door");
        let open = commands
            .find("letopen=ifreconnect{super::RemoteOpen::Attach(facts.mode)}else{super::RemoteOpen::Start};")
            .expect("...attaching with the read mode, or starting");
        let into = commands
            .find("has_transcript,open,})")
            .expect("...and carries it into RemoteSpawn");
        assert!(reconnect < open && open < into);
    }

    #[test]
    fn a_reconnect_on_open_neither_resumes_nor_spends_the_flag() {
        // M17 WP5 (AC-3.2, AC-6.2): a reconnect attaches to the conversation that never ended. The
        // flag still marks the live session, so a later death of that session resumes it.
        use std::cell::Cell;
        let called = Cell::new(false);
        let arm = resolve_resume_arm(OpenIntent::Reconnect, || {
            called.set(true);
            true
        });
        assert_eq!(arm, ResumeArm::Fresh);
        assert!(!called.get(), "a reconnect spent the unclean flag");
        assert!(!should_consume_for_resume(OpenIntent::Reconnect));
        let wire: OpenIntent = serde_json::from_str("\"reconnect\"").unwrap();
        assert_eq!(wire, OpenIntent::Reconnect);
    }

    #[test]
    fn an_absent_wire_intent_defaults_to_fire() {
        // `cc_spawn`'s parameter is `Option<OpenIntent>` so existing callers need no change.
        // ⚠️ The default direction is load-bearing: `NoFire` would look safer and is wrong —
        // it would silently disable auto-resume for any caller that omitted the field, a defect
        // with no error and no symptom except a feature that stopped working.
        assert_eq!(OpenIntent::default(), OpenIntent::Fire);
        assert!(should_consume_for_resume(OpenIntent::default()));
    }

    #[test]
    fn the_wire_form_of_open_intent_is_kebab_case() {
        // Pins the serde contract against the TS union `"fire" | "no-fire"`. The two sides are
        // separately declared, so nothing but a test couples them — and a silent mismatch would
        // make every `⏵` click deserialize-fail or fall back to firing.
        assert_eq!(
            serde_json::from_str::<OpenIntent>("\"no-fire\"").unwrap(),
            OpenIntent::NoFire
        );
        assert_eq!(
            serde_json::from_str::<OpenIntent>("\"fire\"").unwrap(),
            OpenIntent::Fire
        );
        // M13.5 WP4 — the third door's wire string, pinned for the same reason as the other two.
        // ⚠️ `turn-respawn` is the load-bearing spelling; the Rust variant is `TurnRespawn`, so
        // the obvious guesses (`turnRespawn`, `turn_respawn`) are WRONG — the same trap the
        // drive-mode vocabulary documents at length (`fsd` vs `full-autopilot`). A frontend
        // sending the wrong spelling deserialize-fails, and the operator's apply-now click does
        // nothing rather than falling back to a variant that would resume the wrong way.
        assert_eq!(
            serde_json::from_str::<OpenIntent>("\"turn-respawn\"").unwrap(),
            OpenIntent::TurnRespawn
        );
        // camelCase / snake_case spellings must NOT deserialize — if they did, a frontend typo
        // would silently pick a variant instead of erroring.
        assert!(serde_json::from_str::<OpenIntent>("\"noFire\"").is_err());
        assert!(serde_json::from_str::<OpenIntent>("\"no_fire\"").is_err());
        assert!(serde_json::from_str::<OpenIntent>("\"turnRespawn\"").is_err());
        assert!(serde_json::from_str::<OpenIntent>("\"turn_respawn\"").is_err());
    }

    #[test]
    fn cc_argv_passes_exactly_one_model_pair_when_set() {
        let argv = claude_argv(
            Some(CcPermissionMode::Default),
            Some("opus"),
            ResumeArm::Fresh,
        );
        assert_eq!(
            argv,
            vec![
                Agent::Claude.cli().binary.to_string(),
                CC_ARG_PERMISSION_MODE.to_string(),
                "default".to_string(),
                CC_ARG_MODEL.to_string(),
                "opus".to_string(),
            ]
        );
        assert_eq!(
            argv.iter().filter(|a| *a == CC_ARG_MODEL).count(),
            1,
            "exactly one --model pair"
        );
    }

    #[test]
    fn cc_argv_accepts_an_alias_or_a_full_model_id_verbatim() {
        // The probe established an open value set; Claudesk forwards, CC adjudicates.
        for value in ["fable", "opus", "sonnet", "claude-fable-5"] {
            let argv = claude_argv(Some(CcPermissionMode::Auto), Some(value), ResumeArm::Fresh);
            let idx = argv.iter().position(|a| a == CC_ARG_MODEL).unwrap();
            assert_eq!(argv[idx + 1], value, "value must be forwarded unaltered");
        }
    }

    #[test]
    fn cc_argv_treats_blank_or_whitespace_model_as_unset() {
        // Defense in depth: set_default_model normalizes on the way in, but a
        // hand-edited or older-build projects.json could still carry whitespace, and it
        // must never reach CC as an argv token.
        for blank in ["", "   ", "\t", "\n"] {
            let argv = claude_argv(
                Some(CcPermissionMode::Default),
                Some(blank),
                ResumeArm::Fresh,
            );
            assert!(
                !argv.iter().any(|a| a == CC_ARG_MODEL),
                "{blank:?} must be treated as unset, got {argv:?}"
            );
        }
    }

    #[test]
    fn cc_argv_trims_a_padded_model_value() {
        let argv = claude_argv(
            Some(CcPermissionMode::Default),
            Some("  opus  "),
            ResumeArm::Fresh,
        );
        let idx = argv.iter().position(|a| a == CC_ARG_MODEL).unwrap();
        assert_eq!(argv[idx + 1], "opus");
    }

    #[test]
    fn cc_argv_model_composes_with_every_permission_mode() {
        // The two flags are independent; neither read may clobber the other.
        for mode in [
            CcPermissionMode::Default,
            CcPermissionMode::Plan,
            CcPermissionMode::AcceptEdits,
            CcPermissionMode::Auto,
            CcPermissionMode::DontAsk,
            CcPermissionMode::BypassPermissions,
        ] {
            let argv = claude_argv(Some(mode), Some("opus"), ResumeArm::Fresh);
            assert_eq!(argv[0], Agent::Claude.cli().binary);
            assert_eq!(argv[1], CC_ARG_PERMISSION_MODE);
            assert_eq!(argv[2], mode.as_flag_value());
            assert_eq!(argv[3], CC_ARG_MODEL);
            assert_eq!(argv[4], "opus");
        }
    }

    #[test]
    fn cc_argv_model_flag_matches_the_documented_cli_token() {
        assert_eq!(CC_ARG_MODEL, "--model");
    }

    /// Codifies the argv shapes that were accepted by the REAL `claude` CLI at
    /// Phase 1 verify-human (2026-07-31, leaf `P1.verify-human.1`), so a regression in
    /// composition is caught here rather than only on a live spawn.
    ///
    /// **Deliberately asserts the composed argv as a whole string vector, not just the
    /// flag tokens.** Verify-human ran three arms and all three replied normally:
    /// - `claude --permission-mode default --model opus`         → `OK`
    /// - `claude --permission-mode default`  (no `--model`)      → `OK-NOMODEL`
    /// - `claude --permission-mode default --model claude-fable-5` → `OK-FULLID`
    ///
    /// **This test does NOT invoke `claude`, on purpose.** A test that shelled out to the
    /// real CLI would need network + auth + tokens and would fail on any machine or CI
    /// runner without an authenticated `claude` — buying flakiness in exchange for
    /// re-checking a fact about an external tool we do not control. What is *ours* to keep
    /// correct is the argv we compose, which is what this pins. The live end-to-end proof
    /// (`ps -o args=` on the spawned process, citing `cc_spawn`) is Phase 3's outcome.
    #[test]
    fn cc_argv_composes_the_exact_shapes_the_real_cli_accepted_at_verify_human() {
        // Arm 1 — alias override.
        assert_eq!(
            claude_argv(
                Some(CcPermissionMode::Default),
                Some("opus"),
                ResumeArm::Fresh
            ),
            vec!["claude", "--permission-mode", "default", "--model", "opus"]
        );
        // Arm 2 — the inherit path. The load-bearing arm: proves omit-when-unset yields a
        // shape the CLI genuinely accepts, not merely one our tests agree on.
        assert_eq!(
            claude_argv(Some(CcPermissionMode::Default), None, ResumeArm::Fresh),
            vec!["claude", "--permission-mode", "default"]
        );
        // Arm 3 — full model ID.
        assert_eq!(
            claude_argv(
                Some(CcPermissionMode::Default),
                Some("claude-fable-5"),
                ResumeArm::Fresh
            ),
            vec![
                "claude",
                "--permission-mode",
                "default",
                "--model",
                "claude-fable-5"
            ]
        );
    }

    #[test]
    fn cc_argv_permission_mode_flag_matches_the_documented_cli_token() {
        // Sibling of the `--model` pin above; both flag spellings are external contracts
        // with the `claude` CLI, so neither should be silently renameable.
        assert_eq!(CC_ARG_PERMISSION_MODE, "--permission-mode");
    }

    // --- resolve_spawn_model: the never-block-a-spawn degradation rule (pure) ---
    //
    // `SessionRegistry::spawn` itself needs a live AppHandle + a real PTY, so it cannot
    // be unit-tested at all (nothing in this codebase constructs an AppHandle in a test).
    // The degradation DECISION is extracted precisely so it can be asserted as a value
    // here rather than being observable only on a running app.

    #[test]
    fn spawn_model_uses_the_override_when_the_read_succeeds() {
        let read = Some(Ok(Some("opus".to_string())));
        assert_eq!(resolve_spawn_model(read), Some("opus".to_string()));
    }

    #[test]
    fn spawn_model_is_none_when_the_project_has_no_override() {
        let read = Some(Ok(None));
        assert_eq!(resolve_spawn_model(read), None);
    }

    #[test]
    fn spawn_model_degrades_to_none_when_the_app_data_dir_is_unresolvable() {
        // No read was even attempted — must not block the spawn.
        assert_eq!(resolve_spawn_model(None), None);
    }

    #[test]
    fn spawn_model_degrades_to_none_on_a_malformed_projects_json() {
        // A parse error must inherit CC's default, NOT propagate and fail the spawn:
        // opening with the default model is a mild surprise; a workspace that refuses
        // to open is a dead click.
        let parse_err = serde_json::from_str::<serde_json::Value>("{ not json").unwrap_err();
        let read = Some(Err(crate::config_store::ConfigError::Parse(parse_err)));
        assert_eq!(resolve_spawn_model(read), None);
    }

    #[test]
    fn spawn_model_degrades_to_none_on_an_io_error() {
        let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let read = Some(Err(crate::config_store::ConfigError::Io(io_err)));
        assert_eq!(resolve_spawn_model(read), None);
    }

    // --- should_set_unclean_flag: the M12 WP2 spawn-ordering guarantee (pure, P2.7) ---
    //
    // These exist because the guarantee was previously true only by STATEMENT ORDER (the
    // flag write sat after a `?`), which no test can go red on. verify-auto caught that the
    // Observable outcome demanded a mutation-provable guard and none existed.

    #[test]
    fn spawn_failure_must_not_set_the_flag() {
        // THE load-bearing case. A flag set for a spawn that failed would fire `/resume` on
        // the next open for a session that never existed — acting on the user's workflow
        // off the back of a dead click.
        let dir = std::path::PathBuf::from("/tmp/some-data-dir");
        assert!(
            !should_set_unclean_flag(false, false, Some(&dir)),
            "a FAILED spawn must never set the unclean flag, even with a resolvable data dir"
        );
    }

    #[test]
    fn spawn_success_sets_the_flag() {
        let dir = std::path::PathBuf::from("/tmp/some-data-dir");
        assert!(
            should_set_unclean_flag(true, false, Some(&dir)),
            "a successful spawn is DEFAULT-UNCLEAN — that is the whole design: a crash runs \
             no code, so the flag must already be set before any work begins"
        );
    }

    #[test]
    fn no_data_dir_means_no_flag_even_on_a_successful_spawn() {
        // Nowhere to write. Degrades to "no flag" (→ no auto-fire), the safe direction,
        // rather than blocking the spawn — same posture as the two config reads above.
        assert!(!should_set_unclean_flag(true, false, None));
    }

    #[test]
    fn a_failed_spawn_with_no_data_dir_sets_nothing() {
        assert!(!should_set_unclean_flag(false, false, None));
        assert!(!should_set_unclean_flag(false, true, None));
    }

    /// M19 WP3 (operator ruling, Phase 2 verify-human) — a spawn that fails AFTER spending a set
    /// flag puts it back; a successful one sets it as always; a failed one that spent nothing
    /// still sets nothing.
    #[test]
    fn a_failed_spawn_restores_the_flag_it_consumed() {
        let dir = std::path::PathBuf::from("/tmp/some-data-dir");
        assert!(should_set_unclean_flag(false, true, Some(&dir)));
        assert!(should_set_unclean_flag(true, true, Some(&dir)));
        assert!(!should_set_unclean_flag(false, false, Some(&dir)));
    }

    /// The round trip on a real `session-state.json`: set → consumed by the fire → the spawn
    /// fails → restored, so the next open still finds it.
    #[test]
    fn a_consumed_flag_survives_a_failed_spawn_on_disk() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path();
        let key = "/Users/me/p";
        assert!(crate::session_state::set_and_persist(dir, key));
        let spent = crate::session_state::consume_and_persist(dir, key);
        assert!(spent);
        assert!(!crate::session_state::is_unclean_keyed(
            &crate::session_state::read(dir),
            key
        ));
        if should_set_unclean_flag(false, spent, Some(dir)) {
            crate::session_state::set_and_persist(dir, key);
        }
        assert!(crate::session_state::is_unclean_keyed(
            &crate::session_state::read(dir),
            key
        ));
    }

    /// The CALLER guard: `SessionRegistry::spawn` records the consume and hands it to the
    /// default-set, or the pure rule above is honored by nobody.
    #[test]
    fn registry_spawn_feeds_the_consume_into_the_default_set() {
        let dense = crate::test_support::dense(&registry_spawn_code());
        assert!(
            dense.contains("consumed.set(spent);"),
            "spawn must remember that this open spent the flag: {dense}"
        );
        assert!(dense.contains(
            "ifshould_set_unclean_flag(spawned.is_ok(),consumed.get(),data_dir.as_deref())"
        ));
    }

    #[test]
    fn cc_permission_mode_default_is_default_variant() {
        assert_eq!(CcPermissionMode::default(), CcPermissionMode::Default);
    }

    #[test]
    fn cc_permission_mode_serde_matches_cli_tokens() {
        // The serde wire string, the CLI flag value, and CC's `--permission-mode` choice
        // set must all agree — this is the cross-boundary contract (TS union ↔ persisted
        // JSON ↔ CLI token).
        for (mode, wire) in [
            (CcPermissionMode::Default, "\"default\""),
            (CcPermissionMode::Plan, "\"plan\""),
            (CcPermissionMode::AcceptEdits, "\"acceptEdits\""),
            (CcPermissionMode::Auto, "\"auto\""),
            (CcPermissionMode::DontAsk, "\"dontAsk\""),
            (CcPermissionMode::BypassPermissions, "\"bypassPermissions\""),
        ] {
            assert_eq!(serde_json::to_string(&mode).unwrap(), wire);
            let back: CcPermissionMode = serde_json::from_str(wire).unwrap();
            assert_eq!(back, mode);
            // The bare (unquoted) token equals the flag value.
            assert_eq!(format!("\"{}\"", mode.as_flag_value()), wire);
        }
    }

    // --- resolve_shell_argv: WP9 second-terminal shell resolution (pure) ---

    #[test]
    fn shell_argv_prefers_env_shell() {
        let argv = resolve_shell_argv(Some("/usr/local/bin/fish".to_string()));
        assert_eq!(argv, vec!["/usr/local/bin/fish", "-l", "-i"]);
    }

    #[test]
    fn shell_argv_falls_back_when_unset_or_blank() {
        // Unset → default.
        assert_eq!(resolve_shell_argv(None), vec![DEFAULT_SHELL, "-l", "-i"]);
        // Blank / whitespace-only → default (not an empty program path).
        assert_eq!(
            resolve_shell_argv(Some("".to_string())),
            vec![DEFAULT_SHELL, "-l", "-i"]
        );
        assert_eq!(
            resolve_shell_argv(Some("   ".to_string())),
            vec![DEFAULT_SHELL, "-l", "-i"]
        );
    }

    #[test]
    fn shell_argv_launches_interactive_login() {
        // The flags are load-bearing: without -l -i the panel shell has no aliases /
        // rc files. Guard that both are present and the program is argv[0].
        let argv = resolve_shell_argv(Some("/bin/bash".to_string()));
        assert_eq!(argv[0], "/bin/bash");
        assert!(argv.contains(&"-l".to_string()));
        assert!(argv.contains(&"-i".to_string()));
    }

    // --- output backlog: the WP9 shell-prompt-race fix (route_chunk + drain_backlog) ---

    #[test]
    fn route_chunk_buffers_while_pending_then_emits_live() {
        let backlog: Mutex<Option<Vec<String>>> = Mutex::new(Some(Vec::new()));
        // Buffering mode: chunks are appended, nothing returned to emit live.
        assert_eq!(route_chunk(&backlog, "a".to_string()), None);
        assert_eq!(route_chunk(&backlog, "b".to_string()), None);
        assert_eq!(
            backlog.lock().unwrap().as_deref(),
            Some(["a".to_string(), "b".to_string()].as_slice())
        );
    }

    /// Collect what `drain_backlog_emitting` flushes, for assertions.
    fn drain_collect(backlog: &Mutex<Option<Vec<String>>>) -> Vec<String> {
        let mut out = Vec::new();
        drain_backlog_emitting(backlog, |c| out.push(c));
        out
    }

    #[test]
    fn drain_backlog_emits_buffered_in_order_and_flips_to_live() {
        let backlog: Mutex<Option<Vec<String>>> = Mutex::new(Some(vec![
            "1".to_string(),
            "2".to_string(),
            "3".to_string(),
        ]));
        // Flush emits the buffered chunks in order...
        assert_eq!(drain_collect(&backlog), vec!["1", "2", "3"]);
        // ...and flips the session to live (None).
        assert!(backlog.lock().unwrap().is_none());
        // Now route_chunk emits live (returns the chunk) instead of buffering.
        assert_eq!(
            route_chunk(&backlog, "live".to_string()),
            Some("live".to_string())
        );
    }

    #[test]
    fn drain_backlog_is_idempotent() {
        let backlog: Mutex<Option<Vec<String>>> = Mutex::new(Some(vec!["x".to_string()]));
        assert_eq!(drain_collect(&backlog), vec!["x"]);
        // A second drain (e.g. a duplicate cc_ready) yields nothing and stays live.
        assert!(drain_collect(&backlog).is_empty());
        assert!(backlog.lock().unwrap().is_none());
    }

    #[test]
    fn no_chunk_is_lost_across_the_buffer_to_live_seam() {
        // The race the fix closes: a chunk that arrives, then the frontend readies, then
        // more chunks. Every chunk is accounted for exactly once (buffered then flushed,
        // or emitted live) — none dropped, none duplicated.
        let backlog: Mutex<Option<Vec<String>>> = Mutex::new(Some(Vec::new()));
        assert_eq!(route_chunk(&backlog, "prompt".to_string()), None); // buffered pre-ready
        let flushed = drain_collect(&backlog); // frontend readied → flush
        assert_eq!(flushed, vec!["prompt"]);
        // Post-ready chunks go live.
        assert_eq!(
            route_chunk(&backlog, "typed".to_string()),
            Some("typed".to_string())
        );
    }

    #[test]
    fn drain_emitting_holds_the_lock_across_the_whole_flush() {
        // m2-wp9 MINOR #1: the flush must happen under the lock so a concurrent reader
        // can't interleave a live chunk between buffered ones. We can't easily race a
        // thread deterministically here, but we CAN prove the invariant the fix relies on:
        // the backlog is still observably held/locked-and-mutated as a single critical
        // section — re-entrant access from the emit closure sees the guard already taken.
        let backlog: Mutex<Option<Vec<String>>> =
            Mutex::new(Some(vec!["a".to_string(), "b".to_string()]));
        drain_backlog_emitting(&backlog, |_chunk| {
            // While the flush runs, the lock is held: a try_lock from "another path"
            // (simulating the reader thread's route_chunk) must fail to acquire it, so it
            // can't take the live path and emit ahead of the remaining buffered chunks.
            assert!(
                backlog.try_lock().is_err(),
                "backlog lock must stay held across the flush"
            );
        });
        // After the flush the session is live and the lock is free again.
        assert!(backlog.lock().unwrap().is_none());
    }

    // --- classify_spawn_error: friendly "claude not on PATH" mapping (P1.1) ---

    #[test]
    fn not_found_spawn_error_maps_to_cc_not_found() {
        // The exact shape portable-pty surfaces on macOS when `claude` is absent.
        let err = classify_spawn_error(
            "No such file or directory (os error 2)",
            Agent::Claude.cli().not_found,
        );
        assert!(matches!(err, CcError::CcNotFound(_)));
        // The message must name Claude Code and point at install guidance — NOT the
        // raw OS string the user can't act on.
        let msg = err.to_string();
        assert!(msg.contains("claude"), "message should name claude: {msg}");
        assert!(msg.contains("PATH"), "message should mention PATH: {msg}");
        assert!(
            msg.contains("docs.claude.com"),
            "message should link install docs: {msg}"
        );
        assert!(
            !msg.contains("os error 2"),
            "the raw OS error must not leak through: {msg}"
        );
    }

    #[test]
    fn not_found_classification_is_case_insensitive_and_liberal() {
        // Guard against a portable-pty message-shape drift: any of these markers
        // should still be recognized as the not-found case.
        for raw in [
            "No such file or directory",
            "os error 2",
            "command not found: claude",
            "cannot find the file specified",
        ] {
            assert!(
                matches!(
                    classify_spawn_error(raw, Agent::Claude.cli().not_found),
                    CcError::CcNotFound(_)
                ),
                "expected CcNotFound for {raw:?}"
            );
        }
    }

    #[test]
    fn other_spawn_errors_stay_generic_spawn() {
        // A genuine, non-not-found failure keeps the raw detail under Spawn so we
        // don't mislabel (e.g.) a permission or pty-open failure as "not on PATH".
        let err = classify_spawn_error(
            "permission denied (os error 13)",
            Agent::Claude.cli().not_found,
        );
        assert!(matches!(err, CcError::Spawn(_)));
        assert!(err.to_string().contains("permission denied"));
    }

    #[test]
    fn cc_not_found_ipc_string_is_the_friendly_message_verbatim() {
        // IPC contract: the command layer maps CcError → String via `to_string()`,
        // and XtermPane's error overlay renders that string verbatim. So the
        // CcNotFound `to_string()` must equal the friendly guidance with NO wrapping
        // prefix (the `#[error("{0}")]` derive guarantees this today; a future
        // `#[error("cc error: {0}")]` slip would silently reintroduce noise in the
        // overlay — this test is the guard for that user-facing invariant).
        let ipc_string =
            classify_spawn_error("os error 2", Agent::Claude.cli().not_found).to_string();
        assert_eq!(ipc_string, Agent::Claude.cli().not_found);
        // And the generic Spawn variant DOES carry its descriptive prefix (the two
        // variants are intentionally shaped differently for the overlay).
        let spawn_string =
            classify_spawn_error("permission denied", Agent::Claude.cli().not_found).to_string();
        assert!(spawn_string.starts_with("failed to spawn Claude Code:"));
    }

    // --- SessionRegistry: id minting + map ops, with a fake session (no real PTY) ---

    /// A test double counting kills; never touches a PTY. `kill_delay` lets a test
    /// simulate the real per-session SIGKILL grace window so `kill_all`'s parallelism
    /// is observable (deterministic — a fixed sleep, not wall-clock-dependent state).
    struct FakeSession {
        killed: Arc<AtomicUsize>,
        kill_delay: Duration,
    }
    impl CcSession for FakeSession {
        fn send_input(&self, _bytes: &[u8]) -> Result<(), CcError> {
            Ok(())
        }
        fn resize(&self, _cols: u16, _rows: u16) -> Result<(), CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), CcError> {
            // Simulate the grace window. In kill_all this runs on a per-session thread,
            // so N of these overlap rather than summing.
            thread::sleep(self.kill_delay);
            self.killed.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn mark_ready(&self) {}
    }

    /// A test double whose `kill()` always FAILS — for asserting `kill_all`'s
    /// best-effort semantics (a failing kill must not stop the others, and must not
    /// be counted as terminated).
    struct FailingSession;
    impl CcSession for FailingSession {
        fn send_input(&self, _bytes: &[u8]) -> Result<(), CcError> {
            Ok(())
        }
        fn resize(&self, _cols: u16, _rows: u16) -> Result<(), CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), CcError> {
            Err(CcError::Io("simulated kill failure".to_string()))
        }
        fn mark_ready(&self) {}
    }

    fn reg_with_fakes(n: usize) -> (SessionRegistry, Arc<AtomicUsize>, Vec<String>) {
        reg_with_delayed_fakes(n, Duration::from_millis(0))
    }

    fn reg_with_delayed_fakes(
        n: usize,
        kill_delay: Duration,
    ) -> (SessionRegistry, Arc<AtomicUsize>, Vec<String>) {
        let killed = Arc::new(AtomicUsize::new(0));
        let mut reg = SessionRegistry::new();
        let ids = (0..n)
            .map(|_| {
                let killed = killed.clone();
                reg.insert(move |_id| Box::new(FakeSession { killed, kill_delay }))
            })
            .collect();
        (reg, killed, ids)
    }

    // ── M17 WP5 Phase 3: Detach ──────────────────────────────────────────────────────────────

    #[test]
    fn hang_up_is_the_kill_sequence_without_the_clean_exit() {
        let t = DEFAULT_KILL_TIMING;
        assert_eq!(
            hang_up_steps(t),
            [
                KillStep::HupGroupThenGrace(t.hup_grace),
                KillStep::KillGroup,
                KillStep::ReapLeader,
            ]
        );
        assert_eq!(hang_up_steps(t)[..], kill_steps(t)[1..]);
        assert!(!hang_up_steps(t)
            .iter()
            .any(|s| matches!(s, KillStep::CleanExitAttempt(_))));
        // `kill` and `hang_up` walk the SAME executor, each with its own sequence.
        let dense = crate::test_support::dense(crate::test_support::production_text(include_str!(
            "mod.rs"
        )));
        // M19 WP3: each with the SESSION's timing (per agent), never the shared default.
        assert!(dense.contains(
            "fnkill(&self)->Result<(),CcError>{self.run_teardown(&kill_steps(self.kill_timing))}"
        ));
        assert!(dense.contains(
            "pub(crate)fnhang_up(&self)->Result<(),CcError>{self.run_teardown(&hang_up_steps(self.kill_timing))}"
        ));
        assert!(dense.contains("kill_timing:exit.timing,"));
    }

    /// M19 WP3 (O7 back-loop) — the per-agent teardown timing. Claude Code's is the M10.5 timing
    /// unchanged; `agy`'s windows outlast its measured shutdowns (`/exit` 303–589 ms, SIGHUP
    /// 352–563 ms, agy 1.5.21), so a clean close is never cut short and a busy session is not
    /// SIGKILLed mid-hangup.
    #[test]
    fn each_agent_gets_its_own_teardown_timing_and_claude_keeps_the_default() {
        let claude = ExitSpec::for_agent(Agent::Claude.cli());
        assert_eq!(claude.timing, DEFAULT_KILL_TIMING);
        assert_eq!(claude.command, "/exit");
        assert_eq!(SHELL_EXIT.timing, DEFAULT_KILL_TIMING);
        assert_eq!(SHELL_EXIT.command, "exit");

        let agy = ExitSpec::for_agent(Agent::Agy.cli());
        assert_eq!(agy.command, "/exit");
        // The slowest measured clean `/exit`: 1112 ms inside Claudesk (589 ms standalone).
        assert!(
            agy.timing.exit_poll > Duration::from_millis(1112),
            "{agy:?}"
        );
        assert!(agy.timing.hup_grace > Duration::from_millis(563), "{agy:?}");
        assert_eq!(
            kill_steps(agy.timing),
            [
                KillStep::CleanExitAttempt(agy.timing.exit_poll),
                KillStep::HupGroupThenGrace(agy.timing.hup_grace),
                KillStep::KillGroup,
                KillStep::ReapLeader,
            ]
        );
    }

    #[test]
    fn a_local_session_cannot_detach_and_detach_leaves_it_registered() {
        // AC-4.4: the trait default is Unsupported, and the registry never takes such a session
        // out for a Detach (it would then have no kill and leak its process).
        let (mut reg, killed, ids) = reg_with_fakes(1);
        let s = reg.sessions.get(&ids[0]).expect("registered");
        assert!(!s.session.can_detach());
        assert!(matches!(s.session.detach(), Err(CcError::Unsupported(_))));
        match reg.take_detachable(&ids[0]) {
            Err(CcError::Unsupported(m)) => assert!(m.contains("only a remote workspace")),
            other => panic!("{:?}", other.map(|_| ())),
        }
        assert!(reg.sessions.contains_key(&ids[0]), "still registered");
        assert!(matches!(
            reg.take_detachable("cc-404"),
            Err(CcError::UnknownSession(_))
        ));
        assert_eq!(killed.load(Ordering::SeqCst), 0);
    }

    struct DetachableFake;
    impl CcSession for DetachableFake {
        fn send_input(&self, _: &[u8]) -> Result<(), CcError> {
            Ok(())
        }
        fn resize(&self, _: u16, _: u16) -> Result<(), CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), CcError> {
            Ok(())
        }
        fn mark_ready(&self) {}
        fn can_detach(&self) -> bool {
            true
        }
    }

    /// A detachable (remote-like) session that records which teardown it got; its `kill` fails
    /// when the flag is set.
    struct RecordingDetachable(Arc<Mutex<Vec<&'static str>>>, bool);
    impl CcSession for RecordingDetachable {
        fn send_input(&self, _: &[u8]) -> Result<(), CcError> {
            Ok(())
        }
        fn resize(&self, _: u16, _: u16) -> Result<(), CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), CcError> {
            self.0.lock().unwrap().push("kill");
            if self.1 {
                Err(CcError::Io("simulated kill failure".into()))
            } else {
                Ok(())
            }
        }
        fn mark_ready(&self) {}
        fn can_detach(&self) -> bool {
            true
        }
        fn detach(&self) -> Result<(), CcError> {
            self.0.lock().unwrap().push("detach");
            Ok(())
        }
    }

    /// M17 WP5 (R-1) — a QUIT ends every session, remote ones included: it
    /// `kill`s them (the remote kill ends the session, or records `end-pending` when it cannot),
    /// never `detach`es them, though they can detach (a detach would leave them running with no
    /// record of the quit).
    #[test]
    fn a_quit_kills_a_detachable_session_never_detaches_it() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut reg = SessionRegistry::new();
        let id = reg.insert({
            let calls = Arc::clone(&calls);
            move |_| Box::new(RecordingDetachable(calls, false))
        });
        assert_eq!(reg.kill_all(), vec![id]);
        assert_eq!(*calls.lock().unwrap(), ["kill"]);
        // A kill that FAILS is not rescued by a detach either, and is not reported as killed.
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut reg = SessionRegistry::new();
        reg.insert({
            let calls = Arc::clone(&calls);
            move |_| Box::new(RecordingDetachable(calls, true))
        });
        assert!(reg.kill_all().is_empty());
        assert_eq!(*calls.lock().unwrap(), ["kill"]);
    }

    #[test]
    fn a_detachable_session_is_taken_out_for_its_detach() {
        let mut reg = SessionRegistry::new();
        let id = reg.insert(|_| Box::new(DetachableFake));
        assert!(reg.take_detachable(&id).is_ok());
        assert!(
            !reg.sessions.contains_key(&id),
            "the pane's unmount cc_kill finds nothing"
        );
    }

    /// M17 WP5 caller guard: `cc_detach` takes the session out through `take_detachable` (never
    /// `take`), runs `detach` (never `kill`) on a worker thread, and is registered.
    #[test]
    fn cc_detach_takes_a_detachable_session_and_detaches_it_on_a_worker() {
        let src = include_str!("commands.rs");
        let production = crate::test_support::production_text(src);
        let start = production
            .find("pub fn cc_detach(")
            .expect("cc_detach moved; re-scope this guard");
        let body = &production[start..];
        let body = &body[..body.find("\n}\n").expect("terminates")];
        let dense: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .flat_map(|l| l.chars().filter(|c| !c.is_whitespace()))
            .collect();
        let taken = dense
            .find("reg.take_detachable(&session_id)")
            .expect("takes only a detachable session");
        let worker = dense.find("std::thread::spawn(move||{").expect("a worker");
        let detach = dense.find("session.detach()").expect("detaches");
        assert!(taken < worker && worker < detach, "{dense}");
        for wrong in ["reg.take(", ".kill(", "end_session", "record_state"] {
            assert!(!dense.contains(wrong), "`{wrong}` in cc_detach: {dense}");
        }
        assert!(include_str!("../lib.rs").contains("cc_session::commands::cc_detach,"));
    }

    #[test]
    fn mints_monotonic_cc_ids() {
        let (_reg, _killed, ids) = reg_with_fakes(3);
        assert_eq!(ids, vec!["cc-1", "cc-2", "cc-3"]);
    }

    #[test]
    fn input_and_resize_reach_known_session() {
        let (reg, _killed, ids) = reg_with_fakes(1);
        assert!(reg.input(&ids[0], b"hi").is_ok());
        assert!(reg.resize(&ids[0], 100, 30).is_ok());
    }

    #[test]
    fn unknown_session_is_an_error() {
        let (mut reg, _killed, _ids) = reg_with_fakes(0);
        assert!(matches!(
            reg.input("cc-999", b"x"),
            Err(CcError::UnknownSession(_))
        ));
        assert!(matches!(
            reg.resize("cc-999", 80, 24),
            Err(CcError::UnknownSession(_))
        ));
        assert!(matches!(
            reg.take("cc-999"),
            Err(CcError::UnknownSession(_))
        ));
    }

    /// paydown-2026-11-27 WP8 — Detach's "already gone, so closing is safe" rule is a substring
    /// match on this error's text (`detachWorkspace.ts` → `NO_SUCH_SESSION`). Rewording the
    /// `#[error]` text away from it would turn a benign Detach into a kept tile plus an error
    /// toast, with no type error anywhere, so both sides are pinned here.
    #[test]
    fn the_unknown_session_text_matches_detachs_ts_mirror() {
        let ts = include_str!("../../../src/state/detachWorkspace.ts");
        let literal = ts
            .split("const NO_SUCH_SESSION = \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("detachWorkspace.ts declares `const NO_SUCH_SESSION = \"…\"`");
        assert!(!literal.is_empty(), "an empty literal would match anything");
        let shown = CcError::UnknownSession("cc-9".into()).to_string();
        assert!(
            shown.starts_with(literal),
            "CcError::UnknownSession displays {shown:?}, which no longer starts with the TS \
             mirror {literal:?}: a Detach of an already-gone session would be refused"
        );
    }

    // ⚠️ `take` (not `kill`) is what `cc_kill` calls — the P1 fix (2026-08-25) moved the
    // blocking teardown to a worker thread, so the registry's job is now ONLY the O(1)
    // removal. These two tests split what `kill_removes_session_and_invokes_kill` used to
    // assert as one thing, because the split is the whole point of the fix:
    //   • `take` REMOVES and hands back ownership, and must NOT kill (that would put the
    //     ~800ms sleep back on the caller's thread — the main thread, for a `#[tauri::command]`).
    //   • the returned session, when killed by the caller, DOES tear down.
    #[test]
    fn take_removes_session_without_killing_it() {
        let (mut reg, killed, ids) = reg_with_fakes(1);
        assert_eq!(reg.len(), 1);
        let session = reg.take(&ids[0]).unwrap();
        assert_eq!(reg.len(), 0, "take must remove from the registry");
        assert_eq!(
            killed.load(Ordering::SeqCst),
            0,
            "take must NOT kill — the caller kills off-thread (P1 2026-08-25)"
        );
        // Taking the same id again is unknown: removal is the commit point.
        assert!(matches!(reg.take(&ids[0]), Err(CcError::UnknownSession(_))));
        // The caller still owns a live session and killing it works.
        session.kill().unwrap();
        assert_eq!(killed.load(Ordering::SeqCst), 1);
    }

    /// **M13.5 WP4 P1.2 — the retained drive mode cannot outlive its session.**
    ///
    /// ⚠️ This is the property the single-map-entry shape exists to make *unrepresentable*
    /// rather than merely tested. With a sibling `HashMap<String, Option<DriveMode>>`, every
    /// removal path (`take`, `kill_all`, the test-only `insert`) would have to remove from both,
    /// and the one that forgot would leave a mode readable for a dead session — a stale,
    /// confident answer. Bundling the value into the entry means removal takes it along by
    /// construction; this test pins that a future refactor cannot quietly reintroduce the split.
    #[test]
    fn the_retained_drive_mode_is_removed_with_its_session() {
        let (mut reg, _killed, ids) = reg_with_fakes(2);

        // A registered session answers (fakes register no mode — the shell-session posture).
        assert_eq!(
            reg.drive_mode(&ids[0]).unwrap(),
            None,
            "a session registered without a mode reports None, not an error"
        );

        // ⚠️ Unknown-id is an ERROR, not Ok(None): "no such session" and "a session running
        // under no mode" are different answers, and collapsing them would let the frontend
        // render a confident readout for a workspace whose session is gone.
        assert!(matches!(
            reg.drive_mode("cc-nonexistent"),
            Err(CcError::UnknownSession(_))
        ));

        // Removal takes the mode with it — no stale read survives the session.
        let session = reg.take(&ids[0]).unwrap();
        assert!(
            matches!(reg.drive_mode(&ids[0]), Err(CcError::UnknownSession(_))),
            "the mode must not be readable for a session that has been taken"
        );
        session.kill().unwrap();

        // And the sibling entry is untouched by that removal.
        assert_eq!(reg.drive_mode(&ids[1]).unwrap(), None);

        // kill_all drains everything, modes included.
        reg.kill_all();
        assert!(matches!(
            reg.drive_mode(&ids[1]),
            Err(CcError::UnknownSession(_))
        ));
    }

    // ⚠️ REGRESSION TEST — P1 close-hang, 2026-08-25 (incident:codify).
    //
    // THE DEFECT: `cc_kill` called a registry method that killed the session INLINE, so
    // `PtyCcSession::kill`'s `thread::sleep` poll loop ran on the caller's thread — and for a
    // synchronous `#[tauri::command]` that caller IS the main thread. A slow-reaping leader
    // therefore froze the whole single-window app (`sample` caught ~977ms of main-thread sleep
    // with the process still alive).
    //
    // ⚠️ WHAT THIS TEST CAN AND CANNOT PROVE. It cannot assert "the main thread is not blocked"
    // — there is no main thread in `cargo test`, and Tauri's dispatch is not in scope here. What
    // it CAN prove is the property the fix actually rests on, and the one whose absence caused
    // the bug: **removing a session from the registry does not pay the teardown's cost.** If a
    // future edit re-inlines the kill (restoring the deleted `SessionRegistry::kill`, or making
    // `take` kill on the way out), this test fails on wall-clock — which is exactly how the
    // regression would return.
    //
    // Modelled on `kill_all_runs_grace_windows_in_parallel_not_serially` above: a fixed fake
    // delay plus a two-sided timing assertion (fast enough to prove decoupling, and a positive
    // control that the sleep really ran).
    #[test]
    fn take_does_not_pay_the_teardown_cost_so_a_slow_kill_cannot_block_the_caller() {
        // A pathological session: 800ms to tear down — the real worst-case window, and the
        // shape that froze the app.
        let slow = Duration::from_millis(800);
        let (mut reg, killed, ids) = reg_with_delayed_fakes(1, slow);

        // The registry-side operation the command performs inline.
        let start = Instant::now();
        let session = reg.take(&ids[0]).expect("session present");
        let take_elapsed = start.elapsed();

        // Removal is O(1) and must NOT have run the teardown.
        assert_eq!(reg.len(), 0, "take must remove the session");
        assert_eq!(
            killed.load(Ordering::SeqCst),
            0,
            "take must not kill — a killing take would put the sleep back on the caller"
        );
        assert!(
            take_elapsed < Duration::from_millis(100),
            "take() took {take_elapsed:?} for a session whose kill() sleeps {slow:?} — it must \
             be O(1) and NOT pay the teardown cost. A killing take re-freezes the main thread \
             (P1 2026-08-25)."
        );

        // And the teardown still happens when the (off-thread) owner runs it — the work is
        // deferred, never dropped. Positive control: the sleep genuinely runs, so the sub-100ms
        // assertion above is meaningful rather than measuring a no-op fake.
        let worker = thread::spawn(move || {
            let t = Instant::now();
            session.kill().expect("kill succeeds");
            t.elapsed()
        });
        let kill_elapsed = worker.join().expect("worker did not panic");
        assert_eq!(
            killed.load(Ordering::SeqCst),
            1,
            "the taken session must still be tearable down by its new owner"
        );
        assert!(
            kill_elapsed >= slow,
            "kill() returned in {kill_elapsed:?}, faster than its own {slow:?} delay — the fake's \
             sleep did not run, so the timing assertion above proves nothing."
        );
    }

    #[test]
    fn kill_all_drains_every_session() {
        let (mut reg, killed, ids) = reg_with_fakes(4);
        assert_eq!(reg.len(), 4);
        let killed_ids = reg.kill_all();
        assert_eq!(killed_ids.len(), 4);
        assert_eq!(reg.len(), 0);
        assert_eq!(killed.load(Ordering::SeqCst), 4);
        // M9 WP6.5 id-fidelity: the returned ids must be EXACTLY the inserted set — the
        // WorkspaceClose markers on app-quit are keyed on these ids, so a regression that
        // kept the count but returned wrong/empty ids would silently misattribute (or
        // drop) markers. A count check alone would miss it.
        use std::collections::BTreeSet;
        let got: BTreeSet<&str> = killed_ids.iter().map(String::as_str).collect();
        let want: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        assert_eq!(
            got, want,
            "kill_all must return exactly the killed session ids"
        );
    }

    #[test]
    fn kill_all_runs_grace_windows_in_parallel_not_serially() {
        // The M4 WP2 fix: each session's kill() blocks a grace window; at N>1 the
        // windows must OVERLAP (~one window total), not serialize to N× the window.
        // 4 sessions × 200ms each: serial would be ~800ms; parallel is ~200ms. Assert
        // the total is comfortably under the serial sum (< 500ms leaves wide margin for
        // thread spawn/join overhead while still proving overlap, not 4× serialization).
        let per_session = Duration::from_millis(200);
        let (mut reg, killed, _ids) = reg_with_delayed_fakes(4, per_session);
        assert_eq!(reg.len(), 4);

        let start = Instant::now();
        let killed_ids = reg.kill_all();
        let elapsed = start.elapsed();

        // All four were killed and drained...
        assert_eq!(killed_ids.len(), 4);
        assert_eq!(reg.len(), 0);
        assert_eq!(killed.load(Ordering::SeqCst), 4);
        // ...and the wall-clock proves the windows overlapped (parallel), not summed.
        assert!(
            elapsed < Duration::from_millis(500),
            "kill_all took {elapsed:?} for 4×200ms sessions — expected ~200ms (parallel), \
             not ~800ms (serial). The grace windows are not overlapping."
        );
        // Sanity: it did at least take roughly one grace window (the sleeps ran).
        assert!(
            elapsed >= per_session,
            "kill_all returned in {elapsed:?}, faster than a single 200ms grace window — \
             the kill() sleeps did not actually run."
        );
    }

    #[test]
    fn kill_all_is_best_effort_a_failing_kill_does_not_block_or_count() {
        // Best-effort under the parallel refactor: register 3 succeeding fakes + 1 that
        // fails its kill(). All 4 must be DRAINED from the registry, the 3 successes must
        // run (and the failing one's thread must not deadlock the join), and the returned
        // count reflects ONLY the successes (the `filter(|&ok| ok)` branch).
        let killed = Arc::new(AtomicUsize::new(0));
        let mut reg = SessionRegistry::new();
        for _ in 0..3 {
            let killed = killed.clone();
            reg.insert(move |_id| {
                Box::new(FakeSession {
                    killed,
                    kill_delay: Duration::from_millis(0),
                })
            });
        }
        reg.insert(|_id| Box::new(FailingSession));
        assert_eq!(reg.len(), 4);

        let killed_ids = reg.kill_all();

        // The failing session is NOT reported as terminated...
        assert_eq!(killed_ids.len(), 3);
        // ...but every session (incl. the failing one) is drained from the registry...
        assert_eq!(reg.len(), 0);
        // ...and the 3 successes all ran (the failing one didn't short-circuit them).
        assert_eq!(killed.load(Ordering::SeqCst), 3);
    }

    // --- M10.5 WP3: the kill SEQUENCE (pure policy, no real PTY / wall-clock) ---

    #[test]
    fn kill_sequence_is_clean_exit_then_sighup_group_then_sigkill_group_then_reap() {
        // The load-bearing assertion for WP3: the kill sequence tries a clean exit FIRST,
        // then escalates SIGHUP-to-the-GROUP (which saves an interactive shell's history +
        // reaps subagents — SIGTERM/SIGKILL would lose history), grants a grace, then
        // SIGKILL-to-the-GROUP, then reaps the leader. Order + step kinds are the policy;
        // the executor in `PtyCcSession::kill()` walks exactly this.
        let steps = kill_steps(DEFAULT_KILL_TIMING);
        assert_eq!(
            steps,
            [
                KillStep::CleanExitAttempt(DEFAULT_KILL_TIMING.exit_poll),
                KillStep::HupGroupThenGrace(DEFAULT_KILL_TIMING.hup_grace),
                KillStep::KillGroup,
                KillStep::ReapLeader,
            ]
        );
    }

    #[test]
    fn kill_timing_shortened_exit_poll_and_bounded_forced_path() {
        // Regression guard for the reproduced ~5s hang: the clean-exit poll must NOT be the
        // old 3s (a busy session never reads `exit_command`, so that was pure latency on
        // every close). 500ms + a 300ms SIGHUP grace bounds the forced path to ≤~800ms —
        // under the ≤~1s acceptance target. If someone bumps these back up, this fails.
        assert_eq!(DEFAULT_KILL_TIMING.exit_poll, Duration::from_millis(500));
        assert_eq!(DEFAULT_KILL_TIMING.hup_grace, Duration::from_millis(300));
        assert!(
            DEFAULT_KILL_TIMING.exit_poll < Duration::from_secs(3),
            "exit poll must be shorter than the pre-WP3 3s grace"
        );
        let forced_path = DEFAULT_KILL_TIMING.exit_poll + DEFAULT_KILL_TIMING.hup_grace;
        assert!(
            forced_path <= Duration::from_millis(1000),
            "forced kill path must stay within ~1s (got {forced_path:?})"
        );
    }

    #[test]
    fn sighup_is_the_first_escalation_signal_not_sigterm() {
        // Pin the SIGNAL choice: the first escalation after the clean-exit attempt is
        // SIGHUP (which lets zsh/bash persist history on exit), NOT SIGTERM (which does
        // not). This is the single decision that fixes the lost-shell-history defect; a
        // regression to SIGTERM would compile fine but silently re-break history, so this
        // asserts it directly at the policy level.
        let steps = kill_steps(DEFAULT_KILL_TIMING);
        assert!(
            matches!(steps[1], KillStep::HupGroupThenGrace(_)),
            "first escalation must be SIGHUP-to-group, got {:?}",
            steps[1]
        );
    }

    // --- M17 WP3: the remote spawn ---

    /// The production body of `SessionRegistry::spawn`, comment-stripped (the same extraction
    /// `profile_spawn_caller_orders_its_profile_decisions` uses).
    fn registry_spawn_code() -> String {
        let src = include_str!("mod.rs");
        let production = crate::test_support::production_text(src);
        let start = production
            .find("    pub fn spawn(\n        &mut self,")
            .expect("SessionRegistry::spawn moved; re-scope this guard");
        let body = &production[start..];
        let body = &body[..body.find("\n    pub fn spawn_shell(").unwrap()];
        body.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn remote_spawn_caller_admits_first_and_never_continues_from_local_transcripts() {
        let code = registry_spawn_code();
        let at = |n: &str| code.find(n).unwrap_or_else(|| panic!("`{n}` not in spawn"));
        // A refused ninth session spends nothing: the cap runs before the profile and the flag.
        assert!(at("self.admit_remote(") < at("resolve_spawn_profile("));
        assert!(at("self.admit_remote(") < at("consume_and_persist("));
        // The transcript answer comes from `has_transcript_to_continue`, given the link's answer
        // (`a_remote_transcript_answer_is_final_and_reads_no_local_disk` drives the rule itself).
        let dense = crate::test_support::dense(&code);
        assert!(
            dense.contains("letremote_transcript=remote.map(|r|r.has_transcript);")
                && dense.contains(
                    "letresume=resolve_agent_resume(cli.resume,resume,||{has_transcript_to_continue(remote_transcript,profile.as_ref().map(|p|p.dir.as_path()),home.as_deref(),Path::new(project_path),)},"
                ),
            "spawn must ask the transcript guard with the remote's own answer: {code}"
        );
        // The dispatch on the target lives HERE (paydown-2026-11-27 WP9): a remote target reaches
        // the remote constructor, a local one the PTY's.
        assert!(
            dense.contains("matchtarget{SpawnTarget::Local=>{PtyCcSession::spawn(")
                && dense.contains("SpawnTarget::Remote(r)=>{RemoteCcSession::spawn_cc("),
            "each target must reach its own constructor: {code}"
        );
        // The session registers its remote handle, which the per-host cap reads the host from.
        assert!(
            dense.contains("letremote_handle=remote.map(RemoteSpawn::exit_handle);")
                && dense.contains("remote:remote_handle,"),
            "the registered session must carry its remote handle: {code}"
        );
    }

    #[test]
    fn a_remote_transcript_answer_is_final_and_reads_no_local_disk() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = Path::new("/p/proj");
        let seed = |root: &Path| {
            let dir = crate::transcript::transcript_dir_for(root, project);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("s1.jsonl"), "{}\n").unwrap();
        };
        let home = tmp.path().join("home");
        let empty = tmp.path().join("empty");
        let profile = tmp.path().join("profile");
        seed(&crate::transcript::default_config_root(&home));
        let ask = |remote, profile: Option<&Path>, home: Option<&Path>| {
            has_transcript_to_continue(remote, profile, home, project)
        };
        // Local: the default root under the home decides.
        assert!(ask(None, None, Some(&home)));
        assert!(!ask(None, None, Some(&empty)));
        // A profile's own root decides, whatever the default one holds.
        assert!(!ask(None, Some(&profile), Some(&home)));
        seed(&profile);
        assert!(ask(None, Some(&profile), Some(&empty)));
        // No root to look under keeps the arm.
        assert!(ask(None, None, None));
        // Remote: its answer wins over a local disk that says the opposite.
        assert!(!ask(Some(false), None, Some(&home)));
        assert!(ask(Some(true), None, Some(&empty)));
    }

    /// The picker's label and the click agree on "this agent has something to resume": both go
    /// through [`resume_target`]. Driven over real stores for every agent, with and without an
    /// exact conversation key, so changing either side alone goes red.
    #[test]
    fn the_continue_label_agrees_with_what_the_spawn_resumes() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let mut resumed = Vec::new();
        for agent in Agent::ALL {
            for with_key in [false, true] {
                let case = root.join(format!("{}-{with_key}", agent.as_wire()));
                let (data, home, project) = (case.join("d"), case.join("h"), case.join("p"));
                for dir in [&data, &home, &project] {
                    std::fs::create_dir_all(dir).unwrap();
                }
                crate::config_store::add_or_touch(&data, project.clone(), 1).unwrap();
                crate::config_store::set_project_agent(&data, &project, agent).unwrap();
                crate::session_state::set_and_persist(&data, project.to_str().unwrap());
                if let (
                    true,
                    ResumeFlag::ConversationId {
                        cache_from_home, ..
                    },
                ) = (with_key, agent.cli().resume)
                {
                    let cache = home.join(cache_from_home);
                    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
                    std::fs::write(&cache, format!(r#"{{"{}": "c1"}}"#, project.display()))
                        .unwrap();
                }
                let label = crate::announce::announce_actions(&data, Some(&home), true, &|_| {
                    crate::remote_substrate::HostSubstrate::Unknown
                })
                .into_values()
                .next();
                let spawn = resolve_agent_resume(
                    agent.cli().resume,
                    ResumeArm::Continue,
                    || true,
                    || agent_conversation_id(agent, &home, &project),
                );
                assert_eq!(
                    label.as_deref() == Some(crate::announce::ACTION_CONTINUE),
                    spawn != ResumeArg::Fresh,
                    "{agent:?} with_key={with_key}: label {label:?}, spawn {spawn:?}"
                );
                resumed.push((agent, with_key, spawn != ResumeArg::Fresh));
            }
        }
        // Non-vacuity: both outcomes occurred, where the rule says they do.
        assert_eq!(
            resumed,
            [
                (Agent::Claude, false, true),
                (Agent::Claude, true, true),
                (Agent::Agy, false, false),
                (Agent::Agy, true, true),
            ]
        );
    }

    #[test]
    fn a_ninth_remote_session_on_one_host_is_refused_in_plain_words() {
        assert_eq!(remote_cap_refusal("me@mini", 7), None);
        let msg = remote_cap_refusal("me@mini", 8).expect("refused at 8");
        assert!(
            msg.contains("me@mini already has 8 open workspaces"),
            "{msg}"
        );

        let mut reg = SessionRegistry::new();
        for _ in 0..remote::MAX_REMOTE_SESSIONS_PER_HOST {
            reg.insert_remote("me@mini", |_| Box::new(FailingSession));
        }
        // Other hosts and local sessions do not count against it.
        reg.insert_remote("me@other", |_| Box::new(FailingSession));
        reg.insert(|_| Box::new(FailingSession));
        assert_eq!(reg.remote_count("me@mini"), 8);
        assert!(
            matches!(reg.admit_remote("me@mini"), Err(CcError::Spawn(m)) if m.contains("8 open"))
        );
        assert!(reg.admit_remote("me@other").is_ok());
    }

    #[test]
    fn the_remote_terminal_argv_is_ssh_over_the_master_into_tmux_with_no_expansion() {
        let argv = remote::remote_terminal_argv(
            Path::new("/AD/ssh/abcd1234"),
            "me@mini-host",
            "/Users/me",
            "com.claudesk.app.dev",
            "cd-12345678",
            "/Users/me/proj",
            Some("autopilot"),
            &claude_argv(
                Some(CcPermissionMode::BypassPermissions),
                None,
                ResumeArm::Fresh,
            ),
        );
        assert_eq!(
            argv[..12],
            [
                "/usr/bin/ssh",
                "-S",
                "/AD/ssh/abcd1234",
                "-o",
                "ControlMaster=no",
                "-o",
                "ProxyCommand=/usr/bin/false",
                "-o",
                "BatchMode=yes",
                "-tt",
                "--",
                "me@mini-host"
            ]
        );
        assert_eq!(argv.len(), 13);
        let cmd = &argv[12];
        assert!(cmd.starts_with("zsh -lc '"), "{cmd}");
        for needle in [
            "tmux -L",
            "claudesk-dev",
            "/Users/me/.claudesk/com.claudesk.app.dev/tmux.conf",
            "has-session -t ",
            "new -s",
            "cd-12345678",
            "set-option -q ",
            "@cd_mode",
            "/Users/me/proj",
            "/Users/me/.claudesk/com.claudesk.app.dev/cc-launch",
            "CLAUDESK_DRIVE_MODE=autopilot",
        ] {
            assert!(cmd.contains(needle), "{needle} missing from {cmd}");
        }
        // Option (b): the token, `$(…)`, `~` and `claude` itself never appear in the string.
        for absent in ["cc-oauth-token", "$(", "~", " claude "] {
            assert!(!cmd.contains(absent), "{absent:?} in {cmd}");
        }
    }

    #[test]
    fn the_remote_terminal_command_carries_hostile_values_as_data_through_every_shell() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::TempDir::new().unwrap();
        let home = dir.path().to_str().unwrap().to_string();
        let canary = dir.path().join("CANARY");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        // A fake tmux: no session exists (`has-session` fails); for the start, report each argument
        // NUL-terminated (values may hold newlines), then run the inner command (the argument
        // before tmux's `;` separator) the way tmux does, through a shell.
        let tmux = bin.join("tmux");
        std::fs::write(
            &tmux,
            "#!/bin/sh\ncase \" $* \" in *\" has-session \"*) exit 1;; esac\n\
             for a in \"$@\"; do printf 'TMUX=%s\\0' \"$a\"; done\n\
             inner=\"\"; prev=\"\"; for a in \"$@\"; do [ \"$a\" = \";\" ] && inner=\"$prev\"; prev=\"$a\"; done\n\
             exec /bin/sh -c \"$inner\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&tmux, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A fake launcher where the real one is deployed.
        let state = dir.path().join(".claudesk/com.claudesk.app.dev");
        std::fs::create_dir_all(&state).unwrap();
        let launcher = state.join("cc-launch");
        std::fs::write(
            &launcher,
            "#!/bin/sh\nprintf 'MODE=%s\\0' \"${CLAUDESK_DRIVE_MODE-unset}\"\n\
             for a in \"$@\"; do printf 'ARG=%s\\0' \"$a\"; done\n",
        )
        .unwrap();
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
        let conf = format!("{home}/.claudesk/com.claudesk.app.dev/tmux.conf");

        let touch = format!("touch {}", canary.display());
        // The shared hostile set, plus values that would touch the canary if they executed.
        let mut values: Vec<String> = crate::remote_cmd::tests::HOSTILE
            .iter()
            .map(|v| v.to_string())
            .collect();
        values.push(format!("/tmp/it's $({touch}) `{touch}` a\"b"));
        values.push(format!("x'; {touch}; echo '"));
        values.push(format!("--model=$({touch})'\"`"));
        for v in &values {
            // The same value as the path, the drive mode AND a CC argument at once.
            let cc_argv = vec!["claude".to_string(), v.clone(), String::new()];
            let argv = remote::remote_terminal_argv(
                Path::new("/AD/ssh/x"),
                "me@h",
                &home,
                "com.claudesk.app.dev",
                "cd-00000000",
                v,
                Some(v),
                &cc_argv,
            );
            // The remote login shell runs the command; `zsh -lc` becomes `zsh -fc` so no rc file
            // resets PATH (the quoting is the same).
            let cmd = argv
                .last()
                .unwrap()
                .replacen("zsh -lc ", "/bin/zsh -fc ", 1);
            let out = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(&cmd)
                .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
                .env("HOME", &home)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{v:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout = String::from_utf8(out.stdout).unwrap();
            let fields: Vec<&str> = stdout.split('\0').filter(|f| !f.is_empty()).collect();
            let got_tmux: Vec<&str> = fields
                .iter()
                .filter_map(|l| l.strip_prefix("TMUX="))
                .collect();
            let want_head = [
                "-L",
                "claudesk-dev",
                "-f",
                conf.as_str(),
                "new",
                "-s",
                "cd-00000000",
                "-c",
                v.as_str(),
            ];
            assert_eq!(got_tmux[..9], want_head, "{v:?}");
            // ...then the inner command, then the stored mode, the value as data.
            let want_tail = [";", "set-option", "-q", "@cd_mode", v.as_str()];
            assert_eq!(got_tmux[got_tmux.len() - 5..], want_tail, "{v:?}");
            assert_eq!(got_tmux.len(), 15, "{v:?}: {got_tmux:?}");
            let modes: Vec<&str> = fields
                .iter()
                .filter_map(|l| l.strip_prefix("MODE="))
                .collect();
            assert_eq!(modes, [v.as_str()], "{v:?}");
            let args: Vec<&str> = fields
                .iter()
                .filter_map(|l| l.strip_prefix("ARG="))
                .collect();
            assert_eq!(args, [v.as_str(), ""], "{v:?}");
            assert!(!canary.exists(), "{v:?} executed");
        }
    }

    #[test]
    fn kill_cancels_a_remote_panes_copy_mode_before_it_types_exit() {
        // M17 WP3 (R-1; SURFACE-2026-11-14-REMOTE-CLOSE-SWALLOWED-IN-COPY-MODE): typed into a
        // scrolled-up tmux pane, `/exit` is swallowed and the remote session keeps running
        // (reproduced live at WP3 Phase 3 verify-self). A SOURCE-order question, since `kill()`
        // needs a real PTY: in the production `kill`, comment-stripped, the cancel comes before the
        // exit command is sent, inside the clean-exit step.
        let src = include_str!("mod.rs");
        let production = crate::test_support::production_text(src);
        let start = production
            // M17 WP5: the walk moved into `run_teardown` (shared by `kill` and Detach's
            // `hang_up`); `kill` runs it with `kill_steps`, whose clean-exit step is this one.
            .find("    fn run_teardown(&self, steps: &[KillStep]) -> Result<(), CcError> {\n        // SIGHUP-first")
            .expect("PtyCcSession::run_teardown moved; re-scope this guard");
        let body = &production[start..];
        let body = &body[..body.find("\n    }\n").expect("kill terminates")];
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let at = |n: &str| code.find(n).unwrap_or_else(|| panic!("`{n}` not in kill"));
        let step = at("KillStep::CleanExitAttempt(");
        let cancel = at("remote.cancel_before_exit()");
        let exit = at("slash_command_bytes(self.exit_command)");
        assert!(
            step < cancel && cancel < exit,
            "cancel must run in the clean-exit step, before /exit"
        );
        assert!(code.contains("if let Some(remote) = &self.remote_exit {"));
    }

    /// M17 WP5 AC-6 — the unclean flag across a PASSIVE drop, end to end through the real
    /// stores and the real deciders: the spawn's writes (flag default-set, record `running`), a
    /// drop that writes nothing (`remote::tests::a_drop_records_nothing_the_session_is_still_running`
    /// pins the session side; a killed Claudesk runs nothing at all), then the reopen:
    /// - the session still live → reconnect, and the spawn's resume arm never spends the flag;
    /// - the session since dead → a start carrying the flag, and the `fire` spawn spends it
    ///   exactly as a local resume does (`--continue`).
    #[test]
    fn a_passive_drop_keeps_the_flag_so_the_reopen_reconnects_or_continues() {
        use crate::remote_cmd::OPEN_SENTINEL as S;
        use crate::remote_link::commands::{decide_open, OpenCheck, StartSignals};
        use crate::remote_record::SessionRecordState;
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path();
        let key = "ssh://me@mini-host/Users/me/p";
        let target = crate::remote_cmd::ValidTarget::new("me@mini-host", "/Users/me/p").unwrap();
        // The spawn's own writes.
        assert!(should_set_unclean_flag(true, false, Some(dir)));
        assert!(crate::session_state::set_and_persist(dir, key));
        assert!(record_remote_spawn(
            Some(dir),
            key,
            true,
            Some(RemoteOpen::Start),
            &cc_spawn_env(Some(crate::config_store::DriveMode::Autopilot), true)
        ));
        let flag = || crate::session_state::is_unclean_keyed(&crate::session_state::read(dir), key);
        let reopen = |live: bool| {
            let out = format!(
                "{S}dir:yes\n{S}live:{}\n{S}mode:autopilot\n{S}real:/Users/me/p\n",
                if live { "yes" } else { "no" }
            );
            let record = crate::remote_record::get(dir, key).map(|r| r.state);
            assert_eq!(
                record,
                Some(SessionRecordState::Running),
                "a drop left the record"
            );
            decide_open(Ok(out), record, flag(), &target).check
        };
        let consume = || crate::session_state::consume_and_persist(dir, key);

        // Still live: reconnect, and the reconnect door never spends the flag.
        assert_eq!(
            reopen(true),
            OpenCheck::Reconnect {
                mode: Some(crate::config_store::DriveMode::Autopilot)
            }
        );
        assert_eq!(
            resolve_resume_arm(OpenIntent::Reconnect, consume),
            ResumeArm::Fresh
        );
        assert!(flag(), "AC-6.2: a reconnect does not consume the flag");

        // Since dead: a start that carries the flag, spent by the `fire` spawn as locally.
        assert_eq!(
            reopen(false),
            OpenCheck::Start(StartSignals {
                unclean_flag: true,
                session_md: false,
                trusted: false,
                bypass_accepted: false,
                host_substrate: None,
            })
        );
        assert_eq!(
            resolve_resume_arm(OpenIntent::Fire, consume),
            ResumeArm::Continue
        );
        assert!(
            !flag(),
            "AC-6.2: a resume consumes the flag exactly as locally"
        );
    }

    /// M17 WP4 caller guard (the respawn race): the remote spawn waits for a close of the same
    /// tmux session before it reaches the link or the tmux `new -A`. The machines
    /// (`wait_not_closing`, `tmux_end_session_script`) are tested on their own; this pins that
    /// their callers use them, in order (`[[extracted-machine-needs-a-live-caller-guard]]`).
    #[test]
    fn a_remote_close_ends_its_session_and_a_respawn_waits_for_it() {
        let flat = |src: &str, sig: &str| -> String {
            let production = crate::test_support::production_text(src);
            let start = production
                .find(sig)
                .unwrap_or_else(|| panic!("{sig} moved; re-scope this guard"));
            let body = &production[start..];
            // Each body runs to its top-level `}`: the whole impl, and the whole command.
            let end = body.find("\n}\n").expect("terminates");
            body[..end]
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ")
        };
        // The close half (begin_close < terminal kill < end_session) is now DRIVEN by
        // `remote::tests::a_close_marks_itself_kills_the_terminal_then_ends_the_remote_session`.
        let spawn = flat(include_str!("commands.rs"), "pub async fn cc_spawn_remote(");
        // M17 WP4 (pulled from 5.2) + WP5 AC-8.2: everything the spawn asks the remote (physical
        // path, `--continue` transcript answer, a reconnect's mode) is ONE exec, before the
        // session registry lock, and its answers travel in `RemoteSpawn`. The exec's own facts are
        // tested in `remote_cmd` (`the_remote_slug_is_slug_of_physical_for_the_physical_path`).
        // Compared whitespace-free, so a `cargo fmt` reflow cannot break (or satisfy) it.
        let dense: String = spawn.chars().filter(|c| !c.is_whitespace()).collect();
        let at = |n: &str| {
            dense
                .find(n)
                .unwrap_or_else(|| panic!("`{n}` not in cc_spawn_remote: {dense}"))
        };
        assert_eq!(
            dense.matches(".exec(").count(),
            1,
            "AC-8.2: the spawn asks the remote in ONE exec: {dense}"
        );
        // An ALLOW-LIST of the spawn's `links.` calls, so a second remote call under any other
        // method name fails too (counting `.exec(` alone let `close_exec(` through, P2 re-verify).
        let links_calls: Vec<&str> = dense
            .match_indices("links.")
            .filter(|(i, _)| !dense[..*i].ends_with('_'))
            .filter_map(|(i, m)| {
                let rest = &dense[i + m.len()..];
                let n = rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                rest[n..].starts_with('(').then(|| &rest[..n])
            })
            .collect();
        assert_eq!(
            links_calls,
            ["wait_not_closing", "ensure_and_hold", "exec", "identifier"],
            "{dense}"
        );
        // The command's whole REACH, closed by class (`remote_link::commands::
        // assert_remote_reach_is_closed`): module items, ssh entry points, panics, and every
        // use of the registry.
        crate::remote_link::commands::assert_remote_reach_is_closed(
            &dense,
            &[
                "crate::remote_cmd::parse_spawn_facts",
                "crate::remote_cmd::spawn_facts_command",
                "crate::remote_cmd::tmux_server",
                "crate::remote_cmd::tmux_session",
                "crate::remote_link::EXEC_TIMEOUT_MS",
                "crate::remote_link::commands::SharedLinks",
                "crate::remote_link::commands::target_for",
                "super::RemoteOpen::Attach",
                "super::RemoteOpen::Start",
                "super::RemoteSpawn",
                "super::SpawnTarget::Remote",
            ],
            &[
                "letlinks=app",
                // The error text, not a use: `.ok_or("remote links are unavailable…")`.
                "remotelinksareunavailable",
                "links.wait_not_closing(",
                "links.ensure_and_hold(",
                "links.exec(",
                "links.identifier(",
                "RemoteSpawn{links,",
            ],
        );
        assert_eq!(
            dense.matches("SharedLinks").count(),
            1,
            "one registry handle: {dense}"
        );
        // ...and DOWNSTREAM: the registry travels on in `RemoteSpawn`, through
        // `SessionRegistry::spawn`, the session dispatcher and `RemoteCcSession::spawn`, none of
        // which may ask the remote anything (an exec there would also run under the session
        // registry lock; a live re-verify found this route). Their remote I/O is the terminal itself.
        let fn_at = |src: &str, at: &str| -> String {
            // Cut at the TEST MODULE, not the first `#[cfg(test)]`: `mod.rs` has test-only
            // methods above `SessionRegistry::spawn`.
            let production = crate::test_support::production_text(src);
            let start = production
                .find(at)
                .unwrap_or_else(|| panic!("`{at}` moved; re-scope this guard"));
            let body = &production[start..];
            let end = body.find("\n    }\n").expect("terminates");
            body[..end]
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .flat_map(|l| l.chars().filter(|c| !c.is_whitespace()))
                .collect()
        };
        for (name, body) in [
            (
                "SessionRegistry::spawn",
                fn_at(
                    include_str!("mod.rs"),
                    "    pub fn spawn(\n        &mut self,",
                ),
            ),
            (
                "the remote spawn arm",
                fn_at(include_str!("remote.rs"), "    pub(super) fn spawn_cc("),
            ),
            (
                "RemoteCcSession::spawn",
                fn_at(include_str!("remote.rs"), "    pub(super) fn spawn("),
            ),
        ] {
            assert!(body.len() > 100, "{name}: the scan found its body: {body}");
            for banned in [
                ".exec(",
                "run_preflight",
                "SshExec",
                "exec_argv",
                "run_captured",
                "install_remote_hook",
                "cancel_copy_mode(",
                "prepare_inject(",
                "end_session(",
            ] {
                assert!(!body.contains(banned), "`{banned}` in {name}: {body}");
            }
        }
        let asked = at("&crate::remote_cmd::spawn_facts_command(crate::remote_cmd::tmux_server(links.identifier()),&session,target.path(),reconnect,)");
        let parsed = at("crate::remote_cmd::parse_spawn_facts(");
        let locked = at("registry.lock()");
        assert!(parsed < asked && asked < locked);
        at("lethas_transcript=facts.has_transcript;");
        at("letopen=ifreconnect{super::RemoteOpen::Attach(facts.mode)}else{super::RemoteOpen::Start};");
        at("local_cwd,has_transcript,open,");
        // AC-3.3 (verify-codify): the resolved physical path is recorded as the row's alias in the
        // status registry, so its events resolve. The registry test proves the alias works; this
        // pins that the spawn records it, from the same exec.
        // paydown-2026-11-27 WP10: UNCONDITIONALLY, so a spawn with no alias clears the old one.
        assert!(
            !dense.contains("ifletSome(real)=&facts.real_alias"),
            "the alias is recorded whether or not the spawn found one"
        );
        let record = at("reg.set_remote_realpath(&project_path,facts.real_alias.clone());");
        assert!(asked < record && record < locked);
        let wait = spawn
            .find("if !links.wait_not_closing(&session, REMOTE_CLOSE_WAIT) { return Err(")
            .expect("waits for the close, and refuses the spawn if it does not end");
        let hold = spawn
            .find("links.ensure_and_hold(&target)")
            .expect("takes the link");
        let new = spawn.find("reg.spawn(").expect("spawns");
        assert!(wait < hold && hold < new, "{spawn}");
    }
}
