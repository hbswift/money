use super::*;
use crate::model::demo;
use crate::model::demo_more::paid;
use crate::model::pay::Frequency;
use crate::model::pay_tax::{StateLine, Worked, joint_share};

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn people(d: &Data) -> (&Person, &Person) {
    (&d.pay.people[0], &d.pay.people[1])
}

fn state(w: &StateLine) -> &Worked {
    match w {
        StateLine::Tax(w) => w,
        other => panic!("no state tax: {other:?}"),
    }
}

/// The figures are computed independently from the bundled JSON (exact fractions, rounded
/// once, half away from zero) by a script kept beside the brief; the header's example.
#[test]
fn the_headers_worked_example_one_return_for_the_couple() {
    let d = paid();
    let today = demo::today();
    let (alex, sam) = people(&d);
    assert_eq!((alex.taxable_pay(Money::from_units(104_000)), sam.taxable_pay(Money::from_units(68_400))), (cents(9_555_000), cents(6_476_400)));
    let a = d.pay_breakdown(alex, Money::from_units(104_000), 2026, today);
    let s = d.pay_breakdown(sam, Money::from_units(68_400), 2026, today);
    let (af, sf) = (a.income_tax.federal.as_ref().unwrap(), s.income_tax.federal.as_ref().unwrap());
    assert_eq!((af.tax, sf.tax), (cents(1_049_533), cents(711_375)));
    assert_eq!(af.tax + sf.tax, cents(1_760_908), "the shares add up to the couple's tax");
    assert_eq!((af.deduction, af.taxable), (Money::from_units(32_200), Money::from_units(128_114)), "the return's");
    let j = af.joint.as_ref().unwrap();
    assert_eq!((j.total, j.partner.as_str(), j.tenths), (cents(1_760_908), "Sam", 596));
    assert_eq!(sf.joint.as_ref().map(|j| (j.total, j.tenths)), Some((cents(1_760_908), 404)));
    let (ao, so) = (state(&a.income_tax.state), state(&s.income_tax.state));
    assert_eq!((ao.tax, so.tax), (cents(737_169), cents(499_654)));
    assert_eq!(ao.tax + so.tax, cents(1_236_823));
    assert_eq!((ao.deduction, ao.credit, ao.taxable), (Money::from_units(5_820), Money::from_units(512), Money::from_units(154_494)));
    assert_eq!(af.allowances(crate::model::MoneyFmt::visible("$")), "$32,200 deducted on the joint return, a 59.6% share of $17,609.08");
    // On their own pay each had the whole joint deduction and brackets: thousands less.
    let alone = alex.breakdown(Money::from_units(104_000), 2026).income_tax.total() + sam.breakdown(Money::from_units(68_400), 2026).income_tax.total();
    assert_eq!(alone, cents(710_600 + 670_138 + 341_168 + 400_760));
    assert!(a.income_tax.total() + s.income_tax.total() - alone > Money::from_units(1_000));
}

#[test]
fn the_household_the_coming_years_and_what_if_follow_the_return() {
    let d = paid();
    let today = demo::today();
    let (alex, sam) = people(&d);
    let a = d.pay_breakdown(alex, Money::from_units(104_000), 2026, today);
    let s = d.pay_breakdown(sam, Money::from_units(68_400), 2026, today);
    let h = d.household(today);
    assert_eq!(h.take_home, a.take_home + s.take_home);
    // 2027: each raised by their own raise (Alex 3%, Sam 2.5%), on the 2027 federal tables.
    let year = |p: &Person| d.pay_outlook(p, today, 1)[1].clone();
    let (a27, s27) = (year(alex), year(sam));
    assert_eq!((a27.salary, s27.salary), (Money::from_units(107_120), Money::from_units(70_110)));
    let (af, sf) = (a27.income_tax.federal.unwrap(), s27.income_tax.federal.unwrap());
    assert_eq!(af.table_year, 2027);
    assert_eq!(af.joint.as_ref().map(|j| j.total), sf.joint.as_ref().map(|j| j.total));
    assert_eq!(af.tax + sf.tax, af.joint.unwrap().total);
    // What if Alex earned $150,000: Sam's pay as it is, the couple's tax up.
    let more = d.pay_breakdown(alex, Money::from_units(150_000), 2026, today);
    let mj = more.income_tax.federal.as_ref().and_then(|w| w.joint.clone()).unwrap();
    assert!(mj.total > cents(1_760_908));
    assert_eq!(mj.partner, "Sam");
    // Add income's Pay button gives the payslip's take-home per payday.
    assert_eq!(d.payday_take_home(alex, today), Some(alex.per_period(a.take_home)));
    assert_eq!(d.payday_take_home(sam, today), Some(sam.per_period(s.take_home)));
}

#[test]
fn only_exactly_two_joint_filers_are_one_return_and_states_must_match() {
    let today = demo::today();
    let mut d = paid();
    let ids: Vec<PersonId> = d.pay.people.iter().map(|p| p.id).collect();
    // Different states: federal on the return, each state on their own pay.
    d.person_mut(ids[1]).unwrap().set_tax_setup(Some(Filing::MarriedJoint), "CA");
    let alex = &d.pay.people[0];
    let b = d.pay_breakdown(alex, Money::from_units(104_000), 2026, today);
    assert!(b.income_tax.federal.as_ref().unwrap().joint.is_some());
    assert_eq!(state(&b.income_tax.state).joint, None);
    assert_eq!(state(&b.income_tax.state).tax, cents(670_138), "Oregon on Alex's pay alone");
    // A third joint filer: nobody is combined.
    let mut three = paid();
    let c = three.add_person("Kim", Frequency::Monthly, Money::from_units(50_000), today);
    three.person_mut(c).unwrap().set_tax_setup(Some(Filing::MarriedJoint), "OR");
    assert_eq!(three.joint_partner(three.pay.people[0].id).map(|(p, _)| p.id), None);
    let alex = &three.pay.people[0];
    assert_eq!(three.pay_breakdown(alex, Money::from_units(104_000), 2026, today), alex.breakdown(Money::from_units(104_000), 2026));
    // Only one: on their own pay.
    let mut one = paid();
    one.person_mut(ids[1]).unwrap().set_tax_setup(Some(Filing::Single), "OR");
    let alex = &one.pay.people[0];
    assert_eq!(one.pay_breakdown(alex, Money::from_units(104_000), 2026, today), alex.breakdown(Money::from_units(104_000), 2026));
    // A partner with no salary: the return is the earner's alone, all of it theirs.
    let mut solo = paid();
    solo.pay.people[1].salaries.clear();
    let alex = &solo.pay.people[0];
    let b = solo.pay_breakdown(alex, Money::from_units(104_000), 2026, today);
    let w = b.income_tax.federal.unwrap();
    assert_eq!((w.tax, w.joint.map(|j| j.tenths)), (cents(710_600), Some(1000)));
}

#[test]
fn shares_always_add_up_to_the_couples_tax() {
    let mut seed: u64 = 0xDEAD_BEEF_0BAD_F00D;
    for _ in 0..5_000 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let total = cents((seed >> 40) as i64);
        let a = cents(((seed >> 8) % 50_000_000) as i64);
        let b = cents(((seed >> 20) % 50_000_000) as i64);
        assert_eq!(joint_share(total, a, b, true) + joint_share(total, b, a, false), total, "{total:?} {a:?} {b:?}");
    }
    assert_eq!(joint_share(cents(101), cents(1), cents(1), true), cents(51), "a tie rounds away from zero");
    assert_eq!(joint_share(cents(101), cents(1), cents(1), false), cents(50));
    assert_eq!(joint_share(Money::ZERO, Money::ZERO, Money::ZERO, false), Money::ZERO);
}
