// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Reads BTC's listing and quotes from Quote.Trade (or `-- ETH`), and prints the all-in price and
//! the unsigned market aggressive order for a $100 buy. Nothing is signed or sent.

use df_quotetrade_core::client::native::{Native, clock};
use df_quotetrade_core::trade::NewOrder;
use df_quotetrade_core::utils::{Dec, Round, Side};
use df_quotetrade_core::{Client, markets};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let symbol = std::env::args().nth(1).unwrap_or_else(|| "BTC".to_owned());
    let client = Client::reader(Native::new(), clock);
    let info = markets::exchange_info(&client).await?;
    let listed = info.symbol(&symbol).ok_or("not listed")?;
    let book = markets::depth(&client, &listed.symbol, Some(20)).await?;
    let ask = book.best_ask().ok_or("no ask")?.price;
    let quantity = Dec::from_int(100).checked_div(ask, listed.size_step().places(), Round::Down).ok_or("no size")?;
    let price = book.price_for(&Side::Buy, quantity).ok_or("not enough quoted")?;
    let order = NewOrder::aggressive(&listed.symbol, Side::Buy, quantity).client_id("example-1");
    let call = order.call()?;
    println!("{} quantity {quantity}, all-in price {price}", listed.pair());
    println!("POST /api{} {}", call.path, call.body_text().unwrap_or_default());
    Ok(())
}
