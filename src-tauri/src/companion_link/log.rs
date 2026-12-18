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

/// Start capturing (tests only). Returns a guard; `take()` the lines when done.
#[cfg(test)]
pub fn capture() -> CaptureGuard {
    *CAPTURE.lock().unwrap_or_else(|p| p.into_inner()) = Some(Vec::new());
    CaptureGuard
}

#[cfg(test)]
pub struct CaptureGuard;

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
