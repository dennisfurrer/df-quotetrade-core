// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The listen key the private stream is opened with (`/api/v2/userDataStream`): made with
//! `POST {}`, kept alive with `PUT`, closed with `DELETE`, each signed over its body and none
//! timestamped. It needs a key with READ permission (a session's token is refused here).
//!
//! The key lasts an hour unless renewed, and a subscription with a key made 24 hours ago is
//! refused even if it was renewed: make a new one and reconnect before then. One user has one key
//! at a time: a new one ends the old one's subscriptions. Treat it as a credential: never log it.

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::time::{DAY_MS, HOUR_MS, MINUTE_MS};

/// How long a key lasts without a keepalive: the venue's default.
pub const LISTEN_KEY_LIFETIME_MS: u64 = HOUR_MS;

/// How often to keep a key alive: half its life, leaving room for one keepalive that fails.
pub const KEEP_ALIVE_MS: u64 = 30 * MINUTE_MS;

/// How old a key may be when it subscribes, renewed or not.
pub const LISTEN_KEY_MAX_AGE_MS: u64 = DAY_MS;

/// A listen key and the account it streams. Never printed but for its account.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenKey {
    pub user_id: i64,
    pub listen_key: String,
}

impl std::fmt::Debug for ListenKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListenKey").field("user_id", &self.user_id).finish_non_exhaustive()
    }
}

/// `POST /api/v2/userDataStream`.
#[must_use]
pub fn listen_key_call() -> Call {
    Call::post("/v2/userDataStream").signed()
}

/// A new listen key, in place of any before it.
pub async fn listen_key(transport: &impl Transport) -> Result<ListenKey, ApiError> {
    read(transport, listen_key_call()).await
}

/// `PUT /api/v2/userDataStream`.
#[must_use]
pub fn keep_alive_call(listen_key: &str) -> Call {
    Call::put("/v2/userDataStream").field("listenKey", listen_key).signed()
}

/// Keeps `listen_key` alive for another hour. An expired key cannot be renewed.
pub async fn keep_alive(transport: &impl Transport, listen_key: &str) -> Result<ListenKey, ApiError> {
    read(transport, keep_alive_call(listen_key)).await
}

/// `DELETE /api/v2/userDataStream`.
#[must_use]
pub fn close_listen_key_call(listen_key: &str) -> Call {
    Call::delete("/v2/userDataStream").field("listenKey", listen_key).signed()
}

/// Revokes `listen_key`. A socket already open on it is not promised to close: close it too.
pub async fn close_listen_key(transport: &impl Transport, listen_key: &str) -> Result<(), ApiError> {
    read::<serde_json::Value>(transport, close_listen_key_call(listen_key)).await.map(|_| ())
}
