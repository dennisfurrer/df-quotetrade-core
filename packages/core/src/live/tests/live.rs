// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Frames read, frames sent, and a session's life, against the recorded frames.

use super::*;
use crate::client::{Hosts, Key};
use crate::test_support::fixture;
use crate::utils::sign::Hmac;
use crate::utils::{Dec, ExecType, OrderStatus, Side, TimeInForce};

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn recorded_liquidity_frames_read_exactly() {
    let text = fixture("liquidity_eth.txt");
    let mut lines = text.lines();
    assert_eq!(decode(lines.next().unwrap()).unwrap(), Frame::Subscribed { subscribed: true });
    let Frame::Quote(quote) = decode(lines.next().unwrap()).unwrap() else { panic!("a quote") };
    assert_eq!(quote.symbol, "ETH");
    assert!(quote.bids.len() > 10 && quote.asks.len() > 10);
    assert!(quote.bids.windows(2).all(|pair| pair[0].price > pair[1].price && pair[0].through <= pair[1].through));
    let best = quote.best_ask().unwrap();
    assert_eq!(quote.price_for(&Side::Buy, best.through), Some(best.price));
    assert!(quote.other.contains_key("S"));
    let mut quotes = Quotes::new();
    assert!(quotes.apply(10, &Frame::Quote(quote.clone())));
    assert_eq!(quotes.price_for("eth", &Side::Buy, best.through, 20, 100), Some(best.price));
    assert_eq!(quotes.price_for("ETH", &Side::Buy, best.through, 500, 100), None);
}

#[test]
fn a_number_frame_reads_without_a_float() {
    let frame = decode(r#"{"s":"BTC","bids":[{"p":88913.4,"q":160.69}],"asks":[{"p":89091.5,"q":170.06}]}"#).unwrap();
    let Frame::Quote(quote) = frame else { panic!("a quote") };
    assert_eq!(quote.best_bid().unwrap().price, dec("88913.4"));
    assert_eq!(quote.best_ask().unwrap().through, dec("170.06"));
}

#[test]
fn the_private_stream_reads() {
    let text = fixture("docs/stream_account.txt");
    let frames: Vec<Frame> = text.lines().map(|line| decode(line).unwrap()).collect();
    assert_eq!(frames[0], Frame::Account { user_id: 0, subscribed: true });
    let Frame::AccountUpdate(update) = &frames[1] else { panic!("an account update") };
    assert_eq!(update.update.balances[0].wallet_balance, dec("435367.58"));
    let Frame::OrderUpdate(order) = &frames[2] else { panic!("an order update") };
    let report = &order.order;
    assert_eq!(
        (report.side.clone(), report.time_in_force.clone(), report.status.clone()),
        (Some(Side::Buy), Some(TimeInForce::Ioc), Some(OrderStatus::Filled))
    );
    assert_eq!(
        (report.exec_type.clone(), report.cumulative_qty, report.order_id),
        (Some(ExecType::Trade), dec("0.02"), 8_425_490_864)
    );
    let Frame::Risk(risk) = &frames[3] else { panic!("a risk update") };
    assert_eq!((risk.user_id, risk.computed_at.as_str()), (95, "20260129-06:36:30.742"));
    let Frame::Reply(reply) = &frames[4] else { panic!("a reply") };
    assert_eq!((reply.id.as_str(), reply.status, reply.error.is_none()), ("status-1", 200, true));
    assert_eq!(frames[5], Frame::Account { user_id: 123, subscribed: false });
    assert!(decode("not json").is_err());
    assert_eq!(
        decode(r#"{"error":"invalid user for request"}"#).unwrap(),
        Frame::Refusal { message: "invalid user for request".into() }
    );
}

#[test]
fn a_method_is_signed_over_its_sorted_params() {
    let key = Key::hmac("api-key", "secret", crate::utils::sign::HmacAlgorithm::Sha256);
    let params =
        [("symbol", "BTC/USD".into()), ("origClientOrderId", "my-btc-limit".into()), ("apiManaged", true.into())];
    let frame = method("status-1", methods::ORDER_STATUS, &params, &key, 1_792_144_800_000, Some(5_000)).unwrap();
    let value: serde_json::Value = serde_json::from_str(&frame).unwrap();
    let payload = "apiKey=api-key&apiManaged=true&origClientOrderId=my-btc-limit&recvWindow=5000&symbol=BTC/USD&timestamp=1792144800000";
    assert_eq!(value["params"]["signature"], Hmac::sha256("secret").hex(payload.as_bytes()));
    assert_eq!((value["id"].as_str(), value["method"].as_str()), (Some("status-1"), Some("order.status")));
    let nested = [("legs", serde_json::json!([1]))];
    assert!(method("x", methods::ALL_ORDERS, &nested, &key, 1, None).is_err());
    assert!(method("x", methods::ALL_ORDERS, &[], &(), 1, None).is_err());
}

#[test]
fn a_liquidity_session_resubscribes_and_holds_frames_back() {
    let mut session = Session::liquidity(&Hosts::mainnet()).with_limits(Limits { symbols: 3, messages_per_second: 2 });
    assert_eq!(session.url(), "wss://app.quote.trade/ws/liquidity");
    session.subscribe("btc").unwrap();
    session.subscribe("ETH").unwrap();
    session.subscribe("SOL").unwrap();
    assert!(matches!(session.subscribe("XRP"), Err(Refused::Symbols { limit: 3 })));
    assert!(matches!(session.set_listen_key("k", None), Err(Refused::WrongSocket(Socket::Liquidity))));
    let first = session.opened(1_000);
    assert_eq!(first, [subscribe_symbol("BTC"), subscribe_symbol("ETH")]);
    assert_eq!(session.tick(1_500), Tick::Wait);
    assert_eq!(session.due(), Some(2_000));
    assert_eq!(session.tick(2_000), Tick::Send);
    assert_eq!(session.owed(2_000), [subscribe_symbol("SOL")]);
    assert!(session.unsubscribe("eth"));
    assert_eq!(session.owed(2_100), [unsubscribe_symbol("ETH")]);
    session.received(20_000, r#"{"status":"subscribed"}"#).unwrap();
    assert_eq!(session.tick(49_999), Tick::Wait);
    assert_eq!(session.tick(50_000), Tick::Reconnect);
}

#[test]
fn an_account_session_follows_one_key() {
    let mut session = Session::account(&Hosts::mainnet());
    assert!(matches!(session.send("{}".into()), Err(Refused::NotOpen)));
    session.set_listen_key("key-1", Some(7)).unwrap();
    assert_eq!(session.opened(0), [subscribe_account("key-1", Some(7))]);
    session.set_listen_key("key-2", Some(7)).unwrap();
    assert_eq!(session.owed(10), [unsubscribe_account("key-1", Some(7)), subscribe_account("key-2", Some(7))]);
    session.send("{\"id\":\"1\"}".into()).unwrap();
    assert_eq!(session.owed(2_000), ["{\"id\":\"1\"}"]);
    assert!(!format!("{session:?}").contains("key-2"));
    assert_eq!(session.tick(10 * 60_000), Tick::Wait);
    assert_eq!(session.tick(Timing::DEFAULT.renew_after_ms), Tick::Renew);
    assert_eq!(session.renewed().after_ms, 0);
}

#[test]
fn reconnects_back_off_and_start_over_after_a_steady_socket() {
    let mut session = Session::liquidity(&Hosts::mainnet());
    assert_eq!(session.closed(0, 0).after_ms, 250);
    assert_eq!(session.closed(0, 0).after_ms, 500);
    assert_eq!(session.closed(0, 0).after_ms, 1_000);
    session.opened(0);
    session.heard(40_000);
    assert_eq!(session.closed(40_000, 0).after_ms, 250);
    let jittered = session.closed(0, 1_000_003).after_ms;
    assert!((500..=625).contains(&jittered));
}
