// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What the liquidity stream sends: a symbol's whole ladder of quotes by size, each level a price
//! and the cumulative quantity through it, in bare JSON numbers read exactly.

use serde::Deserialize;

use crate::markets::book::{Ladder, Level, price_for};
use crate::utils::{Dec, Side, lenient};

/// A symbol's quotes, as one liquidity frame carries them. The frame's other fields (`S`, `e`,
/// `i`) are not documented and are kept in [`Quote::other`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Quote {
    #[serde(rename = "s", deserialize_with = "lenient::text")]
    pub symbol: String,
    /// What a sell fills against: highest price first, cumulative.
    #[serde(default, deserialize_with = "lenient::list")]
    pub bids: Ladder,
    /// What a buy fills against: lowest price first, cumulative.
    #[serde(default, deserialize_with = "lenient::list")]
    pub asks: Ladder,
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Quote {
    #[must_use]
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.first().copied()
    }

    #[must_use]
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.first().copied()
    }

    /// The price an order of `side` for `quantity` fills at whole: the first level that covers
    /// it. `None` when not enough is quoted.
    #[must_use]
    pub fn price_for(&self, side: &Side, quantity: Dec) -> Option<Dec> {
        let ladder = match side {
            Side::Sell => &self.bids,
            _ => &self.asks,
        };
        price_for(ladder, quantity)
    }
}
