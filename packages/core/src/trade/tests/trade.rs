// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What each order puts on the wire, what is refused before it goes, and the answers read back.

use crate::test_support::{Recorded, block_on, fixture};
use crate::trade::*;
use crate::utils::{ApiState, Dec, OrderStatus, OrderType, Side, TimeInForce};

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn a_market_aggressive_order_is_fill_or_kill_with_no_price() {
    let order = NewOrder::aggressive("BTC/USD", Side::Buy, dec("0.0003")).client_id("atlas-1");
    let call = order.call().unwrap();
    assert_eq!(
        call.body_text().unwrap(),
        r#"{"symbol":"BTC/USD","side":"BUY","type":"MARKET","timeInForce":"FOK","tradeStrategy":"MARKET_AGGRESSIVE","quantity":"0.0003","newClientOrderId":"atlas-1"}"#
    );
    assert!(call.signed && call.fresh == crate::client::Fresh::BOTH && call.orders == 1);
    assert_eq!(call.path, "/v2/order");
}

#[test]
fn limits_markets_and_their_options() {
    let limit = NewOrder::limit("BTC", Side::Buy, dec("0.001"), dec("75000")).time_in_force(TimeInForce::Fok).closing();
    assert_eq!(
        limit.call().unwrap().body_text().unwrap(),
        r#"{"symbol":"BTC","side":"BUY","type":"LIMIT","timeInForce":"FOK","quantity":"0.001","price":"75000","isToClose":1}"#
    );
    let priced_by_server = NewOrder::server_priced("BTC", Side::Sell, dec("0.001")).call().unwrap();
    assert_eq!(priced_by_server.value("price"), None);
    let mut routed = NewOrder::market("ETH", Side::Sell, dec("0.01")).unleveraged().account(222);
    routed.execution = Execution::Market { strategy: Some(STRATEGY_MARKET_ROUTING) };
    assert_eq!(
        routed.call().unwrap().body_text().unwrap(),
        r#"{"symbol":"ETH","side":"SELL","type":"MARKET","quantity":"0.01","targetStrategy":204,"account":222,"disableLeverage":1}"#
    );
}

#[test]
fn what_the_venue_would_refuse_is_refused_here() {
    let too_fine = NewOrder::market("BTC", Side::Buy, dec("0.0000001"));
    assert!(matches!(too_fine.call(), Err(Invalid::TooFine { places: 7, .. })));
    assert!(matches!(NewOrder::market("BTC", Side::Buy, Dec::ZERO).call(), Err(Invalid::NotPositive(_))));
    let fine_price = NewOrder::limit("BTC", Side::Buy, dec("1"), dec("1.000000001"));
    assert!(fine_price.call().is_err());
    assert!(NewOrder::market("BTC", Side::Buy, dec("1")).client_id("ab").call().is_err());
}

#[test]
fn the_recorded_paper_fill_reads_whole() {
    let venue = Recorded::answering(&fixture("docs/order_paper_filled.json"));
    let filled = block_on(place(&venue, &NewOrder::aggressive("BTC/USD", Side::Buy, dec("0.0003")))).unwrap();
    assert!(filled.is_filled_whole());
    assert_eq!(
        (filled.order_id, filled.price, filled.time_in_force.clone()),
        (1_793_782_282_832_001, Some(dec("80690.82")), Some(TimeInForce::Fok))
    );
    assert_eq!((filled.is_paper_trade, filled.reduce_only, filled.why()), (Some(true), false, None));
    let docs: Order = serde_json::from_str(&fixture("docs/order_v2.json")).unwrap();
    assert_eq!(
        (docs.status.clone(), docs.target_strategy, docs.remaining()),
        (OrderStatus::Filled, Some(196), Dec::ZERO)
    );
    assert!(docs.other.contains_key("assetId"));
}

#[test]
fn a_refusal_in_a_200_is_an_error() {
    let venue = Recorded::answering(r#"{"error":"Limit price too far from market"}"#);
    let refused = block_on(place(&venue, &NewOrder::limit("BTC", Side::Buy, dec("1"), dec("1")))).unwrap_err();
    assert!(matches!(&refused, TradeError::Api(api) if api.is_unfilled()));
}

#[test]
fn an_order_is_read_by_either_id() {
    let venue = Recorded::answering(&fixture("docs/order_status.json"));
    let read = block_on(order(&venue, "BTC/USD", &OrderRef::from("my-btc-limit"))).unwrap();
    assert_eq!((read.status.clone(), read.client_id()), (OrderStatus::Canceled, Some("my-btc-limit")));
    let call = venue.only();
    assert_eq!(call.query_text(), "symbol=BTC%2FUSD&origClientOrderId=my-btc-limit");
    assert!(call.signed && call.fresh.timestamp && call.body.is_none());
    assert_eq!(order_call("BTC/USD", &OrderRef::Id(12_345)).unwrap().query_text(), "symbol=BTC%2FUSD&orderId=12345");
    assert!(order_call("BTC/USD", &OrderRef::Client(String::new())).is_err());
}

#[test]
fn orders_list_by_symbol() {
    let venue = Recorded::answering(&fixture("docs/all_orders.json"));
    let query = AllOrders { symbol: "BTC/USD".into(), limit: Some(100), from_id: Some(1), ..AllOrders::default() };
    let rows = block_on(all_orders(&venue, &query)).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(venue.only().query_text(), "symbol=BTC%2FUSD&limit=100&orderId=1");
    assert!(all_orders_call(&AllOrders { limit: Some(1_001), ..query }).is_err());
}

#[test]
fn a_cancel_names_one_order_in_its_body() {
    let call = cancel_call("BTC/USD", &OrderRef::Id(-101)).unwrap();
    assert_eq!(call.method, crate::client::Method::Delete);
    assert_eq!(call.body_text().unwrap(), r#"{"symbol":"BTC/USD","orderId":-101}"#);
    let venue = Recorded::answering(r#"{"error":"Paper orders are immediately filled and cannot be canceled."}"#);
    let refused = block_on(cancel(&venue, "BTC/USD", &OrderRef::Id(1))).unwrap_err();
    assert!(matches!(&refused, TradeError::Api(api) if api.is_paper_cancel()));
}

#[test]
fn managed_orders_carry_their_fields() {
    let limit = Managed::persistent_limit("BTC", Side::Buy, dec("0.001"), dec("60000")).client_id("btc-limit-001");
    assert_eq!(
        limit.call().unwrap().body_text().unwrap(),
        r#"{"symbol":"BTC/USD","side":"BUY","type":"SYNTHETIC_LIMIT","apiManaged":true,"quantity":"0.001","price":"60000","timeInForce":"GTC","newClientOrderId":"btc-limit-001"}"#
    );
    let trail = Managed::trailing_stop("ETH/USD", Side::Sell, dec("0.02"), Trailing::Bps(150))
        .reduce_only()
        .client_id("eth-trail-001");
    let body = trail.call().unwrap().body_text().unwrap();
    assert!(
        body.contains(r#""type":"TRAILING_STOP_MARKET""#)
            && body.contains(r#""trailingDelta":150"#)
            && body.contains(r#""reduceOnly":true"#)
    );
    let mut vwap = Managed::vwap("BTC", Side::Buy, dec("0.01"), 60_000, 4);
    vwap.order_type = OrderType::Limit;
    vwap.price = Some(dec("60000"));
    vwap.target_strategy = Some(STRATEGY_VWAP);
    vwap.schedule.as_mut().unwrap().volume_profile = vec![1, 2, 3, 4];
    let body = vwap.expires(1_800_000_000_000).call().unwrap().body_text().unwrap();
    assert!(body.contains(r#""volumeProfile":"1,2,3,4""#) && body.contains(r#""targetStrategy":1000002"#));
    assert!(body.contains(r#""timeInForce":"GTD","expireTime":1800000000000"#));
}

#[test]
fn managed_orders_are_checked_against_the_docs_limits() {
    let side = Side::Buy;
    assert!(matches!(
        Managed::stop_limit("BTC", side.clone(), dec("1"), dec("1"), dec("1")).client_id("aqc-1").call(),
        Err(Invalid::ClientId(..))
    ));
    assert!(Managed::trailing_stop("BTC", side.clone(), dec("1"), Trailing::Bps(10_000)).call().is_err());
    assert!(Managed::trailing_stop("BTC", side.clone(), dec("1"), Trailing::Percent(dec("100"))).call().is_err());
    assert!(
        Managed::trailing_limit("BTC", side.clone(), dec("1"), Trailing::Percent(dec("1.5")), None).call().is_err()
    );
    assert!(Managed::twap("BTC", side.clone(), dec("1"), 999, 10).call().is_err());
    assert!(Managed::twap("BTC", side.clone(), dec("1"), 60_000, 1).call().is_err());
    assert!(Managed::pov("BTC", side.clone(), dec("1"), 10_001).call().is_err());
    assert!(Managed::iceberg("BTC", side.clone(), dec("1"), dec("1"), dec("2")).call().is_err());
    let mut stop = Managed::stop_market("BTC", side.clone(), dec("1"), dec("1"));
    stop.price = Some(dec("1"));
    assert!(matches!(stop.call(), Err(Invalid::Unwanted("price"))));

    let small = Managed::persistent_limit("ETH", side.clone(), dec("0.005"), dec("2500"));
    assert!(small.check_notional(dec("2500")).is_err());
    assert!(small.clone().reduce_only().check_notional(dec("2500")).is_ok());
    assert!(Managed::stop_market("ETH", side, dec("0.006"), dec("2500")).check_notional(dec("1")).is_ok());
}

#[test]
fn managed_pages_and_cancel_all() {
    let venue = Recorded::answering(&fixture("docs/managed_empty.json"));
    let page = block_on(managed_orders(&venue, true, true, 50, 0)).unwrap();
    assert_eq!((page.total, page.next()), (0, None));
    let call = venue.only();
    assert_eq!(call.query_text(), "apiManaged=true&includeHistory=true&newestFirst=true&limit=50&afterOrderId=0");
    assert!(call.fresh.nonce);
    assert!(managed_orders_call(false, false, 50, 5).is_err());
    let done = Recorded::answering(&fixture("docs/cancel_all_managed.json"));
    let answer = block_on(cancel_all_managed(&done)).unwrap();
    assert_eq!((answer.matched_count, answer.cancel_pending_count), (2, 1));
    assert_eq!(done.only().body_text().unwrap(), r#"{"apiManaged":true}"#);

    let parent: Order =
        serde_json::from_str(r#"{"orderId":-101,"apiManaged":true,"apiState":"WAITING","status":"NEW","held":false}"#)
            .unwrap();
    assert_eq!((parent.order_id, parent.api_state), (-101, Some(ApiState::Waiting)));
}

#[test]
fn an_oco_writes_its_legs_flat() {
    let oco = Oco {
        symbol: "BTC".into(),
        side: Side::Sell,
        quantity: dec("0.01"),
        list_client_id: "btc-oco-001".into(),
        above: Leg::take_profit(dec("70000"), Some(dec("69950"))),
        below: Leg::stop(dec("55000"), Some(dec("54950"))),
        account: None,
    };
    assert_eq!(
        oco.call().unwrap().body_text().unwrap(),
        r#"{"symbol":"BTC/USD","listClientOrderId":"btc-oco-001","side":"SELL","quantity":"0.01","aboveType":"TAKE_PROFIT_LIMIT","abovePrice":"69950","aboveStopPrice":"70000","aboveTimeInForce":"GTC","belowType":"STOP_LOSS_LIMIT","belowPrice":"54950","belowStopPrice":"55000","belowTimeInForce":"GTC"}"#
    );
    let upside_down = Oco { above: Leg::stop(dec("50000"), None), ..oco };
    assert!(upside_down.call().is_err());
}

#[test]
fn an_otoco_is_a_bracket() {
    let otoco = Otoco {
        symbol: "ETH/USD".into(),
        list_client_id: "eth-bracket-001".into(),
        working: PendingLeg { side: Side::Buy, quantity: dec("0.02"), leg: Leg::limit(dec("2500")) },
        pending_side: Side::Sell,
        pending_quantity: dec("0.02"),
        above: Leg::take_profit(dec("2800"), Some(dec("2795"))).reduce_only(),
        below: Leg::stop(dec("2300"), Some(dec("2295"))).reduce_only(),
        account: None,
    };
    let body = otoco.call().unwrap().body_text().unwrap();
    assert!(body.starts_with(r#"{"symbol":"ETH/USD","listClientOrderId":"eth-bracket-001","workingSide":"BUY","workingQuantity":"0.02","workingType":"LIMIT","workingPrice":"2500","workingTimeInForce":"GTC","pendingSide":"SELL","pendingQuantity":"0.02","pendingAboveType":"TAKE_PROFIT_LIMIT""#));
    assert!(body.ends_with(r#""pendingBelowReduceOnly":true}"#));
    let oto = Oto {
        symbol: "ETH".into(),
        list_client_id: "eth-oto-001".into(),
        working: PendingLeg { side: Side::Buy, quantity: dec("0.02"), leg: Leg::limit(dec("2500")) },
        pending: PendingLeg { side: Side::Sell, quantity: dec("0.02"), leg: Leg::limit(dec("2800")).reduce_only() },
        account: None,
    };
    assert!(oto.call().unwrap().body_text().unwrap().contains(r#""pendingReduceOnly":true"#));
}

#[test]
fn lists_are_read_and_canceled_by_either_id() {
    assert_eq!(list_call(&OrderRef::Id(-101)).unwrap().query_text(), "orderListId=-101");
    assert_eq!(cancel_list_call(&OrderRef::Id(-101)).unwrap().body_text().unwrap(), r#"{"orderListId":-101}"#);
    assert_eq!(
        cancel_list_call(&OrderRef::from("btc-oco-001")).unwrap().body_text().unwrap(),
        r#"{"listClientOrderId":"btc-oco-001"}"#
    );
    assert!(open_lists_call(Some(0)).is_err());
    let answer: ListAnswer = serde_json::from_str(r#"{"orderListId":-101,"listClientOrderId":"x","contingencyType":"OCO","listStatusType":"EXEC_STARTED","listOrderStatus":"EXECUTING","orders":[],"orderReports":[{"orderId":-102,"status":"PENDING_NEW","held":true}]}"#).unwrap();
    assert!(answer.order_reports[0].held && answer.order_reports[0].status == OrderStatus::PendingNew);
}

#[test]
fn the_legacy_route_carries_the_trading_references_fields() {
    let order =
        NewOrder::limit("BTC", Side::Buy, dec("0.001"), dec("89091.5")).time_in_force(TimeInForce::Fok).unleveraged();
    let call = order.legacy_call(12_345, "USD").unwrap();
    assert_eq!(call.path, "/order");
    assert_eq!(
        call.body_text().unwrap(),
        r#"{"symbol":"BTC","side":"BUY","type":"LIMIT","timeInForce":"FOK","quantity":"0.001","price":"89091.5","disableLeverage":1,"liquidityOrder":1,"account":12345,"paymentCurrency":"USD"}"#
    );
    assert!(call.signed && call.fresh.timestamp);
    let market = NewOrder::market("BTC", Side::Sell, dec("0.001")).legacy_call(1, "USD").unwrap();
    assert_eq!(market.value("disableLeverage").as_deref(), Some("0"));
}
