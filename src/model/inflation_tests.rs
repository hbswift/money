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

#[test]
fn the_households_scenarios_in_todays_money() {
    let d = crate::model::household::household();
    let all = d.project_all(10);
    let ends: Vec<i64> = all.iter().map(|p| p.in_todays_money(300).end().net_worth.cents()).collect();
    assert_eq!(ends, [89_710_946, 115_450_874, 150_528_615]);
    let expected = all[1].in_todays_money(300);
    let million = Money::from_units(1_000_000);
    let first = expected.points.iter().position(|t| t.net_worth >= million).unwrap_or(0);
    let at = d.latest_snapshot().map(|s| s.date.add_months(first as i32)).unwrap_or_else(crate::model::demo::today);
    assert_eq!((at.year(), at.month()), (2034, 9));
    assert_eq!(all[1].in_todays_money(250).end().net_worth.cents(), 121_207_870);
    assert_eq!(all[1].in_todays_money(0), all[1]);
    assert_eq!(expected.start(), all[1].start());
}

#[test]
fn a_regular_investment_in_todays_money() {
    use crate::model::invest::{Compounding, InvestPlan};
    let plan = InvestPlan { amount: Money::from_cents(150_000), ..InvestPlan::default() };
    let real = plan.after_real(20, 1_000, Compounding::Yearly, 300);
    assert_eq!(real.paid_in, Money::from_cents(27_212_656));
    assert_eq!(real.value, Money::from_cents(60_128_085));
    assert_eq!(real.growth(), Money::from_cents(32_915_429));
    assert_eq!(plan.after_real(20, 1_000, Compounding::Yearly, 0), plan.after(20, 1_000, Compounding::Yearly));
}
