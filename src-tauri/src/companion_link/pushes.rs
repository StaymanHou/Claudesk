//! The one push an accepted request owes the phone after its `result` (`project_open`).
//!
//! The webview does the work and hands its outcome to [`Pushes::deliver`] with the token the
//! forwarded request carried. The controller waits for it from the moment the request is answered
//! ok, so there is one place that keeps the promise: exactly one push, after the `result`, within
//! `push_within`. A late outcome finds no waiter and is told so.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use tokio::sync::oneshot;

type Body = Map<String, Value>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Default)]
pub struct Pushes {
    waiting: Mutex<HashMap<u64, oneshot::Sender<Body>>>,
    next: AtomicU64,
}

/// A push still owed. Dropping it (the request was refused, or the wait ended) forgets the token.
pub struct Owed {
    pub token: u64,
    rx: oneshot::Receiver<Body>,
    of: Arc<Pushes>,
}

impl Drop for Owed {
    fn drop(&mut self) {
        lock(&self.of.waiting).remove(&self.token);
    }
}

impl Owed {
    /// The outcome, or `None` after `within`.
    pub async fn body(mut self, within: std::time::Duration) -> Option<Body> {
        tokio::time::timeout(within, &mut self.rx).await.ok()?.ok()
    }
}

impl Pushes {
    pub fn owe(self: &Arc<Self>) -> Owed {
        let token = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.waiting).insert(token, tx);
        Owed {
            token,
            rx,
            of: self.clone(),
        }
    }

    /// `false` when nothing waits for `token` any more: it was delivered, or the time is over.
    pub fn deliver(&self, token: u64, body: Body) -> bool {
        lock(&self.waiting)
            .remove(&token)
            .is_some_and(|tx| tx.send(body).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_push_nobody_waits_for_any_more_leaves_nothing_behind() {
        let p = Arc::new(Pushes::default());
        let refused = p.owe();
        let late = p.owe();
        assert_eq!(lock(&p.waiting).len(), 2);
        drop(refused);
        assert_eq!(late.body(std::time::Duration::from_millis(20)).await, None);
        assert!(lock(&p.waiting).is_empty());
    }
}
