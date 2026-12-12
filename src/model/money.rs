//! `Money`: an amount in integer cents, with parsing of what people type and display formatting.
//!
//! Never store or sum money as floating point. Projections compute in `f64` and come back
//! through [`Money::from_units_f64`], which rounds to the nearest cent.

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// The display minus sign (U+2212), which lines up with `+` in tabular figures. Parsing accepts
/// it as well as the ASCII hyphen.
pub const MINUS: char = '\u{2212}';

/// The largest amount the app accepts or formats safely: one trillion minus a cent.
pub const MAX_CENTS: i64 = 99_999_999_999_999;

/// An amount of money in cents. Liabilities are stored as positive amounts owed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Money(i64);

/// Why typed text is not an amount. [`fmt::Display`] gives the inline message to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseMoneyError {
    Empty,
    Invalid,
    TooManyDecimals,
    BadGrouping,
    TooLarge,
    /// [`Money::parse_non_negative`] got a negative amount.
    Negative,
}

impl fmt::Display for ParseMoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ParseMoneyError::Empty => "Enter an amount.",
            ParseMoneyError::Invalid => "Enter a number, like 1,234.50.",
            ParseMoneyError::TooManyDecimals => "Use at most two decimal places.",
            ParseMoneyError::BadGrouping => "Check the commas: use 1,234,567.89.",
            ParseMoneyError::TooLarge => "That amount is too large.",
            ParseMoneyError::Negative => "Enter a positive amount.",
        })
    }
}

impl std::error::Error for ParseMoneyError {}

impl Money {
    pub const ZERO: Money = Money(0);

    pub const fn from_cents(cents: i64) -> Money {
        Money(cents)
    }

    /// Whole units (dollars): `Money::from_units(12)` is 12.00.
    pub const fn from_units(units: i64) -> Money {
        Money(units.saturating_mul(100))
    }

    pub const fn cents(self) -> i64 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }

    pub const fn abs(self) -> Money {
        Money(self.0.saturating_abs())
    }

    /// The amount in whole units as a float, for charts and projections only.
    pub fn to_units_f64(self) -> f64 {
        self.0 as f64 / 100.0
    }

    /// A float amount in units rounded to the nearest cent (half away from zero), saturating at
    /// the representable range; non-finite input is zero. The one way back from `f64` maths.
    pub fn from_units_f64(units: f64) -> Money {
        if !units.is_finite() {
            return Money::ZERO;
        }
        let cents = (units * 100.0).round();
        Money(cents.clamp(-(MAX_CENTS as f64), MAX_CENTS as f64) as i64)
    }

    /// The change from `self` to `to` as a fraction of `|self|` (0.05 is +5%); `None` when `self`
    /// is zero.
    pub fn change_ratio(self, to: Money) -> Option<f64> {
        (self.0 != 0).then(|| (to.0 - self.0) as f64 / self.0.unsigned_abs() as f64)
    }

    /// Parses what people type: `1234.5`, `1,234.50`, `$1,234.50`, `-50`, `−$50`, `($50)`,
    /// `50 $`. `symbol` is the configured currency symbol, accepted before or after the number
    /// (and `$` is always accepted). At most two decimals; commas must group thousands.
    pub fn parse(input: &str, symbol: &str) -> Result<Money, ParseMoneyError> {
        let mut s = input.trim();
        if s.is_empty() {
            return Err(ParseMoneyError::Empty);
        }
        let mut negative = false;
        if let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
            negative = true;
            s = inner.trim();
        }
        // One sign at most, before or after the symbol ("-$5", "$-5"); "--5" stays invalid.
        let mut signed = false;
        let mut sign = |s: &mut &str| {
            if signed {
                return;
            }
            if let Some(r) = s.strip_prefix(['-', MINUS]) {
                negative = !negative;
                signed = true;
                *s = r.trim_start();
            } else if let Some(r) = s.strip_prefix('+') {
                signed = true;
                *s = r.trim_start();
            }
        };
        sign(&mut s);
        s = strip_symbol(s, symbol);
        sign(&mut s);
        if s.is_empty() {
            return Err(ParseMoneyError::Invalid);
        }
        let (whole, frac) = match s.split_once('.') {
            Some((w, f)) => (w, Some(f)),
            None => (s, None),
        };
        if whole.is_empty() && frac.is_none_or(str::is_empty) {
            return Err(ParseMoneyError::Invalid);
        }
        let digits = whole_digits(whole)?;
        let frac_cents = match frac {
            None => 0,
            Some(f) if !f.chars().all(|c| c.is_ascii_digit()) => return Err(ParseMoneyError::Invalid),
            Some(f) if f.len() > 2 => return Err(ParseMoneyError::TooManyDecimals),
            Some(f) => f.parse::<i64>().map_or(0, |v| if f.len() == 1 { v * 10 } else { v }),
        };
        let whole: i64 = if digits.is_empty() {
            0
        } else {
            digits.parse().map_err(|_| ParseMoneyError::TooLarge)?
        };
        let cents = whole
            .checked_mul(100)
            .and_then(|c| c.checked_add(frac_cents))
            .filter(|c| *c <= MAX_CENTS)
            .ok_or(ParseMoneyError::TooLarge)?;
        Ok(Money(if negative { -cents } else { cents }))
    }

    /// [`Money::parse`], refusing negative amounts (bills, contributions).
    pub fn parse_non_negative(input: &str, symbol: &str) -> Result<Money, ParseMoneyError> {
        let m = Money::parse(input, symbol)?;
        if m.is_negative() { Err(ParseMoneyError::Negative) } else { Ok(m) }
    }

    /// `$1,234.50`, `−$50.00`: grouped, two decimals, typographic minus before the symbol.
    pub fn format(self, symbol: &str) -> String {
        let sign = if self.0 < 0 { MINUS.to_string() } else { String::new() };
        format!("{sign}{symbol}{}", self.grouped_abs())
    }

    /// `$1,235`, `−$50`: rounded to whole units (half away from zero), for headline figures
    /// where cents are noise.
    pub fn format_whole(self, symbol: &str) -> String {
        let sign = if self.0 < 0 { MINUS.to_string() } else { String::new() };
        let abs = self.0.unsigned_abs();
        let units = abs / 100 + u64::from(abs % 100 >= 50);
        if units == 0 {
            return format!("{symbol}0");
        }
        format!("{sign}{symbol}{}", group_thousands(units))
    }

    /// `+$1,234.50` / `−$50.00` / `$0.00`: for changes and deltas.
    pub fn format_signed(self, symbol: &str) -> String {
        let sign = match self.0 {
            0 => "",
            c if c > 0 => "+",
            _ => "\u{2212}",
        };
        format!("{sign}{symbol}{}", self.grouped_abs())
    }

    /// `1234.50` / `-50.00`: what an amount field is prefilled with (no symbol or grouping, so
    /// it parses back unchanged and is easy to edit).
    pub fn format_plain(self) -> String {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        format!("{sign}{}.{:02}", abs / 100, abs % 100)
    }

    /// `$950`, `$12.5K`, `$1.25M`, `−$3B`: short labels for chart axes and dense summaries.
    pub fn format_compact(self, symbol: &str) -> String {
        let sign = if self.0 < 0 { MINUS.to_string() } else { String::new() };
        let units = self.0.unsigned_abs() as f64 / 100.0;
        let (value, suffix) = match units {
            u if u >= 1e12 => (u / 1e12, "T"),
            u if u >= 1e9 => (u / 1e9, "B"),
            u if u >= 1e6 => (u / 1e6, "M"),
            u if u >= 1e3 => (u / 1e3, "K"),
            u => (u, ""),
        };
        let mut digits = if suffix.is_empty() || value >= 100.0 {
            format!("{value:.0}")
        } else if value >= 10.0 {
            format!("{value:.1}")
        } else {
            format!("{value:.2}")
        };
        if digits.contains('.') {
            let trimmed = digits.trim_end_matches('0').trim_end_matches('.').len();
            digits.truncate(trimmed);
        }
        format!("{sign}{symbol}{digits}{suffix}")
    }

    /// `1,234.50` for the absolute value.
    fn grouped_abs(self) -> String {
        let abs = self.0.unsigned_abs();
        format!("{}.{:02}", group_thousands(abs / 100), abs % 100)
    }
}

/// `1234567` as `1,234,567`.
pub fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `s` without the currency symbol (or `$`) at either end, trimmed.
fn strip_symbol<'a>(s: &'a str, symbol: &str) -> &'a str {
    let symbol = symbol.trim();
    for sym in [symbol, "$"] {
        if sym.is_empty() {
            continue;
        }
        if let Some(r) = s.strip_prefix(sym) {
            return r.trim_start();
        }
        if let Some(r) = s.strip_suffix(sym) {
            return r.trim_end();
        }
    }
    s
}

/// The digits of the whole part, checking that any commas group thousands (`1,234,567`).
pub(super) fn whole_digits(whole: &str) -> Result<String, ParseMoneyError> {
    if !whole.chars().all(|c| c.is_ascii_digit() || c == ',') {
        return Err(ParseMoneyError::Invalid);
    }
    if whole.contains(',') {
        let mut groups = whole.split(',');
        let first = groups.next().unwrap_or_default();
        // `0,005` is a decimal comma, not grouping: no number's first group starts with 0.
        if first.is_empty() || first.len() > 3 || first.starts_with('0') || groups.any(|g| g.len() != 3) {
            return Err(ParseMoneyError::BadGrouping);
        }
    }
    Ok(whole.replace(',', ""))
}

impl Add for Money {
    type Output = Money;
    fn add(self, rhs: Money) -> Money {
        Money(self.0.saturating_add(rhs.0))
    }
}

impl Sub for Money {
    type Output = Money;
    fn sub(self, rhs: Money) -> Money {
        Money(self.0.saturating_sub(rhs.0))
    }
}

impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(self.0.saturating_neg())
    }
}

impl AddAssign for Money {
    fn add_assign(&mut self, rhs: Money) {
        *self = *self + rhs;
    }
}

impl SubAssign for Money {
    fn sub_assign(&mut self, rhs: Money) {
        *self = *self - rhs;
    }
}

impl Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, Add::add)
    }
}

impl<'a> Sum<&'a Money> for Money {
    fn sum<I: Iterator<Item = &'a Money>>(iter: I) -> Money {
        iter.copied().sum()
    }
}

#[cfg(test)]
#[path = "money_tests.rs"]
mod tests;
