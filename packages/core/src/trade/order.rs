// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Regular orders (`POST /api/v2/order`, without `apiManaged`), and the order record every order
//! read answers with ([`Order`]).
//!
//! A regular order is decided at once against the venue's quote for its size:
//!
//! - **market**: fills at the quote; `targetStrategy` 204 selects the engine's routing.
//! - **market aggressive**: fill or kill, the quote widened by 50 bps (higher for a buy) as its
//!   protective limit. Not a promise of a fill.
//! - **limit**: fills only at its price or better; refused as `Limit price too far from market`
//!   when far from the quote. With no price, the server prices it marketable.
//!
//! The answer is the order as it stood when the venue answered. `NEW` with nothing executed is not
//! a final outcome: the private stream carries the rest ([`crate::live`]), and an order's status
//! can be read by its ids ([`crate::trade::query`]).

use serde::Deserialize;

use crate::client::{Call, Fresh, Transport, read};
use crate::trade::error::{self, Invalid, TradeError};
use crate::utils::{ApiState, Dec, OrderStatus, OrderType, Side, TimeInForce, lenient, number};

/// How a regular order executes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Execution {
    /// At the quote. `strategy` names a `targetStrategy` (204, the engine's routing).
    Market { strategy: Option<u32> },
    /// Fill or kill within the quote widened by the venue's allowance (`MARKET_AGGRESSIVE`).
    Aggressive,
    /// At `price` or better; with no price the server prices it. `time_in_force` is sent when set
    /// (the venue's default is GTC, which on this API still decides at once).
    Limit { price: Option<Dec>, time_in_force: Option<TimeInForce> },
}

/// A regular order, before it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewOrder {
    /// As the listing names it (`BTC`), the form the V2 order docs use.
    pub symbol: String,
    pub side: Side,
    /// In the base asset.
    pub quantity: Dec,
    pub execution: Execution,
    /// Kept for each logical order, to reconcile by: at least three characters.
    pub client_id: Option<String>,
    /// Another account the key may trade for; the key's own when `None`.
    pub account: Option<i64>,
    /// It closes an existing position (`isToClose`); the venue still checks it reduces.
    pub closing: bool,
    /// Trades without leverage (`disableLeverage`) when `Some(true)`.
    pub disable_leverage: Option<bool>,
    /// Answers at once without waiting for the engine's acknowledgement when `Some(false)`.
    pub wait_for_ack: Option<bool>,
}

impl NewOrder {
    fn with(symbol: &str, side: Side, quantity: Dec, execution: Execution) -> NewOrder {
        NewOrder {
            symbol: symbol.to_owned(),
            side,
            quantity,
            execution,
            client_id: None,
            account: None,
            closing: false,
            disable_leverage: None,
            wait_for_ack: None,
        }
    }

    /// A market order.
    #[must_use]
    pub fn market(symbol: &str, side: Side, quantity: Dec) -> NewOrder {
        NewOrder::with(symbol, side, quantity, Execution::Market { strategy: None })
    }

    /// A market order that fills whole within the venue's allowance of its quote, or not at all.
    #[must_use]
    pub fn aggressive(symbol: &str, side: Side, quantity: Dec) -> NewOrder {
        NewOrder::with(symbol, side, quantity, Execution::Aggressive)
    }

    /// A limit order at `price`.
    #[must_use]
    pub fn limit(symbol: &str, side: Side, quantity: Dec, price: Dec) -> NewOrder {
        NewOrder::with(symbol, side, quantity, Execution::Limit { price: Some(price), time_in_force: None })
    }

    /// A limit order the server prices: marketable at its quote for the size.
    #[must_use]
    pub fn server_priced(symbol: &str, side: Side, quantity: Dec) -> NewOrder {
        NewOrder::with(symbol, side, quantity, Execution::Limit { price: None, time_in_force: None })
    }

    /// With a client id to reconcile by.
    #[must_use]
    pub fn client_id(mut self, id: impl Into<String>) -> NewOrder {
        self.client_id = Some(id.into());
        self
    }

    /// For another account the key may trade for.
    #[must_use]
    pub const fn account(mut self, account: i64) -> NewOrder {
        self.account = Some(account);
        self
    }

    /// Closing an existing position.
    #[must_use]
    pub const fn closing(mut self) -> NewOrder {
        self.closing = true;
        self
    }

    /// Without leverage.
    #[must_use]
    pub const fn unleveraged(mut self) -> NewOrder {
        self.disable_leverage = Some(true);
        self
    }

    /// A limit's time in force (FOK to fill whole or not at all).
    #[must_use]
    pub fn time_in_force(mut self, tif: TimeInForce) -> NewOrder {
        if let Execution::Limit { time_in_force, .. } = &mut self.execution {
            *time_in_force = Some(tif);
        }
        self
    }

    /// The order's call, or why it would be refused.
    pub fn call(&self) -> Result<Call, Invalid> {
        let quantity = error::quantity("quantity", self.quantity)?;
        if let Some(id) = &self.client_id {
            error::regular_id(id)?;
        }
        let mut call = Call::post("/v2/order").field("symbol", self.symbol.as_str()).field("side", self.side.as_str());
        match &self.execution {
            Execution::Market { strategy } => {
                call = call.field("type", "MARKET").field("quantity", quantity.to_wire());
                call = call.maybe_field("targetStrategy", *strategy);
            }
            Execution::Aggressive => {
                call = call
                    .field("type", "MARKET")
                    .field("timeInForce", "FOK")
                    .field("tradeStrategy", "MARKET_AGGRESSIVE")
                    .field("quantity", quantity.to_wire());
            }
            Execution::Limit { price, time_in_force } => {
                call = call
                    .field("type", "LIMIT")
                    .maybe_field("timeInForce", time_in_force.as_ref().map(TimeInForce::as_str));
                call = call.field("quantity", quantity.to_wire());
                if let Some(price) = price {
                    call = call.field("price", error::price("price", *price)?.to_wire());
                }
            }
        }
        let call = call
            .maybe_field("newClientOrderId", self.client_id.as_deref())
            .maybe_field("account", self.account)
            .maybe_field("isToClose", self.closing.then_some(1))
            .maybe_field("disableLeverage", self.disable_leverage.map(u8::from))
            .maybe_field("blockWaitAck", self.wait_for_ack.map(u8::from));
        Ok(call.signed().fresh(Fresh::BOTH).places(1))
    }
}

impl NewOrder {
    /// The same order on the legacy native route (`POST /api/order`), as the trading reference
    /// documents it: `liquidityOrder: 1`, the account's id, and the settlement currency
    /// (`paymentCurrency`). The docs point new clients to V2 ([`NewOrder::call`]); this is the route
    /// the venue's own CCXT fork uses, kept for a deployment where V2 placement is not available.
    pub fn legacy_call(&self, account: i64, payment_currency: &str) -> Result<Call, Invalid> {
        let mut call = self.call()?;
        call.path = "/order".to_owned();
        call.set("liquidityOrder", 1);
        call.set("account", account);
        call.set("paymentCurrency", payment_currency);
        if call.value("disableLeverage").is_none() {
            call.set("disableLeverage", 0);
        }
        Ok(call)
    }
}

/// An order as the venue reports it: a placement's answer, a status query's, a history row, a
/// cancel's, or a managed parent. What the answer leaves out reads as empty; what this type does
/// not name is kept in [`Order::other`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub account_id: Option<i64>,
    /// A managed parent's account, which it names `account`.
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub account: Option<i64>,
    #[serde(default, deserialize_with = "lenient::text")]
    pub symbol: String,
    /// The venue's id; negative for a managed parent. Never read through a float.
    #[serde(default, deserialize_with = "lenient::int")]
    pub order_id: i64,
    /// Its list, when it is a list's leg; -1 when not.
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub order_list_id: Option<i64>,
    #[serde(default, deserialize_with = "lenient::text")]
    pub client_order_id: String,
    /// The same client id, as the Binance-style queries also write it.
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub cl_ord_id: Option<String>,
    #[serde(default = "unknown_status")]
    pub status: OrderStatus,
    #[serde(rename = "type", default)]
    pub order_type: Option<OrderType>,
    #[serde(default)]
    pub side: Option<Side>,
    #[serde(default)]
    pub time_in_force: Option<TimeInForce>,
    /// The limit, or for a fill its price.
    #[serde(default, deserialize_with = "number::exact_opt")]
    pub price: Option<Dec>,
    #[serde(default, deserialize_with = "number::exact_opt")]
    pub stop_price: Option<Dec>,
    #[serde(default, deserialize_with = "number::exact")]
    pub orig_qty: Dec,
    #[serde(default, deserialize_with = "number::exact")]
    pub executed_qty: Dec,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub reduce_only: bool,
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub target_strategy: Option<i64>,
    #[serde(default)]
    pub update_time: u64,
    /// A managed parent's creation time.
    #[serde(default)]
    pub transact_time: Option<u64>,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub is_working: bool,
    #[serde(default)]
    pub is_paper_trade: Option<bool>,
    /// The engine's text: why it was rejected, when it was.
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub text: Option<String>,
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub reject_reason: Option<String>,
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub reason: Option<String>,
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub error_message: Option<String>,
    /// A managed parent.
    #[serde(default, deserialize_with = "lenient::flag")]
    pub api_managed: bool,
    /// A managed parent's own state.
    #[serde(default)]
    pub api_state: Option<ApiState>,
    /// A list's leg waiting for its working order.
    #[serde(default, deserialize_with = "lenient::flag")]
    pub held: bool,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub cancel_pending: bool,
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

const fn unknown_status() -> OrderStatus {
    OrderStatus::Unknown
}

impl Order {
    /// The client id, whichever field carried it.
    #[must_use]
    pub fn client_id(&self) -> Option<&str> {
        match self.client_order_id.is_empty() {
            false => Some(&self.client_order_id),
            true => self.cl_ord_id.as_deref(),
        }
    }

    /// The account, whichever field carried it.
    #[must_use]
    pub const fn account(&self) -> Option<i64> {
        match self.account_id {
            Some(id) => Some(id),
            None => self.account,
        }
    }

    /// What is left to fill.
    #[must_use]
    pub fn remaining(&self) -> Dec {
        self.orig_qty.checked_sub(self.executed_qty).filter(|left| !left.is_negative()).unwrap_or(Dec::ZERO)
    }

    /// Filled whole: the status says so and the executed quantity is the order's.
    #[must_use]
    pub fn is_filled_whole(&self) -> bool {
        self.status == OrderStatus::Filled && self.executed_qty.is_positive() && self.executed_qty >= self.orig_qty
    }

    /// Why it was refused or ended, in the venue's words, when it says.
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        [&self.error_message, &self.text, &self.reject_reason, &self.reason]
            .into_iter()
            .flatten()
            .next()
            .map(String::as_str)
    }
}

/// The order's call; see [`NewOrder::call`].
pub fn place_call(order: &NewOrder) -> Result<Call, Invalid> {
    order.call()
}

/// Places a regular order; answers it as it stood when the venue answered.
pub async fn place(transport: &impl Transport, order: &NewOrder) -> Result<Order, TradeError> {
    Ok(read(transport, order.call()?).await?)
}
