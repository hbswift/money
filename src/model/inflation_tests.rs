use super::*;

#[test]
fn expected_in_ten_years_at_three_percent_matches_the_design() {
    assert_eq!(real(Money::from_cents(155_156_321), 120, 300), Money::from_cents(115_450_874));
    assert_eq!(real(Money::from_cents(120_564_010), 120, 300), Money::from_cents(89_710_946));
    assert_eq!(real(Money::from_cents(202_297_871), 120, 300), Money::from_cents(150_528_615));
    assert_eq!(real(Money::from_cents(100_000), 120, 300), Money::from_cents(74_409));
    assert_eq!(real(Money::from_cents(100_000), 120, 0), Money::from_cents(100_000));
}

#[test]
fn rates_are_read_and_said_as_the_design_writes_them() {
    assert_eq!(rate_words(300), "3% a year");
    assert_eq!(rate_words(250), "2.5% a year");
    assert_eq!(rate_words(225), "2.25% a year");
    assert_eq!(parse_rate("2.5"), Ok(250));
    assert_eq!(parse_rate(" 3 % "), Ok(300));
    assert_eq!(parse_rate("20.01"), Err("Enter a rate from 0 to 20."));
    assert_eq!(parse_rate("101"), Err("Enter a percentage from 0 to 100."));
    assert_eq!(parse_rate("1.234"), Err("Use at most two decimal places."));
    assert_eq!(parse_rate("-1"), Err("Enter a percentage, like 6.2."));
    assert_eq!(parse_rate(""), Err("Enter a percentage, like 6.2."));
}
