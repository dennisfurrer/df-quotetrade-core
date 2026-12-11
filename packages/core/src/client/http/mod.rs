// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! HTTP to Quote.Trade's REST API: the [`Http`] wire, the [`Transport`] every read and send goes
//! through, the venue's refusals, and the rate limit.

mod api;
pub mod calls;
pub mod limit;
pub mod wire;

pub(crate) use api::Api;
pub use calls::{ApiError, Call, Fresh, Transport, codes, decode, read};
pub use limit::{DEFAULT_ORDERS_PER_MINUTE, Spent};
pub use wire::{Http, Method, OFFLINE, Request, Response, TransportError};
