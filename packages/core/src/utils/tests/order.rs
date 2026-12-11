// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Each enum reads the REST names, the stream's FIX codes and what it does not know.

use super::order::*;

#[test]
fn names_and_fix_codes_read_alike() {
    assert_eq!(serde_json::from_str::<OrderStatus>("\"FILLED\"").unwrap(), OrderStatus::Filled);
    assert_eq!(serde_json::from_str::<OrderStatus>("\"2\"").unwrap(), OrderStatus::Filled);
    assert_eq!(serde_json::from_str::<OrderStatus>("2").unwrap(), OrderStatus::Filled);
    assert_eq!(serde_json::from_str::<TimeInForce>("\"FILL_OR_KILL\"").unwrap(), TimeInForce::Fok);
    assert_eq!(serde_json::from_str::<TimeInForce>("\"3\"").unwrap(), TimeInForce::Ioc);
    assert_eq!(serde_json::from_str::<Side>("\"1\"").unwrap(), Side::Buy);
    assert_eq!(serde_json::from_str::<ExecType>("\"F\"").unwrap(), ExecType::Trade);
    assert_eq!(OrderType::read("stop_loss"), OrderType::StopMarket);
    assert_eq!(OrderType::read("POST_ONLY"), OrderType::LimitMaker);
}

#[test]
fn what_is_not_known_is_kept() {
    let status: OrderStatus = serde_json::from_str("\"HALTED\"").unwrap();
    assert_eq!(status, OrderStatus::Other("HALTED".to_owned()));
    assert_eq!(serde_json::to_string(&status).unwrap(), "\"HALTED\"");
    assert!(!status.is_final() && !status.is_open());
    assert!(OrderStatus::Expired.is_final() && OrderStatus::PendingNew.is_open());
    assert_eq!(serde_json::to_string(&OrderType::StopLimit).unwrap(), "\"STOP_LOSS_LIMIT\"");
    assert_eq!(Side::Buy.opposite(), Side::Sell);
}
