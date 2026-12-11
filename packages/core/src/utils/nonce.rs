// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Millisecond nonces and timestamps. The venue's REST nonce check accepts every value today, so a
//! nonce is neither replay protection nor idempotency (the docs say so); it is still sent, fresh
//! and rising, as the docs ask. One counter per client hands out the clock's milliseconds, moved
//! past the last one handed out, so two calls in the same millisecond never share one.

use std::sync::{Mutex, PoisonError};

/// The nonces of one client.
#[derive(Debug, Default)]
pub struct Nonces(Mutex<u64>);

impl Nonces {
    /// The next nonce at `now_ms`: `now_ms`, or one past the last when that is later.
    pub fn next(&self, now_ms: u64) -> u64 {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let next = now_ms.max(last.saturating_add(1));
        *last = next;
        next
    }

    /// The last nonce handed out; 0 before the first.
    #[must_use]
    pub fn last(&self) -> u64 {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
