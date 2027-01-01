//! A quote remains a JSON number, just as it was in earlier books. Keep its digits through
//! the refresh and the verified write, including when the service uses scientific notation.
//! Only this one field needs the original JSON token. Other numbers in a book are unchanged.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;

use crate::model::{MASK, MAX_CENTS, Money, MoneyFmt};

#[derive(Clone, Debug, Serialize)]
#[serde(transparent)]
pub struct Price(Box<RawValue>);

impl PartialEq for Price {
    fn eq(&self, other: &Self) -> bool {
        self.0.get() == other.0.get()
    }
}

fn nonzero_mantissa(token: &str) -> bool {
    token.bytes().take_while(|c| !matches!(c, b'e' | b'E')).any(|d| matches!(d, b'1'..=b'9'))
}

impl<'de> Deserialize<'de> for Price {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = Box::<RawValue>::deserialize(d)?;
        // Keep the same finite, nonnegative range as before. Never use this approximation
        // in the multiplication: adjacent decimal quotes can be the very same f64.
        // Older books could contain -0.0. Accept a signed zero, never a tiny negative
        // rounded to zero by the display conversion.
        let negative = raw.get().strip_prefix('-').is_some_and(nonzero_mantissa);
        if negative || !raw.get().parse::<f64>().is_ok_and(f64::is_finite) {
            return Err(serde::de::Error::custom("expected a nonnegative price"));
        }
        Ok(Self(raw))
    }
}

impl Price {
    /// Test and scene fixtures only. Service responses and books deserialize directly.
    pub fn sample(value: f64) -> Self {
        serde_json::from_str(&value.to_string()).expect("finite nonnegative sample price")
    }

    pub fn is_zero(&self) -> bool {
        !nonzero_mantissa(self.0.get())
    }

    /// Comparison is to eight places. Keep the ninth digit until the display
    /// precision is known so a price just below a half cent never rounds twice.
    fn billionths(&self) -> u128 {
        multiply(self.0.get().trim_start_matches('-'), 1_000_000_000)
    }

    pub fn to_eight_places(&self) -> u128 {
        self.billionths().saturating_add(5) / 10
    }

    /// Show cents, or four significant digits at up to eight places for a coin
    /// worth less than one unit. Use the same half-up rule as the holding value.
    pub fn words(&self, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() {
            return MASK.to_owned();
        }
        let symbol = fmt.currency_symbol();
        let scaled = self.billionths();
        if scaled >= 1_000_000_000 || self.is_zero() {
            return round_cents(scaled, 10_000_000).format(fmt);
        }
        if scaled < 5 {
            return format!("under {symbol}0.00000001");
        }
        let places = (12 - scaled.ilog10()).min(8);
        let step = 10_u128.pow(9 - places);
        let rounded = (scaled + step / 2) / step;
        let scale = 10_u128.pow(places);
        let fraction = format!("{:0width$}", rounded % scale, width = places as usize);
        format!("{symbol}{}.{:0<2}", rounded / scale, fraction.trim_end_matches('0'))
    }

    /// Quantity is in hundred-millionths of a share, coin, ounce or gram. Multiply it by
    /// ten so that both divisors are even integers: 10⁷ for cents, 31.1034768 × 10⁷ for
    /// grams priced per troy ounce. Thus even the exact half-cent boundary is an integer
    /// before division. We only need the floor of the product to round once at that boundary.
    pub fn value(&self, quantity: u64, grams: bool) -> Money {
        let denominator = if grams { 311_034_768 } else { 10_000_000 };
        let product = multiply(self.0.get().trim_start_matches('-'), u128::from(quantity) * 10);
        round_cents(product, denominator)
    }
}

fn round_cents(product: u128, denominator: u128) -> Money {
    let cents = product.saturating_add(denominator / 2) / denominator;
    Money::from_cents(cents.min(MAX_CENTS as u128) as i64)
}

/// Floor of a nonnegative decimal times a small integer. Work from right to left on the
/// fractional digits, carrying the whole part at each step. The carry never exceeds the
/// multiplier, however long the quote. Saturation of the whole part only occurs far beyond
/// the maximum representable holding. No allocation or loop depends on the exponent.
fn multiply(decimal: &str, factor: u128) -> u128 {
    let (mantissa, exponent) = decimal.split_once(['e', 'E']).map_or((decimal, 0), |(m, e)| {
        (m, e.parse::<i64>().unwrap_or(if e.starts_with('-') { i64::MIN } else { i64::MAX }))
    });
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{integer}{fraction}");
    let point = (integer.len() as i64).saturating_add(exponent);
    let (whole, frac) = digits.split_at(point.clamp(0, digits.len() as i64) as usize);
    let integer = whole.bytes().fold(0_u128, |n, d| n.saturating_mul(10).saturating_add(u128::from(d - b'0')));
    let carry = frac.bytes().rev().fold(0_u128, |n, d| (n + u128::from(d - b'0') * factor) / 10);
    let trailing = (point - whole.len() as i64).clamp(0, 39) as u32;
    let leading = point.saturating_neg().clamp(0, 39) as u32;
    integer.saturating_mul(factor).saturating_mul(10_u128.saturating_pow(trailing))
        .saturating_add(carry / 10_u128.saturating_pow(leading))
}
