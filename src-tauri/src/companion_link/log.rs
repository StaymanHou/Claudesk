//! THE one log funnel for the companion link (arch §H).
//!
//! ⚠️ Every line is a fixed event description: message TYPES and counts only, never an address,
//! a fingerprint, a pairing code, a phone label, a workspace name or any delivered text. The
//! secrets-out-of-logs test drives real pairings, publishes and status bursts through the server
//! with this sink captured and searches it for each of those values. A `log` call that formats
//! one in turns that test red, which is why no module writes its own `eprintln!`.

#[cfg(test)]
use std::sync::Mutex;

/// Lines logged while a test capture is active.
#[cfg(test)]
static CAPTURE: Mutex<Option<Vec<String>>> = Mutex::new(None);

pub fn event(what: &str) {
    let line = format!("[claudesk] companion-link: {what}");
    #[cfg(test)]
    {
        if let Some(lines) = CAPTURE.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            lines.push(line.clone());
        }
    }
    eprintln!("{line}");
}

/// Held for the life of a [`CaptureGuard`]: the sink is ONE global, so two captures at once would
/// clear each other's lines.
#[cfg(test)]
static CAPTURE_SERIAL: Mutex<()> = Mutex::new(());

/// Start capturing (tests only), waiting for any other capture to end first. Returns a guard;
/// `take()` the lines when done. ⚠️ One per test: a second one on the same thread deadlocks.
#[cfg(test)]
pub fn capture() -> CaptureGuard {
    let serial = CAPTURE_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    *CAPTURE.lock().unwrap_or_else(|p| p.into_inner()) = Some(Vec::new());
    CaptureGuard { _serial: serial }
}

#[cfg(test)]
pub struct CaptureGuard {
    // Released after `drop` below has ended the capture.
    _serial: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl CaptureGuard {
    pub fn take(&self) -> Vec<String> {
        CAPTURE
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .unwrap_or_default()
    }
}

#[cfg(test)]
impl Drop for CaptureGuard {
    fn drop(&mut self) {
        *CAPTURE.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_second_capture_waits_for_the_first_and_wipes_none_of_its_lines() {
        let first = capture();
        event("from the first capture");
        let (tx, rx) = mpsc::channel();
        let other = std::thread::spawn(move || {
            let second = capture();
            let _ = tx.send(());
            second.take()
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "the second capture started while the first was open"
        );
        assert!(first
            .take()
            .iter()
            .any(|l| l.ends_with("from the first capture")));
        drop(first);
        let seen = other.join().expect("second capture");
        assert!(!seen.iter().any(|l| l.ends_with("from the first capture")));
    }
}
