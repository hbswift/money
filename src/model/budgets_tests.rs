use super::*;
use crate::model::household::household;

fn cat(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_default()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

#[test]
fn november_and_the_year_so_far_match_the_design() {
    let d = household();
    let today = crate::model::demo::today();
    let month = d.budget_month(2026, 11, today);
    let got: Vec<(CategoryId, Money, Money)> = month.iter().map(|l| (l.category, l.spent, l.target)).collect();
    assert_eq!(
        got,
        vec![
            (cat(&d, "Housing"), cents(292_500), cents(300_000)),
            (cat(&d, "Transport"), cents(63_113), cents(67_000)),
            (cat(&d, "Groceries"), cents(44_720), cents(60_000)),
            (cat(&d, "Electricity"), cents(9_641), cents(12_000)),
            (cat(&d, "Gas"), cents(9_316), cents(8_000)),
        ]
    );
    let spent: Money = month.iter().map(|l| l.spent).sum();
    let target: Money = month.iter().map(|l| l.target).sum();
    assert_eq!((spent, target, target - spent), (cents(419_290), cents(447_000), cents(27_710)));
    let (monthly, yearly) = d.budget_year(2026, 11, today);
    let spent: Money = monthly.iter().map(|l| l.spent).sum();
    let target: Money = monthly.iter().map(|l| l.target).sum();
    assert_eq!((spent, target, target - spent), (cents(4_802_358), cents(4_917_000), cents(114_642)));
    assert_eq!(monthly.iter().find(|l| l.category == cat(&d, "Electricity")).map(|l| l.remaining()), Some(cents(-2_852)));
    let y: Vec<(Money, Money)> = yearly.iter().map(|l| (l.spent, l.target)).collect();
    assert_eq!(y, vec![(cents(323_000), cents(320_000)), (cents(99_559), cents(120_000))]);
}

#[test]
fn the_previous_years_context_divides_by_its_covered_months() {
    let d = household();
    assert_eq!(d.previous_monthly(cat(&d, "Housing"), 2026), Some(cents(292_500)));
    assert_eq!(d.previous_monthly(cat(&d, "Transport"), 2026), Some(cents(63_887)));
    assert_eq!(d.previous_monthly(cat(&d, "Gas"), 2026), Some(cents(7_311)));
    assert_eq!(d.previous_yearly(cat(&d, "Health"), 2026), Some(cents(54_000)));
}

#[test]
fn targets_carry_forward_until_changed_and_earlier_years_stay() {
    let mut d = household();
    let gas = cat(&d, "Gas");
    assert_eq!(d.target(gas, 2027), Some((cents(8_000), Cadence::Monthly)));
    assert_eq!(d.target(gas, 2025), None);
    d.set_targets(2027, &[(gas, None)]);
    assert_eq!(d.target(gas, 2026), Some((cents(8_000), Cadence::Monthly)));
    assert_eq!(d.target(gas, 2027), None);
    assert_eq!(d.target(gas, 2028), None);
    d.set_targets(2028, &[(gas, Some((cents(10_000), Cadence::Monthly)))]);
    assert_eq!(d.target(gas, 2028), Some((cents(10_000), Cadence::Monthly)));
    // Saving what a year already carries stores nothing new.
    let before = d.budgets.len();
    d.set_targets(2026, &[(gas, Some((cents(8_000), Cadence::Monthly)))]);
    assert_eq!(d.budgets.len(), before);
}

#[test]
fn remaining_words() {
    assert_eq!(super::remaining_words(cents(7_500), "$", false), "$75.00 left");
    assert_eq!(super::remaining_words(cents(-1_316), "$", false), "$13.16 over");
    assert_eq!(super::remaining_words(Money::ZERO, "$", false), "At target");
    assert_eq!(super::remaining_words(cents(7_500), "$", true), "$75.00 under");
    assert_eq!(limit_words(cents(300_000), "$"), "$3,000");
    assert_eq!(limit_words(cents(8_499), "$"), "$84.99");
}

/// Astra round 3, 11: a first bill dated after today starts nothing: the year's monthly
/// targets still count from January.
#[test]
fn a_first_bill_dated_ahead_doesnt_move_the_budgets_start() {
    let mut d = household();
    let today = crate::model::demo::today();
    d.bills.clear();
    d.reminders.clear();
    let before: Money = d.budget_year(2026, 11, today).0.iter().map(|l| l.target).sum();
    assert_eq!(before, cents(4_917_000));
    let mut bill = household().bills[0].clone();
    bill.date = crate::model::Date::new(2026, 12, 1).unwrap_or(today);
    d.bills.push(bill);
    assert_eq!(d.first_budget_month(2026, today), Some(1));
    let after: Money = d.budget_year(2026, 11, today).0.iter().map(|l| l.target).sum();
    assert_eq!(after, before);
}
