use super::*;

fn p(s: &str) -> Result<i64, ParseMoneyError> {
    Money::parse(s, "$").map(Money::cents)
}

#[test]
fn parses_what_people_type() {
    assert_eq!(p("1234.5"), Ok(123_450));
    assert_eq!(p("1,234.50"), Ok(123_450));
    assert_eq!(p("$1,234.50"), Ok(123_450));
    assert_eq!(p("  $ 1,234.50 "), Ok(123_450));
    assert_eq!(p("-50"), Ok(-5_000));
    assert_eq!(p("−50"), Ok(-5_000));
    assert_eq!(p("-$50"), Ok(-5_000));
    assert_eq!(p("$-50"), Ok(-5_000));
    assert_eq!(p("($50.25)"), Ok(-5_025));
    assert_eq!(p("+7"), Ok(700));
    assert_eq!(p("50 $"), Ok(5_000));
    assert_eq!(p(".5"), Ok(50));
    assert_eq!(p("12."), Ok(1_200));
    assert_eq!(p("0"), Ok(0));
    assert_eq!(p("0.07"), Ok(7));
    assert_eq!(p("1,000,000"), Ok(100_000_000));
    assert_eq!(p("999,999,999,999.99"), Ok(MAX_CENTS));
}

#[test]
fn rejects_the_rest_with_a_reason() {
    assert_eq!(p(""), Err(ParseMoneyError::Empty));
    assert_eq!(p("   "), Err(ParseMoneyError::Empty));
    assert_eq!(p("$"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("-"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("."), Err(ParseMoneyError::Invalid));
    assert_eq!(p("abc"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("12a"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("1.2.3"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("1e5"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("--5"), Err(ParseMoneyError::Invalid));
    // Brackets are the minus: a sign inside them too is two signs (it read as +50).
    assert_eq!(p("(-50)"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("(−$50.25)"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("($-50)"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("(+50)"), Err(ParseMoneyError::Invalid));
    assert_eq!(Money::parse_non_negative("(-50)", "$"), Err(ParseMoneyError::Invalid));
    assert_eq!(p("1.234"), Err(ParseMoneyError::TooManyDecimals));
    assert_eq!(p("1,23"), Err(ParseMoneyError::BadGrouping));
    assert_eq!(p("12,34,567"), Err(ParseMoneyError::BadGrouping));
    assert_eq!(p(",123"), Err(ParseMoneyError::BadGrouping));
    assert_eq!(p("1234,567"), Err(ParseMoneyError::BadGrouping));
    assert_eq!(p("1,000,000,000,000"), Err(ParseMoneyError::TooLarge));
    assert_eq!(p("99999999999999999999999"), Err(ParseMoneyError::TooLarge));
    // Every error has a message to show inline.
    assert_eq!(ParseMoneyError::TooManyDecimals.to_string(), "Use at most two decimal places.");
}

#[test]
fn other_currency_symbols() {
    assert_eq!(Money::parse("€12.30", "€").map(Money::cents), Ok(1_230));
    assert_eq!(Money::parse("12.30 kr", "kr").map(Money::cents), Ok(1_230));
    assert_eq!(Money::parse("$5", "€").map(Money::cents), Ok(500), "$ is always accepted");
    assert_eq!(Money::parse("£5", "€"), Err(ParseMoneyError::Invalid));
}

#[test]
fn non_negative_parse() {
    assert_eq!(Money::parse_non_negative("-1", "$"), Err(ParseMoneyError::Negative));
    assert_eq!(Money::parse_non_negative("0", "$"), Ok(Money::ZERO));
}

#[test]
fn formats() {
    assert_eq!(Money::from_cents(123_450).format(crate::model::MoneyFmt::visible("$")), "$1,234.50");
    assert_eq!(Money::from_cents(-5_000).format(crate::model::MoneyFmt::visible("$")), "−$50.00");
    assert_eq!(Money::from_cents(7).format(crate::model::MoneyFmt::visible("€")), "€0.07");
    assert_eq!(Money::ZERO.format(crate::model::MoneyFmt::visible("$")), "$0.00");
    assert_eq!(Money::from_cents(100_000_000).format(crate::model::MoneyFmt::visible("$")), "$1,000,000.00");
    assert_eq!(Money::from_cents(MAX_CENTS).format(crate::model::MoneyFmt::visible("$")), "$999,999,999,999.99");
    assert_eq!(Money::from_cents(i64::MIN).format(crate::model::MoneyFmt::visible("$")), "−$92,233,720,368,547,758.08");

    assert_eq!(Money::from_cents(2_500).format_signed(crate::model::MoneyFmt::visible("$")), "+$25.00");
    assert_eq!(Money::from_cents(-2_500).format_signed(crate::model::MoneyFmt::visible("$")), "−$25.00");
    assert_eq!(Money::ZERO.format_signed(crate::model::MoneyFmt::visible("$")), "$0.00");

    assert_eq!(Money::from_cents(123_450).format_whole(crate::model::MoneyFmt::visible("$")), "$1,235");
    assert_eq!(Money::from_cents(123_449).format_whole(crate::model::MoneyFmt::visible("$")), "$1,234");
    assert_eq!(Money::from_cents(-5_050).format_whole(crate::model::MoneyFmt::visible("$")), "−$51");
    assert_eq!(Money::from_cents(-49).format_whole(crate::model::MoneyFmt::visible("$")), "$0");

    assert_eq!(Money::from_cents(-5).format_plain(), "-0.05");
    assert_eq!(Money::from_cents(123_450).format_plain(), "1234.50");
}

#[test]
fn formatted_amounts_parse_back() {
    for cents in [0, 1, -1, 99, 100, 123_456_789, -987_654_321, MAX_CENTS, -MAX_CENTS] {
        let m = Money::from_cents(cents);
        assert_eq!(Money::parse(&m.format(crate::model::MoneyFmt::visible("$")), "$"), Ok(m), "{}", m.format(crate::model::MoneyFmt::visible("$")));
        assert_eq!(Money::parse(&m.format_signed(crate::model::MoneyFmt::visible("$")), "$"), Ok(m));
        assert_eq!(Money::parse(&m.format_plain(), "$"), Ok(m));
    }
}

#[test]
fn compact() {
    let c = |cents: i64| Money::from_cents(cents).format_compact(crate::model::MoneyFmt::visible("$"));
    assert_eq!(c(95_000), "$950");
    assert_eq!(c(1_250_000), "$12.5K");
    assert_eq!(c(100_000), "$1K");
    assert_eq!(c(45_000_000), "$450K");
    assert_eq!(c(125_000_000), "$1.25M");
    assert_eq!(c(-300_000_000_000), "−$3B");
    assert_eq!(c(crate::model::MAX_CENTS), "$1T");
    assert_eq!(c(250_000_000_000_000), "$2.5T");
    assert_eq!(c(0), "$0");
}

#[test]
fn compact_rolls_over_rounds_half_away_and_never_reads_minus_nothing() {
    let c = |cents: i64| Money::from_cents(cents).format_compact(crate::model::MoneyFmt::visible("$"));
    // A figure that rounds to a thousand of its unit is the next unit.
    assert_eq!(c(99_999), "$1K");
    assert_eq!(c(99_950), "$1K");
    assert_eq!(c(99_949), "$999");
    assert_eq!(c(99_995_000), "$1M");
    assert_eq!(c(99_949_999), "$999K");
    assert_eq!(c(99_950_000), "$1M");
    assert_eq!(c(99_999_500_000), "$1B");
    assert_eq!(c(-99_999_500_000), "−$1B");
    assert_eq!(c(99_999_999_000_000), "$1T");
    // The next unit's precision applies on the way up: $9,995 is $10K, $99,950 is $100K.
    assert_eq!(c(999_500), "$10K");
    assert_eq!(c(9_995_000), "$100K");
    // Ties round half away from zero, as `format_whole` does.
    assert_eq!(c(250), "$3");
    assert_eq!(c(250), Money::from_cents(250).format_whole(crate::model::MoneyFmt::visible("$")));
    assert_eq!(c(-250), "−$3");
    assert_eq!(c(350), "$4");
    assert_eq!(c(1_225_000), "$12.3K");
    assert_eq!(c(122_500), "$1.23K");
    // Nothing is never written with a minus.
    assert_eq!(c(-10), "$0");
    assert_eq!(c(-49), "$0");
    assert_eq!(c(-50), "−$1");
    assert_eq!(c(i64::MIN), format!("−${}T", group_thousands(92_234)));
}

#[test]
fn compact_is_within_half_its_last_digit_of_the_amount() {
    // An independent check over every magnitude: the figure, read back, is the amount to
    // within half a step of its last place, and only a trillion or more has four digits.
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    for i in 0..20_000 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let cents = ((seed >> 1) as i64) >> (i % 62);
        let shown = Money::from_cents(cents).format_compact(crate::model::MoneyFmt::visible("$"));
        let body = shown.trim_start_matches(MINUS).trim_start_matches('$');
        let (digits, unit) = match body.chars().last() {
            Some('K') => (&body[..body.len() - 1], 1e3),
            Some('M') => (&body[..body.len() - 1], 1e6),
            Some('B') => (&body[..body.len() - 1], 1e9),
            Some('T') => (&body[..body.len() - 1], 1e12),
            _ => (body, 1.0),
        };
        let value: f64 = digits.replace(',', "").parse().unwrap();
        let places = digits.split_once('.').map_or(0, |(_, f)| f.len()) as i32;
        let step = unit * 10f64.powi(-places);
        let units = cents.unsigned_abs() as f64 / 100.0;
        assert!((value * unit - units).abs() <= step / 2.0 * (1.0 + 1e-9) + units * 1e-12, "{cents} as {shown}");
        if unit < 1e12 {
            assert!(value < 1000.0, "{cents} as {shown}");
        }
        assert_eq!(shown.starts_with(MINUS), cents < 0 && value != 0.0, "{cents} as {shown}");
    }
}

#[test]
fn change_ratio_never_overflows() {
    let r = Money::from_cents(i64::MIN / 2 - 10).change_ratio(Money::from_cents(i64::MAX / 2 + 10));
    assert!(r.is_some_and(|r| r > 1.9 && r < 2.1), "{r:?}");
    let r = Money::from_cents(-2).change_ratio(Money::from_cents(i64::MAX));
    assert!(r.is_some_and(|r| r > 4e18), "{r:?}");
    let r = Money::from_cents(i64::MAX).change_ratio(Money::from_cents(i64::MIN));
    assert!(r.is_some_and(|r| (r + 2.0).abs() < 1e-9), "{r:?}");
}

#[test]
fn arithmetic_saturates_and_sums() {
    let a = Money::from_cents(150);
    let b = Money::from_cents(-50);
    assert_eq!(a + b, Money::from_cents(100));
    assert_eq!(a - b, Money::from_cents(200));
    assert_eq!(-a, Money::from_cents(-150));
    assert_eq!([a, b, a].iter().sum::<Money>(), Money::from_cents(250));
    assert_eq!(Money::from_cents(i64::MAX) + a, Money::from_cents(i64::MAX));
    assert_eq!(-Money::from_cents(i64::MIN), Money::from_cents(i64::MAX));
}

#[test]
fn float_edges_round_to_cents() {
    assert_eq!(Money::from_units_f64(1.125), Money::from_cents(113), "half rounds away from zero");
    assert_eq!(Money::from_units_f64(-1.125), Money::from_cents(-113));
    assert_eq!(Money::from_units_f64(0.004), Money::ZERO);
    assert_eq!(Money::from_units_f64(f64::NAN), Money::ZERO);
    assert_eq!(Money::from_units_f64(1e30), Money::from_cents(MAX_CENTS));
    assert_eq!(Money::from_cents(12_345).to_units_f64(), 123.45);
}

#[test]
fn change_ratio() {
    let r = Money::from_cents(10_000).change_ratio(Money::from_cents(11_000));
    assert!((r.unwrap_or_default() - 0.10).abs() < 1e-12);
    let r = Money::from_cents(-10_000).change_ratio(Money::from_cents(-5_000));
    assert!((r.unwrap_or_default() - 0.50).abs() < 1e-12, "a rise from a negative base is positive");
    assert_eq!(Money::ZERO.change_ratio(Money::from_cents(5)), None);
}

#[test]
fn serializes_as_plain_cents() {
    let json = serde_json::to_string(&Money::from_cents(-1234)).unwrap_or_default();
    assert_eq!(json, "-1234");
    let back: Money = serde_json::from_str("99").unwrap_or_default();
    assert_eq!(back, Money::from_cents(99));
}

/// The formats as they were first written (a string built per part), kept here as the
/// reference the one-string versions are checked against.
mod plainly {
    use super::MINUS;

    pub fn grouped(n: u64) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(ch);
        }
        out
    }

    fn sign(cents: i64) -> String {
        if cents < 0 { MINUS.to_string() } else { String::new() }
    }

    pub fn format(cents: i64, symbol: &str) -> String {
        let abs = cents.unsigned_abs();
        format!("{}{symbol}{}.{:02}", sign(cents), grouped(abs / 100), abs % 100)
    }

    pub fn whole(cents: i64, symbol: &str) -> String {
        let abs = cents.unsigned_abs();
        let units = abs / 100 + u64::from(abs % 100 >= 50);
        if units == 0 { format!("{symbol}0") } else { format!("{}{symbol}{}", sign(cents), grouped(units)) }
    }

    pub fn signed(cents: i64, symbol: &str) -> String {
        let abs = cents.unsigned_abs();
        let plus = if cents > 0 { "+" } else { "" };
        format!("{plus}{}{symbol}{}.{:02}", sign(cents), grouped(abs / 100), abs % 100)
    }
}

#[test]
fn every_format_reads_as_it_did_when_built_part_by_part() {
    // The edges of every digit count and of every rounding and compact step, both signs, and
    // a spread in between.
    let mut amounts: Vec<i64> = vec![0, i64::MAX, i64::MIN, i64::MIN + 1, MAX_CENTS, -MAX_CENTS];
    let mut power: i64 = 1;
    for _ in 0..19 {
        for near in [-51, -50, -49, -1, 0, 1, 49, 50, 51] {
            for scale in [1, 5, 9] {
                let n = power.saturating_mul(scale).saturating_add(near);
                amounts.extend([n, -n]);
            }
        }
        power = power.saturating_mul(10);
    }
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in 0..20_000 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        // Every magnitude, not only the largest: fewer bits kept as `i` goes round.
        amounts.push((seed as i64) >> (i % 60));
    }
    for cents in amounts {
        let m = Money::from_cents(cents);
            for symbol in ["$", "\u{20ac}", "kr", "CHF", "", "Fr.", "R0"] {
            assert_eq!(m.format(crate::model::MoneyFmt::visible(symbol)), plainly::format(cents, symbol), "format {cents}");
            assert_eq!(m.format_whole(crate::model::MoneyFmt::visible(symbol)), plainly::whole(cents, symbol), "whole {cents}");
            assert_eq!(m.format_signed(crate::model::MoneyFmt::visible(symbol)), plainly::signed(cents, symbol), "signed {cents}");
        }
        assert_eq!(group_thousands(cents.unsigned_abs()), plainly::grouped(cents.unsigned_abs()));
    }
    assert_eq!(group_thousands(u64::MAX), "18,446,744,073,709,551,615");
}

#[test]
fn hidden_fmt_masks_every_formatter_to_six_dots() {
    use super::super::{MASK, MoneyFmt};
    assert_eq!(MASK.chars().count(), 6);
    for symbol in ["$", "€", "CHF", "kr", ""] {
        let hidden = MoneyFmt::new(symbol, true);
        assert!(hidden.is_hidden());
        assert!(hidden.without_symbol().is_hidden());
        assert!(hidden.to_owned().is_hidden());
        for cents in [-MAX_CENTS, -123_456, -50, -1, 0, 1, 50, 123_456, MAX_CENTS] {
            let m = Money::from_cents(cents);
            assert_eq!(m.format(hidden), MASK);
            assert_eq!(m.format_whole(hidden), MASK);
            assert_eq!(m.format_signed(hidden), MASK);
            assert_eq!(m.format_compact(hidden), MASK);
            assert_eq!(hidden.format_prefixed("+", m), MASK);
            assert_eq!(hidden.format_prefixed("\u{2212}", m), MASK);
        }
        assert_eq!(hidden.mask_text("42.5%"), MASK);
        assert_eq!(hidden.mask_with(|| "12.3%".into()), MASK);
        // Unmasked helpers still work for saving, CSV export, and prefilling input drafts.
        let m = Money::from_cents(-123_456);
        assert_eq!(m.format_plain(), "-1234.56");
        assert_eq!(m.format_plain_signed(), "\u{2212}1234.56");
        assert_eq!(m.format_unmasked("$"), "\u{2212}$1,234.56");
    }
    let visible = MoneyFmt::visible("$");
    assert!(!visible.is_hidden());
    assert_eq!(visible.format_prefixed("+", Money::from_cents(500)), "+$5.00");
    assert_eq!(visible.mask_text("42.5%"), "42.5%");
}
