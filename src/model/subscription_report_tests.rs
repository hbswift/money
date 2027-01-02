//! Made-up payees and figures throughout.

use super::*;
use crate::model::expenses::BillInput;
use crate::model::reminders::Reminder;
use crate::model::splits::SplitLine;
use crate::model::subscriptions::Step;

pub(super) fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("{y}-{m}-{d}"))
}

pub(super) fn usd(cents: i64) -> Money {
    Money::from_cents(cents)
}

pub(super) fn bill(d: &mut Data, payee: &str, date: Date, cents: i64) -> BillId {
    let category = d.categories[0].id;
    d.add_bill(BillInput { date, category, amount: usd(cents), payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() })
}

/// `payee`'s `(month of 2026, day, cents)` bills.
pub(super) fn book(payee: &str, bills: &[(u32, u32, i64)]) -> Data {
    let mut d = Data::new_file();
    for (m, dd, cents) in bills {
        bill(&mut d, payee, day(2026, *m, *dd), *cents);
    }
    d
}

pub(super) fn monthly(d: &mut Data, payee: &str, dd: u32, months: std::ops::RangeInclusive<u32>, cents: i64) {
    for m in months {
        bill(d, payee, day(2026, m, dd), cents);
    }
}

pub(super) fn possible(d: &Data, today: Date) -> Vec<(String, u8, usize)> {
    d.subscription_report(today).possible.into_iter().map(|t| (t.payee, t.every, t.charges.len())).collect()
}

/// Confirms the only suggestion.
pub(super) fn confirm(d: &mut Data, today: Date) -> SubscriptionId {
    let mut found = d.subscription_report(today).possible;
    assert_eq!(found.len(), 1, "{found:?}");
    let t = found.remove(0);
    d.add_subscription(&t.payee, t.every, t.charges.iter().map(|c| c.bill).collect(), Stage::Active)
}

pub(super) fn entry(d: &Data, id: SubscriptionId, today: Date) -> Entry {
    let r = d.subscription_report(today);
    r.current.into_iter().chain(r.archived).chain(r.dismissed).find(|e| e.id == id).unwrap_or_else(|| panic!("no entry"))
}

pub(super) const NOV: fn() -> Date = || day(2026, 11, 20);

#[test]
fn three_steady_months_are_suggested_and_two_are_not() {
    let d = book("Book Corner", &[(9, 8, 899), (10, 8, 899), (11, 8, 899)]);
    assert_eq!(possible(&d, NOV()), vec![("Book Corner".into(), 1, 3)]);
    assert_eq!(possible(&book("Book Corner", &[(10, 8, 899), (11, 8, 899)]), NOV()), vec![]);
}

#[test]
fn every_reminder_repeat_is_found_and_weekly_is_not() {
    for every in crate::model::reminders::EVERY {
        let mut d = Data::new_file();
        let n = if every == 12 { 2 } else { 3 };
        for i in 0..n {
            bill(&mut d, "Steady", day(2026, 11, 8).add_months(-i * i32::from(every)), 4_000);
        }
        assert_eq!(possible(&d, NOV()), vec![("Steady".into(), every, n as usize)]);
    }
    let mut weekly = Data::new_file();
    for i in 0..20 {
        bill(&mut weekly, "Veg Box", day(2026, 11, 19).add_days(-7 * i), 2_500);
    }
    assert_eq!(possible(&weekly, NOV()), vec![]);
}

#[test]
fn dates_that_drift_stay_one_charge() {
    // Weekends move a 14th; a 31st lands on the month's last day; a 30-day cycle creeps back.
    for dates in [vec![(6, 15), (7, 14), (8, 14), (9, 16), (10, 14), (11, 16)], vec![(6, 30), (7, 31), (8, 31), (9, 30), (10, 31)], vec![(6, 30), (7, 30), (8, 29), (9, 28), (10, 28)]] {
        let bills: Vec<(u32, u32, i64)> = dates.iter().map(|(m, d)| (*m, *d, 999)).collect();
        assert_eq!(possible(&book("StreamFlix", &bills), NOV()), vec![("StreamFlix".into(), 1, bills.len())], "{bills:?}");
    }
}

#[test]
fn the_next_date_keeps_the_usual_day() {
    for (bills, today, next) in [
        // A 31st after a February, then a leap one.
        (vec![day(2026, 12, 31), day(2027, 1, 31), day(2027, 2, 28)], day(2027, 3, 1), day(2027, 3, 31)),
        (vec![day(2027, 12, 31), day(2028, 1, 31), day(2028, 2, 29)], day(2028, 3, 1), day(2028, 3, 31)),
        // The last one moved by a weekend.
        (vec![day(2026, 8, 14), day(2026, 9, 14), day(2026, 10, 14), day(2026, 11, 16)], day(2026, 11, 20), day(2026, 12, 14)),
        // Charged today: the next one is a month on, not today.
        (vec![day(2026, 9, 20), day(2026, 10, 20), day(2026, 11, 20)], day(2026, 11, 20), day(2026, 12, 20)),
        // Expected today and not logged.
        (vec![day(2026, 8, 20), day(2026, 9, 20), day(2026, 10, 20)], day(2026, 11, 20), day(2026, 11, 20)),
    ] {
        let mut d = Data::new_file();
        for date in &bills {
            bill(&mut d, "Gym", *date, 4_500);
        }
        let id = confirm(&mut d, today);
        let e = entry(&d, id, today);
        assert_eq!(e.next, Some(next), "{bills:?}");
        assert_eq!(e.yearly, usd(54_000), "twelve charges whatever the day");
    }
}

#[test]
fn a_yearly_charge_from_feb_29_is_yearly() {
    let mut d = Data::new_file();
    for date in [day(2028, 2, 29), day(2029, 2, 28)] {
        bill(&mut d, "Photo Vault", date, 3_999);
    }
    let id = confirm(&mut d, day(2029, 3, 1));
    let e = entry(&d, id, day(2029, 3, 1));
    assert_eq!((e.track.every, e.yearly), (12, usd(3_999)));
    assert!(e.next.is_some_and(|n| n.year() == 2030 && n.month() == 2));
}

#[test]
fn a_missing_month_is_a_gap_not_an_end() {
    let d = book("StreamFlix", &[(5, 14, 999), (6, 14, 999), (8, 14, 999), (9, 14, 999), (10, 14, 999), (11, 14, 999)]);
    assert_eq!(possible(&d, NOV()), vec![("StreamFlix".into(), 1, 6)]);
}

/// The issue's example: $9.99 to $12.99 is $3 more, $36 over a year.
#[test]
fn a_price_rise_is_told_with_its_year() {
    let mut d = book("StreamFlix", &[]);
    monthly(&mut d, "StreamFlix", 14, 1..=7, 999);
    monthly(&mut d, "StreamFlix", 14, 8..=11, 1_299);
    let id = confirm(&mut d, NOV());
    let t = entry(&d, id, NOV()).track;
    assert_eq!(t.changed, Some(PriceChange { from: usd(999), to: usd(1_299), date: day(2026, 8, 14) }));
    assert_eq!((t.price, t.year_change()), (Some(usd(1_299)), Some(usd(300))));
    assert_eq!(per_year(usd(300), t.every), usd(3_600));
    assert_eq!(t.year_ago, Some((usd(999), false)), "it started since");
}

#[test]
fn a_new_price_counts_from_its_first_charge_at_a_payee_with_nothing_else() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 1..=10, 999);
    let id = confirm(&mut d, day(2026, 10, 20));
    bill(&mut d, "StreamFlix", day(2026, 11, 14), 1_299);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.price, t.changed.map(|c| c.date)), (Some(usd(1_299)), Some(day(2026, 11, 14))));
}

#[test]
fn an_extra_payment_a_refund_and_a_free_month_are_not_prices() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 3..=11, 999);
    let id = confirm(&mut d, NOV());
    // A film rented two days before the charge, at an amount a new price could have.
    bill(&mut d, "StreamFlix", day(2026, 9, 12), 1_299);
    bill(&mut d, "StreamFlix", day(2026, 11, 15), -999);
    bill(&mut d, "StreamFlix", day(2026, 2, 14), 0);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.price, t.changed, t.others), (9, Some(usd(999)), None, 1));
}

#[test]
fn another_amount_for_one_month_goes_straight_back() {
    let mut d = book("StreamFlix", &[(3, 14, 999), (4, 14, 999), (5, 14, 999), (6, 14, 1_499), (7, 14, 999), (8, 14, 999), (9, 14, 999), (10, 14, 999), (11, 14, 999)]);
    let id = confirm(&mut d, NOV());
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.charges[3].kind, t.price, t.changed), (9, Kind::OneOff, Some(usd(999)), None));
}

#[test]
fn a_first_month_discount_is_not_a_rise() {
    let mut d = book("StreamFlix", &[(7, 14, 99), (8, 14, 999), (9, 14, 999), (10, 14, 999), (11, 14, 999)]);
    let id = confirm(&mut d, NOV());
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.charges[0].kind, t.changed, t.year_change()), (5, Kind::Intro, None, Some(Money::ZERO)));
    assert_eq!(kinds(&[usd(499), usd(499), usd(499), usd(999), usd(999)], 1)[..4], [Kind::Intro, Kind::Intro, Kind::Intro, Kind::Regular]);
    // A whole first year at a price was a price.
    assert_eq!(kinds(&[usd(3_999), usd(4_999)], 12), [Kind::Regular; 2]);
}

#[test]
fn groceries_coffee_and_varying_bills_are_not_suggested() {
    let mut d = Data::new_file();
    let amounts = [18_412, 9_377, 13_208, 15_511, 11_046, 17_930, 10_263, 12_784];
    for week in 0..50i64 {
        let date = day(2026, 11, 19).add_days(-7 * week);
        bill(&mut d, "Fresh Market", date, amounts[(week * 3 % 8) as usize] + week * 17);
        bill(&mut d, "Corner Coffee", date, 450);
        bill(&mut d, "Corner Coffee", date.add_days(-3), 450);
    }
    for (m, cents) in [(6, 8_412), (7, 9_930), (8, 10_105), (9, 9_001), (10, 7_733), (11, 8_250)] {
        bill(&mut d, "City Power", day(2026, m, 12), cents);
    }
    assert_eq!(possible(&d, NOV()), vec![]);
}

/// Two years of visits on random days at round prices, where equal amounts are common: hardly one
/// payee in two hundred falls in step by chance. (The numbers are the same every run.)
#[test]
fn random_visits_at_round_prices_are_not_suggested() {
    let mut seed: u64 = 88_172_645_463_325_252;
    let mut random = move |n: i64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as i64
    };
    let (mut payees, mut wrong) = (0, Vec::new());
    for _ in 0..100 {
        let mut d = Data::new_file();
        for (payee, gap, step) in [("Grocer", 7, 1), ("Cafe", 4, 50), ("Barber", 38, 1_000), ("Cinema", 30, 500), ("Chemist", 45, 250)] {
            payees += 1;
            let mut date = day(2024, 12, 1).add_days(random(20));
            while date <= NOV() {
                bill(&mut d, payee, date, 1_000 + step * random(if step == 1 { 9_000 } else { 4 }));
                date = date.add_days(1 + random(2 * gap));
            }
        }
        wrong.extend(possible(&d, NOV()));
    }
    assert!(wrong.len() * 200 <= payees, "{} of {payees}: {wrong:?}", wrong.len());
}

#[test]
fn a_subscription_is_found_among_a_payees_purchases() {
    let mut d = Data::new_file();
    monthly(&mut d, "Megastore", 14, 1..=11, 1_499);
    for i in 0..40i64 {
        bill(&mut d, "Megastore", day(2026, 11, 18).add_days(-8 * i), 2_013 + i * 311);
    }
    assert_eq!(possible(&d, NOV()), vec![("Megastore".into(), 1, 11)]);
    let id = confirm(&mut d, NOV());
    // A purchase where December's charge would be says nothing about the price, until it is
    // charged again.
    bill(&mut d, "Megastore", day(2026, 12, 13), 1_799);
    assert_eq!(entry(&d, id, day(2026, 12, 14)).track.price, Some(usd(1_499)));
    bill(&mut d, "Megastore", day(2027, 1, 14), 1_799);
    assert_eq!(entry(&d, id, day(2027, 1, 20)).track.price, Some(usd(1_799)));
}

#[test]
fn two_plans_at_one_payee_keep_their_own_bills() {
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 14, 1..=11, 299);
    monthly(&mut d, "Orchard", 16, 1..=8, 1_099);
    monthly(&mut d, "Orchard", 16, 9..=11, 1_299);
    let found = d.subscription_report(NOV()).possible;
    assert_eq!(found.iter().map(|t| (t.price, t.charges.len())).collect::<Vec<_>>(), vec![(Some(usd(1_299)), 11), (Some(usd(299)), 11)]);
    for t in found {
        d.add_subscription(&t.payee, t.every, t.charges.iter().map(|c| c.bill).collect(), Stage::Active);
    }
    bill(&mut d, "Orchard", day(2026, 12, 14), 299);
    bill(&mut d, "Orchard", day(2026, 12, 16), 1_299);
    let r = d.subscription_report(day(2026, 12, 20));
    assert!(r.current.iter().all(|e| e.track.charges.len() == 12 && e.track.last().map(|c| Some(c.amount)) == Some(e.track.price)));
    assert_eq!(r.monthly, usd(1_598));
}

#[test]
fn debts_are_never_suggested() {
    use crate::model::AccountCategory as C;
    let mut d = Data::new_file();
    let loan = d.add_account("Car Loan", C::Loan);
    d.add_account("Visa Card", C::CreditCard);
    monthly(&mut d, "Auto Finance", 10, 5..=11, 52_000);
    monthly(&mut d, "visa card", 12, 5..=11, 25_000);
    monthly(&mut d, "Gym", 1, 5..=11, 4_500);
    assert_eq!(possible(&d, NOV()), vec![("Auto Finance".into(), 1, 7), ("Gym".into(), 1, 7)]);
    // One bill of it says it pays the loan: none of them is a subscription.
    if let Some(b) = d.bills.iter_mut().find(|b| b.payee == "Auto Finance") {
        b.debt = Some(loan);
    }
    assert_eq!(possible(&d, NOV()), vec![("Gym".into(), 1, 7)]);
}

#[test]
fn a_split_bill_is_one_charge_at_its_full_amount() {
    let mut d = Data::new_file();
    monthly(&mut d, "Bundle Co", 9, 8..=11, 6_000);
    let (a, b) = (d.categories[3].id, d.categories[4].id);
    for x in &mut d.bills {
        x.category = a;
        x.splits = vec![SplitLine { category: a, amount: usd(4_000) }, SplitLine { category: b, amount: usd(2_000) }];
    }
    let t = d.subscription_report(NOV()).possible.remove(0);
    assert_eq!((t.charges.len(), t.price), (4, Some(usd(6_000))));
}

#[test]
fn what_stopped_long_ago_is_not_suggested() {
    let mut d = book("Old Club", &[(1, 5, 2_000), (2, 5, 2_000), (3, 5, 2_000), (4, 5, 2_000)]);
    assert_eq!(possible(&d, NOV()).len(), 1, "as of the book's newest bill, not today");
    bill(&mut d, "Someone", NOV(), 1_234);
    assert_eq!(possible(&d, NOV()), vec![]);
}

#[test]
fn the_headline_counts_active_prices_and_the_year_without_pauses() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 6..=11, 1_549);
    let stream = confirm(&mut d, NOV());
    for y in [2025, 2026] {
        bill(&mut d, "Photo Vault", day(y, 10, 24), 3_999);
    }
    let vault = confirm(&mut d, NOV());
    let r = d.subscription_report(NOV());
    assert_eq!((r.monthly, r.yearly), (usd(1_882), usd(1_549 * 12 + 3_999)), "15.49 and a twelfth of 39.99");
    // Paused to Mar 1: December, January and February are left out of the year, and the month
    // has only what is active.
    assert!(d.step_subscription(stream, Step::Pause { until: day(2027, 3, 1) }, NOV()));
    let r = d.subscription_report(NOV());
    assert_eq!((r.monthly, r.yearly, r.paused), (usd(333), usd(1_549 * 9 + 3_999), 1));
    assert_eq!(entry(&d, stream, NOV()).next, Some(day(2027, 3, 14)));
    // The day it resumes counts as active, with nothing saved.
    let r = d.subscription_report(day(2027, 3, 1));
    assert_eq!((r.monthly, r.paused), (usd(1_882), 0));
    // Archived ones never count.
    for id in [stream, vault] {
        assert!(d.step_subscription(id, Step::Archive { ended: NOV() }, NOV()));
    }
    let r = d.subscription_report(NOV());
    assert_eq!((r.monthly, r.yearly, r.current.len(), r.archived.len()), (Money::ZERO, Money::ZERO, 0, 2));
}

#[test]
fn a_bill_during_a_pause_is_pointed_out_until_it_is_back() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 6..=11, 1_549);
    let id = confirm(&mut d, NOV());
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 2, 1) }, NOV()));
    // The day it was paused is before the pause; the day it resumes is after it.
    bill(&mut d, "StreamFlix", NOV(), 500);
    assert_eq!(entry(&d, id, NOV()).unexpected, vec![]);
    let during = bill(&mut d, "StreamFlix", day(2026, 12, 14), 1_549);
    assert_eq!(entry(&d, id, day(2026, 12, 15)).unexpected, vec![during]);
    // The book was closed across the resume date: still said, until a later charge.
    assert_eq!(entry(&d, id, day(2027, 2, 10)).unexpected, vec![during]);
    bill(&mut d, "StreamFlix", day(2027, 2, 1), 1_549);
    assert_eq!(entry(&d, id, day(2027, 2, 10)).unexpected, vec![]);
}

#[test]
fn an_archived_one_keeps_its_bills_and_points_out_later_ones() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 5..=10, 1_099);
    let id = confirm(&mut d, day(2026, 10, 20));
    let ended = day(2026, 10, 19);
    assert!(d.step_subscription(id, Step::Archive { ended }, NOV()));
    let bills = d.bills.clone();
    let e = entry(&d, id, NOV());
    assert_eq!((e.track.charges.len(), e.next, e.yearly, e.unexpected.len()), (6, None, Money::ZERO, 0));
    assert_eq!(possible(&d, NOV()), vec![], "not suggested again from its old bills");
    let late = bill(&mut d, "Tunes", day(2026, 11, 19), 1_099);
    assert_eq!(entry(&d, id, NOV()).unexpected, vec![late]);
    assert_eq!(d.subscription(id).map(|s| s.stage), Some(Stage::Archived { ended }), "never restored by itself");
    assert_eq!(d.bills[..6], bills[..]);
}

#[test]
fn a_dismissed_one_stays_dismissed_as_it_goes_on() {
    let mut d = Data::new_file();
    monthly(&mut d, "Landlord", 1, 5..=9, 150_000);
    let t = d.subscription_report(day(2026, 9, 20)).possible.remove(0);
    d.add_subscription(&t.payee, t.every, t.charges.iter().map(|c| c.bill).collect(), Stage::Dismissed);
    monthly(&mut d, "Landlord", 1, 10..=11, 155_000);
    let r = d.subscription_report(NOV());
    assert_eq!((r.possible.len(), r.current.len(), r.dismissed[0].track.charges.len()), (0, 0, 7));
}

/// Renames bill `id` as the bill form does.
pub(super) fn rename(d: &mut Data, id: BillId, payee: &str) {
    let b = d.bill(id).cloned().unwrap_or_else(|| panic!("bill"));
    d.update_bill(id, BillInput { date: b.date, category: b.category, amount: b.amount, payee: payee.into(), note: b.note, tags: b.tags, debt: b.debt, splits: b.splits });
}

#[test]
fn renaming_most_of_its_bills_renames_it_and_one_takes_that_one_out() {
    let mut d = Data::new_file();
    monthly(&mut d, "STRMFLX 0042", 14, 1..=3, 999);
    let id = confirm(&mut d, day(2026, 3, 20));
    monthly(&mut d, "STRMFLX 0042", 14, 4..=11, 999);
    let ids: Vec<BillId> = d.bills.iter().map(|b| b.id).collect();
    rename(&mut d, ids[10], "Someone Else");
    let e = entry(&d, id, NOV());
    assert_eq!((e.track.payee.as_str(), e.track.charges.len()), ("STRMFLX 0042", 10));
    // The newest first, as a person would, though only the oldest three were confirmed.
    for b in ids.iter().rev() {
        rename(&mut d, *b, "StreamFlix");
    }
    bill(&mut d, "StreamFlix", day(2026, 12, 14), 999);
    let e = entry(&d, id, day(2026, 12, 20));
    assert_eq!((e.track.payee.as_str(), e.track.charges.len()), ("StreamFlix", 12));
    assert!(d.subscription_report(day(2026, 12, 20)).possible.is_empty());
}

#[test]
fn editing_recategorising_and_deleting_bills_keeps_it() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 1..=3, 1_099);
    let id = confirm(&mut d, day(2026, 3, 20));
    monthly(&mut d, "Tunes", 19, 4..=11, 1_099);
    let other = d.categories[5].id;
    d.bills.iter_mut().for_each(|b| b.category = other);
    assert_eq!(entry(&d, id, NOV()).track.category, other);
    // Every bill it was confirmed with goes: the others were noted first.
    let first: Vec<BillId> = d.bills.iter().take(3).map(|b| b.id).collect();
    for b in first {
        assert!(d.delete_bill(b));
    }
    assert_eq!(entry(&d, id, NOV()).track.charges.len(), 8);
    // Every bill goes, and they are imported again.
    for b in d.bills.iter().map(|b| b.id).collect::<Vec<_>>() {
        d.delete_bill(b);
    }
    let e = entry(&d, id, NOV());
    assert_eq!((e.track.payee.as_str(), e.track.price, e.next, e.yearly), ("Tunes", None, None, Money::ZERO));
    monthly(&mut d, "Tunes", 19, 1..=11, 1_099);
    assert_eq!(entry(&d, id, NOV()).track.charges.len(), 11);
}

#[test]
fn older_bills_imported_later_join_its_history() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 7..=11, 1_099);
    let id = confirm(&mut d, NOV());
    monthly(&mut d, "Tunes", 19, 1..=6, 999);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.changed.map(|c| (c.from, c.date))), (11, Some((usd(999), day(2026, 7, 19)))));
}

#[test]
fn bills_expected_and_not_logged_are_counted() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 4..=8, 1_099);
    let id = confirm(&mut d, day(2026, 8, 20));
    assert_eq!(entry(&d, id, day(2026, 9, 20)).missed, 0, "a day late is not missed");
    assert_eq!(entry(&d, id, NOV()).missed, 2);
}

#[test]
fn a_future_bill_is_not_a_charge_yet() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 7..=10, 1_099);
    let id = confirm(&mut d, day(2026, 10, 20));
    bill(&mut d, "Tunes", day(2026, 11, 19), 1_299);
    let e = entry(&d, id, day(2026, 11, 1));
    assert_eq!((e.track.charges.len(), e.track.price, e.next), (4, Some(usd(1_099)), Some(day(2026, 11, 19))));
}

#[test]
fn an_existing_reminder_is_linked_and_never_a_debts_or_anothers() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 7..=11, 1_099);
    let category = d.categories[0].id;
    let mut reminder = |payee: &str, every: u8, debt| {
        let id = ReminderId(d.new_id());
        d.reminders.push(Reminder { id, payee: payee.into(), category, debt, seed: None, every, anchor: day(2026, 12, 19), paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() });
        id
    };
    reminder("Tunes", 12, None);
    let right = reminder(" TUNES ", 1, None);
    let id = confirm(&mut d, NOV());
    assert_eq!(entry(&d, id, NOV()).reminder, Some(right));
    // Gone: it can be linked to one made since, which is offered rather than a second.
    d.delete_reminder(right);
    let e = entry(&d, id, NOV());
    assert_eq!((e.reminder, e.reminder_like), (None, None));
    let made = { let id = ReminderId(d.new_id()); let mut r = d.reminders[0].clone(); (r.id, r.every) = (id, 1); d.reminders.push(r); id };
    assert_eq!(entry(&d, id, NOV()).reminder_like, Some(made));
}

/// The page opens on thousands of bills without a wait.
#[test]
fn ten_thousand_bills_are_quick() {
    let mut d = Data::new_file();
    for i in 0..10_000i64 {
        let payee = ["Fresh Market", "Corner Coffee", "Shell", "Megastore"][(i % 4) as usize];
        bill(&mut d, payee, day(2026, 11, 19).add_days(-(i / 3)), 400 + (i * 7_919) % 9_000);
    }
    monthly(&mut d, "Tunes", 19, 1..=11, 1_099);
    let started = std::time::Instant::now();
    let found = d.subscription_report(NOV()).possible;
    let took = started.elapsed();
    assert!(found.iter().any(|t| t.payee == "Tunes"));
    assert!(took.as_millis() < 2_000, "{took:?}, unoptimised");
    // Renaming and deleting one after another, with a subscription saved.
    confirm(&mut d, NOV());
    let started = std::time::Instant::now();
    for id in d.bills.iter().rev().take(20).map(|b| b.id).collect::<Vec<_>>() {
        rename(&mut d, id, "Renamed");
        assert!(d.delete_bill(id));
    }
    assert!(started.elapsed().as_millis() < 10_000, "{:?}, unoptimised", started.elapsed());
}
