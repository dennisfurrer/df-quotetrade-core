// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Reading the venue's answers leniently where it is loose: a list it writes as `null`, an id it
//! writes as a number in one answer and a string in another, a flag it writes as `"false"` or
//! `1`, a whole number in a string.

use serde::{Deserialize, Deserializer};

/// A list, `null` or absent read as empty.
pub(crate) fn list<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// A string that may be absent or `null`, read as empty.
pub(crate) fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(match Option::<Loose>::deserialize(deserializer)? {
        None => String::new(),
        Some(Loose::Words(text)) => text,
        Some(Loose::Number(number)) => number.to_string(),
        Some(Loose::Flag(flag)) => flag.to_string(),
    })
}

/// A string that may be absent, `null` or `""`, read as `None`.
pub(crate) fn maybe_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let text = text(deserializer)?;
    Ok((!text.is_empty()).then_some(text))
}

/// A whole number written as a number or a string; absent, `null` or `""` read as 0. An order id
/// is a 64-bit integer, negative for a managed parent, and is never read through a float.
pub(crate) fn int<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    match Option::<Loose>::deserialize(deserializer)? {
        None | Some(Loose::Flag(_)) => Ok(0),
        Some(Loose::Number(number)) => Ok(number),
        Some(Loose::Words(text)) if text.trim().is_empty() => Ok(0),
        Some(Loose::Words(text)) => text.trim().parse().map_err(serde::de::Error::custom),
    }
}

/// A whole number that may be absent or `null`.
pub(crate) fn maybe_int<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    match Option::<Loose>::deserialize(deserializer)? {
        None | Some(Loose::Flag(_)) => Ok(None),
        Some(Loose::Number(number)) => Ok(Some(number)),
        Some(Loose::Words(text)) if text.trim().is_empty() => Ok(None),
        Some(Loose::Words(text)) => text.trim().parse().map(Some).map_err(serde::de::Error::custom),
    }
}

/// A flag written as `true`, `"true"` (any case) or `1`; absent, `null` or `0` read as false.
pub(crate) fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    match Option::<Loose>::deserialize(deserializer)? {
        None | Some(Loose::Number(0)) => Ok(false),
        Some(Loose::Flag(flag)) => Ok(flag),
        Some(Loose::Number(_)) => Ok(true),
        Some(Loose::Words(text)) => Ok(matches!(text.trim().to_ascii_lowercase().as_str(), "true" | "1")),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Loose {
    Flag(bool),
    Number(i64),
    Words(String),
}
