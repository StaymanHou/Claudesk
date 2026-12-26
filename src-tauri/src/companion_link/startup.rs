//! Is a session the phone just opened READY, and if not, what is it waiting for?
//!
//! ⚠️ Decided from records, never from terminal output (probed 2026-12-26, CC 2.1.358; the table is
//! in the `companion-projects` WIP):
//! - Claude Code writes its status file once it takes input, and never while one of its startup
//!   questions is up.
//! - Its trust record says whether "trust this folder?" is still to come; its `settings.json`
//!   whether the Bypass Permissions warning is.
//!
//! **Answering the trust question** is [`YES`], ↓ and Enter in ONE write, repeated until something
//! above changes. The question's default is "No, exit", so Enter alone would end the session; one
//! write cannot be split, and one sent before the question takes input is dropped whole.
//! ⚠️ The bypass warning looks the same, so a write too many would ACCEPT it: while it is due,
//! nothing is typed at all, and typing stops as soon as the folder is trusted.

use std::time::{Duration, Instant};

/// ↓ then Enter: the second choice, "Yes, I trust this folder".
pub const YES: &[u8] = b"\x1b[B\r";

const LOOK_EVERY: Duration = Duration::from_millis(100);
const TYPE_EVERY: Duration = Duration::from_millis(500);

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

/// Watch until the session is ready, needs an answer, ended, or `within` is over. With
/// `answer_trust` the trust question is answered through `type_yes`.
pub fn wait(
    mut look: impl FnMut() -> Look,
    mut type_yes: impl FnMut(),
    answer_trust: bool,
    within: Duration,
) -> Startup {
    let until = Instant::now() + within;
    let mut last_typed: Option<Instant> = None;
    loop {
        let now = look();
        if now.started {
            return Startup::Ready;
        }
        if !now.alive {
            return Startup::Exited;
        }
        if now.bypass_due {
            return Startup::AsksBypass;
        }
        if !now.trusted {
            if !answer_trust {
                return Startup::AsksTrust;
            }
            if last_typed.is_none_or(|t| t.elapsed() >= TYPE_EVERY) {
                type_yes();
                last_typed = Some(Instant::now());
            }
        }
        if Instant::now() >= until {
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
            true,
            LONG,
        );
        assert_eq!(got, Startup::Ready);
        assert_eq!(typed.get(), 2);
    }

    #[test]
    fn nothing_is_typed_unasked_or_while_the_bypass_warning_is_due() {
        let never = || panic!("typed");
        let untrusted = Look {
            trusted: false,
            ..WAITING
        };
        assert_eq!(
            wait(|| untrusted, never, false, LONG),
            Startup::AsksTrust,
            "not asked to answer"
        );
        let both = Look {
            bypass_due: true,
            ..untrusted
        };
        assert_eq!(wait(|| both, never, true, LONG), Startup::AsksBypass);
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
        assert_eq!(wait(|| odd, never, true, LONG), Startup::Ready);
        let gone = Look {
            alive: false,
            trusted: false,
            ..WAITING
        };
        assert_eq!(wait(|| gone, never, true, LONG), Startup::Exited);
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
            true,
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
            wait(|| WAITING, || panic!("typed"), true, within),
            Startup::TimedOut
        );
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
