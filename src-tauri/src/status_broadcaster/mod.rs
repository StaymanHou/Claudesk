//! Status broadcaster — Milestone 3's central node (WP4).
//!
//! WP3 delivers a stream of parsed [`HookEvent`](crate::hook_socket::HookEvent)s on
//! an `mpsc::Receiver` held in `HookSocketState`. This module is the transform on
//! top of that stream: it **normalizes** each event to a [`WorkspaceState`], **maps**
//! the event's `cwd` to a known open workspace via the [`WorkspaceRegistry`], builds
//! a [`WorkspaceStatusUpdate`] DTO, and (in [`commands`]) emits it on the Tauri event
//! channel as `workspace-status`. Every later status surface (M4 filmstrip, M5 PiP,
//! M6 menu-bar) subscribes to that one event — this is the single source of truth.
//!
//! ## State mapping (the M3 contract, extended QoL-WP2 2026-06-25)
//! - `UserPromptSubmit` → [`WorkspaceState::Running`] (CC is working a prompt)
//! - `Stop`             → [`WorkspaceState::Idle`] (CC finished, awaiting nothing) —
//!   **unless** the event's `background_task_count > 0`, in which case
//!   [`WorkspaceState::BackgroundWork`] (M13.5 WP2: control returned, a backgrounded job
//!   is still running). A missing count is treated as 0, so an older hook script degrades
//!   to the plain `Stop → Idle` contract. ⚠️ An artifact watch (task type `monitor`) is
//!   not work and does not count (M16.5 WP4, [`stop_leaves_background_work`]).
//! - `PostToolUse`      → [`WorkspaceState::Running`] (a tool finished, CC resumed —
//!   the **answer-resume signal**: when a user answers an `AskUserQuestion`/permission
//!   prompt CC fires `PostToolUse` but NO `UserPromptSubmit`, so this is what clears a
//!   stuck `AwaitingInput`)
//! - `Notification`     → [`WorkspaceState::AwaitingInput`] **gated on
//!   `notification_type`**: a genuine input-needed type (`permission_prompt`,
//!   `agent_needs_input`, `elicitation_dialog`, `elicitation_url_dialog`) or an
//!   unknown/absent type →
//!   AwaitingInput; a known non-input type (`idle_prompt`, `auth_success`,
//!   `agent_completed`, …) → no-op (`None`), so the dot doesn't flip blue on an idle
//!   nudge or on a background agent *finishing* (M13.5 WP2 — the latter was the
//!   stale-blue defect; see [`is_known_informational_notification`]).
//! - any other event    → no-op (`None`) — never guessed, never emitted
//!
//! [`WorkspaceState::Unknown`] is the **honest no-data default** a surface shows for
//! a workspace before any event has arrived (arch.md failure mode). The broadcaster
//! never *emits* `Unknown` from an event — an event either maps to one of the four
//! live states or is dropped. `Unknown` is the registry/frontend initial value.
//!
//! ## cwd→workspace mapping
//! For a LOCAL event, [`WorkspaceRegistry::resolve`] canonicalizes both the event's `cwd` and
//! each registered project path before comparing (the M2 WP11 path-keying lesson — symlinks /
//! `.` / relative segments must not defeat the match; see `git_status/mod.rs`). A REMOTE event
//! (one carrying an `origin`) is matched on `(origin, path)` without local canonicalization,
//! through the remote realpath alias when the spawn recorded one. An event whose `cwd` matches
//! no open workspace is **dropped, not an error**. The actual open→register / close→deregister
//! wiring is WP6's concern; WP4 defines the seam and tests the mapping in isolation.
//!
//! ## Serde shape
//! [`WorkspaceStatusUpdate`] is **snake_case end-to-end** — NO `rename_all`, no field
//! rename — so WP6's TS type can mirror the field names verbatim with no camelCase
//! drift. The contract is pinned by [`tests::dto_serde_shape_is_snake_case`], folding
//! in `SURFACE-2026-06-21-IPC-DTO-FIELD-CASE-TESTS-MISS-SERDE-SHAPE`.
//!
//! The `commands` submodule (the receiver-drain thread + the Tauri `app.emit`
//! wiring) is the runtime consumer of this pure transform core.

pub mod commands;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::agent::{Agent, HookRow, HookSignal, HookVocabulary};
use crate::hook_socket::HookEvent;

/// A workspace's CC lifecycle state, derived solely from the hook channel (never
/// from PTY output). Serializes snake_case so the frontend mirrors it verbatim.
/// `Deserialize` too (M7): the menu-bar tray consumes the emitted `workspace-status`
/// payload in-process, round-tripping the same snake_case wire shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceState {
    /// CC is idle (finished its last turn) — emitted on `Stop`.
    Idle,
    /// CC is actively working a prompt — emitted on `UserPromptSubmit`.
    Running,
    /// CC has paused for the user (permission / input) — emitted on `Notification`.
    AwaitingInput,
    /// CC returned control but a **backgrounded job it launched is still running** —
    /// emitted on a `Stop` whose `background_task_count > 0` (M13.5 WP2), unless every
    /// outstanding task is an artifact watch (M16.5 WP4, [`stop_leaves_background_work`]).
    /// Neither busy
    /// nor done: the turn ended, so CC wants nothing from you, but the workspace is not
    /// finished either.
    ///
    /// This exists because `Stop` → [`Idle`](Self::Idle) unconditionally read as "done,
    /// nothing to see" while work was outstanding
    /// (`SURFACE-2026-08-16-IDLE-DOT-CONFLATES-DONE-WITH-WAITING-ON-A-BACKGROUND-JOB`).
    ///
    /// ⚠️ **Deliberately has NO completion edge, and does not need one.** CC emits nothing
    /// when a background job finishes — the M13.5 WP2 research pass confirmed this against
    /// the official hook list (31 events, none of them applicable), and a
    /// `BackgroundTasksIdle` request was closed **as not planned**; the notifications are
    /// injected at the conversation level, bypassing the hooks pipeline entirely. It
    /// clears on the workspace's **next `Stop`** (with a zero count), which is
    /// self-healing. That is sufficient rather than a compromise, because of the measured
    /// fact below.
    ///
    /// ⚠️ **When a CC session exits, it KILLS its background jobs** (probed directly:
    /// the session died, its job shell died with it, the job never completed and no orphan
    /// was reparented). So the feared "stuck forever because the job outlived the session"
    /// case **does not exist** — the work is cancelled, not orphaned, and there is nothing
    /// left to report. Do not add a PID-polling watchdog for it: that was probed too, and
    /// it buys coverage for a non-existent case while depending on an undocumented
    /// `~/.claude/shell-snapshots/` path.
    BackgroundWork,
    /// No hook event observed yet — the honest default a surface shows before any
    /// event arrives. Never *emitted* from an event (the broadcaster only ever
    /// produces the four live states — Idle / Running / AwaitingInput /
    /// BackgroundWork); it exists on the Rust side so the DTO enum
    /// is complete and its `"unknown"` serde rendering is pinned. The frontend (TS)
    /// owns it as the initial state a workspace shows before its first hook event.
    /// Marked the `#[default]` because Unknown IS the absence-of-data state — this
    /// also gives the variant a live (non-test) presence via the derived `Default`.
    #[default]
    Unknown,
}

/// The `notification_type` values that mean CC is GENUINELY blocked on the user —
/// these map to [`WorkspaceState::AwaitingInput`]. Everything else CC sends as a
/// `Notification` (`idle_prompt`, `auth_success`, `agent_completed`, …) is informational
/// and must NOT flip a busy dot blue (QoL-WP2). An UNKNOWN or ABSENT type falls back to
/// AwaitingInput (honest default — never silently swallow a future CC notification type;
/// mirrors the `Unknown` no-data principle).
///
/// ## The measured vocabulary (M13.5 WP2, 2026-08-21)
/// CC's **complete** observed `notification_type` set, counted across both the prod and
/// dev corpora (~108MB of `time-analytics.sqlite`, every `Notification` ever recorded):
/// `idle_prompt` 1723 · `permission_prompt` 392 · `agent_completed` 3 · `auth_success` 2 ·
/// `agent_needs_input` 1.
///
/// ⚠️ **`agent_needs_input` is listed here EXPLICITLY, not left to the fallback.** It was
/// classified correctly before only *by accident* — the unknown-type fallback happened to
/// give the right answer. That same fallback gave the WRONG answer for `agent_completed`
/// (see [`is_known_informational_notification`]), so relying on it for a type we have
/// actually observed is exactly the gap that produced the stale-blue defect.
///
/// ⚠️ **`elicitation_dialog` and `elicitation_url_dialog` have NEVER been observed** in either
/// corpus — both are listed because CC's official hooks doc names them as dialogs awaiting
/// the user. Their classification matches the fallback, but a type the docs name is
/// classified DELIBERATELY, never left to it (the `agent_completed` lesson). Do not cite
/// either as evidence of CC's behavior.
const INPUT_NEEDED_NOTIFICATION_TYPES: [&str; 4] = [
    "permission_prompt",
    "agent_needs_input",
    "elicitation_dialog",
    "elicitation_url_dialog",
];

/// Whether a `Notification`'s `notification_type` means "awaiting genuine user input."
/// The unknown/absent→AwaitingInput honest-fallback rationale is on
/// [`INPUT_NEEDED_NOTIFICATION_TYPES`] (the canonical anchor); this just folds it into a bool.
///
/// `pub(crate)` so the M9 WP3 reclassifier ([`crate::reclassify`]) derives its
/// CC-AwaitingInput spans from the SAME classification (single source of truth) — the
/// live status dot and the retrospective analytics agree on "was CC blocked on input"
/// by construction.
pub(crate) fn notification_awaits_input(notification_type: Option<&str>) -> bool {
    match notification_type {
        None => true,
        Some(t) if INPUT_NEEDED_NOTIFICATION_TYPES.contains(&t) => true,
        Some(t) if is_known_informational_notification(t) => false,
        Some(_) => true,
    }
}

/// The recognized informational `notification_type`s that do NOT mean "awaiting input."
/// Kept explicit so an unknown future type falls through to the AwaitingInput default
/// rather than being treated as informational (see [`INPUT_NEEDED_NOTIFICATION_TYPES`]).
///
/// ⚠️ **`agent_completed` is here because its ABSENCE was the stale-blue defect**
/// (`SURFACE-2026-08-06-AWAITING-INPUT-DOT-NEVER-CLEARS-FOR-A-BACKGROUND-AGENT`, fixed
/// M13.5 WP2). A background agent finishing sends `agent_completed`; because the type was
/// unlisted, the honest-fallback in [`notification_awaits_input`] classified it as
/// input-needed and turned the dot **blue**. ⚠️ The defect was therefore a dot **lit
/// wrongly**, NOT — as the backlog item, the WBS, and `CLAUDE.md` all described it — a dot
/// "lit honestly that nothing ever cleared." There was no missing clearing edge.
/// `SubagentStop` (long suspected, and the basis of two proposed fixes) is unrelated: it
/// fires unpaired at a 3.2:1 surplus and belonged to a different CC session entirely.
///
/// The fallback direction is right for *input-needed* types and wrong for *completion*
/// ones, and Claudesk cannot tell which a new type is — so when a new `notification_type`
/// appears in the corpus it must be classified deliberately here or in
/// [`INPUT_NEEDED_NOTIFICATION_TYPES`]. `SELECT DISTINCT
/// json_extract(meta,'$.notification_type') FROM events` over `time-analytics.sqlite` is
/// the check; it would have caught this one the day it first fired.
fn is_known_informational_notification(t: &str) -> bool {
    INFORMATIONAL_NOTIFICATION_TYPES.contains(&t)
}

/// The informational `notification_type`s, as a list so the vocabulary test can enumerate
/// it (see [`is_known_informational_notification`] for why each is here).
const INFORMATIONAL_NOTIFICATION_TYPES: [&str; 6] = [
    "idle_prompt",
    "auth_success",
    "agent_completed",
    "elicitation_complete",
    "elicitation_response",
    // Undocumented, observed 9× (2026-09-21 → 2026-10-26): CC resumes a turn by itself after a
    // quota reset. Its own `UserPromptSubmit` follows within 6–41 ms and drives the state, so
    // the fallback's AwaitingInput lit the dot blue for nothing (paydown 2026-11-04 WP8).
    "quota_auto_resume_fired",
];

/// The background-task `type` that is NOT work: CC's watch on an artifact the agent
/// published or opened, waiting for comments and republishes (M16.5 WP4). It can stay
/// alive for the rest of the session with nothing running, so counting it lit the dot
/// purple on an idle workspace
/// (`SURFACE-2026-10-09-ARTIFACT-WATCH-LIGHTS-THE-DOT-PURPLE-WITH-NOTHING-RUNNING`).
///
/// ⚠️ Measured, not assumed: a watch started with CC's `Monitor` TOOL arrives as `"shell"`
/// (CC 2.1.306, 2026-10-21), so excluding `"monitor"` cannot hide a watch the agent or the
/// operator started on purpose.
const PASSIVE_BACKGROUND_TASK_TYPE: &str = "monitor";

/// Does this `Stop` leave real background work outstanding? (M13.5 WP2, narrowed M16.5 WP4.)
///
/// True iff at least one outstanding task is not [`PASSIVE_BACKGROUND_TASK_TYPE`].
///
/// ⚠️ **Exclude ONE type; never allow-list.** `"?"` (CC sent no scalar type) and any type
/// CC adds later still count as work. That fails toward the pre-M16.5 colour, the same
/// direction as the unknown-`notification_type` fallback in [`notification_awaits_input`].
///
/// ⚠️ **The count stays the authority when the types cannot be trusted.** When
/// `background_task_types` is absent (a hook script deployed before M16.5 WP1) or its length
/// disagrees with `background_task_count`, the decision is the count alone, exactly as
/// before. `None` and `Some(0)` counts still mean "nothing outstanding".
pub(crate) fn stop_leaves_background_work(event: &HookEvent) -> bool {
    let count = event.background_task_count.unwrap_or(0);
    if count == 0 {
        return false;
    }
    match event.background_task_types.as_deref() {
        Some(types) if types.len() as u64 == count => {
            types.iter().any(|t| t != PASSIVE_BACKGROUND_TASK_TYPE)
        }
        _ => true,
    }
}

/// Normalize a [`HookEvent`] to a [`WorkspaceState`]. Returns `None` for any event
/// that is not a mapped lifecycle event, OR for a `Notification` whose
/// `notification_type` is a recognized informational one (a no-op — the prior state
/// is preserved). An unknown event is a no-op, never a guessed state.
///
/// ⚠️ **M19 WP5: the agent decides the vocabulary FIRST** (`arch/agent-clis.md` §C). A line
/// tagged with an agent whose vocabulary is a [`HookVocabulary::Table`] is looked up in that table
/// only, and a miss is `None`: it can never reach the CC arms below, whose "unlisted
/// `Notification` → AwaitingInput" fallback is the wrong default for a foreign vocabulary. A line
/// with an unknown agent tag is `None` too. An untagged line (every CC hook line) takes the native
/// arms exactly as before. The agent is never compared here: it is asked
/// ([`crate::agent::event_agent`], [`crate::agent::Agent::hook_vocabulary`]).
pub fn event_to_state(event: &HookEvent) -> Option<WorkspaceState> {
    match crate::agent::event_agent(event.agent.as_deref())?.hook_vocabulary() {
        HookVocabulary::Table(rows) => table_event_to_state(rows, event),
        HookVocabulary::Native => native_event_to_state(event),
    }
}

/// A foreign agent's line (M19 WP5): the row naming its event (and, where the row names one, its
/// tool) gives the state; no row is no update.
fn table_event_to_state(rows: &[HookRow], event: &HookEvent) -> Option<WorkspaceState> {
    let row = rows.iter().find(|r| {
        r.event == event.hook_event_name
            && r.tool.is_none_or(|t| event.tool_name.as_deref() == Some(t))
    })?;
    Some(match row.signal {
        HookSignal::Running => WorkspaceState::Running,
        HookSignal::AwaitingInput => WorkspaceState::AwaitingInput,
        // `fully_idle: false` = the turn ended with work outstanding. Absent reads as Idle, the
        // same degrade rule as CC's missing `background_task_count`.
        HookSignal::TurnStop => {
            if event.fully_idle == Some(false) {
                WorkspaceState::BackgroundWork
            } else {
                WorkspaceState::Idle
            }
        }
    })
}

/// Claude Code's hook events (the native vocabulary): the M3 → M16.5 arms, unchanged by M19.
fn native_event_to_state(event: &HookEvent) -> Option<WorkspaceState> {
    match event.hook_event_name.as_str() {
        "UserPromptSubmit" => Some(WorkspaceState::Running),
        // Stop = the turn ended. Which state that means depends on whether CC left any
        // backgrounded job running (M13.5 WP2): real outstanding work is BackgroundWork
        // ("control returned, work outstanding"), none is plain Idle. An artifact watch
        // alone is not work (M16.5 WP4) — see `stop_leaves_background_work`, which also
        // carries the `None`-count degrade rule.
        "Stop" => Some(if stop_leaves_background_work(event) {
            WorkspaceState::BackgroundWork
        } else {
            WorkspaceState::Idle
        }),
        // The answer-resume signal: a tool call (incl. AskUserQuestion) finished and
        // CC resumed working — clears a stuck AwaitingInput (QoL-WP2 Phase 1).
        "PostToolUse" => Some(WorkspaceState::Running),
        // AwaitingInput only for genuine input-needed notifications (QoL-WP2 Phase 2);
        // an informational Notification (idle_prompt / auth_success / …) is a no-op so
        // it doesn't flip a busy dot blue.
        "Notification" => {
            if notification_awaits_input(event.notification_type.as_deref()) {
                Some(WorkspaceState::AwaitingInput)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The short, stable label for a [`WorkspaceState`] used by the WP1 status-channel
/// telemetry (`status_log`). Matches the serde `snake_case` rendering so a log line
/// and the wire DTO read the same. Kept here next to the enum so a future variant/
/// rename updates both in one place.
pub(crate) fn state_label(state: WorkspaceState) -> &'static str {
    match state {
        WorkspaceState::Idle => "idle",
        WorkspaceState::Running => "running",
        WorkspaceState::AwaitingInput => "awaiting_input",
        WorkspaceState::BackgroundWork => "background_work",
        WorkspaceState::Unknown => "unknown",
    }
}

/// Why a workspace is showing as needing the operator even though its hook-derived
/// [`WorkspaceState`] says otherwise (M16.5 WP4). A **display overlay**, never a state:
/// it changes what the dot, PiP and tray SHOW, and nothing a guard reads.
///
/// ⚠️ Set only by [`commands::workspace_status_promote`], which only the workflow-gated
/// frontend invokes. The broadcaster never derives one from a hook event, so with the M10.9
/// gate OFF it never appears and the DTO is byte-identical to before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attention {
    /// The turn stopped at the workflow's `feature-verify-human` pause (operator ruling,
    /// M16.5 WP1: EVERY verify-human pause reads blue, with or without background work).
    VerifyHuman,
}

/// M17 WP4 (AC-6) — why a REMOTE workspace's dot cannot be trusted right now: its terminal is
/// not attached (the host link is down, or a re-attach is pending). A **display field**, like
/// [`Attention`], never a fifth state: the tile and PiP row show the last state's hue dimmed with a
/// broken-link glyph, and nothing a guard reads changes. ⚠️ [`display_state`] ignores it on
/// purpose, so the tray folds the UNDERLYING state (a lost session that was awaiting input still
/// needs the operator, who has to reconnect to answer it).
///
/// Not a workflow-gated surface: remote status is core, so it shows with the M10.9 gate OFF too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkOverlay {
    pub status: LinkOverlayStatus,
    /// The host as a person would say it (`cc_session::short_host`), for the tooltip.
    pub host: String,
}

/// What [`LinkOverlay`] says about the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkOverlayStatus {
    /// Not attached, and Claudesk is reconnecting on its own (WP4).
    ///
    /// ⚠️ The only status. WP4 reserved a `Detached` arm for a "detached tile"; M17 WP5 ruled
    /// there is none (operator, spec Q2: "simply detach and quit; the tile is gone"), so it was
    /// removed (AC-4.5).
    Reconnecting,
}

/// One edge of a remote session's terminal, as the link overlay sees it (M17 WP4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkEdge {
    /// The terminal ended and the session is reconnecting: the overlay goes ON.
    Lost,
    /// A new terminal is attached: the overlay goes OFF and the workspace reads Unknown until its
    /// next hook event (AC-6.3: missed events are not replayed or guessed).
    Attached,
    /// The session ended (closed, or the reconnect gave up): any overlay goes OFF.
    Ended,
}

/// The seam a remote session reports its [`LinkEdge`]s through (the WP3 review's emitter-seam
/// rule: a new emit inside `RemoteShared` goes through an injected sink, driven by a test). Built by
/// `commands::link_edge_sink` for the app; [`apply_link_edge`] is its testable body.
pub type LinkEdgeSink = std::sync::Arc<dyn Fn(LinkEdge) + Send + Sync>;

/// Apply one [`LinkEdge`] for the remote row keyed `key` to the registry under its lock, then emit
/// the resulting update (if any) with the lock RELEASED. The body of the app's
/// [`LinkEdgeSink`], split out so a test drives it with a real registry and a recording `emit`.
pub fn apply_link_edge(
    registry: &Mutex<WorkspaceRegistry>,
    key: &str,
    host: &str,
    edge: LinkEdge,
    emit: &dyn Fn(&WorkspaceStatusUpdate),
) {
    let update = {
        let mut reg = match registry.lock() {
            Ok(r) => r,
            Err(poisoned) => poisoned.into_inner(),
        };
        let link = match edge {
            LinkEdge::Lost => Some(LinkOverlay {
                status: LinkOverlayStatus::Reconnecting,
                host: host.to_string(),
            }),
            LinkEdge::Attached | LinkEdge::Ended => None,
        };
        reg.set_link_overlay(key, link)
    };
    if let Some(u) = update {
        emit_settled(registry, u, &|u| {
            emit(u);
            Ok(())
        })
        .ok();
    }
}

/// How many corrective re-emits [`emit_settled`] makes before giving up (it says so on stderr).
/// Each one needs the registry to have changed again since the last read, so a real burst ends in
/// one or two.
const SETTLE_CAP: usize = 8;

/// Emit `first`, then make sure the LAST update on the wire for its workspace is the registry's
/// current view (paydown-2026-11-27 WP10, `…-M17WP4-STALE-OVERLAY-EMIT-RACE`).
///
/// Every emit site decides under the registry lock and emits after releasing it, so two threads
/// (the hook drain and a remote session's link edge) can deliver in the opposite order to the one
/// they decided in. A surface would then keep showing the superseded update (a dimmed tile after
/// `Attached`, or Unknown after a newer hook event) until the next event. So after each emit this
/// re-reads [`WorkspaceRegistry::current_view`] and, while it differs, emits the view.
///
/// ⚠️ **No lock is held across `emit`.** The tray's listener runs inside it and swaps its icon on
/// the main thread, and `workspace_status_promote` is a main-thread command that emits too: a lock
/// held across that is the freeze in `docs/lessons/pip-nspanel-main-thread.md`. A wire sequence
/// that consumers compare would also work, but it would touch every consumer.
///
/// ⚠️ A corrective emit has its turn markers CLEARED ([`WorkspaceRegistry::current_view`]), so a
/// raw-stream consumer never sees a second turn start or end. The comparison ignores the markers
/// for the same reason. Stops at the first failed emit and returns its error.
pub fn emit_settled(
    registry: &Mutex<WorkspaceRegistry>,
    first: WorkspaceStatusUpdate,
    emit: &dyn Fn(&WorkspaceStatusUpdate) -> Result<(), String>,
) -> Result<(), String> {
    let mut next = first;
    for _ in 0..=SETTLE_CAP {
        emit(&next)?;
        let view = {
            let reg = match registry.lock() {
                Ok(r) => r,
                Err(poisoned) => poisoned.into_inner(),
            };
            reg.current_view(&next.workspace_id)
        };
        match view {
            Some(v) if !same_view(&v, &next) => next = v,
            // Settled, or the workspace is gone (closed): nothing newer to show.
            _ => return Ok(()),
        }
    }
    eprintln!(
        "[claudesk] status-broadcaster: {} did not settle after {SETTLE_CAP} re-emits",
        next.workspace_id
    );
    Ok(())
}

/// `a` and `b` show the same thing on every surface: equal apart from the turn markers.
fn same_view(a: &WorkspaceStatusUpdate, b: &WorkspaceStatusUpdate) -> bool {
    let bare = |u: &WorkspaceStatusUpdate| WorkspaceStatusUpdate {
        is_turn_start: None,
        is_turn_end: None,
        ..u.clone()
    };
    bare(a) == bare(b)
}

/// The status update broadcast on the `workspace-status` Tauri event — the single
/// DTO every status surface consumes.
///
/// Field names are **snake_case verbatim** (NO `rename_all`); WP6's TS type mirrors
/// them exactly. `last_event_at` carries the hook-side send time (`HookEvent.timestamp`,
/// epoch ms) when present; `last_output_snippet` carries the event's `prompt`
/// (`UserPromptSubmit`) or `message` (`Notification`) when present; `notification_type`
/// carries the `Notification` subtype (QoL-WP2); `is_turn_start` marks the one event that
/// begins a CC turn (M13.5 WP3). All four are `Option` and `skip_serializing_if`-omitted
/// when absent so the wire shape is minimal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceStatusUpdate {
    /// The registry id of the workspace this event belongs to.
    pub workspace_id: String,
    /// The derived CC lifecycle state.
    pub state: WorkspaceState,
    /// Hook-side send time (epoch ms), if the event carried one.
    /// `#[serde(default)]` so a minimal wire payload (the field omitted by
    /// `skip_serializing_if`) still deserializes for the in-process tray consumer (M7).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub last_event_at: Option<u64>,
    /// The event's prompt/message text, if present (telemetry for the surface).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub last_output_snippet: Option<String>,
    /// The `Notification` subtype (`permission_prompt` / `idle_prompt` / …), if the
    /// event carried one (QoL-WP2). Telemetry/diagnostic for the surface — the
    /// AwaitingInput-vs-no-op gating decision is made backend-side in `event_to_state`,
    /// NOT by the frontend; this field is exposed so a surface can show *why* (e.g. a
    /// tooltip) without re-deriving.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub notification_type: Option<String>,
    /// `Some(true)` iff this event is the one that **begins a CC turn**
    /// (`UserPromptSubmit`) — M13.5 WP3, the turn-output-reorientation marker signal.
    ///
    /// ⚠️ **This field exists because `state` CANNOT express it.** [`event_to_state`] maps
    /// **two** different events to [`WorkspaceState::Running`]: `UserPromptSubmit` (a turn
    /// starts — once per turn) and `PostToolUse` (a turn resumes after a tool call — many
    /// times per turn). A consumer that infers "a turn started" from `state == Running`
    /// therefore fires on **every tool call**; in a measured p95 turn that is hundreds of
    /// spurious firings, not a graceful degradation. Same defect class as the M13.5 WP2
    /// CRITICAL that inferred "a `Stop` arrived" from `state == Idle`.
    ///
    /// Like `notification_type`, the classification is made **backend-side, here** so no
    /// surface re-derives it from a raw event name. Consumers must match this field, never
    /// `state`. ⚠️ And they must read it off the **raw event stream** — the frontend's
    /// `WorkspaceStatusMap` folds by workspace id, so consecutive events overwrite and
    /// "a turn started" is unrecoverable from the map.
    ///
    /// `None` (omitted on the wire) and `Some(false)` mean the same thing — not a turn
    /// start — so an older payload degrades to "no marker", never to a wrong one.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub is_turn_start: Option<bool>,
    /// `Some(true)` iff this event is the one that **ENDS a CC turn** (`Stop`) — M15 WP3,
    /// the workflow supervisor's trigger.
    ///
    /// ⚠️ **This is the `is_turn_start` mirror, and it exists for a SHARPER reason.** A
    /// consumer needing *"a `Stop` arrived"* cannot read `state`, because [`event_to_state`]
    /// maps `Stop` to **TWO** states: [`WorkspaceState::Idle`] and — when
    /// `background_task_count > 0` — [`WorkspaceState::BackgroundWork`]. Matching only
    /// `Idle` is precisely the shipped-CRITICAL shape from M13.5 WP2
    /// (`[[derived-state-is-not-a-proxy-for-its-event]]`): when a closed enum gains a
    /// member, every consumer of a SIBLING literal must be swept, and the failure mode is a
    /// silent hang — the supervisor simply never fires on a turn that ended with background
    /// work outstanding.
    ///
    /// Classifying it **backend-side, here** is what makes that unrepeatable: the rule has
    /// one home ([`event_is_turn_end`]), and a future third `Stop`-mapped state updates that
    /// predicate rather than every consumer.
    ///
    /// ⚠️ Consumers must read this off the **RAW event stream**, never the frontend's folded
    /// `WorkspaceStatusMap` — the map overwrites by workspace id, so two consecutive `Stop`s
    /// are indistinguishable in it
    /// (`[[workspace-status-map-collapses-consecutive-events]]`).
    ///
    /// ⚠️ **A turn ending in `BackgroundWork` gets no LATER completion event** — do not wait
    /// for one, and do not add a PID-polling watchdog (probed and rejected). This marker is
    /// the only turn-end signal such a turn will ever produce.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub is_turn_end: Option<bool>,
    /// The CC session id this event came from — the uuid that disambiguates **two CC
    /// sessions running in the same directory tree**. M15 WP3.
    ///
    /// ⚠️ **This value was already arriving and was being DROPPED here.** The hook parses it
    /// into [`HookEvent::session_id`], but every DTO built before M15 WP3 discarded it, so
    /// the only workspace key on the wire was the one [`WorkspaceRegistry::resolve`]
    /// derives from `cwd` — and that registry is a **1:1 `by_path` map** whose `resolve_cwd`
    /// returns a **single** id by longest-path-ancestor match. Two CC sessions in one tree
    /// therefore collapse onto one workspace and are indistinguishable
    /// (`SURFACE-2026-08-21-STATUS-PATH-KEYS-ON-CWD-ALONE-COLLAPSING-SESSIONS`).
    ///
    /// Threading it through does not by itself fix the collapse — `workspace_id` is still
    /// cwd-derived — but it puts the disambiguator **on the wire**, which is what lets the
    /// supervisor address a turn by the session that produced it rather than by the
    /// directory it happened to run in.
    ///
    /// Empty string on the wire is treated as absent (the hook's `#[serde(default)]` yields
    /// `""` for a payload that omits the key), so a degraded payload loses the id rather
    /// than inventing one.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub session_id: Option<String>,
    /// The display overlay, if one is live for this workspace (M16.5 WP4). ⚠️ Surfaces that
    /// answer "what colour / does this need me?" read it through [`display_state`] (Rust)
    /// or `displayStateFor` (TS). Guards that protect in-flight work (close/quit, respawn)
    /// read `state` and must NOT read this: a verify-human pause has nothing in flight
    /// (operator ruling Q1, "color only").
    ///
    /// Absent (omitted on the wire) for every hook-derived update, which is what keeps the
    /// gate-OFF DTO byte-identical.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub attention: Option<Attention>,
    /// The link overlay, while a REMOTE workspace's terminal is not attached (M17 WP4, AC-6).
    /// Display only, like `attention`: surfaces dim the dot and show a broken-link glyph; guards
    /// keep reading `state`. Absent (omitted on the wire) for every local workspace and every
    /// attached remote one, so those DTOs are byte-identical to before.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub link: Option<LinkOverlay>,
}

/// Maps a canonicalized project path → its `workspace_id`. The cwd→workspace seam:
/// WP4 defines + tests it; WP6 wires open→[`register`](Self::register) /
/// close→[`deregister`](Self::deregister). Held in Tauri managed state behind a
/// `Mutex` (see [`SharedRegistry`]) so the drain thread and a future WP6 command
/// share one instance. Empty at launch — WP4 emits nothing until WP6 registers a
/// workspace.
#[derive(Debug, Default)]
pub struct WorkspaceRegistry {
    /// canonicalized-project-path-string (a remote row's `ssh://host/path` key, unchanged) →
    /// the workspace and the scope its events route in.
    by_path: HashMap<String, Registered>,
    /// A remote row's PHYSICAL path on its host, by its `ssh://` key, when the stored path reaches
    /// the folder through a symlink (M17 WP4, AC-3.3). CC reports a physical cwd, so the row's
    /// events match this as well as the stored path. Set at each remote spawn; kept apart from
    /// `by_path` because the spawn and `workspace_register` race, and it only ever applies to
    /// its own key's workspace, so a stale entry is harmless.
    remote_realpaths: HashMap<String, String>,
    /// Each open workspace's LAST EMITTED hook-derived update, plus any live display
    /// overlay (M16.5 WP4). The compare-and-set in [`promote`](Self::promote) reads it, so a
    /// promotion decided for a `Stop` can never overwrite a newer event.
    last_emitted: HashMap<String, LastEmitted>,
}

/// One open workspace in the registry (M17 WP4).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Registered {
    workspace_id: String,
    route: Route,
    /// The agent CLI this workspace runs (M19 WP5). An event routes here only if its own agent
    /// (`agent::event_agent`) is the same, so a CC session at an `agy` workspace's directory never
    /// moves its dot, nor the reverse (`arch/agent-clis.md` §C).
    agent: Agent,
}

/// Where a workspace's hook events come from, derived from its registry key (M17 WP4, AC-3.1).
/// An event matches only workspaces of its own scope: no origin → [`Route::Local`] only; an
/// origin → only the [`Route::Remote`] workspaces of the host with that origin.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Route {
    /// A local project: its canonical path.
    Local(String),
    /// A remote row: `hook_origin(host)` and the remote path, never canonicalized locally.
    Remote { origin: String, path: String },
    /// A remote key with no host or path (not storable; defensive). Matches no event.
    Unroutable,
}

impl Route {
    fn for_key(key: &str) -> Self {
        if !crate::config_store::is_remote_key(key) {
            return Route::Local(key.to_string());
        }
        match crate::config_store::split_remote_key(key) {
            Some((host, path)) => Route::Remote {
                origin: crate::remote_cmd::hook_origin(host),
                path: path.to_string(),
            },
            None => Route::Unroutable,
        }
    }

    /// The path an event's cwd is matched against, if this route is in `origin`'s scope.
    fn path_in_scope(&self, origin: Option<&str>) -> Option<&str> {
        match (self, origin) {
            (Route::Local(p), None) => Some(p),
            (Route::Remote { origin: o, path }, Some(e)) if o == e => Some(path),
            _ => None,
        }
    }
}

/// What the registry remembers about one workspace's latest emitted update (M16.5 WP4).
#[derive(Debug, Clone, PartialEq, Eq)]
struct LastEmitted {
    /// The hook-derived update exactly as emitted. Never carries an overlay itself.
    update: WorkspaceStatusUpdate,
    /// The overlay currently shown on top of it, if any.
    attention: Option<Attention>,
    /// The link overlay currently shown on top of it, if any (M17 WP4). Survives hook events: a
    /// still-running remote CC can report over an Up link while its re-attach is pending.
    link: Option<LinkOverlay>,
}

/// The re-emit for an overlay change: `base` with `attention` set (or cleared).
///
/// ⚠️ **The turn markers are CLEARED, not copied.** `base` is usually the `Stop` itself,
/// and raw-stream consumers key on `is_turn_end` / `is_turn_start`
/// (`[[workspace-status-map-collapses-consecutive-events]]`). Copying them would make the
/// re-emit read as a SECOND turn end, so the supervisor would decide the same turn twice.
fn overlay_update(
    base: &WorkspaceStatusUpdate,
    attention: Option<Attention>,
    link: Option<LinkOverlay>,
) -> WorkspaceStatusUpdate {
    WorkspaceStatusUpdate {
        is_turn_start: None,
        is_turn_end: None,
        attention,
        link,
        ..base.clone()
    }
}

/// A workspace that has no observation (M17 WP4): the honest Unknown, with nothing carried over.
fn unknown_update(workspace_id: &str) -> WorkspaceStatusUpdate {
    WorkspaceStatusUpdate {
        workspace_id: workspace_id.to_string(),
        state: WorkspaceState::Unknown,
        last_event_at: None,
        last_output_snippet: None,
        notification_type: None,
        is_turn_start: None,
        is_turn_end: None,
        session_id: None,
        attention: None,
        link: None,
    }
}

/// The state a status SURFACE shows for an update: AwaitingInput while an overlay is live,
/// else the hook-derived state (M16.5 WP4). The tray's fold reads this; the TS mirror is
/// `displayStateFor`. ⚠️ Only display consumers may call it (see
/// [`WorkspaceStatusUpdate::attention`]).
///
/// ⚠️ It IGNORES [`WorkspaceStatusUpdate::link`] on purpose (M17 WP4, AC-6.2): the tray folds the
/// underlying state, so a lost remote session that was awaiting input keeps the alarm lit.
pub fn display_state(update: &WorkspaceStatusUpdate) -> WorkspaceState {
    match update.attention {
        Some(Attention::VerifyHuman) => WorkspaceState::AwaitingInput,
        None => update.state,
    }
}

impl WorkspaceRegistry {
    /// A fresh, empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an open workspace: its project path (canonicalized) → `workspace_id`.
    /// A path that fails to canonicalize (does not exist) is stored verbatim so an
    /// exact-string match can still resolve it (best-effort; the resolve side also
    /// canonicalizes, so a both-canonicalizable pair matches regardless).
    ///
    /// Called by WP6's `workspace_register` command (open → register). `agent` is the agent
    /// CLI the workspace runs (M19 WP5): REQUIRED, so no caller can register a workspace without
    /// saying which agent's events may move its dot.
    pub fn register(&mut self, project_path: &Path, workspace_id: String, agent: Agent) {
        let key = canonical_key(project_path);
        let route = Route::for_key(&key);
        self.by_path.insert(
            key,
            Registered {
                workspace_id,
                route,
                agent,
            },
        );
    }

    /// Deregister a closed workspace by its project path. Called by WP6's
    /// `workspace_deregister` command (close → deregister).
    pub fn deregister(&mut self, project_path: &Path) {
        let key = canonical_key(project_path);
        if let Some(entry) = self.by_path.remove(&key) {
            // A closed workspace's overlay must not outlive it (M16.5 WP4).
            self.last_emitted.remove(&entry.workspace_id);
        }
        // Nor its alias: the next open's spawn records a fresh one (paydown-2026-11-27 WP10).
        self.remote_realpaths.remove(&key);
    }

    /// Record the physical path of the remote row keyed `key` (AC-3.3), as the row's latest spawn
    /// found it. `None` (no symlink, or no usable answer) REMOVES any alias an earlier spawn
    /// recorded, so events from a folder the row no longer reaches stop routing to it
    /// (paydown-2026-11-27 WP10).
    pub fn set_remote_realpath(&mut self, key: &str, real: Option<String>) {
        match real {
            Some(real) => {
                self.remote_realpaths.insert(key.to_string(), real);
            }
            None => {
                self.remote_realpaths.remove(key);
            }
        }
    }

    /// The workspace registered under exactly `project_path` (its key, local or remote), for
    /// the close path (M17 WP4). ⚠️ Not [`resolve`](Self::resolve): that routes an EVENT's cwd
    /// within one origin's scope, so a remote key would never resolve through it.
    pub fn workspace_id_for(&self, project_path: &Path) -> Option<String> {
        self.by_path
            .get(&canonical_key(project_path))
            .map(|e| e.workspace_id.clone())
    }

    /// Remember an update the drain loop is about to emit (M16.5 WP4). It replaces the
    /// previous record, which is what clears any overlay on the workspace's next
    /// state-mapped hook event.
    pub fn record_emitted(&mut self, update: &WorkspaceStatusUpdate) {
        // M17 WP4: the link overlay is NOT cleared by a hook event (see `LastEmitted::link`).
        let link = self.link_of(&update.workspace_id);
        self.last_emitted.insert(
            update.workspace_id.clone(),
            LastEmitted {
                update: WorkspaceStatusUpdate {
                    link: None,
                    ..update.clone()
                },
                attention: None,
                link,
            },
        );
    }

    /// What every surface should show for `workspace_id` right now: its last recorded update with
    /// any live display and link overlay on top, turn markers CLEARED (a re-emit of it must never
    /// read as a second turn start or end). `None` for a workspace with no record (closed, or never
    /// observed). [`emit_settled`] compares what it emitted against this.
    pub fn current_view(&self, workspace_id: &str) -> Option<WorkspaceStatusUpdate> {
        self.last_emitted
            .get(workspace_id)
            .map(|e| overlay_update(&e.update, e.attention, e.link.clone()))
    }

    /// [`current_view`](Self::current_view) of EVERY workspace with a record, for a surface that
    /// mounts after the events it would have folded (2026-12-15). The PiP webview is built on its
    /// first show, and WebKit reloads it if its process dies, so its event-folded map starts empty
    /// long after the workspaces' last events: a quiet state (a long tool call, background work,
    /// a pending question) read as Unknown grey until the next event. A workspace with no record
    /// yet is absent, which leaves it Unknown, the same honest default.
    pub fn snapshot(&self) -> Vec<WorkspaceStatusUpdate> {
        self.last_emitted
            .keys()
            .filter_map(|id| self.current_view(id))
            .collect()
    }

    /// The live link overlay of `workspace_id`, if any (M17 WP4). The drain stamps it onto every
    /// hook-derived update it emits for that workspace.
    pub fn link_of(&self, workspace_id: &str) -> Option<LinkOverlay> {
        self.last_emitted
            .get(workspace_id)
            .and_then(|e| e.link.clone())
    }

    /// Set (`Some`) or clear (`None`) the link overlay of the remote row keyed `key` (M17 WP4,
    /// AC-6.1/6.3). Returns the update to emit, or `None` for an unknown key or no change.
    /// - **On:** the last emitted update (or Unknown, before any event) re-emitted with the
    ///   overlay, turn markers cleared (`overlay_update`).
    /// - **Off:** the workspace reads **Unknown** until its next hook event; the old state and any
    ///   `attention` are dropped, because events missed while unattached are not replayed.
    pub fn set_link_overlay(
        &mut self,
        key: &str,
        link: Option<LinkOverlay>,
    ) -> Option<WorkspaceStatusUpdate> {
        let id = self
            .by_path
            .get(&canonical_key(Path::new(key)))?
            .workspace_id
            .clone();
        match link {
            Some(link) => {
                let entry = self
                    .last_emitted
                    .entry(id.clone())
                    .or_insert_with(|| LastEmitted {
                        update: unknown_update(&id),
                        attention: None,
                        link: None,
                    });
                if entry.link.as_ref() == Some(&link) {
                    return None;
                }
                entry.link = Some(link);
                Some(overlay_update(
                    &entry.update,
                    entry.attention,
                    entry.link.clone(),
                ))
            }
            None => {
                let entry = self.last_emitted.get_mut(&id)?;
                entry.link.take()?;
                let fresh = unknown_update(&id);
                *entry = LastEmitted {
                    update: fresh.clone(),
                    attention: None,
                    link: None,
                };
                Some(fresh)
            }
        }
    }

    /// Apply a display overlay to `workspace_id`, but ONLY if its last emitted update is
    /// still the `Stop` whose `last_event_at` is `stop_event_at` (M16.5 WP4). Returns the
    /// update to emit, or `None` when refused.
    ///
    /// ⚠️ **Compare-and-set, because the decision is slow.** The frontend decides after the
    /// transcript-flush wait and up to ~3 s of adjudication. If the operator replied in that
    /// window, the newer `UserPromptSubmit` is the last record and the stale promotion must
    /// not turn a Running dot blue. Refused too: an unknown workspace, and a record that is
    /// not a turn end.
    pub fn promote(
        &mut self,
        workspace_id: &str,
        stop_event_at: u64,
        attention: Attention,
    ) -> Option<WorkspaceStatusUpdate> {
        let entry = self.last_emitted.get_mut(workspace_id)?;
        let is_that_stop = entry.update.is_turn_end == Some(true)
            && entry.update.last_event_at == Some(stop_event_at);
        if !is_that_stop {
            return None;
        }
        entry.attention = Some(attention);
        Some(overlay_update(
            &entry.update,
            Some(attention),
            entry.link.clone(),
        ))
    }

    /// Clear every live overlay (M16.5 WP4), returning one re-emit per cleared workspace.
    /// The frontend calls this when the M10.9 gate turns OFF, so "OFF = byte-identical"
    /// holds immediately rather than at each workspace's next event.
    pub fn clear_attention(&mut self) -> Vec<WorkspaceStatusUpdate> {
        self.last_emitted
            .values_mut()
            .filter(|e| e.attention.is_some())
            .map(|e| {
                e.attention = None;
                overlay_update(&e.update, None, e.link.clone())
            })
            .collect()
    }

    /// Resolve an event's `(origin, cwd)` to a `workspace_id`, or `None` if no open workspace
    /// matches (the event is then dropped, not an error).
    ///
    /// **Scope first (M17 WP4, AC-3.1).** An event with no `origin` matches only LOCAL
    /// workspaces; one with an origin matches only the remote workspaces of the host whose
    /// `hook_origin` it is. So a remote session at `/Users/u/proj` can never light a local
    /// tile at the same path, nor the reverse, nor host A's event host B's tile. A remote
    /// event's cwd is matched as-is: it is a path on ANOTHER machine, so local
    /// canonicalization would resolve it against the wrong disk (AC-3.4).
    ///
    /// **Ancestor / longest-prefix matching (WP2 fix).** A CC turn's shell cwd may have
    /// descended into a *subdirectory* of the workspace root (e.g. `cd src-tauri`), so an
    /// event's `cwd` is the workspace root OR any descendant of it. We canonicalize the
    /// `cwd` the same way [`register`](Self::register) canonicalized the stored key (so
    /// symlinks / `.` / relative segments don't defeat the match — M2 WP11 lesson), then
    /// return the workspace whose registered key is the **longest** path-ancestor of (or
    /// equal to) the cwd. Longest wins so a nested inner workspace beats its outer parent.
    ///
    /// Before this fix `resolve_cwd` did an exact-equality lookup, so a `Stop` fired from a
    /// subdir resolved to `None` → the idle transition was dropped → the dot stuck on
    /// `Running` (telemetry-confirmed in prod 2026-06-27).
    ///
    /// Matching is on **path components** (via [`is_path_ancestor`]), NOT raw string
    /// prefix — so a registered `/a/src` never spuriously matches a cwd of `/a/src-tauri`.
    ///
    /// **Agent-matched (M19 WP5, `arch/agent-clis.md` §C).** Only workspaces registered with the
    /// event's own `agent` are candidates, and that filter runs BEFORE the longest-prefix rank: an
    /// `agy` event inside a CC workspace nested in an `agy` one reaches the outer `agy` workspace,
    /// never the inner CC one.
    pub fn resolve(&self, origin: Option<&str>, cwd: &str, agent: Agent) -> Option<String> {
        let key = match origin {
            None => canonical_key(Path::new(cwd)),
            Some(_) => cwd.to_string(),
        };
        let cwd_path = Path::new(&key);
        self.by_path
            .iter()
            .filter(|(_, e)| e.agent == agent)
            .filter_map(|(k, e)| Some((k, e, e.route.path_in_scope(origin)?)))
            // A remote row matches its physical path too (AC-3.3); a local row has no alias.
            .flat_map(|(k, e, path)| {
                let alias = matches!(e.route, Route::Remote { .. })
                    .then(|| self.remote_realpaths.get(k))
                    .flatten();
                std::iter::once(path)
                    .chain(alias.map(String::as_str))
                    .map(move |p| (p, &e.workspace_id))
            })
            .filter(|(registered, _)| is_path_ancestor(Path::new(registered), cwd_path))
            // Longest registered key wins (nearest enclosing workspace). Rank by path-
            // component count — the precise depth measure. (A string-length proxy also
            // works here since every candidate is an ancestor of the same cwd, but counting
            // components says exactly what we mean and can't be skewed by a trailing slash.)
            .max_by_key(|(registered, _)| Path::new(registered).components().count())
            .map(|(_, ws)| ws.clone())
    }

    /// Number of currently-registered (open) workspaces. This IS the open-workspace
    /// set the broadcaster uses — `register` fires on workspace open, `deregister` on
    /// close — so its length is "how many workspaces are open right now." Read by the
    /// PiP auto-summon guard (M6 WP9): at zero open workspaces, blurring must NOT summon
    /// an empty PiP. Previously `#[cfg(test)]`-only (an inspection helper); un-gated now
    /// that it has a runtime caller.
    pub fn len(&self) -> usize {
        self.by_path.len()
    }

    /// The canonicalized project paths of every currently-open workspace.
    ///
    /// M12 WP2 (P2.3): the app-quit teardown must clear the unclean flag for every open
    /// workspace, but it only has *session ids* — `PtyCcSession` does not retain its
    /// project path (it is consumed as the PTY's cwd at spawn). This registry is the one
    /// place that already holds the open-workspace path set, so app-quit reads it here
    /// rather than a second path map being introduced to duplicate it.
    ///
    /// Returns [`canonical_key`] forms: the same form `register` stored, and the same form
    /// the flag was keyed under at spawn. That agreement holds because the flag store
    /// canonicalizes too (`session_state::key_for`), NOT because the frontend does: its
    /// `canonicalizeProjectPath` only normalizes the string (no symlink resolution). A
    /// consumer that compares these keys against stored or frontend paths must canonicalize
    /// its side as well (`config_store::touch_closed` does).
    pub fn open_project_paths(&self) -> Vec<String> {
        self.by_path.keys().cloned().collect()
    }
}

/// Whether `ancestor` is the same path as `descendant` OR a path-ancestor of it, matched
/// on **path components** (not raw string prefix). `Path::starts_with` does exactly this:
/// `/a/src` is NOT an ancestor of `/a/src-tauri` (component `src` ≠ `src-tauri`), but it
/// IS an ancestor of `/a/src/lib`. The equal case (`ancestor == descendant`) counts as an
/// ancestor so a cwd exactly at the workspace root still resolves. Boundary-safety here is
/// load-bearing — the WP2 fix must never spuriously match a sibling dir whose name merely
/// shares a string prefix with a registered workspace.
pub(crate) fn is_path_ancestor(ancestor: &Path, descendant: &Path) -> bool {
    descendant.starts_with(ancestor)
}

/// Canonicalize a path to its registry key. Falls back to the lossy string form when
/// `canonicalize` fails (e.g. the path no longer exists on disk) — a non-existent
/// `cwd` then simply won't match any canonicalized registered path and is dropped,
/// which is the intended "no open workspace" behavior. Never panics.
///
/// ⚠️ **M17: a remote key (`ssh://host/path`) is returned UNCHANGED, before any disk access.**
/// `Path::new("ssh://h/p")` is a *relative* path, so `canonicalize` would resolve it against the
/// process cwd and, if a `./ssh:/h/p` directory happened to exist there, return a LOCAL absolute
/// path, silently re-keying a remote workspace onto a local one. Doing the pass-through here,
/// at the root, covers every keyed store at once: `WorkspaceRegistry`, `touch_closed`, and the
/// unclean flag's `session_state::key_for`. Pinned by
/// `canonical_key_passes_a_remote_key_through_even_when_a_cwd_relative_match_exists`.
pub(crate) fn canonical_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if crate::config_store::is_remote_key(&raw) {
        return raw.into_owned();
    }
    match path.canonicalize() {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// Tauri-managed shared registry: a `Mutex` so the drain thread and WP6's
/// register/deregister command share one instance.
pub type SharedRegistry = Mutex<WorkspaceRegistry>;

/// The pure transform the drain thread runs per event: normalize → resolve cwd →
/// build the DTO. Returns `None` when the event is not a mapped lifecycle event OR
/// its `cwd` matches no open workspace (both = drop, not error). Kept pure (no
/// `AppHandle`, no IO) so the whole transform unit-tests without a Tauri app — the
/// drain thread's only un-testable line is the `app.emit` of the returned `Some`.
/// ⚠️ **The two hook-stream consumers filter DIFFERENTLY, and the asymmetry is deliberate.**
/// An event whose `cwd` matches no open workspace is **DROPPED here** — a status dot needs a
/// workspace to belong to, so an unmatchable event has no surface. The `time_store` drain
/// (`time_store::commands::drain_loop`) deliberately does **NOT** filter by workspace: time
/// analytics is machine-global by design and records every Claude Code session on the machine,
/// including projects Claudesk has never opened. ⚠️ THIS machine only: since M17 WP4 it refuses
/// any event carrying an `origin` (a remote host's session) in `write_gated`. Neither side used
/// to say so, which reads as one of them being buggy.
/// (`SURFACE-2026-08-01-TWO-HOOK-DRAINS-FILTER-DIFFERENTLY-UNDOCUMENTED`.)
pub fn to_update(event: &HookEvent, registry: &WorkspaceRegistry) -> Option<WorkspaceStatusUpdate> {
    let state = event_to_state(event)?;
    let workspace_id = resolve_event(registry, event)?;
    let last_output_snippet = event.prompt.clone().or_else(|| event.message.clone());
    Some(WorkspaceStatusUpdate {
        workspace_id,
        state,
        last_event_at: event.timestamp,
        last_output_snippet,
        notification_type: event.notification_type.clone(),
        is_turn_start: Some(event_is_turn_start(event)),
        is_turn_end: Some(event_is_turn_end(event)),
        // ⚠️ Empty means absent — the hook's `#[serde(default)]` yields `""` for a payload
        // that omits the key, and an empty-string session id is not a usable address.
        session_id: Some(event.session_id.clone()).filter(|s| !s.is_empty()),
        // A hook event never carries an overlay; only `promote` sets one.
        attention: None,
        // The drain stamps a live link overlay on (`drain_step`); `to_update` never invents one.
        link: None,
    })
}

/// Resolve an event to its workspace by `(origin, cwd, agent)` (M19 WP5). A line tagged with an
/// agent this build does not know resolves to nothing (`agent::event_agent`).
fn resolve_event(registry: &WorkspaceRegistry, event: &HookEvent) -> Option<String> {
    let agent = crate::agent::event_agent(event.agent.as_deref())?;
    registry.resolve(event.origin.as_deref(), &event.cwd, agent)
}

/// One drained hook event against the registry, under the caller's lock (M17 WP4, extracted from
/// the drain loop so a test drives it): the mapped state and resolved id (for telemetry) and the
/// update to emit, RECORDED before it is returned (the M16.5 WP4 compare-and-set needs that) and
/// stamped with the workspace's live link overlay, so a hook event during a pending re-attach does
/// not clear it on the surfaces.
pub fn drain_step(
    reg: &mut WorkspaceRegistry,
    event: &HookEvent,
) -> (
    Option<WorkspaceState>,
    Option<String>,
    Option<WorkspaceStatusUpdate>,
) {
    let mapped = event_to_state(event);
    let resolved = resolve_event(reg, event);
    let mut update = to_update(event, reg);
    if let Some(u) = update.as_mut() {
        u.link = reg.link_of(&u.workspace_id);
        reg.record_emitted(u);
    }
    (mapped, resolved, update)
}

/// Is this the hook event that **begins a CC turn**? M13.5 WP3.
///
/// `UserPromptSubmit` and nothing else. ⚠️ In particular **NOT `PostToolUse`**, even though
/// [`event_to_state`] maps both to [`WorkspaceState::Running`] — `PostToolUse` is the
/// *resume* signal and fires many times within a single turn. That collision is the entire
/// reason `WorkspaceStatusUpdate::is_turn_start` exists rather than a consumer reading
/// `state`; see that field's docs.
///
/// Kept as a named predicate (mirroring [`notification_awaits_input`]) so the rule has ONE
/// home and a test can pin it directly.
///
/// ⚠️ **A prompt typed mid-turn fires this at ENQUEUE, not when CC starts it, and that is KEPT
/// by measurement** (M16.5 WP4). CC fires no `Stop` on an Esc interrupt (0 of 16), so the
/// "no `Stop` since the last submit" discriminator would also drop the marker on every prompt
/// after an Esc (0 of 8 kept). The safe variant catches only 6 of 34 queued prompts. The
/// measurements and the upstream ask: `arch/status-channel-and-surfaces.md` §A.5, "Queued prompts".
/// Do not change this without new data.
pub fn event_is_turn_start(event: &HookEvent) -> bool {
    has_turn_markers(event) && event.hook_event_name == "UserPromptSubmit"
}

/// M19 WP5: does this line's agent get turn markers at all (`turn_markers` cap)? An `agy` line never
/// starts or ends a CC turn: its vocabulary has a `Stop` of its own, and reading it as a turn end
/// would hand the supervisor (which keys on `is_turn_end`) an `agy` turn. A line tagged with an
/// unknown agent gets none either. Untagged CC lines: unchanged. The supervisor is closed a second
/// way too: `workspaceSurfaces(…, agy)` gives `supervisor: false` (WP4).
fn has_turn_markers(event: &HookEvent) -> bool {
    crate::agent::event_agent(event.agent.as_deref())
        .is_some_and(|a| crate::agent::agent_caps(a).turn_markers)
}

/// Is this the hook event that **ENDS a CC turn**? M15 WP3.
///
/// `Stop` and nothing else — ⚠️ **irrespective of which state it maps to.** This is the
/// whole point of the predicate: [`event_to_state`] sends `Stop` to [`WorkspaceState::Idle`]
/// *or* [`WorkspaceState::BackgroundWork`] depending on `background_task_count`, so a
/// consumer that asks "did a turn end?" by matching a state matches only one of the two and
/// silently never fires on the other
/// (`[[derived-state-is-not-a-proxy-for-its-event]]` — the M13.5 WP2 shipped CRITICAL).
///
/// ⚠️ Deliberately keyed on the **event name**, not on the state and not on
/// `background_task_count`. A turn that ends with background work outstanding has still
/// ENDED — the supervisor's trigger is the turn boundary, and `BackgroundWork` produces no
/// later completion event to wait for. Gating on the count here would reintroduce exactly
/// the hole this predicate closes.
///
/// Kept as a named predicate (mirroring [`event_is_turn_start`] and
/// [`notification_awaits_input`]) so the rule has ONE home: if upstream ever maps a third
/// state off `Stop`, this function is the only edit.
pub fn event_is_turn_end(event: &HookEvent) -> bool {
    has_turn_markers(event) && event.hook_event_name == "Stop"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(name: &str, cwd: &str) -> HookEvent {
        HookEvent {
            hook_event_name: name.to_string(),
            session_id: "s".to_string(),
            cwd: cwd.to_string(),
            timestamp: None,
            prompt: None,
            message: None,
            notification_type: None,
            // M9 WP2 time-analytics fields — absent on the status-path fixtures.
            prompt_length_chars: None,
            tool_use_id: None,
            tool_name: None,
            agent_type: None,
            source: None,
            reason: None,
            background_task_count: None,
            background_task_types: None,
            origin: None,
            agent: None,
            fully_idle: None,
        }
    }

    /// A `Notification` event carrying a specific `notification_type` (QoL-WP2 gating).
    fn notif(notification_type: Option<&str>, cwd: &str) -> HookEvent {
        HookEvent {
            hook_event_name: "Notification".to_string(),
            session_id: "s".to_string(),
            cwd: cwd.to_string(),
            timestamp: None,
            prompt: None,
            message: Some("a notification".to_string()),
            notification_type: notification_type.map(str::to_string),
            prompt_length_chars: None,
            tool_use_id: None,
            tool_name: None,
            agent_type: None,
            source: None,
            reason: None,
            background_task_count: None,
            background_task_types: None,
            origin: None,
            agent: None,
            fully_idle: None,
        }
    }

    // ---- event_to_state: the 3 mapped events + unknown → None ----

    #[test]
    fn user_prompt_submit_maps_to_running() {
        assert_eq!(
            event_to_state(&ev("UserPromptSubmit", "/p")),
            Some(WorkspaceState::Running)
        );
    }

    #[test]
    fn stop_maps_to_idle() {
        assert_eq!(
            event_to_state(&ev("Stop", "/p")),
            Some(WorkspaceState::Idle)
        );
    }

    #[test]
    fn notification_maps_to_awaiting_input() {
        // A Notification with NO notification_type (older CC / untyped) → AwaitingInput
        // (the conservative honest default).
        assert_eq!(
            event_to_state(&ev("Notification", "/p")),
            Some(WorkspaceState::AwaitingInput)
        );
    }

    // ---- M19 WP5: the agy arm (arch/agent-clis.md §C) ----

    /// An `agy`-tagged line, as WP6's script will write it.
    fn agy(name: &str, tool: Option<&str>, fully_idle: Option<bool>) -> HookEvent {
        HookEvent {
            agent: Some(crate::agent::AGENT_AGY.to_string()),
            tool_name: tool.map(str::to_string),
            fully_idle,
            ..ev(name, "/p")
        }
    }

    #[test]
    fn agy_arm_maps_each_table_row() {
        use WorkspaceState::*;
        for (event, want) in [
            (agy("PreInvocation", None, None), Running),
            (agy("PreToolUse", Some("ask_question"), None), AwaitingInput),
            (agy("PostToolUse", Some("ask_question"), None), Running),
            (agy("Stop", None, Some(true)), Idle),
            (agy("Stop", None, Some(false)), BackgroundWork),
            // Not in §C's table (an assumed default, WP5 plan): absent `fully_idle` is Idle, the
            // CC missing-count degrade rule.
            (agy("Stop", None, None), Idle),
        ] {
            assert_eq!(event_to_state(&event), Some(want), "{event:?}");
        }
    }

    /// ⚠️ The fall-through guard. Every input here is one the CC arms WOULD map to a state
    /// (`PostToolUse` → Running, `Notification` → AwaitingInput, `Stop` → Idle,
    /// `UserPromptSubmit` → Running), so a Table miss that fell through to them fails this test.
    #[test]
    fn an_unlisted_agy_event_gives_no_update_and_never_reaches_the_cc_arms() {
        for event in [
            agy("PostToolUse", Some("run_command"), None),
            agy("PreToolUse", Some("run_command"), None),
            agy("PostToolUse", None, None),
            agy("Notification", None, None),
            agy("UserPromptSubmit", None, None),
            agy("PostInvocation", None, None),
            agy("SessionStart", None, None),
        ] {
            assert!(
                native_event_to_state(&event).is_some()
                    || ["PostInvocation", "SessionStart", "PreToolUse"]
                        .contains(&event.hook_event_name.as_str()),
                "fixture premise: {event:?}"
            );
            assert_eq!(event_to_state(&event), None, "{event:?}");
        }
    }

    #[test]
    fn a_line_tagged_with_an_unknown_agent_gives_no_update() {
        for name in ["UserPromptSubmit", "Stop", "PostToolUse", "Notification"] {
            let event = HookEvent {
                agent: Some("codex".to_string()),
                ..ev(name, "/p")
            };
            assert_eq!(event_to_state(&event), None, "{name}");
        }
    }

    #[test]
    fn parse_line_reads_agent_and_fully_idle_and_their_absence() {
        let tagged = crate::hook_socket::parse_line(
            r#"{"agent":"agy","hook_event_name":"Stop","cwd":"/p","session_id":"c1","fully_idle":false,"timestamp":1}"#,
        )
        .unwrap();
        assert_eq!(tagged.agent.as_deref(), Some(crate::agent::AGENT_AGY));
        assert_eq!(tagged.fully_idle, Some(false));
        assert_eq!(
            event_to_state(&tagged),
            Some(WorkspaceState::BackgroundWork)
        );

        let plain = crate::hook_socket::parse_line(
            r#"{"hook_event_name":"Stop","cwd":"/p","session_id":"s1"}"#,
        )
        .unwrap();
        assert_eq!(plain.agent, None);
        assert_eq!(plain.fully_idle, None);

        // `""` reads as absent (the `origin` rule): an untagged CC line.
        let empty = crate::hook_socket::parse_line(
            r#"{"agent":"","hook_event_name":"Notification","cwd":"/p"}"#,
        )
        .unwrap();
        assert_eq!(empty.agent, None);
        assert_eq!(event_to_state(&empty), Some(WorkspaceState::AwaitingInput));
    }

    /// Run the REAL bundled `agy` hook script (M19 WP6) on one WP1 fixture payload, as Claudesk's
    /// own session (`CLAUDESK_AGY_SOCK` == `CLAUDESK_HOOK_SOCK`), with the event as `argv[1]` the
    /// way the registered command passes it, and return the line it writes to a real socket.
    /// `None` when the script forwards nothing (a filtered event). The `real_hook_line` pattern;
    /// it replaced WP5's test-only copy of the field mapping, so this replay now proves the
    /// producer and the table agree on the wire.
    fn real_agy_hook_line(raw: &serde_json::Value) -> Option<String> {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/claudesk-agy-hook.pl");
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let reader = std::thread::spawn(move || {
            let (stream, _) = listener.accept().ok()?;
            let mut line = String::new();
            let n = BufReader::new(stream).read_line(&mut line).ok()?;
            (n > 0).then_some(line)
        });
        let mut child = Command::new("/usr/bin/perl")
            .arg(script)
            .arg(raw["hookEventName"].as_str().unwrap())
            .env("CLAUDESK_AGY_SOCK", &sock)
            .env("CLAUDESK_HOOK_SOCK", &sock)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(raw.to_string().as_bytes())
            .unwrap();
        assert!(
            child.wait().unwrap().success(),
            "the agy hook always exits 0"
        );
        // A filtered event never connects: wake the accept with an empty connection so the
        // join cannot hang (the script's own connection, if any, is earlier in the backlog).
        let _ = std::os::unix::net::UnixStream::connect(&sock);
        reader.join().unwrap()
    }

    /// M19 WP6 Phase 4 — the `status-channel.log` line for every WP1 payload, produced the way the
    /// live run produced it: the REAL script's wire line → `parse_line` → the drain's
    /// `hook_event_line`. Each line names its agent, a `Stop` carries `fully_idle=` with the
    /// payload's value, and no `agy` line ever carries CC's background count (`bg=`), which an
    /// `agy` line does not have. Codifies the P4.2 live observation at the script → log seam.
    #[test]
    fn the_status_log_line_for_a_real_agy_hook_line_names_the_agent_and_its_turn_end() {
        let dir = format!(
            "{}/tests/fixtures/agy-hooks-1.5.21",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut stops = Vec::new();
        for file in [
            "plain-turn.jsonl",
            "ask-question.jsonl",
            "background-task.jsonl",
        ] {
            let text = std::fs::read_to_string(format!("{dir}/{file}")).unwrap();
            for raw in text.lines().filter(|l| !l.trim().is_empty()) {
                let raw: serde_json::Value = serde_json::from_str(raw).unwrap();
                let wire = real_agy_hook_line(&raw).expect("every WP1 payload is forwarded");
                let event = crate::hook_socket::parse_line(&wire).unwrap();
                let line = commands::hook_event_line(&event, None, None);
                let name = raw["hookEventName"].as_str().unwrap();
                assert!(line.contains(" agent=agy"), "{file} {name}: {line}");
                assert!(!line.contains(" bg="), "{file} {name}: {line}");
                if name == "Stop" {
                    let want = format!(" fully_idle={}", raw["fullyIdle"].as_bool().unwrap());
                    assert!(line.ends_with(&want), "{file} {name}: {line}");
                    stops.push(want);
                } else {
                    assert!(!line.contains("fully_idle="), "{file} {name}: {line}");
                }
            }
        }
        // Both turn ends were exercised: an idle one and a background-work one.
        assert!(stops.contains(&" fully_idle=true".to_string()), "{stops:?}");
        assert!(
            stops.contains(&" fully_idle=false".to_string()),
            "{stops:?}"
        );
    }

    /// Fold `event_to_state` over a fixture, keeping the prior state on `None` (what a dot shows),
    /// and return the run of distinct states.
    fn replay_agy_fixture(file: &str) -> Vec<WorkspaceState> {
        let path = format!(
            "{}/tests/fixtures/agy-hooks-1.5.21/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap();
        let mut seen: Vec<WorkspaceState> = Vec::new();
        for raw in text.lines().filter(|l| !l.trim().is_empty()) {
            let raw: serde_json::Value = serde_json::from_str(raw).unwrap();
            let line =
                real_agy_hook_line(&raw).expect("every WP1 payload is a root event, forwarded");
            let event = crate::hook_socket::parse_line(&line).unwrap();
            if let Some(s) = event_to_state(&event) {
                if seen.last() != Some(&s) {
                    seen.push(s);
                }
            }
        }
        seen
    }

    /// The consuming surface (the hook drain thread's body): a line the arm maps to no update
    /// emits NOTHING and records nothing, even at a registered workspace whose cwd it names. Covers
    /// the operator's P1 ruling "an unknown agent tag is dropped everywhere" at the drain, and an
    /// unlisted `agy` event the CC arms would have mapped. (The positive `agy` path through the
    /// drain is agent-matched routing's, Phase 2.)
    #[test]
    fn the_drain_emits_and_records_nothing_for_a_dropped_agent_line() {
        let cwd = std::env::temp_dir().to_string_lossy().to_string();
        // Positive control: the same setup DOES emit and record for an untagged CC line, so the
        // `None`s below are the drop, not a registry that never resolves this cwd.
        {
            let mut reg = WorkspaceRegistry::new();
            reg.register(
                &std::env::temp_dir(),
                "ws-1".to_string(),
                crate::agent::Agent::Claude,
            );
            let (_, _, update) = drain_step(&mut reg, &ev("UserPromptSubmit", &cwd));
            assert_eq!(update.map(|u| u.state), Some(WorkspaceState::Running));
            assert!(reg.current_view("ws-1").is_some());
        }
        for event in [
            HookEvent {
                agent: Some("codex".to_string()),
                ..ev("UserPromptSubmit", &cwd)
            },
            HookEvent {
                agent: Some("codex".to_string()),
                ..ev("Notification", &cwd)
            },
            HookEvent {
                cwd: cwd.clone(),
                ..agy("PostToolUse", Some("run_command"), None)
            },
            HookEvent {
                cwd: cwd.clone(),
                ..agy("Notification", None, None)
            },
        ] {
            let mut reg = WorkspaceRegistry::new();
            reg.register(
                &std::env::temp_dir(),
                "ws-1".to_string(),
                crate::agent::Agent::Claude,
            );
            let (mapped, _, update) = drain_step(&mut reg, &event);
            assert_eq!(mapped, None, "{event:?}");
            assert_eq!(update, None, "{event:?}");
            assert_eq!(reg.current_view("ws-1"), None, "{event:?}");
        }
    }

    #[test]
    fn agy_fixture_replays_give_the_designed_dot_sequences() {
        use WorkspaceState::*;
        assert_eq!(replay_agy_fixture("plain-turn.jsonl"), vec![Running, Idle]);
        assert_eq!(
            replay_agy_fixture("ask-question.jsonl"),
            vec![Running, AwaitingInput, Running, Idle]
        );
        // R-2 (WP1): BackgroundWork clears through a brief Running on wake.
        assert_eq!(
            replay_agy_fixture("background-task.jsonl"),
            vec![Running, BackgroundWork, Running, Idle]
        );
    }

    // ---- M19 WP5 Phase 3: an agy line carries no turn markers (the supervisor's input) ----

    #[test]
    fn an_agy_line_never_starts_or_ends_a_turn() {
        // Each name is one the CC predicates DO mark, so a missing cap check fails this.
        assert!(!event_is_turn_end(&agy("Stop", None, Some(true))));
        assert!(!event_is_turn_end(&agy("Stop", None, Some(false))));
        assert!(!event_is_turn_start(&agy("UserPromptSubmit", None, None)));
        let codex = |name: &str| HookEvent {
            agent: Some("codex".to_string()),
            ..ev(name, "/p")
        };
        assert!(!event_is_turn_end(&codex("Stop")));
        assert!(!event_is_turn_start(&codex("UserPromptSubmit")));
        // Positive control: the same names untagged are CC's turn markers.
        assert!(event_is_turn_end(&ev("Stop", "/p")));
        assert!(event_is_turn_start(&ev("UserPromptSubmit", "/p")));
    }

    /// The supervisor's input at the consuming surface: an `agy` `Stop` routed to a registered `agy`
    /// workspace emits an update whose `is_turn_end` is `Some(false)`, in both `Stop` states.
    #[test]
    fn an_agy_stop_through_the_drain_is_never_a_turn_end() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-agy".to_string(), Agent::Agy);
        for (idle, want) in [
            (true, WorkspaceState::Idle),
            (false, WorkspaceState::BackgroundWork),
        ] {
            let stop = HookEvent {
                cwd: dir.path().to_string_lossy().to_string(),
                ..agy("Stop", None, Some(idle))
            };
            let (_, _, update) = drain_step(&mut reg, &stop);
            let u = update.expect("an agy Stop at its own workspace emits");
            assert_eq!(u.state, want);
            assert_eq!(u.is_turn_end, Some(false), "fully_idle={idle}");
            assert_eq!(u.is_turn_start, Some(false), "fully_idle={idle}");
        }
    }

    // ---- QoL-WP2 Phase 2: Notification gated on notification_type ----

    #[test]
    fn notification_permission_prompt_maps_to_awaiting() {
        // The live-captured AskUserQuestion/permission case → genuine input needed.
        assert_eq!(
            event_to_state(&notif(Some("permission_prompt"), "/p")),
            Some(WorkspaceState::AwaitingInput)
        );
    }

    #[test]
    fn notification_elicitation_dialog_maps_to_awaiting() {
        // The other input-needed type (MCP elicitation prompt).
        assert_eq!(
            event_to_state(&notif(Some("elicitation_dialog"), "/p")),
            Some(WorkspaceState::AwaitingInput)
        );
    }

    #[test]
    fn notification_idle_prompt_is_a_noop() {
        // An idle nudge is informational, NOT a fresh input request — it must NOT flip
        // a busy dot blue. None (no-op) → prior state preserved on the frontend.
        assert_eq!(event_to_state(&notif(Some("idle_prompt"), "/p")), None);
    }

    #[test]
    fn notification_auth_success_is_a_noop() {
        // Another recognized informational type → no-op.
        assert_eq!(event_to_state(&notif(Some("auth_success"), "/p")), None);
    }

    /// Build a `Stop` carrying an explicit background-task count (M13.5 WP2).
    fn stop_with_bg(count: Option<u64>, cwd: &str) -> HookEvent {
        HookEvent {
            background_task_count: count,
            ..ev("Stop", cwd)
        }
    }

    #[test]
    fn stop_with_outstanding_background_work_maps_to_background_work() {
        // M13.5 WP2 — THE fix for
        // SURFACE-2026-08-16-IDLE-DOT-CONFLATES-DONE-WITH-WAITING-ON-A-BACKGROUND-JOB.
        // A turn that ends while a backgrounded job runs is neither busy nor done.
        assert_eq!(
            event_to_state(&stop_with_bg(Some(1), "/p")),
            Some(WorkspaceState::BackgroundWork)
        );
        // More than one outstanding job is the same state (the count is a boolean here —
        // the dot has no "how many" to render).
        assert_eq!(
            event_to_state(&stop_with_bg(Some(4), "/p")),
            Some(WorkspaceState::BackgroundWork)
        );
    }

    #[test]
    fn stop_with_zero_or_absent_background_count_still_maps_to_idle() {
        // ⚠️ The BACKWARD-COMPATIBILITY assertion, and the reason it matters: the upstream
        // `background_tasks` field is UNDOCUMENTED, and an older deployed hook script does
        // not send the count at all. `None` and `Some(0)` must be indistinguishable, both
        // degrading to the pre-M13.5 `Stop -> Idle` contract — otherwise a CC-side change
        // (or a stale hook on disk) turns every turn-end teal.
        assert_eq!(
            event_to_state(&stop_with_bg(Some(0), "/p")),
            Some(WorkspaceState::Idle)
        );
        assert_eq!(
            event_to_state(&stop_with_bg(None, "/p")),
            Some(WorkspaceState::Idle)
        );
        // And the plain helper (which sets no count) must agree — this is the exact shape
        // every pre-existing Stop test uses, so it pins that they stayed correct.
        assert_eq!(
            event_to_state(&ev("Stop", "/p")),
            Some(WorkspaceState::Idle)
        );
    }

    /// Build a `Stop` carrying a count AND the per-task types (M16.5 WP4).
    fn stop_with_types(count: u64, types: &[&str]) -> HookEvent {
        HookEvent {
            background_task_types: Some(types.iter().map(|t| t.to_string()).collect()),
            ..stop_with_bg(Some(count), "/p")
        }
    }

    #[test]
    fn an_artifact_watch_alone_is_not_background_work() {
        // M16.5 WP4 — THE fix for
        // SURFACE-2026-10-09-ARTIFACT-WATCH-LIGHTS-THE-DOT-PURPLE-WITH-NOTHING-RUNNING.
        // A `monitor` task is CC's watch on a published/opened artifact: nothing is running.
        assert_eq!(
            event_to_state(&stop_with_types(1, &["monitor"])),
            Some(WorkspaceState::Idle)
        );
        assert_eq!(
            event_to_state(&stop_with_types(2, &["monitor", "monitor"])),
            Some(WorkspaceState::Idle)
        );
        // Real work alongside a watch still counts, in either order.
        assert_eq!(
            event_to_state(&stop_with_types(2, &["monitor", "shell"])),
            Some(WorkspaceState::BackgroundWork)
        );
        assert_eq!(
            event_to_state(&stop_with_types(2, &["subagent", "monitor"])),
            Some(WorkspaceState::BackgroundWork)
        );
    }

    #[test]
    fn an_unknown_task_type_still_counts_as_background_work() {
        // ⚠️ Exclude-one-type, never allow-list: `?` (CC sent no scalar type) and a type CC
        // adds later both keep the pre-M16.5 colour, the safe direction.
        for t in ["?", "shell", "subagent", "remote_agent_from_the_future"] {
            assert_eq!(
                event_to_state(&stop_with_types(1, &[t])),
                Some(WorkspaceState::BackgroundWork),
                "{t} must count as work"
            );
        }
    }

    #[test]
    fn untrusted_types_fall_back_to_the_count() {
        // ⚠️ An older deployed hook sends the count but no types; a misaligned list cannot
        // be read per task. Both decide on the count alone, exactly as before WP4.
        assert_eq!(
            event_to_state(&stop_with_bg(Some(2), "/p")),
            Some(WorkspaceState::BackgroundWork)
        );
        assert_eq!(
            event_to_state(&stop_with_types(2, &["monitor"])),
            Some(WorkspaceState::BackgroundWork)
        );
        assert_eq!(
            event_to_state(&stop_with_types(1, &[])),
            Some(WorkspaceState::BackgroundWork)
        );
        // A zero count is Idle whatever the types say.
        assert_eq!(
            event_to_state(&stop_with_types(0, &["shell"])),
            Some(WorkspaceState::Idle)
        );
    }

    #[test]
    fn background_work_only_ever_comes_from_stop() {
        // ⚠️ A stray count on a NON-Stop event must not produce BackgroundWork. The Perl
        // hook only emits the field on `Stop`, but the wire is untrusted input: a future
        // hook change (or a hand-crafted line) must not be able to flip the dot teal
        // through UserPromptSubmit/PostToolUse/Notification.
        for name in ["UserPromptSubmit", "PostToolUse", "Notification"] {
            let ev = HookEvent {
                background_task_count: Some(3),
                ..ev(name, "/p")
            };
            assert_ne!(
                event_to_state(&ev),
                Some(WorkspaceState::BackgroundWork),
                "{name} must never map to BackgroundWork"
            );
        }
    }

    #[test]
    fn background_work_clears_on_the_next_clean_stop() {
        // The self-healing expiry rule, end to end: a turn ends with work outstanding
        // (teal), then a later turn ends with none (grey). This is the ONLY clearing edge
        // — CC emits nothing when a background job finishes (confirmed against the
        // official hook list; a BackgroundTasksIdle event was requested and declined), and
        // it is sufficient because a session exiting KILLS its background jobs.
        let seq = [
            ev("UserPromptSubmit", "/p"),
            stop_with_bg(Some(1), "/p"),
            ev("UserPromptSubmit", "/p"),
            stop_with_bg(Some(0), "/p"),
        ];
        let states: Vec<Option<WorkspaceState>> = seq.iter().map(event_to_state).collect();
        assert_eq!(
            states,
            vec![
                Some(WorkspaceState::Running),
                Some(WorkspaceState::BackgroundWork),
                Some(WorkspaceState::Running),
                Some(WorkspaceState::Idle),
            ]
        );
    }

    #[test]
    fn notification_agent_completed_is_a_noop() {
        // M13.5 WP2 — THE regression anchor for
        // SURFACE-2026-08-06-AWAITING-INPUT-DOT-NEVER-CLEARS-FOR-A-BACKGROUND-AGENT.
        // A background agent FINISHING sends `agent_completed`. Before the fix this type
        // was unlisted, so the unknown-type fallback classified it as input-needed and
        // turned the dot blue — the dot was lit WRONGLY, not "lit honestly and never
        // cleared." It must be a no-op (prior state preserved).
        assert_eq!(event_to_state(&notif(Some("agent_completed"), "/p")), None);
    }

    #[test]
    fn notification_agent_needs_input_maps_to_awaiting() {
        // The sibling of `agent_completed`: a background agent that genuinely NEEDS input.
        assert_eq!(
            event_to_state(&notif(Some("agent_needs_input"), "/p")),
            Some(WorkspaceState::AwaitingInput)
        );
    }

    /// ⚠️ **Every documented `notification_type` is classified DELIBERATELY.** A behavioral
    /// test cannot see this: an unlisted input-needed type still maps to AwaitingInput via the
    /// fallback, so deleting its entry leaves every behavioral assertion green. The property is
    /// list MEMBERSHIP — the two lists are disjoint and together are exactly the documented set.
    ///
    /// `DOCUMENTED` is the official hooks doc's list (checked 2026-08-22). When CC documents a
    /// new type, add it here AND to one of the two lists; this test failing is the prompt to
    /// decide which, rather than letting the fallback decide by accident.
    #[test]
    fn every_documented_notification_type_is_classified_deliberately() {
        // Types CC emits but does not document, found in the `time-analytics.sqlite` corpus.
        // Classified deliberately like the documented ones, so the set below is documented ∪
        // observed. A new observed type goes here AND into one of the two lists.
        const OBSERVED_UNDOCUMENTED: [&str; 1] = ["quota_auto_resume_fired"];
        const DOCUMENTED: [&str; 9] = [
            "permission_prompt",
            "idle_prompt",
            "auth_success",
            "elicitation_dialog",
            "elicitation_url_dialog",
            "elicitation_complete",
            "elicitation_response",
            "agent_needs_input",
            "agent_completed",
        ];
        for t in INPUT_NEEDED_NOTIFICATION_TYPES {
            assert!(
                !INFORMATIONAL_NOTIFICATION_TYPES.contains(&t),
                "{t} is in BOTH lists — a type is input-needed or informational, not both"
            );
        }
        let mut classified: Vec<&str> = INPUT_NEEDED_NOTIFICATION_TYPES
            .iter()
            .chain(INFORMATIONAL_NOTIFICATION_TYPES.iter())
            .copied()
            .collect();
        classified.sort_unstable();
        let mut documented: Vec<&str> = DOCUMENTED
            .iter()
            .chain(OBSERVED_UNDOCUMENTED.iter())
            .copied()
            .collect();
        documented.sort_unstable();
        assert_eq!(
            classified, documented,
            "the classified notification types must be exactly the documented + observed set \
             — a known type missing here is being classified by the fallback, by accident"
        );
    }

    #[test]
    fn quota_auto_resume_fired_is_informational_not_by_fallback() {
        // The fallback answers AwaitingInput for an unlisted type, so the derived state alone
        // cannot show the type is LISTED (the `agent_needs_input` lesson below). Assert both:
        // the predicate's answer, and the membership that answer must come from.
        assert!(!notification_awaits_input(Some("quota_auto_resume_fired")));
        assert!(
            INFORMATIONAL_NOTIFICATION_TYPES.contains(&"quota_auto_resume_fired"),
            "quota_auto_resume_fired must be classified explicitly, not by the fallback"
        );
    }

    #[test]
    fn agent_needs_input_is_classified_explicitly_not_by_fallback() {
        // ⚠️ This test exists because the behavioral assertion above CANNOT detect the
        // property we actually care about. `agent_needs_input` was classified correctly
        // even BEFORE M13.5 WP2 — the unknown-type fallback happened to give the right
        // answer. So `event_to_state(agent_needs_input) == AwaitingInput` passes whether
        // or not the type is listed, which a mutation probe confirmed: deleting the entry
        // from INPUT_NEEDED_NOTIFICATION_TYPES left every behavioral test GREEN.
        //
        // The property worth pinning is therefore *membership*, not the derived state: the
        // type must be recognized DELIBERATELY, because relying on the fallback for a type
        // we have actually observed is precisely the gap that produced the stale-blue
        // defect for its sibling `agent_completed`. Assert the list directly — this is the
        // one form that fails if the entry is removed.
        assert!(
            INPUT_NEEDED_NOTIFICATION_TYPES.contains(&"agent_needs_input"),
            "agent_needs_input must be classified explicitly, not left to the \
             unknown-type fallback (see is_known_informational_notification)"
        );
    }

    #[test]
    fn captured_background_agent_completion_resolves_running_idle_not_awaiting() {
        // The verify-codify anchor from the live-captured instance
        // (status-channel.log.1:15948-15950, 2026-08-04): UserPromptSubmit -> Stop ->
        // Notification{agent_completed}. The measured defect was the dot sitting BLUE for
        // ~150s after this sequence, until an unrelated later prompt incidentally moved it.
        //
        // Note the ORDER that makes this defect's shape distinctive: the Notification
        // arrives AFTER Stop — the foreground turn has already ended, so no PostToolUse
        // follows to clear it. That is why every "find the clearing edge" fix failed: the
        // correct fix is to never light the dot in the first place.
        let seq = [
            ev("UserPromptSubmit", "/p"),
            ev("Stop", "/p"),
            notif(Some("agent_completed"), "/p"),
        ];
        let states: Vec<Option<WorkspaceState>> = seq.iter().map(event_to_state).collect();
        assert_eq!(
            states,
            vec![
                Some(WorkspaceState::Running),
                Some(WorkspaceState::Idle),
                None, // the fix: no-op, so the dot STAYS idle rather than going blue
            ]
        );
        // And the resolved end state a surface would render: fold the sequence the way the
        // frontend does (None preserves the prior state) and assert it is Idle, not
        // AwaitingInput. This is the operator-visible property; the per-event vector above
        // is the mechanism.
        let mut rendered = WorkspaceState::Unknown;
        for s in states.into_iter().flatten() {
            rendered = s;
        }
        assert_eq!(rendered, WorkspaceState::Idle);
    }

    #[test]
    fn notification_unknown_type_falls_back_to_awaiting() {
        // A type CC introduces in the future that we don't recognize → honest fallback
        // to AwaitingInput (never silently swallow a future input-needed type). This is
        // the conservative-default principle that mirrors WorkspaceState::Unknown.
        assert_eq!(
            event_to_state(&notif(Some("some_future_type_we_dont_know"), "/p")),
            Some(WorkspaceState::AwaitingInput)
        );
    }

    #[test]
    fn post_tool_use_maps_to_running() {
        // QoL-WP2: PostToolUse is the answer-resume signal — it must map to Running
        // so an AskUserQuestion answer clears the stuck AwaitingInput.
        assert_eq!(
            event_to_state(&ev("PostToolUse", "/p")),
            Some(WorkspaceState::Running)
        );
    }

    #[test]
    fn m9_time_analytics_events_are_status_neutral() {
        // M9 WP2 registered 6 new events (PreToolUse / PostToolUseFailure /
        // SubagentStart / SubagentStop / SessionStart / SessionEnd) purely to feed
        // the time_store writer. The STATUS machine must ignore them — each maps to
        // None (the `_ => None` fall-through), so a PreToolUse arriving now can NEVER
        // flip a dot. This is the "status path unchanged" invariant from the WP2 plan.
        for name in [
            "PreToolUse",
            "PostToolUseFailure",
            "SubagentStart",
            "SubagentStop",
            "SessionStart",
            "SessionEnd",
        ] {
            assert_eq!(
                event_to_state(&ev(name, "/p")),
                None,
                "{name} must be status-neutral (time-analytics-only)"
            );
        }
        // And the 4 STATUS events still map exactly as before — the additions didn't
        // perturb the mapped set.
        assert_eq!(
            event_to_state(&ev("UserPromptSubmit", "/p")),
            Some(WorkspaceState::Running)
        );
        assert_eq!(
            event_to_state(&ev("Stop", "/p")),
            Some(WorkspaceState::Idle)
        );
        assert_eq!(
            event_to_state(&ev("PostToolUse", "/p")),
            Some(WorkspaceState::Running)
        );
        assert_eq!(
            event_to_state(&ev("Notification", "/p")),
            Some(WorkspaceState::AwaitingInput)
        );
    }

    #[test]
    fn captured_ask_user_question_stream_resolves_running_awaiting_running_idle() {
        // The verify-codify anchor (from the live-captured hook stream, QoL-WP2):
        // UserPromptSubmit → Notification → PostToolUse → Stop must resolve to
        // Running → AwaitingInput → Running → Idle. The AwaitingInput→Running step
        // (via PostToolUse) is the bug fix — before WP2, PostToolUse was a no-op
        // (None) and the dot stayed AwaitingInput until the Stop.
        let stream = ["UserPromptSubmit", "Notification", "PostToolUse", "Stop"];
        let resolved: Vec<Option<WorkspaceState>> = stream
            .iter()
            .map(|name| event_to_state(&ev(name, "/p")))
            .collect();
        assert_eq!(
            resolved,
            vec![
                Some(WorkspaceState::Running),
                Some(WorkspaceState::AwaitingInput),
                Some(WorkspaceState::Running),
                Some(WorkspaceState::Idle),
            ]
        );
    }

    #[test]
    fn state_label_matches_serde_snake_case_rendering() {
        // M6 WP1: the status-channel log renders each state via `state_label`. Pin that
        // it agrees with the serde snake_case wire rendering for ALL FIVE variants, so a
        // future enum reorder/rename can't silently drift the log label away from the DTO
        // (the same drift-guard discipline as `dto_serde_shape_is_snake_case`). Assert
        // against serde to keep the two derivations in lockstep, not against literals.
        //
        // ⚠️ This list is HAND-WRITTEN, so it does not fail to compile when a variant is
        // added — it just silently stops covering it. M13.5 WP2 added `BackgroundWork`;
        // whoever adds a sixth variant must extend this array by hand.
        for state in [
            WorkspaceState::Idle,
            WorkspaceState::Running,
            WorkspaceState::AwaitingInput,
            WorkspaceState::BackgroundWork,
            WorkspaceState::Unknown,
        ] {
            let serde_rendered = serde_json::to_value(state).unwrap();
            assert_eq!(
                serde_json::Value::String(state_label(state).to_string()),
                serde_rendered,
                "state_label must match the serde snake_case rendering for {state:?}"
            );
        }
        // And spot-check the exact literals the operator reads in the log.
        assert_eq!(state_label(WorkspaceState::Running), "running");
        assert_eq!(state_label(WorkspaceState::AwaitingInput), "awaiting_input");
        assert_eq!(
            state_label(WorkspaceState::BackgroundWork),
            "background_work"
        );
    }

    #[test]
    fn default_workspace_state_is_unknown() {
        // P2.4: Unknown is the derived Default — the honest no-data state. This pins
        // the #[default] choice so a future reorder/rename can't silently change the
        // default a consumer constructing `WorkspaceState::default()` would get.
        assert_eq!(WorkspaceState::default(), WorkspaceState::Unknown);
    }

    #[test]
    fn unknown_event_is_a_noop() {
        // Any event outside the mapped set is a no-op — never a guessed state.
        // PreToolUse is deliberately NOT mapped (QoL-WP2: we register PostToolUse as
        // the resume signal, NOT PreToolUse — UserPromptSubmit covers pre-tool state).
        assert_eq!(event_to_state(&ev("PreToolUse", "/p")), None);
        assert_eq!(event_to_state(&ev("", "/p")), None);
        assert_eq!(event_to_state(&ev("SessionStart", "/p")), None);
    }

    // ---- WorkspaceRegistry::resolve_cwd: hit / miss / canonicalization ----

    #[test]
    fn resolve_cwd_hit_on_registered_path() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        assert_eq!(
            reg.resolve(
                None,
                &dir.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-1".to_string())
        );
    }

    #[test]
    fn len_tracks_open_workspace_count_across_register_deregister() {
        // M6 WP9: `len()` is the open-workspace count the PiP guards read (Auto auto-summon
        // suppression + On-mode reactive show/hide). Codify that it moves 0→1→2→1→0 across
        // register/deregister so a regression in the count signal — which would silently
        // resurrect the empty-PiP bug — is caught. Re-registering the same path does NOT
        // double-count (it's a HashMap keyed on the canonical path).
        let a = tempfile::TempDir::new().unwrap();
        let b = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        assert_eq!(reg.len(), 0, "empty registry → zero open workspaces");

        reg.register(a.path(), "ws-a".to_string(), crate::agent::Agent::Claude);
        assert_eq!(reg.len(), 1);
        reg.register(b.path(), "ws-b".to_string(), crate::agent::Agent::Claude);
        assert_eq!(reg.len(), 2);

        // Re-registering an already-open path keeps the count (same canonical key).
        reg.register(a.path(), "ws-a".to_string(), crate::agent::Agent::Claude);
        assert_eq!(
            reg.len(),
            2,
            "re-register of the same path must not double-count"
        );

        reg.deregister(a.path());
        assert_eq!(reg.len(), 1);
        reg.deregister(b.path());
        assert_eq!(
            reg.len(),
            0,
            "all workspaces closed → count back to zero (PiP hides)"
        );
    }

    #[test]
    fn resolve_cwd_miss_returns_none() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        // A different (real) path is not registered → dropped.
        let other = tempfile::TempDir::new().unwrap();
        assert_eq!(
            reg.resolve(
                None,
                &other.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            None
        );
        // A non-existent path also misses (canonicalize fails → lossy key → no match).
        assert_eq!(
            reg.resolve(None, "/no/such/path/xyz", crate::agent::Agent::Claude),
            None
        );
    }

    #[test]
    fn resolve_cwd_canonicalizes_both_sides() {
        // Register the canonical path, then resolve a non-canonical form of the same
        // dir (a trailing `.` component / symlink-equivalent). Canonicalization on
        // both sides must make them match (the M2 WP11 path-keying lesson).
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);

        // Build a non-canonical but equivalent path: <dir>/. (a redundant component).
        let non_canonical = dir.path().join(".");
        assert_eq!(
            reg.resolve(
                None,
                &non_canonical.to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-1".to_string()),
            "a non-canonical form of a registered dir must resolve via canonicalization"
        );
    }

    #[test]
    fn resolve_cwd_resolves_a_subdirectory_to_its_workspace() {
        // WP2 (stuck-Running dot): a CC turn whose shell cwd has descended into a
        // SUBDIRECTORY of the workspace root must still resolve to that workspace, so a
        // Stop fired from the subdir flips the dot to Idle. Before the fix, resolve_cwd
        // did an exact-equality lookup → a subdir cwd missed → the idle transition was
        // dropped → the dot stuck on Running. Telemetry-confirmed in prod 2026-06-27
        // (cwd=.../claudesk/src-tauri vs registered .../claudesk → resolved=none).
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);

        // A real nested subdir of the registered root.
        let subdir = dir.path().join("src-tauri");
        std::fs::create_dir(&subdir).unwrap();
        assert_eq!(
            reg.resolve(None, &subdir.to_string_lossy(), crate::agent::Agent::Claude),
            Some("ws-1".to_string()),
            "a Stop fired from a subdirectory of the workspace root must resolve to that workspace"
        );

        // A deeper nested subdir also resolves.
        let deeper = subdir.join("src/status_broadcaster");
        std::fs::create_dir_all(&deeper).unwrap();
        assert_eq!(
            reg.resolve(None, &deeper.to_string_lossy(), crate::agent::Agent::Claude),
            Some("ws-1".to_string()),
            "a deeply-nested subdir must still resolve to the workspace"
        );
    }

    #[test]
    fn resolve_cwd_nested_workspaces_longest_prefix_wins() {
        // When one workspace's root is itself nested under another's, a cwd inside the
        // inner workspace must resolve to the INNER one (longest/nearest match), not the
        // outer — otherwise an inner workspace's events would be misattributed.
        let outer = tempfile::TempDir::new().unwrap();
        let inner = outer.path().join("packages/inner");
        std::fs::create_dir_all(&inner).unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            outer.path(),
            "ws-outer".to_string(),
            crate::agent::Agent::Claude,
        );
        reg.register(&inner, "ws-inner".to_string(), crate::agent::Agent::Claude);

        // A cwd inside the inner workspace → inner wins.
        let inner_subdir = inner.join("sub");
        std::fs::create_dir(&inner_subdir).unwrap();
        assert_eq!(
            reg.resolve(
                None,
                &inner_subdir.to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-inner".to_string()),
            "longest-prefix: a cwd under the inner workspace resolves to the inner one"
        );
        // A cwd under the outer root but NOT under inner → outer.
        let outer_only = outer.path().join("elsewhere");
        std::fs::create_dir(&outer_only).unwrap();
        assert_eq!(
            reg.resolve(
                None,
                &outer_only.to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-outer".to_string()),
            "a cwd under only the outer root resolves to the outer workspace"
        );
    }

    #[test]
    fn resolve_cwd_sibling_with_shared_string_prefix_does_not_match() {
        // Boundary-safety guard (WP2): ancestor matching is on PATH COMPONENTS, not raw
        // string prefix. A registered `<root>/src-tauri` must NOT resolve a cwd of
        // `<root>/src-tauri-foo` (a sibling whose name merely shares the `src-tauri`
        // string prefix). Pins the requirement so a future refactor can't regress to
        // `str::starts_with` and silently misattribute sibling dirs.
        let root = tempfile::TempDir::new().unwrap();
        let ws_dir = root.path().join("src-tauri");
        let sibling = root.path().join("src-tauri-foo");
        std::fs::create_dir(&ws_dir).unwrap();
        std::fs::create_dir(&sibling).unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(&ws_dir, "ws-1".to_string(), crate::agent::Agent::Claude);
        assert_eq!(
            reg.resolve(
                None,
                &sibling.to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            None,
            "a sibling sharing only a string prefix must NOT resolve to the workspace"
        );
        // But the workspace dir itself + a real descendant still resolve.
        assert_eq!(
            reg.resolve(None, &ws_dir.to_string_lossy(), crate::agent::Agent::Claude),
            Some("ws-1".to_string())
        );
    }

    #[test]
    fn deregister_removes_the_mapping() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        assert_eq!(reg.len(), 1);
        reg.deregister(dir.path());
        assert_eq!(reg.len(), 0);
        assert_eq!(
            reg.resolve(
                None,
                &dir.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            None
        );
    }

    #[test]
    fn registry_generalizes_to_n_gt_1_no_cross_workspace_bleed() {
        // M4 WP2 P4.3 — confirm the WP6 register/deregister list-diffing generalizes from
        // N<=1 to N>1: the map holds N entries, each cwd resolves to ITS OWN workspace_id
        // (no bleed), and deregistering one leaves the others intact + still resolving.
        let dir_a = tempfile::TempDir::new().unwrap();
        let dir_b = tempfile::TempDir::new().unwrap();
        let dir_c = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            dir_a.path(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        reg.register(
            dir_b.path(),
            "ws-2".to_string(),
            crate::agent::Agent::Claude,
        );
        reg.register(
            dir_c.path(),
            "ws-3".to_string(),
            crate::agent::Agent::Claude,
        );
        assert_eq!(reg.len(), 3, "the map must hold all N=3 entries");

        // Each cwd resolves to its OWN workspace — a status event for one workspace's cwd
        // never bleeds into another's id.
        assert_eq!(
            reg.resolve(
                None,
                &dir_a.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-1".to_string())
        );
        assert_eq!(
            reg.resolve(
                None,
                &dir_b.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-2".to_string())
        );
        assert_eq!(
            reg.resolve(
                None,
                &dir_c.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-3".to_string())
        );

        // Deregister the middle one (close one of N workspaces) — the others survive.
        reg.deregister(dir_b.path());
        assert_eq!(reg.len(), 2);
        assert_eq!(
            reg.resolve(
                None,
                &dir_b.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            None
        );
        assert_eq!(
            reg.resolve(
                None,
                &dir_a.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-1".to_string()),
            "deregistering ws-2 must not disturb ws-1"
        );
        assert_eq!(
            reg.resolve(
                None,
                &dir_c.path().to_string_lossy(),
                crate::agent::Agent::Claude
            ),
            Some("ws-3".to_string()),
            "deregistering ws-2 must not disturb ws-3"
        );
    }

    // ---- to_update: full transform (mapped+resolved → Some; unmapped/unresolved → None) ----

    #[test]
    fn to_update_builds_dto_for_mapped_and_resolved_event() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);

        let mut event = ev("UserPromptSubmit", &dir.path().to_string_lossy());
        event.timestamp = Some(1_718_000_000_000);
        event.prompt = Some("do the thing".to_string());

        let update = to_update(&event, &reg).expect("mapped+resolved event yields a DTO");
        assert_eq!(update.workspace_id, "ws-1");
        assert_eq!(update.state, WorkspaceState::Running);
        assert_eq!(update.last_event_at, Some(1_718_000_000_000));
        assert_eq!(update.last_output_snippet.as_deref(), Some("do the thing"));
    }

    // ---- is_turn_start: the M13.5-WP3 turn-start discriminator ----

    #[test]
    fn turn_start_separates_the_two_running_producers() {
        // ⚠️ THE CORE OF M13.5 WP3, and the reason the field exists at all.
        //
        // `UserPromptSubmit` and `PostToolUse` BOTH map to Running. A consumer that reads
        // "a turn started" off `state == Running` therefore fires on every tool call — in a
        // measured p95 turn (378 events) that is hundreds of spurious turn markers. This
        // test pins the property that makes the two distinguishable ON THE WIRE while their
        // `state` stays deliberately identical.
        //
        // If this test is ever "simplified" to assert only the state, the feature it guards
        // silently breaks: the markers still appear, just in all the wrong places.
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        let cwd = dir.path().to_string_lossy().to_string();

        let start = to_update(&ev("UserPromptSubmit", &cwd), &reg).expect("mapped+resolved");
        let resume = to_update(&ev("PostToolUse", &cwd), &reg).expect("mapped+resolved");

        // Same derived state — this is NOT a bug to "fix"; it is why the field is needed.
        assert_eq!(start.state, WorkspaceState::Running);
        assert_eq!(resume.state, WorkspaceState::Running);
        assert_eq!(
            start.state, resume.state,
            "the two producers must remain state-identical — the discriminator, not the \
             state, is what separates them"
        );

        // ...but only one of them begins a turn.
        assert_eq!(
            start.is_turn_start,
            Some(true),
            "UserPromptSubmit begins a turn"
        );
        assert_eq!(
            resume.is_turn_start,
            Some(false),
            "PostToolUse RESUMES a turn (fires many times per turn) — it must never read as \
             a turn start"
        );
    }

    #[test]
    fn turn_start_is_false_for_every_other_mapped_event() {
        // No event other than UserPromptSubmit may claim a turn start. Enumerated rather
        // than sampled: a future mapped event added to event_to_state without a thought
        // about this field should surface here.
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        let cwd = dir.path().to_string_lossy().to_string();

        // Stop (→ Idle) and Stop-with-background-work (→ BackgroundWork, M13.5 WP2).
        let stop = to_update(&ev("Stop", &cwd), &reg).expect("mapped");
        assert_eq!(stop.state, WorkspaceState::Idle);
        assert_eq!(stop.is_turn_start, Some(false));

        let mut bg_ev = ev("Stop", &cwd);
        bg_ev.background_task_count = Some(2);
        let bg = to_update(&bg_ev, &reg).expect("mapped");
        assert_eq!(bg.state, WorkspaceState::BackgroundWork);
        assert_eq!(bg.is_turn_start, Some(false));

        // An input-needed Notification (→ AwaitingInput).
        let mut notif_ev = ev("Notification", &cwd);
        notif_ev.notification_type = Some("permission_prompt".to_string());
        let notif = to_update(&notif_ev, &reg).expect("mapped");
        assert_eq!(notif.state, WorkspaceState::AwaitingInput);
        assert_eq!(notif.is_turn_start, Some(false));
    }

    #[test]
    fn event_is_turn_start_predicate_pins_the_rule() {
        // The predicate directly — one home for the rule, so a caller can't drift from it.
        assert!(event_is_turn_start(&ev("UserPromptSubmit", "/p")));
        for name in [
            "PostToolUse",
            "PreToolUse",
            "Stop",
            "SubagentStop",
            "Notification",
            "SessionStart",
            "",
        ] {
            assert!(
                !event_is_turn_start(&ev(name, "/p")),
                "{name} must not read as a turn start"
            );
        }
    }

    #[test]
    fn a_submit_with_no_stop_since_the_last_is_still_a_turn_start() {
        // M16.5 WP4 4.3, KEPT BY MEASUREMENT: a prompt queued mid-turn and the first prompt
        // after an Esc (CC fires no `Stop` on an interrupt) both arrive as a second
        // `UserPromptSubmit` with no `Stop` in between, and nothing tells them apart. The
        // order-based discriminator would drop the marker on 8 of 8 post-Esc prompts, so every
        // submit stays a turn start. See `arch/status-channel-and-surfaces.md` §A.5 →
        // "Queued prompts" and anthropics/claude-code#105187 before changing this.
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        let cwd = dir.path().to_string_lossy().to_string();

        let mut starts = Vec::new();
        for name in ["UserPromptSubmit", "PostToolUse", "UserPromptSubmit"] {
            let update = to_update(&ev(name, &cwd), &reg).expect("mapped");
            reg.record_emitted(&update);
            if name == "UserPromptSubmit" {
                starts.push(update.is_turn_start);
            }
        }
        assert_eq!(starts, vec![Some(true), Some(true)]);
    }

    #[test]
    fn event_is_turn_end_predicate_pins_the_rule() {
        // M15 WP3. The mirror of the turn-start pin — one home for the rule.
        assert!(event_is_turn_end(&ev("Stop", "/p")));
        for name in [
            "UserPromptSubmit",
            "PostToolUse",
            "PreToolUse",
            // ⚠️ `SubagentStop` is NOT a turn end. It was never involved in the M13.5 WP2
            // BackgroundWork work either — a subagent finishing is not the operator's turn
            // ending, and firing the supervisor on it would chain mid-turn.
            "SubagentStop",
            "Notification",
            "SessionStart",
            "",
        ] {
            assert!(
                !event_is_turn_end(&ev(name, "/p")),
                "{name} must not read as a turn end"
            );
        }
    }

    #[test]
    fn turn_end_fires_for_both_states_stop_can_map_to() {
        // ⚠️ THE REGRESSION THIS TEST EXISTS FOR, STATED PLAINLY.
        //
        // `event_to_state` sends `Stop` to TWO states — Idle, and BackgroundWork when
        // `background_task_count > 0`. A supervisor that asked "did a turn end?" by matching
        // a STATE would match one of them and silently never fire on the other. That is the
        // exact shape of the M13.5 WP2 shipped CRITICAL
        // (`[[derived-state-is-not-a-proxy-for-its-event]]`): when a closed enum gains a
        // member, every consumer of a sibling literal must be swept, and the failure mode is
        // a silent hang, not an error.
        //
        // So: assert the marker is true across BOTH mappings, and assert the mappings really
        // are different — otherwise this test would still pass if a future edit collapsed
        // `Stop` onto one state and made the whole hazard vanish silently.
        let plain = stop_with_bg(Some(0), "/p");
        let background = stop_with_bg(Some(3), "/p");

        assert_eq!(event_to_state(&plain), Some(WorkspaceState::Idle));
        assert_eq!(
            event_to_state(&background),
            Some(WorkspaceState::BackgroundWork),
            "the two Stop mappings must remain DISTINCT — if they collapse, this test's \
             premise is gone and the turn-end marker needs re-examining, not just re-running"
        );

        assert!(event_is_turn_end(&plain), "Stop → Idle is a turn end");
        assert!(
            event_is_turn_end(&background),
            "⚠️ Stop → BackgroundWork is ALSO a turn end — a turn that ends with background \
             work outstanding has still ENDED, and gets NO later completion event to wait for"
        );

        // And end-to-end through the DTO, since the marker's whole job is to reach a consumer.
        let mut registry = WorkspaceRegistry::default();
        registry.register(
            Path::new("/p"),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        for event in [&plain, &background] {
            let update = to_update(event, &registry).expect("Stop maps to a state");
            assert_eq!(
                update.is_turn_end,
                Some(true),
                "state {:?} must still carry the turn-end marker",
                update.state
            );
        }
    }

    #[test]
    fn session_id_reaches_the_dto_and_empty_reads_as_absent() {
        // M15 WP3 task 3.2 — the uuid that disambiguates two CC sessions in one tree. It was
        // already being parsed off the wire and DROPPED before the DTO; this pins that it
        // now arrives.
        let mut registry = WorkspaceRegistry::default();
        registry.register(
            Path::new("/p"),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );

        let with_id = HookEvent {
            session_id: "sess-abc".to_string(),
            ..ev("Stop", "/p")
        };
        assert_eq!(
            to_update(&with_id, &registry).unwrap().session_id,
            Some("sess-abc".to_string())
        );

        // ⚠️ Empty must read as ABSENT, not as a session whose id is "". `HookEvent`'s
        // `#[serde(default)]` yields `""` for a payload that omits the key, so without the
        // filter a degraded payload would present an unusable id as a real address — and
        // every such payload would compare EQUAL to every other one.
        let without_id = HookEvent {
            session_id: String::new(),
            ..ev("Stop", "/p")
        };
        assert_eq!(to_update(&without_id, &registry).unwrap().session_id, None);
    }

    #[test]
    fn status_update_serde_round_trips_for_tray_consumer() {
        // M7: the menu-bar tray consumes the emitted `workspace-status` payload IN-PROCESS
        // via serde_json::from_str::<WorkspaceStatusUpdate>(event.payload()). This pins the
        // Serialize→Deserialize round-trip the tray's listener depends on — a regression
        // (e.g. a future field added without #[serde(default)], or a rename breaking the
        // snake_case contract) would silently break tray parsing with green app-level tests.

        // (1) Full-shape update round-trips to an EQUAL value.
        let full = WorkspaceStatusUpdate {
            workspace_id: "ws-1".to_string(),
            state: WorkspaceState::AwaitingInput,
            last_event_at: Some(1_718_000_000_000),
            last_output_snippet: Some("perm?".to_string()),
            notification_type: Some("permission_prompt".to_string()),
            is_turn_start: Some(false),
            is_turn_end: Some(false),
            session_id: Some("sess-abc".to_string()),
            attention: Some(Attention::VerifyHuman),
            link: None,
        };
        let json = serde_json::to_string(&full).unwrap();
        let back: WorkspaceStatusUpdate = serde_json::from_str(&json).unwrap();
        assert_eq!(back, full);

        // (2) MINIMAL wire shape — the four Option fields are skip_serializing_if-omitted
        // when None, so the emitted JSON has only workspace_id + state. The tray must still
        // deserialize it (the #[serde(default)] guard). This is the common live shape (a
        // Stop/UserPromptSubmit with no timestamp/snippet/type).
        //
        // ⚠️ `is_turn_start` absent must deserialize to None — i.e. "not a turn start" —
        // NOT fail and NOT default to a marker. An older/degraded payload must lose the
        // turn marker, never invent one (M13.5 WP3).
        let minimal_json = r#"{"workspace_id":"ws-2","state":"running"}"#;
        let parsed: WorkspaceStatusUpdate = serde_json::from_str(minimal_json).unwrap();
        assert_eq!(parsed.workspace_id, "ws-2");
        assert_eq!(parsed.state, WorkspaceState::Running);
        assert_eq!(parsed.last_event_at, None);
        assert_eq!(parsed.last_output_snippet, None);
        assert_eq!(parsed.notification_type, None);
        assert_eq!(parsed.is_turn_start, None);
        // ⚠️ M15 WP3 — the same absent-means-None guarantee for the two NEW fields.
        //
        // ⚠️ HONEST SCOPE, because the obvious reading is wrong: this does NOT guard the
        // `#[serde(default)]` attribute. Mutation-tested 2026-09-13 — removing `default`
        // from `is_turn_end` leaves this test GREEN, because serde already treats a missing
        // `Option<T>` as `None` without it (the attribute is belt-and-braces on an Option,
        // and is kept only for symmetry with the sibling fields).
        //
        // What it DOES guard is the property that actually matters to the supervisor: a
        // degraded or older payload reads as "no turn-end marker" rather than failing to
        // parse or inventing one. (A change to a bare `bool` is caught EARLIER, at compile
        // time — also mutation-checked. So the runtime hole this closes is narrow: a future
        // `#[serde(deny_unknown_fields)]` or a rename of the wire key, which would make the
        // minimal payload stop parsing.) Documented precisely rather than overclaimed,
        // because a test whose comment promises more than it checks is how a guard quietly
        // stops guarding.
        assert_eq!(parsed.is_turn_end, None);
        assert_eq!(parsed.session_id, None);
        // M16.5 WP4: an absent overlay is no overlay.
        assert_eq!(parsed.attention, None);

        // (3) The snake_case state rendering the tray folds over is pinned end-to-end.
        assert_eq!(
            serde_json::from_str::<WorkspaceState>("\"awaiting_input\"").unwrap(),
            WorkspaceState::AwaitingInput
        );
    }

    #[test]
    fn a_stop_event_survives_the_whole_emit_path_to_the_tray_consumer() {
        // M15 WP3 Phase 1 — THE CONSUMING-SURFACE TEST.
        //
        // ⚠️ WHY A SEPARATE TEST WHEN THE PARTS ARE ALREADY COVERED. This phase changed the
        // payload SHAPE of a DTO that the menu-bar tray, the PiP webview, the filmstrip and
        // XtermPane already consume — an integration boundary. Every piece of that path had
        // a test (`to_update` builds the DTO; the round-trip test parses one) but NOTHING
        // asserted the pieces compose: that a real `HookEvent` entering the broadcaster comes
        // out the other side, through serialization, still carrying the new fields.
        //
        // That gap is this repo's standing defect shape — *a mechanism correct in itself
        // behind a caller that does not honor it*, four occurrences, one shipped CRITICAL.
        // This is the end-to-end codification of what was verified live at verify-self by
        // writing hook JSON to the dev app's socket and reading the emitted payload back.
        let mut registry = WorkspaceRegistry::default();
        registry.register(
            Path::new("/proj"),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );

        // Both Stop mappings, because the whole point of `is_turn_end` is that it survives
        // BOTH — a consumer keying on `state` would see only one of these.
        for (bg, expected_state) in [
            (0, WorkspaceState::Idle),
            (3, WorkspaceState::BackgroundWork),
        ] {
            let event = HookEvent {
                session_id: "sess-live".to_string(),
                background_task_count: Some(bg),
                ..ev("Stop", "/proj")
            };

            let update = to_update(&event, &registry).expect("a Stop in a registered cwd emits");
            assert_eq!(update.state, expected_state);

            // Serialize exactly as the broadcaster emits, then parse exactly as the tray does.
            let wire = serde_json::to_string(&update).unwrap();
            let seen: WorkspaceStatusUpdate = serde_json::from_str(&wire).unwrap();

            assert_eq!(
                seen.is_turn_end,
                Some(true),
                "the turn-end marker must survive the wire for state {expected_state:?}"
            );
            assert_eq!(seen.session_id, Some("sess-live".to_string()));
            assert_eq!(seen.is_turn_start, Some(false));
            assert_eq!(seen.state, expected_state);
        }
    }

    #[test]
    fn to_update_drops_event_for_unregistered_cwd() {
        let reg = WorkspaceRegistry::new(); // empty — nothing registered
        let event = ev("Stop", "/some/unregistered/path");
        assert!(to_update(&event, &reg).is_none());
    }

    // --- open_project_paths: the M12 WP2 app-quit clearing source (P2.3) ---
    //
    // `perform_quit_teardown` clears the unclean-exit flag for every OPEN workspace, but it
    // holds only session ids — `PtyCcSession` does not retain its project path (consumed as
    // the PTY's cwd at spawn). This registry is the one place that already knows the open
    // path set, so app-quit reads it from here. These tests cover the seam; the teardown
    // itself needs an `AppHandle` and was verified live instead (verify-self outcome 4).

    #[test]
    fn open_project_paths_lists_every_registered_workspace() {
        let a = tempfile::TempDir::new().unwrap();
        let b = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(a.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        reg.register(b.path(), "ws-2".to_string(), crate::agent::Agent::Claude);

        let mut paths = reg.open_project_paths();
        paths.sort();
        let mut want = vec![canonical_key(a.path()), canonical_key(b.path())];
        want.sort();
        assert_eq!(
            paths, want,
            "app-quit must see EVERY open workspace — a missing path means that project's \
             flag is never cleared, and the next open fires a spurious /resume"
        );
    }

    #[test]
    fn open_project_paths_is_empty_with_no_workspaces_open() {
        let reg = WorkspaceRegistry::new();
        assert!(
            reg.open_project_paths().is_empty(),
            "quitting with nothing open must clear nothing"
        );
    }

    #[test]
    fn open_project_paths_drops_a_deregistered_workspace() {
        // A workspace closed BEFORE the quit already cleared its own flag via the close
        // route; app-quit must not revisit it (harmless but wasteful), and more importantly
        // the list must track the live set rather than everything ever opened.
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        reg.deregister(dir.path());
        assert!(reg.open_project_paths().is_empty());
    }

    #[test]
    fn open_project_paths_returns_canonicalized_keys() {
        // ⚠️ Load-bearing for M12 WP2. The flag is keyed through `session_state::key_for`,
        // which canonicalizes; app-quit's clear must therefore be handed the SAME form or
        // it silently clears nothing (no error — just a stale flag firing a later /resume).
        // A `/tmp/...` TempDir is the natural probe on macOS, where `/tmp` is a symlink to
        // `/private/tmp`, so an uncanonicalized path would differ visibly here.
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);

        let paths = reg.open_project_paths();
        assert_eq!(paths.len(), 1);
        assert_eq!(
            paths[0],
            canonical_key(dir.path()),
            "the returned key must be the canonicalized form the flag store also uses"
        );
    }

    #[test]
    fn to_update_drops_unmapped_event_even_when_cwd_registered() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        // A non-lifecycle event is a no-op regardless of cwd registration.
        let event = ev("PreToolUse", &dir.path().to_string_lossy());
        assert!(to_update(&event, &reg).is_none());
    }

    #[test]
    fn to_update_uses_message_as_snippet_for_notification() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);
        let mut event = ev("Notification", &dir.path().to_string_lossy());
        event.message = Some("Claude needs your permission".to_string());

        let update = to_update(&event, &reg).unwrap();
        assert_eq!(update.state, WorkspaceState::AwaitingInput);
        assert_eq!(
            update.last_output_snippet.as_deref(),
            Some("Claude needs your permission")
        );
    }

    #[test]
    fn to_update_carries_notification_type_and_drops_informational() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "ws-1".to_string(), crate::agent::Agent::Claude);

        // An input-needed notification → DTO built, carrying notification_type through.
        let permission = notif(Some("permission_prompt"), &dir.path().to_string_lossy());
        let update = to_update(&permission, &reg).expect("permission_prompt yields a DTO");
        assert_eq!(update.state, WorkspaceState::AwaitingInput);
        assert_eq!(
            update.notification_type.as_deref(),
            Some("permission_prompt")
        );

        // An informational notification → dropped (no-op), prior state preserved.
        let idle = notif(Some("idle_prompt"), &dir.path().to_string_lossy());
        assert!(
            to_update(&idle, &reg).is_none(),
            "an idle_prompt notification must be dropped, not emitted as AwaitingInput"
        );
    }

    // ---- DTO serde-shape contract (folds in SURFACE-2026-06-21-IPC-DTO-FIELD-CASE-TESTS-MISS-SERDE-SHAPE) ----

    #[test]
    fn dto_serde_shape_is_snake_case() {
        // Pin the exact wire keys so WP6's TS type mirrors them verbatim. A future
        // `rename_all`/field rename must break this test, not silently drift.
        let update = WorkspaceStatusUpdate {
            workspace_id: "ws-1".to_string(),
            state: WorkspaceState::Running,
            last_event_at: Some(123),
            last_output_snippet: Some("hi".to_string()),
            notification_type: Some("permission_prompt".to_string()),
            is_turn_start: Some(true),
            is_turn_end: Some(false),
            session_id: Some("sess-abc".to_string()),
            // Absent, as on every hook-derived update: the key set below must NOT grow.
            attention: None,
            link: None,
        };
        let value = serde_json::to_value(&update).unwrap();
        let obj = value.as_object().unwrap();

        // Exact key set, all snake_case (incl. the QoL-WP2 notification_type field, the
        // M13.5-WP3 is_turn_start field, and the M15-WP3 is_turn_end + session_id fields).
        let mut keys: Vec<&String> = obj.keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                &"is_turn_end".to_string(),
                &"is_turn_start".to_string(),
                &"last_event_at".to_string(),
                &"last_output_snippet".to_string(),
                &"notification_type".to_string(),
                &"session_id".to_string(),
                &"state".to_string(),
                &"workspace_id".to_string(),
            ]
        );

        // The state enum serializes snake_case too.
        assert_eq!(obj["state"], serde_json::json!("running"));
        assert_eq!(obj["workspace_id"], serde_json::json!("ws-1"));
        assert_eq!(obj["last_event_at"], serde_json::json!(123));
        assert_eq!(obj["last_output_snippet"], serde_json::json!("hi"));
        assert_eq!(
            obj["notification_type"],
            serde_json::json!("permission_prompt")
        );
        assert_eq!(obj["is_turn_start"], serde_json::json!(true));
        assert_eq!(obj["is_turn_end"], serde_json::json!(false));
        assert_eq!(obj["session_id"], serde_json::json!("sess-abc"));
    }

    #[test]
    fn dto_omits_optional_fields_when_absent() {
        // skip_serializing_if = Option::is_none → minimal wire shape.
        let update = WorkspaceStatusUpdate {
            workspace_id: "ws-1".to_string(),
            state: WorkspaceState::Unknown,
            last_event_at: None,
            last_output_snippet: None,
            notification_type: None,
            is_turn_start: None,
            is_turn_end: None,
            session_id: None,
            attention: None,
            link: None,
        };
        let value = serde_json::to_value(&update).unwrap();
        let obj = value.as_object().unwrap();
        assert!(!obj.contains_key("attention"));
        assert!(!obj.contains_key("last_event_at"));
        assert!(!obj.contains_key("last_output_snippet"));
        assert!(!obj.contains_key("notification_type"));
        assert!(!obj.contains_key("is_turn_start"));
        assert!(!obj.contains_key("is_turn_end"));
        assert!(!obj.contains_key("session_id"));
        assert_eq!(obj["state"], serde_json::json!("unknown"));
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Arch-doc coupling guard (M13.5 WP5).
    //
    // ⚠️ WHY THIS EXISTS: M13.5 WP2 shipped the `BackgroundWork` state on 2026-08-22 and
    // `arch/status-channel-and-surfaces.md` went FOUR DAYS still describing the model as
    // three states. That doc is declared the AUTHORITY in CLAUDE.md ("where the arch/ set
    // and roadmap.md differ, the arch/ set is the authority"), so a stale arch doc does not
    // merely lag — it actively states a refuted model as live specification. Nothing failed;
    // the resync depended on a closing agent remembering a conditional WBS task
    // (`SURFACE-2026-08-26-NO-GATE-FAILS-WHEN-A-SHIPPED-STATE-HAS-NO-ARCH-MENTION`).
    //
    // `tray::aggregate_alarm` already makes a 5th state fail to COMPILE. This is the
    // documentation half of that same property: a 5th state also fails to be UNDOCUMENTED.
    //
    // ⚠️ The variant list is written out literally rather than derived. Rust has no stable
    // variant reflection, and a derive-based list would be satisfied by the enum agreeing
    // with itself. `unknown_variant_is_rejected` below pins the literal list against the
    // real enum via serde, so adding a variant without touching this block fails there.
    // ─────────────────────────────────────────────────────────────────────────────

    /// The authoritative arch doc for this subsystem, embedded at COMPILE time.
    ///
    /// ⚠️ One binding rather than a repeated `include_str!`, so the four-level traversal out
    /// of the crate root into the docs tree is stated once and is greppable. `include_str!`
    /// (not `std::fs`) deliberately: a moved or renamed doc then breaks the BUILD loudly
    /// instead of failing a test at runtime. The TS-side sibling guard uses `node:fs`
    /// because its file is outside the Vite graph — different tool, same intent.
    fn arch_doc() -> &'static str {
        include_str!("../../../workflow-system/product/arch/status-channel-and-surfaces.md")
    }

    /// Anti-vacuity: prove the doc actually loaded and is the file we think it is.
    ///
    /// ⚠️ **A HEAD ANCHOR CANNOT SEE TRUNCATION — truncation eats the TAIL.** So this pins
    /// one anchor near the top (§A) *and* one near the bottom (§B); a file cut in half
    /// still satisfies the first and fails the second. That pair replaces a bare
    /// `doc.len() > 5_000` byte threshold, which was the wrong instrument twice over: the
    /// number was underived (this doc is ~37 KB, so 5 KB was ~7× slack and would miss a
    /// gut-to-20%), and an unexplained numeric threshold is the shape a future reader
    /// LOWERS on first failure instead of investigating.
    fn assert_doc_loaded(doc: &str) {
        assert!(
            doc.contains("## A. Status broadcaster + Unix-socket hook channel"),
            "arch doc missing its §A heading — wrong file, or the include path moved?"
        );
        assert!(
            doc.contains("## B. Three status surfaces (subscribers)"),
            "arch doc missing its §B heading — the file is TRUNCATED (a head-only check \
             would have passed this). Do not relax the assertions below to compensate."
        );
    }

    /// The arch doc must name every wire-visible `WorkspaceState` variant.
    ///
    /// ⚠️ `Unknown` is deliberately EXCLUDED: it is the pre-first-event default and is
    /// never emitted by the broadcaster, so it is not part of the surface contract the doc
    /// describes. The other four all cross the socket and all render.
    #[test]
    fn arch_doc_names_every_emitted_workspace_state() {
        let doc = arch_doc();
        assert_doc_loaded(doc);

        // ⚠️ ANCHORED TO THE SITE, NOT TO FOUR FREE-FLOATING WORDS. The bare variant names
        // are NOT unique to this doc — across the file `Idle` occurs 4×, `Running` 5×,
        // `AwaitingInput` 7×, `BackgroundWork` 3×, in unrelated prose (a menu-bar
        // aggregation sentence, an `aggregate_alarm` note). A `contains("Idle")` loop
        // therefore passes with the state contract *gutted*, which was measured, not
        // supposed: replacing the union below with `state: REDACTED` left the old guard
        // GREEN. That is failure form 12 in `docs/lessons/source-text-guards.md` — "a
        // substring that OCCURS at the site is not ANCHORED to it".
        //
        // ⚠️ AND THE MUTATION PROOF THAT MISSED IT IS THE LESSON: the original probe was a
        // RENAME (`BackgroundWork` -> `BackgroundWorkX`), which tests boundary-matching and
        // is blind to anchoring. `grep -c` is the one-command check that finds this, and it
        // is prescribed by that same lesson. Both target strings below were `grep -c`'d
        // before being relied on: each occurs exactly ONCE.
        for site in [
            // The wire contract itself (the `WorkspaceStatusUpdate` DTO).
            "state: Idle|Running|AwaitingInput|BackgroundWork",
            // The rendered indicator list, which carries `Unknown` too.
            "Idle / Running / AwaitingInput / BackgroundWork / Unknown",
        ] {
            assert!(
                doc.contains(site),
                "arch/status-channel-and-surfaces.md no longer states the full state union \
                 `{site}`. Every emitted WorkspaceState must appear THERE, not merely \
                 somewhere in the file — a shipped state the authoritative arch doc omits \
                 reads as a refuted model left standing as live spec. Document it at the \
                 site; do not weaken this to a bare-word search."
            );
        }
    }

    /// The `BackgroundWork` signal + colour must be recorded, not just the variant name.
    ///
    /// ⚠️ Asserts `background_task_count` specifically, because the WBS, the WP2 CHANGELOG
    /// line and this WP's own plan all said `background_tasks[]` (the ARRAY). The hook
    /// forwards only the array's LENGTH — `command`/`description` in that array are
    /// arbitrary user shell text, the same privacy class as the raw prompt. A doc that
    /// says "array" invites a future reader to forward the tasks themselves.
    #[test]
    fn arch_doc_records_the_background_work_signal_and_colour() {
        let doc = arch_doc();
        assert_doc_loaded(doc);
        assert!(
            doc.contains("background_task_count"),
            "arch doc must name the COUNT field (not `background_tasks[]`) as BackgroundWork's signal"
        );
        assert!(
            doc.contains("a371f7"),
            "arch doc must record BackgroundWork's colour so the three surfaces stay in agreement"
        );
    }

    /// Pins the literal variant list above against the real enum.
    ///
    /// ⚠️ **Measured, not assumed: a 5th variant does not reach this test — it fails to
    /// COMPILE.** Probed by adding one: two `non-exhaustive patterns` errors fire first
    /// (`tray::aggregate_alarm` and one sibling match), so the build stops before any test
    /// runs. This assertion is therefore a **redundant backstop**, not the primary guard —
    /// it earns its place only for the case where a future variant is added *alongside* new
    /// match arms (which compiles cleanly and would otherwise reach the arch doc undocumented).
    /// Recorded so a later reader does not mistake it for the mechanism that actually bites.
    #[test]
    fn every_emitted_variant_round_trips_and_no_fifth_exists() {
        for (variant, wire) in [
            (WorkspaceState::Idle, "idle"),
            (WorkspaceState::Running, "running"),
            (WorkspaceState::AwaitingInput, "awaiting_input"),
            (WorkspaceState::BackgroundWork, "background_work"),
        ] {
            let json = serde_json::to_string(&variant).expect("serialize");
            assert_eq!(json, format!("\"{wire}\""));
        }
        // The sentinel: a name no current variant uses. If someone adds a variant and
        // happens to name it this, that is a deliberate collision, not an accident.
        assert!(
            serde_json::from_str::<WorkspaceState>("\"a_fifth_state_was_added\"").is_err(),
            "a 5th WorkspaceState exists — add it to `arch_doc_names_every_emitted_workspace_state` \
             and document it in arch/status-channel-and-surfaces.md"
        );
    }

    // ---- M16.5 WP4: the verify-human display overlay ----

    /// A registry with one workspace at `cwd`, plus the `Stop` it last emitted.
    fn registry_after_stop(stop_at: u64) -> (WorkspaceRegistry, WorkspaceStatusUpdate) {
        let dir = std::env::temp_dir();
        let mut reg = WorkspaceRegistry::new();
        reg.register(&dir, "ws-1".to_string(), crate::agent::Agent::Claude);
        let cwd = dir.to_string_lossy().to_string();
        let stop = HookEvent {
            timestamp: Some(stop_at),
            ..ev("Stop", &cwd)
        };
        let update = to_update(&stop, &reg).expect("a registered Stop maps");
        reg.record_emitted(&update);
        (reg, update)
    }

    #[test]
    fn a_hook_derived_update_serializes_byte_identically_to_before_the_overlay() {
        // ⚠️ The gate-OFF guarantee at the wire: no hook event ever carries `attention`, so
        // the JSON every surface receives is exactly the pre-WP4 string.
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            Path::new("/nonexistent-wp4"),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let stop = HookEvent {
            timestamp: Some(42),
            session_id: "s".to_string(),
            ..ev("Stop", "/nonexistent-wp4")
        };
        let json = serde_json::to_string(&to_update(&stop, &reg).unwrap()).unwrap();
        assert_eq!(
            json,
            r#"{"workspace_id":"ws-1","state":"idle","last_event_at":42,"is_turn_start":false,"is_turn_end":true,"session_id":"s"}"#
        );
    }

    #[test]
    fn promote_applies_to_the_stop_it_names_and_reads_as_awaiting_on_display_only() {
        let (mut reg, stop) = registry_after_stop(100);
        let shown = reg
            .promote("ws-1", 100, Attention::VerifyHuman)
            .expect("the named Stop is still the latest event");
        assert_eq!(shown.attention, Some(Attention::VerifyHuman));
        // ⚠️ `state` stays the hook truth, so guards reading it are unaffected (Q1).
        assert_eq!(shown.state, WorkspaceState::Idle);
        assert_eq!(display_state(&shown), WorkspaceState::AwaitingInput);
        assert_eq!(display_state(&stop), WorkspaceState::Idle);
        // ⚠️ The re-emit must not read as a second turn end or a turn start.
        assert_eq!(shown.is_turn_end, None);
        assert_eq!(shown.is_turn_start, None);
        assert_eq!(shown.last_event_at, Some(100));
        assert_eq!(
            serde_json::to_value(&shown).unwrap()["attention"],
            serde_json::json!("verify_human")
        );
    }

    #[test]
    fn snapshot_is_every_recorded_workspace_current_view_and_nothing_else() {
        let (mut reg, _) = registry_after_stop(100);
        // A second open workspace with no event yet: absent, so a late surface keeps it Unknown.
        reg.register(
            Path::new("/nonexistent-snapshot"),
            "ws-2".to_string(),
            crate::agent::Agent::Claude,
        );
        reg.promote("ws-1", 100, Attention::VerifyHuman)
            .expect("the named Stop is still the latest event");

        let snap = reg.snapshot();
        // Exactly the current view: the overlay is on and the turn markers are cleared, so a late
        // surface folding it shows what the others show and never reads a second turn end.
        assert_eq!(snap, vec![reg.current_view("ws-1").unwrap()]);
        assert_eq!(snap[0].attention, Some(Attention::VerifyHuman));
        assert_eq!(snap[0].is_turn_end, None);
        assert_eq!(snap[0].is_turn_start, None);

        // A closed workspace leaves the snapshot with its record.
        reg.deregister(&std::env::temp_dir());
        assert_eq!(reg.snapshot(), vec![]);
    }

    #[test]
    fn promote_is_refused_when_a_newer_event_arrived_or_the_stop_is_not_named() {
        // A reply typed inside the decision window: the newer UserPromptSubmit is the record.
        let (mut reg, _) = registry_after_stop(100);
        let cwd = std::env::temp_dir().to_string_lossy().to_string();
        let reply = HookEvent {
            timestamp: Some(200),
            ..ev("UserPromptSubmit", &cwd)
        };
        reg.record_emitted(&to_update(&reply, &reg).unwrap());
        assert_eq!(reg.promote("ws-1", 100, Attention::VerifyHuman), None);

        // An older/other Stop's identity.
        let (mut reg, _) = registry_after_stop(100);
        assert_eq!(reg.promote("ws-1", 99, Attention::VerifyHuman), None);

        // An unknown workspace, and a workspace with no record yet.
        assert_eq!(reg.promote("ws-404", 100, Attention::VerifyHuman), None);
        let mut fresh = WorkspaceRegistry::new();
        fresh.register(
            &std::env::temp_dir(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        assert_eq!(fresh.promote("ws-1", 100, Attention::VerifyHuman), None);

        // A latest record that is not a turn end (same timestamp, different event).
        let mut reg = WorkspaceRegistry::new();
        reg.register(
            &std::env::temp_dir(),
            "ws-1".to_string(),
            crate::agent::Agent::Claude,
        );
        let not_a_stop = HookEvent {
            timestamp: Some(100),
            ..ev("PostToolUse", &cwd)
        };
        reg.record_emitted(&to_update(&not_a_stop, &reg).unwrap());
        assert_eq!(reg.promote("ws-1", 100, Attention::VerifyHuman), None);
    }

    #[test]
    fn the_next_recorded_event_clears_the_overlay() {
        let (mut reg, _) = registry_after_stop(100);
        reg.promote("ws-1", 100, Attention::VerifyHuman).unwrap();
        let cwd = std::env::temp_dir().to_string_lossy().to_string();
        let next = to_update(
            &HookEvent {
                timestamp: Some(300),
                ..ev("UserPromptSubmit", &cwd)
            },
            &reg,
        )
        .unwrap();
        reg.record_emitted(&next);
        assert_eq!(next.attention, None, "hook events never carry the overlay");
        assert!(reg.clear_attention().is_empty(), "nothing left to clear");
    }

    #[test]
    fn clear_attention_re_emits_each_live_overlay_cleared_and_deregister_forgets() {
        let (mut reg, _) = registry_after_stop(100);
        reg.promote("ws-1", 100, Attention::VerifyHuman).unwrap();
        let cleared = reg.clear_attention();
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].workspace_id, "ws-1");
        assert_eq!(cleared[0].attention, None);
        assert_eq!(
            cleared[0].is_turn_end, None,
            "a clear is not a turn end either"
        );
        assert_eq!(display_state(&cleared[0]), WorkspaceState::Idle);
        assert!(reg.clear_attention().is_empty(), "idempotent");

        // Close the workspace: its record (and any overlay) goes with it.
        let (mut reg, _) = registry_after_stop(100);
        reg.promote("ws-1", 100, Attention::VerifyHuman).unwrap();
        reg.deregister(&std::env::temp_dir());
        assert!(reg.clear_attention().is_empty());
        assert_eq!(reg.promote("ws-1", 100, Attention::VerifyHuman), None);
    }

    #[test]
    fn display_state_promotes_background_work_too() {
        // needs-you-outranks-busy: a verify-human pause with a dev server up reads blue.
        let (_, stop) = registry_after_stop(1);
        let busy = WorkspaceStatusUpdate {
            state: WorkspaceState::BackgroundWork,
            attention: Some(Attention::VerifyHuman),
            ..stop
        };
        assert_eq!(display_state(&busy), WorkspaceState::AwaitingInput);
    }

    #[test]
    fn a_promoted_stop_survives_the_wire_and_lights_the_tray() {
        // M16.5 WP4 Phase 2 — THE CONSUMING-SURFACE TEST for the overlay, codifying the live
        // verify-self run (a real Stop on the dev socket, then `workspace_status_promote`).
        // The pieces each have tests; this asserts they COMPOSE: the re-emit the command builds
        // crosses the wire, parses the way the tray parses it, and folds to a LIT glyph through
        // the tray's own `aggregate_alarm`. Both Stop states, because blue must win over purple
        // (needs-you-outranks-busy).
        use crate::tray::{aggregate_alarm, AlarmState};
        for (bg, truth) in [
            (0, WorkspaceState::Idle),
            (1, WorkspaceState::BackgroundWork),
        ] {
            let mut registry = WorkspaceRegistry::default();
            registry.register(
                Path::new("/proj"),
                "ws-1".to_string(),
                crate::agent::Agent::Claude,
            );
            let stop = HookEvent {
                timestamp: Some(500),
                background_task_count: Some(bg),
                background_task_types: Some(vec!["shell".to_string(); bg as usize]),
                ..ev("Stop", "/proj")
            };
            let emitted = to_update(&stop, &registry).unwrap();
            registry.record_emitted(&emitted);
            // Before the overlay the tray is neutral for both states.
            assert_eq!(
                aggregate_alarm(&[display_state(&emitted)]),
                AlarmState::Neutral
            );

            let reemit = registry
                .promote("ws-1", 500, Attention::VerifyHuman)
                .expect("the named Stop is still the latest event");
            let wire = serde_json::to_string(&reemit).unwrap();
            let seen: WorkspaceStatusUpdate = serde_json::from_str(&wire).unwrap();

            assert_eq!(
                seen.state, truth,
                "the wire keeps the hook truth for {truth:?}"
            );
            assert_eq!(seen.attention, Some(Attention::VerifyHuman));
            assert_eq!(
                seen.is_turn_end, None,
                "the re-emit is not a second turn end"
            );
            assert_eq!(
                aggregate_alarm(&[display_state(&seen)]),
                AlarmState::Attention,
                "an overlaid {truth:?} must light the tray"
            );
        }
    }

    // ── M17 WP2: remote keys pass through canonical_key ─────────────────────────────

    /// Removes what the test created under the process cwd, even on panic.
    struct CwdDirGuard {
        created_root: Option<std::path::PathBuf>,
        created_leaf: std::path::PathBuf,
    }
    impl Drop for CwdDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.created_leaf);
            if let Some(root) = &self.created_root {
                // Only if WE created `ssh:` and it is now empty.
                let _ = std::fs::remove_dir(root);
            }
        }
    }

    /// ⚠️ The trap D2 closes: `Path::new("ssh://h/p")` is RELATIVE, so without the pass-through
    /// `canonicalize` resolves it against the cwd and, when `./ssh:/h/p` exists, re-keys the
    /// remote workspace onto a LOCAL absolute path. This test creates exactly that directory,
    /// under the test cwd (`src-tauri/`). A killed run leaves it behind (`src-tauri/.gitignore`
    /// covers `/ssh:/`), and a running `pnpm tauri:dev` watcher may rebuild on its creation.
    #[test]
    fn canonical_key_passes_a_remote_key_through_even_when_a_cwd_relative_match_exists() {
        let cwd = std::env::current_dir().unwrap();
        let root = cwd.join("ssh:");
        let created_root = (!root.exists()).then(|| root.clone());
        let host = format!("claudesk-ck-{}", std::process::id());
        let leaf = root.join(&host);
        std::fs::create_dir_all(leaf.join("a")).unwrap();
        let _guard = CwdDirGuard {
            created_root,
            created_leaf: leaf,
        };

        let key = format!("ssh://{host}/a");
        // Premise: the cwd-relative resolution really would succeed (the trap is armed).
        assert!(
            Path::new(&key).canonicalize().is_ok(),
            "premise: ./{key} must resolve for this test to discriminate"
        );
        assert_eq!(canonical_key(Path::new(&key)), key);
    }

    #[test]
    fn canonical_key_still_canonicalizes_a_local_path() {
        // Positive control for the pass-through: a real local dir is still resolved.
        let dir = tempfile::TempDir::new().unwrap();
        let canon = dir.path().canonicalize().unwrap();
        assert_eq!(
            canonical_key(dir.path()),
            canon.to_string_lossy().into_owned()
        );
    }

    // ---- M19 WP5: agent-matched routing (arch/agent-clis.md §C) ----

    /// A line from `agent`'s hook at `cwd`: the drain's own event shape (untagged for Claude Code,
    /// as every CC hook line is).
    fn line_from(agent: Agent, name: &str, cwd: &Path) -> HookEvent {
        HookEvent {
            agent: crate::agent::Agent::to_stored(agent).map(str::to_string),
            ..ev(name, &cwd.to_string_lossy())
        }
    }

    /// The event that turns a dot Running in each vocabulary.
    fn running_line(agent: Agent, cwd: &Path) -> HookEvent {
        match agent {
            Agent::Claude => line_from(agent, "UserPromptSubmit", cwd),
            Agent::Agy => line_from(agent, "PreInvocation", cwd),
        }
    }

    /// (a) + (b): a workspace is moved only by its own agent's events, in both directions. Checked
    /// at `resolve` AND through `to_update` (the drain's transform), at the SAME cwd.
    #[test]
    fn an_event_routes_only_to_a_workspace_of_its_own_agent() {
        let dir = tempfile::TempDir::new().unwrap();
        for (registered, other) in [(Agent::Agy, Agent::Claude), (Agent::Claude, Agent::Agy)] {
            let mut reg = WorkspaceRegistry::new();
            reg.register(dir.path(), "ws-1".to_string(), registered);
            let cwd = dir.path().to_string_lossy().to_string();

            assert_eq!(
                reg.resolve(None, &cwd, registered),
                Some("ws-1".to_string()),
                "{registered:?} event at its own {registered:?} workspace"
            );
            assert_eq!(
                reg.resolve(None, &cwd, other),
                None,
                "{other:?} event must not move a {registered:?} workspace"
            );

            let own = to_update(&running_line(registered, dir.path()), &reg);
            assert_eq!(own.map(|u| u.workspace_id), Some("ws-1".to_string()));
            assert_eq!(
                to_update(&running_line(other, dir.path()), &reg),
                None,
                "{other:?} line at a {registered:?} workspace's cwd"
            );
        }
    }

    /// (c): the agent filter runs BEFORE the longest-prefix rank, so an `agy` event inside a CC
    /// workspace nested in an `agy` one reaches the OUTER `agy` workspace, and a CC event there
    /// reaches the inner CC one.
    #[test]
    fn the_agent_filter_runs_before_the_nearest_workspace_rank() {
        let outer = tempfile::TempDir::new().unwrap();
        let inner = outer.path().join("y");
        let deep = inner.join("z");
        std::fs::create_dir_all(&deep).unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(outer.path(), "ws-agy".to_string(), Agent::Agy);
        reg.register(&inner, "ws-cc".to_string(), Agent::Claude);
        let cwd = deep.to_string_lossy().to_string();
        assert_eq!(
            reg.resolve(None, &cwd, Agent::Agy),
            Some("ws-agy".to_string())
        );
        assert_eq!(
            reg.resolve(None, &cwd, Agent::Claude),
            Some("ws-cc".to_string())
        );
    }

    /// The consuming surface, as Phase 2's live check drove it (2026-12-02): a CC workspace and an
    /// `agy` workspace open TOGETHER, and the drain's own sequence of lines. Each dropped line
    /// leaves BOTH recorded views exactly as they were; each own-agent line moves only its own.
    #[test]
    fn the_drain_routes_a_two_agent_sequence_like_the_live_check() {
        use WorkspaceState::*;
        let cc_dir = tempfile::TempDir::new().unwrap();
        let agy_dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(cc_dir.path(), "ws-cc".to_string(), Agent::Claude);
        reg.register(agy_dir.path(), "ws-agy".to_string(), Agent::Agy);
        let state_of = |reg: &WorkspaceRegistry, id: &str| reg.current_view(id).map(|u| u.state);
        let agy_stop = |idle: bool| HookEvent {
            fully_idle: Some(idle),
            ..line_from(Agent::Agy, "Stop", agy_dir.path())
        };

        /// One drained line: where it must reach (`None` = dropped) and both views after it.
        struct Step<'a> {
            line: HookEvent,
            reaches: Option<&'a str>,
            cc_after: Option<WorkspaceState>,
            agy_after: Option<WorkspaceState>,
        }
        let step = |line, reaches, cc_after, agy_after| Step {
            line,
            reaches,
            cc_after,
            agy_after,
        };
        let steps = [
            step(
                running_line(Agent::Agy, agy_dir.path()),
                Some("ws-agy"),
                None,
                Some(Running),
            ),
            step(
                running_line(Agent::Claude, agy_dir.path()),
                None,
                None,
                Some(Running),
            ),
            step(
                running_line(Agent::Agy, cc_dir.path()),
                None,
                None,
                Some(Running),
            ),
            step(
                running_line(Agent::Claude, cc_dir.path()),
                Some("ws-cc"),
                Some(Running),
                Some(Running),
            ),
            step(
                agy_stop(false),
                Some("ws-agy"),
                Some(Running),
                Some(BackgroundWork),
            ),
            step(agy_stop(true), Some("ws-agy"), Some(Running), Some(Idle)),
        ];
        for (i, s) in steps.into_iter().enumerate() {
            let (_, resolved, update) = drain_step(&mut reg, &s.line);
            assert_eq!(resolved.as_deref(), s.reaches, "step {i}: {:?}", s.line);
            assert_eq!(update.is_some(), s.reaches.is_some(), "step {i}");
            assert_eq!(state_of(&reg, "ws-cc"), s.cc_after, "step {i}: ws-cc");
            assert_eq!(state_of(&reg, "ws-agy"), s.agy_after, "step {i}: ws-agy");
        }
    }

    /// (d): a line tagged with an agent this build does not know resolves to nothing, even where
    /// a workspace of every known agent would match its cwd.
    #[test]
    fn an_unknown_agent_tag_resolves_to_no_workspace() {
        let dir = tempfile::TempDir::new().unwrap();
        for registered in Agent::ALL {
            let mut reg = WorkspaceRegistry::new();
            reg.register(dir.path(), "ws-1".to_string(), registered);
            let event = HookEvent {
                agent: Some("codex".to_string()),
                ..ev("UserPromptSubmit", &dir.path().to_string_lossy())
            };
            assert_eq!(resolve_event(&reg, &event), None, "{registered:?}");
            let (_, resolved, update) = drain_step(&mut reg, &event);
            assert_eq!((resolved, update), (None, None), "{registered:?}");
        }
    }

    // ---- M17 WP4: (origin, cwd) routing (AC-3.1, AC-3.2, AC-3.4) ----

    const HOST_A: &str = "u@host-a";
    const HOST_B: &str = "u@host-b";

    fn origin_of(host: &str) -> String {
        crate::remote_cmd::hook_origin(host)
    }

    /// Register a remote row the way the frontend does: by its `ssh://host/path` key.
    fn register_remote(reg: &mut WorkspaceRegistry, host: &str, path: &str, id: &str) {
        let key = crate::config_store::remote_key(host, path);
        reg.register(Path::new(&key), id.to_string(), crate::agent::Agent::Claude);
    }

    /// AC-3.2 (a): a remote session whose cwd equals a LOCAL workspace's path never lights the
    /// local tile. With a remote workspace at that path on the same host, the event goes there.
    #[test]
    fn a_remote_event_at_a_local_workspace_path_never_lights_the_local_tile() {
        let dir = tempfile::TempDir::new().unwrap();
        let canon = dir.path().canonicalize().unwrap();
        let cwd = canon.to_string_lossy().into_owned();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "local".to_string(), crate::agent::Agent::Claude);
        assert_eq!(
            reg.resolve(None, &cwd, crate::agent::Agent::Claude),
            Some("local".to_string()),
            "control"
        );
        let a = origin_of(HOST_A);
        assert_eq!(
            reg.resolve(Some(&a), &cwd, crate::agent::Agent::Claude),
            None
        );
        let stop = HookEvent {
            origin: Some(a.clone()),
            ..ev("Stop", &cwd)
        };
        assert_eq!(
            to_update(&stop, &reg),
            None,
            "to_update routes the same way"
        );

        register_remote(&mut reg, HOST_A, &cwd, "remote");
        assert_eq!(
            reg.resolve(Some(&a), &cwd, crate::agent::Agent::Claude),
            Some("remote".to_string())
        );
        assert_eq!(
            reg.resolve(None, &cwd, crate::agent::Agent::Claude),
            Some("local".to_string())
        );
    }

    /// AC-3.2 (b): a local session whose cwd equals a REMOTE workspace's path never lights it.
    /// The path does not exist locally, so the local event's cwd falls back to the same raw
    /// string as the remote path: only the scope keeps them apart.
    #[test]
    fn a_local_event_at_a_remote_workspace_path_never_lights_the_remote_tile() {
        let path = "/Users/u/claudesk-wp4-no-such-local-dir";
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, path, "remote");
        assert_eq!(
            reg.resolve(Some(&origin_of(HOST_A)), path, crate::agent::Agent::Claude),
            Some("remote".to_string()),
            "control"
        );
        assert_eq!(reg.resolve(None, path, crate::agent::Agent::Claude), None);
        assert_eq!(to_update(&ev("Stop", path), &reg), None);
    }

    /// AC-3.2 (c): an origin-tagged event from a CC session Claudesk did not start on that host
    /// (its cwd is outside every remote workspace there) is dropped. A subdirectory of the
    /// workspace still resolves (the existing longest-ancestor match, on the remote path).
    #[test]
    fn an_origin_tagged_event_outside_every_remote_workspace_is_dropped() {
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, "/Users/u/proj", "remote");
        let a = origin_of(HOST_A);
        assert_eq!(
            reg.resolve(Some(&a), "/Users/u/other", crate::agent::Agent::Claude),
            None
        );
        assert_eq!(
            reg.resolve(Some(&a), "/Users/u/proj-two", crate::agent::Agent::Claude),
            None,
            "a sibling"
        );
        assert_eq!(
            reg.resolve(Some(&a), "/Users/u", crate::agent::Agent::Claude),
            None,
            "the parent"
        );
        assert_eq!(
            reg.resolve(
                Some(&a),
                "/Users/u/proj/src-tauri",
                crate::agent::Agent::Claude
            ),
            Some("remote".to_string()),
            "a subdirectory still resolves"
        );
    }

    /// AC-3.2 (d): host A's event never lights host B's workspace at the same path, and an
    /// origin no open workspace has (a host with no remote row) lights nothing.
    #[test]
    fn an_event_from_host_a_never_lights_host_b_at_the_same_path() {
        let path = "/Users/u/proj";
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, path, "ws-a");
        register_remote(&mut reg, HOST_B, path, "ws-b");
        assert_ne!(origin_of(HOST_A), origin_of(HOST_B));
        assert_eq!(
            reg.resolve(Some(&origin_of(HOST_A)), path, crate::agent::Agent::Claude),
            Some("ws-a".to_string())
        );
        assert_eq!(
            reg.resolve(Some(&origin_of(HOST_B)), path, crate::agent::Agent::Claude),
            Some("ws-b".to_string())
        );
        assert_eq!(
            reg.resolve(
                Some(&origin_of("u@host-c")),
                path,
                crate::agent::Agent::Claude
            ),
            None
        );
    }

    /// AC-3.4: a remote key never goes through local canonicalization, on either side. The
    /// remote path here is a REAL local dir in its non-canonical spelling (`/var/folders/...`,
    /// which canonicalizes to `/private/var/...` on macOS), so canonicalizing either the stored
    /// path or the event's cwd would break the match.
    #[test]
    fn a_remote_path_and_cwd_are_never_canonicalized_locally() {
        let dir = tempfile::TempDir::new().unwrap();
        let raw = dir.path().to_string_lossy().into_owned();
        let canon = dir.path().canonicalize().unwrap();
        assert_ne!(
            raw,
            canon.to_string_lossy(),
            "precondition: the temp dir's spelling is non-canonical"
        );
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, &raw, "remote");
        let key = crate::config_store::remote_key(HOST_A, &raw);
        assert_eq!(
            reg.open_project_paths(),
            vec![key],
            "the key is stored as given"
        );
        assert_eq!(
            reg.resolve(Some(&origin_of(HOST_A)), &raw, crate::agent::Agent::Claude),
            Some("remote".to_string())
        );
    }

    /// The close path finds a remote workspace's id by its exact key (the tray forgets it),
    /// although no event resolve could reach it without an origin.
    #[test]
    fn workspace_id_for_finds_local_and_remote_rows_by_key() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "local".to_string(), crate::agent::Agent::Claude);
        register_remote(&mut reg, HOST_A, "/Users/u/proj", "remote");
        let key = crate::config_store::remote_key(HOST_A, "/Users/u/proj");
        assert_eq!(reg.workspace_id_for(dir.path()), Some("local".to_string()));
        assert_eq!(
            reg.workspace_id_for(Path::new(&key)),
            Some("remote".to_string())
        );
        reg.deregister(Path::new(&key));
        assert_eq!(reg.workspace_id_for(Path::new(&key)), None);
        assert_eq!(reg.len(), 1);
    }

    /// M17 WP4 (AC-3.3): a remote row whose stored path reaches the folder through a symlink still
    /// resolves, because CC reports the PHYSICAL cwd and the registry matches the alias too. The
    /// alias applies only to its own key's workspace, never a local row or another host's.
    #[test]
    fn a_remote_rows_physical_path_alias_resolves_its_events() {
        let stored = "/Users/u/proj-link";
        let real = "/Volumes/data/proj";
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, stored, "remote");
        register_remote(&mut reg, HOST_B, stored, "remote-b");
        let a = origin_of(HOST_A);
        assert_eq!(
            reg.resolve(
                Some(&a),
                "/Volumes/data/proj/src",
                crate::agent::Agent::Claude
            ),
            None,
            "control: before the alias, the physical cwd matches nothing"
        );
        reg.set_remote_realpath(
            &crate::config_store::remote_key(HOST_A, stored),
            Some(real.into()),
        );
        assert_eq!(
            reg.resolve(
                Some(&a),
                "/Volumes/data/proj/src",
                crate::agent::Agent::Claude
            ),
            Some("remote".to_string())
        );
        assert_eq!(
            reg.resolve(Some(&a), stored, crate::agent::Agent::Claude),
            Some("remote".to_string()),
            "the stored path still matches"
        );
        assert_eq!(
            reg.resolve(Some(&origin_of(HOST_B)), real, crate::agent::Agent::Claude),
            None,
            "host B's row at the same stored path has no alias"
        );
        assert_eq!(
            reg.resolve(None, real, crate::agent::Agent::Claude),
            None,
            "never a local event"
        );
    }

    /// An alias recorded for a key never applies to a LOCAL row, even one registered under the
    /// same string (defensive: the alias map is keyed by remote keys only).
    #[test]
    fn an_alias_never_applies_to_a_local_row() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "local".to_string(), crate::agent::Agent::Claude);
        let key = canonical_key(dir.path());
        reg.set_remote_realpath(&key, Some("/elsewhere".into()));
        assert_eq!(
            reg.resolve(None, "/elsewhere", crate::agent::Agent::Claude),
            None
        );
    }

    /// paydown-2026-11-27 WP10: a later spawn that finds NO alias (the symlink was removed, or the
    /// exec gave no usable answer) clears the earlier one, so the old physical folder's events stop
    /// routing to the row. A new alias replaces the old one.
    #[test]
    fn a_spawn_with_no_alias_clears_the_stored_one_and_a_new_one_replaces_it() {
        let stored = "/Users/u/proj-link";
        let key = crate::config_store::remote_key(HOST_A, stored);
        let a = origin_of(HOST_A);
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, stored, "remote");
        reg.set_remote_realpath(&key, Some("/Volumes/old".into()));
        assert_eq!(
            reg.resolve(Some(&a), "/Volumes/old/src", crate::agent::Agent::Claude),
            Some("remote".to_string()),
            "control: the alias routes"
        );
        reg.set_remote_realpath(&key, Some("/Volumes/new".into()));
        assert_eq!(
            reg.resolve(Some(&a), "/Volumes/old/src", crate::agent::Agent::Claude),
            None,
            "replaced"
        );
        assert_eq!(
            reg.resolve(Some(&a), "/Volumes/new/src", crate::agent::Agent::Claude),
            Some("remote".to_string())
        );
        reg.set_remote_realpath(&key, None);
        assert_eq!(
            reg.resolve(Some(&a), "/Volumes/new/src", crate::agent::Agent::Claude),
            None,
            "cleared"
        );
        assert_eq!(
            reg.resolve(Some(&a), stored, crate::agent::Agent::Claude),
            Some("remote".to_string()),
            "the stored path still routes"
        );
    }

    /// paydown-2026-11-27 WP10: deregister drops the row's alias with its workspace, so a reopen
    /// that finds no alias does not inherit the old one.
    #[test]
    fn deregister_drops_the_rows_alias() {
        let stored = "/Users/u/proj-link";
        let key = crate::config_store::remote_key(HOST_A, stored);
        let a = origin_of(HOST_A);
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, stored, "remote");
        reg.set_remote_realpath(&key, Some("/Volumes/old".into()));
        reg.deregister(Path::new(&key));
        register_remote(&mut reg, HOST_A, stored, "reopened");
        assert_eq!(
            reg.resolve(Some(&a), stored, crate::agent::Agent::Claude),
            Some("reopened".to_string()),
            "control: the reopened row routes"
        );
        assert_eq!(
            reg.resolve(Some(&a), "/Volumes/old/src", crate::agent::Agent::Claude),
            None,
            "the closed workspace's alias outlived it"
        );
    }

    // ---- M17 WP4: the link overlay (AC-6) ----

    const PROJ: &str = "/Users/u/proj";

    fn remote_reg() -> (WorkspaceRegistry, String) {
        let mut reg = WorkspaceRegistry::new();
        register_remote(&mut reg, HOST_A, PROJ, "ws-r");
        (reg, crate::config_store::remote_key(HOST_A, PROJ))
    }

    fn remote_event(name: &str) -> HookEvent {
        HookEvent {
            origin: Some(origin_of(HOST_A)),
            ..ev(name, PROJ)
        }
    }

    fn reconnecting() -> Option<LinkOverlay> {
        Some(LinkOverlay {
            status: LinkOverlayStatus::Reconnecting,
            host: "host-a".into(),
        })
    }

    /// AC-6.1/6.2: a drop re-emits the LAST state with the overlay, so surfaces dim the last hue;
    /// the turn markers are cleared (a re-emit must not read as a second turn end).
    #[test]
    fn a_link_drop_re_emits_the_last_state_with_the_overlay() {
        let (mut reg, key) = remote_reg();
        let (_, _, stop) = drain_step(&mut reg, &remote_event("Stop"));
        assert_eq!(stop.as_ref().unwrap().is_turn_end, Some(true));
        let u = reg
            .set_link_overlay(&key, reconnecting())
            .expect("an update");
        assert_eq!(u.workspace_id, "ws-r");
        assert_eq!(u.state, WorkspaceState::Idle, "the last state, kept");
        assert_eq!(u.link, reconnecting());
        assert_eq!((u.is_turn_start, u.is_turn_end), (None, None));
    }

    /// AC-6.1: a still-running remote CC can report over an Up link while its re-attach is pending;
    /// those events keep the overlay on the wire and in the record.
    #[test]
    fn a_hook_event_during_a_pending_reattach_keeps_the_overlay() {
        let (mut reg, key) = remote_reg();
        reg.set_link_overlay(&key, reconnecting());
        let (_, _, u) = drain_step(&mut reg, &remote_event("UserPromptSubmit"));
        let u = u.expect("the event still routes");
        assert_eq!(u.state, WorkspaceState::Running);
        assert_eq!(u.link, reconnecting(), "stamped on the emitted update");
        assert_eq!(
            reg.link_of("ws-r"),
            reconnecting(),
            "and kept in the record"
        );
    }

    /// AC-6.3: re-attached → the overlay goes off and the workspace reads Unknown (missed events are
    /// not replayed or guessed); any `attention` goes with it; the next event reads normally.
    #[test]
    fn a_reattach_reads_unknown_until_the_next_event() {
        let (mut reg, key) = remote_reg();
        drain_step(&mut reg, &remote_event("UserPromptSubmit"));
        reg.set_link_overlay(&key, reconnecting());
        let u = reg.set_link_overlay(&key, None).expect("an update");
        assert_eq!(u.state, WorkspaceState::Unknown);
        assert_eq!((u.link.clone(), u.attention), (None, None));
        assert_eq!(u.last_output_snippet, None, "nothing carried over");
        assert_eq!(
            reg.set_link_overlay(&key, None),
            None,
            "a second clear is a no-op"
        );
        let (_, _, next) = drain_step(&mut reg, &remote_event("Stop"));
        let next = next.unwrap();
        assert_eq!((next.state, next.link), (WorkspaceState::Idle, None));
    }

    #[test]
    fn a_drop_before_any_event_shows_unknown_with_the_overlay() {
        let (mut reg, key) = remote_reg();
        let u = reg.set_link_overlay(&key, reconnecting()).unwrap();
        assert_eq!((u.state, u.link), (WorkspaceState::Unknown, reconnecting()));
    }

    #[test]
    fn an_unknown_key_or_a_repeated_edge_changes_nothing() {
        let (mut reg, key) = remote_reg();
        let other = crate::config_store::remote_key(HOST_B, PROJ);
        assert_eq!(reg.set_link_overlay(&other, reconnecting()), None);
        assert!(reg.set_link_overlay(&key, reconnecting()).is_some());
        assert_eq!(
            reg.set_link_overlay(&key, reconnecting()),
            None,
            "already on"
        );
        assert_eq!(
            reg.set_link_overlay(&crate::config_store::remote_key(HOST_A, "/x"), None),
            None
        );
    }

    /// A closed workspace's overlay must not outlive it.
    #[test]
    fn deregister_drops_the_link_overlay() {
        let (mut reg, key) = remote_reg();
        reg.set_link_overlay(&key, reconnecting());
        reg.deregister(Path::new(&key));
        assert_eq!(reg.link_of("ws-r"), None);
    }

    /// AC-6.2: the tray folds the UNDERLYING state, because `display_state` ignores the overlay: a
    /// lost session that was awaiting input keeps the alarm lit.
    #[test]
    fn display_state_ignores_the_link_overlay() {
        let (_, stop) = registry_after_stop(1);
        for state in [
            WorkspaceState::AwaitingInput,
            WorkspaceState::Running,
            WorkspaceState::Idle,
        ] {
            let u = WorkspaceStatusUpdate {
                state,
                link: reconnecting(),
                ..stop.clone()
            };
            assert_eq!(display_state(&u), state);
        }
    }

    // ---- paydown-2026-11-27 WP10: settle-on-emit (the stale-overlay emit race) ----

    /// A recording emit for [`emit_settled`]: every emitted update, in wire order.
    type Wire = std::cell::RefCell<Vec<WorkspaceStatusUpdate>>;

    fn record(wire: &Wire) -> impl Fn(&WorkspaceStatusUpdate) -> Result<(), String> + '_ {
        move |u| {
            wire.borrow_mut().push(u.clone());
            Ok(())
        }
    }

    fn view_of(registry: &Mutex<WorkspaceRegistry>, id: &str) -> WorkspaceStatusUpdate {
        registry.lock().unwrap().current_view(id).expect("a record")
    }

    /// The finding's case: the drain stamps the live overlay onto a hook update, then `Attached`
    /// clears it and its Unknown reaches the wire BEFORE the drain's stamped update. Without the
    /// settle, the dimmed stale update would be the last thing on the wire.
    #[test]
    fn a_drain_update_overtaken_by_attached_still_settles_on_the_registry_view() {
        let (mut reg, key) = remote_reg();
        reg.set_link_overlay(&key, reconnecting());
        let (_, _, stamped) = drain_step(&mut reg, &remote_event("UserPromptSubmit"));
        let stamped = stamped.unwrap();
        assert_eq!(
            stamped.link,
            reconnecting(),
            "control: stamped with the overlay"
        );
        let registry = Mutex::new(reg);
        let wire = Wire::default();
        let raced = std::cell::Cell::new(false);
        let emit = |u: &WorkspaceStatusUpdate| {
            if !raced.replace(true) {
                // `Attached` decides and emits while the drain's emit is in flight.
                apply_link_edge(&registry, &key, "host-a", LinkEdge::Attached, &|u| {
                    wire.borrow_mut().push(u.clone());
                });
            }
            wire.borrow_mut().push(u.clone());
            Ok(())
        };
        emit_settled(&registry, stamped.clone(), &emit).unwrap();
        let wire = wire.into_inner();
        assert_eq!(
            wire[0].link, None,
            "control: Attached's Unknown landed first"
        );
        assert_eq!(wire[1], stamped, "control: then the drain's stale update");
        let last = wire.last().unwrap();
        assert_eq!(
            last,
            &view_of(&registry, "ws-r"),
            "the wire ends on the registry view"
        );
        assert_eq!(last.link, None, "no stale dimmed tile");
        assert_eq!(last.state, WorkspaceState::Unknown);
    }

    /// The mirror: `Attached` decides first, a hook event is drained and emitted, and THEN
    /// `Attached`'s Unknown lands. The wire must end on the hook state, not on Unknown, and the
    /// corrective emit must not repeat the hook event's turn start.
    #[test]
    fn an_attached_update_overtaken_by_a_drain_still_settles_on_the_registry_view() {
        let (mut reg, key) = remote_reg();
        reg.set_link_overlay(&key, reconnecting());
        let registry = Mutex::new(reg);
        let unknown = {
            let mut r = registry.lock().unwrap();
            r.set_link_overlay(&key, None)
                .expect("Attached clears the overlay")
        };
        let wire = Wire::default();
        let raced = std::cell::Cell::new(false);
        let emit = |u: &WorkspaceStatusUpdate| {
            if !raced.replace(true) {
                // A hook event is drained and emitted while Attached's emit is in flight.
                let (_, _, d) = drain_step(
                    &mut registry.lock().unwrap(),
                    &remote_event("UserPromptSubmit"),
                );
                emit_settled(&registry, d.unwrap(), &record(&wire)).unwrap();
            }
            wire.borrow_mut().push(u.clone());
            Ok(())
        };
        emit_settled(&registry, unknown.clone(), &emit).unwrap();
        let wire = wire.into_inner();
        assert_eq!(
            wire[0].state,
            WorkspaceState::Running,
            "control: the drain landed first"
        );
        assert_eq!(wire[1], unknown, "control: then Attached's stale Unknown");
        let last = wire.last().unwrap();
        assert_eq!(
            last,
            &view_of(&registry, "ws-r"),
            "the wire ends on the registry view"
        );
        assert_eq!(last.state, WorkspaceState::Running);
        assert_eq!(
            wire.iter()
                .filter(|u| u.is_turn_start == Some(true))
                .count(),
            1,
            "only the drain's own update starts a turn: {wire:?}"
        );
        assert!(wire.iter().all(|u| u.is_turn_end != Some(true)));
    }

    /// With no race, every emit path puts exactly ONE update on the wire (no spurious re-emit).
    #[test]
    fn with_no_race_every_path_emits_exactly_once() {
        let once = |registry: &Mutex<WorkspaceRegistry>, u: WorkspaceStatusUpdate, what: &str| {
            let wire = Wire::default();
            emit_settled(registry, u, &record(&wire)).unwrap();
            assert_eq!(wire.borrow().len(), 1, "{what}: {:?}", wire.borrow());
        };
        // The drain, with and without a live overlay stamped on (a turn end and a turn start).
        let (mut reg, key) = remote_reg();
        let (_, _, stop) = drain_step(&mut reg, &remote_event("Stop"));
        let registry = Mutex::new(reg);
        once(&registry, stop.unwrap(), "drain Stop");
        let on = registry
            .lock()
            .unwrap()
            .set_link_overlay(&key, reconnecting());
        once(&registry, on.unwrap(), "link Lost");
        let (_, _, stamped) = drain_step(
            &mut registry.lock().unwrap(),
            &remote_event("UserPromptSubmit"),
        );
        once(
            &registry,
            stamped.unwrap(),
            "drain with the overlay stamped",
        );
        let off = registry.lock().unwrap().set_link_overlay(&key, None);
        once(&registry, off.unwrap(), "link Attached");
        // promote + clear_attention (a local workspace whose last record is a Stop).
        let (reg, stop) = registry_after_stop(7);
        let registry = Mutex::new(reg);
        let promoted =
            registry
                .lock()
                .unwrap()
                .promote(&stop.workspace_id, 7, Attention::VerifyHuman);
        once(&registry, promoted.expect("promoted"), "promote");
        let cleared = registry.lock().unwrap().clear_attention();
        assert_eq!(cleared.len(), 1);
        for u in cleared {
            once(&registry, u, "clear_attention");
        }
    }

    /// A closed workspace has no view: the settle emits what it was given and stops.
    #[test]
    fn a_settle_for_a_closed_workspace_emits_once_and_stops() {
        let (reg, key) = remote_reg();
        let registry = Mutex::new(reg);
        let u = registry
            .lock()
            .unwrap()
            .set_link_overlay(&key, reconnecting())
            .unwrap();
        registry.lock().unwrap().deregister(Path::new(&key));
        let wire = Wire::default();
        emit_settled(&registry, u, &record(&wire)).unwrap();
        assert_eq!(wire.borrow().len(), 1);
    }

    /// A registry that changes after EVERY emit (a pathological burst) cannot hold the settle
    /// forever: it stops after the cap's re-emits and returns Ok, so an emit site never hangs.
    #[test]
    fn a_registry_that_never_settles_stops_at_the_cap() {
        let (reg, key) = remote_reg();
        let registry = Mutex::new(reg);
        let first = registry
            .lock()
            .unwrap()
            .set_link_overlay(&key, reconnecting())
            .unwrap();
        let calls = std::cell::Cell::new(0usize);
        let emit = |_: &WorkspaceStatusUpdate| {
            calls.set(calls.get() + 1);
            // Flip the overlay every time, so the view always differs from what was emitted.
            let mut r = registry.lock().unwrap();
            let next = if r.link_of("ws-r").is_some() {
                None
            } else {
                reconnecting()
            };
            r.set_link_overlay(&key, next);
            Ok(())
        };
        assert_eq!(emit_settled(&registry, first, &emit), Ok(()));
        assert_eq!(
            calls.get(),
            SETTLE_CAP + 1,
            "the first emit plus the cap's re-emits"
        );
    }

    /// A failed emit stops the settle and is returned (the commands turn it into their error).
    #[test]
    fn a_failed_emit_stops_the_settle_and_is_returned() {
        let (mut reg, _) = remote_reg();
        let (_, _, stop) = drain_step(&mut reg, &remote_event("Stop"));
        let registry = Mutex::new(reg);
        let calls = std::cell::Cell::new(0);
        let err = emit_settled(&registry, stop.unwrap(), &|_| {
            calls.set(calls.get() + 1);
            Err("boom".into())
        });
        assert_eq!(err, Err("boom".to_string()));
        assert_eq!(calls.get(), 1);
    }

    /// The overlay's wire shape (the TS `WireLinkOverlay` mirror), and its absence otherwise.
    #[test]
    fn the_link_overlay_serializes_as_status_and_host() {
        let (_, stop) = registry_after_stop(1);
        let on = WorkspaceStatusUpdate {
            link: reconnecting(),
            ..stop.clone()
        };
        let v = serde_json::to_value(&on).unwrap();
        assert_eq!(
            v["link"],
            serde_json::json!({ "status": "reconnecting", "host": "host-a" })
        );
        assert!(serde_json::to_value(&stop).unwrap().get("link").is_none());
        // M17 WP5 (AC-4.5): there is no detached tile, so no `detached` status on the wire.
        assert!(serde_json::from_str::<LinkOverlayStatus>("\"detached\"").is_err());
    }

    /// The sink's body (the emitter seam): each edge goes through the registry, and the update is
    /// emitted with the registry lock RELEASED (an emit under the lock would block the drain).
    #[test]
    fn apply_link_edge_drives_the_overlay_and_emits_outside_the_lock() {
        let (reg, key) = remote_reg();
        let registry = Mutex::new(reg);
        let emitted = std::cell::RefCell::new(Vec::new());
        let emit = |u: &WorkspaceStatusUpdate| {
            assert!(
                registry.try_lock().is_ok(),
                "emitted with the lock released"
            );
            emitted.borrow_mut().push((u.state, u.link.clone()));
        };
        for edge in [
            LinkEdge::Lost,
            LinkEdge::Lost,
            LinkEdge::Attached,
            LinkEdge::Ended,
            LinkEdge::Lost,
            LinkEdge::Ended,
        ] {
            apply_link_edge(&registry, &key, "host-a", edge, &emit);
        }
        assert_eq!(
            emitted.into_inner(),
            vec![
                (WorkspaceState::Unknown, reconnecting()),
                (WorkspaceState::Unknown, None),
                (WorkspaceState::Unknown, reconnecting()),
                (WorkspaceState::Unknown, None),
            ],
            "a repeated Lost and an Ended with no overlay emit nothing"
        );
    }

    /// Run the REAL bundled hook script on `payload` with `origin` as `CLAUDESK_ORIGIN`
    /// (`None` removes it), and return the line it writes to a real socket. `None` when perl
    /// is absent (it is bundled on macOS, the only supported platform).
    fn real_hook_line(payload: &str, origin: Option<&str>) -> Option<String> {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/claudesk-hook.pl");
        let dir = tempfile::TempDir::new().unwrap();
        let sock = dir.path().join("hook.sock");
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let reader = std::thread::spawn(move || {
            let (stream, _) = listener.accept().ok()?;
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).ok()?;
            Some(line)
        });
        let mut cmd = Command::new("perl");
        cmd.arg(script)
            .env("CLAUDESK_HOOK_SOCK", &sock)
            .env_remove("CLAUDESK_DRIVE_MODE")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match origin {
            Some(o) => cmd.env("CLAUDESK_ORIGIN", o),
            None => cmd.env_remove("CLAUDESK_ORIGIN"),
        };
        let mut child = cmd.spawn().ok()?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success(), "the hook always exits 0");
        reader.join().unwrap()
    }

    /// M17 WP4 verify-codify: the producer→consumer chain the drain runs, end to end. The real
    /// hook script's line goes through the real `parse_line` and `to_update`, against a
    /// registry holding a local AND a remote workspace at the SAME path. This codifies the live
    /// verify-self check: the unit tests above prove each side alone, and this proves they agree
    /// on the wire (the key name, the empty rule, the value `hook_origin` produces).
    #[test]
    fn the_real_hook_line_routes_local_and_remote_events_apart() {
        let dir = tempfile::TempDir::new().unwrap();
        let cwd = dir.path().canonicalize().unwrap();
        let cwd = cwd.to_string_lossy();
        let mut reg = WorkspaceRegistry::new();
        reg.register(dir.path(), "local".to_string(), crate::agent::Agent::Claude);
        register_remote(&mut reg, HOST_A, &cwd, "remote");

        let payload = format!(
            r#"{{"hook_event_name":"Notification","session_id":"s","cwd":"{cwd}","message":"m","notification_type":"permission_prompt"}}"#
        );
        let a = origin_of(HOST_A);
        let b = origin_of(HOST_B);
        let cases = [
            (None, Some("local")),
            (Some(""), Some("local")),
            (Some(a.as_str()), Some("remote")),
            (Some(b.as_str()), None),
        ];
        for (origin, expect) in cases {
            let Some(line) = real_hook_line(&payload, origin) else {
                return; // perl unavailable
            };
            let event = crate::hook_socket::parse_line(&line).expect("the hook's line parses");
            let update = to_update(&event, &reg);
            assert_eq!(
                update.as_ref().map(|u| u.workspace_id.as_str()),
                expect,
                "origin {origin:?}: line {line}"
            );
            if let Some(u) = update {
                assert_eq!(u.state, WorkspaceState::AwaitingInput);
            }
        }
    }
}
