//! `Money`: an amount in integer cents, with parsing of what people type and display formatting.
//!
//! Never store or sum money as floating point. Projections compute in `f64` and come back
//! through [`Money::from_units_f64`], which rounds to the nearest cent.

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

use super::money_fmt::{MASK, MoneyFmt};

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

    /// Whether the amount reads as zero in whole units (`$0`: under half a unit either way, as
    /// [`Money::format_whole`] rounds). Such a figure takes no gain or loss colour and no minus.
    pub const fn reads_zero_whole(self) -> bool {
        self.0.unsigned_abs() < 50
    }

    /// Whether the amount reads below zero in whole units: negative and not `$0` as shown.
    pub const fn is_negative_whole(self) -> bool {
        self.0 < 0 && !self.reads_zero_whole()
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
        // In i128: no two amounts' difference overflows it.
        (self.0 != 0).then(|| (i128::from(to.0) - i128::from(self.0)) as f64 / self.0.unsigned_abs() as f64)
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
        let mut bracketed = false;
        if let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
            negative = true;
            bracketed = true;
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
        // Brackets already say negative: a sign inside them as well ("(-50)", "(−$50)") is
        // refused, as two signs are, rather than read one way or the other.
        if s.is_empty() || (bracketed && signed) {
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
    /// Returns [`MASK`] when `fmt.is_hidden()`.
    pub fn format(self, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() {
            return MASK.to_owned();
        }
        self.format_unmasked(fmt.currency_symbol())
    }

    /// Always-unmasked `$1,234.50` / `−$50.00` (for explicit non-display callers).
    pub fn format_unmasked(self, symbol: &str) -> String {
        let mut out = String::with_capacity(symbol.len() + 28);
        if self.0 < 0 {
            out.push(MINUS);
        }
        out.push_str(symbol);
        push_grouped_cents(&mut out, self.0.unsigned_abs());
        out
    }

    /// `$1,235`, `−$50`: rounded to whole units (half away from zero), for headline figures
    /// where cents are noise. Returns [`MASK`] when `fmt.is_hidden()`.
    pub fn format_whole(self, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() {
            return MASK.to_owned();
        }
        let symbol = fmt.currency_symbol();
        let abs = self.0.unsigned_abs();
        let units = abs / 100 + u64::from(abs % 100 >= 50);
        let mut out = String::with_capacity(symbol.len() + 28);
        // Nothing is neither more nor less than nothing: `$0`, never `−$0`.
        if self.0 < 0 && units != 0 {
            out.push(MINUS);
        }
        out.push_str(symbol);
        push_grouped(&mut out, units);
        out
    }

    /// `+$1,234.50` / `−$50.00` / `$0.00`: for changes and deltas. Returns [`MASK`] when
    /// `fmt.is_hidden()`.
    pub fn format_signed(self, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() {
            return MASK.to_owned();
        }
        let symbol = fmt.currency_symbol();
        let mut out = String::with_capacity(symbol.len() + 28);
        match self.0 {
            0 => {}
            c if c > 0 => out.push('+'),
            _ => out.push(MINUS),
        }
        out.push_str(symbol);
        push_grouped_cents(&mut out, self.0.unsigned_abs());
        out
    }

    /// `1234.50` / `-50.00`: what an amount field is prefilled with (no symbol or grouping, so
    /// it parses back unchanged and is easy to edit).
    pub fn format_plain(self) -> String {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        format!("{sign}{}.{:02}", abs / 100, abs % 100)
    }

    /// `1234.50` / `−50.00`: ungrouped text with the typographic minus, for prefilling
    /// balance columns (`AmountDraft::grouped`).
    pub fn format_plain_signed(self) -> String {
        let sign = if self.0 < 0 { "\u{2212}" } else { "" };
        let abs = self.0.unsigned_abs();
        format!("{sign}{}.{:02}", abs / 100, abs % 100)
    }

    /// `$950`, `$12.5K`, `$1.25M`, `−$3B`: short labels for chart axes and dense summaries.
    ///
    /// Three significant figures at most (two decimals under 10 of a unit, one under 100, none
    /// from 100; whole units below a thousand), rounded half away from zero like every other
    /// figure in Money (`$2.50` is `$3`), trailing zeros dropped. A figure that rounds up to a
    /// thousand of its unit is written in the next one (`$999,950` is `$1M`, never `$1000K`),
    /// and one that rounds to nothing has no minus (`$0`, never `−$0`).
    /// Returns [`MASK`] when `fmt.is_hidden()`.
    pub fn format_compact(self, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() {
            return MASK.to_owned();
        }
        let symbol = fmt.currency_symbol();
        let (shown, decimals, suffix) = compact_parts(self.0.unsigned_abs());
        let mut out = String::with_capacity(symbol.len() + 16);
        if self.0 < 0 && shown != 0 {
            out.push(MINUS);
        }
        out.push_str(symbol);
        let scale = 10u128.pow(decimals);
        push_grouped(&mut out, (shown / scale) as u64);
        let frac = shown % scale;
        if frac != 0 {
            let mut digits = format!("{frac:0width$}", width = decimals as usize);
            while digits.ends_with('0') {
                digits.pop();
            }
            out.push('.');
            out.push_str(&digits);
        }
        out.push_str(suffix);
        out
    }
}

/// The units a compact figure may be written in: cents per unit and the suffix.
const COMPACT_UNITS: [(u128, &str); 5] =
    [(100, ""), (100_000, "K"), (100_000_000, "M"), (100_000_000_000, "B"), (100_000_000_000_000, "T")];

/// A compact figure for `cents` (an absolute amount): the figure shown as an integer of
/// `decimals` decimal places, and its suffix. Integer arithmetic throughout, so a tie rounds
/// half away from zero exactly.
fn compact_parts(cents: u64) -> (u128, u32, &'static str) {
    let cents = u128::from(cents);
    // The largest unit the amount reaches (whole units below a thousand).
    let mut unit = COMPACT_UNITS.iter().rposition(|(per, _)| cents >= *per).unwrap_or(0);
    loop {
        let (per, suffix) = COMPACT_UNITS[unit];
        let decimals = match () {
            _ if unit == 0 || cents >= per * 100 => 0,
            _ if cents >= per * 10 => 1,
            _ => 2,
        };
        let scale = 10u128.pow(decimals);
        let scaled = cents * scale;
        let shown = scaled / per + u128::from((scaled % per) * 2 >= per);
        // Rounded up to a thousand of this unit: the next unit says it in fewer digits.
        if shown >= 1000 * scale && unit + 1 < COMPACT_UNITS.len() {
            unit += 1;
            continue;
        }
        return (shown, decimals, suffix);
    }
}

/// Appends `1,234.50` for `cents`.
fn push_grouped_cents(out: &mut String, cents: u64) {
    push_grouped(out, cents / 100);
    let part = (cents % 100) as u8;
    out.push('.');
    out.push(char::from(b'0' + part / 10));
    out.push(char::from(b'0' + part % 10));
}

/// Appends `n` grouped in thousands (`1,234,567`), straight into `out`: an amount is written
/// hundreds of times a frame, and each used to build three or four strings on the way.
fn push_grouped(out: &mut String, n: u64) {
    // A `u64` has at most twenty digits; they come out lowest first.
    let mut digits = [0u8; 20];
    let mut len = 0;
    let mut rest = n;
    loop {
        digits[len] = b'0' + (rest % 10) as u8;
        len += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    for place in (0..len).rev() {
        out.push(char::from(digits[place]));
        if place > 0 && place % 3 == 0 {
            out.push(',');
        }
    }
}

/// `1234567` as `1,234,567`.
pub fn group_thousands(n: u64) -> String {
    let mut out = String::with_capacity(26);
    push_grouped(&mut out, n);
    out
}

/// Whether an amount as typed has a symbol of its own: the book's, or the `$` that is always
/// accepted ([`Money::parse`]).
pub fn has_symbol(typed: &str, symbol: &str) -> bool {
    let symbol = symbol.trim();
    typed.contains('$') || (!symbol.is_empty() && typed.contains(symbol))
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
