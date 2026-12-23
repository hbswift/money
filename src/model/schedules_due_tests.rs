use super::*;
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, ScheduleException, ScheduleInput};
use crate::model::{Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn input(source: &str, cents: i64, cadence: Cadence, first: Date, end: Option<Date>) -> ScheduleInput {
    ScheduleInput { source: source.into(), amount: Money::from_cents(cents), cadence, first_date: first, end_date: end, pay_link: None }
}

#[test]
fn records_once_today_and_never_recreates_after_delete_or_reopen() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    let (sid, out) = data.create_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, today, None), today, false, false);
    let rid = out.recorded[0];
    assert_eq!(data.receipts.len(), 1);
    assert_eq!(data.receipt(rid).unwrap().scheduled_origin, Some(ScheduledOrigin { schedule: sid, nominal: today }));

    // Running again on the same day or next day does nothing and makes no dirty change.
    let again = data.process_due_schedules(today);
    assert!(!again.changed);
    assert!(again.recorded.is_empty());
    let next_day = data.process_due_schedules(d(2026, 11, 21));
    assert!(!next_day.changed);

    // Deleting the receipt is permanent across repeated reopens.
    data.delete_receipt(rid);
    assert!(data.receipts.is_empty());
    assert!(!data.process_due_schedules(today).changed);
    assert!(!data.process_due_schedules(d(2026, 11, 25)).changed);
    assert!(data.receipts.is_empty());

    // Next payday (Dec 4) records cleanly.
    let dec4 = data.process_due_schedules(d(2026, 12, 4));
    assert!(dec4.changed);
    assert_eq!(dec4.recorded.len(), 1);
    assert_eq!(data.receipts.len(), 1);
    assert_eq!(data.receipts[0].date, d(2026, 12, 4));
}

#[test]
fn catch_up_after_absence_and_ended_schedule() {
    // Windows 90/91 fixture: Sam monthly Last day starting Oct 31, Alex biweekly starting Nov 6,
    // with overrides for Oct 31 and Nov 6; open on Nov 20 -> 3 receipts = $9,895.31.
    let mut data = Data::new_file();
    let sam = data.add_income_schedule(input("Sam", 397_494, Cadence::Monthly { last_day: true }, d(2026, 10, 31), Some(d(2026, 11, 10))));
    let alex = data.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 6), None));
    data.set_occurrence_exception(sam, d(2026, 10, 31), None, Some(Money::from_cents(436_583)), "Monthly pay".into(), false);
    data.set_occurrence_exception(alex, d(2026, 11, 6), None, Some(Money::from_cents(284_281)), "Paycheck".into(), false);

    let out = data.process_due_schedules(d(2026, 11, 20));
    assert!(out.changed);
    assert_eq!(out.recorded.len(), 3);
    let sum: i64 = out.recorded.iter().map(|id| data.receipt(*id).unwrap().amount.cents()).sum();
    assert_eq!(sum, 989_531);
    assert_eq!(data.receipt(out.recorded[0]).unwrap().date, d(2026, 10, 31));
    assert_eq!(data.receipt(out.recorded[1]).unwrap().date, d(2026, 11, 6));
    assert_eq!(data.receipt(out.recorded[2]).unwrap().date, d(2026, 11, 20));
}

#[test]
fn moved_earlier_and_moved_later_across_year_and_clock_rollback() {
    let mut data = Data::new_file();
    let alex = data.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 20), None));
    data.process_due_schedules(d(2026, 11, 20));

    // Move Dec 18 earlier to Dec 17 ($2,250, "Unpaid leave").
    data.set_occurrence_exception(alex, d(2026, 12, 18), Some(d(2026, 12, 17)), Some(Money::from_cents(225_000)), "Unpaid leave".into(), false);
    // Dec 4 posts normally.
    assert_eq!(data.process_due_schedules(d(2026, 12, 4)).recorded.len(), 1);
    // Dec 17 posts the moved slot once.
    let dec17 = data.process_due_schedules(d(2026, 12, 17));
    assert_eq!(dec17.recorded.len(), 1);
    let r17 = data.receipt(dec17.recorded[0]).unwrap();
    assert_eq!(r17.date, d(2026, 12, 17));
    assert_eq!(r17.amount, Money::from_cents(225_000));
    assert_eq!(r17.note, "Unpaid leave");
    // Delete Dec 17 receipt, then reach Dec 18: MUST NOT recreate Dec 18!
    data.delete_receipt(dec17.recorded[0]);
    assert!(!data.process_due_schedules(d(2026, 12, 18)).changed);
    // Clock rolls back to Dec 10: MUST NOT recreate anything!
    assert!(!data.process_due_schedules(d(2026, 12, 10)).changed);

    // Move Jan 1 later to Jan 5 (crossing past Jan 1).
    data.set_occurrence_exception(alex, d(2027, 1, 1), Some(d(2027, 1, 5)), None, "Delayed".into(), false);
    // On Jan 1, nothing posts.
    assert!(!data.process_due_schedules(d(2027, 1, 1)).changed);
    // On Jan 5, the delayed slot posts once.
    let jan5 = data.process_due_schedules(d(2027, 1, 5));
    assert_eq!(jan5.recorded.len(), 1);
    assert_eq!(data.receipt(jan5.recorded[0]).unwrap().date, d(2027, 1, 5));
    assert_eq!(data.receipt(jan5.recorded[0]).unwrap().scheduled_origin, Some(ScheduledOrigin { schedule: alex, nominal: d(2027, 1, 1) }));
}

#[test]
fn skipped_slot_consumes_without_receipt_and_never_reappears() {
    let mut data = Data::new_file();
    let sam = data.add_income_schedule(input("Sam", 397_494, Cadence::Monthly { last_day: true }, d(2026, 11, 30), None));
    data.set_occurrence_skipped(sam, d(2026, 12, 31), true);
    assert_eq!(data.process_due_schedules(d(2026, 11, 30)).recorded.len(), 1);
    let dec = data.process_due_schedules(d(2026, 12, 31));
    assert!(dec.changed);
    assert!(dec.recorded.is_empty());
    assert_eq!(dec.skips_consumed, 1);
    assert_eq!(data.receipts.len(), 1);
    // Clock rollback never resurrects the skip.
    assert!(!data.process_due_schedules(d(2026, 12, 15)).changed);
}

#[test]
fn collision_holds_pending_match_and_resolves_cleanly() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    // Manual entry already on Nov 20 for "alex" (different case/spaces).
    data.add_receipt(ReceiptInput { date: today, amount: Money::from_cents(268_667), source: "  ALEX ".into(), note: String::new() });
    let sid = data.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, today, None));

    // Return-style due check holds the collision instead of duplicating.
    let out = data.process_due_schedules(today);
    assert!(out.changed);
    assert!(out.recorded.is_empty());
    assert_eq!(out.new_pending, 1);
    assert_eq!(data.all_pending_matches().len(), 1);
    assert_eq!(data.receipts.len(), 1);

    // Resolving KeepOne consumes without adding a receipt.
    let res = data.resolve_pending_match(sid, today, PendingResolution::KeepOne, today);
    assert_eq!(res, Some(None));
    assert!(data.all_pending_matches().is_empty());
    assert_eq!(data.receipts.len(), 1);
    assert!(!data.process_due_schedules(today).changed);

    // Two schedules colliding on Dec 4: first posts, second becomes pending.
    let sid2 = data.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    let dec4 = data.process_due_schedules(d(2026, 12, 4));
    assert_eq!(dec4.recorded.len(), 1);
    assert_eq!(dec4.new_pending, 1);
    assert_eq!(data.all_pending_matches().len(), 1);
    assert_eq!(data.all_pending_matches()[0].0, sid2);

    // Resolving RecordBoth adds the second marked receipt.
    let added = data.resolve_pending_match(sid2, d(2026, 12, 4), PendingResolution::RecordBoth, d(2026, 12, 4));
    assert!(added.unwrap().is_some());
    assert_eq!(data.receipts.len(), 3);
}

#[test]
fn duplicate_schedule_ids_and_clock_rollback_pending_are_guarded() {
    // Duplicate schedule IDs in a loaded file are flagged invalid and produce zero receipts.
    let mut data = Data::new_file();
    let dup_id = crate::model::IncomeScheduleId(42);
    data.income_schedules.push(crate::model::schedules::IncomeSchedule {
        id: dup_id,
        source: "Alex".into(),
        amount: Money::from_units(100),
        cadence: Cadence::Monthly { last_day: false },
        first_date: d(2026, 11, 20),
        end_date: None,
        processed_through: None,
        exceptions: Vec::new(),
        consumed_early: Vec::new(),
        pending_matches: Vec::new(),
        pay_link: None,
    });
    data.income_schedules.push(crate::model::schedules::IncomeSchedule {
        id: dup_id,
        source: "Sam".into(),
        amount: Money::from_units(200),
        cadence: Cadence::Monthly { last_day: false },
        first_date: d(2026, 11, 20),
        end_date: None,
        processed_through: None,
        exceptions: Vec::new(),
        consumed_early: Vec::new(),
        pending_matches: vec![crate::model::schedules::PendingMatch {
            nominal: d(2026, 11, 20),
            date: d(2026, 11, 20),
            amount: Money::from_units(200),
            source: "Sam".into(),
            note: String::new(),
        }],
        pay_link: None,
    });
    assert!(!data.has_due_schedule_work(d(2026, 11, 20)));
    assert_eq!(data.overdue_schedule_count(d(2026, 11, 20)), 0);
    assert!(data.all_pending_matches().is_empty(), "duplicate IDs must be excluded from pending matches");
    assert!(data.resolve_pending_match(dup_id, d(2026, 11, 20), PendingResolution::KeepOne, d(2026, 11, 20)).is_none());
    let out = data.process_due_schedules(d(2026, 11, 20));
    assert!(out.recorded.is_empty());
    assert_eq!(out.invalid_schedules.len(), 2);

    // Pending match cannot be recorded as RecordBoth if clock rolled back before item.date.
    let mut data2 = Data::new_file();
    data2.add_receipt(ReceiptInput { date: d(2026, 12, 4), amount: Money::from_units(500), source: "Alex".into(), note: String::new() });
    let sid = data2.add_income_schedule(input("Alex", 50000, Cadence::Monthly { last_day: false }, d(2026, 12, 4), None));
    assert_eq!(data2.process_due_schedules(d(2026, 12, 4)).new_pending, 1);
    assert!(data2.resolve_pending_match(sid, d(2026, 12, 4), PendingResolution::RecordBoth, d(2026, 12, 3)).is_none());
    assert_eq!(data2.all_pending_matches().len(), 1);
    assert_eq!(data2.receipts.len(), 1);

    // create_income_schedule settles ONLY the newly created schedule, leaving unrelated deferred schedules untouched.
    let mut data3 = Data::new_file();
    data3.add_income_schedule(input("Sam", 200_000, Cadence::Monthly { last_day: false }, d(2026, 11, 20), None));
    let (_, create_out) = data3.create_income_schedule(input("Alex", 100_000, Cadence::Monthly { last_day: false }, d(2026, 11, 20), None), d(2026, 11, 20), false, false);
    assert_eq!(create_out.recorded.len(), 1);
    assert_eq!(data3.receipt(create_out.recorded[0]).unwrap().source, "Alex");
    assert!(data3.has_due_schedule_work(d(2026, 11, 20)), "unrelated deferred Sam schedule must stay untouched");

    // Round 6: create_income_schedule holding today's collision sets processed_through so KeepOne never re-fires.
    let mut data4 = Data::new_file();
    data4.add_receipt(ReceiptInput { date: d(2026, 11, 20), amount: Money::from_units(100), source: "Alex".into(), note: String::new() });
    let (s4, out4) = data4.create_income_schedule(input("Alex", 10_000, Cadence::Monthly { last_day: false }, d(2026, 11, 20), None), d(2026, 11, 20), false, false);
    assert_eq!(out4.new_pending, 1);
    assert_eq!(data4.income_schedule(s4).unwrap().processed_through, Some(d(2026, 11, 20)));
    assert!(data4.resolve_pending_match(s4, d(2026, 11, 20), PendingResolution::KeepOne, d(2026, 11, 20)).is_some());
    assert!(!data4.has_due_schedule_work(d(2026, 11, 20)), "KeepOne must settle today permanently");
    assert_eq!(data4.process_due_schedules(d(2026, 11, 20)).new_pending, 0);
}

#[test]
fn normalize_keeps_the_last_exception_for_a_date() {
    let mut data = Data::new_file();
    let sid = data.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    let sc = data.income_schedule_mut(sid).unwrap();
    let paying = |nominal, units| ScheduleException { nominal, date: None, amount: Some(Money::from_units(units)), note: String::new(), skipped: false };
    sc.exceptions = vec![paying(d(2026, 12, 11), 1), paying(d(2026, 12, 4), 2), paying(d(2026, 12, 11), 3), paying(d(2026, 12, 11), 4)];
    sc.normalize();
    assert_eq!(sc.exceptions, vec![paying(d(2026, 12, 4), 2), paying(d(2026, 12, 11), 4)]);
}
