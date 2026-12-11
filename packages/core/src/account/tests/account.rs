// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The account's reads against the docs' examples.

use super::*;
use crate::test_support::{Recorded, block_on, fixture};
use crate::utils::Dec;

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn the_summary_reads_numbers_and_strings_exactly() {
    let venue = Recorded::answering(&fixture("docs/account.json"));
    let read = block_on(summary(&venue)).unwrap();
    assert_eq!((read.total_margin_balance, read.paper_trading_equity), (dec("1012.5"), dec("1012.5")));
    assert_eq!(read.paper_trading_usdc_balance, dec("5"));
    assert!(read.is_paper() && read.can_trade);
    assert_eq!(read.available(), dec("1012.5"));
    let call = venue.only();
    assert_eq!((call.path.as_str(), call.body_text().unwrap(), call.signed), ("/v2/account", "{}".to_owned(), true));
}

#[test]
fn positions_read_as_cash_and_exposure() {
    let venue = Recorded::answering(&fixture("docs/positions.json"));
    let read = block_on(positions(&venue)).unwrap();
    assert_eq!(read.event, "ACCOUNT_UPDATE");
    let holdings = read.holdings();
    assert_eq!(holdings.cash.len(), 1);
    assert_eq!(holdings.cash[0].wallet_balance, dec("413209.28"));
    let btc = &holdings.positions[0];
    assert_eq!(
        (btc.symbol.as_str(), btc.quantity, btc.entry, btc.mark),
        ("BTC", dec("0.024"), None, Some(dec("65499.3")))
    );
    assert_eq!(positions_get_call().path, "/positions");
}

#[test]
fn perp_rows_are_read_where_given() {
    let text = r#"{"e":"ACCOUNT_UPDATE","E":1,"T":1,"a":{"m":"ORDER","B":[{"a":"USD","wb":"1000"}],"P":[{"s":"ETH/USD","pa":"-0.5","uacb":"2500","m":"2400","up":"50"},{"s":"BTC/USD","pa":"0"}]}}"#;
    let read: AccountUpdate = serde_json::from_str(text).unwrap();
    let holdings = read.holdings();
    assert_eq!(holdings.positions.len(), 1);
    let eth = &holdings.positions[0];
    assert_eq!((eth.symbol.as_str(), eth.quantity, eth.entry), ("ETH", dec("-0.5"), Some(dec("2500"))));
}

#[test]
fn a_listen_key_is_made_kept_and_closed_by_body() {
    let venue = Recorded::answering(&fixture("docs/listen_key.json"));
    let key = block_on(listen_key(&venue)).unwrap();
    assert_eq!(key.user_id, 123);
    assert!(!format!("{key:?}").contains("listen-key-test"));
    block_on(keep_alive(&venue, &key.listen_key)).unwrap();
    let closing = Recorded::answering(r#"{"status":"success"}"#);
    block_on(close_listen_key(&closing, &key.listen_key)).unwrap();
    let sent = venue.sent();
    assert_eq!(sent[0].body_text().unwrap(), "{}");
    assert_eq!(sent[1].body_text().unwrap(), r#"{"listenKey":"listen-key-test"}"#);
    assert_eq!(closing.only().method, crate::client::Method::Delete);
    assert!(sent.iter().all(|call| call.signed && call.fresh == crate::client::Fresh::NONE));
}
