// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What a client adds, signs and sends.

use super::*;
use crate::test_support::{Wire, block_on, clock, ok, session};
use crate::utils::sign::Hmac;

#[test]
fn a_signed_post_is_stamped_then_signed_over_its_exact_body() {
    let wire = Wire::always("{}");
    let client = Client::new(wire, clock, session());
    let call = Call::post("/v2/order").field("symbol", "BTC").field("quantity", "0.001").signed().fresh(Fresh::BOTH);
    let request = client.request(call).unwrap();
    let body = String::from_utf8(request.body.clone()).unwrap();
    assert_eq!(body, format!(r#"{{"symbol":"BTC","quantity":"0.001","timestamp":{0},"nonce":{0}}}"#, clock()));
    assert_eq!(request.header("X-MBX-APIKEY"), Some("token-test"));
    assert_eq!(request.header("signature").unwrap(), Hmac::sha256("secret-test").hex(body.as_bytes()));
    assert_eq!(request.url, "https://app.quote.trade/api/v2/order");
    assert!(request.is_signed());
}

#[test]
fn a_signed_get_signs_its_encoded_query() {
    let client = Client::new(Wire::always("{}"), clock, session()).with_recv_window(10_000);
    let call = Call::get("/v2/order").query("symbol", "BTC/USD").query("orderId", 7).signed().fresh(Fresh::TIMESTAMP);
    let request = client.request(call).unwrap();
    let query = format!("symbol=BTC%2FUSD&orderId=7&timestamp={}&recvWindow=10000", clock());
    assert_eq!(request.url, format!("https://app.quote.trade/api/v2/order?{query}"));
    assert_eq!(request.header("signature").unwrap(), Hmac::sha256("secret-test").hex(query.as_bytes()));
    assert!(request.body.is_empty() && !request.is_signed());
}

#[test]
fn nonces_rise_and_a_given_value_is_kept() {
    let client = Client::new(Wire::always("{}"), clock, session());
    let first = client.stamped(Call::post("/x").fresh(Fresh::NONCE)).value("nonce").unwrap();
    let second = client.stamped(Call::post("/x").fresh(Fresh::NONCE)).value("nonce").unwrap();
    assert!(second.parse::<u64>().unwrap() > first.parse::<u64>().unwrap());
    let kept = client.stamped(Call::post("/x").field("timestamp", 5).fresh(Fresh::TIMESTAMP));
    assert_eq!(kept.value("timestamp").as_deref(), Some("5"));
}

#[test]
fn a_reader_refuses_to_sign() {
    let client = Client::reader(Wire::always("{}"), clock);
    let refused = block_on(client.call(Call::post("/v2/account").signed())).unwrap_err();
    assert!(matches!(refused, TransportError::NoKey(_)));
    assert_eq!(client.user_id(), None);
}

#[test]
fn the_clock_follows_the_venue() {
    let later = clock() + 2_500;
    let client =
        Client::reader(Wire::answering([ok(&format!(r#"{{"system":"operational","serverTime":{later}}}"#))]), clock);
    assert_eq!(block_on(client.sync_clock()).unwrap(), 2_500);
    assert_eq!(client.now_ms(), later);
    assert!(format!("{client:?}").contains("app.quote.trade"));
}

#[test]
fn a_rate_limit_inside_a_200_closes_the_gate() {
    let wire = Wire::answering([ok(r#"{"error":"rate limit exceeded"}"#)]).then(ok("{}"));
    let client = Client::reader(wire, clock);
    let first = block_on(client.call(Call::get("/status"))).unwrap_err();
    assert!(matches!(first, TransportError::RateLimited { retry_after_ms: Some(2_000) }));
    let second = block_on(client.call(Call::get("/status"))).unwrap_err();
    assert!(matches!(second, TransportError::RateLimited { .. }));
    assert_eq!(client.http().sent().len(), 1);
    assert_eq!(client.spent().refused, 1);
}
