// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Orders. Every order executes against the venue's private liquidity: nothing rests on a public
//! book.
//!
//! - [`order`](mod@order): regular orders (`POST /api/v2/order`, or the legacy `POST /api/order`):
//!   market, market aggressive (fill or kill within 0.5% of the quote), and limit (a price the
//!   fill must meet, or none for the server's price). An answer of `NEW` with nothing executed is not a fill: reconcile by its ids.
//! - [`query`]: one order by id or client id (`GET /api/v2/order`), and the account's orders on a
//!   symbol (`GET /api/v2/allOrders`).
//! - [`cancel`](mod@cancel): one order (`DELETE /api/v2/order`).
//! - [`managed`]: API-managed parents (`POST /api/v2/order` with `apiManaged`): persistent limits,
//!   stops, take-profits, trailing stops, icebergs, TWAP, VWAP and POV, which the API holds and
//!   executes as children; their pages (`GET /api/v3/openOrders`) and cancel-all.
//! - [`lists`]: linked orders, OCO, OTO and OTOCO (`/api/v3/orderList`).
//! - [`error`]: what is refused before anything is sent.
//!
//! Sizes are base-asset quantities with at most six places, prices USD with at most eight, both
//! sent as decimal strings. A managed order's opening notional must be at least $15. After a
//! timeout or a 5xx, the docs say to reconcile by the client id before sending again: a client id
//! is kept for each logical order.

pub mod cancel;
pub mod error;
pub mod lists;
pub mod managed;
pub mod order;
pub mod query;

pub use cancel::{cancel, cancel_call};
pub use error::{Invalid, TradeError};
pub use lists::{
    Leg, ListAnswer, Oco, Oto, Otoco, PendingLeg, all_lists, all_lists_call, cancel_list, cancel_list_call, list,
    list_call, open_lists, open_lists_call, place_oco, place_oco_call, place_oto, place_oto_call, place_otoco,
    place_otoco_call,
};
pub use managed::{
    CancelAllAnswer, Managed, ManagedPage, Schedule, Trailing, cancel_all_managed, cancel_all_managed_call,
    managed_orders, managed_orders_call, place_managed, place_managed_call,
};
pub use order::{Execution, NewOrder, Order, place, place_call};
pub use query::{AllOrders, OrderRef, all_orders, all_orders_call, order, order_call};

use crate::utils::Dec;

/// The most places a quantity carries: the order parser's.
pub const QUANTITY_PLACES: u32 = 6;

/// The most places a price carries.
pub const PRICE_PLACES: u32 = 8;

/// The smallest opening notional of a managed order, in USD. Reduce-only orders are exempt.
pub const MIN_NOTIONAL_USD: Dec = Dec::lit::<0>(15);

/// The strategy a regular market order may name (`targetStrategy`): the engine's routing.
pub const STRATEGY_MARKET_ROUTING: u32 = 204;

/// A price-capped TWAP (`LIMIT` with this `targetStrategy`).
pub const STRATEGY_TWAP: u32 = 180;

/// A price-capped VWAP.
pub const STRATEGY_VWAP: u32 = 1_000_002;

/// A price-capped POV.
pub const STRATEGY_POV: u32 = 1_000_004;

/// What the client id of a managed order or a list may hold: 1 to 36 letters, digits, `_`, `.`
/// or `-`. The `aqc-` prefix is the venue's, for children.
pub const MANAGED_ID_MAX: usize = 36;

/// The longest client id a query takes.
pub const QUERY_ID_MAX: usize = 64;

#[cfg(test)]
#[path = "tests/trade.rs"]
mod tests;
