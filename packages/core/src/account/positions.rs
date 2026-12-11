// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Every asset and position an account holds (`POST /api/v2/positions`), in the record the private
//! stream pushes too (`ACCOUNT_UPDATE`).
//!
//! The record lists the account's assets under `a.B`: the funding assets (USD, USDC, USDT, XUSDC)
//! as cash, and each market's exposure as a signed quantity (`wb`) with its USD cost basis
//! (`uacb`), mark (`m`) and P&L (`up`, `ur`). Some answers also carry perp positions under `a.P`
//! (`s`, `pa`, ...). [`AccountUpdate::holdings`] reads both into cash and positions.

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::{Dec, lenient, number};

/// The assets that are cash, not exposure.
pub const FUNDING_ASSETS: &[&str] = &["USD", "USDC", "USDT", "XUSDC"];

/// One asset record (`a.B[]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AssetRow {
    /// The asset (`USD`, `BTC`).
    #[serde(rename = "a", default, deserialize_with = "lenient::text")]
    pub asset: String,
    /// Wallet balance: for a market, the signed position quantity.
    #[serde(rename = "wb", default, deserialize_with = "number::exact")]
    pub wallet_balance: Dec,
    #[serde(rename = "aq", default, deserialize_with = "number::exact")]
    pub quantity: Dec,
    #[serde(rename = "u", default, deserialize_with = "lenient::int")]
    pub user_id: i64,
    #[serde(rename = "i", default, deserialize_with = "lenient::int")]
    pub asset_id: i64,
    /// `ASSET`.
    #[serde(rename = "at", default, deserialize_with = "lenient::text")]
    pub asset_type: String,
    /// USD cost basis.
    #[serde(rename = "ucb", default, deserialize_with = "number::exact")]
    pub cost_basis: Dec,
    /// USD average cost: the entry price.
    #[serde(rename = "uacb", default, deserialize_with = "number::exact")]
    pub average_cost: Dec,
    /// USD value.
    #[serde(rename = "uv", default, deserialize_with = "number::exact")]
    pub value: Dec,
    /// Unrealized P&L, USD.
    #[serde(rename = "up", default, deserialize_with = "number::exact")]
    pub unrealized_pnl: Dec,
    /// Realized P&L, USD.
    #[serde(rename = "ur", default, deserialize_with = "number::exact")]
    pub realized_pnl: Dec,
    /// The asset's USD mark.
    #[serde(rename = "m", default, deserialize_with = "number::exact")]
    pub mark: Dec,
    /// The settlement asset's USD mark.
    #[serde(rename = "sm", default, deserialize_with = "number::exact")]
    pub settlement_mark: Dec,
    #[serde(rename = "su", default, deserialize_with = "number::exact")]
    pub settlement_unrealized: Dec,
    #[serde(rename = "sr", default, deserialize_with = "number::exact")]
    pub settlement_realized: Dec,
    /// Whether the row is the account's paper books, when it says.
    #[serde(rename = "isPaperTrade", default)]
    pub is_paper_trade: Option<bool>,
}

impl AssetRow {
    /// Whether it is cash rather than exposure.
    #[must_use]
    pub fn is_funding(&self) -> bool {
        FUNDING_ASSETS.iter().any(|asset| asset.eq_ignore_ascii_case(&self.asset))
    }
}

/// One perp position (`a.P[]`), where an answer carries them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PositionRow {
    /// The pair (`BTC/USD`).
    #[serde(rename = "s", default, deserialize_with = "lenient::text")]
    pub symbol: String,
    /// Signed: negative is short.
    #[serde(rename = "pa", default, deserialize_with = "number::exact")]
    pub amount: Dec,
    #[serde(rename = "ep", default, deserialize_with = "number::exact_opt")]
    pub entry_price: Option<Dec>,
    #[serde(rename = "uacb", default, deserialize_with = "number::exact_opt")]
    pub average_cost: Option<Dec>,
    #[serde(rename = "m", default, deserialize_with = "number::exact_opt")]
    pub mark: Option<Dec>,
    #[serde(rename = "up", default, deserialize_with = "number::exact_opt")]
    pub unrealized_pnl: Option<Dec>,
    #[serde(rename = "ur", default, deserialize_with = "number::exact_opt")]
    pub realized_pnl: Option<Dec>,
}

/// The body of an `ACCOUNT_UPDATE`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Update {
    /// Why it changed (`ORDER`).
    #[serde(rename = "m", default, deserialize_with = "lenient::text")]
    pub reason: String,
    #[serde(rename = "B", default, deserialize_with = "lenient::list")]
    pub balances: Vec<AssetRow>,
    #[serde(rename = "P", default, deserialize_with = "lenient::list")]
    pub positions: Vec<PositionRow>,
}

/// An account's assets and positions: what `positions` answers and what the private stream
/// pushes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AccountUpdate {
    /// `ACCOUNT_UPDATE`.
    #[serde(rename = "e", default, deserialize_with = "lenient::text")]
    pub event: String,
    #[serde(rename = "E", default)]
    pub event_time: u64,
    #[serde(rename = "T", default)]
    pub transaction_time: u64,
    #[serde(rename = "a", default)]
    pub update: Update,
}

/// A position, read from either place the record gives one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    /// The base (`BTC`).
    pub symbol: String,
    /// Signed: negative is short.
    pub quantity: Dec,
    /// The average cost, when the venue gives one above zero.
    pub entry: Option<Dec>,
    pub mark: Option<Dec>,
    pub unrealized_pnl: Option<Dec>,
    pub realized_pnl: Option<Dec>,
}

/// Cash and positions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Holdings {
    /// The funding assets with a balance.
    pub cash: Vec<AssetRow>,
    /// Every position that is not flat.
    pub positions: Vec<Position>,
}

impl AccountUpdate {
    /// Cash and positions. Perp rows (`a.P`) are read where the record has them; otherwise each
    /// market asset under `a.B` with a quantity is a position.
    #[must_use]
    pub fn holdings(&self) -> Holdings {
        let positive = |dec: Option<Dec>| dec.filter(|dec| dec.is_positive());
        let cash = self.update.balances.iter().filter(|row| row.is_funding()).cloned().collect();
        let positions = match self.update.positions.is_empty() {
            false => self
                .update
                .positions
                .iter()
                .filter(|row| !row.amount.is_zero())
                .map(|row| Position {
                    symbol: crate::markets::base(&row.symbol).to_owned(),
                    quantity: row.amount,
                    entry: positive(row.entry_price).or(positive(row.average_cost)),
                    mark: row.mark,
                    unrealized_pnl: row.unrealized_pnl,
                    realized_pnl: row.realized_pnl,
                })
                .collect(),
            true => self
                .update
                .balances
                .iter()
                .filter(|row| !row.is_funding() && !row.wallet_balance.is_zero())
                .map(|row| Position {
                    symbol: row.asset.clone(),
                    quantity: row.wallet_balance,
                    entry: positive(Some(row.average_cost)),
                    mark: positive(Some(row.mark)),
                    unrealized_pnl: Some(row.unrealized_pnl),
                    realized_pnl: Some(row.realized_pnl),
                })
                .collect(),
        };
        Holdings { cash, positions }
    }
}

/// `POST /api/v2/positions`: signed over `{}`.
#[must_use]
pub fn positions_call() -> Call {
    Call::post("/v2/positions").signed()
}

/// `GET /api/positions`: the liquidity API's signed read of the same record, its signature over
/// the raw query (empty). The route the venue's own app and older clients use.
#[must_use]
pub fn positions_get_call() -> Call {
    Call::get("/positions").signed()
}

pub async fn positions(transport: &impl Transport) -> Result<AccountUpdate, ApiError> {
    read(transport, positions_call()).await
}
