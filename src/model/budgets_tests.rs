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
    let today = crate::model::demo::today();
    assert_eq!(d.previous_monthly(cat(&d, "Housing"), 2026, today), Some(cents(292_500)));
    assert_eq!(d.previous_monthly(cat(&d, "Transport"), 2026, today), Some(cents(63_887)));
    assert_eq!(d.previous_monthly(cat(&d, "Gas"), 2026, today), Some(cents(7_311)));
    assert_eq!(d.previous_yearly(cat(&d, "Health"), 2026, today), Some(cents(54_000)));
}

#[test]
fn the_current_year_as_reference_counts_through_today_over_the_months_elapsed() {
    use crate::model::expenses::BillInput;
    let mut d = Data::new_file();
    let groceries = cat(&d, "Groceries");
    let on = |m, day| Date::new(2026, m, day).unwrap_or_else(|| panic!("date"));
    for date in [on(1, 10), on(2, 10), on(12, 20)] {
        d.add_bill(BillInput { date, category: groceries, amount: Money::from_units(1_200), payee: String::new(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    }
    // Editing 2027's budgets on Feb 15, 2026: January and February, a bill in December ahead.
    let today = on(2, 15);
    // It read $300 (the whole year, the December bill included, over twelve months).
    assert_eq!(d.previous_monthly(groceries, 2027, today), Some(Money::from_units(1_200)));
    assert_eq!(d.previous_yearly(groceries, 2027, today), Some(Money::from_units(2_400)));
    // Through Feb 9 only January's bill: over two months, February counted whole.
    assert_eq!(d.previous_monthly(groceries, 2027, on(2, 9)), Some(Money::from_units(600)));
    // A finished year is unchanged: all three bills over twelve months.
    let next_year = Date::new(2027, 3, 1).unwrap_or_else(|| panic!("date"));
    assert_eq!(d.previous_monthly(groceries, 2027, next_year), Some(Money::from_units(300)));
    assert_eq!(d.previous_yearly(groceries, 2027, next_year), Some(Money::from_units(3_600)));
    // A year that hasn't begun has no reference.
    assert_eq!(d.previous_monthly(groceries, 2028, today), None);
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
    assert_eq!(super::remaining_words(cents(7_500), crate::model::MoneyFmt::visible("$"), false), "$75.00 left");
    assert_eq!(super::remaining_words(cents(-1_316), crate::model::MoneyFmt::visible("$"), false), "$13.16 over");
    assert_eq!(super::remaining_words(Money::ZERO, crate::model::MoneyFmt::visible("$"), false), "At target");
    assert_eq!(super::remaining_words(cents(7_500), crate::model::MoneyFmt::visible("$"), true), "$75.00 under");
    assert_eq!(limit_words(cents(300_000), crate::model::MoneyFmt::visible("$")), "$3,000");
    assert_eq!(limit_words(cents(8_499), crate::model::MoneyFmt::visible("$")), "$84.99");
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

/// Round 4's follow-ups, review 4 (B01: "Keep future months out"): a month or a year that
/// hasn't begun counts no bills, even one already logged on its first day; from that day on
/// it counts as before.
#[test]
fn a_period_that_hasnt_begun_counts_no_bills() {
    let mut d = household();
    let today = crate::model::demo::today();
    let day = |y, m, dd| crate::model::Date::new(y, m, dd).unwrap_or(today);
    let gas = cat(&d, "Gas");
    let (_, yearly) = d.budget_year(2026, 11, today);
    let yearly_cat = yearly.first().map(|l| l.category).unwrap_or_else(|| panic!("a yearly target"));
    d.bills.clear();
    d.reminders.clear();
    let mut bill = household().bills[0].clone();
    for (category, date) in [(gas, day(2026, 12, 1)), (gas, day(2027, 1, 1)), (yearly_cat, day(2027, 1, 1)), (gas, today)] {
        bill.id = crate::model::BillId(d.new_id());
        bill.category = category;
        bill.date = date;
        bill.amount = cents(5_000);
        d.bills.push(bill.clone());
    }
    let spent = |lines: &[Line], c: CategoryId| lines.iter().find(|l| l.category == c).map(|l| l.spent);
    // A bill dated today counts.
    assert_eq!(spent(&d.budget_month(2026, 11, today), gas), Some(cents(5_000)));
    // December hasn't begun on Nov 20: its Dec 1 bill counts nothing.
    assert_eq!(spent(&d.budget_month(2026, 12, today), gas), Some(Money::ZERO));
    assert_eq!(d.budget_spent(gas, Period { from: day(2026, 12, 1), to: day(2026, 12, 31) }, today), None);
    // Next year, monthly, year so far and yearly alike.
    assert_eq!(spent(&d.budget_month(2027, 1, today), gas), Some(Money::ZERO));
    let (monthly, yearly) = d.budget_year(2027, 1, today);
    assert_eq!((spent(&monthly, gas), spent(&yearly, yearly_cat)), (Some(Money::ZERO), Some(Money::ZERO)));
    // On its first day it has begun: the day's bills count.
    let jan1 = day(2027, 1, 1);
    assert_eq!(spent(&d.budget_month(2027, 1, jan1), gas), Some(cents(5_000)));
    let (monthly, yearly) = d.budget_year(2027, 1, jan1);
    assert_eq!((spent(&monthly, gas), spent(&yearly, yearly_cat)), (Some(cents(5_000)), Some(cents(5_000))));
    // The day before, still nothing.
    assert_eq!(spent(&d.budget_month(2027, 1, day(2026, 12, 31)), gas), Some(Money::ZERO));
}
