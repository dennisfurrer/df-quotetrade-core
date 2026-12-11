// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Figures the venue writes as bare JSON numbers: the liquidity stream's prices and cumulative
//! quantities (`47365.86`), the paper balances (`1000.0`), an exponent now and then (`5.25E-6`).
//! Each is read exactly through its shortest decimal spelling and an exponent is moved into the
//! decimal by shifting, never by arithmetic on a float. Decimal strings read as they are.

use serde::{Deserialize, Deserializer};

use crate::utils::Dec;

/// A decimal in plain or scientific spelling (`1.5`, `-2`, `5.25E-6`, `1e3`).
#[must_use]
pub fn scientific(text: &str) -> Option<Dec> {
    let text = text.trim();
    let Some((mantissa, exponent)) = text.split_once(['e', 'E']) else {
        return Dec::parse(text).ok();
    };
    let mantissa = Dec::parse(mantissa).ok()?;
    let exponent: i32 = exponent.trim_start_matches('+').parse().ok()?;
    match exponent < 0 {
        true => mantissa.checked_mul(Dec::new(1, exponent.unsigned_abs())?),
        false => {
            let power = 10i64.checked_pow(exponent.unsigned_abs())?;
            mantissa.checked_mul(Dec::from_int(power))
        }
    }
}

/// A JSON value as a decimal: a number through its shortest spelling, a decimal string as
/// written. `null`, `""` and anything else read as `None`.
#[must_use]
pub fn of_value(value: &serde_json::Value) -> Option<Dec> {
    match value {
        serde_json::Value::Number(number) => scientific(&number.to_string()),
        serde_json::Value::String(text) => scientific(text),
        _ => None,
    }
}

/// A figure written as a JSON number or a decimal string, read exactly; `null` or absent as zero.
pub fn exact<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Dec, D::Error> {
    Ok(exact_opt(deserializer)?.unwrap_or(Dec::ZERO))
}

/// A figure written as a JSON number or a decimal string, read exactly; `null`, `""` or absent as
/// `None`.
pub fn exact_opt<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Dec>, D::Error> {
    match Option::<serde_json::Value>::deserialize(deserializer)? {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(text)) if text.trim().is_empty() => Ok(None),
        Some(value) => {
            of_value(&value).map(Some).ok_or_else(|| serde::de::Error::custom(format!("not a decimal: {value}")))
        }
    }
}
