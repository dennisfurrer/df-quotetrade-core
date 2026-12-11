// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Charts.
//!
//! - [`market_bars`]: the public price bars the venue's own app draws (`GET /api/getMarketChart`),
//!   unsigned. They come from a reference market the venue maps each symbol to (a Binance or
//!   Bybit spot pair, or a Hyperliquid perpetual for stocks and commodities), not from trades on
//!   Quote.Trade. Prices are exact decimals.
//! - [`candles`] and [`market_chart`]: the prompt API (`/api/v3/prompt/*`), signed reads (a key
//!   with READ permission, or a session) with a timestamp, answered in the prompt envelope
//!   `{"status":200,"result":..,"retryAfterMillis":0}`. The docs name the fields each takes but not
//!   the result's shape, and say a deployment may not enable the prompt service: the result comes
//!   back as JSON for the program to read.

use serde::Deserialize;

use crate::client::{ApiError, Call, Fresh, Transport, read};
use crate::utils::Dec;

/// The bar widths [`market_bars`] serves. Others are refused with "Unsupported chart interval".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interval {
    Minute1,
    Minutes5,
    Minutes15,
    Hour1,
    Hours6,
    Day1,
    Week1,
}

impl Interval {
    pub const ALL: [Interval; 7] = [
        Interval::Minute1,
        Interval::Minutes5,
        Interval::Minutes15,
        Interval::Hour1,
        Interval::Hours6,
        Interval::Day1,
        Interval::Week1,
    ];

    /// The name the venue takes: `1m`, `5m`, `15m`, `1h`, `6h`, `1d`, `1w`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Interval::Minute1 => "1m",
            Interval::Minutes5 => "5m",
            Interval::Minutes15 => "15m",
            Interval::Hour1 => "1h",
            Interval::Hours6 => "6h",
            Interval::Day1 => "1d",
            Interval::Week1 => "1w",
        }
    }

    /// The width of one bar in milliseconds.
    #[must_use]
    pub const fn millis(self) -> u64 {
        const MINUTE: u64 = 60_000;
        match self {
            Interval::Minute1 => MINUTE,
            Interval::Minutes5 => 5 * MINUTE,
            Interval::Minutes15 => 15 * MINUTE,
            Interval::Hour1 => 60 * MINUTE,
            Interval::Hours6 => 360 * MINUTE,
            Interval::Day1 => 1_440 * MINUTE,
            Interval::Week1 => 10_080 * MINUTE,
        }
    }
}

impl std::fmt::Display for Interval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One price bar: its open time in milliseconds, open, high, low, close and volume. The venue
/// sends `[time, "open", "high", "low", "close", "volume"]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(from = "(u64, Dec, Dec, Dec, Dec, Dec)")]
pub struct Bar {
    pub time: u64,
    pub open: Dec,
    pub high: Dec,
    pub low: Dec,
    pub close: Dec,
    pub volume: Dec,
}

impl From<(u64, Dec, Dec, Dec, Dec, Dec)> for Bar {
    fn from((time, open, high, low, close, volume): (u64, Dec, Dec, Dec, Dec, Dec)) -> Self {
        Bar { time, open, high, low, close, volume }
    }
}

/// Where the bars come from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BarSource {
    /// `binance`, `bybit`, `hyperliquid` and the like.
    pub exchange: String,
    /// `spot` or `perpetual`.
    pub product: String,
    /// The reference market's own name, such as `BTCUSDT` or `xyz:AAPL`.
    pub symbol: String,
    pub kind: String,
    pub currency: String,
    pub volume_unit: String,
    pub native_interval: String,
}

/// What [`market_bars`] answers: the bars, oldest first, and whether the source is behind.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bars {
    #[serde(default)]
    pub source: BarSource,
    #[serde(default)]
    pub interval: String,
    #[serde(default)]
    pub evaluated_at_ms: u64,
    /// The close time of the last finished bar; 0 when there is none. The last bar may still be
    /// open.
    #[serde(default)]
    pub last_closed_ms: u64,
    /// True when the source has not updated lately.
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub gap_count: u32,
    #[serde(default)]
    pub bars: Vec<Bar>,
}

impl Bars {
    /// The change from the first bar's open to the last bar's close, as a fraction of the open,
    /// to `places` decimal places.
    #[must_use]
    pub fn change(&self, places: u32) -> Option<Dec> {
        let open = self.bars.first()?.open;
        let close = self.bars.last()?.close;
        close.checked_sub(open)?.checked_div(open, places, crate::utils::Round::Nearest)
    }

    /// The highest high and lowest low.
    #[must_use]
    pub fn range(&self) -> Option<(Dec, Dec)> {
        let high = self.bars.iter().map(|bar| bar.high).max()?;
        let low = self.bars.iter().map(|bar| bar.low).min()?;
        Some((low, high))
    }

    /// The summed volume, in the source's volume unit.
    #[must_use]
    pub fn volume(&self) -> Dec {
        self.bars.iter().fold(Dec::ZERO, |sum, bar| sum.checked_add(bar.volume).unwrap_or(sum))
    }
}

/// `GET /api/getMarketChart?symbol=..&interval=..&limit=..`, unsigned. `limit` is at most 500.
#[must_use]
pub fn market_bars_call(symbol: &str, interval: Interval, limit: Option<u32>) -> Call {
    Call::get("/getMarketChart")
        .query("symbol", symbol)
        .query("interval", interval.as_str())
        .maybe_query("limit", limit)
}

/// The price bars the venue's app draws for `symbol`, oldest first; `None` when the venue maps no
/// reference market to it (options and some new listings).
pub async fn market_bars(
    transport: &impl Transport,
    symbol: &str,
    interval: Interval,
    limit: Option<u32>,
) -> Result<Option<Bars>, ApiError> {
    match read(transport, market_bars_call(symbol, interval, limit)).await {
        Ok(bars) => Ok(Some(bars)),
        Err(ApiError::Refused { message, .. }) if message.contains("No compatible stored market") => Ok(None),
        Err(error) => Err(error),
    }
}

/// The prompt envelope: the result, and how long to wait before asking again.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptAnswer {
    #[serde(default)]
    pub status: i64,
    #[serde(default)]
    pub result: serde_json::Value,
    #[serde(default)]
    pub retry_after_millis: u64,
}

/// What [`candles`] asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CandleQuery {
    pub symbol: String,
    /// `1m`, `5m`, `1h`, `1d` and the like.
    pub interval: String,
    pub start_time: Option<u64>,
    pub end_time: Option<u64>,
    pub limit: Option<u32>,
}

/// `GET /api/v3/prompt/candles`.
#[must_use]
pub fn candles_call(query: &CandleQuery) -> Call {
    Call::get("/v3/prompt/candles")
        .query("symbol", &query.symbol)
        .query("interval", &query.interval)
        .maybe_query("startTime", query.start_time)
        .maybe_query("endTime", query.end_time)
        .maybe_query("limit", query.limit)
        .signed()
        .fresh(Fresh::TIMESTAMP)
}

/// Quote.Trade's trade candles.
pub async fn candles(transport: &impl Transport, query: &CandleQuery) -> Result<PromptAnswer, ApiError> {
    read(transport, candles_call(query)).await
}

/// What [`market_chart`] asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChartQuery {
    pub symbol: String,
    pub interval: String,
    /// The reference exchange and product, when not the venue's default.
    pub exchange: Option<String>,
    pub product: Option<String>,
    pub end_time: Option<u64>,
    pub limit: Option<u32>,
}

/// `GET /api/v3/prompt/marketChart`.
#[must_use]
pub fn market_chart_call(query: &ChartQuery) -> Call {
    Call::get("/v3/prompt/marketChart")
        .query("symbol", &query.symbol)
        .query("interval", &query.interval)
        .maybe_query("exchange", query.exchange.as_ref())
        .maybe_query("product", query.product.as_ref())
        .maybe_query("endTime", query.end_time)
        .maybe_query("limit", query.limit)
        .signed()
        .fresh(Fresh::TIMESTAMP)
}

/// The spot reference chart.
pub async fn market_chart(transport: &impl Transport, query: &ChartQuery) -> Result<PromptAnswer, ApiError> {
    read(transport, market_chart_call(query)).await
}
