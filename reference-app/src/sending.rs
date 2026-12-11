// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Whether this build sends orders and moves funds.
//!
//! Off unless the app is built with `DF_QT_SEND` set (`DF_QT_SEND=1 trunk serve`). With it off, the
//! order tickets, deposit, withdrawals and staking still build and show their requests, but the
//! buttons that would send them are disabled and the handlers refuse. Reading markets, quotes and
//! the account, signing in and cancelling orders are not affected.

use leptos::prelude::*;

/// True when this build sends orders and moves funds.
pub const ON: bool = option_env!("DF_QT_SEND").is_some();

/// Why a send button does nothing in this build.
pub const OFF: &str = "Sending is turned off in this build. Orders, deposits, withdrawals and staking are not sent.";

/// The note under a send button when sending is off; nothing when it is on.
#[component]
pub fn SendOff() -> impl IntoView {
    (!ON).then(|| view! { <p class="send-off">{OFF}</p> })
}
