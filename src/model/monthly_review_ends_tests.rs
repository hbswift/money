//! Which two snapshots stand for a month.

use super::*;
use super::tests::{balances, between, full, october, on, recorded};
use crate::model::demo;

#[test]
fn a_months_change_is_between_the_snapshots_nearest_its_first_and_last_day() {
    let today = on(2026, 12, 20);
    let of = |dates: &[Date], m: u32| between(&recorded(dates).month_review(on(2026, m, 1), today));
    let every = |day: i64| -> Vec<Date> { (1..=12).map(|m| on(2026, m, 1).add_days(day - 1)).collect() };
    // On the 1st, at each month's end, and a few days either side.
    assert_eq!(of(&every(1), 10), Some((october(), on(2026, 11, 1))));
    let ends: Vec<Date> = (1..=11).map(|m| on(2026, m, 1).last_of_month()).collect();
    assert_eq!(of(&ends, 10), Some((on(2026, 9, 30), on(2026, 10, 31))));
    assert_eq!(of(&ends, 2), Some((on(2026, 1, 31), on(2026, 2, 28))));
    assert_eq!(of(&[on(2026, 9, 28), on(2026, 11, 3)], 10), Some((on(2026, 9, 28), on(2026, 11, 3))));
    // Several in the month: the ones nearest its ends.
    assert_eq!(of(&[on(2026, 10, 2), on(2026, 10, 14), on(2026, 10, 30), on(2026, 11, 3)], 10), Some((on(2026, 10, 2), on(2026, 10, 30))));
    // In the middle of each month, on any day: every month has its change, and each begins where the
    // one before it ended.
    for day in 12..=17 {
        let mut last = None;
        for m in 2..=11 {
            let now = of(&every(day), m);
            assert!(now.is_some(), "day {day}, month {m}");
            if let (Some((_, to)), Some((from, _))) = (last, now) { assert_eq!(from, to, "day {day}, month {m}"); }
            last = now;
        }
    }
    assert_eq!(of(&every(15), 11), Some((on(2026, 11, 15), on(2026, 12, 15))), "one snapshot isn't both ends of November");
    assert_eq!(of(&every(15), 2), Some((on(2026, 2, 15), on(2026, 3, 15))));
    // As near on both sides: the one inside the month.
    assert_eq!(of(&[on(2026, 9, 28), on(2026, 10, 4), on(2026, 10, 28), on(2026, 11, 3)], 10), Some((on(2026, 10, 4), on(2026, 10, 28))));
    // Sixteen days off counts, and seventeen doesn't.
    assert_eq!(of(&[on(2026, 9, 15), on(2026, 11, 16)], 10), Some((on(2026, 9, 15), on(2026, 11, 16))));
    assert_eq!(of(&[on(2026, 9, 14), on(2026, 11, 16)], 10), None);
    assert_eq!(of(&[on(2026, 9, 15), on(2026, 11, 17)], 10), None);
}

/// Every year from 2023 to 2030 has its two leap years and each weekday at each place in a month.
#[test]
fn updating_once_a_month_on_any_day_or_every_week_always_gives_a_change() {
    let (from, to) = (on(2023, 1, 1), on(2030, 12, 31));
    let months: Vec<Date> = (0..).map(|n| from.add_months(n)).take_while(|m| *m <= to).collect();
    let check = |d: &Data, how: &str| for month in &months[1..months.len() - 1] {
        let r = d.month_review(*month, to);
        let (a, b) = between(&r).unwrap_or_else(|| panic!("{how}: nothing for {month}"));
        assert!((APART_DAYS..=45).contains(&a.days_until(b)), "{how}: {a} to {b} for {month}");
        assert_eq!(balances(&r).1, Standing::Settled, "{how}, {month}");
    };
    for day in 1..=31 {
        let usual: Vec<Date> = months.iter().map(|m| m.add_days(day - 1).min(m.last_of_month())).collect();
        check(&recorded(&usual), &format!("on day {day}"));
    }
    for weekday in 0..7 {
        let weekly: Vec<Date> = (0..).map(|n| from.add_days(weekday + 7 * n)).take_while(|d| *d <= to).collect();
        check(&recorded(&weekly), &format!("weekly from day {weekday}"));
    }
}

#[test]
fn balances_dated_ahead_of_today_wait_for_their_day() {
    let d = recorded(&[october(), on(2026, 11, 1)]);
    let r = d.month_review(october(), on(2026, 10, 10));
    assert_eq!((between(&r), balances(&r).0), (None, &Balances::SoFar { last: Some(october()) }));
    assert_eq!(r.worth, Worth::Unknown { missing: Ends::End, before: Some(october()), after: None });
    assert_eq!(between(&d.month_review(october(), on(2026, 11, 1))), Some((october(), on(2026, 11, 1))));
}

#[test]
fn balances_near_an_end_are_at_least_twenty_days_from_those_near_the_other() {
    let today = on(2026, 12, 20);
    let of = |dates: &[Date]| between(&recorded(dates).month_review(october(), today));
    assert_eq!(of(&[on(2026, 10, 5), on(2026, 10, 24)]), None);
    assert_eq!(of(&[on(2026, 10, 5), on(2026, 10, 25)]), Some((on(2026, 10, 5), on(2026, 10, 25))));
    // The nearest to Oct 1 is too near the other, so the next nearest is.
    assert_eq!(of(&[on(2026, 9, 24), on(2026, 10, 3), on(2026, 10, 20)]), Some((on(2026, 9, 24), on(2026, 10, 20))));
}

/// What the page offers to record: the month's first day, today while that stands for its end, or the
/// day after it. It always settles the end it is offered for, and never undoes the other.
#[test]
fn recording_the_balances_it_asks_for_gives_the_change() {
    let days: Vec<Date> = (0..75).map(|n| on(2026, 9, 10).add_days(n)).collect();
    for (i, a) in days.iter().enumerate() {
        for b in &days[i..] {
            for today in [on(2026, 11, 2), on(2026, 11, 16), on(2026, 12, 20)] {
                // (From none at all, where both are after today.)
                let mut dates: Vec<Date> = [*a, *b].into_iter().filter(|d| *d <= today).collect();
                dates.dedup();
                let mut steps = 0;
                loop {
                    let r = recorded(&dates).month_review(october(), today);
                    let Worth::Unknown { missing, .. } = r.worth else { break };
                    let offered = match missing {
                        Ends::Start => october(),
                        _ if on(2026, 10, 31).days_until(today) <= NEAR_DAYS => today,
                        _ => on(2026, 11, 1),
                    };
                    assert!(!dates.contains(&offered), "{a}, {b}: {offered} is there already");
                    dates.push(offered);
                    dates.sort();
                    let after = recorded(&dates).month_review(october(), today);
                    assert!(missing == Ends::Start || balances(&after).1 == Standing::Settled, "{a}, {b}: {offered}");
                    steps += 1;
                    assert!(steps <= if missing == Ends::Both { 1 } else { 2 }, "{a}, {b} on {today}");
                }
            }
        }
    }
}

#[test]
fn without_balances_near_both_ends_there_is_no_change_and_the_rest_is_as_usual() {
    let today = on(2026, 12, 20);
    let of = |dates: &[Date]| {
        let r = recorded(dates).month_review(october(), today);
        let (b, standing) = balances(&r);
        (r.worth.clone(), b.clone(), standing)
    };
    let unknown = |missing, before, after| Worth::Unknown { missing, before, after };
    // A missed month, and balances further off: nothing is stretched over several months.
    let (sep, nov) = (on(2026, 9, 1), on(2026, 11, 1));
    let (worth, _, standing) = of(&[on(2026, 8, 1), sep, nov]);
    assert_eq!((worth, standing), (unknown(Ends::Start, Some(sep), Some(nov)), Standing::Settled));
    assert_eq!(of(&[on(2026, 9, 12), on(2026, 11, 20)]).0, unknown(Ends::Both, Some(on(2026, 9, 12)), Some(on(2026, 11, 20))));
    // The latest month, before its balances are updated.
    assert_eq!(of(&[sep, october()]), (unknown(Ends::End, Some(october()), None), Balances::Missing { last: Some(october()) }, Standing::Open));
    // Only one: it stands for the day it is near, and from the middle of the month for neither.
    assert_eq!(of(&[on(2026, 10, 12)]).0, unknown(Ends::End, Some(on(2026, 10, 12)), None));
    for day in 13..=20 {
        let only = on(2026, 10, day);
        assert_eq!(of(&[only]), (unknown(Ends::Both, Some(only), None), Balances::Missing { last: Some(only) }, Standing::Open));
    }
    assert_eq!(of(&[on(2026, 10, 21)]).0, unknown(Ends::Start, None, Some(on(2026, 10, 21))));
    // Two that say what half a month did.
    let mid = on(2026, 10, 16);
    assert_eq!(of(&[october(), mid]), (unknown(Ends::End, Some(mid), None), Balances::Missing { last: Some(mid) }, Standing::Open));
    let (worth, b, standing) = of(&[mid, nov]);
    assert_eq!((worth, standing), (unknown(Ends::Start, None, Some(mid)), Standing::Settled));
    assert!(matches!(b, Balances::Recorded { on, .. } if on == nov));
    let (worth, b, standing) = of(&[nov]);
    assert_eq!((worth, standing), (unknown(Ends::Start, None, Some(nov)), Standing::Settled));
    assert!(matches!(b, Balances::Recorded { on, .. } if on == nov), "the first balances end the month before them");
    assert!(matches!(of(&[on(2026, 12, 15)]), (Worth::Unknown { missing: Ends::Both, .. }, Balances::BeforeFirst { .. }, Standing::Look)));
    assert!(matches!(of(&[]), (Worth::Unknown { missing: Ends::Both, before: None, after: None }, Balances::Missing { last: None }, Standing::Open)));
    // Income, spent and kept don't wait for balances.
    let mut d = full();
    let was = d.month_review(october(), demo::today());
    d.snapshots.clear();
    let r = d.month_review(october(), demo::today());
    assert_eq!((r.flow, r.kept(), r.rate_tenths()), (was.flow, was.kept(), was.rate_tenths()));
}
