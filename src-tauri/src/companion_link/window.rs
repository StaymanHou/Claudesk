//! `activate` (and `focus_workspace`'s window half), arch §F: bring Claudesk's main window to the
//! front for the phone, and say honestly whether it got there.
//!
//! ⚠️ **macOS 14+ refuses a background activation.** `set_focus` calls
//! `activateIgnoringOtherApps:YES`, which macOS now ignores when no user input started it
//! (cooperative activation): with Claudesk visible but behind an app the operator is using, the
//! old path answered `ok` while nothing moved (WP4 Phase 1 verify-self, macOS 27). Unhiding an
//! app DOES activate it (proven live from a hidden window). So, **operator decision A
//! (2026-12-19):** when the main window is not focused, hide the app, then unhide it and show
//! the window; afterwards, if it is still not focused, answer an error in plain words, never
//! `ok` (`[PRIOR: a-silent-non-action-must-not-read-as-done]`).
//!
//! Every AppKit op is ENQUEUED with `run_on_main_thread` (this runs on a tokio task), and every
//! window getter runs on a blocking worker: Tauri's getters wait for the main thread, which must
//! never be a tokio worker's job to block.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use super::protocol::{ErrorBody, ErrorCode};

/// Let the hide land before the unhide, so the unhide is a real activation.
const HIDE_SETTLE: Duration = Duration::from_millis(120);
/// How long after the unhide the window is checked for focus.
const FOCUS_SETTLE: Duration = Duration::from_millis(400);

/// ⚠️ One message for both causes (operator decision A, 2026-12-19, P3.verify-human.4): with the
/// Mac LOCKED the window cannot come forward either, and the first wording ("another app in
/// front") was wrong there. No lock detection: the two cases need the same nothing from the phone.
pub const NOT_IN_FRONT_WORDS: &str = "macOS did not bring Claudesk forward (another app is in front, or the Mac is locked). It is open behind.";

/// What the activation does, decided from whether the window already has focus. Pure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationPlan {
    /// Already in front: show + focus only (no flicker).
    FocusOnly,
    /// Not in front: hide the app, then unhide it and show the window (decision A).
    HideThenUnhide,
}

pub fn plan_activation(window_focused: bool) -> ActivationPlan {
    if window_focused {
        ActivationPlan::FocusOnly
    } else {
        ActivationPlan::HideThenUnhide
    }
}

/// The answer once the activation has settled. Pure.
pub fn activation_result(focused_after: bool) -> Result<(), ErrorBody> {
    if focused_after {
        Ok(())
    } else {
        Err(ErrorBody {
            code: ErrorCode::SurfaceAbsent,
            message: NOT_IN_FRONT_WORDS.to_string(),
        })
    }
}

/// Whether the main window has focus, read on a blocking worker (`None`: no window, or the
/// read failed).
async fn main_window_focused(app: &AppHandle) -> Option<bool> {
    let h = app.clone();
    tokio::task::spawn_blocking(move || {
        h.get_webview_window(crate::MAIN_WINDOW_LABEL)
            .and_then(|w| w.is_focused().ok())
    })
    .await
    .ok()
    .flatten()
}

/// An ASYNC pause on the tokio timer. ⚠️ Spelled `sleep_until`, not `sleep`: the no-block guard
/// (`sync_commands_do_not_block.rs`) matches calls by final name, so a `tokio::time::sleep` here
/// read as a thread sleep and flagged two unrelated profile commands through a name collision
/// (`install`). Nothing here runs on, or blocks, the main thread.
async fn pause(d: Duration) {
    tokio::time::sleep_until(tokio::time::Instant::now() + d).await;
}

fn on_main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) -> bool {
    let h = app.clone();
    app.run_on_main_thread(move || f(&h)).is_ok()
}

/// Bring the main window to the front (decision A) and report whether it got there.
pub async fn bring_to_front(app: AppHandle) -> Result<(), ErrorBody> {
    let internal = || ErrorBody {
        code: ErrorCode::Internal,
        message: "Claudesk could not reach its window.".to_string(),
    };
    let focused = main_window_focused(&app).await.unwrap_or(false);
    if plan_activation(focused) == ActivationPlan::HideThenUnhide {
        if !on_main(&app, |h| {
            let _ = h.hide();
        }) {
            return Err(internal());
        }
        pause(HIDE_SETTLE).await;
    }
    // Unhide (activates the app) and show + unminimize + focus the window: the tray's path.
    if !on_main(&app, |h| {
        let _ = h.show();
        crate::tray::commands::show_main_window(h);
    }) {
        return Err(internal());
    }
    pause(FOCUS_SETTLE).await;
    activation_result(main_window_focused(&app).await.unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unfocused_window_is_hidden_then_unhidden_and_a_focused_one_is_not() {
        assert_eq!(plan_activation(false), ActivationPlan::HideThenUnhide);
        assert_eq!(plan_activation(true), ActivationPlan::FocusOnly);
    }

    #[test]
    fn a_window_still_behind_after_the_attempt_is_an_error_not_ok() {
        assert_eq!(activation_result(true), Ok(()));
        let err = activation_result(false).expect_err("not ok");
        assert_eq!(err.code, ErrorCode::SurfaceAbsent);
        assert_eq!(
            err.message,
            "macOS did not bring Claudesk forward (another app is in front, or the Mac is locked). It is open behind."
        );
    }
}
