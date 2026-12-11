// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Quote.Trade SDK for Rust: Quote.Trade's dark-pool perps API.
//!
//! - [`client`]: the [`Client`], the REST API over HTTP, signing, rate limits, the hosts, and the
//!   native and browser wires.
//! - [`markets`]: what is listed and what it quotes.
//! - [`session`]: the wallet sign-in, which gives a session that signs like an API key.
//! - [`account`]: what an account holds, and the listen key its stream opens with.
//! - [`trade`]: regular orders, managed orders and linked lists.
//! - [`transfer`]: deposits, withdrawals and staking.
//! - [`live`]: the liquidity and account sockets: frames, sessions and the latest quotes.
//! - [`utils`]: decimals, addresses, enums, nonces and the signing primitives.
//!
//! Money is exact decimals, never floats. Features: `sign` and `native` (default), `web`.

pub mod account;
pub mod client;
pub mod live;
pub mod markets;
pub mod session;
pub mod trade;
pub mod transfer;
pub mod utils;

#[cfg(test)]
pub(crate) mod test_support;

pub use client::{Client, Hosts, Key};
pub use utils::{Address, Dec};
