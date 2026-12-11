// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Whole journeys through `Client` against a fake venue that checks every signature the way the
//! venue does: the wallet's over its challenge, and the session's HMAC over each call's raw query
//! and body. Nothing leaves the process.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod venue;

use df_quotetrade_core::account;
use df_quotetrade_core::client::{Client, TransportError};
use df_quotetrade_core::markets;
use df_quotetrade_core::trade::{self, Managed, NewOrder, OrderRef, TradeError};
use df_quotetrade_core::utils::{Dec, OrderStatus, Side};
use venue::{Venue, block_on, clock};

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(feature = "sign")]
#[test]
fn a_new_wallet_signs_in_on_paper_and_trades() {
    use df_quotetrade_core::session;
    let venue = Venue::new();
    let reader = Client::reader(venue.clone(), clock);
    let wallet = venue::wallet();
    let signed_in = block_on(session::sign_in(&reader, &wallet, true)).unwrap();
    assert_eq!(signed_in.account(), Some(423));
    assert_eq!(venue.registered_paper(), Some(true));

    let client = reader.with_key(signed_in.key());
    let info = block_on(markets::exchange_info(&client)).unwrap();
    client.set_order_budget(info.orders_per_minute().unwrap());
    let summary = block_on(account::summary(&client)).unwrap();
    assert!(summary.is_paper());

    let book = block_on(markets::depth(&client, "BTC", Some(5))).unwrap();
    let price = book.price_for(&Side::Buy, dec("0.0003")).unwrap();
    assert_eq!(price, dec("47443.78"));
    let order = NewOrder::aggressive("BTC/USD", Side::Buy, dec("0.0003")).client_id("journey-1");
    let filled = block_on(trade::place(&client, &order)).unwrap();
    assert!(filled.is_filled_whole());
    assert_eq!(filled.client_id(), Some("journey-1"));

    let read = block_on(trade::order(&client, "BTC/USD", &OrderRef::from("journey-1"))).unwrap();
    assert_eq!(read.status, OrderStatus::Filled);
    assert_eq!(venue.signed_calls(), 3);
}

#[test]
fn a_bad_secret_is_refused_by_the_venue_and_says_so() {
    let venue = Venue::new();
    let client =
        Client::new(venue.clone(), clock, df_quotetrade_core::Key::session(423, venue::TOKEN, "not-the-secret"));
    let refused = block_on(account::summary(&client)).unwrap_err();
    assert!(refused.is_unauthorized(), "{refused:?}");
}

#[test]
fn managed_orders_need_consent_and_cancel_all_reports_counts() {
    let venue = Venue::new();
    let client = Client::new(venue.clone(), clock, venue::session());
    let parent = Managed::persistent_limit("BTC", Side::Buy, dec("0.001"), dec("60000")).client_id("btc-limit-001");
    let refused = block_on(trade::place_managed(&client, &parent)).unwrap_err();
    assert!(matches!(&refused, TradeError::Api(api) if api.needs_consent()));
    venue.give_consent();
    let accepted = block_on(trade::place_managed(&client, &parent)).unwrap();
    assert!(accepted.api_managed && accepted.order_id < 0);
    let page = block_on(trade::managed_orders(&client, false, true, 50, 0)).unwrap();
    assert_eq!(page.orders.len(), 1);
    let canceled = block_on(trade::cancel_all_managed(&client)).unwrap();
    assert_eq!(canceled.matched_count, 1);
}

#[test]
fn a_listen_key_is_made_and_kept() {
    let venue = Venue::new();
    let client = Client::new(venue.clone(), clock, venue::session());
    let key = block_on(account::listen_key(&client)).unwrap();
    assert_eq!(key.user_id, 423);
    block_on(account::keep_alive(&client, &key.listen_key)).unwrap();
    block_on(account::close_listen_key(&client, &key.listen_key)).unwrap();
}

#[test]
fn a_rate_limit_closes_the_gate_and_nothing_more_goes_out() {
    let venue = Venue::new();
    venue.limit_next();
    let client = Client::reader(venue.clone(), clock);
    let first = block_on(markets::status(&client)).unwrap_err();
    assert!(first.is_rate_limited());
    let second = block_on(markets::status(&client)).unwrap_err();
    assert!(matches!(second, df_quotetrade_core::client::ApiError::Transport(TransportError::RateLimited { .. })));
    assert_eq!(venue.requests(), 1);
}

#[test]
fn an_unknown_order_is_not_found() {
    let venue = Venue::new();
    let client = Client::new(venue, clock, venue::session());
    let missing = block_on(trade::order(&client, "BTC/USD", &OrderRef::Id(999))).unwrap_err();
    assert!(matches!(&missing, TradeError::Api(api) if api.is_not_found()));
}
