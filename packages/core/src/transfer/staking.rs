// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Staking, which the venue takes as orders (`POST /api/v2/order` with `stake: 1` and
//! `liquidityOrder: 1`, a key that may trade): a buy of the funding asset stakes it for a term; a
//! sell of a 24-hour stake's symbol (`STAKE_USDC_24H`) redeems it. Longer terms cannot be redeemed
//! through the API. Check the terms in the venue's staking app first.

use crate::client::{Call, Fresh, Transport, read};
use crate::trade::{Invalid, Order, TradeError};
use crate::utils::{Dec, Side};

/// How long a stake is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StakeTerm {
    Hours24,
    Months6,
    Months12,
    Months18,
}

impl StakeTerm {
    /// The `stakeOption` it is sent as.
    #[must_use]
    pub const fn option(self) -> u8 {
        match self {
            StakeTerm::Hours24 => 1,
            StakeTerm::Months6 => 2,
            StakeTerm::Months12 => 3,
            StakeTerm::Months18 => 4,
        }
    }
}

fn staking_call(account: i64, symbol: &str, side: Side, amount: Dec, option: u8) -> Result<Call, Invalid> {
    let amount = crate::trade::error::quantity("quantity", amount)?;
    Ok(Call::post("/v2/order")
        .field("liquidityOrder", 1)
        .field("account", account)
        .field("symbol", symbol)
        .field("side", side.as_str())
        .field("type", "LIMIT")
        .field("quantity", amount.to_wire())
        .field("stake", 1)
        .field("stakeOption", option)
        .signed()
        .fresh(Fresh::TIMESTAMP)
        .places(1))
}

/// Stakes `amount` of `asset` (`USDC`) from `account` for `term`.
pub fn stake_call(account: i64, asset: &str, amount: Dec, term: StakeTerm) -> Result<Call, Invalid> {
    staking_call(account, asset, Side::Buy, amount, term.option())
}

/// Redeems `amount` of a 24-hour stake, named by its symbol (`STAKE_USDC_24H`).
pub fn redeem_call(account: i64, stake_symbol: &str, amount: Dec) -> Result<Call, Invalid> {
    staking_call(account, stake_symbol, Side::Sell, amount, 0)
}

/// Stakes, or with a call from [`redeem_call`] redeems; answers the order it placed.
pub async fn stake(transport: &impl Transport, call: Call) -> Result<Order, TradeError> {
    Ok(read(transport, call).await?)
}
