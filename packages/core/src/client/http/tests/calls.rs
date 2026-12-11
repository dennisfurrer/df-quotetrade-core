// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Bodies in order, the signed payload, and every shape of refusal.

use super::*;

#[test]
fn a_body_keeps_its_order_and_the_payload_is_query_then_body() {
    let call = Call::post("/v2/order")
        .field("symbol", "BTC")
        .field("quantity", "0.001")
        .field("price", "75000")
        .field("symbol", "ETH")
        .query("a", "b/c");
    assert_eq!(call.body_text().unwrap(), r#"{"symbol":"ETH","quantity":"0.001","price":"75000"}"#);
    assert_eq!(call.payload(), r#"a=b%2Fc{"symbol":"ETH","quantity":"0.001","price":"75000"}"#);
    assert_eq!(call.value("quantity").as_deref(), Some("0.001"));
    assert_eq!(Call::post("/v2/account").body_text().unwrap(), "{}");
    assert_eq!(Call::get("/ticker").query("symbol", "BTC").body_text(), None);
}

#[test]
fn every_refusal_shape_reads_as_refused() {
    let plain = refusal(r#"{"error":"Limit price too far from market"}"#).unwrap();
    assert!(plain.is_unfilled() && plain.code().is_none());
    let coded = refusal(r#"{"code":-2013,"msg":"Order does not exist"}"#).unwrap();
    assert!(coded.is_not_found());
    let prompt = refusal(r#"{"status":429,"error":{"code":-1003,"msg":"slow down"},"retryAfterMillis":500}"#).unwrap();
    assert!(prompt.is_rate_limited());
    assert!(refusal(r#"{"status":"error","msg":"bad key"}"#).is_some());
    assert!(refusal(r#"{"status":"subscribed"}"#).is_none());
    assert!(refusal(r#"{"code":200,"msg":"ok"}"#).is_none());
    assert!(refusal("[]").is_none());
}

#[test]
fn refusals_say_what_to_do() {
    let says = |message: &str| ApiError::Refused { code: None, message: message.to_owned() };
    assert!(says("signature failed").is_unauthorized());
    assert!(says("requestUser not found").is_unauthorized());
    assert!(says("Insufficient balance").is_insufficient());
    assert!(says("enableDataSharing opt-in is required for this synthetic order").needs_consent());
    assert!(says("Paper orders are immediately filled and cannot be canceled.").is_paper_cancel());
    assert!(says("Unable to price order for requested quantity").is_unfilled());
    assert!(!says("Invalid symbol.").may_have_landed());
    assert!(ApiError::Transport(TransportError::Unreachable("timeout".into())).may_have_landed());
    assert!(ApiError::Transport(TransportError::Status { status: 502, body: String::new() }).may_have_landed());
}

#[test]
fn an_empty_answer_is_not_an_answer() {
    let empty = decode::<serde_json::Value>("/v2/order", "").unwrap_err();
    assert!(matches!(empty, ApiError::Unreadable { .. }) && empty.may_have_landed());
    assert_eq!(decode::<u32>("/x", "7").unwrap(), 7);
}
