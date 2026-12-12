use super::*;
use crate::model::demo;

fn usd(units: i64) -> Money {
    Money::from_cents(units * 100)
}

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(demo::today)
}

/// A payslip worked by hand: $104,000 a year, paid every two weeks ($4,000 gross a paycheck).
///
/// - 401(k) 6% before tax: $6,240 a year ($240 a paycheck)
/// - Health insurance $85.00 a paycheck before tax: $2,210 a year
/// - taxable pay: 104,000 − 6,240 − 2,210 = $95,550
/// - Federal 14% of taxable: $13,377; State 4.5%: $4,299.75; Social Security 6.2%:
///   $5,924.10; Medicare 1.45%: $1,385.475 → $1,385.48
/// - Parking $20 a paycheck after tax: $520
/// - take-home: 95,550 − 13,377 − 4,299.75 − 5,924.10 − 1,385.48 − 520 = $70,043.67,
///   or $2,693.99 a paycheck
fn alex() -> (Data, PersonId) {
    let mut d = Data::new_file();
    let p = d.add_person("Alex", Frequency::EveryTwoWeeks, usd(104_000), on(2026, 3, 1));
    d.save_pay_line(p, None, "401(k)", LineKind::BeforeTax, Value::Percent(600));
    d.save_pay_line(p, None, "Health insurance", LineKind::BeforeTax, Value::Amount(usd(85)));
    d.save_pay_line(p, None, "Federal", LineKind::Tax, Value::Percent(1_400));
    d.save_pay_line(p, None, "State", LineKind::Tax, Value::Percent(450));
    d.save_pay_line(p, None, "Social Security", LineKind::Tax, Value::Percent(620));
    d.save_pay_line(p, None, "Medicare", LineKind::Tax, Value::Percent(145));
    d.save_pay_line(p, None, "Parking", LineKind::AfterTax, Value::Amount(usd(20)));
    (d, p)
}

#[test]
fn the_worked_payslip_comes_out_to_the_cent() {
    let (d, id) = alex();
    let p = d.person(id).unwrap_or_else(|| panic!("alex"));
    let b = p.breakdown(usd(104_000), 2026);
    assert_eq!((b.before_tax, b.taxable), (usd(8_450), usd(95_550)));
    assert_eq!(b.taxes, Money::from_cents(1_337_700 + 429_975 + 592_410 + 138_548));
    assert_eq!(b.after_tax, usd(520));
    assert_eq!(b.take_home, Money::from_cents(7_004_367));
    assert_eq!(b.deducted(), usd(104_000) - b.take_home);
    assert_eq!(p.per_period(b.take_home), Money::from_cents(269_399));
    assert_eq!(p.per_period(usd(104_000)), usd(4_000));
    // Each line's year, in the person's order.
    let amounts: Vec<i64> = b.lines.iter().map(|(_, m)| m.cents()).collect();
    assert_eq!(amounts, [624_000, 221_000, 1_337_700, 429_975, 592_410, 138_548, 52_000]);
    assert_eq!(b.lines.iter().map(|(_, m)| *m).sum::<Money>(), b.deducted());
    assert_eq!(b.line(p.lines[2].id), usd(13_377));
}

#[test]
fn what_if_scales_the_percentages_and_keeps_the_fixed_amounts() {
    let (d, id) = alex();
    let p = d.person(id).unwrap_or_else(|| panic!("alex"));
    let b = p.breakdown(usd(120_000), 2026);
    // 401(k) 6% of 120,000 = 7,200; health stays 2,210; taxable 110,590.
    assert_eq!((b.before_tax, b.taxable), (usd(9_410), usd(110_590)));
    // Taxes at 14 + 4.5 + 6.2 + 1.45 = 26.15% of taxable, line by line.
    assert_eq!(b.taxes, Money::from_cents(1_548_260 + 497_655 + 685_658 + 160_356));
    assert_eq!(b.after_tax, usd(520), "the parking fee doesn't scale");
    assert_eq!(b.take_home, usd(120_000) - b.before_tax - b.taxes - b.after_tax);
    // No lines at all: everything is taken home.
    let bare = Person { lines: Vec::new(), ..p.clone() };
    assert_eq!(bare.breakdown(usd(50_000), 2026).take_home, usd(50_000));
}

#[test]
fn past_salaries_are_kept_with_their_dates() {
    let (mut d, id) = alex();
    let p = d.person_mut(id).unwrap_or_else(|| panic!("alex"));
    p.set_salary(on(2024, 1, 1), usd(90_000));
    p.set_salary(on(2025, 2, 1), usd(96_000));
    assert_eq!(p.salaries.iter().map(|s| s.annual).collect::<Vec<_>>(), [usd(90_000), usd(96_000), usd(104_000)], "kept in order");
    assert_eq!(p.salary_on(on(2025, 6, 1)).map(|s| s.annual), Some(usd(96_000)));
    assert_eq!(p.salary_on(on(2026, 11, 20)).map(|s| s.annual), Some(usd(104_000)));
    assert_eq!(p.salary_on(on(2020, 1, 1)).map(|s| s.annual), Some(usd(90_000)), "before the first, the first");
    // The same date again replaces that salary.
    p.set_salary(on(2025, 2, 1), usd(97_000));
    assert_eq!(p.salaries.len(), 3);
    assert_eq!(p.salary_on(on(2025, 6, 1)).map(|s| s.annual), Some(usd(97_000)));
}

#[test]
fn raises_compound_and_a_year_can_have_its_own() {
    let (mut d, id) = alex();
    let today = demo::today(); // 2026
    let p = d.person_mut(id).unwrap_or_else(|| panic!("alex"));
    p.set_raises(300, [(2028, 800), (2029, 300)]);
    assert_eq!(p.raises, [YearRaise { year: 2028, bp: 800 }], "a year equal to the usual raise isn't an exception");
    let years = p.outlook(today, 3);
    assert_eq!(years.iter().map(|y| (y.year, y.raise_bp)).collect::<Vec<_>>(), [(2026, None), (2027, Some(300)), (2028, Some(800)), (2029, Some(300))]);
    // 104,000 → ×1.03 = 107,120 → ×1.08 = 115,689.60 → ×1.03 = 119,160.288 → 119,160.29
    assert_eq!(years.iter().map(|y| y.salary.cents()).collect::<Vec<_>>(), [10_400_000, 10_712_000, 11_568_960, 11_916_029]);
    assert_eq!(years[0].take_home, Money::from_cents(7_004_367));
    assert_eq!(years[1].take_home, p.breakdown(years[1].salary, 2026).take_home);
    assert!(years.windows(2).all(|w| w[0].take_home < w[1].take_home));
}

#[test]
fn bonuses_are_added_on_top_after_their_own_withholding() {
    let (mut d, id) = alex();
    let today = demo::today();
    let bonus = |name: &str, value, year, withholding_bp| Bonus { id: BonusId(0), name: name.to_owned(), value, year, withholding_bp };
    d.save_bonus(id, None, bonus("Annual bonus", Value::Percent(1_000), None, 2_200));
    let signing = d.save_bonus(id, None, bonus("Signing bonus", Value::Amount(usd(5_000)), Some(2026), 2_200));
    let p = d.person_mut(id).unwrap_or_else(|| panic!("alex"));
    p.set_raises(500, []);
    let years = p.outlook(today, 1);
    // 2026: 10% of 104,000 = 10,400 and the 5,000 signing bonus; 22% withheld from each.
    assert_eq!((years[0].bonus_gross, years[0].bonus_net), (usd(15_400), usd(12_012)));
    assert_eq!(years[0].total(), years[0].take_home + usd(12_012));
    // 2027: the percentage bonus grows with the salary (109,200); the one-off isn't paid again.
    assert_eq!((years[1].bonus_gross, years[1].bonus_net), (usd(10_920), Money::from_cents(851_760)));
    let paid = p.bonuses_in(2026, usd(104_000));
    assert_eq!(paid.len(), 2);
    assert_eq!(paid.iter().find(|b| Some(b.id) == signing).map(|b| b.net), Some(usd(3_900)));
}

#[test]
fn a_household_adds_everyone_up() {
    let (mut d, _) = alex();
    let sam = d.add_person("Sam", Frequency::Monthly, usd(60_000), on(2025, 1, 1));
    d.save_pay_line(sam, None, "Tax", LineKind::Tax, Value::Percent(2_000));
    let h = d.household(demo::today());
    assert_eq!(h.salary, usd(164_000));
    assert_eq!(h.take_home, Money::from_cents(7_004_367) + usd(48_000));
    assert_eq!(h.total(), h.take_home);
    assert_eq!(d.person(sam).map(|p| p.per_period(usd(48_000))), Some(usd(4_000)));
    assert_eq!(Data::new_file().household(demo::today()), Household::default());
}

#[test]
fn percentages_as_typed() {
    assert_eq!(parse_percent("6.2"), Ok(620));
    assert_eq!(parse_percent(" 22 % "), Ok(2_200));
    assert_eq!(parse_percent("1.45%"), Ok(145));
    assert_eq!(parse_percent("0"), Ok(0));
    assert_eq!(parse_percent("100"), Ok(10_000));
    assert!(parse_percent("").is_err() && parse_percent("101").is_err() && parse_percent("-5").is_err() && parse_percent("1.234").is_err() && parse_percent("abc").is_err());
    assert_eq!(percent_of(Money::from_cents(9_555_000), 145), Money::from_cents(138_548), "rounded half away from zero");
    assert_eq!(percent_of(Money::from_cents(-9_555_000), 145), Money::from_cents(-138_548));
}

#[test]
fn a_book_without_pay_is_saved_as_before_and_ids_survive_a_load() {
    assert!(!serde_json::to_string(&Data::new_file()).unwrap_or_default().contains("\"pay\""));
    let (d, id) = alex();
    let json = serde_json::to_string(&d).unwrap_or_default();
    let mut back: Data = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.pay, d.pay);
    back.next_id = 1;
    back.normalize();
    let highest = d.person(id).and_then(|p| p.lines.last()).map(|l| l.id.0).unwrap_or(0);
    assert!(back.next_id > highest);
}

#[test]
fn before_tax_lines_larger_than_the_salary_leave_nothing_to_tax() {
    // A what-if salary below the fixed before-tax amounts ($85 a paycheck is $2,210 a year,
    // and 6% of $2,000 is $120): taxable pay is zero, not negative, and no tax is negative.
    let (d, p) = alex();
    let person = d.person(p).unwrap_or_else(|| panic!("Alex"));
    let b = person.breakdown(usd(2_000), 2026);
    assert_eq!(b.before_tax, usd(2_330));
    assert_eq!(b.taxable, Money::ZERO);
    assert_eq!(b.taxes, Money::ZERO);
    assert!(b.lines.iter().all(|(_, m)| !m.is_negative()), "{:?}", b.lines);
    // Take-home is what the arithmetic says: the salary less every line.
    assert_eq!(b.take_home, usd(2_000) - usd(2_330) - usd(520));
}
