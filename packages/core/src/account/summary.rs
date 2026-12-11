// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! An account's equity, margin and paper balances (`POST /api/v2/account`, signed over `{}`).
//!
//! The `total*` figures are USD in decimal strings. On a paper account the venue's fixed 1,000 USD
//! start, the realized P&L (`paperTradingUsdcBalance`) and the equity come as bare numbers, and
//! `totalWalletBalance` and `totalMarginBalance` already equal the paper equity: the docs say not
//! to add them up. The capability flags and `maxWithdrawAmount` are fixed values today, not a
//! check.

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::{Dec, lenient, number};

/// An account's equity and margin.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummary {
    #[serde(default, deserialize_with = "lenient::list")]
    pub assets: Vec<serde_json::Value>,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub can_deposit: bool,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub can_trade: bool,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub can_withdraw: bool,
    #[serde(default, deserialize_with = "lenient::int")]
    pub fee_tier: i64,
    #[serde(default, deserialize_with = "number::exact")]
    pub max_withdraw_amount: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub total_initial_margin: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub total_maint_margin: Dec,
    /// Equity: the wallet and the unrealized P&L.
    #[serde(default, deserialize_with = "number::exact")]
    pub total_margin_balance: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub total_open_order_initial_margin: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub total_position_initial_margin: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub total_unrealized_profit: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub total_wallet_balance: Dec,
    /// The paper start, 1,000 USD; zero on an account that is not paper.
    #[serde(default, deserialize_with = "number::exact")]
    pub paper_trading_balance: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub paper_trading_usd_balance: Dec,
    /// The paper account's realized P&L, in USDC.
    #[serde(default, deserialize_with = "number::exact")]
    pub paper_trading_usdc_balance: Dec,
    /// The paper start, its realized and its unrealized P&L.
    #[serde(default, deserialize_with = "number::exact")]
    pub paper_trading_equity: Dec,
    #[serde(default)]
    pub update_time: u64,
}

impl AccountSummary {
    /// What is free to open with: equity less the initial margin in use, never below zero.
    #[must_use]
    pub fn available(&self) -> Dec {
        self.total_margin_balance
            .checked_sub(self.total_initial_margin)
            .filter(|free| !free.is_negative())
            .unwrap_or(Dec::ZERO)
    }

    /// Whether it trades on paper: it has a paper start.
    #[must_use]
    pub const fn is_paper(&self) -> bool {
        self.paper_trading_balance.is_positive()
    }
}

/// `POST /api/v2/account`: signed over `{}`, no timestamp.
#[must_use]
pub fn summary_call() -> Call {
    Call::post("/v2/account").signed()
}

pub async fn summary(transport: &impl Transport) -> Result<AccountSummary, ApiError> {
    read(transport, summary_call()).await
}
