//! Parsing and formatting annual projection rates in basis points.

use std::fmt;

/// The largest rate either way, in basis points: ±50% a year. Anything beyond is a typo.
pub const MAX_RATE_BP: i32 = 5_000;

/// Why a typed rate was refused. `Display` is the inline message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateError {
    Empty,
    Invalid,
    TooManyDecimals,
    OutOfRange,
}

impl fmt::Display for RateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RateError::Empty => "Enter a rate, like 6.5.",
            RateError::Invalid => "Enter a number, like 6.5 or −12.",
            RateError::TooManyDecimals => "Use at most two decimal places.",
            RateError::OutOfRange => "Enter a rate between −50% and 50%.",
        })
    }
}

/// Parses a yearly percent as typed (`6.5`, `6.5%`, `-12`, `−1.25`, `+3`) into basis points.
pub fn parse_rate(input: &str) -> Result<i32, RateError> {
    let mut s = input.trim();
    if s.is_empty() {
        return Err(RateError::Empty);
    }
    s = s.strip_suffix('%').map_or(s, str::trim_end);
    let mut negative = false;
    if let Some(r) = s.strip_prefix(['-', super::MINUS]) {
        negative = true;
        s = r.trim_start();
    } else if let Some(r) = s.strip_prefix('+') {
        s = r.trim_start();
    }
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    let digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && frac.is_empty()) || !digits(whole) || !digits(frac) {
        return Err(RateError::Invalid);
    }
    if frac.len() > 2 {
        return Err(RateError::TooManyDecimals);
    }
    if whole.len() > 4 {
        return Err(RateError::OutOfRange);
    }
    let whole: i32 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| RateError::Invalid)? };
    let frac: i32 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i32>().map_err(|_| RateError::Invalid)? * 10,
        _ => frac.parse().map_err(|_| RateError::Invalid)?,
    };
    let bp = whole * 100 + frac;
    if bp > MAX_RATE_BP {
        return Err(RateError::OutOfRange);
    }
    Ok(if negative { -bp } else { bp })
}

/// A rate for an input field: `6.5`, `-12`, `0`, `6.25` (no `%`, ASCII minus, so it parses back).
pub fn format_rate(bp: i32) -> String {
    let sign = if bp < 0 { "-" } else { "" };
    let abs = bp.unsigned_abs();
    let (whole, frac) = (abs / 100, abs % 100);
    match frac {
        0 => format!("{sign}{whole}"),
        f if f % 10 == 0 => format!("{sign}{whole}.{}", f / 10),
        f => format!("{sign}{whole}.{f:02}"),
    }
}

/// A rate for reading: `6.5%`, `−12%`.
pub fn format_rate_percent(bp: i32) -> String {
    let body = format!("{}%", format_rate(bp.saturating_abs()));
    if bp < 0 { format!("{}{body}", super::MINUS) } else { body }
}
