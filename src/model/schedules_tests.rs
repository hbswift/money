use super::*;
use crate::model::{Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn input(source: &str, cents: i64, cadence: Cadence, first: Date, end: Option<Date>) -> ScheduleInput {
    ScheduleInput { source: source.into(), amount: Money::from_cents(cents), cadence, first_date: first, end_date: end, pay_link: None }
}

#[test]
fn daily_weekly_biweekly_calendar() {
    let start = d(2026, 11, 20);
    assert_eq!(Cadence::Daily.slot_at(start, 0), Some(d(2026, 11, 20)));
    assert_eq!(Cadence::Daily.slot_at(start, 1), Some(d(2026, 11, 21)));
    assert_eq!(Cadence::Daily.slot_at(start, 11), Some(d(2026, 12, 1)));
    assert_eq!(Cadence::Daily.first_index_on_or_after(start, d(2026, 12, 1)), Some(11));

    assert_eq!(Cadence::Weekly.slot_at(start, 3), Some(d(2026, 12, 11)));
    assert_eq!(Cadence::Weekly.first_index_on_or_after(start, d(2026, 12, 5)), Some(3));

    assert_eq!(Cadence::EveryTwoWeeks.slot_at(start, 1), Some(d(2026, 12, 4)));
    assert_eq!(Cadence::EveryTwoWeeks.slot_at(start, 2), Some(d(2026, 12, 18)));
    assert_eq!(Cadence::EveryTwoWeeks.slot_at(start, 3), Some(d(2027, 1, 1)));
    assert_eq!(Cadence::EveryTwoWeeks.slot_at(start, 4), Some(d(2027, 1, 15)));
    assert_eq!(Cadence::EveryTwoWeeks.slot_at(start, 5), Some(d(2027, 1, 29)));
}

#[test]
fn monthly_numeric_vs_last_day_and_leap_year() {
    // Jan 31 numeric -> Feb 28 -> Mar 31 (never loses anchor day 31).
    let num = Cadence::Monthly { last_day: false };
    let jan31 = d(2027, 1, 31);
    assert_eq!(num.slot_at(jan31, 0), Some(d(2027, 1, 31)));
    assert_eq!(num.slot_at(jan31, 1), Some(d(2027, 2, 28)));
    assert_eq!(num.slot_at(jan31, 2), Some(d(2027, 3, 31)));
    assert_eq!(num.slot_at(jan31, 3), Some(d(2027, 4, 30)));

    // Nov 30 numeric -> Dec 30; Nov 30 Last day -> Dec 31 -> Jan 31 -> Feb 28.
    let nov30 = d(2026, 11, 30);
    assert_eq!(num.slot_at(nov30, 1), Some(d(2026, 12, 30)));
    let last = Cadence::Monthly { last_day: true };
    assert_eq!(last.slot_at(nov30, 1), Some(d(2026, 12, 31)));
    assert_eq!(last.slot_at(nov30, 2), Some(d(2027, 1, 31)));
    assert_eq!(last.slot_at(nov30, 3), Some(d(2027, 2, 28)));
    assert_eq!(last.slot_at(nov30, 15), Some(d(2028, 2, 29)));

    // Feb 29 yearly returns to Feb 29 in 2028.
    let yearly = Cadence::Yearly { last_day: false };
    let feb29 = d(2024, 2, 29);
    assert_eq!(yearly.slot_at(feb29, 1), Some(d(2025, 2, 28)));
    assert_eq!(yearly.slot_at(feb29, 4), Some(d(2028, 2, 29)));
}

#[test]
fn twice_a_month_calendar_and_validation() {
    let c = Cadence::TwiceAMonth { first: 15, second: SecondDay::LastDay };
    assert!(c.is_valid(d(2026, 12, 15)));
    assert!(c.is_valid(d(2026, 12, 31)));
    assert!(!c.is_valid(d(2026, 12, 16)));
    assert!(!c.is_valid(d(2026, 12, 30)));

    // Dec 15 -> Dec 31 -> Jan 15 -> Jan 31 -> Feb 15 -> Feb 28.
    let got: Vec<Date> = (0..6).filter_map(|i| c.slot_at(d(2026, 12, 15), i)).collect();
    assert_eq!(got, vec![d(2026, 12, 15), d(2026, 12, 31), d(2027, 1, 15), d(2027, 1, 31), d(2027, 2, 15), d(2027, 2, 28)]);

    // Starting on second day excludes preceding day in the first month.
    let from_end: Vec<Date> = (0..3).filter_map(|i| c.slot_at(d(2026, 12, 31), i)).collect();
    assert_eq!(from_end, vec![d(2026, 12, 31), d(2027, 1, 15), d(2027, 1, 31)]);

    // Invalid ordering or first > 27 rejected.
    assert!(!Cadence::TwiceAMonth { first: 28, second: SecondDay::LastDay }.is_valid(d(2026, 12, 28)));
    assert!(!Cadence::TwiceAMonth { first: 15, second: SecondDay::Day(15) }.is_valid(d(2026, 12, 15)));
    assert!(!Cadence::TwiceAMonth { first: 20, second: SecondDay::Day(10) }.is_valid(d(2026, 12, 20)));
}

#[test]
fn stops_safely_at_year_9999() {
    let dec = d(9999, 12, 20);
    assert_eq!(Cadence::Daily.slot_at(dec, 11), Some(d(9999, 12, 31)));
    assert_eq!(Cadence::Daily.slot_at(dec, 12), None);
    assert_eq!(Cadence::Monthly { last_day: false }.slot_at(dec, 1), None);
    assert_eq!(Cadence::Yearly { last_day: false }.slot_at(dec, 1), None);
}

#[test]
fn duplicate_schedule_detects_same_remaining_phase_with_different_start() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    // Started Nov 6 every two weeks -> next slot on or after Nov 20 is Nov 20.
    let id = data.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 6), None));
    let same = input("  alex ", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 20), None);
    assert_eq!(data.duplicate_schedule(&same, today, None), Some(id));
    // Different phase (Nov 21) is distinct.
    let diff = input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 21), None);
    assert_eq!(data.duplicate_schedule(&diff, today, None), None);
}

#[test]
fn preview_edit_preserves_phase_and_detects_orphaned_skip() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    let sam = data.add_income_schedule(input("Sam", 397_494, Cadence::Monthly { last_day: true }, d(2026, 11, 30), None));
    data.set_occurrence_skipped(sam, d(2026, 12, 31), true);

    // Changing end date to Jun 30 keeps Dec 31 skip untouched.
    let sc = data.income_schedule(sam).unwrap();
    let (updated, orphans) = sc.preview_edit(today, &input("Sam", 397_494, Cadence::Monthly { last_day: true }, d(2026, 11, 30), Some(d(2027, 6, 30))));
    assert!(orphans.is_empty());
    assert_eq!(updated.exceptions.len(), 1);

    // Switching Last day -> numeric 30th removes Dec 31 skip and names Dec 30 replacement (window 107).
    let (updated2, orphans2) = sc.preview_edit(today, &input("Sam", 397_494, Cadence::Monthly { last_day: false }, d(2026, 11, 30), None));
    assert_eq!(orphans2.len(), 1);
    assert_eq!(orphans2[0].nominal, d(2026, 12, 31));
    assert!(orphans2[0].skipped);
    assert_eq!(orphans2[0].replacement, Some((d(2026, 12, 30), Money::from_cents(397_494))));
    assert!(updated2.exceptions.is_empty());
}

#[test]
fn schedule_round_trip_omits_unused_fields_and_raises_level_to_7() {
    const { assert!(crate::model::LEVEL >= 7) };
    let data = Data::new_file();
    let json = serde_json::to_string(&data).unwrap();
    assert!(!json.contains("income_schedules"));
    assert!(!json.contains("scheduled_origin"));

    let mut d2 = Data::new_file();
    let id = d2.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 20), None));
    let json2 = serde_json::to_string(&d2).unwrap();
    assert!(!json2.contains("pay_link"));
    let back: Data = serde_json::from_str(&json2).unwrap();
    assert_eq!(back, d2);
    assert_eq!(back.income_schedule(id).unwrap().source, "Alex");

    // Deleted schedule's origin id is never recycled by new_id, even at u64::MAX.
    let mut d3 = Data::new_file();
    let max_sid = IncomeScheduleId(u64::MAX);
    d3.add_scheduled_receipt(
        crate::model::income::ReceiptInput { date: d(2026, 11, 20), amount: Money::from_cents(268_667), source: "Alex".into(), note: String::new() },
        ScheduledOrigin { schedule: max_sid, nominal: d(2026, 11, 20) },
    );
    d3.next_id = u64::MAX;
    d3.normalize();
    let mut seen = HashSet::new();
    for _ in 0..5 {
        let allocated = d3.add_income_schedule(input("Test", 100, Cadence::Monthly { last_day: false }, d(2026, 12, 1), None));
        assert_ne!(allocated, max_sid);
        assert!(seen.insert(allocated.0));
    }
}

#[test]
fn round1_edit_invariants_no_backfill_crossing_moves_and_duplicate_on_payday() {
    // 1. Resuming an ended schedule advances processed_through so the ended gap never backfills.
    let mut data = Data::new_file();
    let sid = data.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 11, 1), Some(d(2026, 11, 1))));
    assert_eq!(data.process_due_schedules(d(2026, 11, 1)).recorded.len(), 1);
    let sc = data.income_schedule(sid).unwrap().clone();
    let (resumed, _) = sc.preview_edit(d(2026, 12, 1), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 11, 1), None));
    assert!(resumed.processed_through >= Some(d(2026, 12, 1)));
    data.apply_schedule_edit(resumed);
    assert!(!data.process_due_schedules(d(2026, 12, 1)).changed, "no backfill across Nov 15 / Nov 29");

    // 2. Orphaning a delayed payment whose nominal date already passed retires that slot.
    let mut data2 = Data::new_file();
    let sid2 = data2.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    data2.set_occurrence_exception(sid2, d(2026, 12, 4), Some(d(2027, 1, 3)), None, String::new(), false);
    let sc2 = data2.income_schedule(sid2).unwrap().clone();
    let (ended, orphans) = sc2.preview_edit(d(2026, 12, 5), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 18), Some(d(2026, 12, 31))));
    assert_eq!(orphans.len(), 1);
    data2.apply_schedule_edit(ended);
    assert!(!data2.process_due_schedules(d(2026, 12, 5)).changed, "Dec 4 must not resurrect");

    // 3. Valid crossing moves (Dec 18 -> Dec 20, Dec 4 -> Dec 18) survive an amount edit.
    let mut data3 = Data::new_file();
    let sid3 = data3.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    data3.set_occurrence_exception(sid3, d(2026, 12, 18), Some(d(2026, 12, 20)), None, String::new(), false);
    data3.set_occurrence_exception(sid3, d(2026, 12, 4), Some(d(2026, 12, 18)), None, String::new(), false);
    let sc3 = data3.income_schedule(sid3).unwrap().clone();
    let (edited3, orphans3) = sc3.preview_edit(d(2026, 11, 20), &input("Alex", 120_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    assert!(orphans3.is_empty(), "crossing moves must not be orphaned");
    assert_eq!(edited3.exceptions.len(), 2);

    // 4. Duplicate detection catches an identical remaining schedule created on payday.
    let mut data4 = Data::new_file();
    let (s4, _) = data4.create_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 20), None), d(2026, 11, 20), false, false);
    assert_eq!(
        data4.duplicate_schedule(&input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 12, 4), None), d(2026, 11, 20), None),
        Some(s4)
    );
    assert_eq!(
        data4.duplicate_schedule(&input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 20), None), d(2026, 11, 20), None),
        Some(s4)
    );
    assert_eq!(
        data4.duplicate_schedule(&input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 27), None), d(2026, 11, 20), None),
        None
    );

    // 5. next_nominal_date skips slots already consumed early.
    let mut data5 = Data::new_file();
    let s5 = data5.add_income_schedule(input("Sam", 100_000, Cadence::Monthly { last_day: false }, d(2026, 11, 20), None));
    data5.process_due_schedules(d(2026, 11, 20));
    data5.set_occurrence_exception(s5, d(2026, 12, 20), Some(d(2026, 12, 5)), None, String::new(), false);
    data5.process_due_schedules(d(2026, 12, 5));
    assert_eq!(data5.income_schedule(s5).unwrap().next_nominal_date(d(2026, 12, 6)), Some(d(2027, 1, 20)));
}

#[test]
fn round2_model_invariants_malformed_exceptions_due_skip_and_duplicate_ids() {
    // 1. Malformed exception (nominal outside schedule cadence/end) makes schedule invalid.
    let mut bad = Data::new_file();
    let bad_sid = bad.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), Some(d(2026, 12, 18))));
    bad.income_schedule_mut(bad_sid).unwrap().exceptions.push(ScheduleException {
        nominal: d(2027, 2, 1),
        date: Some(d(2026, 11, 27)),
        amount: None,
        note: String::new(),
        skipped: false,
    });
    assert!(!bad.income_schedule(bad_sid).unwrap().is_valid());
    let out = bad.process_due_schedules(d(2026, 11, 27));
    assert!(out.recorded.is_empty(), "malformed exception must produce zero receipts");

    // 2. Editing a schedule while a due skip (eff <= today) is deferred preserves the skip.
    let mut def = Data::new_file();
    let def_sid = def.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    def.process_due_schedules(d(2026, 12, 4));
    def.set_occurrence_skipped(def_sid, d(2026, 12, 18), true);
    let sc = def.income_schedule(def_sid).unwrap().clone();
    let (edited, orphans) = sc.preview_edit_with_phase(d(2026, 12, 19), &input("Alex", 300_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None), false);
    assert!(orphans.is_empty());
    def.apply_schedule_edit(edited);
    let after = def.process_due_schedules(d(2026, 12, 19));
    assert!(after.recorded.is_empty(), "deferred due skip must be honoured, not recorded");
    assert_eq!(after.skips_consumed, 1);

    // 3. Duplicate schedule detection after early-moved payment compares next unsettled slot.
    let mut early = Data::new_file();
    let (e_sid, _) = early.create_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 11, 20), None), d(2026, 11, 20), false, false);
    early.set_occurrence_exception(e_sid, d(2026, 12, 4), Some(d(2026, 11, 27)), None, String::new(), false);
    early.process_due_schedules(d(2026, 11, 27));
    assert_eq!(
        early.duplicate_schedule(&input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 18), None), d(2026, 11, 28), None),
        Some(e_sid),
        "duplicate starting Dec 18 after Dec 4 posted early must be caught"
    );

    // 4. Duplicate IDs are excluded from forecast, upcoming, edit, and delete.
    let mut dup = Data::new_file();
    let dup_id = IncomeScheduleId(77);
    for src in ["Alex", "Sam"] {
        dup.income_schedules.push(IncomeSchedule {
            id: dup_id,
            source: src.into(),
            amount: Money::from_units(1000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: d(2026, 12, 1),
            end_date: None,
            processed_through: None,
            exceptions: Vec::new(),
            consumed_early: Vec::new(),
            pending_matches: Vec::new(),
            pay_link: None,
        });
    }
    assert!(dup.upcoming_payments(d(2026, 11, 20), d(2026, 11, 21), d(2027, 12, 31)).is_empty());
    let f = dup.forecast_next_12_months(d(2026, 11, 20), Some(Money::from_units(500))).unwrap();
    assert_eq!(f.total_payments, 0);
    assert!(!dup.delete_income_schedule(dup_id));
    assert_eq!(dup.income_schedules.len(), 2);
}

#[test]
fn round3_model_invariants_duplicates_due_kept_collisions_and_repair() {
    // 1. Astra R3 #1: Editing weekly $1 -> $2 on payday after today recorded catches weekly $2 starting next week.
    let mut d1 = Data::new_file();
    let (s1, _) = d1.create_income_schedule(input("Alex", 100, Cadence::Weekly, d(2026, 12, 4), None), d(2026, 12, 4), false, false);
    let s2 = d1.add_income_schedule(input("Alex", 200, Cadence::Weekly, d(2026, 12, 11), None));
    assert_eq!(
        d1.duplicate_schedule(&input("Alex", 200, Cadence::Weekly, d(2026, 12, 4), None), d(2026, 12, 4), Some(s1)),
        Some(s2),
        "editing s1 to $2 on payday must detect s2 starting next week as duplicate"
    );

    // 2. Opus R3 #2: Creating a schedule starting on a date already paid early catches duplicate.
    let mut d2 = Data::new_file();
    let (e_sid, _) = d2.create_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 11, 20), None), d(2026, 11, 20), false, false);
    d2.set_occurrence_exception(e_sid, d(2026, 12, 4), Some(d(2026, 11, 27)), None, String::new(), false);
    d2.process_due_schedules(d(2026, 11, 27));
    assert_eq!(
        d2.duplicate_schedule(&input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None), d(2026, 11, 28), None),
        Some(e_sid),
        "duplicate starting Dec 4 (already paid early) must still be caught"
    );

    // 3. Astra R3 #2 & Neon R3 #1: Deferred due skip + phase change stays valid and records new anchor.
    let mut d3 = Data::new_file();
    let s3 = d3.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    d3.process_due_schedules(d(2026, 12, 4));
    d3.set_occurrence_skipped(s3, d(2026, 12, 11), true);
    let sc3 = d3.income_schedule(s3).unwrap().clone();
    let (upd3, _) = sc3.preview_edit_with_phase(d(2026, 12, 11), &input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 19), None), true);
    assert!(upd3.is_valid(), "phase change with deferred due skip must stay valid");
    d3.apply_schedule_edit(upd3);
    let out3 = d3.process_due_schedules(d(2026, 12, 19));
    assert_eq!(out3.recorded.len(), 1);
    assert_eq!(d3.receipt(out3.recorded[0]).unwrap().date, d(2026, 12, 19));

    // 4. Neon R3 #1.2: Deferred due early move + stop on today stays valid.
    let mut d4 = Data::new_file();
    let s4 = d4.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d4.process_due_schedules(d(2026, 12, 4));
    d4.set_occurrence_exception(s4, d(2026, 12, 18), Some(d(2026, 12, 15)), None, String::new(), false);
    let sc4 = d4.income_schedule(s4).unwrap().clone();
    let (upd4, _) = sc4.preview_edit_with_phase(d(2026, 12, 16), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), Some(d(2026, 12, 16))), false);
    assert!(upd4.is_valid(), "stopping on today with deferred early move past end must stay valid");

    // 5. Opus R3 #1: Editing a corrupted schedule with a malformed past exception repairs it.
    let mut d5 = Data::new_file();
    let s5 = d5.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d5.income_schedule_mut(s5).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 5),
        date: Some(d(2026, 11, 27)),
        amount: None,
        note: String::new(),
        skipped: false,
    });
    assert!(!d5.income_schedule(s5).unwrap().is_valid());
    let sc5 = d5.income_schedule(s5).unwrap().clone();
    let (upd5, orphans5) = sc5.preview_edit_with_phase(d(2026, 11, 28), &input("Alex", 150_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None), false);
    assert!(orphans5.is_empty());
    assert!(upd5.is_valid(), "saving Edit schedule must repair malformed past exception");
    d5.apply_schedule_edit(upd5);
    assert!(d5.income_schedule(s5).unwrap().is_valid());

    // 6. Astra R3 #3: Loaded exception moving onto an untouched regular slot (or skipped slot) is invalid.
    let mut d6 = Data::new_file();
    let s6 = d6.add_income_schedule(input("Alex", 100, Cadence::Weekly, d(2026, 12, 4), None));
    d6.income_schedule_mut(s6).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4),
        date: Some(d(2026, 12, 11)),
        amount: Some(Money::from_cents(500)),
        note: String::new(),
        skipped: false,
    });
    assert!(!d6.income_schedule(s6).unwrap().is_valid(), "move onto untouched regular slot must be invalid");
    assert!(d6.upcoming_payments(d(2026, 12, 1), d(2026, 12, 2), d(2026, 12, 31)).is_empty());
    let out6 = d6.process_due_schedules(d(2026, 12, 11));
    assert!(out6.recorded.is_empty());
    assert_eq!(out6.new_pending, 0);
    // Also reject moving onto a skipped slot's reserved date.
    d6.income_schedule_mut(s6).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 11),
        date: None,
        amount: None,
        note: String::new(),
        skipped: true,
    });
    assert!(!d6.income_schedule(s6).unwrap().is_valid(), "move onto skipped slot must be invalid");
}

#[test]
fn round4_model_invariants_deferred_final_rollback_load_skip_and_distinct_starts() {
    // 1. Astra R4 #1: Renaming a schedule ending today while recording is deferred preserves today's payment.
    let mut d1 = Data::new_file();
    let s1 = d1.add_income_schedule(input("Alex", 100_000, Cadence::Monthly { last_day: false }, d(2026, 12, 4), Some(d(2026, 12, 4))));
    let sc1 = d1.income_schedule(s1).unwrap().clone();
    let (upd1, _) = sc1.preview_edit_with_phase(d(2026, 12, 4), &input("Alex 2", 100_000, Cadence::Monthly { last_day: false }, d(2026, 12, 4), Some(d(2026, 12, 4))), false);
    assert!(upd1.processed_through.is_none());
    d1.apply_schedule_edit(upd1);
    assert_eq!(d1.process_due_schedules(d(2026, 12, 4)).recorded.len(), 1);

    // 2. Astra R4 #3 / Neon R4 #2 / Opus R4 #2: Clock rollback move onto <= processed_through stays valid.
    let mut d2 = Data::new_file();
    let s2 = d2.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    d2.process_due_schedules(d(2026, 12, 11));
    assert!(!d2.income_schedule(s2).unwrap().has_date_collision(d(2026, 12, 10), d(2026, 12, 18), d(2026, 12, 11)));
    d2.set_occurrence_exception(s2, d(2026, 12, 18), Some(d(2026, 12, 11)), None, String::new(), false);
    assert!(d2.income_schedule(s2).unwrap().is_valid(), "move onto already-processed slot after rollback must stay valid");

    // 3. Astra R4 #4: Duplicate nominal exceptions survive Data::normalize() on load and suspend the rule.
    let mut d3 = Data::new_file();
    let s3 = d3.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    d3.income_schedule_mut(s3).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: None, note: String::new(), skipped: true,
    });
    d3.income_schedule_mut(s3).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: Some(Money::from_units(100)), note: String::new(), skipped: false,
    });
    d3.normalize();
    assert!(!d3.income_schedule(s3).unwrap().is_valid(), "conflicting duplicate nominal must stay invalid after load normalize");
    assert!(d3.process_due_schedules(d(2026, 12, 4)).recorded.is_empty());

    // 4. Astra R4 #5: Skip and Restore preserves an explicit amount override even when regular matched it briefly.
    let mut d4 = Data::new_file();
    let s4 = d4.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d4.set_occurrence_exception(s4, d(2026, 12, 18), None, Some(Money::from_units(900)), String::new(), false);
    let (u4a, _) = d4.income_schedule(s4).unwrap().preview_edit(d(2026, 11, 20), &input("Alex", 90_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d4.apply_schedule_edit(u4a);
    d4.set_occurrence_skipped(s4, d(2026, 12, 18), true);
    let (u4b, _) = d4.income_schedule(s4).unwrap().preview_edit(d(2026, 11, 20), &input("Alex", 120_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d4.apply_schedule_edit(u4b);
    d4.set_occurrence_skipped(s4, d(2026, 12, 18), false);
    assert_eq!(d4.income_schedule(s4).unwrap().exception(d(2026, 12, 18)).unwrap().amount, Some(Money::from_units(900)));

    // 5. Neon R4 #1: Distinct future start dates (Dec 1 vs Jun 1) are NOT duplicates.
    let mut d5 = Data::new_file();
    d5.add_income_schedule(input("Rent", 100_000, Cadence::Monthly { last_day: false }, d(2026, 12, 1), None));
    assert_eq!(
        d5.duplicate_schedule(&input("Rent", 100_000, Cadence::Monthly { last_day: false }, d(2027, 6, 1), None), d(2026, 11, 20), None),
        None,
        "distinct future start date must not be flagged as duplicate"
    );

    // 6. Astra R4 #7: Monthly Last day vs Monthly numeric 31st are detected as duplicates.
    let mut d6 = Data::new_file();
    let s6 = d6.add_income_schedule(input("Sam", 100_000, Cadence::Monthly { last_day: true }, d(2026, 12, 31), None));
    assert_eq!(
        d6.duplicate_schedule(&input("Sam", 100_000, Cadence::Monthly { last_day: false }, d(2026, 12, 31), None), d(2026, 11, 20), None),
        Some(s6),
        "Monthly Last day and Monthly numeric 31st produce identical dates and must be caught"
    );

    // 7. Astra R4 #6 & Neon R4 non-blocking #3: Negative pending match is excluded and repaired on edit.
    let mut d7 = Data::new_file();
    let s7 = d7.add_income_schedule(input("Alex", 100_000, Cadence::Monthly { last_day: false }, d(2026, 12, 4), None));
    d7.income_schedule_mut(s7).unwrap().pending_matches.push(crate::model::schedules::PendingMatch {
        nominal: d(2026, 12, 4),
        date: d(2026, 12, 4),
        amount: Money::from_cents(-500),
        source: "Alex".into(),
        note: String::new(),
    });
    assert!(!d7.income_schedule(s7).unwrap().is_valid());
    assert!(d7.all_pending_matches().is_empty());
    assert!(d7.resolve_pending_match(s7, d(2026, 12, 4), crate::model::schedules_due::PendingResolution::RecordBoth, d(2026, 12, 4)).is_none());
    let (u7, _) = d7.income_schedule(s7).unwrap().preview_edit(d(2026, 12, 1), &input("Alex", 100_000, Cadence::Monthly { last_day: false }, d(2026, 12, 4), None));
    assert!(u7.is_valid());
    d7.apply_schedule_edit(u7);
    assert!(d7.income_schedule(s7).unwrap().is_valid());
}

#[test]
fn round5_model_invariants_selective_normalize_repair_skip_retire_and_equivalents() {
    // 1. Astra/Neon/Opus R5 #1: Valid schedule settling must NOT normalize/reactivate a corrupted sibling schedule.
    let mut d1 = Data::new_file();
    let _valid = d1.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    let bad = d1.add_income_schedule(input("Sam", 200_000, Cadence::Weekly, d(2026, 12, 4), None));
    d1.income_schedule_mut(bad).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: None, note: String::new(), skipped: true,
    });
    d1.income_schedule_mut(bad).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: Some(Money::from_units(900)), note: String::new(), skipped: false,
    });
    d1.normalize();
    assert!(!d1.income_schedule(bad).unwrap().is_valid());
    let pass1 = d1.process_due_schedules(d(2026, 12, 4));
    assert_eq!(pass1.recorded.len(), 1);
    assert!(!d1.income_schedule(bad).unwrap().is_valid(), "corrupted sibling must stay invalid after valid pass");
    let pass2 = d1.process_due_schedules(d(2026, 12, 4));
    assert!(pass2.recorded.is_empty(), "corrupted sibling must never reactivate on second pass");

    // 2. Astra R5 #2: Repairing amount==0 schedule preserves a valid Dec 4 skip instead of resurrecting it.
    let mut d2 = Data::new_file();
    let s2 = d2.add_income_schedule(input("Alex", 0, Cadence::Weekly, d(2026, 12, 4), None));
    d2.income_schedule_mut(s2).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: None, note: String::new(), skipped: true,
    });
    assert!(!d2.income_schedule(s2).unwrap().is_valid());
    let (u2, _) = d2.income_schedule(s2).unwrap().preview_edit(d(2026, 12, 4), &input("Alex", 90_000, Cadence::Weekly, d(2026, 12, 4), None));
    assert!(u2.is_valid());
    d2.apply_schedule_edit(u2);
    let out2 = d2.process_due_schedules(d(2026, 12, 4));
    assert!(out2.recorded.is_empty(), "valid skip on repaired schedule must not be resurrected");
    assert_eq!(out2.skips_consumed, 1);

    // 3. Astra R5 #4c: Deferred skipped early move (Dec 18 -> Dec 15) ended on Dec 16 retires Dec 18 so clearing end never resurrects it.
    let mut d3 = Data::new_file();
    let s3 = d3.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d3.process_due_schedules(d(2026, 12, 4));
    d3.set_occurrence_exception(s3, d(2026, 12, 18), Some(d(2026, 12, 15)), None, String::new(), true);
    let (u3a, _) = d3.income_schedule(s3).unwrap().preview_edit(d(2026, 12, 16), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), Some(d(2026, 12, 16))));
    d3.apply_schedule_edit(u3a);
    let (u3b, _) = d3.income_schedule(s3).unwrap().preview_edit(d(2026, 12, 17), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d3.apply_schedule_edit(u3b);
    let out3 = d3.process_due_schedules(d(2026, 12, 18));
    assert!(out3.recorded.is_empty(), "elapsed skipped early move must stay retired after end cleared");

    // 4. Astra R5 #5 & Neon R5 non-blocking #3: TwiceAMonth Day(31) vs LastDay and Yearly Feb 29 vs LastDay are duplicates; Feb 28 vs LastDay is distinct.
    let mut d4 = Data::new_file();
    let s_twice = d4.add_income_schedule(input("Sam", 100_000, Cadence::TwiceAMonth { first: 15, second: SecondDay::LastDay }, d(2026, 12, 15), None));
    assert_eq!(
        d4.duplicate_schedule(&input("Sam", 100_000, Cadence::TwiceAMonth { first: 15, second: SecondDay::Day(31) }, d(2026, 12, 15), None), d(2026, 11, 20), None),
        Some(s_twice)
    );
    let s_yr29 = d4.add_income_schedule(input("Bonus", 100_000, Cadence::Yearly { last_day: true }, d(2028, 2, 29), None));
    assert_eq!(
        d4.duplicate_schedule(&input("Bonus", 100_000, Cadence::Yearly { last_day: false }, d(2028, 2, 29), None), d(2026, 11, 20), None),
        Some(s_yr29)
    );
    assert_eq!(
        d4.duplicate_schedule(&input("Bonus", 100_000, Cadence::Yearly { last_day: false }, d(2027, 2, 28), None), d(2026, 11, 20), None),
        None,
        "Yearly numeric Feb 28 differs from Feb Last day in leap years"
    );
}

#[test]
fn round6_model_invariants_repair_overrides_delayed_skip_and_orphan_replacement() {
    // 1. Astra R6 #2a / Opus R6 N2: Repairing amount==0 schedule preserves valid Dec 4 -> Dec 3 $475 "Bonus" override.
    let mut d1 = Data::new_file();
    let s1 = d1.add_income_schedule(input("Alex", 0, Cadence::Weekly, d(2026, 12, 4), None));
    d1.income_schedule_mut(s1).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4),
        date: Some(d(2026, 12, 3)),
        amount: Some(Money::from_units(475)),
        note: "Bonus".into(),
        skipped: false,
    });
    assert!(!d1.income_schedule(s1).unwrap().is_valid());
    let (u1, _) = d1.income_schedule(s1).unwrap().preview_edit(d(2026, 12, 5), &input("Alex", 90_000, Cadence::Weekly, d(2026, 12, 4), None));
    assert!(u1.is_valid());
    d1.apply_schedule_edit(u1);
    let out1 = d1.process_due_schedules(d(2026, 12, 5));
    assert_eq!(out1.recorded.len(), 1);
    let r1 = d1.receipt(out1.recorded[0]).unwrap();
    assert_eq!(r1.date, d(2026, 12, 3));
    assert_eq!(r1.amount, Money::from_units(475));
    assert_eq!(r1.note, "Bonus");

    // 2. Astra R6 #2b / Neon R6 non-blocking #2: Repairing amount==0 + setting end Dec 7 retires Dec 4 -> Dec 10 skip.
    let mut d2 = Data::new_file();
    let s2 = d2.add_income_schedule(input("Alex", 0, Cadence::Weekly, d(2026, 12, 4), None));
    d2.income_schedule_mut(s2).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4),
        date: Some(d(2026, 12, 10)),
        amount: None,
        note: String::new(),
        skipped: true,
    });
    let (u2, _) = d2.income_schedule(s2).unwrap().preview_edit(d(2026, 12, 5), &input("Alex", 90_000, Cadence::Weekly, d(2026, 12, 4), Some(d(2026, 12, 7))));
    assert!(u2.is_valid());
    d2.apply_schedule_edit(u2);
    assert!(d2.process_due_schedules(d(2026, 12, 5)).recorded.is_empty(), "retired Dec 4 skip must not resurrect");

    // 3. Astra R6 #4 & R7 #3 / Neon R7 / Opus R7 #1: Orphan replacement is None when merely
    //    shortening end_date, and carries the effective override amount when phase changes.
    let mut d3 = Data::new_file();
    let s3 = d3.add_income_schedule(input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d3.set_occurrence_skipped(s3, d(2026, 12, 4), true);
    d3.set_occurrence_skipped(s3, d(2026, 12, 18), true);
    let (_, orphans3) = d3.income_schedule(s3).unwrap().preview_edit(d(2026, 11, 20), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 4), Some(d(2026, 12, 11))));
    assert_eq!(orphans3.len(), 1);
    assert_eq!(orphans3[0].replacement, None, "must not promise skipped Dec 4 or claim replacement when shortening end");

    // Weekly $1,000 from Dec 4, Dec 4 skipped, Dec 11 overridden to $500 -> phase change to biweekly from Dec 11
    // promises Dec 11 at $500 (not $1,000).
    let mut d3b = Data::new_file();
    let s3b = d3b.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    d3b.set_occurrence_skipped(s3b, d(2026, 12, 4), true);
    d3b.set_occurrence_exception(s3b, d(2026, 12, 11), None, Some(Money::from_units(500)), String::new(), false);
    let (_, orphans3b) = d3b.income_schedule(s3b).unwrap().preview_edit(d(2026, 11, 20), &input("Alex", 100_000, Cadence::EveryTwoWeeks, d(2026, 12, 11), None));
    assert_eq!(orphans3b.len(), 1);
    assert_eq!(orphans3b[0].replacement, Some((d(2026, 12, 11), Money::from_units(500))));

    // 4. Neon R7 #1: `is_consumed_early` works even after unsorted `retire_elapsed` pushes during preview_edit.
    let mut d4 = Data::new_file();
    let s4 = d4.add_income_schedule(input("Alex", 10_000, Cadence::Weekly, d(2026, 11, 13), None));
    {
        let sc = d4.income_schedule_mut(s4).unwrap();
        sc.processed_through = Some(d(2026, 11, 19));
        sc.consumed_early.push(d(2026, 12, 11));
        sc.exceptions.push(ScheduleException { nominal: d(2026, 11, 20), date: None, amount: None, note: String::new(), skipped: true });
        sc.exceptions.push(ScheduleException { nominal: d(2026, 12, 18), date: Some(d(2026, 12, 11)), amount: None, note: String::new(), skipped: false });
    }
    assert!(d4.income_schedule(s4).unwrap().is_valid());
    let (u4, orphans4) = d4.income_schedule(s4).unwrap().preview_edit(d(2026, 11, 20), &input("Alex", 10_000, Cadence::Weekly, d(2026, 12, 4), None));
    assert!(orphans4.is_empty(), "valid move onto consumed_early Dec 11 must not be falsely orphaned");
    assert!(u4.exception(d(2026, 12, 18)).is_some());

    // 5. Astra R7 #2: Repairing conflicting duplicate Dec 4 exceptions (skip + $475) retires Dec 4 on Dec 5.
    let mut d5 = Data::new_file();
    let s5 = d5.add_income_schedule(input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    d5.income_schedule_mut(s5).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: None, note: String::new(), skipped: true,
    });
    d5.income_schedule_mut(s5).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: None, amount: Some(Money::from_units(475)), note: String::new(), skipped: false,
    });
    d5.normalize();
    assert!(!d5.income_schedule(s5).unwrap().is_valid());
    let (u5, _) = d5.income_schedule(s5).unwrap().preview_edit(d(2026, 12, 5), &input("Alex", 100_000, Cadence::Weekly, d(2026, 12, 4), None));
    assert!(u5.is_valid());
    d5.apply_schedule_edit(u5);
    assert!(d5.process_due_schedules(d(2026, 12, 5)).recorded.is_empty(), "ambiguous elapsed Dec 4 conflict must be retired");

    // 6. Opus R7 #2: Repairing corrupted amount==0 schedule with malformed $0 override records base $900 cleanly.
    let mut d6 = Data::new_file();
    let s6 = d6.add_income_schedule(input("Alex", 0, Cadence::Weekly, d(2026, 12, 4), None));
    d6.income_schedule_mut(s6).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: Some(d(2026, 12, 3)), amount: Some(Money::ZERO), note: String::new(), skipped: false,
    });
    let (u6, _) = d6.income_schedule(s6).unwrap().preview_edit(d(2026, 12, 5), &input("Alex", 90_000, Cadence::Weekly, d(2026, 12, 4), None));
    assert!(u6.is_valid());
    d6.apply_schedule_edit(u6);
    let out6 = d6.process_due_schedules(d(2026, 12, 5));
    assert_eq!(out6.recorded.len(), 1);
    assert_eq!(d6.receipt(out6.recorded[0]).unwrap().amount, Money::from_units(900));

    // 7. Astra R8 #1 & Opus R8 #1: Repairing amount==0 + valid delayed $475 override (Dec 4 -> Dec 10)
    //    with end Dec 7 retires Dec 4 so no $900 receipt is manufactured.
    let mut d7 = Data::new_file();
    let s7 = d7.add_income_schedule(input("Alex", 0, Cadence::Weekly, d(2026, 12, 4), None));
    d7.income_schedule_mut(s7).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: Some(d(2026, 12, 10)), amount: Some(Money::from_units(475)), note: String::new(), skipped: false,
    });
    let (u7, _) = d7.income_schedule(s7).unwrap().preview_edit(d(2026, 12, 5), &input("Alex", 90_000, Cadence::Weekly, d(2026, 12, 4), Some(d(2026, 12, 7))));
    assert!(u7.is_valid());
    d7.apply_schedule_edit(u7);
    assert!(d7.process_due_schedules(d(2026, 12, 5)).recorded.is_empty(), "valid delayed override dropped by end must retire Dec 4");

    // 8. Astra R8 #2: Moving Dec 4 -> Dec 10, skipping it, and shortening end to Dec 7 discloses returning Dec 4 regular payment.
    let mut d8 = Data::new_file();
    let s8 = d8.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 12, 4), None));
    d8.set_occurrence_exception(s8, d(2026, 12, 4), Some(d(2026, 12, 10)), Some(Money::from_units(475)), String::new(), true);
    let (_, orphans8) = d8.income_schedule(s8).unwrap().preview_edit(d(2026, 12, 1), &input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 12, 4), Some(d(2026, 12, 7))));
    assert_eq!(orphans8.len(), 1);
    assert_eq!(orphans8[0].replacement, Some((d(2026, 12, 4), Money::from_cents(268_667))));

    // 9. Astra R9 #1 & Neon R9 #1: Repairing linked overrides where collision loop drops Dec 4 -> Dec 11
    //    must still retire Dec 4 so no erroneous $900 receipt is manufactured.
    let mut d9 = Data::new_file();
    let s9 = d9.add_income_schedule(input("Alex", 0, Cadence::Weekly, d(2026, 12, 4), None));
    d9.income_schedule_mut(s9).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 4), date: Some(d(2026, 12, 11)), amount: Some(Money::from_units(475)), note: String::new(), skipped: false,
    });
    d9.income_schedule_mut(s9).unwrap().exceptions.push(ScheduleException {
        nominal: d(2026, 12, 11), date: Some(d(2026, 12, 20)), amount: Some(Money::from_units(600)), note: String::new(), skipped: false,
    });
    let (u9, _) = d9.income_schedule(s9).unwrap().preview_edit(d(2026, 12, 5), &input("Alex", 90_000, Cadence::Weekly, d(2026, 12, 4), Some(d(2026, 12, 12))));
    assert!(u9.is_valid());
    d9.apply_schedule_edit(u9);
    assert!(d9.process_due_schedules(d(2026, 12, 5)).recorded.is_empty(), "collision-dropped elapsed Dec 4 override must be retired");
}
