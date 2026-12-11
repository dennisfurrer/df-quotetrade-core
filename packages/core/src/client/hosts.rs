// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Where Quote.Trade is: its REST root and its websocket. Every host is a field, so a program may
//! put a proxy in front of one, or point a test at a fake venue. The venue serves CORS on its REST
//! root (any origin, the `signature` and `X-MBX-APIKEY` headers allowed), so a page calls it
//! directly.

/// The REST API, with `/api`.
pub const REST_URL: &str = "https://app.quote.trade/api";

/// The websocket host: the liquidity stream at `/ws/liquidity`, an account's at `/ws/listenKey`.
pub const WS_URL: &str = "wss://app.quote.trade";

/// The venue's own app, where an account sets API keys, consent and paper trading.
pub const APP_URL: &str = "https://app.quote.trade";

/// The hosted MCP endpoint: not used by this crate, named for a program that wants it.
pub const MCP_URL: &str = "https://quote.trade/mcp";

/// The roots every call and socket goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosts {
    /// The REST API, `/api`.
    pub rest: String,
    /// The websocket host.
    pub ws: String,
}

impl Hosts {
    /// Quote.Trade's own hosts.
    #[must_use]
    pub fn mainnet() -> Self {
        Hosts { rest: REST_URL.to_owned(), ws: WS_URL.to_owned() }
    }

    /// The same hosts with the REST API at `rest`: a proxy, or a test's fake venue.
    #[must_use]
    pub fn with_rest(mut self, rest: impl Into<String>) -> Self {
        self.rest = rest.into().trim_end_matches('/').to_owned();
        self
    }

    /// The same hosts with the websocket at `ws`.
    #[must_use]
    pub fn with_ws(mut self, ws: impl Into<String>) -> Self {
        self.ws = ws.into().trim_end_matches('/').to_owned();
        self
    }

    /// The public liquidity stream: every symbol's cumulative quotes.
    #[must_use]
    pub fn liquidity_stream(&self) -> String {
        format!("{}/ws/liquidity", self.ws)
    }

    /// The private stream: an account's positions, orders and risk by its listen key, and the
    /// signed method queries.
    #[must_use]
    pub fn account_stream(&self) -> String {
        format!("{}/ws/listenKey", self.ws)
    }
}

impl Default for Hosts {
    fn default() -> Self {
        Hosts::mainnet()
    }
}
