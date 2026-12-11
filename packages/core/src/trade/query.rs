// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Orders already placed, read by their ids (`GET /api/v2/order`) or listed on a symbol
//! (`GET /api/v2/allOrders`). Both are signed over the encoded query with a timestamp, which the
//! venue checks against its receive window.
//!
//! Each order's latest known state, not a promise it will fill. An unknown native order is
//! refused with `-2013` ([`crate::client::ApiError::is_not_found`]). A list is sorted by
//! ascending id; `from_id` pages forward from an id.

use crate::client::{ApiError, Call, Fresh, Transport, read};
use crate::trade::Order;
use crate::trade::error::Invalid;

/// An order named by the venue's id, or by the client id it was placed with.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OrderRef {
    Id(i64),
    Client(String),
}

impl From<i64> for OrderRef {
    fn from(id: i64) -> Self {
        OrderRef::Id(id)
    }
}

impl From<&str> for OrderRef {
    fn from(id: &str) -> Self {
        OrderRef::Client(id.to_owned())
    }
}

impl OrderRef {
    /// The field it is sent as: `orderId` or `origClientOrderId`.
    #[must_use]
    pub fn field(&self) -> (&'static str, serde_json::Value) {
        match self {
            OrderRef::Id(id) => ("orderId", (*id).into()),
            OrderRef::Client(id) => ("origClientOrderId", id.as_str().into()),
        }
    }

    pub(crate) fn check(&self) -> Result<(), Invalid> {
        match self {
            OrderRef::Client(id) if id.is_empty() || id.len() > crate::trade::QUERY_ID_MAX => {
                Err(Invalid::ClientId(id.clone(), "1 to 64 characters"))
            }
            _ => Ok(()),
        }
    }

    fn query_value(&self) -> String {
        match self.field().1 {
            serde_json::Value::String(text) => text,
            other => other.to_string(),
        }
    }
}

/// `GET /api/v2/order`.
pub fn order_call(symbol: &str, order: &OrderRef) -> Result<Call, Invalid> {
    order.check()?;
    let (key, _) = order.field();
    Ok(Call::get("/v2/order").query("symbol", symbol).query(key, order.query_value()).signed().fresh(Fresh::TIMESTAMP))
}

/// One order as it now stands. `symbol` is the pair (`BTC/USD`), as the listing's catalog writes
/// it.
pub async fn order(
    transport: &impl Transport,
    symbol: &str,
    which: &OrderRef,
) -> Result<Order, crate::trade::TradeError> {
    Ok(read(transport, order_call(symbol, which)?).await?)
}

/// What [`all_orders`] asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllOrders {
    pub symbol: String,
    /// 1 to 1,000; the venue's default is 500.
    pub limit: Option<u32>,
    /// From this id up, ascending; the newest page when `None`.
    pub from_id: Option<i64>,
    /// Updated at or after, unix ms.
    pub start_time: Option<u64>,
    /// Updated at or before, unix ms.
    pub end_time: Option<u64>,
    /// Only orders with this client id.
    pub client_id: Option<String>,
}

/// `GET /api/v2/allOrders`.
pub fn all_orders_call(query: &AllOrders) -> Result<Call, Invalid> {
    if query.limit.is_some_and(|limit| !(1..=1_000).contains(&limit)) {
        return Err(Invalid::Range("limit", "1 to 1,000"));
    }
    Ok(Call::get("/v2/allOrders")
        .query("symbol", &query.symbol)
        .maybe_query("limit", query.limit)
        .maybe_query("orderId", query.from_id)
        .maybe_query("startTime", query.start_time)
        .maybe_query("endTime", query.end_time)
        .maybe_query("origClientOrderId", query.client_id.as_ref())
        .signed()
        .fresh(Fresh::TIMESTAMP))
}

/// The account's orders on a symbol, each its latest state, ascending by id.
pub async fn all_orders(transport: &impl Transport, query: &AllOrders) -> Result<Vec<Order>, crate::trade::TradeError> {
    let read: Result<Vec<Order>, ApiError> = read(transport, all_orders_call(query)?).await;
    Ok(read?)
}
