// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Headers in any case, Retry-After, and what counts as signed.

use super::*;

#[test]
fn a_signed_post_is_signed_and_a_signed_get_is_not() {
    let post = Request::json(Method::Post, "https://x/api/v2/order", "{}".to_owned()).with_header("signature", "ab");
    assert!(post.is_signed());
    assert_eq!(post.header("content-type"), Some("application/json"));
    let get = Request::get("https://x/api/v2/order?symbol=BTC").with_header("Signature", "ab");
    assert!(!get.is_signed());
    assert!(!Request::json(Method::Post, "https://x/api/getChallenge", "{}".to_owned()).is_signed());
    assert_eq!(post.refuse_if_offline().is_err(), OFFLINE);
}

#[test]
fn retry_after_is_read_in_seconds() {
    let answer = Response { status: 429, headers: vec![("Retry-After".into(), " 3 ".into())], body: b"{}".to_vec() };
    assert_eq!(answer.retry_after_ms(), Some(3_000));
    assert!(!answer.is_success());
    assert_eq!(answer.text(), "{}");
}
