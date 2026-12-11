// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The latest quotes, a symbol each. Every liquidity frame carries a symbol's whole ladder, so the
//! latest frame is the book: nothing is chained or patched.

use std::collections::BTreeMap;

use crate::live::{Frame, Quote};
use crate::utils::{Dec, Side};

/// The latest quote of each symbol, with when it arrived.
#[derive(Debug, Clone, Default)]
pub struct Quotes {
    latest: BTreeMap<String, (u64, Quote)>,
}

impl Quotes {
    #[must_use]
    pub fn new() -> Self {
        Quotes::default()
    }

    /// Keeps `frame` when it is a quote, arrived at `now`. Gives whether it was one.
    pub fn apply(&mut self, now: u64, frame: &Frame) -> bool {
        match frame {
            Frame::Quote(quote) => {
                self.latest.insert(quote.symbol.to_ascii_uppercase(), (now, quote.clone()));
                true
            }
            _ => false,
        }
    }

    /// `symbol`'s latest quote and when it arrived.
    #[must_use]
    pub fn get(&self, symbol: &str) -> Option<(u64, &Quote)> {
        self.latest.get(&symbol.to_ascii_uppercase()).map(|(at, quote)| (*at, quote))
    }

    /// The price an order of `side` for `quantity` on `symbol` fills at whole, from a quote no
    /// older than `max_age_ms` at `now`. `None` when there is none that fresh or it is not deep
    /// enough.
    #[must_use]
    pub fn price_for(&self, symbol: &str, side: &Side, quantity: Dec, now: u64, max_age_ms: u64) -> Option<Dec> {
        let (at, quote) = self.get(symbol)?;
        if now.saturating_sub(at) > max_age_ms {
            return None;
        }
        quote.price_for(side, quantity)
    }

    /// Forgets `symbol`.
    pub fn remove(&mut self, symbol: &str) {
        self.latest.remove(&symbol.to_ascii_uppercase());
    }

    /// The symbols with a quote.
    pub fn symbols(&self) -> impl Iterator<Item = &str> {
        self.latest.keys().map(String::as_str)
    }
}
