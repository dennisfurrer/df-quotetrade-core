// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What the private stream sends besides `ACCOUNT_UPDATE` ([`crate::account::AccountUpdate`]):
//! an order's executions (`ORDER_TRADE_UPDATE`) and the account's risk (`RISK_UPDATE`).
//!
//! An order report's side, type, time in force, execution type and status are FIX codes, read
//! into the same enums as the REST answers. `z` is the order's cumulative fill: never add it up
//! across reports, nor to a REST answer's `executedQty`.

use serde::Deserialize;

use crate::utils::{Dec, ExecType, OrderStatus, OrderType, Side, TimeInForce, lenient, number};

/// One order report.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OrderReport {
    /// The pair (`BTC/USDC`).
    #[serde(rename = "s", default, deserialize_with = "lenient::text")]
    pub symbol: String,
    #[serde(rename = "c", default, deserialize_with = "lenient::text")]
    pub client_order_id: String,
    #[serde(rename = "S", default)]
    pub side: Option<Side>,
    #[serde(rename = "o", default)]
    pub order_type: Option<OrderType>,
    #[serde(rename = "f", default)]
    pub time_in_force: Option<TimeInForce>,
    #[serde(rename = "q", default, deserialize_with = "number::exact")]
    pub quantity: Dec,
    #[serde(rename = "p", default, deserialize_with = "number::exact_opt")]
    pub price: Option<Dec>,
    #[serde(rename = "ap", default, deserialize_with = "number::exact_opt")]
    pub average_price: Option<Dec>,
    #[serde(rename = "x", default)]
    pub exec_type: Option<ExecType>,
    #[serde(rename = "X", default)]
    pub status: Option<OrderStatus>,
    #[serde(rename = "i", default, deserialize_with = "lenient::int")]
    pub order_id: i64,
    /// This execution's quantity.
    #[serde(rename = "l", default, deserialize_with = "number::exact")]
    pub last_qty: Dec,
    /// The order's cumulative fill.
    #[serde(rename = "z", default, deserialize_with = "number::exact")]
    pub cumulative_qty: Dec,
    /// This execution's price.
    #[serde(rename = "L", default, deserialize_with = "number::exact_opt")]
    pub last_price: Option<Dec>,
    #[serde(rename = "n", default, deserialize_with = "number::exact_opt")]
    pub fee: Option<Dec>,
    /// Total fees.
    #[serde(rename = "n2", default, deserialize_with = "number::exact_opt")]
    pub total_fees: Option<Dec>,
    #[serde(rename = "T", default)]
    pub trade_time: u64,
    /// The execution's id.
    #[serde(rename = "t", default, deserialize_with = "lenient::int")]
    pub trade_id: i64,
    #[serde(rename = "m", default, deserialize_with = "lenient::flag")]
    pub maker: bool,
    #[serde(rename = "R", default, deserialize_with = "lenient::flag")]
    pub reduce_only: bool,
    /// The instrument's id.
    #[serde(rename = "si", default, deserialize_with = "lenient::int")]
    pub instrument_id: i64,
    /// The order's update sequence.
    #[serde(rename = "us", default, deserialize_with = "lenient::int")]
    pub sequence: i64,
    #[serde(rename = "u", default, deserialize_with = "lenient::int")]
    pub user_id: i64,
    #[serde(rename = "ts", default, deserialize_with = "lenient::maybe_int")]
    pub target_strategy: Option<i64>,
    #[serde(rename = "h", default, deserialize_with = "lenient::flag")]
    pub hidden: bool,
    #[serde(rename = "liq", default, deserialize_with = "lenient::flag")]
    pub liquidation: bool,
    /// What is left of the order.
    #[serde(rename = "lv", default, deserialize_with = "number::exact_opt")]
    pub leaves_qty: Option<Dec>,
    #[serde(rename = "qt", default, deserialize_with = "lenient::maybe_text")]
    pub quote_type: Option<String>,
}

/// `ORDER_TRADE_UPDATE`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OrderUpdate {
    #[serde(rename = "E", default)]
    pub event_time: u64,
    #[serde(rename = "T", default)]
    pub transaction_time: u64,
    #[serde(rename = "o")]
    pub order: OrderReport,
}

/// `RISK_UPDATE`: the account's USD values and leverage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RiskUpdate {
    #[serde(rename = "E", default)]
    pub event_time: u64,
    /// When the risk was computed, as the venue writes it (`20260129-06:36:30.742`, UTC).
    #[serde(rename = "rd", default, deserialize_with = "lenient::text")]
    pub computed_at: String,
    #[serde(rename = "u", default, deserialize_with = "lenient::int")]
    pub user_id: i64,
    /// Estimated buying power.
    #[serde(rename = "bpe", default, deserialize_with = "number::exact")]
    pub buying_power: Dec,
    #[serde(rename = "lr", default, deserialize_with = "number::exact")]
    pub leverage_ratio: Dec,
    #[serde(rename = "mmv", default, deserialize_with = "number::exact")]
    pub maintenance_margin: Dec,
    #[serde(rename = "mrv", default, deserialize_with = "number::exact")]
    pub required_margin: Dec,
    #[serde(rename = "mv", default, deserialize_with = "number::exact")]
    pub margin_value: Dec,
    #[serde(rename = "oo", default, deserialize_with = "number::exact")]
    pub open_order_value: Dec,
    #[serde(rename = "oor", default, deserialize_with = "number::exact")]
    pub open_order_margin: Dec,
    #[serde(rename = "pv", default, deserialize_with = "number::exact")]
    pub position_value: Dec,
    #[serde(rename = "um", default, deserialize_with = "number::exact")]
    pub marginable_value: Dec,
    #[serde(rename = "up", default, deserialize_with = "number::exact")]
    pub unrealized_pnl: Dec,
    #[serde(rename = "uv", default, deserialize_with = "number::exact")]
    pub usd_value: Dec,
}
