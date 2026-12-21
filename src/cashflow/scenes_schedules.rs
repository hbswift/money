//! Scenes for Cash flow's recurring income schedules and Next 12 months views
//! (windows 82, 84–122; window 81 is `cashflow-income`, window 83 is `pay`).

use crate::app::{App, Route, Scene};
use crate::cashflow::View;
use crate::cashflow::schedule_form::{ScheduleForm, TodayDuplicate};
use crate::model::household::household;
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, CadenceKind, ScheduleInput, ScheduledOrigin, SecondDay};
use crate::model::{Data, Date, IncomeScheduleId, Money, ReceiptId};
use crate::ui::{AmountDraft, DateDraft, TextDraft};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn home(s: &mut App, data: Data, view: View) {
    *s = App::scene(data, Route::CashFlow);
    s.cashflow.view = view;
}

fn alex_input(first_date: Date, end_date: Option<Date>) -> ScheduleInput {
    ScheduleInput {
        source: "Alex".into(),
        amount: Money::from_cents(268_667),
        cadence: Cadence::EveryTwoWeeks,
        first_date,
        end_date,
        pay_link: None,
    }
}

fn sam_input(first_date: Date, end_date: Option<Date>) -> ScheduleInput {
    ScheduleInput {
        source: "Sam".into(),
        amount: Money::from_cents(397_494),
        cadence: Cadence::Monthly { last_day: true },
        first_date,
        end_date,
        pay_link: None,
    }
}

/// Home with Alex saved on Nov 20, 2026 (recording today's payment -> 35 receipts).
fn with_alex(today: Date) -> (Data, IncomeScheduleId, ReceiptId) {
    let mut d = household();
    let (sid, out) = d.create_income_schedule(alex_input(today, None), today, false, false);
    (d, sid, out.recorded[0])
}

/// Home with Alex (Nov 20 recorded) + Sam (Nov 30, Last day) — windows 98–102.
fn with_both(today: Date) -> (Data, IncomeScheduleId, IncomeScheduleId) {
    let (mut d, alex_id, _) = with_alex(today);
    let (sam_id, _) = d.create_income_schedule(sam_input(on(2026, 11, 30), None), today, false, false);
    (d, alex_id, sam_id)
}

/// Home with Alex + Sam, Alex Dec 18 -> Dec 17 $2,250 "Unpaid leave", Sam Dec 31 skipped,
/// and Sam ending Jun 30, 2027 — windows 109, 110, 119.
fn with_revised(today: Date) -> (Data, IncomeScheduleId, IncomeScheduleId) {
    let (mut d, alex_id, sam_id) = with_both(today);
    d.set_occurrence_exception(
        alex_id,
        on(2026, 12, 18),
        Some(on(2026, 12, 17)),
        Some(Money::from_cents(225_000)),
        "Unpaid leave".into(),
        false,
    );
    d.set_occurrence_skipped(sam_id, on(2026, 12, 31), true);
    let sam = d.income_schedule(sam_id).unwrap().clone();
    let (updated, _) = sam.preview_edit(today, &sam_input(on(2026, 11, 30), Some(on(2027, 6, 30))));
    d.apply_schedule_edit(updated);
    (d, alex_id, sam_id)
}

/// Return fixture (windows 90 & 91): 32 earlier receipts + 3 scheduled receipts recorded together.
fn return_batch_fixture() -> (Data, Vec<ReceiptId>) {
    let mut d = household();
    // Remove Nov 6 Alex and Oct 31 Sam so the 3 scheduled entries bring total back to 35.
    d.receipts.retain(|r| !(r.date == on(2026, 11, 6) && r.source == "Alex") && !(r.date == on(2026, 10, 31) && r.source == "Sam"));
    let (alex_id, _) = d.create_income_schedule(alex_input(on(2026, 12, 4), None), on(2026, 11, 20), false, false);
    let (sam_id, _) = d.create_income_schedule(sam_input(on(2026, 11, 30), None), on(2026, 11, 20), false, false);
    let r1 = d.add_scheduled_receipt(
        ReceiptInput { date: on(2026, 10, 31), amount: Money::from_cents(436_583), source: "Sam".into(), note: "Monthly pay".into() },
        ScheduledOrigin { schedule: sam_id, nominal: on(2026, 10, 31) },
    );
    let r2 = d.add_scheduled_receipt(
        ReceiptInput { date: on(2026, 11, 6), amount: Money::from_cents(284_281), source: "Alex".into(), note: "Paycheck".into() },
        ScheduledOrigin { schedule: alex_id, nominal: on(2026, 11, 6) },
    );
    let r3 = d.add_scheduled_receipt(
        ReceiptInput { date: on(2026, 11, 20), amount: Money::from_cents(268_667), source: "Alex".into(), note: String::new() },
        ScheduledOrigin { schedule: alex_id, nominal: on(2026, 11, 20) },
    );
    (d, vec![r3, r2, r1])
}

fn set_trial(s: &mut App, cents: i64) {
    let m = Money::from_cents(cents);
    s.cashflow.ahead_custom = Some(m);
    s.cashflow.ahead_draft = Some(AmountDraft::grouped(Some(m)));
}

pub const SCENES: &[Scene] = &[
    // 82 · First schedule
    ("cashflow-schedules-empty", |s| home(s, household(), View::Schedules)),
    // 84 · New income schedule (untouched)
    ("cashflow-schedule-new", |s| {
        home(s, household(), View::Schedules);
        let mut tx = rune::Tx::default();
        s.open_new_schedule(&mut tx);
    }),
    // 85 · Frequency choices (dropdown open)
    ("cashflow-schedule-frequency", |s| {
        home(s, household(), View::Schedules);
        let mut tx = rune::Tx::default();
        s.open_new_schedule(&mut tx);
        if let Some(f) = &mut s.cashflow.schedule_form {
            f.freq_menu.open();
        }
    }),
    // 86 · Filled from Pay (Alex)
    ("cashflow-schedule-from-pay", |s| {
        home(s, household(), View::Schedules);
        let mut tx = rune::Tx::default();
        if let Some(id) = s.data.pay.people.first().map(|p| p.id) {
            s.open_new_schedule_from_pay(id, &mut tx);
        }
    }),
    // 87 · Twice a month (Sam, 15th & Last day, $1,987.47, Dec 15)
    ("cashflow-schedule-twice", |s| {
        home(s, household(), View::Schedules);
        let mut f = ScheduleForm::new(s.today);
        f.source = TextDraft::new("Sam");
        f.source_closed = true;
        f.amount = AmountDraft::grouped(Some(Money::from_cents(198_747)));
        f.kind = CadenceKind::TwiceAMonth;
        f.twice_first = 15;
        f.twice_second = SecondDay::LastDay;
        f.first_date = DateDraft::new(on(2026, 12, 15));
        s.cashflow.schedule_form = Some(f);
    }),
    // 88 · Check the schedule (invalid amount, past start, earlier end)
    ("cashflow-schedule-invalid", |s| {
        home(s, household(), View::Schedules);
        let mut f = ScheduleForm::new(s.today);
        f.source = TextDraft::new("Sam");
        f.source_closed = true;
        f.amount.set_text("0");
        f.kind = CadenceKind::TwiceAMonth;
        f.twice_first = 15;
        f.twice_second = SecondDay::LastDay;
        f.first_date = DateDraft::new(on(2026, 11, 15));
        f.has_end = true;
        f.end_date = DateDraft::new(on(2026, 11, 14));
        s.cashflow.schedule_form = Some(f);
        let mut tx = rune::Tx::default();
        s.submit_schedule_form(&mut tx);
    }),
    // 89 · One payment recorded
    ("cashflow-schedules-recorded-one", |s| {
        let today = on(2026, 11, 20);
        let (d, _, rid) = with_alex(today);
        home(s, d, View::Schedules);
        s.record_due_outcome(&[rid], false, Vec::new());
    }),
    // 90 · After time away (3 payments recorded strip on Income)
    ("cashflow-income-recorded-batch", |s| {
        let (d, ids) = return_batch_fixture();
        home(s, d, View::Income);
        s.record_due_outcome(&ids, false, Vec::new());
    }),
    // 91 · Review the batch (`Just recorded` filter on Income)
    ("cashflow-income-review", |s| {
        let (d, ids) = return_batch_fixture();
        home(s, d, View::Income);
        s.record_due_outcome(&ids, false, Vec::new());
        let mut tx = rune::Tx::default();
        s.open_recorded_review(&mut tx);
    }),
    // 92 · Income after review (Nov 20 marked `From schedule`, strip dismissed)
    ("cashflow-income-marked", |s| {
        let (d, _, _) = with_alex(on(2026, 11, 20));
        home(s, d, View::Income);
    }),
    // 93 · Edit a recorded payment (Nov 20 scheduled receipt)
    ("cashflow-income-edit-scheduled", |s| {
        let (d, _, rid) = with_alex(on(2026, 11, 20));
        home(s, d, View::Income);
        let mut tx = rune::Tx::default();
        s.open_edit_receipt(rid, &mut tx);
    }),
    // 94 · A missed payment (Delete confirmation on scheduled receipt)
    ("cashflow-income-delete-scheduled", |s| {
        let (d, _, rid) = with_alex(on(2026, 11, 20));
        home(s, d, View::Income);
        s.cashflow.delete = Some(rid);
    }),
    // 95 · Already on file (manual entry duplicating scheduled receipt)
    ("cashflow-income-dup-scheduled", |s| {
        let (d, _, _) = with_alex(on(2026, 11, 20));
        home(s, d, View::Income);
        let mut tx = rune::Tx::default();
        s.open_receipt_form(&mut tx);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("2686.67");
            f.source = TextDraft::new("Alex");
            f.date = DateDraft::new(on(2026, 11, 20));
        }
        s.save_receipt(false, false);
    }),
    // 96 · Typed first (manual Nov 20 exists when saving Alex starting today)
    ("cashflow-schedule-typed-first", |s| {
        let mut d = household();
        let today = on(2026, 11, 20);
        d.add_receipt(ReceiptInput {
            date: today,
            amount: Money::from_cents(268_667),
            source: "Alex".into(),
            note: String::new(),
        });
        home(s, d, View::Schedules);
        s.cashflow.schedule_today_dup = Some(TodayDuplicate {
            input: alex_input(today, None),
            existing_amounts: vec![Money::from_cents(268_667)],
            gone_confirm: false,
        });
    }),
    // 97 · Month-end pay (Sam from Pay, Nov 30, Last day)
    ("cashflow-schedule-last-day", |s| {
        let (d, _, _) = with_alex(on(2026, 11, 20));
        home(s, d, View::Schedules);
        let mut tx = rune::Tx::default();
        if let Some(id) = s.data.pay.people.get(1).map(|p| p.id) {
            s.open_new_schedule_from_pay(id, &mut tx);
        }
        if let Some(f) = &mut s.cashflow.schedule_form {
            f.first_date = DateDraft::new(on(2026, 11, 30));
            f.last_day = true;
        }
    }),
    // 98 · Schedules and payments (Alex + Sam)
    ("cashflow-schedules", |s| {
        let (d, _, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Schedules);
    }),
    // 99 · Next 12 months (average spending)
    ("cashflow-ahead", |s| {
        let (d, _, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
    }),
    // 100 · Living on $5,000
    ("cashflow-ahead-trial", |s| {
        let (d, _, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
    }),
    // 101 · Open December (drilled from Next 12 months with $5,000 trial)
    ("cashflow-schedules-december", |s| {
        let (d, _, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        let mut tx = rune::Tx::default();
        s.drill_schedules_month(on(2026, 12, 1), &mut tx);
    }),
    // 102 · Change one payment (draft for Alex Dec 18 -> Dec 17, $2,250)
    ("cashflow-payment-change", |s| {
        let (d, alex_id, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        let mut tx = rune::Tx::default();
        s.drill_schedules_month(on(2026, 12, 1), &mut tx);
        s.open_change_payment(alex_id, on(2026, 12, 18), &mut tx);
        if let Some(f) = &mut s.cashflow.change_payment {
            f.amount = AmountDraft::grouped(Some(Money::from_cents(225_000)));
            f.date = DateDraft::new(on(2026, 12, 17));
            f.note = TextDraft::new("Unpaid leave");
        }
    }),
    // 103 · One payment changed (with Undo bar)
    ("cashflow-schedules-changed", |s| {
        let (d, alex_id, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        let mut tx = rune::Tx::default();
        s.drill_schedules_month(on(2026, 12, 1), &mut tx);
        s.open_change_payment(alex_id, on(2026, 12, 18), &mut tx);
        if let Some(f) = &mut s.cashflow.change_payment {
            f.amount = AmountDraft::grouped(Some(Money::from_cents(225_000)));
            f.date = DateDraft::new(on(2026, 12, 17));
            f.note = TextDraft::new("Unpaid leave");
        }
        s.submit_change_payment(&mut tx);
    }),
    // 104 · One payment skipped (Sam Dec 31 skipped, with Undo bar)
    ("cashflow-schedules-skipped", |s| {
        let (d, alex_id, sam_id) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        let mut tx = rune::Tx::default();
        s.drill_schedules_month(on(2026, 12, 1), &mut tx);
        s.data.set_occurrence_exception(
            alex_id,
            on(2026, 12, 18),
            Some(on(2026, 12, 17)),
            Some(Money::from_cents(225_000)),
            "Unpaid leave".into(),
            false,
        );
        s.toggle_skip_occurrence(sam_id, on(2026, 12, 31), true);
    }),
    // 105 · Return to the schedule (`Use schedule` button visible)
    ("cashflow-payment-reset", |s| {
        let (d, alex_id, sam_id) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        let mut tx = rune::Tx::default();
        s.drill_schedules_month(on(2026, 12, 1), &mut tx);
        s.data.set_occurrence_exception(
            alex_id,
            on(2026, 12, 18),
            Some(on(2026, 12, 17)),
            Some(Money::from_cents(225_000)),
            "Unpaid leave".into(),
            false,
        );
        s.data.set_occurrence_skipped(sam_id, on(2026, 12, 31), true);
        s.open_change_payment(alex_id, on(2026, 12, 18), &mut tx);
    }),
    // 106 · End a schedule (Edit Sam with End date Jun 30, 2027)
    ("cashflow-schedule-end", |s| {
        let (d, alex_id, sam_id) = with_both(on(2026, 11, 20));
        home(s, d, View::Schedules);
        s.data.set_occurrence_exception(
            alex_id,
            on(2026, 12, 18),
            Some(on(2026, 12, 17)),
            Some(Money::from_cents(225_000)),
            "Unpaid leave".into(),
            false,
        );
        s.data.set_occurrence_skipped(sam_id, on(2026, 12, 31), true);
        let mut tx = rune::Tx::default();
        s.open_edit_schedule(sam_id, &mut tx);
        if let Some(f) = &mut s.cashflow.schedule_form {
            f.has_end = true;
            f.end_date = DateDraft::new(on(2027, 6, 30));
        }
    }),
    // 107 · A change that would remove a skip (Edit Sam from Last day to 30th)
    ("cashflow-schedule-date-change", |s| {
        let (d, alex_id, sam_id) = with_both(on(2026, 11, 20));
        home(s, d, View::Schedules);
        s.data.set_occurrence_exception(
            alex_id,
            on(2026, 12, 18),
            Some(on(2026, 12, 17)),
            Some(Money::from_cents(225_000)),
            "Unpaid leave".into(),
            false,
        );
        s.data.set_occurrence_skipped(sam_id, on(2026, 12, 31), true);
        let mut tx = rune::Tx::default();
        s.open_edit_schedule(sam_id, &mut tx);
        if let Some(f) = &mut s.cashflow.schedule_form {
            f.last_day = false;
        }
        s.submit_schedule_form(&mut tx);
    }),
    // 108 · Delete a schedule (Sam)
    ("cashflow-schedule-delete", |s| {
        let (d, _, sam_id) = with_both(on(2026, 11, 20));
        home(s, d, View::Schedules);
        s.cashflow.schedule_delete = Some(sam_id);
    }),
    // 109 · The revised year
    ("cashflow-ahead-revised", |s| {
        let (d, _, _) = with_revised(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
    }),
    // 110 · The second half (About monthly spending popover + compact page 2)
    ("cashflow-ahead-late", |s| {
        let (d, _, _) = with_revised(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        s.cashflow.ahead_page = 1;
        s.cashflow.ahead_info_open = true;
    }),
    // 111 · Three months of bills + no Expected scenario
    ("cashflow-ahead-short-history", |s| {
        let (mut d, _, _) = with_both(on(2026, 11, 20));
        d.bills.retain(|b| b.date >= on(2026, 8, 1));
        d.scenarios.retain(|sc| !sc.name.eq_ignore_ascii_case("Expected"));
        home(s, d, View::Next12Months);
    }),
    // 112 · No spending history (only November bills)
    ("cashflow-ahead-no-bills", |s| {
        let (mut d, _, _) = with_both(on(2026, 11, 20));
        d.bills.retain(|b| b.date >= on(2026, 11, 1));
        home(s, d, View::Next12Months);
    }),
    // 113 · No schedules (Next 12 months empty state with spending bar)
    ("cashflow-ahead-empty", |s| home(s, household(), View::Next12Months)),
    // 114 · No people in Pay (Schedules empty without Pay section)
    ("cashflow-schedules-no-pay", |s| {
        let mut d = household();
        d.pay.people.clear();
        home(s, d, View::Schedules);
    }),
    // 115 · All schedules ended
    ("cashflow-schedules-ended", |s| {
        let today = on(2026, 11, 20);
        let mut d = household();
        d.create_income_schedule(alex_input(today, Some(today)), today, false, false);
        home(s, d, View::Schedules);
    }),
    // 116 · Read-only book from a newer Money (due payment held, banner shown)
    ("cashflow-schedules-newer", |s| {
        let today = on(2026, 11, 20);
        let mut d = household();
        // Alex due today but unrecorded; Sam starting Nov 30.
        d.add_income_schedule(alex_input(today, None));
        d.add_income_schedule(sam_input(on(2026, 11, 30), None));
        d.level = crate::model::LEVEL + 1;
        home(s, d, View::Schedules);
    }),
    // 117 · A date that has passed (Change one payment invalid date Nov 19)
    ("cashflow-payment-invalid", |s| {
        let (d, alex_id, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
        let mut tx = rune::Tx::default();
        s.drill_schedules_month(on(2026, 12, 1), &mut tx);
        s.open_change_payment(alex_id, on(2026, 12, 18), &mut tx);
        if let Some(f) = &mut s.cashflow.change_payment {
            f.date = DateDraft::new(on(2026, 11, 19));
        }
        s.submit_change_payment(&mut tx);
    }),
    // 118 · Check monthly spending (negative trial)
    ("cashflow-ahead-invalid", |s| {
        let (d, _, _) = with_both(on(2026, 11, 20));
        home(s, d, View::Next12Months);
        let mut draft = AmountDraft::default();
        draft.set_text("-100");
        s.cashflow.ahead_draft = Some(draft);
        s.on_ahead_spending_change();
    }),
    // 119 · No matching payments (July 2027 filtered by Sam after June end)
    ("cashflow-schedules-empty-filter", |s| {
        let (d, _, _) = with_revised(on(2026, 11, 20));
        home(s, d, View::Schedules);
        s.cashflow.schedules_month = Some(on(2027, 7, 1));
        s.cashflow.schedules_source = Some("sam".into());
    }),
    // 120 · Before the first receipt (all 34 receipts removed, Sam starts Nov 30)
    ("cashflow-no-receipts", |s| {
        let today = on(2026, 11, 20);
        let mut d = household();
        d.receipts.clear();
        d.create_income_schedule(sam_input(on(2026, 11, 30), None), today, false, false);
        home(s, d, View::Income);
    }),
    // 121 · A possible correction (different amount same day & source as scheduled receipt)
    ("cashflow-income-dup-different", |s| {
        let (d, _, _) = with_alex(on(2026, 11, 20));
        home(s, d, View::Income);
        let mut tx = rune::Tx::default();
        s.open_receipt_form(&mut tx);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("2842.81");
            f.source = TextDraft::new("Alex");
            f.date = DateDraft::new(on(2026, 11, 20));
        }
        s.save_receipt(false, false);
    }),
    // 122 · Months without payments (Sam alone ending Jun 30, $5,000 spending, all 12 short)
    ("cashflow-ahead-shortfall", |s| {
        let today = on(2026, 11, 20);
        let mut d = household();
        d.create_income_schedule(sam_input(on(2026, 11, 30), Some(on(2027, 6, 30))), today, false, false);
        home(s, d, View::Next12Months);
        set_trial(s, 500_000);
    }),
    // Edit schedule with Fill from Pay bar and remembered Pay link (current)
    ("cashflow-schedule-edit", |s| {
        let today = on(2026, 11, 20);
        let (mut d, _, sam_id) = with_both(today);
        let sam_person = d.pay.people[1].id;
        let link = d.pay_link_for(sam_person, today);
        if let Some(sc) = d.income_schedule_mut(sam_id) {
            sc.pay_link = link;
        }
        home(s, d, View::Schedules);
        let mut tx = rune::Tx::default();
        s.open_edit_schedule(sam_id, &mut tx);
    }),
    // Schedules row notice when Pay's take-home changed since the schedule was filled
    ("cashflow-schedules-pay-changed", |s| {
        let today = on(2026, 11, 20);
        let (mut d, alex_id, sam_id) = with_both(today);
        let alex_person = d.pay.people[0].id;
        let sam_person = d.pay.people[1].id;
        let alex_link = d.pay_link_for(alex_person, today);
        let sam_link = d.pay_link_for(sam_person, today);
        if let Some(sc) = d.income_schedule_mut(alex_id) {
            sc.pay_link = alex_link;
        }
        if let Some(sc) = d.income_schedule_mut(sam_id) {
            sc.pay_link = sam_link;
        }
        // Give Alex a raise in Pay so the linked schedule notices the new take-home.
        if let Some(p) = d.person_mut(alex_person) {
            p.set_salary(today, Money::from_units(125_000));
        }
        home(s, d, View::Schedules);
    }),
    // Edit schedule opened on a schedule whose Pay figure changed
    ("cashflow-schedule-edit-pay-changed", |s| {
        let today = on(2026, 11, 20);
        let (mut d, alex_id, _) = with_both(today);
        let alex_person = d.pay.people[0].id;
        let alex_link = d.pay_link_for(alex_person, today);
        if let Some(sc) = d.income_schedule_mut(alex_id) {
            sc.pay_link = alex_link;
        }
        if let Some(p) = d.person_mut(alex_person) {
            p.set_salary(today, Money::from_units(125_000));
        }
        home(s, d, View::Schedules);
        let mut tx = rune::Tx::default();
        s.open_edit_schedule_from_pay(alex_id, alex_person, &mut tx);
    }),
    // Read-only newer Money book: Pay-changed notice shows on the row while Update… is disabled
    ("cashflow-schedules-pay-changed-newer", |s| {
        let today = on(2026, 11, 20);
        let (mut d, alex_id, _) = with_both(today);
        let alex_person = d.pay.people[0].id;
        let alex_link = d.pay_link_for(alex_person, today);
        if let Some(sc) = d.income_schedule_mut(alex_id) {
            sc.pay_link = alex_link;
        }
        if let Some(p) = d.person_mut(alex_person) {
            p.set_salary(today, Money::from_units(125_000));
        }
        d.level = crate::model::LEVEL + 1;
        home(s, d, View::Schedules);
    }),
];
