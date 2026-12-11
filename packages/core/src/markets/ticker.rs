// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! One symbol's price, bid and ask (`GET /api/ticker`). The venue has no all-symbols ticker:
//! [`tickers`] reads one symbol at a time.

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::{Dec, lenient, number};

/// A symbol's quote. The bid and ask are the venue's quote at its smallest size.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticker {
    pub symbol: String,
    /// When the quote was made, unix ms.
    #[serde(default, deserialize_with = "lenient::int")]
    pub last_update_id: i64,
    #[serde(deserialize_with = "number::exact")]
    pub price: Dec,
    #[serde(default, deserialize_with = "number::exact_opt")]
    pub bid: Option<Dec>,
    #[serde(default, deserialize_with = "number::exact_opt")]
    pub ask: Option<Dec>,
}

impl Ticker {
    /// Halfway between the bid and the ask.
    #[must_use]
    pub fn mid(&self) -> Option<Dec> {
        self.bid?.checked_add(self.ask?)?.checked_div(Dec::from_int(2), 18, crate::utils::Round::Nearest)
    }

    /// The ask less the bid.
    #[must_use]
    pub fn spread(&self) -> Option<Dec> {
        self.ask?.checked_sub(self.bid?)
    }

    /// The decimals its prices carry: the most of the three. The venue gives no tick, so this is
    /// the finest a price is seen in.
    #[must_use]
    pub fn price_places(&self) -> u32 {
        [Some(self.price), self.bid, self.ask].into_iter().flatten().map(Dec::places).max().unwrap_or(0)
    }
}

/// `GET /api/ticker`.
#[must_use]
pub fn ticker_call(symbol: &str) -> Call {
    Call::get("/ticker").query("symbol", symbol)
}

/// `symbol`'s quote; `None` for a symbol the venue does not know (it answers `{}`).
pub async fn ticker(transport: &impl Transport, symbol: &str) -> Result<Option<Ticker>, ApiError> {
    let call = ticker_call(symbol);
    let path = call.path.clone();
    let value: serde_json::Value = read(transport, call).await?;
    if value.as_object().is_some_and(serde_json::Map::is_empty) {
        return Ok(None);
    }
    serde_json::from_value(value).map(Some).map_err(|error| ApiError::Unreadable { path, detail: error.to_string() })
}

/// Each of `symbols`' quotes, read one after another: one request each. A symbol the venue does
/// not know is left out.
pub async fn tickers(transport: &impl Transport, symbols: &[&str]) -> Result<Vec<Ticker>, ApiError> {
    let mut out = Vec::with_capacity(symbols.len());
    for symbol in symbols {
        if let Some(found) = ticker(transport, symbol).await? {
            out.push(found);
        }
    }
    Ok(out)
}
