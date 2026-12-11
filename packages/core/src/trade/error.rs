// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What is refused before anything is sent: a figure out of range or too fine, a client id the
//! venue would refuse, a field missing for the order's type.

use crate::client::ApiError;
use crate::trade::{MANAGED_ID_MAX, PRICE_PLACES, QUANTITY_PLACES};
use crate::utils::Dec;

/// Why an order was not sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Invalid {
    #[error("{0} must be above zero")]
    NotPositive(&'static str),
    #[error("{field} has {places} places; the venue takes at most {most}")]
    TooFine { field: &'static str, places: u32, most: u32 },
    #[error("client id `{0}`: {1}")]
    ClientId(String, &'static str),
    #[error("{0} is out of range: {1}")]
    Range(&'static str, &'static str),
    #[error("this order needs {0}")]
    Missing(&'static str),
    #[error("this order does not take {0}")]
    Unwanted(&'static str),
}

/// Why an order came to nothing: refused here, or by the venue.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TradeError {
    #[error(transparent)]
    Invalid(#[from] Invalid),
    #[error(transparent)]
    Api(#[from] ApiError),
}

/// A quantity: above zero, at most six places.
pub(crate) fn quantity(field: &'static str, value: Dec) -> Result<Dec, Invalid> {
    places(field, positive(field, value)?, QUANTITY_PLACES)
}

/// A price: above zero, at most eight places.
pub(crate) fn price(field: &'static str, value: Dec) -> Result<Dec, Invalid> {
    places(field, positive(field, value)?, PRICE_PLACES)
}

pub(crate) fn positive(field: &'static str, value: Dec) -> Result<Dec, Invalid> {
    match value.is_positive() {
        true => Ok(value),
        false => Err(Invalid::NotPositive(field)),
    }
}

pub(crate) fn places(field: &'static str, value: Dec, most: u32) -> Result<Dec, Invalid> {
    match value.places() {
        found if found > most => Err(Invalid::TooFine { field, places: found, most }),
        _ => Ok(value),
    }
}

/// A regular order's client id: at least three characters.
pub(crate) fn regular_id(id: &str) -> Result<(), Invalid> {
    match id.chars().count() >= 3 {
        true => Ok(()),
        false => Err(Invalid::ClientId(id.to_owned(), "at least three characters")),
    }
}

/// A managed order's or a list's client id: 1 to 36 letters, digits, `_`, `.` or `-`, and not the
/// venue's `aqc-`.
pub(crate) fn managed_id(id: &str) -> Result<(), Invalid> {
    let bad = |why| Err(Invalid::ClientId(id.to_owned(), why));
    if id.is_empty() || id.len() > MANAGED_ID_MAX {
        return bad("1 to 36 characters");
    }
    if !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')) {
        return bad("letters, digits, `_`, `.` or `-` only");
    }
    if id.to_ascii_lowercase().starts_with("aqc-") {
        return bad("the `aqc-` prefix is the venue's");
    }
    Ok(())
}
