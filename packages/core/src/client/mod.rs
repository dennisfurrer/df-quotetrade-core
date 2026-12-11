// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Connecting to Quote.Trade: the [`Client`] that reads, signs and sends over the rate-limited REST
//! API ([`http`]), the credentials it signs with ([`key`]), the hosts, and the native and browser
//! wires.

pub mod hosts;
pub mod http;
pub mod key;
#[cfg(feature = "native")]
pub mod native;
#[cfg(feature = "web")]
pub mod web;

use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

use crate::client::http::wire::{KEY_HEADER, SIGNATURE_HEADER};
use crate::utils::Nonces;
use crate::utils::time::MAX_RECV_WINDOW_MS;

pub use hosts::{APP_URL, Hosts, MCP_URL, REST_URL, WS_URL};
pub use http::{
    ApiError, Call, DEFAULT_ORDERS_PER_MINUTE, Fresh, Http, Method, OFFLINE, Request, Response, Spent, Transport,
    TransportError, codes, decode, read,
};
pub use key::{Credentials, Key};

/// Unix milliseconds. Injected: std has no clock in the browser or Workers, and a test pins the
/// time.
pub type Clock = fn() -> u64;

/// Reads for any module (`markets::ticker(&client, "BTC")`) and, with a [`Key`], the account's
/// own calls. `K` is `()` for a client that only reads.
///
/// Every signed call is signed over its exact query and body; the fresh values it asks for (the
/// time, a rising nonce, the receive window) are added first. Nothing is retried: after a timeout
/// or a 5xx an order's outcome is unknown, and the docs say to reconcile it by its ids.
pub struct Client<H, K = ()> {
    api: http::Api<H>,
    key: K,
    nonces: Nonces,
    /// The venue's clock less this machine's, in milliseconds ([`Client::sync_clock`]).
    offset_ms: AtomicI64,
    /// The `recvWindow` a timestamped call carries; 0 sends none (the venue's 5,000 ms).
    recv_window_ms: AtomicU32,
}

/// Its hosts; never its key or its transport.
impl<H: Http, K> std::fmt::Debug for Client<H, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").field("hosts", self.hosts()).finish_non_exhaustive()
    }
}

impl<H: Http> Client<H> {
    /// A client that reads and never signs.
    pub fn reader(http: H, clock: Clock) -> Self {
        Client::new(http, clock, ())
    }
}

impl<H: Http, K> Client<H, K> {
    /// Quote.Trade's own hosts, through `http`, signing with `key`.
    pub fn new(http: H, clock: Clock, key: K) -> Self {
        Client {
            api: http::Api::new(http, Hosts::mainnet(), clock),
            key,
            nonces: Nonces::default(),
            offset_ms: AtomicI64::new(0),
            recv_window_ms: AtomicU32::new(0),
        }
    }

    /// Other hosts: a proxy, or a test's fake venue.
    #[must_use]
    pub fn with_hosts(mut self, hosts: Hosts) -> Self {
        self.api = self.api.with_hosts(hosts);
        self
    }

    /// Every timestamped call carries `recvWindow`: the venue refuses one it gets more than `ms`
    /// after it was signed. 1 to 60,000; anything else is clamped.
    #[must_use]
    pub fn with_recv_window(self, ms: u32) -> Self {
        self.recv_window_ms.store(ms.clamp(1, MAX_RECV_WINDOW_MS), Ordering::Relaxed);
        self
    }

    /// The same client with another key: after a sign-in, the reader becomes the account's.
    pub fn with_key<K2>(self, key: K2) -> Client<H, K2> {
        Client {
            api: self.api,
            key,
            nonces: self.nonces,
            offset_ms: self.offset_ms,
            recv_window_ms: self.recv_window_ms,
        }
    }

    #[must_use]
    pub const fn hosts(&self) -> &Hosts {
        self.api.hosts()
    }

    #[must_use]
    pub const fn http(&self) -> &H {
        self.api.http()
    }

    #[must_use]
    pub const fn key(&self) -> &K {
        &self.key
    }

    /// Now, by the venue's clock as far as this client knows it: unix milliseconds.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        let local = (self.api.clock())();
        local.saturating_add_signed(self.offset_ms.load(Ordering::Relaxed))
    }

    /// The venue's clock less this machine's, in milliseconds: 0 until [`Client::sync_clock`].
    #[must_use]
    pub fn clock_offset_ms(&self) -> i64 {
        self.offset_ms.load(Ordering::Relaxed)
    }

    /// Reads the venue's time (`status`'s `serverTime`) and keeps the difference from this
    /// machine's clock, so a timestamp stays within the receive window on a machine whose clock is
    /// off. Gives the offset.
    pub async fn sync_clock(&self) -> Result<i64, ApiError> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Time {
            server_time: i64,
        }
        let before = (self.api.clock())();
        let time: Time = read(&Unsigned(self), Call::get("/status")).await?;
        let after = (self.api.clock())();
        let middle = i64::try_from(before / 2 + after / 2).unwrap_or(i64::MAX);
        let offset = time.server_time.saturating_sub(middle);
        self.offset_ms.store(offset, Ordering::Relaxed);
        Ok(offset)
    }

    /// What went out over the last minute, and whether the gate is closed.
    pub fn spent(&self) -> Spent {
        self.api.spent()
    }

    /// Keeps orders within `orders_per_minute`: the deployment's limit, from `exchangeInfo`
    /// ([`crate::markets::ExchangeInfo::orders_per_minute`]).
    pub fn set_order_budget(&self, orders_per_minute: u32) {
        self.api.set_order_budget(orders_per_minute);
    }

    /// Opens, or refreshes, the connection orders travel on, with `status`. Nothing is signed and
    /// the answer is dropped: a program warms before its first order so that order skips DNS and
    /// the TLS handshake.
    pub async fn warm(&self) {
        let _ = Unsigned(self).call(Call::get("/status")).await;
    }

    /// The next nonce: the venue's clock in milliseconds, past the last one handed out.
    #[must_use]
    pub fn next_nonce(&self) -> u64 {
        self.nonces.next(self.now_ms())
    }

    /// `call` with its fresh values added, as it will be signed and sent.
    #[must_use]
    pub fn stamped(&self, mut call: Call) -> Call {
        let now = self.now_ms();
        let window = self.recv_window_ms.load(Ordering::Relaxed);
        let mut fresh: Vec<(&str, u64)> = Vec::new();
        if call.fresh.timestamp {
            fresh.push(("timestamp", now));
        }
        if call.fresh.nonce {
            fresh.push(("nonce", self.nonces.next(now)));
        }
        if call.fresh.recv_window && window > 0 {
            fresh.push(("recvWindow", u64::from(window)));
        }
        let in_query = call.method == Method::Get || call.body.is_none();
        for (name, value) in fresh {
            if call.value(name).is_some() {
                continue;
            }
            match in_query {
                true => call.query.push((name.to_owned(), value.to_string())),
                false => call.set(name, value),
            }
        }
        call
    }

    fn unsigned_request(&self, call: &Call) -> Request {
        let url = self.api.url(&call.path, &call.query_text());
        match call.body_text() {
            Some(body) => Request::json(call.method, url, body),
            None => Request::new(call.method, url),
        }
    }
}

impl<H: Http, K: Credentials> Client<H, K> {
    /// The account this client's key acts for, when it is known.
    #[must_use]
    pub fn user_id(&self) -> Option<i64> {
        self.key.user_id()
    }

    /// The request `call` makes: stamped and, when it is signed, signed over its exact bytes. For a
    /// program that sends it itself, or shows what would go out.
    pub fn request(&self, call: Call) -> Result<Request, TransportError> {
        if !call.signed {
            return Ok(self.unsigned_request(&call));
        }
        let call = self.stamped(call);
        let Some(api_key) = self.key.api_key() else {
            return Err(TransportError::NoKey(call.path));
        };
        let signature = self.key.sign(call.payload().as_bytes())?;
        Ok(self.unsigned_request(&call).with_header(KEY_HEADER, api_key).with_header(SIGNATURE_HEADER, signature))
    }
}

impl<H: Http, K: Credentials> Transport for Client<H, K> {
    async fn call(&self, call: Call) -> Result<String, TransportError> {
        let orders = call.orders;
        let request = self.request(call)?;
        self.api.send(request, orders).await
    }
}

/// A client's transport for a call that is never signed, whatever it holds.
struct Unsigned<'a, H, K>(&'a Client<H, K>);

impl<H: Http, K> Transport for Unsigned<'_, H, K> {
    async fn call(&self, call: Call) -> Result<String, TransportError> {
        let orders = call.orders;
        self.0.api.send(self.0.unsigned_request(&call), orders).await
    }
}

#[cfg(test)]
#[path = "tests/client.rs"]
mod tests;
