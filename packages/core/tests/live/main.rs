// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Against Quote.Trade, read only: every public read and the liquidity stream, each held against
//! the shape of its recording. Run by hand with `just live`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use df_quotetrade_core::client::native::{Feed, Native, clock};
use df_quotetrade_core::live::{Event, Frame, Session};
use df_quotetrade_core::utils::Side;
use df_quotetrade_core::{Client, Dec, Hosts, markets, transfer};

fn reader() -> Client<Native> {
    Client::reader(Native::new(), clock)
}

#[tokio::test]
#[ignore = "reaches the venue; run with `just live`"]
async fn status_and_clock() {
    let client = reader();
    let status = markets::status(&client).await.unwrap();
    assert!(status.is_operational());
    let offset = client.sync_clock().await.unwrap();
    assert!(offset.abs() < 60_000, "{offset}");
}

#[tokio::test]
#[ignore = "reaches the venue; run with `just live`"]
async fn the_listing_and_the_catalog() {
    let client = reader();
    let info = markets::exchange_info(&client).await.unwrap();
    assert!(info.symbols.len() > 100);
    assert!(info.orders_per_minute().is_some());
    let btc = info.symbol("BTC").unwrap();
    assert_eq!((btc.quote_asset.as_str(), btc.is_trading()), ("USD", true));
    let page = markets::instrument_pairs(&client, 0, 5).await.unwrap();
    assert_eq!(page.instrument_pairs.len(), 5);
    assert!(page.instrument_pairs[0].minimum_notional_usd.is_some());
    assert_eq!(page.next_skip(), Some(5));
}

#[tokio::test]
#[ignore = "reaches the venue; run with `just live`"]
async fn a_ticker_and_its_book() {
    let client = reader();
    let quote = markets::ticker(&client, "BTC").await.unwrap().unwrap();
    assert!(quote.bid.unwrap() < quote.ask.unwrap());
    assert_eq!(markets::ticker(&client, "NOT-A-SYMBOL").await.unwrap(), None);
    let book = markets::depth(&client, "BTC", Some(5)).await.unwrap();
    assert_eq!((book.bids.len(), book.asks.len()), (5, 5));
    assert!(book.bids.windows(2).all(|pair| pair[0].price > pair[1].price && pair[0].through < pair[1].through));
    assert!(book.price_for(&Side::Buy, Dec::parse("0.001").unwrap()).is_some());
}

#[tokio::test]
#[ignore = "reaches the venue; run with `just live`"]
async fn price_bars() {
    let client = reader();
    let bars = markets::market_bars(&client, "BTC", markets::Interval::Hour1, Some(24)).await.unwrap().unwrap();
    assert_eq!(bars.bars.len(), 24);
    assert!(bars.bars.windows(2).all(|pair| pair[1].time - pair[0].time == markets::Interval::Hour1.millis()));
    assert!(bars.bars.iter().all(|bar| bar.low <= bar.open && bar.open <= bar.high && bar.low <= bar.close));
    let unmapped = markets::market_bars(&client, "NOT-A-SYMBOL", markets::Interval::Hour1, None).await.unwrap();
    assert_eq!(unmapped, None);
}

#[tokio::test]
#[ignore = "reaches the venue; run with `just live`"]
async fn the_deposit_address() {
    let found = transfer::deposit_address(&reader(), "USDC").await.unwrap();
    assert!(found.evm().is_some(), "{found:?}");
}

#[tokio::test]
#[ignore = "reaches the venue; run with `just live`"]
async fn the_liquidity_stream() {
    let mut feed = Feed::start(Session::liquidity(&Hosts::mainnet()));
    feed.subscribe("BTC").await.unwrap();
    let mut quotes = 0;
    while quotes < 2 {
        let event = tokio::time::timeout(Duration::from_secs(20), feed.next()).await.unwrap().unwrap();
        if let Event::Frame(frame) = event
            && let Frame::Quote(quote) = *frame
        {
            assert_eq!(quote.symbol, "BTC");
            assert!(quote.best_bid().unwrap().price < quote.best_ask().unwrap().price);
            quotes += 1;
        }
    }
}
