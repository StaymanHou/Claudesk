//! Is a session the phone just opened READY, and if not, what is it waiting for?
//!
//! ⚠️ Decided from records, never from terminal output (probed 2026-12-26, CC 2.1.358; the table is
//! in the `companion-projects` WIP):
//! - Claude Code writes its status file once it takes input, and never while one of its startup
//!   questions is up.
//! - Its trust record says whether "trust this folder?" is still to come; its `settings.json`
//!   whether the Bypass Permissions warning is.
//!
//! **Answering a question** is [`YES`], ↓ and Enter in ONE write, repeated until something above
//! changes. The default of both is "No, exit", so Enter alone would end the session; one write
//! cannot be split, and one sent before the question takes input is dropped whole.
//! ⚠️ The two look the same and trust always comes first, so a write too many for the trust
//! question would ACCEPT the bypass warning behind it. Each question is typed at only when the
//! caller said yes to THAT one, and the trust question is typed at slowly while the warning is
//! still to come ([`TYPE_EVERY_BEFORE_WARNING`]).

use std::time::{Duration, Instant};

/// ↓ then Enter: the second choice, "Yes, I trust this folder" / "Yes, I accept".
pub const YES: &[u8] = b"\x1b[B\r";

const LOOK_EVERY: Duration = Duration::from_millis(100);
const TYPE_EVERY: Duration = Duration::from_millis(500);
/// Claude Code records the trust within ~30 ms of the answer (probed); this leaves a loaded Mac
/// plenty before another write could reach the bypass warning.
const TYPE_EVERY_BEFORE_WARNING: Duration = Duration::from_secs(2);
/// How long a session must have failed to start before a question is reported. The records err
/// towards "still to be asked" (`folder_trust`, `bypass_prompt`), and a session with nothing to ask
/// is ready well within this.
const ASKS_AFTER: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Startup {
    /// It takes input.
    Ready,
    /// "Do you trust this folder?" is up (or about to be), and nobody asked for it to be answered.
    AsksTrust,
    /// The Bypass Permissions warning is due.
    AsksBypass,
    /// The process ended.
    Exited,
    /// None of these before the deadline.
    TimedOut,
}

/// What one look at the session's records says.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// Its status file is there and readable.
    pub started: bool,
    pub alive: bool,
    pub trusted: bool,
    pub bypass_due: bool,
}

/// The questions the caller said Yes to.
#[derive(Debug, Clone, Copy, Default, serde::Deserialize)]
pub struct Yes {
    pub trust: bool,
    pub bypass: bool,
}

/// Watch until the session is ready, needs an answer nobody gave, ended, or `within` is over.
/// The questions in `yes` are answered through `type_yes`. `within` zero is one look.
pub fn wait(
    mut look: impl FnMut() -> Look,
    mut type_yes: impl FnMut(),
    yes: Yes,
    within: Duration,
) -> Startup {
    let from = Instant::now();
    let mut last_typed: Option<Instant> = None;
    loop {
        let now = look();
        if now.started {
            return Startup::Ready;
        }
        if !now.alive {
            return Startup::Exited;
        }
        let question = if !now.trusted {
            Some((yes.trust, Startup::AsksTrust))
        } else if now.bypass_due {
            Some((yes.bypass, Startup::AsksBypass))
        } else {
            None
        };
        match question {
            Some((true, _)) => {
                let every = if !now.trusted && now.bypass_due {
                    TYPE_EVERY_BEFORE_WARNING
                } else {
                    TYPE_EVERY
                };
                if last_typed.is_none_or(|t| t.elapsed() >= every) {
                    type_yes();
                    last_typed = Some(Instant::now());
                }
            }
            Some((false, asks)) if from.elapsed() >= ASKS_AFTER.min(within) => return asks,
            _ => {}
        }
        if from.elapsed() >= within {
            return Startup::TimedOut;
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const WAITING: Look = Look {
        started: false,
        alive: true,
        trusted: true,
        bypass_due: false,
    };
    const LONG: Duration = Duration::from_secs(5);
    const NONE: Yes = Yes {
        trust: false,
        bypass: false,
    };
    const TRUST: Yes = Yes {
        trust: true,
        bypass: false,
    };
    const BYPASS: Yes = Yes {
        trust: false,
        bypass: true,
    };

    #[test]
    fn the_answer_is_repeated_until_the_folder_is_trusted_then_never_again() {
        // The first write is dropped (sent too early); the second lands and records the trust; the
        // status file comes three looks later.
        let typed = Cell::new(0);
        let looks_after_trust = Cell::new(0);
        let got = wait(
            || {
                let trusted = typed.get() >= 2;
                if trusted {
                    looks_after_trust.set(looks_after_trust.get() + 1);
                }
                Look {
                    trusted,
                    started: looks_after_trust.get() > 8, // longer than one TYPE_EVERY
                    ..WAITING
                }
            },
            || typed.set(typed.get() + 1),
            TRUST,
            LONG,
        );
        assert_eq!(got, Startup::Ready);
        assert_eq!(typed.get(), 2);
    }

    #[test]
    fn a_question_nobody_answered_is_reported_and_never_typed_at() {
        let never = || panic!("typed");
        let untrusted = Look {
            trusted: false,
            bypass_due: true,
            ..WAITING
        };
        let warning = Look {
            bypass_due: true,
            ..WAITING
        };
        // Trust comes first, whatever was said about the other.
        assert_eq!(wait(|| untrusted, never, NONE, LONG), Startup::AsksTrust);
        assert_eq!(wait(|| untrusted, never, BYPASS, LONG), Startup::AsksTrust);
        assert_eq!(wait(|| warning, never, TRUST, LONG), Startup::AsksBypass);
        // One look answers at once.
        let t = Instant::now();
        assert_eq!(
            wait(|| warning, never, NONE, Duration::ZERO),
            Startup::AsksBypass
        );
        assert!(t.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn a_record_in_doubt_is_no_question_once_the_session_starts() {
        let looks = Cell::new(0);
        let got = wait(
            || {
                looks.set(looks.get() + 1);
                Look {
                    started: looks.get() > 5,
                    trusted: false,
                    ..WAITING
                }
            },
            || panic!("typed"),
            NONE,
            LONG,
        );
        assert_eq!(got, Startup::Ready);
    }

    #[test]
    fn answering_trust_leaves_the_warning_behind_it_alone() {
        // The trust record is late: 1 s after the answer, on a loaded Mac.
        let typed: Cell<Option<Instant>> = Cell::new(None);
        let got = wait(
            || Look {
                trusted: typed
                    .get()
                    .is_some_and(|t| t.elapsed() > Duration::from_secs(1)),
                bypass_due: true,
                ..WAITING
            },
            || {
                assert!(typed.get().is_none(), "a second write accepts the warning");
                typed.set(Some(Instant::now()));
            },
            TRUST,
            LONG,
        );
        assert_eq!(got, Startup::AsksBypass);
    }

    #[test]
    fn the_warning_is_answered_when_the_caller_said_so() {
        let typed = Cell::new(0);
        let got = wait(
            || Look {
                bypass_due: typed.get() == 0,
                started: typed.get() > 0,
                ..WAITING
            },
            || typed.set(typed.get() + 1),
            BYPASS,
            LONG,
        );
        assert_eq!((got, typed.get()), (Startup::Ready, 1));
    }

    #[test]
    fn a_started_session_is_ready_whatever_the_records_say_and_an_ended_one_is_exited() {
        let never = || panic!("typed");
        let odd = Look {
            started: true,
            alive: true,
            trusted: false,
            bypass_due: true,
        };
        assert_eq!(wait(|| odd, never, TRUST, LONG), Startup::Ready);
        let gone = Look {
            alive: false,
            trusted: false,
            ..WAITING
        };
        assert_eq!(wait(|| gone, never, TRUST, LONG), Startup::Exited);
    }

    #[test]
    fn the_answer_is_paced_not_typed_at_every_look() {
        let typed = Cell::new(0);
        let untrusted = Look {
            trusted: false,
            ..WAITING
        };
        let got = wait(
            || untrusted,
            || typed.set(typed.get() + 1),
            TRUST,
            Duration::from_millis(1200),
        );
        assert_eq!(got, Startup::TimedOut);
        assert!((2..=3).contains(&typed.get()), "{} writes", typed.get());
    }

    #[test]
    fn a_session_that_never_starts_times_out() {
        let t = Instant::now();
        let within = Duration::from_millis(250);
        assert_eq!(
            wait(|| WAITING, || panic!("typed"), TRUST, within),
            Startup::TimedOut
        );
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
