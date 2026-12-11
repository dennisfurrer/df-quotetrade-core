// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The docs' own signing examples, both algorithms, and a paired key's joined value.

use super::*;

#[test]
fn the_docs_get_signing_test() {
    // doc.quote.trade, "Verify a GET signature locally"
    let query = "symbol=BTC%2FUSD&origClientOrderId=docs-limit-1&timestamp=1700000000000";
    let signed = Hmac::sha256("docs-test-secret").sign(query.as_bytes()).unwrap();
    assert_eq!(signed, "7a8b11516ea00d70d2078fcd27d28d38b5c85894526c7f0df49ae8cb2e1eafcd");
}

#[test]
fn the_older_docs_post_example() {
    // doc.quote.trade, "SIGNED Endpoint Examples for POST /api/order", before the V2 rewrite
    let body = r#"{"symbol":"LTC/BTC","side":"BUY","type":"LIMIT","timeInForce":"GTC","quantity":1,"price":0.1,"timestamp":1499827319559}"#;
    let secret = "NhqPtmdSJYdKjVHjA7PZj4Mge3R5YNiP1e3UZjInClVN65XAbvqqM6A7H5fATj0j";
    assert_eq!(
        Hmac::sha256(secret).hex(body.as_bytes()),
        "319e2de786adf09c09ced79c4917fd618838bc6c528d1290dbc70d5ed0e54a92"
    );
}

#[test]
fn sha512_and_a_paired_key() {
    let sha512 = Hmac::sha512("docs-test-secret");
    let signed = sha512.sign(b"{}").unwrap();
    assert_eq!(signed.len(), HmacAlgorithm::Sha512.hex_len());
    assert!(signed.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));

    struct Fixed;
    impl Signer for Fixed {
        fn sign(&self, _: &[u8]) -> Result<String, SignError> {
            Ok("c2ln".to_owned())
        }
    }
    let paired = Paired { primary: Hmac::sha256("s"), secondary: Fixed };
    let joined = paired.sign(b"{}").unwrap();
    let (primary, secondary) = joined.split_once('.').unwrap();
    assert_eq!((primary, secondary), (Hmac::sha256("s").hex(b"{}").as_str(), "c2ln"));
    assert!(!format!("{:?}", Hmac::sha256("very-secret")).contains("very-secret"));
}
