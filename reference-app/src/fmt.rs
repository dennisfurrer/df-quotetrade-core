// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Number and time formatting with exact decimals, no floats.

use df_quotetrade_core::Dec;
use df_quotetrade_core::utils::Round;

/// `value` with exactly `places` decimals.
pub fn fixed(value: Dec, places: u32) -> String {
    let text = value.round(places, Round::Nearest).to_string();
    if places == 0 {
        return text;
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let fraction: String = fraction.chars().chain(std::iter::repeat('0')).take(places as usize).collect();
    format!("{whole}.{fraction}")
}

/// A price as the venue writes it, at least two places: `47400.72`, `0.0512`.
pub fn price(value: Dec) -> String {
    let text = value.to_string();
    let grouped = |text: &str| -> String {
        let (sign, digits) = text.strip_prefix('-').map_or(("", text), |rest| ("-", rest));
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let fraction = match fraction.len() {
            0 => "00".to_owned(),
            1 => format!("{fraction}0"),
            _ => fraction.to_owned(),
        };
        format!("{sign}{}.{fraction}", group(whole))
    };
    grouped(&text)
}

/// A price in dollars: `$47,400.72`, or `-` when there is none.
pub fn dollars(value: Option<Dec>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| format!("${}", price(value)))
}

/// A price rounded to exactly `places` decimals, grouped: `47,056.37`.
pub fn price_at(value: Dec, places: u32) -> String {
    let text = fixed(value, places);
    let (sign, digits) = text.strip_prefix('-').map_or(("", text.as_str()), |rest| ("-", rest));
    match digits.split_once('.') {
        Some((whole, fraction)) => format!("{sign}{}.{fraction}", group(whole)),
        None => format!("{sign}{}", group(digits)),
    }
}

/// The decimal places written in `value`: 2 for `47013.39`.
pub fn places(value: Dec) -> u32 {
    value.to_string().split_once('.').map_or(0, |(_, fraction)| fraction.len() as u32)
}

pub fn opt_price(value: Option<Dec>) -> String {
    value.map_or_else(|| "-".to_owned(), price)
}

/// A quantity as given: `0.024`, `1,066.792853`.
pub fn qty(value: Dec) -> String {
    let text = value.to_string();
    let (sign, digits) = text.strip_prefix('-').map_or(("", text.as_str()), |rest| ("-", rest));
    match digits.split_once('.') {
        Some((whole, fraction)) => format!("{sign}{}.{fraction}", group(whole)),
        None => format!("{sign}{}", group(digits)),
    }
}

/// A quantity to at most four places, for a narrow column: `715.8879`.
pub fn qty_short(value: Dec) -> String {
    qty(value.round(4, Round::Nearest))
}

/// Dollars to two places with thousands separators: `$1,234.50`, `-$3.10`.
pub fn usd(value: Dec) -> String {
    let fixed = fixed(value, 2);
    let (sign, digits) = fixed.strip_prefix('-').map_or(("", fixed.as_str()), |rest| ("-", rest));
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "00"));
    format!("{sign}${}.{fraction}", group(whole))
}

/// Dollars with an explicit sign: `+$1.20`, `-$3.10`.
pub fn signed_usd(value: Dec) -> String {
    match value.is_negative() {
        true => usd(value),
        false => format!("+{}", usd(value)),
    }
}

/// Basis points to one place: `18.2 bps`.
pub fn bps(value: Dec) -> String {
    format!("{} bps", fixed(value, 1))
}

pub fn count(value: impl std::fmt::Display) -> String {
    let text = value.to_string();
    match text.strip_prefix('-') {
        Some(rest) => format!("-{}", group(rest)),
        None => group(&text),
    }
}

fn group(digits: &str) -> String {
    let mut out = String::new();
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(character);
    }
    out
}

/// Unix milliseconds as a UTC date and time: `2026-11-20 14:03`.
pub fn time(ms: u64) -> String {
    let seconds = ms / 1_000;
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    let (year, month, day) = civil(days);
    format!("{year}-{month:02}-{day:02} {:02}:{:02}", rest / 3_600, (rest % 3_600) / 60)
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A fraction as a signed percentage to two places: `+1.23%`, `-0.40%`.
pub fn change(fraction: Dec) -> String {
    let percent = fraction.checked_mul(Dec::from_int(100)).unwrap_or(Dec::ZERO);
    match percent.is_negative() {
        true => format!("{}%", fixed(percent, 2)),
        false => format!("+{}%", fixed(percent, 2)),
    }
}

/// A large amount shortened: `1.23K`, `45.6M`, `7.89B`, and smaller ones to two places.
pub fn compact(value: Dec) -> String {
    let steps = [(1_000_000_000_i64, "B"), (1_000_000, "M"), (1_000, "K")];
    for (size, suffix) in steps {
        let size = Dec::from_int(size);
        if value.abs() >= size {
            let scaled = value.checked_div(size, 2, Round::Nearest).unwrap_or(Dec::ZERO);
            return format!("{}{suffix}", fixed(scaled, 2));
        }
    }
    fixed(value, 2)
}
