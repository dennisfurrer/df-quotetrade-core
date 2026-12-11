// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Bare JSON numbers and exponents read exactly.

use super::number::*;
use crate::utils::Dec;

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn numbers_and_exponents_read_exactly() {
    assert_eq!(scientific("5.25E-6"), Some(dec("0.00000525")));
    assert_eq!(scientific("1e3"), Some(dec("1000")));
    assert_eq!(scientific("-2.5e+2"), Some(dec("-250")));
    assert_eq!(scientific("x"), None);
    let value: serde_json::Value = serde_json::from_str("[47365.86, 1066.792853, 1000.0, \"0.10\", null]").unwrap();
    let read: Vec<Option<Dec>> = value.as_array().unwrap().iter().map(of_value).collect();
    assert_eq!(read, [Some(dec("47365.86")), Some(dec("1066.792853")), Some(dec("1000")), Some(dec("0.1")), None]);
}

#[test]
fn a_field_reads_a_number_or_a_string() {
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(deserialize_with = "exact")]
        a: Dec,
        #[serde(default, deserialize_with = "exact_opt")]
        b: Option<Dec>,
        #[serde(default, deserialize_with = "exact_opt")]
        c: Option<Dec>,
    }
    let row: Row = serde_json::from_str(r#"{"a": 1012.5, "b": "", "c": "7.5"}"#).unwrap();
    assert_eq!((row.a, row.b, row.c), (dec("1012.5"), None, Some(dec("7.5"))));
    assert!(serde_json::from_str::<Row>(r#"{"a": "abc"}"#).is_err());
}
