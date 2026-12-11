// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! One connection's state with no socket and no clock: the socket's owner hands in what happened
//! and when, and sends what comes back. It keeps what is wanted (symbols on the liquidity socket, a
//! listen key on the account socket) and subscribes it on every socket; holds frames back to a
//! modest rate; tells a dead liquidity socket by its silence; and renews a socket before a day is
//! out, when a listen key that old is refused.
//!
//! The venue documents no ping of its own and calls its limits deployment-specific, so the
//! defaults here are cautious ([`Limits::DEFAULT`], [`Timing::DEFAULT`]).

use std::collections::VecDeque;

use crate::client::Hosts;
use crate::live::request::{subscribe_account, subscribe_symbol, unsubscribe_account, unsubscribe_symbol};
use crate::live::{BadFrame, Frame, decode};
use crate::utils::time::{HOUR_MS, MINUTE_MS};

/// Which socket a session is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Socket {
    /// `/ws/liquidity`: symbols' quotes.
    Liquidity,
    /// `/ws/listenKey`: an account's events and the signed methods.
    Account,
}

/// What one session holds itself to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Symbols one liquidity socket follows.
    pub symbols: usize,
    /// Frames it sends a second.
    pub messages_per_second: usize,
}

impl Limits {
    pub const DEFAULT: Limits = Limits { symbols: 200, messages_per_second: 5 };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

/// Why a session did not take something.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("{limit} symbols is the most this session follows")]
    Symbols { limit: usize },
    #[error("this is the {0:?} socket")]
    WrongSocket(Socket),
    #[error("nothing to subscribe: {0}")]
    Empty(&'static str),
    /// A method request goes out only on an open socket: it is not kept for the next one.
    #[error("the socket is not open")]
    NotOpen,
}

/// The session's clock, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// A liquidity socket following a symbol that hears nothing this long is dead: quotes arrive
    /// several times a second.
    pub silent_ms: u64,
    /// A socket open this long that heard something worked: the next failure starts the reconnect
    /// delays over.
    pub steady_ms: u64,
    /// The first reconnect delay; each failure after doubles it.
    pub first_retry_ms: u64,
    /// The longest reconnect delay, before jitter adds up to a quarter.
    pub last_retry_ms: u64,
    /// Reconnect once a socket has been open this long.
    pub renew_after_ms: u64,
}

impl Timing {
    /// Dead after 30 s of silence; reconnects 250 ms doubling to 20 s; a fresh socket after 23
    /// hours 50 minutes.
    pub const DEFAULT: Timing = Timing {
        silent_ms: 30_000,
        steady_ms: 30_000,
        first_retry_ms: 250,
        last_retry_ms: 20_000,
        renew_after_ms: 23 * HOUR_MS + 50 * MINUTE_MS,
    };
}

impl Default for Timing {
    fn default() -> Self {
        Timing::DEFAULT
    }
}

/// What a tick asks of the socket's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    Wait,
    /// Send what [`Session::owed`] gives now.
    Send,
    /// Nothing has arrived for too long: close the socket, call [`Session::closed`], and connect
    /// again after the delay it gives.
    Reconnect,
    /// The socket is near a day old: close it and connect again now.
    Renew,
}

/// What a closed socket leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retry {
    /// Wait this long, then connect again.
    pub after_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    Closed,
    Open { since: u64, heard: u64 },
}

/// One connection to a socket.
#[derive(Clone)]
pub struct Session {
    url: String,
    socket: Socket,
    limits: Limits,
    timing: Timing,
    symbols: Vec<String>,
    account: Option<(String, Option<i64>)>,
    link: Link,
    failures: u32,
    owed: VecDeque<String>,
    sent: VecDeque<u64>,
}

/// Its socket and what it follows; never its listen key.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("url", &self.url)
            .field("socket", &self.socket)
            .field("symbols", &self.symbols)
            .field("account", &self.account.as_ref().map(|(_, account)| account))
            .finish_non_exhaustive()
    }
}

impl Session {
    fn at(url: String, socket: Socket) -> Session {
        Session {
            url,
            socket,
            limits: Limits::DEFAULT,
            timing: Timing::DEFAULT,
            symbols: Vec::new(),
            account: None,
            link: Link::Closed,
            failures: 0,
            owed: VecDeque::new(),
            sent: VecDeque::new(),
        }
    }

    /// A closed session on `hosts`' liquidity socket.
    #[must_use]
    pub fn liquidity(hosts: &Hosts) -> Session {
        Session::at(hosts.liquidity_stream(), Socket::Liquidity)
    }

    /// A closed session on `hosts`' account socket.
    #[must_use]
    pub fn account(hosts: &Hosts) -> Session {
        Session::at(hosts.account_stream(), Socket::Account)
    }

    #[must_use]
    pub const fn with_limits(mut self, limits: Limits) -> Session {
        self.limits = limits;
        self
    }

    #[must_use]
    pub const fn with_timing(mut self, timing: Timing) -> Session {
        self.timing = timing;
        self
    }

    /// Where to connect.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub const fn socket(&self) -> Socket {
        self.socket
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        matches!(self.link, Link::Open { .. })
    }

    /// The symbols followed, in the order they were asked for.
    #[must_use]
    pub fn symbols(&self) -> &[String] {
        &self.symbols
    }

    fn only(&self, socket: Socket) -> Result<(), Refused> {
        match self.socket == socket {
            true => Ok(()),
            false => Err(Refused::WrongSocket(self.socket)),
        }
    }

    /// Follows `symbol`'s quotes from now on, on this socket and every later one.
    pub fn subscribe(&mut self, symbol: &str) -> Result<(), Refused> {
        self.only(Socket::Liquidity)?;
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() {
            return Err(Refused::Empty("a symbol"));
        }
        if self.symbols.contains(&symbol) {
            return Ok(());
        }
        if self.symbols.len() >= self.limits.symbols {
            return Err(Refused::Symbols { limit: self.limits.symbols });
        }
        if self.is_open() {
            self.owed.push_back(subscribe_symbol(&symbol));
        }
        self.symbols.push(symbol);
        Ok(())
    }

    /// Stops following `symbol`. Gives whether it was followed.
    pub fn unsubscribe(&mut self, symbol: &str) -> bool {
        let symbol = symbol.trim().to_ascii_uppercase();
        let Some(at) = self.symbols.iter().position(|wanted| *wanted == symbol) else { return false };
        self.symbols.remove(at);
        if self.is_open() {
            self.owed.push_back(unsubscribe_symbol(&symbol));
        }
        true
    }

    /// Follows the account with `listen_key` (and its `userId`), in place of any key before.
    pub fn set_listen_key(&mut self, listen_key: &str, account: Option<i64>) -> Result<(), Refused> {
        self.only(Socket::Account)?;
        if listen_key.is_empty() {
            return Err(Refused::Empty("a listen key"));
        }
        if self.account.as_ref().is_some_and(|(key, held)| key == listen_key && *held == account) {
            return Ok(());
        }
        if self.is_open() {
            if let Some((old, old_account)) = &self.account {
                self.owed.push_back(unsubscribe_account(old, *old_account));
            }
            self.owed.push_back(subscribe_account(listen_key, account));
        }
        self.account = Some((listen_key.to_owned(), account));
        Ok(())
    }

    /// Sends `frame` (a method request) on the open socket, as the rate allows.
    pub fn send(&mut self, frame: String) -> Result<(), Refused> {
        match self.is_open() {
            true => {
                self.owed.push_back(frame);
                Ok(())
            }
            false => Err(Refused::NotOpen),
        }
    }

    /// The socket opened at `now`. Gives the frames to send at once: what is wanted, subscribed.
    pub fn opened(&mut self, now: u64) -> Vec<String> {
        self.link = Link::Open { since: now, heard: now };
        self.owed.clear();
        self.sent.clear();
        self.owed.extend(self.symbols.iter().map(|symbol| subscribe_symbol(symbol)));
        if let Some((key, account)) = &self.account {
            self.owed.push_back(subscribe_account(key, *account));
        }
        self.owed(now)
    }

    /// Something arrived at `now` that is not a text frame: the socket is alive.
    pub fn heard(&mut self, now: u64) {
        if let Link::Open { heard, .. } = &mut self.link {
            *heard = (*heard).max(now);
        }
    }

    /// A text frame arrived at `now`.
    pub fn received(&mut self, now: u64, text: &str) -> Result<Frame, BadFrame> {
        self.heard(now);
        decode(text)
    }

    /// The frames to send at `now`, and once: what is held back goes out as the rate allows.
    pub fn owed(&mut self, now: u64) -> Vec<String> {
        if !self.is_open() {
            return Vec::new();
        }
        let mut frames = Vec::new();
        while self.room(now) > 0 {
            let Some(frame) = self.owed.pop_front() else { break };
            frames.push(frame);
            self.sent.push_back(now);
        }
        frames
    }

    fn room(&mut self, now: u64) -> usize {
        while self.sent.front().is_some_and(|at| at.saturating_add(1_000) <= now) {
            self.sent.pop_front();
        }
        self.limits.messages_per_second.saturating_sub(self.sent.len())
    }

    /// Whether silence means the socket is dead: a liquidity socket following something.
    fn watches_silence(&self) -> bool {
        self.socket == Socket::Liquidity && !self.symbols.is_empty()
    }

    /// What the socket needs at `now`.
    pub fn tick(&mut self, now: u64) -> Tick {
        let Link::Open { since, heard } = self.link else { return Tick::Wait };
        if now.saturating_sub(since) >= self.timing.renew_after_ms {
            return Tick::Renew;
        }
        if self.watches_silence() && now.saturating_sub(heard) >= self.timing.silent_ms {
            return Tick::Reconnect;
        }
        match !self.owed.is_empty() && self.room(now) > 0 {
            true => Tick::Send,
            false => Tick::Wait,
        }
    }

    /// When a tick next has something to do; `None` while closed.
    #[must_use]
    pub fn due(&self) -> Option<u64> {
        let Link::Open { since, heard } = self.link else { return None };
        let mut due = since.saturating_add(self.timing.renew_after_ms);
        if self.watches_silence() {
            due = due.min(heard.saturating_add(self.timing.silent_ms));
        }
        if !self.owed.is_empty()
            && let Some(first) = self.sent.front()
        {
            due = due.min(first.saturating_add(1_000));
        }
        Some(due)
    }

    /// The socket closed at `now`, or a connect failed. Gives how long to wait before the next
    /// connect: doubling from [`Timing::first_retry_ms`] to [`Timing::last_retry_ms`], `random`
    /// adding up to a quarter, and starting over after a socket that held.
    pub fn closed(&mut self, now: u64, random: u64) -> Retry {
        if let Link::Open { since, heard } = self.link
            && heard > since
            && now.saturating_sub(since) >= self.timing.steady_ms
        {
            self.failures = 0;
        }
        self.link = Link::Closed;
        self.owed.clear();
        self.sent.clear();
        let doubled = 1u64.checked_shl(self.failures).unwrap_or(u64::MAX);
        let step = self.timing.first_retry_ms.saturating_mul(doubled).min(self.timing.last_retry_ms);
        let jitter = random % (step / 4).saturating_add(1);
        self.failures = self.failures.saturating_add(1);
        Retry { after_ms: step.saturating_add(jitter) }
    }

    /// Closed to dial again at once, after [`Tick::Renew`]: no failure counted, no wait.
    pub fn renewed(&mut self) -> Retry {
        self.link = Link::Closed;
        self.owed.clear();
        self.sent.clear();
        Retry { after_ms: 0 }
    }
}
