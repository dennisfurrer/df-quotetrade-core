// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! One symbol's quotes by size (`GET /api/depth`), and the same ladder the liquidity stream sends.
//!
//! The venue is a dark pool: these are the prices it would fill at, not resting orders. Each
//! level's quantity is cumulative, the total available through that price on that side, and the
//! docs say never to add them up: quantities `1` and `3` mean 3 in all. An order of a given size
//! fills at the first level whose cumulative quantity covers it ([`Depth::price_for`]); past the
//! last level the quote has not the depth.

use std::fmt;

use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::{Dec, Side, lenient, number};

/// A price and the cumulative quantity through it. The REST book writes it `["price", "qty"]` in
/// strings; the liquidity stream as `{"p": price, "q": qty}` in bare numbers. Both read here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Level {
    pub price: Dec,
    /// Everything available from the best price through this one.
    pub through: Dec,
}

impl<'de> Deserialize<'de> for Level {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;

        impl<'de> Visitor<'de> for Read {
            type Value = Level;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a level: [price, quantity] or {\"p\": price, \"q\": quantity}")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Level, A::Error> {
                let price: serde_json::Value =
                    seq.next_element()?.ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let through: serde_json::Value =
                    seq.next_element()?.ok_or_else(|| de::Error::invalid_length(1, &self))?;
                while seq.next_element::<de::IgnoredAny>()?.is_some() {}
                level(&price, &through)
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Level, A::Error> {
                let (mut price, mut through) = (None, None);
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "p" | "price" => price = Some(map.next_value::<serde_json::Value>()?),
                        "q" | "qty" | "quantity" => through = Some(map.next_value::<serde_json::Value>()?),
                        _ => {
                            map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                level(
                    &price.ok_or_else(|| de::Error::missing_field("p"))?,
                    &through.ok_or_else(|| de::Error::missing_field("q"))?,
                )
            }
        }

        deserializer.deserialize_any(Read)
    }
}

fn level<E: de::Error>(price: &serde_json::Value, through: &serde_json::Value) -> Result<Level, E> {
    let read =
        |value: &serde_json::Value| number::of_value(value).ok_or_else(|| E::custom(format!("not a decimal: {value}")));
    Ok(Level { price: read(price)?, through: read(through)? })
}

/// One side of the ladder, best price first, cumulative quantities.
pub type Ladder = Vec<Level>;

/// A symbol's quotes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Depth {
    #[serde(default, deserialize_with = "lenient::text")]
    pub symbol: String,
    /// When the quotes were made, unix ms.
    #[serde(default, deserialize_with = "lenient::int")]
    pub last_update_id: i64,
    /// What a sell fills against: highest price first.
    #[serde(default, deserialize_with = "lenient::list")]
    pub bids: Ladder,
    /// What a buy fills against: lowest price first.
    #[serde(default, deserialize_with = "lenient::list")]
    pub asks: Ladder,
}

impl Depth {
    #[must_use]
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.first().copied()
    }

    #[must_use]
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.first().copied()
    }

    /// Halfway between the best bid and the best ask.
    #[must_use]
    pub fn mid(&self) -> Option<Dec> {
        let sum = self.best_bid()?.price.checked_add(self.best_ask()?.price)?;
        sum.checked_div(Dec::from_int(2), 18, crate::utils::Round::Nearest)
    }

    /// The best ask less the best bid.
    #[must_use]
    pub fn spread(&self) -> Option<Dec> {
        self.best_ask()?.price.checked_sub(self.best_bid()?.price)
    }

    /// The side an order of `side` fills against: the asks for a buy, the bids for a sell.
    #[must_use]
    pub fn against(&self, side: &Side) -> &[Level] {
        match side {
            Side::Sell => &self.bids,
            _ => &self.asks,
        }
    }

    /// The price an order of `side` for `quantity` fills at whole: the first level whose
    /// cumulative quantity covers it. `None` past the last level: not enough is quoted.
    #[must_use]
    pub fn price_for(&self, side: &Side, quantity: Dec) -> Option<Dec> {
        price_for(self.against(side), quantity)
    }

    /// Each level's own quantity (what it adds to the level before), for a program that draws a
    /// book. A level that adds nothing is left out.
    #[must_use]
    pub fn per_level(ladder: &[Level]) -> Vec<Level> {
        per_level(ladder)
    }
}

/// The first level of `ladder` that covers `quantity`: its price.
#[must_use]
pub fn price_for(ladder: &[Level], quantity: Dec) -> Option<Dec> {
    ladder.iter().find(|level| level.through >= quantity).map(|level| level.price)
}

/// Each level's own quantity, from cumulative ones.
#[must_use]
pub fn per_level(ladder: &[Level]) -> Vec<Level> {
    let mut out = Vec::with_capacity(ladder.len());
    let mut before = Dec::ZERO;
    for level in ladder {
        let Some(own) = level.through.checked_sub(before) else { continue };
        if own.is_positive() && level.price.is_positive() {
            out.push(Level { price: level.price, through: own });
            before = level.through;
        }
    }
    out
}

/// `GET /api/depth`: up to `limit` levels a side (the venue's default is 1,000).
#[must_use]
pub fn depth_call(symbol: &str, limit: Option<u32>) -> Call {
    Call::get("/depth").query("symbol", symbol).maybe_query("limit", limit)
}

/// `symbol`'s quotes, `limit` levels a side.
pub async fn depth(transport: &impl Transport, symbol: &str, limit: Option<u32>) -> Result<Depth, ApiError> {
    read(transport, depth_call(symbol, limit)).await
}
