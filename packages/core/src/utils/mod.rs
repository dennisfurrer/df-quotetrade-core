// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Helpers every Quote.Trade app needs: exact decimals, addresses, hex, the query encoding
//! signatures cover, nonces, time, the enums orders are described by, and the signing primitives
//! (HMAC for account calls, EIP-191 for the wallet sign-in).
pub mod address;
pub mod dec;
pub mod hex;
pub(crate) mod lenient;
pub mod nonce;
pub mod number;
pub mod order;
pub mod query;
pub mod sign;
pub mod time;

pub use address::{Address, BadAddress};
pub use dec::{BadDec, Dec, Round};
pub use hex::BadHex;
pub use nonce::Nonces;
pub use number::exact;
pub use order::{ApiState, ExecType, ListOrderStatus, ListStatusType, OrderStatus, OrderType, Side, TimeInForce};
pub use query::{encode_component, query};

#[cfg(test)]
#[path = "tests/nonce.rs"]
mod nonce_tests;
#[cfg(test)]
#[path = "tests/number.rs"]
mod number_tests;
#[cfg(test)]
#[path = "tests/order.rs"]
mod order_tests;
#[cfg(test)]
#[path = "tests/query.rs"]
mod query_tests;
