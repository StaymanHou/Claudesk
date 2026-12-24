//! Tauri command wrappers over the [`super::SessionRegistry`].
//!
//! Thin, mirroring `config_store/commands.rs`: lock the managed registry, delegate to
//! the pure-ish registry methods, and map [`CcError`](super::CcError) → `String` so
//! errors cross the IPC boundary (Tauri requires command errors to be `Serialize`).
//!
//! Input bytes cross the boundary as **base64 strings** (the same encoding the
//! `cc-output-<sid>` event uses) — xterm `onData` data is base64-encoded on the
//! frontend and decoded here, so arbitrary control bytes survive the JSON hop.

use std::sync::Mutex;

use base64::Engine as _;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{CcPermissionMode, OpenIntent, SessionRegistry};

type Registry = Mutex<SessionRegistry>;

/// The Tauri event name broadcast when the CC permission mode changes. The View-menu's
/// mode `CheckMenuItem`s (re-checked in `lib.rs`) + the picker dropdown + App.tsx's mode
/// ref listen for it so every affordance reflects the persisted value (the single source
/// of truth). Mirrors `pip::commands::PIP_MODE_EVENT`.
pub const CC_PERMISSION_MODE_EVENT: &str = "cc-permission-mode";

use crate::config_store::commands::resolve_data_dir;

/// Read the persisted CC permission mode (default [`CcPermissionMode::Default`]). The
/// picker dropdown + App.tsx mode ref + the View-menu mode items seed from this on mount.
#[tauri::command]
pub fn cc_get_permission_mode(app: AppHandle) -> Result<CcPermissionMode, String> {
    let dir = resolve_data_dir(&app)?;
    crate::config_store::settings::read_cc_permission_mode(&dir).map_err(|e| e.to_string())
}

/// Set the CC permission mode (the friend-requested dropdown). Persists it + broadcasts
/// `cc-permission-mode` so the View-menu items + picker dropdown re-render. The mode is an
/// argv chosen once per CC process, so this takes effect on the NEXT `cc_spawn`, not any
/// already-running session. Mirrors `pip::commands::pip_set_mode` (minus the panel
/// side-effect — there is none).
#[tauri::command]
pub fn cc_set_permission_mode(app: AppHandle, mode: CcPermissionMode) -> Result<(), String> {
    let dir = resolve_data_dir(&app)?;
    crate::config_store::settings::write_cc_permission_mode(&dir, mode)
        .map_err(|e| e.to_string())?;
    // Broadcast so the View-menu CheckMenuItems (and the picker dropdown) re-render.
    let _ = app.emit(CC_PERMISSION_MODE_EVENT, mode);
    Ok(())
}

/// Resolve the optional wire `intent` into the enum [`SessionRegistry::spawn`] requires.
///
/// ⚠️ **Extracted as a named function so the translation is testable as a VALUE.** The inline
/// `intent.unwrap_or_default()` it replaces could only be asserted by unwrapping a literal in the
/// test — which clippy correctly flags as `unnecessary_literal_unwrap`, because such a test
/// exercises the literal rather than the code. That is the same vacuity this phase already had to
/// fix once in TypeScript (`expect(null).toBeNull()`), and clippy caught this instance.
///
/// An absent value means **Fire**, preserving every pre-M12 caller's behavior; see
/// [`OpenIntent::default`] for why the opposite default would be a silent feature-killer.
fn resolve_open_intent(intent: Option<OpenIntent>) -> OpenIntent {
    intent.unwrap_or_default()
}

/// Spawn a CC session for `project_path`; returns the new session id.
///
/// `intent` (M12 WP3 P4.6) is which picker door opened the workspace. It is **optional on the
/// wire and defaults to `Fire`**, so every pre-existing caller keeps its behavior; the `⏵`
/// no-fire door passes `"no-fire"` and gets neither `--continue` nor a consumed flag.
///
/// ⚠️ **This parameter is the whole fix for a shipped defect.** Without it the frontend's no-fire
/// decision stopped at the IPC boundary and the `⏵` door resumed anyway — the frontend was
/// correct and mutation-proven, and the argv arm simply never saw it.
#[tauri::command]
pub fn cc_spawn(
    app: AppHandle,
    registry: State<'_, Registry>,
    project_path: String,
    intent: Option<OpenIntent>,
) -> Result<String, String> {
    let mut reg = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?;
    reg.spawn(
        app,
        &project_path,
        resolve_open_intent(intent),
        super::SpawnTarget::Local,
    )
    .map_err(|e| e.to_string())
}

/// How long a remote spawn waits for Claudesk's own close of the same tmux session (M17 WP4):
/// the close's `/exit` window, the remote end's `END_POLLS` wait and two execs, with margin.
pub const REMOTE_CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// M17 WP3 — spawn the CC session of a REMOTE row (`project_path` is its `ssh://` key): bring the
/// host link up, then register a session whose PTY runs `ssh -tt` into the workspace's tmux
/// session (arch §C). Returns the session id; output, input, resize and kill use the same
/// `cc-output-<sid>` / `cc_input` / `cc_resize` / `cc_kill` as a local session.
///
/// ⚠️ `async`, on a blocking worker: the link may take seconds to come up. A sync command runs on
/// the main thread (`tests/sync_commands_do_not_block.rs`). The registry lock is taken only AFTER
/// the link is Up, for the non-blocking PTY spawn.
///
/// The row is re-validated on the way (`remote_link::commands::target_for`), and the per-host cap
/// and the unclean-flag ordering live in `SessionRegistry::spawn`, shared with the local path.
#[tauri::command]
pub async fn cc_spawn_remote(
    app: AppHandle,
    project_path: String,
    intent: Option<OpenIntent>,
) -> Result<String, String> {
    let dir = crate::config_store::commands::resolve_data_dir(&app)?;
    crate::blocking::on_blocking_worker("opening the remote workspace", move || {
        let target = crate::remote_link::commands::target_for(&dir, &project_path)?;
        let links = app
            .try_state::<crate::remote_link::commands::SharedLinks>()
            .ok_or("remote links are unavailable in this build")?
            .inner()
            .clone();
        // M17 WP4: a respawn (drive-mode apply, Recycle) arrives while the previous session's
        // close is still ending the SAME tmux session; `new -A` would attach to it as it dies.
        let session = crate::remote_cmd::tmux_session(&project_path);
        if !links.wait_not_closing(&session, REMOTE_CLOSE_WAIT) {
            return Err(format!(
                "the previous session on {} is still closing; try again in a moment",
                target.host()
            ));
        }
        // The hold is counted under the same lock that found or started the link (WP4 AC-0).
        let (link, hold) = links.ensure_and_hold(&target)?;
        // M17 WP5 (AC-8.2): ONE exec over the link, before the session registry lock, answers
        // everything the spawn needs from the remote (`remote_cmd::spawn_facts_command`):
        // - the PHYSICAL path (M17 WP4, AC-3.3): CC reports the physical cwd, so the status
        //   registry matches the row's real path too. No answer leaves the stored path alone;
        // - whether the remote holds a transcript to `--continue` (M17 WP4, pulled from WP5 5.2),
        //   for the physical path's slug. A failed exec reads as "no": a fresh session is safe;
        // - on a reconnect, the mode the live session was spawned under (the tmux option the
        //   start stored), registered as its running mode (A9).
        let reconnect = intent == Some(OpenIntent::Reconnect);
        let facts = crate::remote_cmd::parse_spawn_facts(
            &links
                .exec(
                    &target,
                    &crate::remote_cmd::spawn_facts_command(
                        crate::remote_cmd::tmux_server(links.identifier()),
                        &session,
                        target.path(),
                        reconnect,
                    ),
                    crate::remote_link::EXEC_TIMEOUT_MS,
                )
                .unwrap_or_default(),
            target.path(),
        );
        // The spawn's answer REPLACES the stored alias, `None` included: a removed symlink or a
        // failed exec must not keep routing the old physical folder (paydown-2026-11-27 WP10).
        if let Ok(mut reg) = app
            .state::<crate::status_broadcaster::SharedRegistry>()
            .lock()
        {
            reg.set_remote_realpath(&project_path, facts.real_alias.clone());
        }
        let has_transcript = facts.has_transcript;
        let open = if reconnect {
            super::RemoteOpen::Attach(facts.mode)
        } else {
            super::RemoteOpen::Start
        };
        let local_cwd = app
            .path()
            .home_dir()
            .map_err(|e| format!("could not resolve your home folder: {e}"))?
            .display()
            .to_string();
        let registry = app.state::<Registry>();
        let mut reg = registry
            .lock()
            .map_err(|_| "session registry lock poisoned".to_string())?;
        reg.spawn(
            app.clone(),
            &project_path,
            resolve_open_intent(intent),
            super::SpawnTarget::Remote(Box::new(super::RemoteSpawn {
                links,
                target,
                link,
                hold,
                project_path: project_path.clone(),
                session,
                local_cwd,
                has_transcript,
                open,
            })),
        )
        .map_err(|e| e.to_string())
    })
    .await
}

/// Read the **effective drive mode the running session spawned under** — `null` when it
/// received no `CLAUDESK_DRIVE_MODE` at all (gate off, no project mode, a degraded read, or a
/// shell session).
///
/// ⚠️ **M13.5 WP4 — this is the RUNNING value, and it is deliberately NOT the stored one.**
/// `projects.json` answers *"what will the next spawn use"*; this answers *"what is this session
/// actually running under"*. The two diverge the moment the operator changes the mode
/// mid-session, because a live process's environment is fixed — and that divergence is exactly
/// what the workspace readout must be able to show. Reading `projects.json` back and calling it
/// the running mode would be a confident wrong answer.
///
/// ⚠️ **Stays inline rather than moving to a worker, unlike [`cc_kill`].** That command is
/// threaded because its teardown *blocks* (sleep-polling a reap) and a `#[tauri::command]` body
/// runs on the **main thread** — the P1 filed 2026-08-25. This one is an O(1) `HashMap` read
/// under a short lock hold with no I/O and no sleep, so inline is correct; adding a thread here
/// would buy nothing and cost a channel.
///
/// An unknown id is an error rather than `null`: "no such session" and "a session running under
/// no mode" are different answers, and collapsing them would let the frontend render a confident
/// readout for a workspace whose session is gone.
#[tauri::command]
pub fn cc_drive_mode(
    registry: State<'_, Registry>,
    session_id: String,
) -> Result<Option<crate::config_store::DriveMode>, String> {
    let reg = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?;
    reg.drive_mode(&session_id).map_err(|e| e.to_string())
}

/// F-b — the profile a live CC session spawned under (`None` = the default profile). The
/// workspace's workflow-applicability input once a session exists: a respawn re-reads
/// `projects.json`, so the row's value at open time is not the truth for the running process.
#[tauri::command]
pub fn cc_session_profile(
    registry: State<'_, Registry>,
    session_id: String,
) -> Result<Option<String>, String> {
    let reg = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?;
    reg.profile(&session_id).map_err(|e| e.to_string())
}

/// Spawn the WP9 second-terminal panel's interactive login shell for `project_path`;
/// returns the new session id. Reuses the shared registry + the command-agnostic
/// `cc_input`/`cc_resize`/`cc_kill` + the `cc-output-<sid>`/`cc-exit-<sid>` events,
/// so the frontend `TerminalPane` differs from `XtermPane` only in calling this
/// command instead of `cc_spawn`.
#[tauri::command]
pub fn term_spawn(
    app: AppHandle,
    registry: State<'_, Registry>,
    project_path: String,
) -> Result<String, String> {
    crate::workspace_surfaces::refuse_remote(&project_path)?;
    let mut reg = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?;
    reg.spawn_shell(app, &project_path)
        .map_err(|e| e.to_string())
}

/// Forward keystroke bytes (base64-encoded) to a session's PTY.
#[tauri::command]
pub fn cc_input(
    app: AppHandle,
    registry: State<'_, Registry>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|e| format!("invalid base64 input: {e}"))?;
    let byte_count = bytes.len();
    {
        let mut reg = registry
            .lock()
            .map_err(|_| "session registry lock poisoned".to_string())?;
        reg.operator_input(&session_id, &bytes)
            .map_err(|e| e.to_string())?;
    } // drop the registry lock before the (independent, gated) telemetry write.
      // M9 WP2.5 Phase 3: record keystroke ACTIVITY (byte count + attribution) — NEVER
      // the bytes. Best-effort + gated (zero-IO when tracking is OFF, the WP2 default);
      // a telemetry miss must not affect input delivery, which already succeeded above.
    crate::time_store::commands::record_keystroke_activity(&app, &session_id, byte_count);
    Ok(())
}

/// M17 WP3 P4.3 — THE funnel for every Claudesk-originated injection (skill buttons, the Prompt
/// panel, auto-resume, Recycle), invoked by the frontend's `injectCommand`. The operator's own
/// keystrokes stay on [`cc_input`] (typing while scrolled up goes to tmux copy-mode by design).
///
/// - **Local session:** exactly [`cc_input`]'s effect: the same bytes, then the same keystroke
///   telemetry call.
/// - **Remote session:** first `RemoteExit::prepare_inject` (wait for the pane's bracketed-paste
///   mode, then leave copy-mode; one ssh exec); a pane that never gets ready gets NOTHING written
///   and the caller sees the error.
///
/// ⚠️ `async`, on a blocking worker: the remote preparation waits on ssh. The registry lock is NOT
/// held across that wait.
///
/// M19 WP4 — `purpose` says what the bytes ARE: [`InjectPurpose::Workflow`] (a companion-workflow
/// slash command: the skill row, auto-resume's `/session-restore`, Recycle, the supervisor) is
/// REFUSED for a session whose agent lacks the `workflow` cap, before anything is prepared or
/// written; [`InjectPurpose::Core`] (stock input any agent CLI accepts: the Prompt panel, the
/// `clear` button) is never gated. The frontend defaults to `workflow`, so a caller that forgets
/// the purpose fails CLOSED on a basic-tier agent.
#[tauri::command]
pub async fn cc_inject(
    app: AppHandle,
    session_id: String,
    data: String,
    purpose: InjectPurpose,
) -> Result<(), String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|e| format!("invalid base64 input: {e}"))?;
    crate::blocking::on_blocking_worker("injecting into the session", move || {
        let registry = app.state::<Registry>();
        inject_bytes(&registry, &session_id, &bytes, purpose, |n| {
            crate::time_store::commands::record_keystroke_activity(&app, &session_id, n)
        })
    })
    .await
}

/// M19 WP4 — what an injection is, for `cc_inject`'s caps gate (wire: `"core"` / `"workflow"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InjectPurpose {
    /// Stock input any agent CLI accepts (the Prompt panel's text, the `clear` button).
    Core,
    /// A companion-workflow command; needs the session agent's `workflow` cap.
    Workflow,
}

/// The refusal a `workflow` injection into a capless agent's session returns (plain words; the
/// caller's toast shows it).
pub const WORKFLOW_INJECT_REFUSAL: &str =
    "This agent has no workflow commands, so nothing was sent.";

/// [`cc_inject`]'s body, split so a test drives it with a fake registry: prepare a remote pane
/// (without the lock), write the bytes (under the lock), then `record(byte_count)`.
pub(crate) fn inject_bytes(
    registry: &Registry,
    session_id: &str,
    bytes: &[u8],
    purpose: InjectPurpose,
    record: impl FnOnce(usize),
) -> Result<(), String> {
    // M19 WP4 — the caps gate FIRST: a refused workflow injection prepares nothing and writes
    // nothing. Asked through `agent_caps`, never by comparing the agent (the funnel rule).
    let agent = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?
        .agent_of(session_id)
        .map_err(|e| e.to_string())?;
    if purpose == InjectPurpose::Workflow
        && agent.is_some_and(|a| !crate::agent::agent_caps(a).workflow)
    {
        return Err(WORKFLOW_INJECT_REFUSAL.to_string());
    }
    let remote = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?
        .remote_of(session_id)
        .map_err(|e| e.to_string())?;
    if let Some(remote) = remote {
        remote.prepare_inject()?;
    }
    registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?
        .input(session_id, bytes)
        .map_err(|e| e.to_string())?;
    record(bytes.len());
    Ok(())
}

/// Signal that the frontend has attached its `cc-output-<sid>` listener and is ready to
/// receive output. Flushes the pre-subscription backlog + switches the session to live
/// streaming — closes the shell-prompt race (a shell's one-shot prompt is buffered until
/// this call instead of being emitted before any listener exists). Idempotent.
///
/// ⚠️ **NOT a CC-readiness signal.** It names FRONTEND readiness: it fires right after
/// `cc_spawn` resolves and says nothing about CC's TUI accepting input. Two readers built
/// injection timing on the name and were wrong (M12 WP3). See
/// `workflow-system/product/arch/process-and-pty.md`.
#[tauri::command]
pub fn cc_ready(registry: State<'_, Registry>, session_id: String) -> Result<(), String> {
    // ACCEPTED TRADEOFF (m2-wp9 MINOR #2): `reg.ready` → `mark_ready` flushes the backlog
    // while this holds the registry mutex, briefly serializing other session commands
    // behind the flush. Avoiding it would mean storing sessions as `Arc<dyn CcSession>`
    // (clone the Arc, drop the registry lock, then flush) — but `Registry` owns sessions
    // as `Box<dyn CcSession>` and `get()` borrows under the lock, so that's an ownership
    // migration across every command (insert/get/kill_all). The flush is microseconds (a
    // handful of startup chunks), so the migration's risk in this concurrency-critical
    // path isn't worth shaving a sub-millisecond serialization. Kept deliberately.
    let reg = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?;
    reg.ready(&session_id).map_err(|e| e.to_string())
}

/// Resize a session's PTY (fit-addon → SIGWINCH → CC redraw).
#[tauri::command]
pub fn cc_resize(
    registry: State<'_, Registry>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let reg = registry
        .lock()
        .map_err(|_| "session registry lock poisoned".to_string())?;
    reg.resize(&session_id, cols, rows)
        .map_err(|e| e.to_string())
}

/// Terminate a session (`/exit\r`, then SIGKILL fallback) and drop it.
///
/// ⚠️⚠️ **THE TEARDOWN RUNS ON A WORKER THREAD, AND THAT IS THE WHOLE POINT — do not "simplify"
/// this back to a direct `reg.kill(..)` call.** A synchronous command runs on the main thread, and
/// `PtyCcSession`'s `kill` polls with `thread::sleep`, so a direct call froze the whole app whenever
/// a leader was slow to reap (the 2026-08-25 P1; the chain and the guard that now fails on it are
/// in `tests/sync_commands_do_not_block.rs`).
///
/// ⚠️ **`kill_all` was ALREADY threaded** (`SessionRegistry::kill_all`) to overlap its grace
/// windows, so app-quit was protected and this single-close path was not. That asymmetry is why
/// the bug only ever showed on a workspace close.
///
/// **The split:** removing the session from the registry is O(1) and stays inline (so the id is
/// consumed exactly once and a double-close still errors); the *blocking* part — the signal
/// walk + reap polling — moves to a worker. The frontend already treats this as
/// fire-and-forget (`XtermPane`'s unmount does `void invoke("cc_kill", ..)`), so returning
/// before the reap completes loses no information the caller was using.
#[tauri::command]
pub fn cc_kill(
    app: AppHandle,
    registry: State<'_, Registry>,
    session_id: String,
) -> Result<(), String> {
    // Take ownership OUT of the registry under a short lock hold. This is the commit point:
    // an unknown id still fails fast and synchronously, exactly as before.
    let session = {
        let mut reg = registry
            .lock()
            .map_err(|_| "session registry lock poisoned".to_string())?;
        reg.take(&session_id).map_err(|e| e.to_string())?
    }; // lock dropped here — before the (independent, gated) telemetry write below.

    // The blocking teardown, off the UI thread. `CcSession: Send`, so the box moves freely —
    // the same ownership move `kill_all` makes per session.
    //
    // ⚠️ Detached deliberately, NOT joined. Joining here would re-block the main thread and
    // reintroduce the exact freeze this split exists to prevent. Nothing downstream waits on
    // the reap: the pane's teardown is already unmount-driven, and `cc-exit-<id>` fires from
    // the reader thread hitting EOF whenever the process actually dies.
    let kill_id = session_id.clone();
    std::thread::spawn(move || {
        if let Err(e) = session.kill() {
            // The only failure channel this path has — a silent drop here would make an
            // unreapable child invisible (the diagnostic that cost this incident its first
            // close-as-unreproducible).
            eprintln!("[cc_kill] teardown failed for {kill_id}: {e}");
        }
    });

    // M9 WP6.5 signal 1: record the explicit session-end marker for the closed session.
    // Best-effort + gated (zero-IO when tracking is OFF); a telemetry miss must not affect
    // the kill. ⚠️ Recorded on the REMOVAL, not the reap — the session is gone from the
    // registry either way, and this must not wait on the worker.
    crate::time_store::commands::record_workspace_close(&app, &session_id);
    Ok(())
}

/// M17 WP5 (AC-4) — Detach a REMOTE workspace's session: leave its CC running on the host and let
/// go of it (no `/exit`, no remote end, no record write: `RemoteCcSession::detach`). The session
/// is taken out of the registry first (only if it can detach; a local one stays and the call
/// fails), so the pane's unmount `cc_kill` finds nothing to kill. The hang-up runs on a worker,
/// like `cc_kill`'s teardown: it signals and waits for the local `ssh` client to be reaped.
///
/// Sync on purpose, like `cc_kill`: a short lock hold, then a detached worker
/// (`tests/sync_commands_do_not_block.rs`).
#[tauri::command]
pub fn cc_detach(
    app: AppHandle,
    registry: State<'_, Registry>,
    session_id: String,
) -> Result<(), String> {
    let session = {
        let mut reg = registry
            .lock()
            .map_err(|_| "session registry lock poisoned".to_string())?;
        reg.take_detachable(&session_id)
            .map_err(|e| e.to_string())?
    };
    let detach_id = session_id.clone();
    std::thread::spawn(move || {
        if let Err(e) = session.detach() {
            eprintln!("[cc_detach] hang-up failed for {detach_id}: {e}");
        }
    });
    // The workspace closes in Claudesk, so its time-analytics session ends here too (gated,
    // best-effort), as a close's does; the remote CC itself keeps running.
    crate::time_store::commands::record_workspace_close(&app, &session_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // M12 WP3 Phase 4 verify-codify — THE IPC BOUNDARY.
    //
    // ⚠️ WHY THESE ARE AT THE COMMAND LAYER AND NOT (ONLY) IN `mod.rs`.
    // P4.6 fixed a shipped defect whose whole character was that a decision computed on the
    // FRONTEND side of this boundary never reached the backend: the `⏵` no-fire door resumed a
    // conversation the user had explicitly declined, while `actionForIntent(argv,"no-fire")`
    // was mutation-proven and green in TypeScript the entire time. `Registry::spawn`'s own
    // tests are also green either way, because they take `intent` as a parameter and so assume
    // the very thing that was broken — that it arrives.
    //
    // This module is the seam that translates an ABSENT-or-PRESENT wire value into the enum
    // `spawn` receives. Nothing tested that translation until now; `commands.rs` had zero
    // tests. The standing lesson from P4.6: **test the boundary, not the pure function.**

    // ⚠️ These drive the REAL `resolve_open_intent`, not an inline unwrap of a literal.
    // The first draft asserted `Some(NoFire).unwrap_or_default()` directly, which clippy rejected
    // as `unnecessary_literal_unwrap` — and clippy was right for the reason that matters here:
    // unwrapping a literal tests the literal, so those assertions would have passed even if
    // `cc_spawn` stopped calling the translation entirely. Extracting the function is what makes
    // them real. (Same vacuity this phase fixed once already in TypeScript.)

    #[test]
    fn an_absent_wire_intent_becomes_fire_at_the_command_layer() {
        // `None` is what Tauri hands us when the frontend omits `intent` — every pre-M12 caller
        // — and it must mean "behave as before", i.e. resume when the flag is set.
        assert_eq!(resolve_open_intent(None), OpenIntent::Fire);
    }

    #[test]
    fn an_explicit_no_fire_survives_the_command_layer() {
        // ⚠️ THE REGRESSION THIS PINS. A `Some(NoFire)` that arrives as `Fire` IS the shipped
        // defect, reproduced — the `⏵` door resuming a conversation the user declined.
        assert_eq!(
            resolve_open_intent(Some(OpenIntent::NoFire)),
            OpenIntent::NoFire
        );
    }

    #[test]
    fn an_explicit_fire_survives_the_command_layer() {
        assert_eq!(
            resolve_open_intent(Some(OpenIntent::Fire)),
            OpenIntent::Fire
        );
    }

    #[test]
    fn cc_spawn_forwards_the_intent_rather_than_discarding_it() {
        // Source-position guard, narrow and deliberate: `cc_spawn` needs a live `AppHandle` and
        // spawns a real `claude`, so it cannot be called from a unit test. What CAN be asserted
        // is that the parameter reaches `reg.spawn(...)` — the defect's shape was a parameter
        // that existed and went nowhere, which every value-level test above would still pass.
        //
        // Comments are stripped first so this prose cannot satisfy the assertion on the code's
        // behalf (`[[raw-guard-identifier-satisfied-by-own-comments]]`, hit 3× in this repo).
        let src = include_str!("commands.rs");
        let body = src
            .split("pub fn cc_spawn(")
            .nth(1)
            .expect("cc_spawn must exist");
        let body = &body[..body.find("\n}\n").expect("cc_spawn must terminate")];
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            code.contains("resolve_open_intent(intent)"),
            "cc_spawn must forward the wire intent to the registry; found:\n{code}"
        );
        // And it must NOT hardcode a door — the mutation that passed a fully green suite one
        // layer up in the frontend was exactly this shape.
        assert!(
            !code.contains("OpenIntent::Fire") && !code.contains("OpenIntent::NoFire"),
            "cc_spawn must not hardcode an intent variant; found:\n{code}"
        );
    }

    /// A session that records what it is sent.
    struct Capturing(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl super::super::CcSession for Capturing {
        fn send_input(&self, bytes: &[u8]) -> Result<(), super::super::CcError> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }
        fn resize(&self, _c: u16, _r: u16) -> Result<(), super::super::CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), super::super::CcError> {
            Ok(())
        }
        fn mark_ready(&self) {}
    }

    #[test]
    fn cc_inject_on_a_local_session_is_cc_inputs_bytes_then_its_telemetry() {
        // P4.3: the funnel must not change local behaviour — the same bytes reach the session,
        // and the keystroke telemetry sees the same count `cc_input` reports.
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reg = SessionRegistry::new();
        let sink = std::sync::Arc::clone(&sent);
        let id = reg.insert_for_test(move |_| Box::new(Capturing(sink)));
        let registry: Registry = std::sync::Mutex::new(reg);
        let payload = b"\x1b[200~line one\nline two\x1b[201~\r";
        let mut recorded = None;
        inject_bytes(&registry, &id, payload, InjectPurpose::Workflow, |n| {
            recorded = Some(n)
        })
        .unwrap();
        assert_eq!(sent.lock().unwrap().as_slice(), payload);
        assert_eq!(recorded, Some(payload.len()));

        // An unknown session: an error, nothing recorded.
        let mut called = false;
        assert!(
            inject_bytes(&registry, "cc-nope", b"x", InjectPurpose::Core, |_| {
                called = true
            })
            .is_err()
        );
        assert!(!called);
    }

    #[test]
    fn only_the_operators_own_ctrl_s_marks_a_stash() {
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reg = SessionRegistry::new();
        let sink = std::sync::Arc::clone(&sent);
        let id = reg.insert_for_test(move |_| Box::new(Capturing(sink)));
        reg.operator_input(&id, b"abc\r").unwrap();
        reg.operator_input(&id, b"\x1b[200~a\x13b\x1b[201~")
            .unwrap();
        assert_eq!(reg.ctrl_s_at_ms(&id), None, "no Ctrl+S key yet");
        // Claudesk's own write starts with Ctrl+S and must not refuse the next tap.
        let registry: Registry = std::sync::Mutex::new(reg);
        let own = crate::companion_link::remote_session::ENABLE_BYTES;
        inject_bytes(&registry, &id, own, InjectPurpose::Core, |_| {}).unwrap();
        let mut reg = registry.into_inner().unwrap();
        assert_eq!(reg.ctrl_s_at_ms(&id), None);
        reg.operator_input(&id, b"\x13").unwrap();
        assert!(reg
            .ctrl_s_at_ms(&id)
            .is_some_and(|ms| ms > 1_700_000_000_000));
        assert!(
            sent.lock().unwrap().ends_with(b"/rc\r\x13"),
            "still forwarded"
        );
    }

    /// `cc_input` needs an `AppHandle`, so its one call is pinned in source: with plain `input`
    /// there, no Ctrl+S would ever be noted and every test above would still pass.
    #[test]
    fn cc_input_forwards_through_operator_input() {
        let src = include_str!("commands.rs");
        let body = src.split("pub fn cc_input(").nth(1).unwrap();
        let body = &body[..body.find("\n}").unwrap()];
        assert!(body.contains("reg.operator_input(&session_id, &bytes)"));
        assert!(!body.contains("reg.input("));
    }

    #[test]
    fn cc_inject_refuses_a_workflow_injection_into_an_agent_without_the_cap() {
        // M19 WP4 — the caps gate. A `workflow` injection into an agy session writes NOTHING and
        // records nothing; a `core` one (the Prompt panel, `clear`) goes through; both reach a
        // Claude session (CC unchanged).
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reg = SessionRegistry::new();
        let sink = std::sync::Arc::clone(&sent);
        let agy = reg.insert_agy_for_test(move |_| Box::new(Capturing(sink)));
        let cc_sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let cc_sink = std::sync::Arc::clone(&cc_sent);
        let claude = reg.insert_for_test(move |_| Box::new(Capturing(cc_sink)));
        let registry: Registry = std::sync::Mutex::new(reg);

        let mut recorded = None;
        let err = inject_bytes(
            &registry,
            &agy,
            b"/restore\r",
            InjectPurpose::Workflow,
            |n| recorded = Some(n),
        )
        .unwrap_err();
        assert_eq!(err, WORKFLOW_INJECT_REFUSAL);
        assert!(sent.lock().unwrap().is_empty(), "nothing written");
        assert_eq!(recorded, None, "nothing recorded");

        inject_bytes(&registry, &agy, b"hello\r", InjectPurpose::Core, |_| {}).unwrap();
        assert_eq!(sent.lock().unwrap().as_slice(), b"hello\r");

        for purpose in [InjectPurpose::Workflow, InjectPurpose::Core] {
            inject_bytes(&registry, &claude, b"x", purpose, |_| {}).unwrap();
        }
        assert_eq!(cc_sent.lock().unwrap().as_slice(), b"xx");
    }

    #[test]
    fn inject_purpose_reads_the_wire_values() {
        assert_eq!(
            serde_json::from_str::<InjectPurpose>("\"core\"").unwrap(),
            InjectPurpose::Core
        );
        assert_eq!(
            serde_json::from_str::<InjectPurpose>("\"workflow\"").unwrap(),
            InjectPurpose::Workflow
        );
        assert!(serde_json::from_str::<InjectPurpose>("\"prompt\"").is_err());
    }

    #[test]
    fn cc_inject_wires_inject_bytes_record_to_the_keystroke_telemetry() {
        // The test above drives `inject_bytes` with its OWN `record`, so it cannot see whether the
        // `cc_inject` command hands `inject_bytes` a closure that actually records (deleting that
        // call survived a mutant at WP3 Phase 4 verify-self). The command needs an `AppHandle`,
        // which no test here can build, so this is a SOURCE question: in the production
        // `cc_inject`, comment-stripped, the closure given to `inject_bytes` calls
        // `record_keystroke_activity` with the command's `app` and `session_id` and the closure's
        // own count — the same call `cc_input` makes.
        let src = include_str!("commands.rs");
        let production = src.split("mod tests").next().unwrap_or(src);
        let start = production
            .find("pub async fn cc_inject(")
            .expect("cc_inject moved; re-scope this guard");
        let body = &production[start..];
        let body = &body[..body.find("\n}\n").expect("cc_inject terminates")];
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            code.contains(
                "inject_bytes(&registry, &session_id, &bytes, purpose, |n| { \
                 crate::time_store::commands::record_keystroke_activity(&app, &session_id, n) })"
            ),
            "cc_inject must pass inject_bytes a closure that records keystroke activity: {code}"
        );
        // ...and `cc_input` records through the same function (the parity claim).
        assert!(production.contains(
            "crate::time_store::commands::record_keystroke_activity(&app, &session_id, byte_count);"
        ));
    }
}
