// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What is listed and what it quotes: every public read of Quote.Trade's API, as plain rows and
//! free functions over any [`crate::client::Transport`]. Nothing is signed (but the prompt API's
//! chart reads) and nothing is cached here; a program keeps what it read.
//!
//! - [`system`]: the platform's status, its clock and its contracts (`status`).
//! - [`info`]: the listing (`exchangeInfo`), the instrument catalog with each market's minimum
//!   notional and chart scale (`getInstrumentPairs`), and the order rate limit.
//! - [`ticker`](mod@ticker): one symbol's price, bid and ask (`ticker`).
//! - [`book`]: one symbol's quotes by size (`depth`). Each level's quantity is cumulative: the
//!   total available through that price, so the first level that covers an order's size gives
//!   its all-in price ([`Depth::price_for`]).
//! - [`chart`]: the public price bars the venue's app draws, and candles and the reference chart
//!   from the prompt API, signed reads.
//!
//! The venue names a market by its base (`BTC`); orders and positions name it as a pair
//! (`BTC/USD`, [`pair`]). Every market is quoted in USD and settled in stablecoins.

pub mod book;
pub mod chart;
pub mod info;
pub mod system;
pub mod ticker;

pub use book::{Depth, Level, depth, depth_call};
pub use chart::{
    Bar, BarSource, Bars, CandleQuery, ChartQuery, Interval, PromptAnswer, candles, candles_call, market_bars,
    market_bars_call, market_chart, market_chart_call,
};
pub use info::{
    ExchangeInfo, InstrumentPairs, RateLimit, Symbol, exchange_info, exchange_info_call, instrument_pairs,
    instrument_pairs_call,
};
pub use system::{Contracts, Features, Status, status, status_call};
pub use ticker::{Ticker, ticker, ticker_call, tickers};

/// The currency every market is quoted in.
pub const QUOTE: &str = "USD";

/// A market's pair name (`BTC/USD`) from its base (`BTC`); a pair is kept as it is.
#[must_use]
pub fn pair(symbol: &str) -> String {
    match symbol.contains('/') {
        true => symbol.to_owned(),
        false => format!("{symbol}/{QUOTE}"),
    }
}

/// A market's base (`BTC`) from its pair (`BTC/USD`, `BTC/USDC`); a base is kept as it is.
#[must_use]
pub fn base(symbol: &str) -> &str {
    symbol.split_once('/').map_or(symbol, |(base, _)| base)
}

#[cfg(test)]
#[path = "tests/markets.rs"]
mod tests;
