// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Market logos, from the map `icons/build.py` writes: CoinMarketCap's logo for crypto markets,
//! Hyperliquid's for the stocks, commodities, currencies and indices it lists, and Financial
//! Modeling Prep's for other stocks and funds.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize, Default)]
struct Logos {
    cmc: HashMap<String, u32>,
    hl: HashMap<String, String>,
    stock: Vec<String>,
}

fn logos() -> &'static Logos {
    static LOGOS: OnceLock<Logos> = OnceLock::new();
    LOGOS.get_or_init(|| serde_json::from_str(include_str!("../icons/icons.json")).unwrap_or_default())
}

/// The logo address for `symbol`, when the map has one.
pub fn logo(symbol: &str) -> Option<String> {
    let logos = logos();
    if let Some(id) = logos.cmc.get(symbol) {
        return Some(format!("https://s2.coinmarketcap.com/static/img/coins/64x64/{id}.png"));
    }
    if let Some(coin) = logos.hl.get(symbol) {
        return Some(format!("https://app.hyperliquid.xyz/coins/{coin}.svg"));
    }
    logos
        .stock
        .iter()
        .any(|stock| stock == symbol)
        .then(|| format!("https://financialmodelingprep.com/image-stock/{symbol}.png"))
}
