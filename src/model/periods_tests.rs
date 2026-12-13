use super::*;
use crate::model::Data;
use crate::model::expenses::Scope;
use crate::model::household::household;

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(Date::today)
}

fn total(d: &Data, p: Period, scope: Scope) -> (usize, Money) {
    (d.bills_in(p, scope).count(), d.total(p, scope))
}

#[test]
fn the_presets_resolve_as_designed() {
    let today = date(2026, 11, 20);
    assert_eq!(last_12(today), Period { from: date(2025, 11, 21), to: today });
    assert_eq!(last_12_full(today), Period { from: date(2025, 11, 1), to: date(2026, 10, 31) });
    assert_eq!(last_12(date(2028, 2, 29)).from, date(2027, 3, 1));
    assert_eq!(range_label(Period { from: date(2024, 1, 1), to: date(2024, 3, 31) }), "Jan \u{2013} Mar 2024");
    assert_eq!(range_label(Period { from: date(2026, 9, 1), to: date(2026, 11, 20) }), "Sep 1 \u{2013} Nov 20, 2026");
    assert_eq!(range_label(Period { from: date(2026, 11, 20), to: date(2026, 11, 20) }), "Nov 20, 2026");
    assert_eq!(range_words(Period { from: date(2025, 11, 21), to: date(2026, 11, 20) }), "Nov 21, 2025 \u{2013} Nov 20, 2026");
}

#[test]
fn the_last_12_months_match_the_fixture_to_the_cent() {
    let d = household();
    let today = date(2026, 11, 20);
    let full = last_12(today);
    assert_eq!(total(&d, full, Scope::All), (253, Money::from_cents(6_473_862)));
    assert_eq!(d.total(full, Scope::Utilities), Money::from_cents(525_200));
    let m = matched(full, d.first_bill_date()).unwrap_or_else(|| panic!("no comparison"));
    assert_eq!(m.current, Period { from: date(2025, 12, 1), to: today });
    assert_eq!(m.prior, Period { from: date(2024, 12, 1), to: date(2025, 11, 20) });
    assert_eq!(total(&d, m.current, Scope::All), (251, Money::from_cents(6_455_150)));
    assert_eq!(total(&d, m.prior, Scope::All), (252, Money::from_cents(6_426_570)));
    assert_eq!(d.total(m.current, Scope::Utilities), Money::from_cents(519_935));
    assert_eq!(d.total(m.prior, Scope::Utilities), Money::from_cents(513_078));
    let n = average_months(Choice::Last12, full, d.first_bill_date());
    assert_eq!(n, 12);
    assert_eq!(average(Money::from_cents(6_473_862), n), Money::from_cents(539_489));
    assert_eq!(average(Money::from_cents(525_200), n), Money::from_cents(43_767));
}

#[test]
fn thirteen_buckets_with_prior_ticks_only_where_tracked() {
    let d = household();
    let today = date(2026, 11, 20);
    let full = last_12(today);
    let b = buckets(full);
    assert_eq!(b.len(), 13);
    assert_eq!(d.total(b[0].period(), crate::model::expenses::Scope::All), Money::from_cents(18_712));
    assert_eq!(d.total(b[12].period(), crate::model::expenses::Scope::All), Money::from_cents(473_320));
    let m = matched(full, d.first_bill_date()).unwrap_or_else(|| panic!("no comparison"));
    let prior = |i: usize| {
        let p = b[i].year_before();
        let cut = Period { from: p.from.max(m.prior.from), to: p.to.min(m.prior.to) };
        (cut.from <= cut.to).then(|| d.total(cut, crate::model::expenses::Scope::All))
    };
    assert_eq!(prior(0), None);
    assert_eq!(prior(1), Some(Money::from_cents(519_726)));
    assert_eq!(prior(12), Some(Money::from_cents(471_249)));
}

#[test]
fn full_months_and_a_fixed_range() {
    let d = household();
    let full = last_12_full(date(2026, 11, 20));
    assert_eq!(total(&d, full, Scope::All), (253, Money::from_cents(6_471_791)));
    assert_eq!(buckets(full).len(), 12);
    let m = matched(full, d.first_bill_date()).unwrap_or_else(|| panic!("no comparison"));
    assert_eq!(d.total(m.current, Scope::All) - d.total(m.prior, Scope::All), Money::from_cents(26_509));
    let custom = Period { from: date(2026, 9, 1), to: date(2026, 11, 20) };
    assert_eq!(total(&d, custom, Scope::All), (59, Money::from_cents(1_484_149)));
    assert_eq!(d.total(custom, Scope::Utilities), Money::from_cents(109_984));
    let early = Period { from: date(2024, 1, 1), to: date(2024, 3, 31) };
    assert_eq!(total(&d, early, Scope::All).0, 0);
    assert!(matched(early, d.first_bill_date()).is_none());
}
