// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Received frames read into [`Frame`]s: quotes, the private stream's events, acknowledgements, a
//! method's reply, or a refusal. A frame this crate does not know is kept as [`Frame::Other`].

use serde_json::Value;

use crate::account::AccountUpdate;
use crate::live::account::{OrderUpdate, RiskUpdate};
use crate::live::market::Quote;

/// One frame from either socket.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    /// A symbol's quotes (liquidity socket).
    Quote(Quote),
    /// A symbol subscription took (`{"status":"subscribed"}`), or was dropped.
    Subscribed {
        subscribed: bool,
    },
    /// The account stream took the listen key, or dropped it. The key itself is not kept.
    Account {
        user_id: i64,
        subscribed: bool,
    },
    /// Positions and balances.
    AccountUpdate(AccountUpdate),
    /// An order's execution.
    OrderUpdate(Box<OrderUpdate>),
    Risk(Box<RiskUpdate>),
    /// A signed method's answer, by the id it was sent with.
    Reply(Reply),
    /// The venue refused what was sent.
    Refusal {
        message: String,
    },
    /// Anything else, kept as it came.
    Other(Value),
}

/// A method's answer: `{"id":..,"status":200,"result":..}`, or an error.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub id: String,
    pub status: i64,
    pub result: Value,
    pub error: Option<ReplyError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyError {
    pub code: Option<i64>,
    pub message: String,
}

/// A frame that did not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a frame did not read ({why}): {excerpt}")]
pub struct BadFrame {
    pub why: String,
    /// Its first 200 characters.
    pub excerpt: String,
}

fn bad(text: &str, why: impl ToString) -> BadFrame {
    BadFrame { why: why.to_string(), excerpt: text.chars().take(200).collect() }
}

/// Reads one text frame.
pub fn decode(text: &str) -> Result<Frame, BadFrame> {
    let value: Value = serde_json::from_str(text).map_err(|error| bad(text, error))?;
    let Value::Object(object) = &value else { return Ok(Frame::Other(value)) };
    let typed = |frame: Result<Frame, serde_json::Error>| frame.map_err(|error| bad(text, error));
    if object.contains_key("s") && (object.contains_key("bids") || object.contains_key("asks")) {
        return typed(serde_json::from_value(value).map(Frame::Quote));
    }
    match object.get("e").and_then(Value::as_str) {
        Some("ACCOUNT_UPDATE") => return typed(serde_json::from_value(value).map(Frame::AccountUpdate)),
        Some("ORDER_TRADE_UPDATE") => {
            return typed(serde_json::from_value(value).map(|update| Frame::OrderUpdate(Box::new(update))));
        }
        Some("RISK_UPDATE") => return typed(serde_json::from_value(value).map(|risk| Frame::Risk(Box::new(risk)))),
        _ => {}
    }
    if let Some(id) = object.get("id") {
        let id = match id {
            Value::String(id) => id.clone(),
            other => other.to_string(),
        };
        let error = object.get("error").map(|error| ReplyError {
            code: error.get("code").and_then(Value::as_i64),
            message: error
                .get("msg")
                .or_else(|| error.get("message"))
                .and_then(Value::as_str)
                .map_or_else(|| error.to_string(), str::to_owned),
        });
        let status = object.get("status").and_then(Value::as_i64).unwrap_or(0);
        let result = object.get("result").cloned().unwrap_or(Value::Null);
        return Ok(Frame::Reply(Reply { id, status, result, error }));
    }
    if object.contains_key("listenKey") {
        let user_id = object.get("userId").and_then(Value::as_i64).unwrap_or(0);
        let subscribed = object.get("unsubscribe").and_then(Value::as_i64).unwrap_or(0) == 0;
        return Ok(Frame::Account { user_id, subscribed });
    }
    match object.get("status").and_then(Value::as_str) {
        Some("subscribed") => return Ok(Frame::Subscribed { subscribed: true }),
        Some("unsubscribed") => return Ok(Frame::Subscribed { subscribed: false }),
        _ => {}
    }
    if let Some(message) =
        object.get("error").and_then(Value::as_str).or_else(|| object.get("msg").and_then(Value::as_str))
    {
        return Ok(Frame::Refusal { message: message.to_owned() });
    }
    Ok(Frame::Other(value))
}
