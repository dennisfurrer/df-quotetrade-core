// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The websockets without the socket: the frames sent and received, each connection's state, what
//! a feed hands back, and the latest quotes kept. Each piece is sans-IO and stands alone: an app
//! that runs its own socket sends [`request`] frames, reads with [`decode`] and keeps quotes with
//! [`Quotes`]; the native and browser feeds (`client::native::Feed`, `client::web::Feed`) carry a
//! [`Session`] over a socket for an app that does not.
//!
//! Two sockets:
//!
//! - **liquidity** (`/ws/liquidity`, public): each subscribed symbol's quotes by size, the whole
//!   cumulative ladder in every frame ([`Quote`]).
//! - **account** (`/ws/listenKey`): one listen key's positions (`ACCOUNT_UPDATE`), orders and fills
//!   (`ORDER_TRADE_UPDATE`) and risk (`RISK_UPDATE`); and the signed method queries
//!   (`order.status`, `allOrders`, ...), each answered by its id ([`request::method`]).
//!
//! - [`market`], [`account`]: what each stream sends.
//! - [`frame`]: received frames read into [`Frame`]s.
//! - [`request`]: subscribe and unsubscribe, and signed method requests.
//! - [`session`]: one connection's state: what is wanted, the rate of frames, the reconnect, the
//!   silence, the 24 hours.
//! - [`feed`]: what a feed hands back.
//! - [`store`]: the latest quotes, a symbol each.

pub mod account;
pub mod feed;
pub mod frame;
pub mod market;
pub mod request;
pub mod session;
pub mod store;

pub use account::{OrderReport, OrderUpdate, RiskUpdate};
pub use feed::{Event, FeedError};
pub use frame::{BadFrame, Frame, Reply, ReplyError, decode};
pub use market::Quote;
pub use request::{method, methods, subscribe_account, subscribe_symbol, unsubscribe_account, unsubscribe_symbol};
pub use session::{Limits, Refused, Retry, Session, Socket, Tick, Timing};
pub use store::Quotes;

#[cfg(test)]
#[path = "tests/live.rs"]
mod tests;
