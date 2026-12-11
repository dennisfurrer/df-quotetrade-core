// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What is sent on the sockets: subscribing a symbol's quotes, following an account by its listen
//! key, and the signed method requests on the account socket.
//!
//! A method request is `{"id":..,"method":..,"params":{..}}` with flat, scalar params: the key in
//! `apiKey`, a `timestamp`, an optional `recvWindow`, and the business fields. The signature is
//! over every param but itself, sorted by name and joined as `key=value` with `&`, values as
//! written (decimal strings kept, booleans in lower case). It differs from the REST signature.

use serde_json::Value;

use crate::client::{Credentials, TransportError};

/// The methods the account socket answers.
pub mod methods {
    /// One order by its ids.
    pub const ORDER_STATUS: &str = "order.status";
    /// The account's orders on a symbol.
    pub const ALL_ORDERS: &str = "allOrders";
    /// Places one order, regular or managed.
    pub const ORDER_PLACE: &str = "order.place";
    pub const ORDER_LIST_PLACE_OCO: &str = "orderList.place.oco";
    pub const ORDER_LIST_PLACE_OTO: &str = "orderList.place.oto";
    pub const ORDER_LIST_PLACE_OTOCO: &str = "orderList.place.otoco";
    pub const ORDER_LIST_STATUS: &str = "orderList.status";
    pub const ORDER_LIST_CANCEL: &str = "orderList.cancel";
    pub const OPEN_ORDER_LISTS_STATUS: &str = "openOrderLists.status";
    pub const ALL_ORDER_LISTS: &str = "allOrderLists";
    /// A page of managed parents.
    pub const OPEN_ORDERS_STATUS: &str = "openOrders.status";
    /// Cancels every managed parent.
    pub const OPEN_ORDERS_CANCEL_ALL: &str = "openOrders.cancelAll";
}

/// Subscribes `symbol`'s quotes on the liquidity socket.
#[must_use]
pub fn subscribe_symbol(symbol: &str) -> String {
    serde_json::json!({ "symbol": symbol, "unsubscribe": 0 }).to_string()
}

#[must_use]
pub fn unsubscribe_symbol(symbol: &str) -> String {
    serde_json::json!({ "symbol": symbol, "unsubscribe": 1 }).to_string()
}

fn account_frame(listen_key: &str, account: Option<i64>, unsubscribe: u8) -> String {
    let mut frame = serde_json::Map::new();
    if let Some(account) = account {
        frame.insert("account".to_owned(), account.into());
    }
    frame.insert("unsubscribe".to_owned(), unsubscribe.into());
    frame.insert("listenKey".to_owned(), listen_key.into());
    Value::Object(frame).to_string()
}

/// Follows an account by its listen key on the account socket; `account` is the key's `userId`
/// (the key's owner when `None`).
#[must_use]
pub fn subscribe_account(listen_key: &str, account: Option<i64>) -> String {
    account_frame(listen_key, account, 0)
}

#[must_use]
pub fn unsubscribe_account(listen_key: &str, account: Option<i64>) -> String {
    account_frame(listen_key, account, 1)
}

/// A param's text as it is signed: a string as it is, a number or a flag as JSON writes it.
fn signed_text(key: &str, value: &Value) -> Result<String, TransportError> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        Value::Bool(flag) => Ok(flag.to_string()),
        _ => Err(TransportError::Unsigned(format!("param `{key}` is not a scalar"))),
    }
}

/// A signed method request: `params` with the key, `now_ms` and `recv_window_ms` added, signed by
/// `key`. `id` comes back on the reply.
pub fn method(
    id: &str,
    name: &str,
    params: &[(&str, Value)],
    key: &impl Credentials,
    now_ms: u64,
    recv_window_ms: Option<u32>,
) -> Result<String, TransportError> {
    let api_key = key.api_key().ok_or_else(|| TransportError::NoKey(name.to_owned()))?;
    let mut all: Vec<(String, Value)> = params.iter().map(|(key, value)| ((*key).to_owned(), value.clone())).collect();
    all.push(("apiKey".to_owned(), api_key.into()));
    all.push(("timestamp".to_owned(), now_ms.into()));
    if let Some(window) = recv_window_ms {
        all.push(("recvWindow".to_owned(), window.into()));
    }
    all.retain(|(name, _)| name != "signature");
    let mut sorted: Vec<(&str, String)> = all
        .iter()
        .map(|(name, value)| Ok((name.as_str(), signed_text(name, value)?)))
        .collect::<Result<_, TransportError>>()?;
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let payload = sorted.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("&");
    let signature = key.sign(payload.as_bytes())?;
    let mut object = serde_json::Map::new();
    for (name, value) in all {
        object.insert(name, value);
    }
    object.insert("signature".to_owned(), signature.into());
    Ok(serde_json::json!({ "id": id, "method": name, "params": Value::Object(object) }).to_string())
}
