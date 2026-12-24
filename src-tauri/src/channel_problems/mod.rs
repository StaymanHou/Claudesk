//! Failures that leave the status dots dark: a hook that could not be registered, a hook socket
//! that could not be opened, a broadcaster with no event stream (paydown-2026-12-24 WP8, operator
//! ruling R3).
//!
//! They happen during `.setup()`, before any webview listens, and an installed `.app`'s stderr
//! reaches nobody. So [`report`] is THE funnel, and it leaves three records: stderr, a line in
//! `status-channel.log` (where a dot investigation starts), and the managed [`ChannelProblems`]
//! list, which the webview reads on mount. The event only carries that same list, for a failure
//! that lands after the mount; losing it loses nothing.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, State};

use crate::status_log::{format_channel_problem_line, StatusLog};
use crate::time_store::now_ms;

/// Emitted with the whole list whenever [`report`] adds to it.
pub const PROBLEMS_EVENT: &str = "status-channel-problems";

/// This run's failures, in the order they happened. It only grows: dismissing a notice is the
/// webview's business.
#[derive(Default)]
pub struct ChannelProblems(Mutex<Vec<String>>);

impl ChannelProblems {
    /// Add `problem` unless it is already listed, and answer the list.
    fn record(&self, problem: &str) -> Vec<String> {
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !list.iter().any(|p| p == problem) {
            list.push(problem.to_string());
        }
        list.clone()
    }

    pub fn list(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Report one failure, in plain words that name the file or socket.
pub fn report(app: &AppHandle, problem: &str) {
    let log = app.path().app_data_dir().ok().map(|d| StatusLog::new(&d));
    let list = record_everywhere(
        app.try_state::<ChannelProblems>().as_deref(),
        log.as_ref(),
        problem,
    );
    if let Some(list) = list {
        let _ = app.emit(PROBLEMS_EVENT, list);
    }
}

/// [`report`] without the app: the three records. Answers the list to emit.
fn record_everywhere(
    problems: Option<&ChannelProblems>,
    log: Option<&StatusLog>,
    problem: &str,
) -> Option<Vec<String>> {
    eprintln!("[claudesk] status channel: {problem}");
    if let Some(log) = log {
        log.write_line(&format_channel_problem_line(now_ms(), problem));
    }
    problems.map(|p| p.record(problem))
}

/// This run's failures so far (the webview's read on mount).
#[tauri::command]
pub fn status_channel_problems(problems: State<'_, ChannelProblems>) -> Vec<String> {
    problems.list()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_kept_for_a_later_reader_and_written_to_the_status_log() {
        let dir = tempfile::TempDir::new().unwrap();
        let log = StatusLog::new(dir.path());
        let problems = ChannelProblems::default();
        let emitted = record_everywhere(Some(&problems), Some(&log), "couldn't register in /a: x");
        assert_eq!(
            emitted,
            Some(vec!["couldn't register in /a: x".to_string()])
        );
        // Nobody was listening then; the list is still there to read.
        assert_eq!(problems.list(), ["couldn't register in /a: x"]);
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(
            text.contains(" CHANNEL problem=couldn't register in /a: x\n"),
            "{text}"
        );
    }

    #[test]
    fn problems_add_up_in_order_and_a_repeat_is_listed_once() {
        let p = ChannelProblems::default();
        p.record("a");
        p.record("b");
        assert_eq!(p.record("a"), ["a", "b"]);
    }

    /// Every failure on the way to a working channel goes through [`report`]: the launch install
    /// (`~/.claude`, each profile, each agent CLI), the socket start, and the two arms where the
    /// broadcaster has no event stream. The callers hold an `AppHandle`, so no unit test reaches
    /// them.
    #[test]
    fn every_setup_failure_is_reported_through_the_funnel() {
        let flat =
            |src: &str| crate::test_support::dense(crate::test_support::production_text(src));
        let lib = flat(include_str!("../lib.rs"));
        assert!(lib.contains(".manage(channel_problems::ChannelProblems::default())"));
        assert!(
            lib.contains("ifletErr(e)=hook_install::commands::install_on_launch(&handle){channel_problems::report(&handle,&e)"),
            "the ~/.claude install"
        );
        let install = flat(include_str!("../hook_install/commands.rs"));
        assert_eq!(
            install
                .matches("crate::channel_problems::report(app,&failure)")
                .count(),
            2,
            "the profile loop and the agent loop"
        );
        assert_eq!(
            lib.matches("channel_problems::report(&handle,").count(),
            4,
            "the install, the socket, and the broadcaster's two arms"
        );
        for (name, src) in [("lib", lib), ("install", install)] {
            for old in ["hook-install-error", "hook-socket-error"] {
                assert!(!src.contains(old), "{name} still emits {old}");
            }
        }
    }
}
