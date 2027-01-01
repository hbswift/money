//! Income tax worked out from the tables, each figure computed by hand from the bundled
//! tables for 2025 to 2027 (federal) and 2026 (states).

use super::*;
use crate::model::pay::{Frequency, LineKind, Value};
use crate::model::{Data, Date, PersonId, demo};

fn usd(units: i64) -> Money {
    Money::from_cents(units * 100)
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

/// Someone on `salary` a year with no lines at all.
fn person(salary: i64, filing: Option<Filing>, state: &str) -> Person {
    let mut d = Data::new_file();
    let id = d.add_person("Jo", Frequency::Monthly, usd(salary), demo::today());
    let mut p = d.person(id).cloned().unwrap_or_else(|| panic!("jo"));
    p.set_tax_setup(filing, state);
    p
}

/// The payslip of `model/pay_tests.rs` without its typed federal and state lines: $104,000,
/// a 401(k) at 6% and $85 a paycheck of health insurance before tax (taxable pay $95,550),
/// Social Security and Medicare typed, parking after tax.
fn alex(filing: Option<Filing>, state: &str) -> (Data, PersonId) {
    let mut d = Data::new_file();
    let p = d.add_person("Alex", Frequency::EveryTwoWeeks, usd(104_000), Date::new(2026, 3, 1).unwrap_or_else(demo::today));
    d.save_pay_line(p, None, "401(k)", LineKind::BeforeTax, Value::Percent(600));
    d.save_pay_line(p, None, "Health insurance", LineKind::BeforeTax, Value::Amount(usd(85)));
    d.save_pay_line(p, None, "Social Security", LineKind::Tax, Value::Percent(620));
    d.save_pay_line(p, None, "Medicare", LineKind::Tax, Value::Percent(145));
    d.save_pay_line(p, None, "Parking", LineKind::AfterTax, Value::Amount(usd(20)));
    if let Some(x) = d.person_mut(p) {
        x.set_tax_setup(filing, state);
    }
    (d, p)
}

fn state_tax(t: &IncomeTax) -> &Worked {
    match &t.state {
        StateLine::Tax(w) => w,
        other => panic!("no state tax: {other:?}"),
    }
}

#[test]
fn the_headers_worked_example_a_joint_filer_in_oregon() {
    let (d, id) = alex(Some(Filing::MarriedJoint), "OR");
    let p = d.person(id).unwrap_or_else(|| panic!("alex"));
    let b = p.breakdown(usd(104_000), 2026);
    assert_eq!((b.before_tax, b.taxable), (usd(8_450), usd(95_550)));
    // Federal: 95,550 − 32,200 = 63,350; 10% × 24,800 + 12% × 38,550 = 2,480 + 4,626.
    let federal = b.income_tax.federal.as_ref().unwrap_or_else(|| panic!("federal"));
    assert_eq!((federal.name.as_str(), federal.level, federal.table_year), ("Federal income tax", Level::Federal, 2026));
    assert_eq!((federal.deduction, federal.taxable, federal.credit), (usd(32_200), usd(63_350), Money::ZERO));
    assert_eq!(federal.tax, usd(7_106));
    // Oregon, joint: 95,550 − 5,820 = 89,730; 432.25 + 924.75 + 5,856.375 = 7,213.375, which
    // rounds once to 7,213.38; less the exemption credit of 512.
    let oregon = state_tax(&b.income_tax);
    assert_eq!((oregon.name.as_str(), oregon.level, oregon.table_year), ("Oregon income tax", Level::State, 2026));
    assert_eq!((oregon.deduction, oregon.taxable, oregon.credit), (usd(5_820), usd(89_730), usd(512)));
    assert_eq!(oregon.tax, cents(670_138));
    assert_eq!(b.income_tax.total(), cents(710_600 + 670_138));
    // The typed taxes are still a percentage of taxable pay, not of what is left after the
    // worked-out ones: Social Security 6.2% of 95,550 and Medicare 1.45% of it.
    let typed: Vec<i64> = b.lines.iter().map(|(_, m)| m.cents()).collect();
    assert_eq!(typed, [624_000, 221_000, 592_410, 138_548, 52_000]);
    assert_eq!(b.taxes, cents(710_600 + 670_138 + 592_410 + 138_548));
    // Take-home: 95,550 − 21,116.96 of taxes − 520 of parking.
    assert_eq!(b.take_home, cents(7_391_304));
    assert_eq!(b.deducted(), b.lines.iter().map(|(_, m)| *m).sum::<Money>() + b.income_tax.total());
    // A payday's share is the year's over 26.
    assert_eq!(p.per_period(b.take_home), cents(284_281));
    assert_eq!((p.per_period(federal.tax), p.per_period(oregon.tax)), (cents(27_331), cents(25_775)));
    assert_eq!(federal.allowances(crate::model::MoneyFmt::visible("$")), "$32,200 deducted");
    assert_eq!(oregon.allowances(crate::model::MoneyFmt::visible("$")), "$5,820 deducted, $512 credit");
}

#[test]
fn before_tax_lines_lower_what_is_taxed() {
    let (d, id) = alex(Some(Filing::MarriedJoint), "OR");
    let with = d.person(id).unwrap_or_else(|| panic!("alex")).clone();
    let mut without = with.clone();
    without.lines.retain(|l| l.kind != LineKind::BeforeTax);
    // On all of 104,000: 71,800 federal taxable, 2,480 + 12% × 47,000 = 8,120.
    let (a, b) = (with.breakdown(usd(104_000), 2026), without.breakdown(usd(104_000), 2026));
    assert_eq!(b.taxable, usd(104_000));
    assert_eq!((a.income_tax.federal.map(|w| w.tax), b.income_tax.federal.map(|w| w.tax)), (Some(usd(7_106)), Some(usd(8_120))));
}

#[test]
fn a_single_filer_in_a_bracketed_state() {
    let (d, id) = alex(Some(Filing::Single), "or");
    let p = d.person(id).unwrap_or_else(|| panic!("alex"));
    assert_eq!(p.state, "OR", "kept as the postal code");
    let t = p.income_tax(usd(95_550), 2026);
    // Federal: 95,550 − 16,100 = 79,450; 1,240 + 4,560 + 22% × 29,050 = 12,191.
    assert_eq!(t.federal.as_ref().map(|w| (w.deduction, w.taxable, w.tax)), Some((usd(16_100), usd(79_450), usd(12_191))));
    // Oregon, single: 95,550 − 2,910 = 92,640; 216.125 + 462.375 + 8.75% × 81,240 = 7,787;
    // less the credit of 256.
    let oregon = state_tax(&t);
    assert_eq!((oregon.deduction, oregon.taxable, oregon.credit, oregon.tax), (usd(2_910), usd(92_640), usd(256), usd(7_531)));
}

#[test]
fn flat_rate_states_and_what_they_take_off() {
    // Illinois: 4.95% after a personal exemption of 2,925, a deduction. 57,075 × 4.95% =
    // 2,825.2125.
    let il = person(60_000, Some(Filing::Single), "IL").income_tax(usd(60_000), 2026);
    assert_eq!(il.federal.as_ref().map(|w| w.tax), Some(usd(5_020)), "60,000 − 16,100 = 43,900: 1,240 + 12% × 31,500");
    let w = state_tax(&il);
    assert_eq!((w.name.as_str(), w.deduction, w.taxable, w.credit, w.tax), ("Illinois income tax", usd(2_925), usd(57_075), Money::ZERO, cents(282_521)));
    // Joint: the joint exemption, the same rate. (60,000 − 5,850) × 4.95% = 2,680.425.
    let joint = person(60_000, Some(Filing::MarriedJoint), "IL").income_tax(usd(60_000), 2026);
    assert_eq!((state_tax(&joint).deduction, state_tax(&joint).tax), (usd(5_850), cents(268_043)));
    // Pennsylvania takes nothing off: 3.07% of all of it.
    let pa = person(60_000, Some(Filing::Single), "PA").income_tax(usd(60_000), 2026);
    assert_eq!((state_tax(&pa).taxable, state_tax(&pa).tax), (usd(60_000), usd(1_842)));
    assert_eq!(state_tax(&pa).allowances(crate::model::MoneyFmt::visible("$")), "nothing deducted");
}

#[test]
fn an_exemption_or_a_deduction_given_as_a_credit_comes_off_the_tax() {
    // California: the standard deduction (5,540) is a deduction, the exemption (153) a
    // credit. 54,460 taxable: 110.79 + 303.70 + 607.52 + 6% × 13,008 = 1,802.49; less 153.
    let ca = person(60_000, Some(Filing::Single), "CA").income_tax(usd(60_000), 2026);
    let w = state_tax(&ca);
    assert_eq!((w.deduction, w.taxable, w.credit, w.tax), (usd(5_540), usd(54_460), usd(153), cents(164_949)));
    // Utah's standard deduction is itself a credit (966): 4.5% of all 60,000 is 2,700.
    let ut = person(60_000, Some(Filing::Single), "UT").income_tax(usd(60_000), 2026);
    let w = state_tax(&ut);
    assert_eq!((w.deduction, w.taxable, w.credit, w.tax), (Money::ZERO, usd(60_000), usd(966), usd(1_734)));
    assert_eq!(w.allowances(crate::model::MoneyFmt::visible("$")), "$966 credit");
    // A credit larger than the tax leaves nothing, not a refund: 4.5% of 20,000 is 900.
    let low = person(20_000, Some(Filing::Single), "UT").income_tax(usd(20_000), 2026);
    assert_eq!(state_tax(&low).tax, Money::ZERO);
}

#[test]
fn a_state_with_no_tax_on_wages_gives_no_line() {
    for (code, name) in [("TX", "Texas"), ("WA", "Washington"), ("FL", "Florida")] {
        let t = person(60_000, Some(Filing::Single), code).income_tax(usd(60_000), 2026);
        assert_eq!(t.state, StateLine::NoWageTax { name: name.to_owned(), table_year: 2026 }, "{code}");
        assert_eq!(t.lines().count(), 1, "{code}: the federal line alone");
        assert_eq!(t.total(), usd(5_020), "{code}");
    }
    // Washington's capital gains table is not a tax on pay, however large the pay.
    let wa = person(900_000, Some(Filing::Single), "WA").income_tax(usd(900_000), 2026);
    assert!(matches!(wa.state, StateLine::NoWageTax { .. }));
}

#[test]
fn pay_below_the_standard_deduction_owes_nothing_and_never_less() {
    // 12,000 is under the federal deduction of 16,100. Oregon still taxes it: 12,000 − 2,910
    // = 9,090; 216.125 + 6.75% × 4,540 = 522.575 → 522.58; less 256.
    let p = person(12_000, Some(Filing::Single), "OR");
    let b = p.breakdown(usd(12_000), 2026);
    let federal = b.income_tax.federal.as_ref().unwrap_or_else(|| panic!("federal"));
    assert_eq!((federal.taxable, federal.tax, federal.deduction), (Money::ZERO, Money::ZERO, usd(16_100)));
    assert_eq!(state_tax(&b.income_tax).tax, cents(26_658));
    assert_eq!(b.take_home, usd(12_000) - cents(26_658));
    // 2,000 is under Oregon's deduction as well, and its credit doesn't make the tax negative.
    let b = p.breakdown(usd(2_000), 2026);
    assert_eq!(b.income_tax.total(), Money::ZERO);
    assert_eq!((state_tax(&b.income_tax).taxable, state_tax(&b.income_tax).tax), (Money::ZERO, Money::ZERO));
    assert_eq!(b.take_home, usd(2_000));
    // Before-tax lines larger than the pay: taxable pay is zero, so is every tax.
    let (d, id) = alex(Some(Filing::Single), "OR");
    let b = d.person(id).unwrap_or_else(|| panic!("alex")).breakdown(usd(2_000), 2026);
    assert_eq!((b.taxable, b.taxes), (Money::ZERO, Money::ZERO));
}

#[test]
fn what_if_follows_the_brackets_instead_of_scaling() {
    let mut p = person(60_000, Some(Filing::Single), "");
    p.lines.push(crate::model::pay::PayLine { id: crate::model::PayLineId(900), name: "Social Security".into(), kind: LineKind::Tax, value: Value::Percent(620) });
    // Now: 43,900 taxable, all of it in the 10% and 12% brackets.
    let now = p.breakdown(usd(60_000), 2026);
    assert_eq!(now.income_tax.total(), usd(5_020));
    assert_eq!(now.take_home, usd(60_000 - 5_020 - 3_720));
    // At 80,000: 63,900 taxable crosses into the 22% bracket at 50,400.
    // 1,240 + 4,560 + 22% × 13,500 = 8,770, not 5,020 × 80/60 = 6,693.33.
    let more = p.breakdown(usd(80_000), 2026);
    assert_eq!(more.income_tax.total(), usd(8_770));
    assert_eq!(more.line(crate::model::PayLineId(900)), usd(4_960), "the typed percentage still scales");
    assert_eq!(more.take_home, usd(80_000 - 8_770 - 4_960));
}

#[test]
fn the_other_statuses_and_the_state_tables_two_schedules() {
    assert_eq!(Filing::ALL.map(state_filing), [StateFiling::Single, StateFiling::Joint, StateFiling::Single, StateFiling::Single]);
    // Head of household: its own federal deduction (24,150) and brackets: 35,850 taxable,
    // 10% × 17,700 + 12% × 18,150 = 3,948. Oregon reads the single schedule: 57,090 taxable,
    // 216.125 + 462.375 + 8.75% × 45,690 = 4,676.375 → 4,676.38; less 256.
    let hoh = person(60_000, Some(Filing::HeadOfHousehold), "OR").income_tax(usd(60_000), 2026);
    assert_eq!(hoh.federal.as_ref().map(|w| w.tax), Some(usd(3_948)));
    assert_eq!(state_tax(&hoh).tax, cents(442_038));
    let single = person(60_000, Some(Filing::Single), "OR").income_tax(usd(60_000), 2026);
    let separate = person(60_000, Some(Filing::MarriedSeparate), "OR").income_tax(usd(60_000), 2026);
    assert_eq!(state_tax(&single), state_tax(&hoh));
    assert_eq!(state_tax(&single), state_tax(&separate));
    assert_eq!(separate.federal.as_ref().map(|w| w.tax), Some(usd(5_020)), "at this pay, the single schedule's figures");
}

#[test]
fn the_coming_years_use_each_years_tables_and_say_which_stood_in() {
    let today = demo::today(); // 2026
    let p = person(60_000, Some(Filing::Single), "OR");
    let years = p.outlook(today, 5);
    let used = |level| -> Vec<i32> {
        years
            .iter()
            .map(|y| match level {
                Level::Federal => y.income_tax.federal.as_ref().map_or(0, |w| w.table_year),
                Level::State => state_tax(&y.income_tax).table_year,
            })
            .collect()
    };
    assert_eq!(years.iter().map(|y| y.year).collect::<Vec<_>>(), [2026, 2027, 2028, 2029, 2030, 2031]);
    assert_eq!(used(Level::Federal), [2026, 2027, 2027, 2027, 2027, 2027], "2027 is bundled; nothing later is");
    assert_eq!(used(Level::State), [2026; 6], "no state table for 2027 is published");
    // 2027's federal table on the same pay: 60,000 − 16,600 = 43,400; 1,280 + 12% × 30,600.
    assert_eq!(years[1].income_tax.federal.as_ref().map(|w| w.tax), Some(usd(4_952)));
    assert_eq!(years[0].take_home, usd(60_000) - usd(5_020) - cents(442_038));
    assert_eq!(years[1].take_home, usd(60_000) - usd(4_952) - cents(442_038));
    assert_eq!(years[2].take_home, years[1].take_home, "the same tables, the same pay");
    let taxes: Vec<IncomeTax> = years.iter().map(|y| y.income_tax.clone()).collect();
    let said = stand_ins(&taxes);
    assert_eq!(
        said,
        [StandIn { level: Level::Federal, from: 2028, to: 2031, table_year: 2027 }, StandIn { level: Level::State, from: 2027, to: 2031, table_year: 2026 }]
    );
    assert_eq!(said.iter().map(StandIn::words).collect::<Vec<_>>(), ["2028 to 2031 use the 2027 federal tables", "2027 to 2031 use the 2026 state table"]);
    assert_eq!((said[0].why(), said[1].why()), ("the latest bundled", "the latest published"));
    // The year itself, when its own tables are there, says nothing.
    assert!(stand_ins(&taxes[..1]).is_empty());
    // One year alone: next January, before the states publish.
    assert_eq!(stand_ins(&taxes[1..2]).iter().map(StandIn::words).collect::<Vec<_>>(), ["2027 uses the 2026 state table"]);
    // A state with no tax on wages was read from a table too, and says so.
    let tx = person(60_000, Some(Filing::Single), "TX").income_tax(usd(60_000), 2029);
    assert_eq!(tx.state, StateLine::NoWageTax { name: "Texas".to_owned(), table_year: 2026 });
    assert_eq!(stand_ins(&[tx]).iter().map(StandIn::words).collect::<Vec<_>>(), ["2029 uses the 2027 federal tables", "2029 uses the 2026 state table"]);
}

#[test]
fn a_year_before_the_tables_begin_uses_the_earliest_and_says_so() {
    // 2025's federal table, single: 60,000 − 15,750 = 44,250; 1,192.50 + 12% × 32,325.
    let t = person(60_000, Some(Filing::Single), "PA").income_tax(usd(60_000), 2023);
    assert_eq!(t.federal.as_ref().map(|w| (w.table_year, w.tax)), Some((2025, cents(507_150))));
    assert_eq!((state_tax(&t).table_year, state_tax(&t).tax), (2025, usd(1_842)));
    let said = stand_ins(std::slice::from_ref(&t));
    assert_eq!(said.iter().map(StandIn::words).collect::<Vec<_>>(), ["2023 uses the 2025 federal tables", "2023 uses the 2025 state table"]);
    assert!(said.iter().all(|x| x.why() == "the earliest bundled"));
    // Years the app could never show don't panic either.
    for year in [i32::MIN, -1, 0, 70_000, i32::MAX] {
        let t = person(60_000, Some(Filing::Single), "PA").income_tax(usd(60_000), year);
        assert!(t.federal.is_some() && matches!(t.state, StateLine::Tax(_)), "{year}");
    }
}

#[test]
fn nothing_set_is_todays_page_to_the_cent() {
    let (d, id) = alex(None, "");
    let p = d.person(id).unwrap_or_else(|| panic!("alex"));
    let b = p.breakdown(usd(104_000), 2026);
    assert_eq!(b.income_tax, IncomeTax { year: 2026, ..IncomeTax::default() });
    assert!(!b.income_tax.is_worked() && b.income_tax.lines().next().is_none());
    // Social Security and Medicare alone: 95,550 − 5,924.10 − 1,385.48 − 520.
    assert_eq!(b.taxes, cents(592_410 + 138_548));
    assert_eq!(b.take_home, cents(8_772_042));
    assert_eq!(b.lines.iter().map(|(_, m)| *m).sum::<Money>(), b.deducted(), "the typed lines are all that comes off");
    // The year doesn't matter to a person the tables aren't asked about.
    assert_eq!(p.breakdown(usd(104_000), 2031).take_home, b.take_home);
    assert!(p.outlook(demo::today(), 5).iter().all(|y| !y.income_tax.is_worked()));
}

#[test]
fn a_state_needs_a_filing_status_and_an_unknown_code_is_not_set() {
    let p = person(60_000, None, "OR");
    let t = p.income_tax(usd(60_000), 2026);
    assert_eq!(t.state, StateLine::NeedsFiling { name: "Oregon".to_owned() });
    assert_eq!((t.total(), t.is_worked()), (Money::ZERO, false));
    assert_eq!(p.breakdown(usd(60_000), 2026).take_home, usd(60_000));
    // A code that is no state's, from a file edited by hand.
    let mut odd = person(60_000, Some(Filing::Single), "");
    for code in ["ZZ", "Oregon", "  ", "O R", "\u{1F600}"] {
        odd.state = code.to_owned();
        assert_eq!(odd.tax_state(), None, "{code:?}");
        let t = odd.income_tax(usd(60_000), 2026);
        assert_eq!((t.state.clone(), t.total()), (StateLine::NotSet, usd(5_020)), "{code:?}");
    }
    // Setting one that isn't a state clears it; a known one is kept as its code.
    odd.set_tax_setup(Some(Filing::Single), "zz");
    assert_eq!(odd.state, "");
    odd.set_tax_setup(Some(Filing::Single), " dc ");
    assert_eq!((odd.state.as_str(), odd.tax_state()), ("DC", Some(("DC", "District of Columbia"))));
}

#[test]
fn the_fields_are_saved_and_an_older_file_loads_without_them() {
    // Nobody set: a person is saved exactly as before.
    let (d, id) = alex(None, "");
    let json = serde_json::to_string(&d).unwrap_or_default();
    assert!(!json.contains("\"filing\"") && !json.contains("\"state\""), "{json}");
    let back: Data = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.person(id).map(|p| (p.filing, p.state.clone())), Some((None, String::new())));
    // Set: both travel, the state as its postal code.
    let (d, id) = alex(Some(Filing::HeadOfHousehold), "or");
    let json = serde_json::to_string(&d).unwrap_or_default();
    assert!(json.contains(r#""filing":"head_of_household""#) && json.contains(r#""state":"OR""#), "{json}");
    let back: Data = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.pay, d.pay);
    assert_eq!(back.person(id).map(|p| (p.filing, p.tax_state())), Some((Some(Filing::HeadOfHousehold), Some(("OR", "Oregon")))));
    for filing in Filing::ALL {
        let (d, id) = alex(Some(filing), "");
        let back: Data = serde_json::from_str(&serde_json::to_string(&d).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.person(id).and_then(|p| p.filing), Some(filing));
    }
    // What a later version or a slip of the hand might write loads as "not set", and the
    // rest of the person with it.
    let odd = |filing: &str, state: &str| -> Person {
        let text = format!(r#"{{"id":7,"name":"Jo","salaries":[{{"from":"2026-01-01","annual":6000000}}],"filing":{filing},"state":{state}}}"#);
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{text}: {e}"))
    };
    for (filing, state) in [(r#""widowed""#, r#""ZZ""#), ("null", "null"), ("3", "41"), (r#"{"a":1}"#, "[]"), (r#""""#, r#""""#)] {
        let p = odd(filing, state);
        assert_eq!((p.name.as_str(), p.filing, p.tax_state()), ("Jo", None, None), "{filing} {state}");
        assert_eq!(p.breakdown(usd(60_000), 2026).take_home, usd(60_000));
    }
    assert_eq!(odd(r#""married_joint""#, r#""ny""#).tax_state(), Some(("NY", "New York")));
}

#[test]
fn a_household_adds_up_worked_out_taxes_too() {
    let (mut d, _) = alex(Some(Filing::MarriedJoint), "OR");
    let sam = d.add_person("Sam", Frequency::Monthly, usd(60_000), demo::today());
    if let Some(p) = d.person_mut(sam) {
        p.set_tax_setup(Some(Filing::MarriedJoint), "OR");
    }
    // One joint return (`model::pay_joint`): the household carries the couple's tax once.
    // 95,550 + 60,000 = 155,550: federal taxable 123,350: 2,480 + 9,120 + 22% × 22,550 =
    // 16,561. Oregon 149,730: 432.25 + 924.75 + 8.75% × 126,930 = 12,463.375 → 12,463.38;
    // less 512 = 11,951.38. Before, Sam's own pay gave 2,840 + 3,590.75.
    let h = d.household(demo::today());
    let alone = usd(7_106) + cents(670_138);
    assert_eq!(h.take_home, cents(7_391_304) + alone + usd(60_000) - usd(16_561) - cents(1_195_138));
}
