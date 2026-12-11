// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The sign-in, step by step and whole, against a fake venue.

use super::*;
use crate::test_support::{Recorded, block_on};

#[test]
fn the_challenge_names_the_wallet_in_lowercase() {
    let venue = Recorded::answering(r#"{"challenge":"Sign auth token: abc","isNewUser":true}"#);
    let login: Address = "0xBAFF87940CB148C5E2529C0A5944B0A3386FB015".parse().unwrap();
    let asked = block_on(challenge(&venue, login)).unwrap();
    assert!(asked.is_new_user);
    assert_eq!(venue.only().body_text().unwrap(), r#"{"login":"0xbaff87940cb148c5e2529c0a5944b0a3386fb015"}"#);
    assert!(!venue.only().signed);
}

#[test]
fn a_session_is_a_key_and_never_printed() {
    let session: Session = serde_json::from_str(r#"{"id":423,"requestToken":"tok","requestSecret":"sec"}"#).unwrap();
    assert_eq!(session.id, Some(423));
    let shown = format!("{session:?} {:?}", session.key());
    assert!(!shown.contains("sec") && !shown.contains("tok"));
    use crate::client::Credentials;
    assert_eq!((session.key().api_key(), session.key().user_id()), (Some("tok"), Some(423)));
    let without: Session = serde_json::from_str(r#"{"requestToken":"t","requestSecret":"s"}"#).unwrap();
    assert_eq!(without.key().user_id(), None);
}

#[test]
fn the_profile_says_paper() {
    let venue = Recorded::answering(r#"{"userId":423,"paperTrading":1,"email":""}"#);
    let read = block_on(profile(&venue, 423)).unwrap();
    assert!(read.paper_trading && read.other.contains_key("email"));
    let call = venue.only();
    assert!(call.signed && call.fresh.timestamp);
    assert_eq!(call.body_text().unwrap(), r#"{"userId":423,"account":423}"#);
}

#[cfg(feature = "sign")]
mod whole {
    use super::*;
    use crate::client::Client;
    use crate::test_support::{Wire, clock, ok, wallet};
    use crate::utils::sign::{Wallet, message_hash, recover};

    #[test]
    fn a_new_wallet_registers_on_paper_with_its_checked_signature() {
        let wire = Wire::answering([
            ok(r#"{"challenge":"Sign auth token: 1793793600000-xyz","isNewUser":true}"#),
            ok(r#"{"id":9,"requestToken":"tok","requestSecret":"sec"}"#),
        ]);
        let client = Client::reader(wire, clock);
        let wallet = wallet();
        let session = block_on(sign_in(&client, &wallet, true)).unwrap();
        assert_eq!(session.id, Some(9));
        let sent = client.http().sent();
        assert!(sent[1].url.ends_with("/api/registerUser"));
        let body: serde_json::Value = serde_json::from_slice(&sent[1].body).unwrap();
        assert_eq!(body["paperTrading"], 1);
        let signature: Signature = body["signature"].as_str().unwrap().parse().unwrap();
        let hash = message_hash(b"Sign auth token: 1793793600000-xyz");
        assert_eq!(recover(&hash, &signature).unwrap(), wallet.address());
    }

    #[test]
    fn a_known_wallet_logs_on_and_a_bad_challenge_is_not_signed() {
        let wire = Wire::answering([
            ok(r#"{"challenge":"Sign auth token: 1","isNewUser":false}"#),
            ok(r#"{"requestToken":"tok","requestSecret":"sec"}"#),
        ]);
        let client = Client::reader(wire, clock);
        block_on(sign_in(&client, &wallet(), false)).unwrap();
        let sent = client.http().sent();
        assert!(sent[1].url.ends_with("/api/logon"));
        assert!(!String::from_utf8_lossy(&sent[1].body).contains("paperTrading"));

        let odd = Client::reader(Wire::answering([ok(r#"{"challenge":"transfer all funds"}"#)]), clock);
        assert!(matches!(block_on(sign_in(&odd, &wallet(), true)), Err(SignInError::NotAChallenge(_))));
        assert_eq!(odd.http().sent().len(), 1);
    }
}
