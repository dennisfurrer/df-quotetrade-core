// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Every public read against its recording.

use super::*;
use crate::test_support::{Recorded, block_on, fixture};
use crate::utils::{Dec, Side};

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn pairs_and_bases() {
    assert_eq!(pair("BTC"), "BTC/USD");
    assert_eq!(pair("BTC/USDC"), "BTC/USDC");
    assert_eq!(base("ETH/USD"), "ETH");
    assert_eq!(base("ETH"), "ETH");
}

#[test]
fn the_status_reads() {
    let venue = Recorded::answering(&fixture("status.json"));
    let status = block_on(status(&venue)).unwrap();
    assert!(status.is_operational() && status.features.dark_pool_mode && !status.features.bridge_required);
    assert!(status.contracts.position_manager.unwrap().contains("0xf857aC7bed76B43c5457f56483803C4CebbD7eff"));
    assert_eq!(venue.only().path, "/status");
}

#[test]
fn the_listing_reads_with_its_order_limit() {
    let venue = Recorded::answering(&fixture("exchange_info.json"));
    let info = block_on(exchange_info(&venue)).unwrap();
    assert_eq!(info.orders_per_minute(), Some(900));
    let btc = info.symbol("BTC/USD").unwrap();
    assert_eq!((btc.pair(), btc.size_step(), btc.is_trading()), ("BTC/USD".to_owned(), dec("0.000001"), true));
    let coarse = info.symbols.iter().find(|s| s.quantity_scale == 2).unwrap();
    assert_eq!(coarse.size_step(), dec("0.01"));
}

#[test]
fn the_catalog_reads_in_pages() {
    let venue = Recorded::answering(&fixture("instrument_pairs.json"));
    let page = block_on(instrument_pairs(&venue, 0, 3)).unwrap();
    assert_eq!(page.instrument_pairs.len(), 3);
    assert_eq!(page.next_skip(), Some(3));
    let btc = &page.instrument_pairs[0];
    assert_eq!((btc.minimum_notional_usd, btc.chart_price_scale), (Some(dec("15")), Some(2)));
    assert_eq!(btc.chart_symbol.as_deref(), Some("BTC/USD"));
    assert_eq!(venue.only().query_text(), "skip=0&limit=3");
}

#[test]
fn a_ticker_reads_and_an_unknown_symbol_is_none() {
    let venue = Recorded::answering(&fixture("ticker_btc.json"));
    let quote = block_on(ticker(&venue, "BTC")).unwrap().unwrap();
    assert_eq!((quote.price, quote.bid, quote.ask), (dec("47400.72"), Some(dec("47357.47")), Some(dec("47443.98"))));
    assert_eq!(quote.spread(), Some(dec("86.51")));
    assert_eq!(quote.mid(), Some(dec("47400.725")));
    assert_eq!(quote.price_places(), 2);
    let unknown = Recorded::answering(&fixture("ticker_unknown.json"));
    assert_eq!(block_on(ticker(&unknown, "NOPE")).unwrap(), None);
    assert!(block_on(tickers(&unknown, &["A", "B"])).unwrap().is_empty());
    assert_eq!(unknown.sent().len(), 3);
}

#[test]
fn the_book_is_cumulative_and_fills_at_the_first_level_that_covers() {
    let venue = Recorded::answering(&fixture("depth_btc.json"));
    let book = block_on(depth(&venue, "BTC", Some(5))).unwrap();
    assert_eq!(venue.only().query_text(), "symbol=BTC&limit=5");
    assert_eq!(book.best_bid().unwrap(), Level { price: dec("47357.47"), through: dec("3.834188") });
    assert_eq!(book.price_for(&Side::Buy, dec("1")), Some(dec("47443.78")));
    assert_eq!(book.price_for(&Side::Buy, dec("200")), Some(dec("47467.49")));
    assert_eq!(book.price_for(&Side::Sell, dec("48")), Some(dec("47333.77")));
    assert_eq!(book.price_for(&Side::Sell, dec("10000")), None);
    let own = Depth::per_level(&book.bids);
    assert_eq!(own[1], Level { price: dec("47333.77"), through: dec("44.299492") });
    assert_eq!(own.len(), 5);
}

#[test]
fn a_level_reads_from_either_spelling() {
    let rest: Level = serde_json::from_str(r#"["90850.22","4.15"]"#).unwrap();
    let stream: Level = serde_json::from_str(r#"{"p":90850.22,"q":4.15}"#).unwrap();
    assert_eq!(rest, stream);
    assert!(serde_json::from_str::<Level>(r#"["x","1"]"#).is_err());
    let flat = [Level { price: dec("1"), through: dec("2") }, Level { price: dec("2"), through: dec("2") }];
    assert_eq!(book::per_level(&flat).len(), 1);
}

#[test]
fn chart_reads_are_signed_and_timestamped() {
    let query = CandleQuery { symbol: "BTC".into(), interval: "1h".into(), limit: Some(10), ..CandleQuery::default() };
    let call = candles_call(&query);
    assert!(call.signed && call.fresh.timestamp);
    assert_eq!(call.query_text(), "symbol=BTC&interval=1h&limit=10");
    let venue = Recorded::answering(r#"{"status":200,"result":{"candles":[]},"retryAfterMillis":0}"#);
    let answer = block_on(market_chart(
        &venue,
        &ChartQuery { symbol: "BTC".into(), interval: "1m".into(), ..ChartQuery::default() },
    ))
    .unwrap();
    assert_eq!(answer.result["candles"], serde_json::json!([]));
    let refused = Recorded::answering(
        r#"{"status":503,"error":{"code":-2010,"msg":"prompt service disabled"},"retryAfterMillis":0}"#,
    );
    assert!(block_on(candles(&refused, &query)).is_err());
}

#[test]
fn price_bars_read_with_exact_prices() {
    let venue = Recorded::answering(&fixture("market_bars_btc.json"));
    let bars = block_on(market_bars(&venue, "BTC", Interval::Hour1, Some(3))).unwrap().unwrap();
    assert_eq!(venue.only().path, "/getMarketChart");
    assert_eq!(venue.only().query_text(), "symbol=BTC&interval=1h&limit=3");
    assert_eq!((bars.source.exchange.as_str(), bars.source.symbol.as_str(), bars.stale), ("binance", "BTCUSDT", false));
    assert_eq!(bars.bars.len(), 3);
    let first = bars.bars[0];
    assert_eq!((first.time, first.open, first.high), (1_796_929_200_000, dec("47430.58"), dec("47640.18")));
    assert_eq!(bars.bars[2].close, dec("47358.46"));
    assert_eq!(bars.range(), Some((dec("47202.61"), dec("47662.48"))));
    assert_eq!(bars.change(6), Some(dec("-0.001521")));
    assert_eq!(bars.volume(), dec("3695.2053"));
    assert_eq!(Interval::Hours6.millis(), 21_600_000);
}

#[test]
fn price_bars_for_an_unmapped_symbol_are_none() {
    let venue = Recorded::answering(&fixture("market_bars_unknown.json"));
    assert_eq!(block_on(market_bars(&venue, "NOPE", Interval::Hour1, None)).unwrap(), None);
}
