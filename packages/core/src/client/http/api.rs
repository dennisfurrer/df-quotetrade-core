// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The venue's REST API behind one rate-limit gate, the part of a [`crate::client::Client`] that
//! calls out. Every request passes the gate and the meter; the [`Http`] underneath knows nothing
//! of hosts.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::client::Clock;
use crate::client::hosts::Hosts;
use crate::client::http::calls::refusal;
use crate::client::http::limit::{Gate, Meter, Spent};
use crate::client::http::wire::{Http, Request, TransportError};

#[derive(Debug, Default)]
struct Limiter {
    gate: Gate,
    meter: Meter,
}

/// The venue's REST root, rate limited for one IP and one account.
pub(crate) struct Api<H> {
    http: H,
    hosts: Hosts,
    clock: Clock,
    limiter: Mutex<Limiter>,
}

impl<H: Http> Api<H> {
    pub(crate) fn new(http: H, hosts: Hosts, clock: Clock) -> Self {
        Api { http, hosts, clock, limiter: Mutex::new(Limiter::default()) }
    }

    pub(crate) fn with_hosts(mut self, hosts: Hosts) -> Self {
        self.hosts = hosts;
        self
    }

    pub(crate) const fn hosts(&self) -> &Hosts {
        &self.hosts
    }

    pub(crate) const fn http(&self) -> &H {
        &self.http
    }

    pub(crate) const fn clock(&self) -> Clock {
        self.clock
    }

    /// The order limit kept to: the deployment's, from `exchangeInfo`.
    pub(crate) fn set_order_budget(&self, orders_per_minute: u32) {
        self.limiter().meter.set_budget(orders_per_minute);
    }

    /// What went out over the last minute, and how long the gate stays closed.
    pub(crate) fn spent(&self) -> Spent {
        let now = (self.clock)();
        let mut limiter = self.limiter();
        let cooldown_ms = limiter.gate.cooldown_ms(now);
        Spent { cooldown_ms, ..limiter.meter.spent(now) }
    }

    fn limiter(&self) -> MutexGuard<'_, Limiter> {
        self.limiter.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The URL of `path` with `query` (already encoded) when it has one.
    pub(crate) fn url(&self, path: &str, query: &str) -> String {
        match query.is_empty() {
            true => format!("{}{path}", self.hosts.rest),
            false => format!("{}{path}?{query}", self.hosts.rest),
        }
    }

    /// Past the gate and the meter, then out. A request past the order limit is held back as
    /// [`TransportError::RateLimited`] without going out; a closed gate holds everything. Nothing
    /// is retried.
    pub(crate) async fn send(&self, request: Request, orders: u32) -> Result<String, TransportError> {
        let ticket = {
            let now = (self.clock)();
            let mut limiter = self.limiter();
            let ticket = limiter.gate.open(now).map_err(|wait| rate_limited(Some(wait)))?;
            if let Some(wait) = limiter.meter.wait_for(now, orders) {
                return Err(rate_limited(Some(wait)));
            }
            ticket
        };
        let answer = self.http.send(request).await;
        let now = (self.clock)();
        let mut limiter = self.limiter();
        let response = answer?;
        let text = response.text();
        let wait = match response.status {
            429 => Some(limiter.gate.struck(ticket, now, response.retry_after_ms())),
            418 => Some(limiter.gate.banned(ticket, now, response.retry_after_ms())),
            // The firewall's limit; a 403 that carries the API's own refusal is not one.
            403 if refusal(&text).is_none_or(|refused| refused.is_rate_limited()) => {
                Some(limiter.gate.blocked(ticket, now))
            }
            // A rate limit refused inside an HTTP 200.
            _ if refusal(&text).is_some_and(|refused| refused.is_rate_limited()) => {
                Some(limiter.gate.struck(ticket, now, response.retry_after_ms()))
            }
            _ => None,
        };
        if let Some(wait) = wait {
            limiter.meter.refuse(now);
            return Err(rate_limited(Some(wait)));
        }
        limiter.meter.record(now, orders);
        match response.is_success() {
            true => {
                limiter.gate.passed(ticket);
                Ok(text)
            }
            false => Err(TransportError::Status { status: response.status, body: text }),
        }
    }
}

const fn rate_limited(retry_after_ms: Option<u64>) -> TransportError {
    TransportError::RateLimited { retry_after_ms }
}
