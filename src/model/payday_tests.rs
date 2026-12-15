use super::*;
use crate::model::pay::{Frequency, LineKind, Value};
use crate::model::{Data, Date};

fn person(salary: i64, frequency: Frequency, lines: &[(&str, LineKind, Value)]) -> Data {
    let mut d = Data::new_file();
    let id = d.add_person("A", frequency, Money::from_cents(salary), Date::new(2026, 1, 1).unwrap());
    for (name, kind, value) in lines {
        d.save_pay_line(id, None, name, *kind, *value);
    }
    d
}

#[test]
fn the_headers_example_adds_up_to_the_take_home() {
    let d = person(7_777_777, Frequency::EveryTwoWeeks, &[
        ("401(k)", LineKind::BeforeTax, Value::Percent(701)),
        ("Social Security", LineKind::Tax, Value::Percent(620)),
        ("Medicare", LineKind::Tax, Value::Percent(145)),
        ("State", LineKind::Tax, Value::Percent(433)),
    ]);
    let p = &d.pay.people[0];
    let b = p.breakdown(Money::from_cents(7_777_777), 2026);
    // Each row on its own, as the column used to be: $2,448.49 against $2,448.50.
    let one_by_one: Money = b.lines.iter().map(|(_, m)| p.per_period(*m)).sum();
    assert_eq!(p.per_period(b.gross) - one_by_one, Money::from_cents(244_849));
    let day = p.payday(&b);
    assert_eq!((day.gross, day.take_home), (Money::from_cents(299_145), Money::from_cents(244_850)));
    let each: Vec<i64> = day.lines.iter().map(|(_, m)| m.cents()).collect();
    assert_eq!(each, [20_970, 17_247, 4_033, 12_045]);
    assert_eq!(day.gross - day.lines.iter().map(|(_, m)| *m).sum::<Money>(), day.take_home);
    assert_eq!(day.taxable, Money::from_cents(299_145 - 20_970));
    assert_eq!(Some(day.take_home), d.payday_take_home(p, Date::new(2026, 6, 1).unwrap()), "Add income's Pay button says the same");
}

#[test]
fn every_payslip_adds_up_and_every_row_is_within_a_cent() {
    // An independent check over many salaries, frequencies and lines, the worked-out taxes
    // among them: the column adds up, each row within a cent of its year ÷ n.
    let mut seed: u64 = 0x1234_5678_9ABC_DEF1;
    let mut next = |m: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % m
    };
    for _ in 0..400 {
        let frequency = Frequency::ALL[next(4) as usize];
        let salary = 1_000_000 + next(30_000_000) as i64;
        let mut lines = Vec::new();
        for i in 0..next(6) {
            let kind = LineKind::ALL[next(3) as usize];
            let value = if next(2) == 0 { Value::Percent(next(1_500) as i32) } else { Value::Amount(Money::from_cents(next(40_000) as i64)) };
            lines.push((["a", "b", "c", "d", "e", "f"][i as usize], kind, value));
        }
        let mut d = person(salary, frequency, &lines);
        if next(2) == 0 {
            d.pay.people[0].set_tax_setup(Some(crate::model::tax_tables::Filing::Single), "OR");
        }
        let p = &d.pay.people[0];
        let b = p.breakdown(Money::from_cents(salary), 2026);
        let day = p.payday(&b);
        let off: Money = day.lines.iter().map(|(_, m)| *m).chain(day.worked.iter().copied()).sum();
        assert_eq!(day.gross - off, day.take_home, "{salary} {frequency:?} {lines:?}");
        let n = frequency.per_year();
        let rows = b.lines.iter().map(|(id, m)| (*m, day.line(*id))).chain(b.income_tax.lines().map(|w| w.tax).zip(day.worked.iter().copied()));
        for (year, share) in rows {
            let exact = year.cents() as f64 / n as f64;
            assert!((share.cents() as f64 - exact).abs() < 1.0, "{year:?} ÷ {n} as {share:?}");
        }
    }
}

#[test]
fn shares_take_the_missing_cents_by_the_largest_remainder() {
    let m = Money::from_cents;
    assert_eq!(shares(&[m(10), m(10), m(10)], 3, m(10)), [m(4), m(3), m(3)], "ties go to the earlier row");
    assert_eq!(shares(&[m(1), m(2)], 3, m(1)), [m(0), m(1)]);
    assert_eq!(shares(&[], 12, Money::ZERO), Vec::<Money>::new());
}

#[test]
fn a_tie_for_the_last_cent_goes_to_the_row_higher_on_the_payslip() {
    // $12,006 a year paid monthly, a 1% after-tax line entered before a 1% tax: both $10.005 a
    // payday. The payslip shows the tax first, so it takes the cent (the after-tax line did,
    // being entered first).
    let d = person(1_200_600, Frequency::Monthly, &[("after", LineKind::AfterTax, Value::Percent(100)), ("tax", LineKind::Tax, Value::Percent(100))]);
    let p = &d.pay.people[0];
    let day = p.payday(&p.breakdown(Money::from_cents(1_200_600), 2026));
    let (after, tax) = (p.lines[0].id, p.lines[1].id);
    assert_eq!((day.line(tax), day.line(after)), (Money::from_cents(1_001), Money::from_cents(1_000)));
    assert_eq!(day.gross - day.line(tax) - day.line(after), day.take_home);
}

#[test]
fn a_row_that_is_nothing_for_the_year_gets_no_cent_each_payday() {
    // $12,000.06 a year paid monthly, single in 2026 with no state, $1,001 after tax a payday:
    // take-home is below zero and the federal tax nothing for the year. Both rows' remainders
    // were zero and the tie handed the spare cent to the tax row, "−$0.01" each payday.
    let mut d = person(1_200_006, Frequency::Monthly, &[("Rent", LineKind::AfterTax, Value::Amount(Money::from_units(1_001)))]);
    d.pay.people[0].set_tax_setup(Some(crate::model::tax_tables::Filing::Single), "");
    let p = &d.pay.people[0];
    let b = p.breakdown(Money::from_cents(1_200_006), 2026);
    assert_eq!(b.income_tax.lines().map(|w| w.tax).collect::<Vec<_>>(), [Money::ZERO]);
    let day = p.payday(&b);
    assert_eq!(day.worked, [Money::ZERO]);
    assert_eq!(day.line(p.lines[0].id), Money::from_cents(100_101), "the after-tax line takes the cent");
    assert_eq!(day.gross - day.line(p.lines[0].id), day.take_home);
    let m = Money::from_cents;
    assert_eq!(shares(&[m(0), m(1200)], 12, m(101)), [m(0), m(101)]);
    assert_eq!(shares(&[m(0), m(1200), m(0)], 12, m(99)), [m(0), m(99), m(0)], "nor gives one up");
}
