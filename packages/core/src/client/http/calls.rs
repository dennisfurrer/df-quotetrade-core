// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The [`Transport`] every read and send goes through, the [`Call`] it carries (a path under the
//! REST root, its query and its JSON body in order, whether it is signed and which fresh values
//! the client adds), and reading the venue's answer: the value asked for, or its refusal.
//!
//! The venue refuses in several shapes, often inside an HTTP 200:
//!
//! - `{"error":"Invalid symbol."}`: the regular API's business refusals;
//! - `{"code":-2013,"msg":"Order does not exist"}`: the Binance-style V2 queries;
//! - `{"status":429,"error":{"code":-1003,"msg":..},"retryAfterMillis":..}`: the prompt API;
//! - `{"status":"error",..}`: a listen key's lifecycle.
//!
//! Each reads as [`ApiError::Refused`]. An empty HTTP 200 is not an answer: the docs say it means
//! the route did not reach the handler.

use std::future::Future;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::client::http::wire::{Method, TransportError};

/// The values the client adds to a call before it signs it, each fresh: the time (`timestamp`),
/// a rising `nonce`, and the receive window (`recvWindow`). In the query for a GET, in the body
/// otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Fresh {
    pub timestamp: bool,
    pub nonce: bool,
    pub recv_window: bool,
}

impl Fresh {
    pub const NONE: Fresh = Fresh { timestamp: false, nonce: false, recv_window: false };
    /// What a V2 order query, a prompt read and a timestamped body carry.
    pub const TIMESTAMP: Fresh = Fresh { timestamp: true, nonce: false, recv_window: true };
    /// What a V3 advanced-order call carries.
    pub const NONCE: Fresh = Fresh { timestamp: false, nonce: true, recv_window: false };
    /// What an order carries: the docs ask a timestamp of a V2 order and a nonce of a managed one.
    pub const BOTH: Fresh = Fresh { timestamp: true, nonce: true, recv_window: false };
}

/// One request to the venue: its method, its path under the REST root (`/v2/order`), its query
/// and its JSON body in order, whether it is signed, and what is added fresh.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub method: Method,
    pub path: String,
    pub query: Vec<(String, String)>,
    /// A JSON object's fields in order; `None` sends no body.
    pub body: Option<Vec<(String, Value)>>,
    /// An account call: the client adds the key and the signature over the raw query and the body.
    pub signed: bool,
    pub fresh: Fresh,
    /// It places, changes or cancels this many orders: it counts against the order limit.
    pub orders: u32,
}

impl Call {
    #[must_use]
    pub fn new(method: Method, path: impl Into<String>) -> Call {
        Call { method, path: path.into(), query: Vec::new(), body: None, signed: false, fresh: Fresh::NONE, orders: 0 }
    }

    #[must_use]
    pub fn get(path: impl Into<String>) -> Call {
        Call::new(Method::Get, path)
    }

    /// A POST with a body, `{}` until a field is added.
    #[must_use]
    pub fn post(path: impl Into<String>) -> Call {
        Call::new(Method::Post, path).empty_body()
    }

    /// A PUT with a body, `{}` until a field is added.
    #[must_use]
    pub fn put(path: impl Into<String>) -> Call {
        Call::new(Method::Put, path).empty_body()
    }

    /// A DELETE with a body, `{}` until a field is added: the venue's cancels take JSON.
    #[must_use]
    pub fn delete(path: impl Into<String>) -> Call {
        Call::new(Method::Delete, path).empty_body()
    }

    /// One more query parameter.
    #[must_use]
    pub fn query(mut self, key: impl Into<String>, value: impl ToString) -> Call {
        self.query.push((key.into(), value.to_string()));
        self
    }

    /// One more query parameter when there is a value.
    #[must_use]
    pub fn maybe_query(self, key: impl Into<String>, value: Option<impl ToString>) -> Call {
        match value {
            Some(value) => self.query(key, value),
            None => self,
        }
    }

    /// A body, `{}` until a field is added.
    #[must_use]
    pub fn empty_body(mut self) -> Call {
        self.body.get_or_insert_with(Vec::new);
        self
    }

    /// One more body field. A field already there is replaced in place.
    #[must_use]
    pub fn field(mut self, key: impl Into<String>, value: impl Into<Value>) -> Call {
        self.set(key, value);
        self
    }

    /// One more body field when there is a value.
    #[must_use]
    pub fn maybe_field<V: Into<Value>>(self, key: impl Into<String>, value: Option<V>) -> Call {
        match value {
            Some(value) => self.field(key, value),
            None => self,
        }
    }

    /// Sets a body field, in place when it is there, else at the end.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Value>) {
        let (key, value) = (key.into(), value.into());
        let body = self.body.get_or_insert_with(Vec::new);
        match body.iter_mut().find(|(name, _)| *name == key) {
            Some((_, slot)) => *slot = value,
            None => body.push((key, value)),
        }
    }

    /// Signed with the client's key.
    #[must_use]
    pub const fn signed(mut self) -> Call {
        self.signed = true;
        self
    }

    /// With these values added fresh by the client.
    #[must_use]
    pub const fn fresh(mut self, fresh: Fresh) -> Call {
        self.fresh = fresh;
        self
    }

    /// It places, changes or cancels `count` orders.
    #[must_use]
    pub const fn places(mut self, count: u32) -> Call {
        self.orders = count;
        self
    }

    /// The value given for `key`, in the query or the body (a JSON string without its quotes).
    #[must_use]
    pub fn value(&self, key: &str) -> Option<String> {
        if let Some((_, value)) = self.query.iter().find(|(name, _)| name == key) {
            return Some(value.clone());
        }
        let (_, value) = self.body.as_ref()?.iter().find(|(name, _)| name == key)?;
        Some(match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    }

    /// The encoded query, as sent and as signed.
    #[must_use]
    pub fn query_text(&self) -> String {
        crate::utils::query(&self.query)
    }

    /// The minified JSON body, as sent and as signed; `None` when there is no body.
    #[must_use]
    pub fn body_text(&self) -> Option<String> {
        let body = self.body.as_ref()?;
        let mut out = String::from("{");
        for (at, (key, value)) in body.iter().enumerate() {
            if at > 0 {
                out.push(',');
            }
            out.push_str(&Value::String(key.clone()).to_string());
            out.push(':');
            out.push_str(&value.to_string());
        }
        out.push('}');
        Some(out)
    }

    /// The bytes the signature covers: the raw query, then the exact body, nothing between.
    #[must_use]
    pub fn payload(&self) -> String {
        let mut payload = self.query_text();
        if let Some(body) = self.body_text() {
            payload.push_str(&body);
        }
        payload
    }
}

/// Sends a [`Call`] and returns the answer's text, whatever it says. [`crate::client::Client`]
/// implements it behind the rate limit, signing what is signed. No `Send` bound, since the
/// browser is single-threaded.
pub trait Transport {
    fn call(&self, call: Call) -> impl Future<Output = Result<String, TransportError>>;
}

/// Why a read or a send came to nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("the venue's answer on {path} could not be read: {detail}")]
    Unreadable { path: String, detail: String },
    /// The venue's own refusal: its code when it gave one, its message as it came.
    #[error("refused{}: {message}", code.map(|code| format!(" ({code})")).unwrap_or_default())]
    Refused { code: Option<i64>, message: String },
}

/// Codes worth telling apart. The venue gives few; most refusals are a message alone.
pub mod codes {
    pub const UNAUTHORIZED: i64 = -1002;
    /// Too many requests: the prompt API's rate limit.
    pub const TOO_MANY_REQUESTS: i64 = -1003;
    pub const INVALID_SIGNATURE: i64 = -1022;
    /// A prompt handler failure, with the reason in the message.
    pub const REJECTED: i64 = -2010;
    /// No native order with that id.
    pub const NO_SUCH_ORDER: i64 = -2013;
    pub const REJECTED_KEY: i64 = -2015;
}

impl ApiError {
    /// The venue's code, when it gave one.
    #[must_use]
    pub const fn code(&self) -> Option<i64> {
        match self {
            ApiError::Refused { code, .. } => *code,
            _ => None,
        }
    }

    /// The venue's message, lower case, when it refused.
    fn says(&self, words: &[&str]) -> bool {
        match self {
            ApiError::Refused { message, .. } => {
                let message = message.to_ascii_lowercase();
                words.iter().any(|word| message.contains(word))
            }
            _ => false,
        }
    }

    /// Refused for the rate limit, here or by the venue: wait and ask again.
    #[must_use]
    pub fn is_rate_limited(&self) -> bool {
        matches!(self, ApiError::Transport(TransportError::RateLimited { .. }))
            || self.code() == Some(codes::TOO_MANY_REQUESTS)
            || self.says(&["rate limit"])
    }

    /// The key or the session is wrong, gone, or lacks the permission: sign in again, or use
    /// another key.
    #[must_use]
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, ApiError::Transport(TransportError::NoKey(_) | TransportError::Unsigned(_)))
            || matches!(self, ApiError::Transport(TransportError::Status { status: 401, .. }))
            || matches!(self.code(), Some(codes::UNAUTHORIZED | codes::INVALID_SIGNATURE | codes::REJECTED_KEY))
            || self.says(&[
                "signature",
                "requestuser not found",
                "invalid user for request",
                "api key",
                "apikey",
                "not authorized",
                "unauthorized",
            ])
    }

    /// Refused for want of balance or margin.
    #[must_use]
    pub fn is_insufficient(&self) -> bool {
        self.says(&["insufficient", "buying power", "not enough"])
    }

    /// No such order, symbol or record.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        self.code() == Some(codes::NO_SUCH_ORDER)
            || self.says(&["invalid symbol", "symbol not found", "does not exist", "not found"])
    }

    /// An immediate order the venue could not fill as asked: its price too far from the quote, or
    /// no quote for its size. Nothing was done.
    #[must_use]
    pub fn is_unfilled(&self) -> bool {
        self.says(&["too far from market", "unable to price", "no liquidity", "price too low", "price too high"])
    }

    /// Managed and resting orders need the account owner's data-sharing consent, given in the
    /// venue's own app.
    #[must_use]
    pub fn needs_consent(&self) -> bool {
        self.says(&["enabledatasharing", "data sharing", "data-sharing", "consent"])
    }

    /// Paper orders fill at once and cannot be canceled.
    #[must_use]
    pub fn is_paper_cancel(&self) -> bool {
        self.says(&["cannot be canceled"])
    }

    /// Whether what this answered may have been done: no answer, an unreadable one, or a 5xx.
    /// The docs: reconcile by the order's ids before sending anything again. A refusal or a rate
    /// limit was turned away before it counted.
    #[must_use]
    pub const fn may_have_landed(&self) -> bool {
        match self {
            ApiError::Transport(TransportError::Unreachable(_)) | ApiError::Unreadable { .. } => true,
            ApiError::Transport(TransportError::Status { status, .. }) => *status >= 500,
            ApiError::Transport(_) | ApiError::Refused { .. } => false,
        }
    }
}

/// One read or send, not retried: the caller decides.
pub async fn read<R: DeserializeOwned>(transport: &impl Transport, call: Call) -> Result<R, ApiError> {
    let path = call.path.clone();
    match transport.call(call).await {
        Ok(text) => decode(&path, &text),
        Err(TransportError::Status { status, body }) => match refusal(&body) {
            Some(refused) if status < 500 => Err(refused),
            _ => Err(ApiError::Transport(TransportError::Status { status, body })),
        },
        Err(error) => Err(ApiError::Transport(error)),
    }
}

/// An answer's text read as `R`, or the venue's refusal.
pub fn decode<R: DeserializeOwned>(path: &str, text: &str) -> Result<R, ApiError> {
    if text.trim().is_empty() {
        return Err(ApiError::Unreadable {
            path: path.to_owned(),
            detail: "an empty answer: the route did not reach its handler".to_owned(),
        });
    }
    if let Some(refused) = refusal(text) {
        return Err(refused);
    }
    serde_json::from_str(text)
        .map_err(|error| ApiError::Unreadable { path: path.to_owned(), detail: unreadable(&error, text) })
}

/// The refusal an answer carries, if it is one.
pub(crate) fn refusal(text: &str) -> Option<ApiError> {
    if !text.trim_start().starts_with('{') {
        return None;
    }
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(text) else { return None };
    let words = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
    let code = |value: Option<&Value>| match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    match object.get("error") {
        Some(Value::String(message)) => return Some(ApiError::Refused { code: None, message: message.clone() }),
        Some(Value::Object(error)) => {
            let message = words(error.get("msg")).or_else(|| words(error.get("message"))).unwrap_or_default();
            return Some(ApiError::Refused { code: code(error.get("code")), message });
        }
        _ => {}
    }
    if let Some(found) = code(object.get("code"))
        && found < 0
    {
        let message = words(object.get("msg")).or_else(|| words(object.get("message"))).unwrap_or_default();
        return Some(ApiError::Refused { code: Some(found), message });
    }
    if object.get("status").and_then(Value::as_str) == Some("error") {
        let message =
            words(object.get("msg")).or_else(|| words(object.get("message"))).unwrap_or_else(|| "refused".to_owned());
        return Some(ApiError::Refused { code: None, message });
    }
    None
}

pub(crate) fn unreadable(error: &serde_json::Error, text: &str) -> String {
    let shown: String = text.chars().take(300).collect();
    format!("{error} in {shown}")
}

#[cfg(test)]
#[path = "tests/calls.rs"]
mod tests;
