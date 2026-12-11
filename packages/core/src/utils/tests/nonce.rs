// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Nonces rise even when the clock stands still or steps back.

use super::nonce::Nonces;

#[test]
fn a_nonce_is_never_handed_out_twice() {
    let nonces = Nonces::default();
    assert_eq!(nonces.last(), 0);
    assert_eq!(nonces.next(1_000), 1_000);
    assert_eq!(nonces.next(1_000), 1_001);
    assert_eq!(nonces.next(900), 1_002);
    assert_eq!(nonces.next(5_000), 5_000);
    assert_eq!(nonces.last(), 5_000);
}
