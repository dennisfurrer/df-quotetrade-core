//! The query as the docs' signed examples write it.

use super::query::*;

#[test]
fn a_pair_is_encoded_as_the_docs_write_it() {
    let fields = [("symbol", "BTC/USD"), ("origClientOrderId", "docs-limit-1"), ("timestamp", "1700000000000")];
    assert_eq!(query(&fields), "symbol=BTC%2FUSD&origClientOrderId=docs-limit-1&timestamp=1700000000000");
    assert_eq!(encode_component("a b&c=d~*"), "a%20b%26c%3Dd~*");
    assert_eq!(query::<&str, &str>(&[]), "");
}
