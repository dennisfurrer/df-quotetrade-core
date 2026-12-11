// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Time as the venue counts it: unix milliseconds for every timestamp and nonce.

pub const SECOND_MS: u64 = 1_000;
pub const MINUTE_MS: u64 = 60 * SECOND_MS;
pub const HOUR_MS: u64 = 60 * MINUTE_MS;
pub const DAY_MS: u64 = 24 * HOUR_MS;

/// The receive window a timestamped call carries unless the client sets another: the venue's
/// default.
pub const DEFAULT_RECV_WINDOW_MS: u32 = 5_000;

/// The widest receive window the venue takes.
pub const MAX_RECV_WINDOW_MS: u32 = 60_000;

/// A timestamp this far ahead of the venue's clock is refused.
pub const AHEAD_LIMIT_MS: u64 = SECOND_MS;
