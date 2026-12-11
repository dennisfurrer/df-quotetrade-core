// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What an account holds, read with its key or session.
//!
//! - [`summary`](mod@summary): equity, margin and the paper balances (`POST /api/v2/account`).
//! - [`positions`](mod@positions): every asset and position with its cost, mark and P&L
//!   (`POST /api/v2/positions`), the same record the private stream pushes as `ACCOUNT_UPDATE`.
//! - [`listen_key`](mod@listen_key): the key the private stream is opened with (`/api/v2/userDataStream`).

pub mod listen_key;
pub mod positions;
pub mod summary;

pub use listen_key::{
    KEEP_ALIVE_MS, LISTEN_KEY_LIFETIME_MS, LISTEN_KEY_MAX_AGE_MS, ListenKey, close_listen_key, close_listen_key_call,
    keep_alive, keep_alive_call, listen_key, listen_key_call,
};
pub use positions::{
    AccountUpdate, AssetRow, FUNDING_ASSETS, Holdings, Position, PositionRow, positions, positions_call,
    positions_get_call,
};
pub use summary::{AccountSummary, summary, summary_call};

#[cfg(test)]
#[path = "tests/account.rs"]
mod tests;
