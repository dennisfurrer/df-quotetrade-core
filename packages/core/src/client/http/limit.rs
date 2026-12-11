// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The venue's rate limits as this client keeps to them: the order limit it advertises, and the
//! gate a 429, a 418 or the firewall's 403 closes. No clock and no I/O: every call is handed the
//! time.
//!
//! - **Orders:** `exchangeInfo`'s `rateLimits` names the deployment's order limit (900 a minute
//!   when this was written); the docs say to read it rather than hard-code it, and that stricter
//!   gateway, IP and account controls may apply. The client holds an order back past it.
//! - **Refusals:** a 429 (or `{"error":"rate limit exceeded"}`) asks the program to back off; one
//!   that keeps sending is blocked (418). The gate stops everything until the wait is over and
//!   honours `Retry-After`.

use std::collections::VecDeque;

/// The window the order limit is over.
pub const WINDOW_MS: u64 = 60_000;

/// The order limit a client keeps to until it is told the deployment's.
pub const DEFAULT_ORDERS_PER_MINUTE: u32 = 900;

/// The first cooldown a 429 closes the gate for; each strike doubles it.
pub const BASE_COOLDOWN_MS: u64 = 2_000;

/// The longest cooldown a strike sets, though a `Retry-After` may ask longer.
pub const MAX_COOLDOWN_MS: u64 = 60_000;

/// The shortest block a 418 means, when it gives no `Retry-After`.
pub const BAN_MS: u64 = 120_000;

const MAX_STRIKES: u32 = 6;

/// What went out over the last minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spent {
    /// Orders placed, changed or canceled over the last minute.
    pub orders_minute: u32,
    /// The order limit kept to.
    pub orders_budget: u32,
    /// Requests over the last minute.
    pub requests_minute: u32,
    /// 429s, 418s, 403s and rate-limit refusals over the last minute.
    pub refused: u32,
    /// How long the gate stays closed; 0 when it is open.
    pub cooldown_ms: u64,
}

/// The last minute of requests and orders.
#[derive(Debug)]
pub(crate) struct Meter {
    budget: u32,
    sent: VecDeque<u64>,
    orders: VecDeque<(u64, u32)>,
    refused: VecDeque<u64>,
}

impl Default for Meter {
    fn default() -> Self {
        Meter {
            budget: DEFAULT_ORDERS_PER_MINUTE,
            sent: VecDeque::new(),
            orders: VecDeque::new(),
            refused: VecDeque::new(),
        }
    }
}

impl Meter {
    pub(crate) fn set_budget(&mut self, orders_per_minute: u32) {
        self.budget = orders_per_minute.max(1);
    }

    fn prune(&mut self, now: u64) {
        let gone = |at: u64| at.saturating_add(WINDOW_MS) <= now;
        while self.sent.front().is_some_and(|at| gone(*at)) {
            self.sent.pop_front();
        }
        while self.orders.front().is_some_and(|(at, _)| gone(*at)) {
            self.orders.pop_front();
        }
        while self.refused.front().is_some_and(|at| gone(*at)) {
            self.refused.pop_front();
        }
    }

    pub(crate) fn record(&mut self, now: u64, orders: u32) {
        self.prune(now);
        self.sent.push_back(now);
        if orders > 0 {
            self.orders.push_back((now, orders));
        }
    }

    pub(crate) fn refuse(&mut self, now: u64) {
        self.prune(now);
        self.refused.push_back(now);
    }

    fn orders_minute(&self) -> u32 {
        self.orders.iter().fold(0u32, |sum, (_, count)| sum.saturating_add(*count))
    }

    /// How long a request that places `orders` waits at `now`: none while the minute's orders stay
    /// within the budget, else until enough has rolled off.
    pub(crate) fn wait_for(&mut self, now: u64, orders: u32) -> Option<u64> {
        self.prune(now);
        if orders == 0 || self.orders_minute().saturating_add(orders) <= self.budget {
            return None;
        }
        let mut over = self.orders_minute().saturating_add(orders) - self.budget;
        for (at, count) in &self.orders {
            if *count >= over {
                return Some(at.saturating_add(WINDOW_MS).saturating_sub(now).max(1));
            }
            over -= count;
        }
        Some(WINDOW_MS)
    }

    /// The last minute at `now`, with no cooldown: the [`Gate`] knows that.
    pub(crate) fn spent(&mut self, now: u64) -> Spent {
        self.prune(now);
        Spent {
            orders_minute: self.orders_minute(),
            orders_budget: self.budget,
            requests_minute: u32::try_from(self.sent.len()).unwrap_or(u32::MAX),
            refused: u32::try_from(self.refused.len()).unwrap_or(u32::MAX),
            cooldown_ms: 0,
        }
    }
}

/// What a request carries out through the [`Gate`]: how many strikes there had been when it went
/// out, so a burst sent before a 429 counts once.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ticket(u64);

/// Closed by a 429, a 418 or a 403 for every request.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    until: u64,
    /// Consecutive strikes, a burst counting once.
    strikes: u32,
    /// Strikes ever.
    epoch: u64,
}

impl Gate {
    /// A ticket out, or how long the gate stays closed.
    pub(crate) fn open(&self, now: u64) -> Result<Ticket, u64> {
        match self.until > now {
            true => Err(self.until - now),
            false => Ok(Ticket(self.epoch)),
        }
    }

    /// The request was answered: room again, unless a refusal struck since it went out.
    pub(crate) fn passed(&mut self, ticket: Ticket) {
        if ticket.0 == self.epoch {
            self.strikes = 0;
        }
    }

    /// A 429 came back at `now`. The first of a burst strikes: two seconds, doubling to a minute,
    /// or a longer `Retry-After`. The rest of the burst only moves the gate for a longer
    /// `Retry-After`. Gives the wait.
    pub(crate) fn struck(&mut self, ticket: Ticket, now: u64, retry_after_ms: Option<u64>) -> u64 {
        let wait = match ticket.0 == self.epoch {
            true => {
                self.epoch += 1;
                self.strikes = (self.strikes + 1).min(MAX_STRIKES);
                let backoff = (BASE_COOLDOWN_MS << (self.strikes - 1)).min(MAX_COOLDOWN_MS);
                backoff.max(retry_after_ms.unwrap_or(0))
            }
            false => retry_after_ms.unwrap_or(0),
        };
        self.until = self.until.max(now.saturating_add(wait));
        self.until.saturating_sub(now)
    }

    /// A 418 block at `now`: its `Retry-After`, or two minutes.
    pub(crate) fn banned(&mut self, ticket: Ticket, now: u64, retry_after_ms: Option<u64>) -> u64 {
        self.struck(ticket, now, Some(retry_after_ms.unwrap_or(BAN_MS).max(BAN_MS)))
    }

    /// The firewall's 403 at `now`: a whole minute, at once.
    pub(crate) fn blocked(&mut self, ticket: Ticket, now: u64) -> u64 {
        self.struck(ticket, now, Some(MAX_COOLDOWN_MS))
    }

    #[must_use]
    pub(crate) const fn cooldown_ms(&self, now: u64) -> u64 {
        self.until.saturating_sub(now)
    }
}

#[cfg(test)]
#[path = "tests/limit.rs"]
mod tests;
