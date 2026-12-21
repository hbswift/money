use super::*;
use crate::model::{Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn input(source: &str, cents: i64, cadence: Cadence, first: Date, end: Option<Date>) -> ScheduleInput {
    ScheduleInput { source: source.into(), amount: Money::from_cents(cents), cadence, first_date: first, end_date: end }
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
    assert_eq!(orphans2[0].replacement_date, Some(d(2026, 12, 30)));
    assert!(updated2.exceptions.is_empty());
}

#[test]
fn schedule_round_trip_omits_unused_fields_and_raises_level_to_6() {
    assert_eq!(crate::model::LEVEL, 6);
    let data = Data::new_file();
    let json = serde_json::to_string(&data).unwrap();
    assert!(!json.contains("income_schedules"));
    assert!(!json.contains("scheduled_origin"));

    let mut d2 = Data::new_file();
    let id = d2.add_income_schedule(input("Alex", 268_667, Cadence::EveryTwoWeeks, d(2026, 11, 20), None));
    let json2 = serde_json::to_string(&d2).unwrap();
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
