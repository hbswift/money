//! Which bills are the charge and what its price did, where bills could be read two ways; and
//! what it is called and warned about. Made-up payees and figures throughout.

use super::tests::{NOV, bill, book, confirm, day, entry, monthly, possible, rename, usd};
use super::*;
use crate::model::reminders::Reminder;
use crate::model::subscriptions::Step;

#[test]
fn the_old_price_on_another_day_doesnt_undo_a_rise() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 1..=8, 999);
    let id = confirm(&mut d, day(2026, 8, 20));
    monthly(&mut d, "StreamFlix", 14, 9..=11, 1_299);
    bill(&mut d, "StreamFlix", day(2026, 11, 28), 999);
    let e = entry(&d, id, day(2026, 11, 30));
    assert_eq!((e.track.charges.len(), e.track.price, e.track.others, e.yearly), (11, Some(usd(1_299)), 1, usd(15_588)));
}

#[test]
fn purchases_at_either_price_dont_hide_a_rise() {
    // The new price was paid twice before, for something else.
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 1..=7, 999);
    let id = confirm(&mut d, day(2026, 7, 20));
    bill(&mut d, "StreamFlix", day(2026, 2, 3), 1_299);
    bill(&mut d, "StreamFlix", day(2026, 5, 27), 1_299);
    monthly(&mut d, "StreamFlix", 14, 8..=11, 1_299);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.price, possible(&d, NOV())), (11, Some(usd(1_299)), vec![]));
    // The old price is paid once more, near the day.
    for dd in [10, 13, 14, 15, 19] {
        let mut d = Data::new_file();
        monthly(&mut d, "StreamFlix", 14, 1..=4, 999);
        let id = confirm(&mut d, day(2026, 4, 20));
        monthly(&mut d, "StreamFlix", 14, 5..=11, 1_299);
        bill(&mut d, "StreamFlix", day(2026, 11, dd), 999);
        let t = entry(&d, id, NOV()).track;
        assert_eq!((t.charges.len(), t.price, t.others), (11, Some(usd(1_299)), 1), "{dd}");
    }
    // Or in the month after the rise, and again later.
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 16, 1..=6, 1_200);
    let id = confirm(&mut d, day(2026, 6, 20));
    monthly(&mut d, "StreamFlix", 16, 7..=11, 1_548);
    bill(&mut d, "StreamFlix", day(2026, 8, 12), 1_200);
    bill(&mut d, "StreamFlix", day(2026, 10, 12), 1_200);
    assert_eq!(entry(&d, id, NOV()).track.price, Some(usd(1_548)));
    // A real fall back to it, and a gap, still read as they are.
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 14, 1..=4, 999);
    let id = confirm(&mut d, day(2026, 4, 20));
    monthly(&mut d, "StreamFlix", 14, 5..=7, 1_299);
    monthly(&mut d, "StreamFlix", 14, 10..=11, 999);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.price, t.changed.map(|c| c.from)), (9, Some(usd(999)), Some(usd(1_299))));
}

#[test]
fn a_rise_is_seen_past_another_plan_and_a_lone_purchase_nearer_the_old_price() {
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 14, 1..=6, 999);
    let id = confirm(&mut d, day(2026, 6, 20));
    monthly(&mut d, "Orchard", 15, 1..=11, 1_099);
    monthly(&mut d, "Orchard", 14, 7..=11, 1_499);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.price), (11, Some(usd(1_499))));
    let mut d = Data::new_file();
    monthly(&mut d, "Megastore", 14, 1..=10, 1_499);
    let id = confirm(&mut d, day(2026, 10, 20));
    for (m, dd, cents) in [(2, 3, 4_310), (4, 27, 760), (6, 2, 2_215), (8, 30, 9_120), (11, 16, 1_599), (11, 14, 1_799), (12, 14, 1_799)] {
        bill(&mut d, "Megastore", day(2026, m, dd), cents);
    }
    let t = entry(&d, id, day(2026, 12, 20)).track;
    assert_eq!((t.charges.len(), t.price), (12, Some(usd(1_799))));
}

#[test]
fn a_yearly_pair_over_a_months_edge_is_suggested() {
    let mut d = Data::new_file();
    bill(&mut d, "Photo Vault", day(2025, 11, 1), 3_999);
    bill(&mut d, "Photo Vault", day(2026, 3, 9), 500);
    bill(&mut d, "Photo Vault", day(2026, 10, 30), 3_999);
    assert_eq!(possible(&d, NOV()), vec![("Photo Vault".into(), 12, 2)]);
}

#[test]
fn a_new_billing_day_is_followed_and_a_price_after_it() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 3, 1..=5, 999);
    let id = confirm(&mut d, day(2026, 5, 20));
    monthly(&mut d, "StreamFlix", 18, 6..=8, 999);
    monthly(&mut d, "StreamFlix", 18, 9..=11, 1_199);
    let e = entry(&d, id, NOV());
    assert_eq!((e.track.charges.len(), e.track.price, e.next), (11, Some(usd(1_199)), Some(day(2026, 12, 18))));
    // The first charge at the new price already says so.
    assert_eq!(entry(&d, id, day(2026, 9, 20)).track.price, Some(usd(1_199)));
}

#[test]
fn a_round_price_off_schedule_is_no_third_charge() {
    assert_eq!(possible(&book("Fuel Stop", &[(1, 1, 4_000), (2, 1, 4_000), (3, 15, 4_000)]), NOV()), vec![]);
}

#[test]
fn one_dearer_month_early_on_is_not_the_end_of_a_discount() {
    let mut d = book("StreamFlix", &[(4, 1, 999)]);
    monthly(&mut d, "StreamFlix", 1, 1..=3, 499);
    monthly(&mut d, "StreamFlix", 1, 5..=11, 499);
    let id = confirm(&mut d, NOV());
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.charges[3].kind, t.changed), (11, Kind::OneOff, None));
}

#[test]
fn a_deep_discount_confirmed_early_leads_to_the_full_price() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 1, 1..=3, 99);
    let id = confirm(&mut d, day(2026, 3, 10));
    monthly(&mut d, "StreamFlix", 1, 4..=11, 999);
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.price, t.changed), (11, Some(usd(999)), None));
    assert_eq!(possible(&d, NOV()), vec![]);
}

#[test]
fn it_goes_by_the_name_most_of_its_bills_have_even_once_they_are_gone() {
    let mut d = Data::new_file();
    monthly(&mut d, "STRMFLX", 1, 7..=11, 999);
    let id = confirm(&mut d, NOV());
    let ids: Vec<BillId> = d.bills.iter().map(|b| b.id).collect();
    ids[..3].iter().for_each(|b| rename(&mut d, *b, "StreamFlix"));
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.payee.as_str(), t.charges.len()), ("StreamFlix", 5));
    ids[3..].iter().for_each(|b| rename(&mut d, *b, "StreamFlix"));
    assert_eq!(d.subscription(id).map(|s| s.payee.as_str()), Some("StreamFlix"), "as soon as they all have it");
    ids.iter().for_each(|b| assert!(d.delete_bill(*b)));
    monthly(&mut d, "StreamFlix", 1, 7..=11, 999);
    assert_eq!(entry(&d, id, NOV()).track.charges.len(), 5, "imported again");
}

#[test]
fn a_bill_still_to_come_neither_warns_nor_settles_a_warning() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 1, 1..=11, 999);
    let id = confirm(&mut d, NOV());
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 2, 1) }, NOV()));
    let during = bill(&mut d, "StreamFlix", day(2026, 12, 1), 999);
    bill(&mut d, "StreamFlix", day(2027, 3, 1), 999);
    assert_eq!(entry(&d, id, NOV()).unexpected, vec![]);
    assert_eq!(entry(&d, id, day(2027, 2, 10)).unexpected, vec![during]);
    assert_eq!(entry(&d, id, day(2027, 3, 1)).unexpected, vec![]);
}

#[test]
fn another_plans_reminder_is_never_taken() {
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 14, 1..=11, 299);
    let seed = d.bills.last().map(|b| b.id);
    monthly(&mut d, "Orchard", 16, 1..=11, 1_099);
    let (id, category) = (ReminderId(d.new_id()), d.categories[0].id);
    d.reminders.push(Reminder { id, payee: "Orchard".into(), category, seed, debt: None, every: 1, anchor: day(2026, 12, 14), paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() });
    for (price, linked) in [(1_099, None), (299, Some(id))] {
        let t = d.subscription_report(NOV()).possible.into_iter().find(|t| t.price == Some(usd(price))).unwrap_or_else(|| panic!("{price}"));
        let made = d.add_subscription(&t.payee, 1, t.charges.iter().map(|c| c.bill).collect(), Stage::Active);
        assert_eq!(d.subscription(made).and_then(|s| s.reminder), linked, "{price}");
    }
    // Made by hand, with no bill yet: its day says whose it is.
    d.subscriptions.clear();
    if let Some(r) = d.reminder_mut(id) { (r.seed, r.anchor) = (None, day(2026, 12, 2)); }
    let plan = |price: i64| d.bills.iter().filter(|b| b.amount == usd(price)).map(|b| b.id).collect::<Vec<_>>();
    assert_eq!(d.reminder_like("Orchard", 1, &plan(1_099), None), None);
    let (cheap, dear) = (plan(299), plan(1_099));
    if let Some(r) = d.reminder_mut(id) { r.anchor = day(2026, 12, 18); }
    assert_eq!((d.reminder_like("Orchard", 1, &cheap, None), d.reminder_like("Orchard", 1, &dear, None)), (Some(id), Some(id)));
    d.bills.retain(|b| cheap.contains(&b.id));
    if let Some(r) = d.reminder_mut(id) { r.anchor = day(2026, 12, 1); }
    assert_eq!(d.reminder_like("Orchard", 1, &cheap, None), Some(id), "any day will do with one plan");
}

#[test]
fn a_bill_made_a_debts_payment_leaves_the_rest() {
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 7..=9, 1_099);
    let id = confirm(&mut d, day(2026, 9, 20));
    monthly(&mut d, "Tunes", 19, 10..=11, 1_099);
    let loan = d.add_account("Store Card", crate::model::AccountCategory::CreditCard);
    for b in d.bills.iter().take(3).cloned().collect::<Vec<_>>() {
        d.update_bill(b.id, crate::model::expenses::BillInput { date: b.date, category: b.category, amount: b.amount, payee: b.payee, note: b.note, tags: b.tags, debt: Some(loan), splits: b.splits });
    }
    assert_eq!(entry(&d, id, NOV()).track.charges.len(), 2);
    // Linked from Cash flow or a loan's reminder, all the same.
    let mut d = Data::new_file();
    monthly(&mut d, "Tunes", 19, 7..=9, 1_099);
    let id = confirm(&mut d, day(2026, 9, 20));
    monthly(&mut d, "Tunes", 19, 10..=11, 1_099);
    d.bills.iter().take(3).map(|b| b.id).collect::<Vec<_>>().into_iter().for_each(|b| d.link_bill_to_debt(b, loan));
    assert_eq!(entry(&d, id, NOV()).track.charges.len(), 2);
}

/// One plan ends while another goes on at the same payee: neither takes the other's bills.
#[test]
fn a_plan_that_stops_doesnt_take_over_another() {
    for (first, other) in [(8, 8), (8, 10), (8, 6)] {
        let mut d = Data::new_file();
        monthly(&mut d, "Orchard", first, 1..=6, 999);
        let id = confirm(&mut d, day(2026, 6, 20));
        monthly(&mut d, "Orchard", other, 1..=11, 1_499);
        let t = entry(&d, id, NOV()).track;
        assert_eq!((t.charges.len(), t.price, possible(&d, NOV())), (6, Some(usd(999)), vec![("Orchard".into(), 1, 11)]), "{other}");
        assert!(d.step_subscription(id, Step::Archive { ended: day(2026, 6, 8) }, NOV()));
        assert_eq!(entry(&d, id, NOV()).unexpected.len(), 0, "{other}");
    }
    // Though something else was bought at the other's price between its charges.
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 14, 1..=6, 999);
    let id = confirm(&mut d, day(2026, 6, 20));
    monthly(&mut d, "Orchard", 15, 5..=8, 1_499);
    bill(&mut d, "Orchard", day(2026, 5, 28), 1_499);
    assert_eq!(entry(&d, id, day(2026, 8, 20)).track.price, Some(usd(999)));
    // And one that started before the other ended isn't a rise from it.
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 8, 1..=6, 999);
    monthly(&mut d, "Orchard", 9, 4..=11, 1_499);
    let t = d.subscription_report(NOV()).possible.remove(0);
    assert_eq!((t.charges.len(), t.price, t.changed), (8, Some(usd(1_499)), None));
}

/// The plan still active has the first choice of a new price, whichever was confirmed first.
#[test]
fn an_archived_plan_doesnt_take_an_active_ones_rise() {
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 8, 1..=6, 999);
    monthly(&mut d, "Orchard", 10, 1..=6, 1_499);
    let mut made = Vec::new();
    for price in [999, 1_499] {
        let t = d.subscription_report(day(2026, 6, 20)).possible.into_iter().find(|t| t.price == Some(usd(price))).unwrap_or_else(|| panic!("{price}"));
        made.push(d.add_subscription(&t.payee, 1, t.charges.iter().map(|c| c.bill).collect(), Stage::Active));
    }
    // Ended and not archived yet, with the other going on: the same.
    let mut quiet = d.clone();
    monthly(&mut quiet, "Orchard", 10, 7..=7, 1_499);
    monthly(&mut quiet, "Orchard", 10, 8..=11, 1_699);
    assert_eq!((entry(&quiet, made[0], NOV()).track.price, entry(&quiet, made[1], NOV()).track.price), (Some(usd(999)), Some(usd(1_699))));
    assert!(d.step_subscription(made[0], Step::Archive { ended: day(2026, 6, 8) }, day(2026, 6, 20)));
    monthly(&mut d, "Orchard", 10, 7..=11, 1_599);
    let (ended, on) = (entry(&d, made[0], NOV()), entry(&d, made[1], NOV()));
    assert_eq!((ended.track.charges.len(), ended.unexpected.len()), (6, 0));
    assert_eq!((on.track.charges.len(), on.track.price, on.yearly), (11, Some(usd(1_599)), usd(19_188)));
}

#[test]
fn a_bill_still_to_come_changes_no_price() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 1, 1..=3, 999);
    let id = confirm(&mut d, day(2026, 3, 10));
    bill(&mut d, "StreamFlix", day(2026, 4, 1), 1_299);
    bill(&mut d, "StreamFlix", day(2026, 4, 4), 999);
    assert_eq!(entry(&d, id, day(2026, 4, 2)).track.price, Some(usd(1_299)));
}

#[test]
fn a_drifting_date_skips_no_month() {
    let dates = [(1, 1), (2, 1), (3, 1), (4, 1), (5, 6), (6, 11)];
    let mut d = book("StreamFlix", &dates.map(|(m, dd)| (m, dd, 999)));
    let today = day(2026, 6, 20);
    let id = confirm(&mut d, today);
    assert!(entry(&d, id, today).next.is_some_and(|n| n.month() == 7));
    assert!(d.step_subscription(id, Step::Pause { until: day(2026, 8, 1) }, today));
    assert_eq!(entry(&d, id, today).yearly, usd(10_989));
}

#[test]
fn a_late_charge_moves_no_later_one() {
    let mut d = Data::new_file();
    for date in [day(2025, 11, 27), day(2025, 12, 27), day(2026, 1, 27), day(2026, 3, 2)] {
        bill(&mut d, "StreamFlix", date, 999);
    }
    let today = day(2026, 3, 3);
    let id = confirm(&mut d, today);
    assert_eq!(entry(&d, id, today).next, Some(day(2026, 3, 27)));
    assert!(d.step_subscription(id, Step::Pause { until: day(2026, 4, 1) }, today));
    assert_eq!(entry(&d, id, today).yearly, usd(10_989));
}

#[test]
fn three_deeply_discounted_months_are_part_of_the_suggestion() {
    let mut d = Data::new_file();
    monthly(&mut d, "StreamFlix", 1, 6..=8, 99);
    monthly(&mut d, "StreamFlix", 1, 9..=11, 999);
    let id = confirm(&mut d, NOV());
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.len(), t.price, t.changed), (6, Some(usd(999)), None));
}

/// Renamed one by one, newest first, with a purchase left under the old name beside them.
#[test]
fn renaming_takes_no_purchase_along() {
    let mut d = Data::new_file();
    monthly(&mut d, "STRMFLX", 14, 1..=11, 1_300);
    let id = confirm(&mut d, NOV());
    let ids: Vec<BillId> = d.bills.iter().map(|b| b.id).collect();
    bill(&mut d, "STRMFLX", day(2026, 11, 12), 1_000);
    bill(&mut d, "STRMFLX", day(2026, 6, 11), 1_600);
    ids.iter().rev().for_each(|b| rename(&mut d, *b, "StreamFlix"));
    let t = entry(&d, id, NOV()).track;
    assert_eq!((t.charges.iter().map(|c| c.bill).collect::<Vec<_>>(), t.changed), (ids, None));
    assert_eq!(d.subscription(id).map(|s| s.payee.as_str()), Some("StreamFlix"));
}

/// Both plans rise, each to a price nearer the other's old one: the day tells them apart.
#[test]
fn two_plans_rising_keep_their_own_prices() {
    let mut d = Data::new_file();
    monthly(&mut d, "Orchard", 9, 1..=5, 2_200);
    monthly(&mut d, "Orchard", 5, 1..=6, 2_400);
    let plan = |d: &Data, price: i64| d.bills.iter().filter(|b| b.amount == usd(price)).map(|b| b.id).collect::<Vec<_>>();
    let (a, b) = (plan(&d, 2_200), plan(&d, 2_400));
    let [a, b] = [a, b].map(|bills| d.add_subscription("Orchard", 1, bills, Stage::Active));
    monthly(&mut d, "Orchard", 9, 6..=11, 2_838);
    monthly(&mut d, "Orchard", 5, 7..=11, 3_192);
    assert_eq!((entry(&d, a, NOV()).track.price, entry(&d, b, NOV()).track.price), (Some(usd(2_838)), Some(usd(3_192))));
}

/// Two confirmed plans at one payee, the first stopped in June: whatever the other's price or day
/// does then is the other's, with the first archived, paused or only quiet.
#[test]
fn a_stopped_plan_takes_nothing_of_the_one_going_on() {
    // The plans' days, and the second's day and price from July on.
    for (a, b, later, price) in [(15, 5, 20, 1_499), (12, 10, 10, 1_699), (10, 10, 10, 1_699), (8, 10, 10, 1_599)] {
        for step in [Some(Step::Archive { ended: day(2026, 6, 15) }), Some(Step::Pause { until: day(2026, 10, 1) }), None] {
            // With the day moved, a plan only quiet or paused can't be told from one that changed.
            if later == 20 && !matches!(step, Some(Step::Archive { .. })) { continue; }
            let mut d = Data::new_file();
            monthly(&mut d, "Orchard", a, 1..=6, 999);
            monthly(&mut d, "Orchard", b, 1..=6, 1_499);
            let plans = [999, 1_499].map(|p| d.bills.iter().filter(|b| b.amount == usd(p)).map(|b| b.id).collect::<Vec<_>>());
            let [first, second] = plans.map(|bills| d.add_subscription("Orchard", 1, bills, Stage::Active));
            if let Some(step) = step { assert!(d.step_subscription(first, step, day(2026, 6, 20))); }
            monthly(&mut d, "Orchard", later, 7..=11, price);
            for today in [day(2026, 8, 25), NOV()] {
                let (first, second) = (entry(&d, first, today), entry(&d, second, today));
                assert_eq!((first.track.charges.len(), first.unexpected.len(), second.missed), (6, 0, 0), "{a} {b} {later} {step:?} {today}");
                assert_eq!(second.track.price, Some(usd(price)), "{a} {b} {later} {step:?} {today}");
            }
        }
    }
}

#[test]
fn what_leaves_a_subscription_doesnt_name_it() {
    let mut d = Data::new_file();
    monthly(&mut d, "OldCo", 8, 9..=11, 999);
    let id = confirm(&mut d, NOV());
    let ids: Vec<BillId> = d.bills.iter().map(|b| b.id).collect();
    ids[..2].iter().for_each(|b| rename(&mut d, *b, "NewCo"));
    assert!(d.delete_bill(ids[2]));
    assert_eq!(d.subscription(id).map(|s| s.payee.as_str()), Some("NewCo"));
    // Its last bill turns out to have paid a debt to someone else.
    assert!(d.delete_bill(ids[1]));
    let loan = d.add_account("Car Loan", crate::model::AccountCategory::Loan);
    let b = d.bill(ids[0]).cloned().unwrap_or_else(|| panic!());
    d.update_bill(b.id, crate::model::expenses::BillInput { date: b.date, category: b.category, amount: b.amount, payee: "Auto Bank".into(), note: b.note, tags: b.tags, debt: Some(loan), splits: b.splits });
    assert_eq!(d.subscription(id).map(|s| s.payee.as_str()), Some("NewCo"));
}

#[test]
fn a_second_rename_never_loses_it() {
    let mut d = Data::new_file();
    monthly(&mut d, "Aaa", 8, 8..=11, 999);
    let id = confirm(&mut d, NOV());
    let ids: Vec<BillId> = d.bills.iter().map(|b| b.id).collect();
    for name in ["Bbb", "Ccc"] {
        for b in &ids {
            rename(&mut d, *b, name);
            assert!(entry(&d, id, NOV()).track.charges.len() >= 2, "{name}");
        }
        assert_eq!(entry(&d, id, NOV()).track.payee, name);
    }
}

/// Made-up subscriptions whose price is known, on dates that wander, with up to two rises and
/// three purchases beside them. (The numbers are the same every run.)
#[test]
fn the_price_is_right_whatever_else_was_bought() {
    let mut seed: u64 = 88_172_645_463_325_252;
    let mut random = move |n: i64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as i64
    };
    let mut wrong = 0;
    for _ in 0..1_000 {
        let mut d = Data::new_file();
        let (months, dd) = (8 + random(16) as i32, random(27));
        let start = day(2026, 11, 1).add_months(1 - months);
        let (mut price, rise) = (500 + 100 * random(20), 3 + random(3) as i32);
        let again = rise + 3 + random(8) as i32;
        let mut known = Vec::new();
        for m in 0..months {
            // A first new charge alone may be a purchase: the last month never rises.
            if (m == rise || m == again) && m + 1 < months { price = price * (105 + random(40)) / 100; }
            known.push(bill(&mut d, "StreamFlix", start.add_months(m).add_days(dd + random(5) - 2), price));
        }
        for _ in 0..3 { bill(&mut d, "StreamFlix", start.add_days(random(30 * i64::from(months) - 25)), 500 + 50 * random(60)); }
        let id = d.add_subscription("StreamFlix", 1, known[..3].to_vec(), Stage::Active);
        wrong += usize::from(entry(&d, id, day(2026, 12, 1)).track.price != Some(usd(price)));
    }
    assert!(wrong <= 5, "{wrong} of 1,000");
}

/// Ten years at a few shops, at round prices.
#[test]
fn busy_payees_are_quick() {
    let mut d = Data::new_file();
    for i in 0..4_000i64 {
        bill(&mut d, ["Corner Market", "Petrol Stop"][(i % 2) as usize], day(2026, 11, 19).add_days(-(i / 3)), 400 + 50 * (i * 7_919 % 200));
    }
    let started = std::time::Instant::now();
    d.subscription_report(NOV());
    assert!(started.elapsed().as_secs() < 10, "{:?}, unoptimised", started.elapsed());
}
