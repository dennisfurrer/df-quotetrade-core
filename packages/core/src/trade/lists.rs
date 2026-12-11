// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Linked orders (`/api/v3/orderList`), each leg a managed order, in flat fields:
//!
//! - **OCO**: two legs on one side and quantity, `above` and `below`; the one that triggers
//!   cancels the other. For a sell the upper leg takes profit and the lower stops the loss.
//! - **OTO**: a working order, and a pending one that activates once the working one fills whole.
//! - **OTOCO**: a working order, then an OCO pair once it fills whole.
//!
//! A list's client id is kept for retries of the same intent. Canceling any leg cancels the list.
//! Schedules (TWAP, VWAP, POV) are not taken inside a list.

use serde::Deserialize;

use crate::client::{Call, Fresh, Transport, read};
use crate::trade::error::{self, Invalid, TradeError};
use crate::trade::{Order, OrderRef};
use crate::utils::{Dec, ListOrderStatus, ListStatusType, OrderType, Side, TimeInForce, lenient};

/// One leg: its type and its prices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leg {
    pub order_type: OrderType,
    pub price: Option<Dec>,
    pub stop_price: Option<Dec>,
    pub time_in_force: Option<TimeInForce>,
    pub client_id: Option<String>,
    /// Basis points, for a trailing leg.
    pub trailing_delta: Option<u32>,
    pub iceberg_qty: Option<Dec>,
    pub reduce_only: bool,
}

impl Leg {
    fn of(order_type: OrderType) -> Leg {
        Leg {
            order_type,
            price: None,
            stop_price: None,
            time_in_force: None,
            client_id: None,
            trailing_delta: None,
            iceberg_qty: None,
            reduce_only: false,
        }
    }

    /// A limit at `price`.
    #[must_use]
    pub fn limit(price: Dec) -> Leg {
        Leg { price: Some(price), time_in_force: Some(TimeInForce::Gtc), ..Leg::of(OrderType::Limit) }
    }

    /// A stop: a limit at `price` once `stop` is reached, or a market order with no price.
    #[must_use]
    pub fn stop(stop: Dec, price: Option<Dec>) -> Leg {
        match price {
            Some(price) => Leg {
                stop_price: Some(stop),
                price: Some(price),
                time_in_force: Some(TimeInForce::Gtc),
                ..Leg::of(OrderType::StopLimit)
            },
            None => Leg { stop_price: Some(stop), ..Leg::of(OrderType::StopMarket) },
        }
    }

    /// A take-profit: a limit at `price` once `stop` is reached, or a market order with no price.
    #[must_use]
    pub fn take_profit(stop: Dec, price: Option<Dec>) -> Leg {
        match price {
            Some(price) => Leg {
                stop_price: Some(stop),
                price: Some(price),
                time_in_force: Some(TimeInForce::Gtc),
                ..Leg::of(OrderType::TakeProfitLimit)
            },
            None => Leg { stop_price: Some(stop), ..Leg::of(OrderType::TakeProfitMarket) },
        }
    }

    #[must_use]
    pub const fn reduce_only(mut self) -> Leg {
        self.reduce_only = true;
        self
    }

    #[must_use]
    pub fn client_id(mut self, id: impl Into<String>) -> Leg {
        self.client_id = Some(id.into());
        self
    }

    /// Where it sits: its trigger, else its limit.
    fn level(&self) -> Option<Dec> {
        self.stop_price.or(self.price)
    }

    fn check(&self) -> Result<(), Invalid> {
        if let Some(price) = self.price {
            error::price("price", price)?;
        }
        if let Some(stop) = self.stop_price {
            error::price("stopPrice", stop)?;
        }
        if let Some(id) = &self.client_id {
            error::managed_id(id)?;
        }
        if self.trailing_delta.is_some_and(|bps| !(1..=9_999).contains(&bps)) {
            return Err(Invalid::Range("trailingDelta", "1 to 9,999 bps"));
        }
        if matches!(self.order_type, OrderType::Twap | OrderType::Vwap | OrderType::Pov) {
            return Err(Invalid::Unwanted("a schedule in a list"));
        }
        Ok(())
    }

    /// Its fields, each name behind `prefix` (`above` gives `aboveType`, `abovePrice`, ...).
    fn write(&self, mut call: Call, prefix: &str) -> Call {
        let name = |field: &str| format!("{prefix}{field}");
        call = call
            .field(name("Type"), self.order_type.as_str())
            .maybe_field(name("Price"), self.price.map(Dec::to_wire))
            .maybe_field(name("StopPrice"), self.stop_price.map(Dec::to_wire))
            .maybe_field(name("TimeInForce"), self.time_in_force.as_ref().map(TimeInForce::as_str))
            .maybe_field(name("ClientOrderId"), self.client_id.as_deref())
            .maybe_field(name("TrailingDelta"), self.trailing_delta)
            .maybe_field(name("IcebergQty"), self.iceberg_qty.map(Dec::to_wire));
        call.maybe_field(name("ReduceOnly"), self.reduce_only.then_some(true))
    }
}

/// A leg with its own side and quantity: an OTO's working and pending orders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLeg {
    pub side: Side,
    pub quantity: Dec,
    pub leg: Leg,
}

impl PendingLeg {
    fn write(&self, call: Call, prefix: &str) -> Result<Call, Invalid> {
        let quantity = error::quantity("quantity", self.quantity)?;
        self.leg.check()?;
        let call = call
            .field(format!("{prefix}Side"), self.side.as_str())
            .field(format!("{prefix}Quantity"), quantity.to_wire());
        Ok(self.leg.write(call, prefix))
    }
}

fn above_below(above: &Leg, below: &Leg) -> Result<(), Invalid> {
    above.check()?;
    below.check()?;
    match (above.level(), below.level()) {
        (Some(high), Some(low)) if high <= low => Err(Invalid::Range("above", "the upper leg sits above the lower")),
        _ => Ok(()),
    }
}

fn new_list(path: &str, symbol: &str, list_client_id: &str, account: Option<i64>) -> Result<Call, Invalid> {
    error::managed_id(list_client_id)?;
    Ok(Call::post(path)
        .field("symbol", crate::markets::pair(symbol))
        .field("listClientOrderId", list_client_id)
        .maybe_field("account", account))
}

/// One cancels the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oco {
    pub symbol: String,
    pub side: Side,
    pub quantity: Dec,
    pub list_client_id: String,
    pub above: Leg,
    pub below: Leg,
    pub account: Option<i64>,
}

impl Oco {
    /// `POST /api/v3/orderList/oco`.
    pub fn call(&self) -> Result<Call, Invalid> {
        above_below(&self.above, &self.below)?;
        let quantity = error::quantity("quantity", self.quantity)?;
        let call = new_list("/v3/orderList/oco", &self.symbol, &self.list_client_id, self.account)?
            .field("side", self.side.as_str())
            .field("quantity", quantity.to_wire());
        let call = self.below.write(self.above.write(call, "above"), "below");
        Ok(call.signed().fresh(Fresh::NONCE).places(2))
    }
}

/// One triggers the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oto {
    pub symbol: String,
    pub list_client_id: String,
    pub working: PendingLeg,
    pub pending: PendingLeg,
    pub account: Option<i64>,
}

impl Oto {
    /// `POST /api/v3/orderList/oto`.
    pub fn call(&self) -> Result<Call, Invalid> {
        let call = new_list("/v3/orderList/oto", &self.symbol, &self.list_client_id, self.account)?;
        let call = self.pending.write(self.working.write(call, "working")?, "pending")?;
        Ok(call.signed().fresh(Fresh::NONCE).places(2))
    }
}

/// An entry, then an OCO pair once it fills whole: a bracket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Otoco {
    pub symbol: String,
    pub list_client_id: String,
    pub working: PendingLeg,
    pub pending_side: Side,
    pub pending_quantity: Dec,
    pub above: Leg,
    pub below: Leg,
    pub account: Option<i64>,
}

impl Otoco {
    /// `POST /api/v3/orderList/otoco`.
    pub fn call(&self) -> Result<Call, Invalid> {
        above_below(&self.above, &self.below)?;
        let quantity = error::quantity("pendingQuantity", self.pending_quantity)?;
        let call = new_list("/v3/orderList/otoco", &self.symbol, &self.list_client_id, self.account)?;
        let call = self
            .working
            .write(call, "working")?
            .field("pendingSide", self.pending_side.as_str())
            .field("pendingQuantity", quantity.to_wire());
        let call = self.below.write(self.above.write(call, "pendingAbove"), "pendingBelow");
        Ok(call.signed().fresh(Fresh::NONCE).places(3))
    }
}

/// A linked list as the venue reports it. Read each leg's report to tell a fill from a cancel.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListAnswer {
    #[serde(default, deserialize_with = "lenient::int")]
    pub order_list_id: i64,
    #[serde(default, deserialize_with = "lenient::text")]
    pub list_client_order_id: String,
    /// `OCO`, `OTO` or `OTOCO`.
    #[serde(default, deserialize_with = "lenient::text")]
    pub contingency_type: String,
    #[serde(default)]
    pub list_status_type: Option<ListStatusType>,
    #[serde(default)]
    pub list_order_status: Option<ListOrderStatus>,
    #[serde(default)]
    pub transaction_time: u64,
    #[serde(default, deserialize_with = "lenient::text")]
    pub symbol: String,
    /// Each leg's ids.
    #[serde(default, deserialize_with = "lenient::list")]
    pub orders: Vec<serde_json::Value>,
    /// Each leg in full.
    #[serde(default, deserialize_with = "lenient::list")]
    pub order_reports: Vec<Order>,
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

/// Places an OCO pair.
pub fn place_oco_call(oco: &Oco) -> Result<Call, Invalid> {
    oco.call()
}

pub async fn place_oco(transport: &impl Transport, oco: &Oco) -> Result<ListAnswer, TradeError> {
    Ok(read(transport, oco.call()?).await?)
}

pub fn place_oto_call(oto: &Oto) -> Result<Call, Invalid> {
    oto.call()
}

pub async fn place_oto(transport: &impl Transport, oto: &Oto) -> Result<ListAnswer, TradeError> {
    Ok(read(transport, oto.call()?).await?)
}

pub fn place_otoco_call(otoco: &Otoco) -> Result<Call, Invalid> {
    otoco.call()
}

pub async fn place_otoco(transport: &impl Transport, otoco: &Otoco) -> Result<ListAnswer, TradeError> {
    Ok(read(transport, otoco.call()?).await?)
}

fn list_ref(call: Call, list: &OrderRef, client_field: &str) -> Result<Call, Invalid> {
    list.check()?;
    Ok(match list {
        OrderRef::Id(id) => call.field("orderListId", *id),
        OrderRef::Client(id) => call.field(client_field, id.as_str()),
    })
}

/// `GET /api/v3/orderList`: one list by its id or client id.
pub fn list_call(list: &OrderRef) -> Result<Call, Invalid> {
    list.check()?;
    let call = Call::get("/v3/orderList");
    let call = match list {
        OrderRef::Id(id) => call.query("orderListId", id),
        OrderRef::Client(id) => call.query("origClientOrderId", id),
    };
    Ok(call.signed().fresh(Fresh::NONCE))
}

/// One list as it now stands.
pub async fn list(transport: &impl Transport, which: &OrderRef) -> Result<ListAnswer, TradeError> {
    Ok(read(transport, list_call(which)?).await?)
}

/// `DELETE /api/v3/orderList`.
pub fn cancel_list_call(list: &OrderRef) -> Result<Call, Invalid> {
    let call = list_ref(Call::delete("/v3/orderList"), list, "listClientOrderId")?;
    Ok(call.signed().fresh(Fresh::NONCE).places(1))
}

/// Cancels a list, every leg of it.
pub async fn cancel_list(transport: &impl Transport, which: &OrderRef) -> Result<ListAnswer, TradeError> {
    Ok(read(transport, cancel_list_call(which)?).await?)
}

fn lists_call(path: &str, limit: Option<u32>, start_time: Option<u64>, end_time: Option<u64>) -> Result<Call, Invalid> {
    if limit.is_some_and(|limit| !(1..=1_000).contains(&limit)) {
        return Err(Invalid::Range("limit", "1 to 1,000"));
    }
    Ok(Call::get(path)
        .maybe_query("limit", limit)
        .maybe_query("startTime", start_time)
        .maybe_query("endTime", end_time)
        .signed()
        .fresh(Fresh::NONCE))
}

/// `GET /api/v3/openOrderList`.
pub fn open_lists_call(limit: Option<u32>) -> Result<Call, Invalid> {
    lists_call("/v3/openOrderList", limit, None, None)
}

/// The lists still working, up to `limit` (500 by default). Not paged: a list may be cut at the
/// limit.
pub async fn open_lists(transport: &impl Transport, limit: Option<u32>) -> Result<Vec<ListAnswer>, TradeError> {
    Ok(read(transport, open_lists_call(limit)?).await?)
}

/// `GET /api/v3/allOrderList`.
pub fn all_lists_call(limit: Option<u32>, start_time: Option<u64>, end_time: Option<u64>) -> Result<Call, Invalid> {
    lists_call("/v3/allOrderList", limit, start_time, end_time)
}

/// Lists finished ones too, between `start_time` and `end_time` (unix ms).
pub async fn all_lists(
    transport: &impl Transport,
    limit: Option<u32>,
    start_time: Option<u64>,
    end_time: Option<u64>,
) -> Result<Vec<ListAnswer>, TradeError> {
    Ok(read(transport, all_lists_call(limit, start_time, end_time)?).await?)
}
