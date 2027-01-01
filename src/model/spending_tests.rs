//! The B10 fixture audit, to the cent, on the designed household.

use super::*;
use crate::model::household::household;

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn today() -> Date {
    date(2026, 11, 20)
}

#[test]
fn the_calendar_year_keeps_the_year_arithmetic() {
    let d = household();
    let w = d.window(Choice::Year(2026), today());
    let all = d.figure_in(&w, Scope::All);
    assert_eq!(all.total, cents(5_960_337));
    assert_eq!(all.change(), Some((cents(53_493), Some((5_960_337.0 - 5_906_844.0) / 5_906_844.0))));
    let util = d.figure_in(&w, Scope::Utilities);
    assert_eq!((util.total, util.last), (cents(474_213), Some(cents(466_465))));
    assert_eq!(d.average_in(&w, today(), Scope::All).0.format_whole(crate::model::MoneyFmt::visible("$")), "$5,418");
    assert_eq!(d.average_in(&w, today(), Scope::Utilities).0.format_whole(crate::model::MoneyFmt::visible("$")), "$431");
    assert_eq!(d.months_in(&w, Scope::All).len(), 12);
}

#[test]
fn the_last_12_months_compare_matched_dates() {
    let d = household();
    let w = d.window(Choice::Last12, today());
    assert_eq!(w.full, Period { from: date(2025, 11, 21), to: today() });
    assert_eq!(w.this, Period { from: date(2025, 12, 1), to: today() });
    assert_eq!(w.last, Some(Period { from: date(2024, 12, 1), to: date(2025, 11, 20) }));
    let all = d.figure_in(&w, Scope::All);
    assert_eq!(d.bills_in(w.full, Scope::All).count(), 253);
    assert_eq!((all.total, all.this, all.last), (cents(6_473_862), cents(6_455_150), Some(cents(6_426_570))));
    let util = d.figure_in(&w, Scope::Utilities);
    assert_eq!((util.total, util.this, util.last), (cents(525_200), cents(519_935), Some(cents(513_078))));
    assert_eq!(d.average_in(&w, today(), Scope::All), (cents(539_489), 12));
    assert_eq!(d.average_in(&w, today(), Scope::Utilities), (cents(43_767), 12));
    let months = d.months_in(&w, Scope::All);
    assert_eq!(months.len(), 13);
    let first = months[0];
    assert_eq!((first.total, first.utilities, first.prior), (cents(18_712), cents(5_265), None));
    assert_eq!((months[1].total, months[1].utilities, months[1].prior), (cents(494_813), cents(45_722), Some(cents(519_726))));
    let last = months[12];
    assert_eq!((last.total, last.utilities, last.prior), (cents(473_320), cents(34_540), Some(cents(471_249))));
    let (rows, has_last) = d.categories_in(&w, Scope::All);
    assert!(has_last);
    let groceries = rows.iter().find(|r| d.category(r.category).is_some_and(|c| c.name == "Groceries")).unwrap_or_else(|| panic!("groceries"));
    assert_eq!((groceries.full, groceries.this, groceries.last), (cents(717_157), cents(703_710), cents(674_792)));
}

#[test]
fn full_months_and_fixed_dates() {
    let d = household();
    let w = d.window(Choice::Last12Full, today());
    let all = d.figure_in(&w, Scope::All);
    assert_eq!((all.total, d.total(w.full, Scope::Utilities)), (cents(6_471_791), cents(522_549)));
    assert_eq!((all.this, all.last), (cents(5_981_830), Some(cents(5_955_321))));
    assert_eq!(all.this - all.last.unwrap_or_default(), cents(26_509));
    assert_eq!(d.months_in(&w, Scope::All).len(), 12);

    let w = d.window(Choice::Dates(Period { from: date(2026, 9, 1), to: today() }), today());
    assert_eq!(d.bills_in(w.full, Scope::All).count(), 59);
    assert_eq!((d.total(w.full, Scope::All), d.total(w.full, Scope::Utilities)), (cents(1_484_149), cents(109_984)));

    let w = d.window(Choice::Dates(Period { from: date(2024, 1, 1), to: date(2024, 3, 31) }), today());
    assert_eq!((d.figure_in(&w, Scope::All).total, w.last), (Money::ZERO, None));

    let one = d.window(Choice::Dates(Period { from: date(2026, 11, 19), to: date(2026, 11, 19) }), today());
    assert_eq!((d.bills_in(one.full, Scope::All).count(), d.total(one.full, Scope::All)), (2, cents(1_398)));
    assert_eq!(d.months_in(&one, Scope::All).len(), 1);
}

#[test]
fn the_grid_uses_the_same_buckets() {
    let d = household();
    let w = d.window(Choice::Last12, today());
    let grid = d.grid_in(&w, Scope::All);
    assert_eq!(grid.buckets.len(), 13);
    assert_eq!(grid.total, cents(6_473_862));
    assert_eq!(grid.months[0], cents(18_712));
}

#[test]
fn spending_bundle_matches_individual_queries() {
    let d = household();
    let choices = [
        Choice::Year(2026),
        Choice::Year(2025),
        Choice::Last12,
        Choice::Last12Full,
        Choice::Dates(Period { from: date(2026, 9, 1), to: today() }),
        Choice::Dates(Period { from: date(2024, 1, 1), to: date(2024, 3, 31) }),
    ];
    for choice in choices {
        for scope in [Scope::All, Scope::Utilities] {
            let b = d.spending_bundle(choice, today(), scope);
            let w = d.window(choice, today());
            assert_eq!(b.window, w, "{choice:?} {scope:?}");
            assert_eq!(b.first_bill, d.first_bill_date());
            assert_eq!(b.count, d.bills_in(w.full, scope).count());
            assert_eq!(b.has_bills, d.has_bills(w.full, scope));
            assert_eq!(b.figure_all, d.figure_in(&w, Scope::All));
            assert_eq!(b.figure_util, d.figure_in(&w, Scope::Utilities));
            assert_eq!(b.avg_scope, d.average_in(&w, today(), scope));
            assert_eq!(b.avg_util, d.average_in(&w, today(), Scope::Utilities));
            assert_eq!(b.tracked_since, d.tracked_since(&w));
            assert_eq!(b.months, d.months_in(&w, scope));
            assert_eq!((b.categories, b.categories_has_last), d.categories_in(&w, scope));
        }
    }
}
