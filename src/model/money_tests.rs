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
    assert_eq!(Money::from_cents(123_450).format("$"), "$1,234.50");
    assert_eq!(Money::from_cents(-5_000).format("$"), "−$50.00");
    assert_eq!(Money::from_cents(7).format("€"), "€0.07");
    assert_eq!(Money::ZERO.format("$"), "$0.00");
    assert_eq!(Money::from_cents(100_000_000).format("$"), "$1,000,000.00");
    assert_eq!(Money::from_cents(MAX_CENTS).format("$"), "$999,999,999,999.99");
    assert_eq!(Money::from_cents(i64::MIN).format("$"), "−$92,233,720,368,547,758.08");

    assert_eq!(Money::from_cents(2_500).format_signed("$"), "+$25.00");
    assert_eq!(Money::from_cents(-2_500).format_signed("$"), "−$25.00");
    assert_eq!(Money::ZERO.format_signed("$"), "$0.00");

    assert_eq!(Money::from_cents(123_450).format_whole("$"), "$1,235");
    assert_eq!(Money::from_cents(123_449).format_whole("$"), "$1,234");
    assert_eq!(Money::from_cents(-5_050).format_whole("$"), "−$51");
    assert_eq!(Money::from_cents(-49).format_whole("$"), "$0");

    assert_eq!(Money::from_cents(-5).format_plain(), "-0.05");
    assert_eq!(Money::from_cents(123_450).format_plain(), "1234.50");
}

#[test]
fn formatted_amounts_parse_back() {
    for cents in [0, 1, -1, 99, 100, 123_456_789, -987_654_321, MAX_CENTS, -MAX_CENTS] {
        let m = Money::from_cents(cents);
        assert_eq!(Money::parse(&m.format("$"), "$"), Ok(m), "{}", m.format("$"));
        assert_eq!(Money::parse(&m.format_signed("$"), "$"), Ok(m));
        assert_eq!(Money::parse(&m.format_plain(), "$"), Ok(m));
    }
}

#[test]
fn compact() {
    let c = |cents: i64| Money::from_cents(cents).format_compact("$");
    assert_eq!(c(95_000), "$950");
    assert_eq!(c(1_250_000), "$12.5K");
    assert_eq!(c(100_000), "$1K");
    assert_eq!(c(45_000_000), "$450K");
    assert_eq!(c(125_000_000), "$1.25M");
    assert_eq!(c(-300_000_000_000), "−$3B");
    assert_eq!(c(crate::model::MAX_CENTS), "$1000B");
    assert_eq!(c(250_000_000_000_000), "$2.5T");
    assert_eq!(c(0), "$0");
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

    pub fn compact(cents: i64, symbol: &str) -> String {
        let units = cents.unsigned_abs() as f64 / 100.0;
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
        format!("{}{symbol}{digits}{suffix}", sign(cents))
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
        // The last two end in what a compact figure is trimmed of: only the figure is.
        for symbol in ["$", "\u{20ac}", "kr", "CHF", "", "Fr.", "R0"] {
            assert_eq!(m.format(symbol), plainly::format(cents, symbol), "format {cents}");
            assert_eq!(m.format_whole(symbol), plainly::whole(cents, symbol), "whole {cents}");
            assert_eq!(m.format_signed(symbol), plainly::signed(cents, symbol), "signed {cents}");
            assert_eq!(m.format_compact(symbol), plainly::compact(cents, symbol), "compact {cents}");
        }
        assert_eq!(group_thousands(cents.unsigned_abs()), plainly::grouped(cents.unsigned_abs()));
    }
    assert_eq!(group_thousands(u64::MAX), "18,446,744,073,709,551,615");
}
