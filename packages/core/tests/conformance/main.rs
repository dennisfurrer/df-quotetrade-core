// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Every signature this crate makes, held to what other implementations make from the same inputs:
//! viem's `personal_sign` for the wallet sign-in and Node's HMAC for account calls
//! (`vectors/node.json`, made by `vectors/gen/gen.cjs`), and the venue's own signing examples.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use df_quotetrade_core::client::{Call, Client, Key};
use df_quotetrade_core::utils::sign::{Hmac, HmacAlgorithm, Signer, keccak256, message_hash};
use serde::Deserialize;

#[derive(Deserialize)]
struct Vectors {
    personal: Vec<Personal>,
    hmac: Vec<Mac>,
}

#[derive(Deserialize)]
struct Personal {
    label: String,
    address: String,
    message: String,
    signature: String,
}

#[derive(Deserialize)]
struct Mac {
    algorithm: String,
    secret: String,
    payload: String,
    signature: String,
}

fn vectors() -> Vectors {
    serde_json::from_str(include_str!("../../vectors/node.json")).unwrap()
}

#[cfg(feature = "sign")]
#[test]
fn the_sign_in_signature_is_viems() {
    use df_quotetrade_core::utils::sign::{PrivateKey, Signature, recover};
    let vectors = vectors();
    assert_eq!(vectors.personal.len(), 6);
    for case in vectors.personal {
        let key = PrivateKey::from_bytes(&keccak256(case.label.as_bytes())).unwrap();
        assert_eq!(key.address().to_checksum(), case.address);
        let hash = message_hash(case.message.as_bytes());
        let signed = key.sign_hash(&hash).unwrap();
        assert_eq!(signed.to_hex(), case.signature, "{}", case.message);
        let theirs: Signature = case.signature.parse().unwrap();
        assert_eq!(recover(&hash, &theirs).unwrap(), key.address());
    }
}

#[test]
fn every_hmac_is_nodes() {
    let vectors = vectors();
    assert_eq!(vectors.hmac.len(), 20);
    for case in vectors.hmac {
        let algorithm = match case.algorithm.as_str() {
            "sha256" => HmacAlgorithm::Sha256,
            _ => HmacAlgorithm::Sha512,
        };
        let signed = Hmac::new(&case.secret, algorithm).sign(case.payload.as_bytes()).unwrap();
        assert_eq!(signed, case.signature, "{} over {:?}", case.algorithm, case.payload);
    }
}

#[test]
fn the_venues_own_examples() {
    // doc.quote.trade, "Verify a GET signature locally"
    let query = "symbol=BTC%2FUSD&origClientOrderId=docs-limit-1&timestamp=1700000000000";
    assert_eq!(
        Hmac::sha256("docs-test-secret").hex(query.as_bytes()),
        "7a8b11516ea00d70d2078fcd27d28d38b5c85894526c7f0df49ae8cb2e1eafcd"
    );
}

/// The docs' GET example, built through the client: the same query, so the same signature.
#[test]
fn the_client_signs_the_docs_query_as_the_docs_do() {
    struct Nowhere;
    impl df_quotetrade_core::client::Http for Nowhere {
        async fn send(
            &self,
            _: df_quotetrade_core::client::Request,
        ) -> Result<df_quotetrade_core::client::Response, df_quotetrade_core::client::TransportError> {
            Err(df_quotetrade_core::client::TransportError::Unreachable("nowhere".into()))
        }
    }
    let client =
        Client::new(Nowhere, || 1_700_000_000_000, Key::hmac("key", "docs-test-secret", HmacAlgorithm::Sha256));
    let call = Call::get("/v2/order")
        .query("symbol", "BTC/USD")
        .query("origClientOrderId", "docs-limit-1")
        .signed()
        .fresh(df_quotetrade_core::client::Fresh { timestamp: true, nonce: false, recv_window: false });
    let request = client.request(call).unwrap();
    assert!(request.url.ends_with("/v2/order?symbol=BTC%2FUSD&origClientOrderId=docs-limit-1&timestamp=1700000000000"));
    assert_eq!(request.header("signature"), Some("7a8b11516ea00d70d2078fcd27d28d38b5c85894526c7f0df49ae8cb2e1eafcd"));
}
