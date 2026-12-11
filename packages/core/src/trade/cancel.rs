// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Cancels one order (`DELETE /api/v2/order`, a signed JSON body with a fresh nonce): a regular
//! order still working, or a managed parent (which cancels its list when it is a list's leg).
//!
//! A paper order fills at once and cannot be canceled
//! ([`crate::client::ApiError::is_paper_cancel`]). A cancel's answer is not the final word: a
//! child in flight may still fill, so the order is read again until its state is final.

use crate::client::{Call, Fresh, Transport, read};
use crate::trade::error::Invalid;
use crate::trade::{Order, OrderRef, TradeError};

/// `DELETE /api/v2/order`.
pub fn cancel_call(symbol: &str, order: &OrderRef) -> Result<Call, Invalid> {
    order.check()?;
    let (key, value) = order.field();
    Ok(Call::delete("/v2/order").field("symbol", symbol).field(key, value).signed().fresh(Fresh::BOTH).places(1))
}

/// Asks the venue to cancel one order; answers what it said of it.
pub async fn cancel(transport: &impl Transport, symbol: &str, order: &OrderRef) -> Result<Order, TradeError> {
    Ok(read(transport, cancel_call(symbol, order)?).await?)
}
