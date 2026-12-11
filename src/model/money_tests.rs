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
