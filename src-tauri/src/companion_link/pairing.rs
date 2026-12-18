//! The pairing bootstrap's one-time code and window (arch §D).
//!
//! - The code: 128 bits from the OS CSPRNG, Crockford base32 (26 characters), **single use**,
//!   **expires** a fixed time after it is shown (120 s in production), compared in constant time.
//! - ⚠️ **Any `pair` attempt consumes the code, right or wrong.** A wrong guess closes that
//!   connection, and the next code exists only after the operator clicks "New code", so a brute
//!   force gets one guess per operator click.
//! - A right code does NOT pair by itself: it parks a pending confirm, which the operator's
//!   Confirm (or Cancel, or the code's expiry) resolves.

use std::time::{Duration, Instant};

use subtle::ConstantTimeEq;
use tokio::sync::oneshot;

/// Crockford base32 without padding: no `I`, `L`, `O`, `U`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
const CROCKFORD: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 128 random bits as Crockford base32. `None` only if the OS CSPRNG fails (then no code is
/// shown at all, rather than a weak one).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn new_code() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    let mut spec = data_encoding::Specification::new();
    spec.symbols.push_str(CROCKFORD);
    let enc = spec.encoding().ok()?;
    Some(enc.encode(&bytes))
}

/// Constant-time compare of a presented code with the live one (case-insensitive: the phone may
/// lowercase a scanned value).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn code_matches(live: &str, presented: &str) -> bool {
    let presented = presented.trim().to_ascii_uppercase();
    if presented.len() != live.len() {
        return false;
    }
    bool::from(live.as_bytes().ct_eq(presented.as_bytes()))
}

/// The verdict on one `pair` attempt.
#[derive(Debug)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum Attempt {
    /// The code was right: wait on the receiver for the operator's decision.
    Pending(oneshot::Receiver<bool>),
    /// Wrong code, an already-used code, or no live code: refuse and close.
    Refused,
    /// The code was right but had expired.
    Expired,
}

/// One open Pair Phone sheet's code. `consumed` once any attempt was made.
#[derive(Debug)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct PairingWindow {
    code: String,
    shown_at: Instant,
    ttl: Duration,
    consumed: bool,
    pending: Option<oneshot::Sender<bool>>,
    pending_label: Option<String>,
}

impl PairingWindow {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn new(code: String, ttl: Duration) -> Self {
        PairingWindow {
            code,
            shown_at: Instant::now(),
            ttl,
            consumed: false,
            pending: None,
            pending_label: None,
        }
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn expires_at(&self) -> Instant {
        self.shown_at + self.ttl
    }

    pub fn expired(&self) -> bool {
        Instant::now() >= self.expires_at()
    }

    /// A code the verifier may still admit an unpinned certificate for.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn live(&self) -> bool {
        !self.consumed && !self.expired()
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn consumed(&self) -> bool {
        self.consumed
    }

    /// The label of the phone waiting for the operator's confirm, if any. ⚠️ Shown on the sheet,
    /// never logged.
    pub fn pending_label(&self) -> Option<&str> {
        self.pending_label.as_deref()
    }

    /// One `pair` attempt. ⚠️ Consumes the code whatever the outcome.
    pub fn attempt(&mut self, presented: &str, phone_label: &str) -> Attempt {
        let was_consumed = self.consumed;
        self.consumed = true;
        if was_consumed {
            return Attempt::Refused;
        }
        if !code_matches(&self.code, presented) {
            return Attempt::Refused;
        }
        if self.expired() {
            return Attempt::Expired;
        }
        let (tx, rx) = oneshot::channel();
        self.pending = Some(tx);
        self.pending_label = Some(phone_label.to_string());
        Attempt::Pending(rx)
    }

    /// The operator's Confirm (`true`) or Cancel (`false`). Returns whether a pending attempt
    /// received it.
    pub fn decide(&mut self, confirm: bool) -> bool {
        self.pending_label = None;
        match self.pending.take() {
            Some(tx) => tx.send(confirm).is_ok(),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_26_crockford_chars_and_differs_each_time() {
        let a = new_code().expect("csprng");
        let b = new_code().expect("csprng");
        assert_eq!(a.len(), 26, "128 bits in base32 is 26 characters");
        assert!(a.chars().all(|c| CROCKFORD.contains(c)), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn a_wrong_attempt_consumes_the_code_so_the_right_one_is_then_refused() {
        let mut w = PairingWindow::new("ABCDEFGHJK".into(), Duration::from_secs(60));
        assert!(w.live());
        assert!(matches!(w.attempt("WRONGWRONG", "p"), Attempt::Refused));
        assert!(w.consumed());
        assert!(!w.live());
        assert!(matches!(w.attempt("ABCDEFGHJK", "p"), Attempt::Refused));
    }

    #[test]
    fn a_right_attempt_parks_a_pending_confirm_and_cannot_be_reused() {
        let mut w = PairingWindow::new("ABCDEFGHJK".into(), Duration::from_secs(60));
        let Attempt::Pending(mut rx) = w.attempt("abcdefghjk", "phone-a") else {
            panic!("expected pending");
        };
        assert_eq!(w.pending_label(), Some("phone-a"));
        assert!(matches!(
            w.attempt("ABCDEFGHJK", "phone-b"),
            Attempt::Refused
        ));
        assert!(w.decide(true));
        assert_eq!(rx.try_recv(), Ok(true));
        assert_eq!(w.pending_label(), None);
    }

    #[test]
    fn an_expired_right_code_is_refused_as_expired() {
        let mut w = PairingWindow::new("ABCDEFGHJK".into(), Duration::from_millis(0));
        assert!(w.expired());
        assert!(matches!(w.attempt("ABCDEFGHJK", "p"), Attempt::Expired));
    }
}
