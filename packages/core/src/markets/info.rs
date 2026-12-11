// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The listing: every symbol, its status and quantity scale, and the deployment's order limit
//! (`GET /api/exchangeInfo`); and the instrument catalog, which adds each market's minimum
//! notional, the quantity scales orders and executions use, and its chart's price scale
//! (`GET /api/getInstrumentPairs`, in pages).

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::{Dec, lenient, number};

/// One listed market, as either read gives it: the catalog fills the fields the listing leaves
/// out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    #[serde(default)]
    pub id: i64,
    /// The base, as orders on the regular API name it (`BTC`).
    pub symbol: String,
    /// `TRADING` when it takes orders.
    #[serde(default, deserialize_with = "lenient::text")]
    pub status: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub base_asset: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub quote_asset: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub name: String,
    /// Decimals a quantity carries.
    #[serde(default)]
    pub quantity_scale: u32,
    /// The catalog's: decimals of the smallest order.
    #[serde(default)]
    pub min_order_quantity_scale: Option<u32>,
    /// The catalog's: decimals an execution's quantity carries.
    #[serde(default)]
    pub execution_quantity_scale: Option<u32>,
    /// The catalog's: the smallest opening notional, in USD.
    #[serde(default, deserialize_with = "number::exact_opt")]
    pub minimum_notional_usd: Option<Dec>,
    #[serde(default)]
    pub chart_pair_id: Option<i64>,
    /// The catalog's: decimals its chart's prices carry.
    #[serde(default)]
    pub chart_price_scale: Option<u32>,
    /// The catalog's: the pair its chart names (`BTC/USD`).
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub chart_symbol: Option<String>,
    #[serde(default)]
    pub rank: Option<i64>,
    /// A token's contract, for a tokenized market; empty otherwise.
    #[serde(default, deserialize_with = "lenient::text")]
    pub address: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub url: String,
}

impl Symbol {
    #[must_use]
    pub fn is_trading(&self) -> bool {
        self.status.is_empty() || self.status.eq_ignore_ascii_case("TRADING")
    }

    /// Its pair (`BTC/USD`): how orders, positions and the managed API name it.
    #[must_use]
    pub fn pair(&self) -> String {
        match self.quote_asset.is_empty() {
            true => super::pair(&self.symbol),
            false => format!("{}/{}", self.symbol, self.quote_asset),
        }
    }

    /// The smallest step a quantity moves in: `10^-quantity_scale`, at most six places (the order
    /// parser's).
    #[must_use]
    pub fn size_step(&self) -> Dec {
        Dec::new(1, self.quantity_scale.min(crate::trade::QUANTITY_PLACES)).unwrap_or(Dec::ONE)
    }
}

/// One rate limit the deployment advertises.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimit {
    /// `MINUTE`.
    pub interval: String,
    pub interval_num: u32,
    pub limit: u32,
    /// `ORDERS`.
    pub rate_limit_type: String,
}

impl RateLimit {
    /// The window in milliseconds.
    #[must_use]
    pub fn window_ms(&self) -> Option<u64> {
        let unit = match self.interval.to_ascii_uppercase().as_str() {
            "SECOND" => 1_000,
            "MINUTE" => 60_000,
            "HOUR" => 3_600_000,
            "DAY" => 86_400_000,
            _ => return None,
        };
        Some(unit * u64::from(self.interval_num.max(1)))
    }
}

/// The listing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeInfo {
    #[serde(default, deserialize_with = "lenient::list")]
    pub exchange_filters: Vec<serde_json::Value>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub rate_limits: Vec<RateLimit>,
    #[serde(default)]
    pub server_time: u64,
    #[serde(default, deserialize_with = "lenient::list")]
    pub symbols: Vec<Symbol>,
}

impl ExchangeInfo {
    /// The symbol named `symbol` (`BTC` or `BTC/USD`).
    #[must_use]
    pub fn symbol(&self, symbol: &str) -> Option<&Symbol> {
        let base = super::base(symbol);
        self.symbols.iter().find(|listed| listed.symbol.eq_ignore_ascii_case(base))
    }

    /// The order limit, per minute, when the deployment names one; for
    /// [`crate::client::Client::set_order_budget`].
    #[must_use]
    pub fn orders_per_minute(&self) -> Option<u32> {
        self.rate_limits
            .iter()
            .filter(|limit| limit.rate_limit_type.eq_ignore_ascii_case("ORDERS"))
            .filter_map(|limit| {
                let window = limit.window_ms()?;
                let per_minute = u64::from(limit.limit).saturating_mul(60_000) / window.max(1);
                u32::try_from(per_minute).ok()
            })
            .min()
    }
}

/// `GET /api/exchangeInfo`. Every listed market: some two thousand, half a megabyte.
#[must_use]
pub fn exchange_info_call() -> Call {
    Call::get("/exchangeInfo")
}

pub async fn exchange_info(transport: &impl Transport) -> Result<ExchangeInfo, ApiError> {
    read(transport, exchange_info_call()).await
}

/// A page of the instrument catalog.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentPairs {
    #[serde(default, deserialize_with = "lenient::list")]
    pub instrument_pairs: Vec<Symbol>,
    /// Every entry before paging.
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub skip: u64,
    /// The page size applied; 0 when the whole catalog came.
    #[serde(default)]
    pub limit: u64,
}

impl InstrumentPairs {
    /// The `skip` of the next page, when there is one.
    #[must_use]
    pub fn next_skip(&self) -> Option<u64> {
        let next = self.skip.saturating_add(u64::try_from(self.instrument_pairs.len()).unwrap_or(u64::MAX));
        (self.limit > 0 && !self.instrument_pairs.is_empty() && next < self.count).then_some(next)
    }
}

/// `GET /api/getInstrumentPairs`: `limit` entries after the first `skip`. A `limit` of 0 asks
/// for the whole catalog at once; the docs advise bounded pages.
#[must_use]
pub fn instrument_pairs_call(skip: u64, limit: u64) -> Call {
    Call::get("/getInstrumentPairs").query("skip", skip).query("limit", limit)
}

pub async fn instrument_pairs(transport: &impl Transport, skip: u64, limit: u64) -> Result<InstrumentPairs, ApiError> {
    read(transport, instrument_pairs_call(skip, limit)).await
}
