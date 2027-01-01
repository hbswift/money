use super::*;
use crate::model::expenses::BillInput;
use crate::model::household::household;
use crate::model::income::ReceiptInput;
use crate::model::reminders::Reminder;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{CategoryId, Data, Date, Money, ReminderId};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn home_with_schedules(today: Date) -> (Data, IncomeScheduleId, IncomeScheduleId) {
    let mut d = household();
    let (alex_id, _) = d.create_income_schedule(
        ScheduleInput {
            source: "Alex".into(),
            amount: Money::from_cents(268_667),
            cadence: Cadence::EveryTwoWeeks,
            first_date: today,
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    let (sam_id, _) = d.create_income_schedule(
        ScheduleInput {
            source: "Sam".into(),
            amount: Money::from_cents(397_494),
            cadence: Cadence::Monthly { last_day: true },
            first_date: on(2026, 11, 30),
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    (d, alex_id, sam_id)
}

#[test]
fn household_december_matches_mockup_totals_and_entries() {
    let today = on(2026, 11, 20);
    let (d, _, _) = home_with_schedules(today);
    let cal = d.cashflow_calendar(2026, 12, today);

    assert_eq!(cal.entries.len(), 9);
    assert_eq!(cal.scheduled_income, Some(Money::from_cents(934_828))); // $9,348.28
    assert_eq!(cal.scheduled_income_count, 3);
    assert_eq!(cal.recorded_income, Some(Money::ZERO));
    assert_eq!(cal.recorded_income_count, 0);
    assert_eq!(cal.estimated_bills, Some(Money::from_cents(369_908))); // $3,699.08
    assert_eq!(cal.estimated_bills_count, 6);
    assert_eq!(cal.unknown_bills_count, 0);
    assert_eq!(cal.recorded_bills, Some(Money::ZERO));
    assert_eq!(cal.recorded_bills_count, 0);
    assert!(!cal.is_past());

    // Acceptance check setup: Dec 4 payday and Dec 5 mortgage reminder visible together.
    let dec4 = cal.entries_on(on(2026, 12, 4), CalendarFilter::All);
    assert_eq!(dec4.len(), 1);
    assert_eq!(dec4[0].title, "Alex");
    assert_eq!(dec4[0].amount, Some(Money::from_cents(268_667)));
    assert_eq!(dec4[0].status, EntryStatus::Scheduled);

    let dec5 = cal.entries_on(on(2026, 12, 5), CalendarFilter::All);
    assert_eq!(dec5.len(), 1);
    assert_eq!(dec5[0].title, "Cedar Mortgage");
    assert_eq!(dec5[0].amount, Some(Money::from_cents(264_000)));
    assert_eq!(dec5[0].status, EntryStatus::Estimated);
}

#[test]
fn logging_mortgage_replaces_estimate_with_single_recorded_entry() {
    let today = on(2026, 11, 20);
    let (mut d, _, _) = home_with_schedules(today);
    let cedar = d.reminders.iter().find(|r| r.payee == "Cedar Mortgage").unwrap().clone();
    let cal_before = d.cashflow_calendar(2026, 12, today);
    let occ_id = cal_before
        .entries_on(on(2026, 12, 5), CalendarFilter::Bills)
        .first()
        .map(|e| e.id)
        .unwrap();
    let EntryId::ReminderOccurrence { reminder, occurrence } = occ_id else {
        panic!("expected reminder occurrence");
    };
    assert_eq!(reminder, cedar.id);

    // Log Cedar Mortgage once and resolve the Dec 5 reminder occurrence.
    let bill_id = d.add_bill(BillInput {
        date: on(2026, 12, 5),
        category: cedar.category,
        amount: Money::from_cents(264_000),
        payee: "Cedar Mortgage".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: cedar.debt, splits: Vec::new()
    });
    assert!(d.resolve_reminder(cedar.id, occurrence, Some(bill_id)));

    let cal_after = d.cashflow_calendar(2026, 12, today);
    let dec5 = cal_after.entries_on(on(2026, 12, 5), CalendarFilter::All);
    assert_eq!(dec5.len(), 1, "recorded bill replaces estimate so it appears once");
    assert_eq!(dec5[0].id, EntryId::RecordedBill(bill_id));
    assert_eq!(dec5[0].status, EntryStatus::Recorded);
    assert_eq!(dec5[0].amount, Some(Money::from_cents(264_000)));
    // Totals stay strictly separated: estimate drops by $2,640, recorded gains $2,640.
    assert_eq!(cal_after.estimated_bills, Some(Money::from_cents(369_908 - 264_000)));
    assert_eq!(cal_after.estimated_bills_count, 5);
    assert_eq!(cal_after.recorded_bills, Some(Money::from_cents(264_000)));
    assert_eq!(cal_after.recorded_bills_count, 1);
}

#[test]
fn skips_moves_matches_and_unknown_amounts_are_respected() {
    let today = on(2026, 11, 20);
    let (mut d, alex_id, sam_id) = home_with_schedules(today);

    // Skip Sam's Dec 31 payment and move Alex's Dec 18 to Dec 17 at $2,250.
    d.set_occurrence_skipped(sam_id, on(2026, 12, 31), true);
    d.set_occurrence_exception(
        alex_id,
        on(2026, 12, 18),
        Some(on(2026, 12, 17)),
        Some(Money::from_cents(225_000)),
        "Unpaid leave".into(),
        false,
    );

    // Skip Fiberlink's Dec 3 occurrence (occ 0).
    let fiber_id = d.reminders.iter().find(|r| r.payee == "Fiberlink").unwrap().id;
    assert!(d.resolve_reminder(fiber_id, 0, None));

    // Add a brand-new reminder on Dec 22 with no prior bill -> unknown amount.
    let cat = d.categories[0].id;
    let unk_id = ReminderId(d.new_id());
    d.reminders.push(Reminder {
        id: unk_id,
        payee: "New Gym".into(),
        category: cat,
        debt: None,
        seed: None,
        every: 1,
        anchor: on(2026, 12, 22),
        paused: false,
        fill_amount: true,
        resolved: Vec::new(),
        earlier: Vec::new(),
    });

    // Add an unrelated one-off receipt and one-off bill in December (must be excluded).
    d.add_receipt(ReceiptInput {
        date: on(2026, 12, 8),
        amount: Money::from_cents(50_000),
        source: "Tax refund".into(),
        note: String::new(),
    });
    d.add_bill(BillInput {
        date: on(2026, 12, 8),
        category: cat,
        amount: Money::from_cents(12_345),
        payee: "Coffee Shop".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });

    let cal = d.cashflow_calendar(2026, 12, today);
    // Skipped Sam Dec 31 and skipped Fiberlink Dec 3 are absent.
    assert!(cal.entries_on(on(2026, 12, 31), CalendarFilter::All).is_empty());
    assert!(cal.entries_on(on(2026, 12, 3), CalendarFilter::All).is_empty());
    // One-off Dec 8 receipt & bill are absent.
    assert!(cal.entries_on(on(2026, 12, 8), CalendarFilter::All).is_empty());
    // Moved Alex appears on Dec 17, not Dec 18.
    assert!(cal.entries_on(on(2026, 12, 18), CalendarFilter::All).is_empty());
    let dec17 = cal.entries_on(on(2026, 12, 17), CalendarFilter::Income);
    assert_eq!(dec17.len(), 1);
    assert_eq!(dec17[0].amount, Some(Money::from_cents(225_000)));
    assert_eq!(dec17[0].moved_from, Some(on(2026, 12, 18)));
    assert!(dec17[0].changed);
    // Unknown reminder appears on Dec 22 with amount None and increments unknown_bills_count.
    let dec22 = cal.entries_on(on(2026, 12, 22), CalendarFilter::Bills);
    assert_eq!(dec22.len(), 1);
    assert_eq!(dec22[0].amount, None);
    assert_eq!(cal.unknown_bills_count, 1);
    // Scheduled income = Alex Dec 4 ($2,686.67) + Alex Dec 17 ($2,250.00) = $4,936.67.
    assert_eq!(cal.scheduled_income, Some(Money::from_cents(268_667 + 225_000)));
    // Estimated bills = $3,699.08 - Fiberlink $84.99 = $3,614.09 (unknown excluded).
    assert_eq!(cal.estimated_bills, Some(Money::from_cents(369_908 - 8_499)));
    assert_eq!(cal.estimated_bills_count, 5);
}

#[test]
fn current_month_separates_recorded_and_upcoming_and_marks_overdue_reminder() {
    let today = on(2026, 11, 20);
    let (d, _, _) = home_with_schedules(today);
    let cal = d.cashflow_calendar(2026, 11, today);

    // Income in Nov 2026: Alex Nov 20 (recorded from schedule) + Sam Nov 30 (upcoming).
    // Earlier manual Nov 6 Alex receipt is excluded because it has no scheduled_origin.
    assert_eq!(cal.recorded_income, Some(Money::from_cents(268_667)));
    assert_eq!(cal.recorded_income_count, 1);
    assert_eq!(cal.scheduled_income, Some(Money::from_cents(397_494)));
    assert_eq!(cal.scheduled_income_count, 1);

    // Bills in Nov 2026: Municipal Water Nov 20 is unanswered & <= today -> UsuallyLoggedByNow;
    // Cedar Mortgage (Nov 5), Metro Auto (Nov 10), EdLoan (Nov 15), plus Fiberlink (Nov 3 seed)
    // and City Power & Light (Nov 12 seed) are recorded!
    let nov20_bills = cal.entries_on(on(2026, 11, 20), CalendarFilter::Bills);
    assert_eq!(nov20_bills.len(), 1);
    assert_eq!(nov20_bills[0].title, "Municipal Water");
    assert_eq!(nov20_bills[0].status, EntryStatus::UsuallyLoggedByNow);
    assert_eq!(cal.estimated_bills, Some(Money::from_cents(4_768)));
    assert_eq!(cal.estimated_bills_count, 1);
    assert_eq!(cal.recorded_bills_count, 5);
    assert_eq!(cal.recorded_bills, Some(Money::from_cents(264_000 + 52_000 + 31_000 + 8_499 + 9_641)));
}

#[test]
fn past_month_and_paused_reminders_and_cross_month_moves() {
    let today = on(2026, 11, 20);
    let (mut d, alex_id, _) = home_with_schedules(today);

    // Move Alex Dec 18 into January 2, 2027.
    d.set_occurrence_exception(alex_id, on(2026, 12, 18), Some(on(2027, 1, 2)), None, String::new(), false);
    // Pause City Power & Light so it emits no future estimates.
    if let Some(r) = d.reminders.iter_mut().find(|r| r.payee == "City Power & Light") {
        r.paused = true;
    }

    let dec = d.cashflow_calendar(2026, 12, today);
    assert!(dec.entries_on(on(2026, 12, 18), CalendarFilter::Income).is_empty());
    assert!(dec.entries_on(on(2026, 12, 12), CalendarFilter::Bills).is_empty());

    let jan = d.cashflow_calendar(2027, 1, today);
    let jan2 = jan.entries_on(on(2027, 1, 2), CalendarFilter::Income);
    assert_eq!(jan2.len(), 1);
    assert_eq!(jan2[0].moved_from, Some(on(2026, 12, 18)));

    // Past month (Oct 2026): is_past() true, paused reminder's recorded bills still show if linked.
    let oct = d.cashflow_calendar(2026, 10, today);
    assert!(oct.is_past());
    assert_eq!(oct.scheduled_income_count, 0);
    assert_eq!(oct.estimated_bills_count, 0);
    // Loan reminders resolved Oct 5/10/15 + Waste Services seed Oct 5 + Municipal Water seed Oct 20 = 5 recorded bills.
    assert_eq!(oct.recorded_bills_count, 5);
    assert!(oct.entries.iter().any(|e| e.title == "Waste Services" && e.status == EntryStatus::Recorded));
}

#[test]
fn month_grid_shapes_4_5_6_rows_leap_feb_and_year_ends() {
    // Feb 2026: Sun Feb 1 .. Sat Feb 28 -> 4 rows!
    let feb26 = month_grid(2026, 2);
    assert_eq!(feb26.len(), 4);
    assert_eq!(feb26[0][0], Some(on(2026, 2, 1)));
    assert_eq!(feb26[3][6], Some(on(2026, 2, 28)));

    // Dec 2026: Tue Dec 1 .. Thu Dec 31 -> 5 rows, leading Nov 29..30, trailing Jan 1..2.
    let dec26 = month_grid(2026, 12);
    assert_eq!(dec26.len(), 5);
    assert_eq!(dec26[0][0], Some(on(2026, 11, 29)));
    assert_eq!(dec26[0][2], Some(on(2026, 12, 1)));
    assert_eq!(dec26[4][4], Some(on(2026, 12, 31)));
    assert_eq!(dec26[4][6], Some(on(2027, 1, 2)));

    // Aug 2026: Sat Aug 1 .. Mon Aug 31 -> 6 rows!
    let aug26 = month_grid(2026, 8);
    assert_eq!(aug26.len(), 6);
    assert_eq!(aug26[0][6], Some(on(2026, 8, 1)));
    assert_eq!(aug26[5][1], Some(on(2026, 8, 31)));

    // Leap year Feb 2028: includes Feb 29.
    let feb28 = month_grid(2028, 2);
    assert_eq!(feb28.len(), 5);
    assert!(feb28.iter().flatten().any(|d| *d == Some(on(2028, 2, 29))));

    // Boundary years 1 and 9999 never panic.
    let y1 = month_grid(1, 1);
    assert!(!y1.is_empty());
    let y9999 = month_grid(9999, 12);
    assert!(!y9999.is_empty());
}

#[test]
fn pending_match_and_unrecorded_due_schedule_and_daily_income() {
    let today = on(2026, 11, 20);
    let mut d = Data::new_file();
    // Create a daily schedule starting Dec 1, 2026 -> 31 entries in Dec 2026!
    d.add_income_schedule(ScheduleInput {
        source: "Daily Gig".into(),
        amount: Money::from_cents(10_000),
        cadence: Cadence::Daily,
        first_date: on(2026, 12, 1),
        end_date: None,
        pay_link: None,
    });
    let dec = d.cashflow_calendar(2026, 12, today);
    assert_eq!(dec.scheduled_income_count, 31);
    assert_eq!(dec.scheduled_income, Some(Money::from_cents(310_000)));

    // Read-only / unprocessed due schedule on today appears as DueNotRecorded.
    d.add_income_schedule(ScheduleInput {
        source: "Due Today".into(),
        amount: Money::from_cents(50_000),
        cadence: Cadence::Monthly { last_day: false },
        first_date: today,
        end_date: None,
        pay_link: None,
    });
    let nov = d.cashflow_calendar(2026, 11, today);
    assert_eq!(nov.entries.len(), 1);
    assert_eq!(nov.entries[0].status, EntryStatus::DueNotRecorded);
    assert_eq!(nov.due_unrecorded_income_count, 1);
    assert_eq!(nov.scheduled_income, Some(Money::from_cents(50_000)));

    // Held pending match appears once as PendingReview (manual receipt on same day is excluded).
    d.add_receipt(ReceiptInput {
        date: on(2026, 11, 15),
        amount: Money::from_cents(20_000),
        source: "Side Work".into(),
        note: String::new(),
    });
    d.add_income_schedule(ScheduleInput {
        source: "Side Work".into(),
        amount: Money::from_cents(20_000),
        cadence: Cadence::Monthly { last_day: false },
        first_date: on(2026, 11, 15),
        end_date: None,
        pay_link: None,
    });
    d.process_due_schedules(today);
    let nov2 = d.cashflow_calendar(2026, 11, today);
    let nov15 = nov2.entries_on(on(2026, 11, 15), CalendarFilter::Income);
    assert_eq!(nov15.len(), 1);
    assert_eq!(nov15[0].status, EntryStatus::PendingReview);
    assert_eq!(nov2.pending_income_count, 1);

    // Possible bill match is surfaced on unanswered reminder.
    let cat: CategoryId = d.categories[0].id;
    let rid = ReminderId(d.new_id());
    d.reminders.push(Reminder {
        id: rid,
        payee: "Internet Co".into(),
        category: cat,
        debt: None,
        seed: None,
        every: 1,
        anchor: on(2026, 11, 18),
        paused: false,
        fill_amount: true,
        resolved: Vec::new(),
        earlier: Vec::new(),
    });
    d.add_bill(BillInput {
        date: on(2026, 11, 17),
        category: cat,
        amount: Money::from_cents(7_500),
        payee: "Internet Co".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let nov3 = d.cashflow_calendar(2026, 11, today);
    let rem = nov3.entries_on(on(2026, 11, 18), CalendarFilter::Bills);
    assert_eq!(rem.len(), 1);
    assert_eq!(rem[0].possible_match_date, Some(on(2026, 11, 17)));
    assert_eq!(rem[0].status, EntryStatus::UsuallyLoggedByNow);
}

#[test]
fn all_frequencies_end_dates_rescheduled_reminders_and_forecast_agreement() {
    use crate::model::schedules::SecondDay;
    let today = on(2026, 11, 20);
    let mut d = Data::new_file();
    d.add_income_schedule(ScheduleInput {
        source: "Weekly".into(), amount: Money::from_cents(10_000), cadence: Cadence::Weekly,
        first_date: on(2026, 12, 4), end_date: Some(on(2026, 12, 18)), pay_link: None,
    });
    d.add_income_schedule(ScheduleInput {
        source: "Twice".into(), amount: Money::from_cents(20_000),
        cadence: Cadence::TwiceAMonth { first: 15, second: SecondDay::LastDay },
        first_date: on(2026, 12, 15), end_date: None, pay_link: None,
    });
    d.add_income_schedule(ScheduleInput {
        source: "Quarterly".into(), amount: Money::from_cents(30_000),
        cadence: Cadence::Quarterly { last_day: false },
        first_date: on(2026, 12, 10), end_date: None, pay_link: None,
    });
    d.add_income_schedule(ScheduleInput {
        source: "Yearly".into(), amount: Money::from_cents(40_000),
        cadence: Cadence::Yearly { last_day: false },
        first_date: on(2026, 12, 20), end_date: None, pay_link: None,
    });

    // Dec 2026 agrees exactly with both upcoming_payments and forecast_next_12_months.
    let cal_dec = d.cashflow_calendar(2026, 12, today);
    let expected = 3 * 10_000 + 2 * 20_000 + 30_000 + 40_000;
    assert_eq!(cal_dec.scheduled_income, Some(Money::from_cents(expected)));
    let forecast = d.forecast_next_12_months(today, None).expect("forecast");
    assert_eq!(cal_dec.scheduled_income, Some(forecast.months[0].income));

    // Feb 2027 TwiceAMonth LastDay clamps to Feb 28 and agrees with forecast.
    let cal_feb = d.cashflow_calendar(2027, 2, today);
    assert_eq!(cal_feb.entries_on(on(2027, 2, 15), CalendarFilter::Income).len(), 1);
    assert_eq!(cal_feb.entries_on(on(2027, 2, 28), CalendarFilter::Income).len(), 1);
    assert_eq!(cal_feb.scheduled_income, Some(forecast.months[2].income));

    // Deleted schedule with surviving scheduled receipt still appears once; early-consumed deleted receipt stays gone.
    let (sid, _) = d.create_income_schedule(ScheduleInput {
        source: "Surviving".into(), amount: Money::from_cents(5_000),
        cadence: Cadence::Monthly { last_day: false },
        first_date: today, end_date: None, pay_link: None,
    }, today, false, false);
    d.set_occurrence_exception(sid, on(2026, 12, 20), Some(on(2026, 11, 21)), None, String::new(), false);
    d.process_due_schedules(on(2026, 11, 21));
    let nov21_id = d.receipts.iter().find(|r| r.date == on(2026, 11, 21)).unwrap().id;
    d.delete_receipt(nov21_id);
    // Dec 20 was consumed early and its receipt deleted -> must not reappear in Dec.
    let cal_dec2 = d.cashflow_calendar(2026, 12, on(2026, 11, 21));
    assert!(cal_dec2.entries.iter().all(|e| e.title != "Surviving"));
    d.delete_income_schedule(sid);
    let cal_nov = d.cashflow_calendar(2026, 11, on(2026, 11, 21));
    assert_eq!(cal_nov.entries.iter().filter(|e| e.title == "Surviving").count(), 1);

    // Rescheduled reminder (`earlier`), early-logged bill in prior month, and reopened reminder.
    let cat = d.categories[0].id;
    let rid = ReminderId(d.new_id());
    d.reminders.push(Reminder {
        id: rid, payee: "Rent".into(), category: cat, debt: None, seed: None,
        every: 1, anchor: on(2026, 11, 1), paused: false, fill_amount: true,
        resolved: Vec::new(), earlier: Vec::new(),
    });
    let early_bill = d.add_bill(BillInput {
        date: on(2026, 10, 30), category: cat, amount: Money::from_cents(150_000),
        payee: "Rent".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new()
    });
    assert!(d.resolve_reminder(rid, 0, Some(early_bill)));
    // Nov occurrence is resolved -> no Nov estimate; early bill appears once on Oct 30.
    assert!(d.cashflow_calendar(2026, 11, today).entries_on(on(2026, 11, 1), CalendarFilter::Bills).is_empty());
    assert_eq!(d.cashflow_calendar(2026, 10, today).entries_on(on(2026, 10, 30), CalendarFilter::Bills).len(), 1);
    // Reschedule reminder to Dec 5 -> Oct 30 moves to `earlier` and still appears in Oct.
    d.reminder_mut(rid).unwrap().reschedule(1, on(2026, 12, 5));
    assert_eq!(d.cashflow_calendar(2026, 10, today).entries_on(on(2026, 10, 30), CalendarFilter::Bills).len(), 1);
    // Reopen by deleting a resolved Dec bill -> estimate reappears once.
    let dec_bill = d.add_bill(BillInput {
        date: on(2026, 12, 5), category: cat, amount: Money::from_cents(155_000),
        payee: "Rent".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new()
    });
    assert!(d.resolve_reminder(rid, 0, Some(dec_bill)));
    d.reopen_for_bill(dec_bill);
    d.delete_bill(dec_bill);
    let dec_reopen = d.cashflow_calendar(2026, 12, today);
    let dec5 = dec_reopen.entries_on(on(2026, 12, 5), CalendarFilter::Bills);
    assert_eq!(dec5.len(), 1);
    assert_eq!(dec5[0].status, EntryStatus::Estimated);
    assert_eq!(dec5[0].amount, Some(Money::from_cents(150_000)));
}

#[test]
fn overflowing_monthly_total_returns_none_instead_of_clamping() {
    let today = on(2026, 11, 20);
    let mut d = Data::new_file();
    d.add_income_schedule(ScheduleInput {
        source: "Big".into(),
        amount: Money::from_cents(60_000_000_000_000), // $600B twice in Dec = $1.2T > MAX_CENTS
        cadence: Cadence::EveryTwoWeeks,
        first_date: on(2026, 12, 4),
        end_date: None,
        pay_link: None,
    });
    let cal = d.cashflow_calendar(2026, 12, today);
    assert_eq!(cal.scheduled_income_count, 2);
    assert_eq!(cal.scheduled_income, None);
}
