//! Headless UI, persistence, idempotency, duplicate-handling, read-only and Pay round-trip
//! tests for Cash flow's recurring income schedules (HANDOFF.md test list).

use rune::Key;

use crate::app::{App, Route};
use crate::cashflow::View;
use crate::model::household::household;
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{Data, Date, Money};
use crate::testutil::{TempDir, boxed_runtime, frames, press, runtime, runtime_with, saved, settle, shows_text, start};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn alex(first: Date, end: Option<Date>) -> ScheduleInput {
    ScheduleInput {
        source: "Alex".into(),
        amount: Money::from_cents(268_667),
        cadence: Cadence::EveryTwoWeeks,
        first_date: first,
        end_date: end, pay_link: None,
    }
}

fn sam(first: Date, end: Option<Date>) -> ScheduleInput {
    ScheduleInput {
        source: "Sam".into(),
        amount: Money::from_cents(397_494),
        cadence: Cadence::Monthly { last_day: true },
        first_date: first,
        end_date: end, pay_link: None,
    }
}

/// Every new Cash flow schedule/forecast scene renders in both light and dark themes with
/// strict keys and `menu::dialog_open` matching whether a modal dialog is on screen.
#[test]
fn every_schedule_scene_renders_in_both_themes_with_dialog_parity() {
    for &(name, setup) in super::scenes_schedules::SCENES {
        for dark in [false, true] {
            let mut app = App::scene(Data::new_file(), Route::CashFlow);
            setup(&mut app);
            let mut rt = runtime_with(app, dark);
            frames(&mut rt, 3);
            let tree = rt.accessibility_json();
            let modal = crate::testutil::find(&tree, &|n| crate::testutil::has_state(n, "modal")).is_some();
            assert_eq!(
                crate::menu::dialog_open(&rt.state),
                modal,
                "scene {name} (dark={dark}): menu::dialog_open != modal in a11y tree"
            );
        }
    }
}

/// Saving a schedule due today records once, persists to disk, and deleting that receipt stays
/// permanent across two full restarts (never re-created by the schedule).
#[test]
fn due_recording_persists_and_deleted_receipt_never_reappears_across_restarts() {
    let dir = TempDir::new("sched-restart");
    let today = day(2026, 11, 20);
    let mut seed = household();
    let (sid, out) = seed.create_income_schedule(alex(today, None), today, false, false);
    let rid = out.recorded[0];
    assert_eq!(seed.receipts.len(), 35);
    assert_eq!(seed.level, crate::model::LEVEL);
    crate::books::folder::create(&dir.0, "Home", &seed).unwrap();

    // First launch: delete the generated receipt and save.
    let mut rt = runtime(start(&dir.0, Some("Home")));
    settle(&mut rt);
    assert_eq!(rt.state.data.receipts.len(), 35);
    rt.update(move |s, _| {
        s.cashflow.delete = Some(rid);
        s.confirm_delete_receipt();
    });
    rt.state.flush();
    settle(&mut rt);
    assert_eq!(rt.state.data.receipts.len(), 34);
    assert_eq!(saved(&dir.0, "Home").receipts.len(), 34);

    // Two full restarts on the same day and a day roll back/forward: Nov 20 never returns.
    for _ in 0..2 {
        let mut rt2 = runtime(start(&dir.0, Some("Home")));
        settle(&mut rt2);
        assert_eq!(rt2.state.data.receipts.len(), 34, "deleted scheduled receipt must not reappear");
        assert!(rt2.state.cashflow.recorded_notice.is_none());
        // Clock reversal and return to Nov 20 still produces nothing.
        rt2.update(|s, _| { s.roll_date(day(2026, 11, 18)); });
        rt2.update(|s, _| { s.roll_date(day(2026, 11, 20)); });
        settle(&mut rt2);
        assert_eq!(rt2.state.data.receipts.len(), 34);
    }

    // Rolling forward to Dec 4 records the next scheduled occurrence cleanly.
    let mut rt3 = runtime(start(&dir.0, Some("Home")));
    settle(&mut rt3);
    rt3.update(|s, _| { s.roll_date(day(2026, 12, 4)); });
    settle(&mut rt3);
    assert_eq!(rt3.state.data.receipts.len(), 35);
    assert_eq!(
        rt3.state.data.receipts.last().and_then(|r| r.scheduled_origin),
        Some(crate::model::schedules::ScheduledOrigin { schedule: sid, nominal: day(2026, 12, 4) })
    );
    assert!(rt3.state.cashflow.recorded_notice.is_some());
}

/// Regaining window focus when the date advanced rolls today and runs due schedules.
#[test]
fn focus_and_day_roll_record_missed_payments_and_open_review_batch() {
    let dir = TempDir::new("sched-focus");
    let mut seed = household();
    seed.create_income_schedule(alex(day(2026, 11, 20), None), day(2026, 11, 20), false, false);
    seed.create_income_schedule(sam(day(2026, 11, 30), None), day(2026, 11, 20), false, false);
    crate::books::folder::create(&dir.0, "Home", &seed).unwrap();

    let mut rt = runtime(start(&dir.0, Some("Home")));
    settle(&mut rt);
    // Advance across month boundary (Nov 30 Sam + Dec 4 Alex -> 2 payments).
    rt.update(|s, _| { s.roll_date(day(2026, 12, 5)); });
    settle(&mut rt);
    assert_eq!(rt.state.data.receipts.len(), 37);
    let ids = rt.state.cashflow.recorded_notice.as_ref().map(|n| n.ids.len());
    assert_eq!(ids, Some(2));

    // Open Review income: filters down to the 2 entries while preserving prior filters.
    rt.update(|s, _| s.cashflow.source = Some("sam".into()));
    rt.update(|s, tx| s.open_recorded_review(tx));
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, View::Income);
    assert_eq!(rt.state.cashflow.review_batch.as_ref().map(Vec::len), Some(2));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Just recorded"));

    // Leaving review restores prior source filter.
    rt.update(|s, _| s.end_recorded_review(None));
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.source.as_deref(), Some("sam"));
}

/// A read-only book from a newer Money records nothing even when due, shows the overdue
/// count in the guard banner, keeps filters/trial usable, and disables schedule mutations.
#[test]
fn newer_read_only_book_records_nothing_and_keeps_trial_usable() {
    let dir = TempDir::new("sched-newer");
    let mut seed = household();
    // Create Alex schedule starting Nov 20 WITHOUT recording Nov 20 (simulating saved on Nov 19 by newer Money).
    seed.add_income_schedule(alex(day(2026, 11, 20), None));
    seed.level = crate::model::LEVEL + 1;
    let path = crate::books::folder::book_path(&dir.0, "Future");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec(&seed).unwrap()).unwrap();
    let before_bytes = std::fs::read(&path).unwrap();

    let mut rt = runtime(start(&dir.0, Some("Future")));
    settle(&mut rt);
    assert!(rt.state.read_only());
    assert_eq!(rt.state.data.receipts.len(), 34, "no new receipt recorded");
    assert_eq!(std::fs::read(&path).unwrap(), before_bytes, "file untouched on disk");

    // Guard banner names the overdue payment.
    rt.update(|s, _| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 payment hasn\u{2019}t been recorded. Open this book in a newer Money."));

    // Next 12 months spending trial still works in read-only mode.
    rt.update(|s, _| s.cashflow.view = View::Next12Months);
    frames(&mut rt, 2);
    rt.update(|s, _| {
        let mut d = crate::ui::AmountDraft::default();
        d.set_text("5000");
        s.cashflow.ahead_draft = Some(d);
        s.on_ahead_spending_change();
        s.commit_ahead_spending();
    });
    assert_eq!(rt.state.cashflow.ahead_custom, Some(Money::from_units(5000)));
    assert_eq!(std::fs::read(&path).unwrap(), before_bytes, "trial never writes");
}

/// Encrypted book round-trip: schedules survive save/lock/unlock and never record while locked.
#[test]
fn password_protected_book_keeps_schedules_and_only_records_after_unlock() {
    use crate::books::vault::Vault;
    let vault = Vault::scripted(false);
    let dir = crate::books::lock_tests::with_private(&vault);
    let today = day(2026, 11, 20);
    // Open Private, add a schedule starting today, lock it.
    let mut rt = crate::books::lock_tests::launch(&dir, Some("Private"), &vault);
    rt.update(|s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = crate::ui::PasswordDraft::holding("hunter2");
        }
        s.submit_unlock();
    });
    settle(&mut rt);
    rt.update(move |s, _| {
        s.edit(|d| {
            d.create_income_schedule(alex(today, None), today, false, false);
        });
        s.lock_now();
    });
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert!(rt.state.data.income_schedules.is_empty());

    // Advance clock to Dec 4 while still locked: nothing runs.
    rt.update(|s, _| { s.roll_date(day(2026, 12, 4)); });
    assert!(rt.state.cashflow.recorded_notice.is_none());

    // Unlock: book opens on Dec 4, recording the due Dec 4 Alex payment!
    rt.update(|s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = crate::ui::PasswordDraft::holding("hunter2");
        }
        s.submit_unlock();
    });
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.data.income_schedules.len(), 1);
    assert_eq!(rt.state.data.receipts.len(), 2, "Nov 20 + Dec 4 recorded after unlock");
}

/// Duplicate confirmations: windows 95 (scheduled exact), 121 (scheduled different),
/// and 96 (typed first, Escape returns to unsaved draft, Keep one consumes without duplicate).
#[test]
fn duplicate_confirmations_95_96_and_121() {
    let today = day(2026, 11, 20);
    let mut d = household();
    d.create_income_schedule(alex(today, None), today, false, false);
    let mut rt = runtime(App::scene(d, Route::CashFlow));
    rt.update(|s, _| s.cashflow.view = View::Income);
    frames(&mut rt, 2);

    // Window 95: exact amount match with scheduled receipt (with Unicode spacing/case).
    rt.update(|s, tx| {
        s.open_receipt_form(tx);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("2686.67");
            f.source = crate::ui::TextDraft::new("  ALEX  ");
            f.date = crate::ui::DateDraft::new(today);
        }
        assert!(s.save_receipt(false, false).is_none());
    });
    assert!(matches!(rt.state.cashflow.duplicate, Some(crate::model::income::DuplicateMatch::ScheduledExact(_))));
    // Cancel keeps draft open.
    rt.update(|s, _| s.cashflow.duplicate = None);
    assert!(rt.state.cashflow.form.is_some());

    // Window 121: different amount on same day & source.
    rt.update(|s, _| {
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("2842.81");
        }
        assert!(s.save_receipt(false, false).is_none());
    });
    assert!(matches!(rt.state.cashflow.duplicate, Some(crate::model::income::DuplicateMatch::ScheduledDifferent { .. })));
    // Confirming Record both creates the 2nd receipt.
    rt.update(|s, _| assert!(s.save_receipt(false, true).is_some()));
    assert_eq!(rt.state.data.receipts.len(), 36);

    // Window 96: manual entry typed first on today, then schedule starting today.
    let mut d2 = household();
    d2.add_receipt(ReceiptInput { date: today, amount: Money::from_cents(268_667), source: "Alex".into(), note: String::new() });
    let mut rt2 = runtime(App::scene(d2, Route::CashFlow));
    rt2.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        let id = s.data.pay.people[0].id;
        s.open_new_schedule_from_pay(id, tx);
        assert!(!s.submit_schedule_form(tx));
    });
    assert!(rt2.state.cashflow.schedule_today_dup.is_some());
    assert!(rt2.state.data.income_schedules.is_empty());
    // Escape cancels confirmation and returns to unsaved draft!
    frames(&mut rt2, 2);
    press(&mut rt2, Key::Escape);
    assert!(rt2.state.cashflow.schedule_today_dup.is_none());
    assert!(rt2.state.cashflow.schedule_form.is_some());
    // Submit again and pick Keep one -> schedule saved, receipt count still 35, today consumed.
    rt2.update(|s, tx| {
        assert!(!s.submit_schedule_form(tx));
        s.confirm_today_duplicate(false, tx);
    });
    assert_eq!(rt2.state.data.income_schedules.len(), 1);
    assert_eq!(rt2.state.data.receipts.len(), 35);
    assert_eq!(rt2.state.data.income_schedules[0].processed_through, Some(today));
}

/// Single-payment overrides across Dec 31, skip/restore/undo, orphaned exception confirmation
/// (107), delete schedule (108), and Pay round-trip (83).
#[test]
fn single_payment_edits_orphans_delete_and_pay_round_trip() {
    let today = day(2026, 11, 20);
    let mut rt = runtime(App::scene(household(), Route::Pay));
    frames(&mut rt, 2);
    let alex_pid = rt.state.data.pay.people[0].id;

    // Pay round-trip: open from Pay, Cancel returns to Pay with Alex selected.
    rt.update(move |s, tx| s.open_schedule_from_pay(alex_pid, tx));
    assert_eq!(rt.state.route, Route::CashFlow);
    assert_eq!(rt.state.cashflow.view, View::Schedules);
    assert!(rt.state.cashflow.schedule_form.is_some());
    rt.update(|s, tx| s.cancel_schedule_form(tx));
    assert_eq!(rt.state.route, Route::Pay);
    assert_eq!(rt.state.pay.person, Some(alex_pid));

    // Open again from Pay and Save -> lands on Schedules with Alex saved.
    rt.update(move |s, tx| {
        s.open_schedule_from_pay(alex_pid, tx);
        assert!(s.submit_schedule_form(tx));
    });
    assert_eq!(rt.state.route, Route::CashFlow);
    assert_eq!(rt.state.cashflow.view, View::Schedules);
    assert_eq!(rt.state.data.income_schedules.len(), 1);
    let alex_sid = rt.state.data.income_schedules[0].id;

    // Add Sam starting Nov 30 (Last day).
    let sam_sid = rt.state.data.create_income_schedule(sam(day(2026, 11, 30), None), today, false, false).0;

    // Move Alex's Dec 18 payment across Dec 31 to Jan 2, 2027 -> moved_out_of reports it in Dec!
    rt.update(move |s, tx| {
        s.cashflow.schedules_month = Some(day(2026, 12, 1));
        s.open_change_payment(alex_sid, day(2026, 12, 18), tx);
        if let Some(f) = &mut s.cashflow.change_payment {
            f.date = crate::ui::DateDraft::new(day(2027, 1, 2));
        }
        assert!(s.submit_change_payment(tx));
    });
    let moved = rt.state.data.moved_out_of(today, day(2026, 12, 1), day(2026, 12, 31));
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].moved_to, day(2027, 1, 2));
    assert!(rt.state.cashflow.schedules_undo.as_ref().and_then(|u| u.moved_to) == Some(day(2027, 1, 2)));
    // Undo puts it back.
    rt.update(|s, _| s.undo_schedule_exception());
    assert!(rt.state.data.moved_out_of(today, day(2026, 12, 1), day(2026, 12, 31)).is_empty());

    // Skip Sam's Dec 31 payment, then edit Sam from Last day -> 30th (window 107).
    rt.update(move |s, tx| {
        s.toggle_skip_occurrence(sam_sid, day(2026, 12, 31), true);
        s.open_edit_schedule(sam_sid, tx);
        if let Some(f) = &mut s.cashflow.schedule_form {
            f.last_day = false;
        }
        assert!(!s.submit_schedule_form(tx));
    });
    assert!(rt.state.cashflow.schedule_orphans.is_some());
    // Confirm drops the unmatched skip cleanly.
    rt.update(|s, tx| s.confirm_schedule_orphans(tx));
    assert_eq!(rt.state.data.income_schedule(sam_sid).unwrap().exceptions.len(), 0);

    // Delete Sam's schedule (window 108): keeps all 35 receipts intact.
    rt.update(move |s, _| {
        s.cashflow.schedule_delete = Some(sam_sid);
        s.confirm_delete_schedule();
    });
    assert!(rt.state.data.income_schedule(sam_sid).is_none());
    assert_eq!(rt.state.data.receipts.len(), 35);
}

/// Midnight roll during confirmations never back-fills or rewinds `processed_through`, and
/// two coincident schedules with the same source hold the second slot for review.
#[test]
fn midnight_roll_and_coincident_schedules_never_duplicate_or_backfill() {
    let today = day(2026, 11, 20);
    // 1. Midnight roll while window 96 (today duplicate confirm) is open refuses backfill.
    let mut d = household();
    d.add_receipt(ReceiptInput { date: today, amount: Money::from_cents(268_667), source: "Alex".into(), note: String::new() });
    let mut rt = runtime(App::scene(d, Route::CashFlow));
    rt.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        let id = s.data.pay.people[0].id;
        s.open_new_schedule_from_pay(id, tx);
        assert!(!s.submit_schedule_form(tx));
        assert!(s.cashflow.schedule_today_dup.is_some());
        s.today = day(2026, 11, 21);
        s.confirm_today_duplicate(true, tx);
    });
    assert!(rt.state.data.income_schedules.is_empty(), "must not backfill yesterday");
    assert_eq!(
        rt.state.cashflow.schedule_form.as_ref().and_then(|f| f.first_date.error.as_deref()),
        Some("Choose today or later.")
    );

    // 2. Coincident schedules on the same day with same source hold the 2nd in pending_matches.
    let mut d2 = Data::new_file();
    let s1 = d2.add_income_schedule(alex(day(2026, 12, 4), None));
    let s2 = d2.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: Money::from_units(500),
        cadence: Cadence::Monthly { last_day: false },
        first_date: day(2026, 12, 4),
        end_date: None, pay_link: None,
    });
    let out = d2.process_due_schedules(day(2026, 12, 4));
    assert_eq!(out.recorded.len(), 1);
    assert_eq!(out.new_pending, 1);
    assert_eq!(d2.income_schedule(s1).unwrap().pending_matches.len(), 0);
    assert_eq!(d2.income_schedule(s2).unwrap().pending_matches.len(), 1);
    // Resolving pending with RecordBoth adds the 2nd marked receipt cleanly.
    let r2 = d2.resolve_pending_match(s2, day(2026, 12, 4), crate::model::schedules_due::PendingResolution::RecordBoth, day(2026, 12, 4));
    assert!(r2.is_some());
    assert_eq!(d2.receipts.len(), 2);
}

/// Council Round 1 UI & lifecycle regressions: unfocused deferral, busy-retry, stopping on
/// today, resuming ended rules, orphan confirm across midnight, consumed-early phase change,
/// Show more reachability, return-flag cleanup, and instant delete of last reviewed receipt.
#[test]
fn round1_ui_focus_busy_edit_and_instant_regressions() {
    // 1. Unfocused window defers due recording until Focused(true).
    let mut d = household();
    d.add_income_schedule(alex(day(2026, 11, 21), None));
    let mut rt = boxed_runtime(App::new(d, None, day(2026, 11, 20)));
    rt.update(|s, tx| {
        crate::activity::window_event(s, &rune::WindowEvent::Focused(false), tx);
        s.roll_date(day(2026, 11, 21));
    });
    assert_eq!(rt.state.data.receipts.len(), 34, "must not record while unfocused");
    assert!(rt.state.due_check_pending);
    rt.update(|s, tx| {
        crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx);
    });
    assert_eq!(rt.state.data.receipts.len(), 35, "records once focus returns");
    assert!(!rt.state.due_check_pending);

    // 2. Day roll blocked by Busy::Securing retries automatically on poll once Busy clears.
    let mut d_busy = household();
    d_busy.add_income_schedule(alex(day(2026, 11, 21), None));
    let mut rt_busy = boxed_runtime(App::new(d_busy, None, day(2026, 11, 20)));
    rt_busy.update(|s, _| {
        s.books.busy = Some(crate::books::Busy::Securing("Home".into()));
        s.roll_date(day(2026, 11, 21));
    });
    assert_eq!(rt_busy.state.data.receipts.len(), 34);
    assert!(rt_busy.state.due_check_pending);
    rt_busy.update(|s, _| {
        s.books.busy = None;
        s.poll();
    });
    assert_eq!(rt_busy.state.data.receipts.len(), 35, "pending due check retries when busy clears");

    // 3. Stopping an active schedule on today (earlier than Next date) is valid and previews cleanly.
    let mut d_stop = household();
    let (sid_stop, _) = d_stop.create_income_schedule(alex(day(2026, 11, 20), None), day(2026, 11, 20), false, false);
    let mut rt_stop = boxed_runtime(App::scene(d_stop, Route::CashFlow));
    rt_stop.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(sid_stop, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.has_end = true;
            f.end_date = crate::ui::DateDraft::new(day(2026, 11, 20));
        }
    });
    frames(&mut rt_stop, 2);
    assert!(shows_text(&rt_stop.accessibility_json(), "No more payments. Recorded income will stay in Income."));
    rt_stop.update(|s, tx| assert!(s.submit_schedule_form(tx)));
    assert_eq!(rt_stop.state.data.income_schedule(sid_stop).unwrap().end_date, Some(day(2026, 11, 20)));

    // 4. Resuming an ended schedule without a future Next date is refused in the form.
    rt_stop.update(|s, tx| {
        s.today = day(2026, 12, 1);
        s.open_edit_schedule(sid_stop, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.has_end = false;
        }
        assert!(!s.submit_schedule_form(tx));
        assert_eq!(
            s.cashflow.schedule_form.as_ref().and_then(|f| f.first_date.error.as_deref()),
            Some("Choose a date after today.")
        );
    });

    // 5. Orphan confirmation (107) held across midnight refuses backfill.
    let mut d_mid = household();
    let sid_mid = d_mid.add_income_schedule(alex(day(2026, 12, 4), None));
    d_mid.set_occurrence_skipped(sid_mid, day(2026, 12, 18), true);
    let mut rt_mid = boxed_runtime(App::new(d_mid, None, day(2026, 12, 1)));
    rt_mid.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(sid_mid, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.first_date = crate::ui::DateDraft::new(day(2026, 12, 2));
        }
        assert!(!s.submit_schedule_form(tx));
        assert!(s.cashflow.schedule_orphans.is_some());
        s.today = day(2026, 12, 3);
        s.confirm_schedule_orphans(tx);
    });
    assert_eq!(rt_mid.state.data.income_schedule(sid_mid).unwrap().first_date, day(2026, 12, 4));
    assert_eq!(
        rt_mid.state.cashflow.schedule_form.as_ref().and_then(|f| f.first_date.error.as_deref()),
        Some("Choose a date after today.")
    );

    // 6. Phase change onto an already-paid-early date is refused.
    let mut d_early = household();
    let (sid_early, _) = d_early.create_income_schedule(alex(day(2026, 11, 20), None), day(2026, 11, 20), false, false);
    d_early.set_occurrence_exception(sid_early, day(2026, 12, 4), Some(day(2026, 11, 27)), None, String::new(), false);
    d_early.process_due_schedules(day(2026, 11, 27));
    let mut rt_early = boxed_runtime(App::new(d_early, None, day(2026, 11, 28)));
    rt_early.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(sid_early, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.kind = crate::model::schedules::CadenceKind::Weekly;
            f.first_date = crate::ui::DateDraft::new(day(2026, 12, 4));
        }
        assert!(!s.submit_schedule_form(tx));
        assert!(
            s.cashflow
                .schedule_form
                .as_ref()
                .and_then(|f| f.first_date.error.as_deref())
                .is_some_and(|e| e.contains("already recorded"))
        );
    });

    // 7. Distant first payment (Jan 1, 2028 on Nov 20, 2026) shows `Show more` in All dates.
    let mut d_far = household();
    d_far.add_income_schedule(alex(day(2028, 1, 1), None));
    let mut rt_far = boxed_runtime(App::scene(d_far, Route::CashFlow));
    rt_far.update(|s, _| s.cashflow.view = View::Schedules);
    frames(&mut rt_far, 2);
    assert!(rt_far.find("cashflow/upcoming/show-more").is_some(), "Show more must reach distant first payment");

    // 8. Deleting the last reviewed receipt lands instantly (`unlanded == 0`).
    let mut d_rev = household();
    let (_, out_rev) = d_rev.create_income_schedule(alex(day(2026, 11, 20), None), day(2026, 11, 20), false, false);
    let rid_rev = out_rev.recorded[0];
    let mut app_rev = App::scene(d_rev, Route::CashFlow);
    app_rev.record_due_outcome(&[rid_rev], false, Vec::new());
    let mut rt_rev = boxed_runtime(app_rev);
    frames(&mut rt_rev, 2);
    rt_rev.update(|s, tx| {
        s.open_recorded_review(tx);
        s.land_switch(tx);
    });
    frames(&mut rt_rev, 2);
    rt_rev.update(|s, _| s.cashflow.delete = Some(rid_rev));
    frames(&mut rt_rev, 2);
    rt_rev.click("cashflow/delete-receipt/confirm");
    frames(&mut rt_rev, 2);
    assert!(rt_rev.state.cashflow.review_batch.is_none());
    assert_eq!(rt_rev.state.unlanded, 0, "closing review batch via delete must land instantly");
}

/// Council Round 2 UI regressions: midnight orphan confirm preserves numeric 31st anchor,
/// clamped edit catches duplicate Jan 31 schedule, duplicate IDs render safely without strict-key
/// panic, Show all dates lands instantly, and Review -> By month clears prior Income drill.
#[test]
fn round2_midnight_anchor_duplicate_ids_drill_and_instant_regressions() {
    // 1. Numeric monthly Jan 31 with Mar 31 & Apr 30 skips: open Edit Feb 27, set end Mar 31
    //    (orphaning Apr 30), roll across Feb 28 posting to Mar 1, confirm -> anchor stays 31st
    //    and Mar 31 skip is preserved (zero Mar 28 payment!).
    let mut d = Data::new_file();
    let sid = d.add_income_schedule(ScheduleInput {
        source: "Rent".into(),
        amount: Money::from_units(1000),
        cadence: Cadence::Monthly { last_day: false },
        first_date: day(2027, 1, 31),
        end_date: None, pay_link: None,
    });
    d.process_due_schedules(day(2027, 1, 31));
    d.set_occurrence_skipped(sid, day(2027, 3, 31), true);
    d.set_occurrence_skipped(sid, day(2027, 4, 30), true);
    let mut rt = runtime(App::new(d, None, day(2027, 2, 27)));
    rt.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(sid, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.has_end = true;
            f.end_date = crate::ui::DateDraft::new(day(2027, 3, 31));
        }
        assert!(!s.submit_schedule_form(tx));
        assert_eq!(s.cashflow.schedule_orphans.as_ref().unwrap().orphaned.len(), 1);
        // Roll past Feb 28 -> Feb 28 posts.
        s.roll_date(day(2027, 3, 1));
        assert_eq!(s.data.receipts.len(), 2);
        s.confirm_schedule_orphans(tx);
    });
    let saved_sc = rt.state.data.income_schedule(sid).unwrap();
    assert_eq!(saved_sc.first_date, day(2027, 1, 31), "anchor must stay Jan 31, never Feb 28");
    assert!(saved_sc.exception(day(2027, 3, 31)).is_some_and(|e| e.skipped), "Mar 31 skip must survive");
    rt.update(|s, _| { s.roll_date(day(2027, 3, 31)); });
    assert_eq!(rt.state.data.receipts.len(), 2, "no unintended Mar 28 or Mar 31 receipt");

    // 2. Clamped Feb 28 edit of Jan 31 monthly schedule catches duplicate Jan 31 schedule.
    let mut d2 = Data::new_file();
    let s_a = d2.add_income_schedule(ScheduleInput {
        source: "Bonus".into(),
        amount: Money::from_units(100),
        cadence: Cadence::Monthly { last_day: false },
        first_date: day(2027, 1, 31),
        end_date: None, pay_link: None,
    });
    let s_b = d2.add_income_schedule(ScheduleInput {
        source: "Bonus".into(),
        amount: Money::from_units(200),
        cadence: Cadence::Monthly { last_day: false },
        first_date: day(2027, 1, 31),
        end_date: None, pay_link: None,
    });
    d2.process_due_schedules(day(2027, 1, 31));
    let mut rt2 = runtime(App::new(d2, None, day(2027, 2, 1)));
    rt2.update(|s, tx| {
        s.open_edit_schedule(s_a, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.amount.set_text("200");
        }
        assert!(!s.submit_schedule_form(tx));
        assert_eq!(s.cashflow.schedule_form.as_ref().and_then(|f| f.duplicate_id), Some(s_b));
    });

    // 3. Duplicate schedule IDs render Schedules without panicking under strict keys.
    let mut d3 = household();
    let dup_id = crate::model::IncomeScheduleId(99);
    for src in ["Alex", "Sam"] {
        d3.income_schedules.push(crate::model::schedules::IncomeSchedule {
            id: dup_id,
            source: src.into(),
            amount: Money::from_units(500),
            cadence: Cadence::Monthly { last_day: false },
            first_date: day(2026, 12, 1),
            end_date: None,
            processed_through: None,
            exceptions: Vec::new(),
            consumed_early: Vec::new(),
            pending_matches: Vec::new(), pay_link: None,
        });
    }
    let mut rt3 = runtime(App::scene(d3, Route::CashFlow));
    rt3.update(|s, _| s.cashflow.view = View::Schedules);
    frames(&mut rt3, 2);
    assert!(rt3.duplicate_keys().is_empty(), "duplicate IDs must not produce duplicate UI keys");

    // 4. Show all dates in empty drilled month lands instantly (`unlanded == 0`).
    let mut d4 = household();
    d4.add_income_schedule(alex(day(2026, 12, 4), Some(day(2026, 12, 4))));
    let mut rt4 = runtime(App::scene(d4, Route::CashFlow));
    rt4.update(|s, tx| {
        s.cashflow.view = View::Next12Months;
        s.drill_schedules_month(day(2027, 2, 1), tx);
        s.land_switch(tx);
    });
    frames(&mut rt4, 2);
    rt4.click("cashflow/upcoming/show-all-dates");
    frames(&mut rt4, 2);
    assert!(rt4.state.cashflow.schedules_drill.is_none());
    assert_eq!(rt4.state.unlanded, 0, "Show all dates must land instant switch");

    // 5. Switching from Review income (opened over a monthly Income drill) to By month clears drill.
    let mut d5 = household();
    let (_, out5) = d5.create_income_schedule(alex(day(2026, 11, 20), None), day(2026, 11, 20), false, false);
    let mut app5 = App::scene(d5, Route::CashFlow);
    app5.record_due_outcome(&out5.recorded, false, Vec::new());
    let mut rt5 = runtime(app5);
    rt5.update(|s, tx| {
        s.cashflow.view = View::Income;
        s.cashflow.drill = Some(crate::cashflow::IncomeDrill {
            span: crate::model::expenses::Period { from: day(2026, 10, 1), to: day(2026, 10, 31) },
            period: None,
            source: None,
        });
        s.open_recorded_review(tx);
        s.set_cashflow_view(View::Months);
    });
    assert!(rt5.state.cashflow.drill.is_none(), "drill must not leak into By month after review");
}

/// Council Round 3 UI regressions: clamped numeric monthly anchor label, stale source filter
/// pruning on rename, Edit End-date seeding, invalid past End-date hiding preview, instant
/// drill-clear via Payment month & Choose month, and payday edit duplicate detection in form.
#[test]
fn round3_ui_anchor_filter_preview_drill_and_payday_edit_regressions() {
    // 1. Astra R3 #1 in form: editing weekly $1 -> $2 on payday catches weekly $2 starting Dec 11.
    let mut d1 = Data::new_file();
    let (s1, _) = d1.create_income_schedule(
        ScheduleInput { source: "Alex".into(), amount: Money::from_units(1), cadence: Cadence::Weekly, first_date: day(2026, 12, 4), end_date: None , pay_link: None},
        day(2026, 12, 4), false, false,
    );
    let s2 = d1.add_income_schedule(ScheduleInput {
        source: "Alex".into(), amount: Money::from_units(2), cadence: Cadence::Weekly, first_date: day(2026, 12, 11), end_date: None, pay_link: None,
    });
    let mut rt1 = runtime(App::new(d1, None, day(2026, 12, 4)));
    rt1.update(|s, tx| {
        s.open_edit_schedule(s1, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.amount.set_text("2");
        }
        assert!(!s.submit_schedule_form(tx));
        assert_eq!(s.cashflow.schedule_form.as_ref().and_then(|f| f.duplicate_id), Some(s2));
    });

    // 2. Astra R3 #5: Editing numeric Jan 31 monthly in Feb shows "31st" (not "28th") in Day of month.
    let mut d2 = Data::new_file();
    let s_jan31 = d2.add_income_schedule(ScheduleInput {
        source: "Rent".into(),
        amount: Money::from_units(1000),
        cadence: Cadence::Monthly { last_day: false },
        first_date: day(2027, 1, 31),
        end_date: None, pay_link: None,
    });
    d2.process_due_schedules(day(2027, 1, 31));
    let mut rt2 = runtime(App::new(d2, None, day(2027, 2, 10)));
    rt2.update(|s, tx| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(s_jan31, tx);
    });
    frames(&mut rt2, 2);
    assert!(shows_text(&rt2.accessibility_json(), "31st"), "clamped Feb 28 edit must display 31st anchor");

    // 3. Astra R3 #6: Renaming a filtered schedule clears the stale source filter.
    let mut d3 = household();
    let s_alex = d3.add_income_schedule(alex(day(2026, 12, 4), None));
    let mut rt3 = runtime(App::scene(d3, Route::CashFlow));
    rt3.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.cashflow.schedules_source = Some(crate::model::payees::key("Alex"));
        s.open_edit_schedule(s_alex, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.source = crate::ui::TextDraft::new("Alexander");
        }
        assert!(s.submit_schedule_form(tx));
    });
    assert!(rt3.state.cashflow.schedules_source.is_none(), "stale source filter must clear after rename");

    // 4. Neon R3 #4: Invalid past End date on Edit hides the preview inset.
    let mut d4 = household();
    let s_end = d4.add_income_schedule(alex(day(2026, 11, 20), None));
    d4.process_due_schedules(day(2026, 11, 20));
    let mut rt4 = runtime(App::new(d4, None, day(2026, 11, 25)));
    rt4.update(|s, tx| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(s_end, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.has_end = true;
            f.end_date = crate::ui::DateDraft::new(day(2026, 11, 22));
        }
    });
    frames(&mut rt4, 2);
    assert!(rt4.find("cashflow/schedule/preview").is_none(), "invalid past end date must hide preview inset");

    // 5. Neon R3 #3: Clearing schedules_drill via Choose month lands instantly (`unlanded == 0`).
    let mut d5 = household();
    d5.add_income_schedule(alex(day(2026, 12, 4), None));
    let mut rt5 = runtime(App::scene(d5, Route::CashFlow));
    rt5.update(|s, tx| {
        s.cashflow.view = View::Next12Months;
        s.drill_schedules_month(day(2026, 12, 1), tx);
        s.land_switch(tx);
    });
    frames(&mut rt5, 2);
    rt5.update(|s, _| s.open_choose_month());
    frames(&mut rt5, 2);
    rt5.click("cashflow/schedules/choose-month/submit");
    frames(&mut rt5, 2);
    assert!(rt5.state.cashflow.schedules_drill.is_none());
    assert_eq!(rt5.state.unlanded, 0, "clearing schedules_drill via Choose month must land instantly");
}

/// Council Round 4 UI regressions: deferred due amount override & early move guarded on
/// phase/end edits, drill return prunes stale prev_source, malformed twice-monthly first=255
/// does not panic on Edit, and duplicate-ID Dismiss keeps malformed schedule alert visible.
#[test]
fn round4_ui_deferred_due_drill_source_twice_overflow_and_dismiss_regressions() {
    // 1. Astra R4 #2 / Neon R4 #3 / Opus R4 #1: Deferred due amount override blocked on phase change,
    //    and deferred due early move blocked on end-date change, while deferred skip still allowed.
    let mut d1 = Data::new_file();
    let s1 = d1.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: Money::from_units(1000),
        cadence: Cadence::Weekly,
        first_date: day(2026, 12, 4),
        end_date: None, pay_link: None,
    });
    d1.set_occurrence_exception(s1, day(2026, 12, 4), None, Some(Money::from_units(100)), String::new(), false);
    let mut rt1 = runtime(App::new(d1, None, day(2026, 12, 4)));
    rt1.update(|s, tx| {
        s.due_check_pending = true;
        s.open_edit_schedule(s1, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.first_date = crate::ui::DateDraft::new(day(2026, 12, 19));
        }
        assert!(!s.submit_schedule_form(tx));
        assert!(s.cashflow.schedule_form.as_ref().and_then(|f| f.first_date.error.as_deref()).is_some_and(|e| e.contains("pending payments")));
    });

    // Deferred early move + end-date edit blocked.
    let mut d1b = Data::new_file();
    let s1b = d1b.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: Money::from_units(1000),
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None, pay_link: None,
    });
    d1b.process_due_schedules(day(2026, 12, 4));
    d1b.set_occurrence_exception(s1b, day(2026, 12, 18), Some(day(2026, 12, 15)), None, String::new(), false);
    let mut rt1b = runtime(App::new(d1b, None, day(2026, 12, 16)));
    rt1b.update(|s, tx| {
        s.due_check_pending = true;
        s.open_edit_schedule(s1b, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.has_end = true;
            f.end_date = crate::ui::DateDraft::new(day(2026, 12, 16));
        }
        assert!(!s.submit_schedule_form(tx));
        assert!(s.cashflow.schedule_form.as_ref().and_then(|f| f.end_date.error.as_deref()).is_some_and(|e| e.contains("pending payments")));
    });

    // 2. Astra R4 #8: Returning from a drill after renaming filtered source prunes prev_source.
    let mut d2 = household();
    let s_alex = d2.add_income_schedule(alex(day(2026, 12, 4), None));
    let mut rt2 = runtime(App::scene(d2, Route::CashFlow));
    rt2.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.cashflow.schedules_source = Some(crate::model::payees::key("Alex"));
        s.drill_schedules_month(day(2026, 12, 1), tx);
        s.open_edit_schedule(s_alex, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.source = crate::ui::TextDraft::new("Alexander");
        }
        assert!(s.submit_schedule_form(tx));
        s.return_to_ahead(tx);
    });
    assert!(rt2.state.cashflow.schedules_source.is_none(), "drill prev_source must be pruned after rename");

    // 3. Astra R4 #10: Malformed TwiceAMonth { first: 255 } does not panic when rendering Edit schedule.
    let mut d3 = Data::new_file();
    let s3 = d3.add_income_schedule(ScheduleInput {
        source: "Bad".into(),
        amount: Money::from_units(100),
        cadence: Cadence::TwiceAMonth { first: 255, second: crate::model::schedules::SecondDay::LastDay },
        first_date: day(2026, 12, 15),
        end_date: None, pay_link: None,
    });
    let mut rt3 = runtime(App::scene(d3, Route::CashFlow));
    rt3.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(s3, tx);
    });
    frames(&mut rt3, 2);
    assert!(rt3.state.cashflow.schedule_form.is_some());

    // 4. Opus R4 #3: Dismissing a duplicate-ID alert preserves a separate malformed-schedule alert.
    let mut d4 = Data::new_file();
    let dup_id = crate::model::IncomeScheduleId(88);
    let bad_id = crate::model::IncomeScheduleId(89);
    for src in ["DupA", "DupB"] {
        d4.income_schedules.push(crate::model::schedules::IncomeSchedule {
            id: dup_id, source: src.into(), amount: Money::from_units(100),
            cadence: Cadence::Monthly { last_day: false }, first_date: day(2026, 12, 1),
            end_date: None, processed_through: None, exceptions: Vec::new(),
            consumed_early: Vec::new(), pending_matches: Vec::new(), pay_link: None,
        });
    }
    d4.income_schedules.push(crate::model::schedules::IncomeSchedule {
        id: bad_id, source: "Broken".into(), amount: Money::ZERO,
        cadence: Cadence::Monthly { last_day: false }, first_date: day(2026, 12, 1),
        end_date: None, processed_through: None, exceptions: Vec::new(),
        consumed_early: Vec::new(), pending_matches: Vec::new(), pay_link: None,
    });
    let mut app4 = App::scene(d4, Route::CashFlow);
    app4.record_due_outcome(&[], false, vec![(dup_id, "DupA".into()), (dup_id, "DupB".into()), (bad_id, "Broken".into())]);
    let mut rt4 = runtime(app4);
    frames(&mut rt4, 2);
    rt4.click("cashflow/invalid-schedule/dismiss");
    frames(&mut rt4, 2);
    let remaining = rt4.state.cashflow.recorded_notice.as_ref().unwrap().live_invalid(&rt4.state.data);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].0, bad_id);
}

/// Council Round 5 UI regressions: note-only edit keeps explicit amount override,
/// dismiss_recorded_notice preserves concurrent pending/invalid alerts, deferred delete
/// refused, Return on schedule date segment submits, and negative spending history keeps
/// refund explanation on trial.
#[test]
fn round5_ui_note_override_dismiss_scope_deferred_delete_return_and_refund_trial() {
    // 1. Astra R5 #3: Note-only edit in Change one payment keeps explicit $900 override after regular matches it briefly.
    let mut d1 = Data::new_file();
    let s1 = d1.add_income_schedule(ScheduleInput {
        source: "Alex".into(), amount: Money::from_units(1000), cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4), end_date: None, pay_link: None,
    });
    d1.set_occurrence_exception(s1, day(2026, 12, 18), None, Some(Money::from_units(900)), String::new(), false);
    let (u1a, _) = d1.income_schedule(s1).unwrap().preview_edit(day(2026, 11, 20), &ScheduleInput {
        source: "Alex".into(), amount: Money::from_units(900), cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4), end_date: None, pay_link: None,
    });
    d1.apply_schedule_edit(u1a);
    let mut rt1 = runtime(App::scene(d1, Route::CashFlow));
    rt1.update(|s, tx| {
        s.open_change_payment(s1, day(2026, 12, 18), tx);
        if let Some(f) = s.cashflow.change_payment.as_mut() {
            f.note = crate::ui::TextDraft::new("Holiday adjustment");
        }
        assert!(s.submit_change_payment(tx));
        let (u1b, _) = s.data.income_schedule(s1).unwrap().preview_edit(day(2026, 11, 20), &ScheduleInput {
            source: "Alex".into(), amount: Money::from_units(1200), cadence: Cadence::EveryTwoWeeks,
            first_date: day(2026, 12, 4), end_date: None, pay_link: None,
        });
        s.data.apply_schedule_edit(u1b);
    });
    assert_eq!(rt1.state.data.income_schedule(s1).unwrap().exception(day(2026, 12, 18)).unwrap().amount, Some(Money::from_units(900)));

    // 2. Astra R5 #6 & Neon R5 #2: Dismissing recorded strip preserves concurrent invalid-schedule & pending notices.
    let mut d2 = Data::new_file();
    let (_, out2) = d2.create_income_schedule(alex(day(2026, 11, 20), None), day(2026, 11, 20), false, false);
    let bad_id = crate::model::IncomeScheduleId(95);
    d2.income_schedules.push(crate::model::schedules::IncomeSchedule {
        id: bad_id, source: "Broken".into(), amount: Money::ZERO,
        cadence: Cadence::Monthly { last_day: false }, first_date: day(2026, 12, 1),
        end_date: None, processed_through: None, exceptions: Vec::new(),
        consumed_early: Vec::new(), pending_matches: Vec::new(), pay_link: None,
    });
    let mut app2 = App::scene(d2, Route::CashFlow);
    app2.record_due_outcome(&out2.recorded, true, vec![(bad_id, "Broken".into())]);
    let mut rt2 = runtime(app2);
    frames(&mut rt2, 2);
    rt2.click("cashflow/recorded/dismiss");
    frames(&mut rt2, 2);
    let notice = rt2.state.cashflow.recorded_notice.as_ref().expect("concurrent invalid alert must remain");
    assert!(notice.ids.is_empty());
    assert_eq!(notice.live_invalid(&rt2.state.data).len(), 1);

    // 3. Astra R5 #4a: Deleting a schedule due today while deferred under due_check_pending is refused.
    let mut d3 = Data::new_file();
    let s3 = d3.add_income_schedule(alex(day(2026, 11, 20), None));
    let mut rt3 = runtime(App::new(d3, None, day(2026, 11, 20)));
    rt3.update(|s, _| {
        s.due_check_pending = true;
        s.cashflow.schedule_delete = Some(s3);
        s.confirm_delete_schedule();
    });
    assert!(rt3.state.data.income_schedule(s3).is_some(), "deferred due schedule must not be deleted");

    // 4. Astra R5 #7: Return inside schedule first-date segment submits the form.
    let mut rt4 = runtime(App::scene(household(), Route::CashFlow));
    rt4.update(|s, tx| {
        s.cashflow.view = View::Schedules;
        s.open_new_schedule(tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.source = crate::ui::TextDraft::new("Consulting");
            f.amount.set_text("1500");
            f.first_date = crate::ui::DateDraft::new(day(2026, 12, 10));
        }
    });
    frames(&mut rt4, 2);
    rt4.click("cashflow/schedule/first-date-day");
    frames(&mut rt4, 2);
    rt4.key(rune::Key::Enter.into());
    frames(&mut rt4, 30);
    assert_eq!(rt4.state.data.income_schedules.len(), 1, "Return in first-date segment must submit schedule");
    assert!(rt4.state.cashflow.schedule_form.is_none(), "blur after Return submit must NOT recreate schedule_form");

    // 4b. Astra/Neon R6 #1: Return in Change one payment Date segment submits and never leaks change_payment draft.
    let sid4 = rt4.state.data.income_schedules[0].id;
    rt4.update(|s, tx| {
        s.open_change_payment(sid4, day(2026, 12, 10), tx);
        if let Some(f) = s.cashflow.change_payment.as_mut() {
            f.note = crate::ui::TextDraft::new("Moved");
        }
    });
    frames(&mut rt4, 2);
    rt4.click("cashflow/payment/date-day");
    frames(&mut rt4, 2);
    rt4.key(rune::Key::Enter.into());
    frames(&mut rt4, 30);
    assert!(rt4.state.cashflow.change_payment.is_none(), "blur after Return submit must NOT leak change_payment");
    assert!(!crate::menu::dialog_open(&rt4.state));
}

#[test]
fn round6_to_9_ui_deferred_gone_rollback_collision_and_moved_scroll_regressions() {
    // 4c. Astra R6 #3: Deferred due payment refuses retroactive source/amount edits too.
    let mut d_def = Data::new_file();
    let s_def = d_def.add_income_schedule(alex(day(2026, 12, 4), None));
    let mut rt_def = boxed_runtime(App::new(d_def, None, day(2026, 12, 5)));
    rt_def.update(|s, tx| {
        s.due_check_pending = true;
        s.open_edit_schedule(s_def, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.source = crate::ui::TextDraft::new("New job");
            f.amount.set_text("5");
        }
        assert!(!s.submit_schedule_form(tx), "must block source/amount edits while due payment is deferred");
    });

    // 4d. Astra R6 #5 & R7 #1: Missing-entry pending review offers Skip once to advance to next pending match,
    //     and Record payment records in one click.
    let mut d_gone = Data::new_file();
    let rid_gone = d_gone.add_receipt(ReceiptInput { date: day(2026, 12, 4), amount: Money::from_units(100), source: "Alex".into(), note: String::new() });
    d_gone.add_receipt(ReceiptInput { date: day(2026, 12, 18), amount: Money::from_units(100), source: "Alex".into(), note: String::new() });
    d_gone.add_income_schedule(ScheduleInput { source: "Alex".into(), amount: Money::from_units(100), cadence: Cadence::EveryTwoWeeks, first_date: day(2026, 12, 4), end_date: None , pay_link: None});
    d_gone.process_due_schedules(day(2026, 12, 18));
    d_gone.delete_receipt(rid_gone);
    let mut rt_gone = boxed_runtime(App::new(d_gone, None, day(2026, 12, 18)));
    rt_gone.update(|s, _| s.open_pending_match_review());
    frames(&mut rt_gone, 2);
    assert!(rt_gone.state.cashflow.pending_review.as_ref().unwrap().gone_confirm);
    assert!(shows_text(&rt_gone.accessibility_json(), "The earlier entry is gone. Record this payment?"));
    // Skip once skips Dec 4 without recording and advances straight to Dec 18.
    rt_gone.click("cashflow/schedule/pending-gone/skip");
    frames(&mut rt_gone, 2);
    assert_eq!(rt_gone.state.data.receipts.len(), 1, "Skip once must not record Dec 4");
    assert_eq!(rt_gone.state.cashflow.pending_review.as_ref().unwrap().nominal, day(2026, 12, 18));

    // Also verify one-click Record payment on pending-gone.
    let mut d_rec = Data::new_file();
    let rid_rec = d_rec.add_receipt(ReceiptInput { date: day(2026, 12, 4), amount: Money::from_units(100), source: "Alex".into(), note: String::new() });
    d_rec.add_income_schedule(ScheduleInput { source: "Alex".into(), amount: Money::from_units(100), cadence: Cadence::Monthly { last_day: false }, first_date: day(2026, 12, 4), end_date: None , pay_link: None});
    d_rec.process_due_schedules(day(2026, 12, 4));
    d_rec.delete_receipt(rid_rec);
    let mut rt_rec = boxed_runtime(App::new(d_rec, None, day(2026, 12, 4)));
    rt_rec.update(|s, _| s.open_pending_match_review());
    frames(&mut rt_rec, 2);
    rt_rec.click("cashflow/schedule/pending-gone/confirm");
    frames(&mut rt_rec, 2);
    assert_eq!(rt_rec.state.data.receipts.len(), 1);
    assert!(rt_rec.state.cashflow.pending_review.is_none());

    // 4e. Astra R8 #3: Clock rollback refuses `Use schedule` behind processed_through and refuses
    //     editing a prior-phase delayed payment back onto <= nominal (which would invalidate schedule).
    let mut d_rb1 = Data::new_file();
    let s_rb1 = d_rb1.add_income_schedule(alex(day(2026, 12, 4), None));
    d_rb1.set_occurrence_exception(s_rb1, day(2026, 12, 4), Some(day(2026, 12, 22)), None, String::new(), false);
    d_rb1.process_due_schedules(day(2026, 12, 18));
    let mut rt_rb1 = boxed_runtime(App::new(d_rb1, None, day(2026, 12, 3)));
    rt_rb1.update(|s, tx| {
        s.open_change_payment(s_rb1, day(2026, 12, 4), tx);
        s.reset_change_payment_draft();
        assert_eq!(s.cashflow.change_payment.as_ref().unwrap().date.date(), Some(day(2026, 12, 22)), "Use schedule must be ignored when nominal <= processed_through");
        if let Some(f) = s.cashflow.change_payment.as_mut() {
            f.date = crate::ui::DateDraft::new(day(2026, 12, 4));
        }
        assert!(!s.submit_change_payment(tx), "must refuse resetting onto nominal <= processed_through after rollback");
    });

    let mut d_rb2 = Data::new_file();
    let s_rb2 = d_rb2.add_income_schedule(alex(day(2026, 12, 4), None));
    d_rb2.set_occurrence_exception(s_rb2, day(2026, 12, 4), Some(day(2026, 12, 10)), None, String::new(), false);
    let (u_rb2, _) = d_rb2.income_schedule(s_rb2).unwrap().preview_edit(day(2026, 12, 5), &alex(day(2026, 12, 19), None));
    d_rb2.apply_schedule_edit(u_rb2);
    let mut rt_rb2 = boxed_runtime(App::new(d_rb2, None, day(2026, 12, 3)));
    rt_rb2.update(|s, tx| {
        s.open_change_payment(s_rb2, day(2026, 12, 4), tx);
        if let Some(f) = s.cashflow.change_payment.as_mut() {
            f.date = crate::ui::DateDraft::new(day(2026, 12, 4));
            f.amount.set_text("155");
        }
        assert!(!s.submit_change_payment(tx), "must refuse editing prior-phase delayed payment to <= nominal");
        assert!(s.data.income_schedule(s_rb2).unwrap().is_valid());
    });

    // 4f. Astra R9 #2: Collision-dropped moved skip says "already has a payment on Dec 11", never "no longer include Dec 11".
    let mut d_col = Data::new_file();
    let s_col = d_col.add_income_schedule(alex(day(2026, 12, 4), None));
    d_col.set_occurrence_exception(s_col, day(2026, 12, 4), Some(day(2026, 12, 11)), None, String::new(), true);
    let mut rt_col = boxed_runtime(App::new(d_col, None, day(2026, 12, 1)));
    rt_col.update(|s, tx| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(s_col, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.kind = crate::model::schedules::CadenceKind::Weekly;
        }
        assert!(!s.submit_schedule_form(tx));
    });
    frames(&mut rt_col, 2);
    let col_a11y = rt_col.accessibility_json();
    assert!(shows_text(&col_a11y, "already has a payment on Dec 11, 2026"), "collision skip copy must not claim Dec 11 was removed");
    assert!(!shows_text(&col_a11y, "no longer include Dec 11, 2026"));

    // 4g. Astra R9 #3 & Opus R9 #1: Moved-payment link reveals and focuses row 34 of 35 in a virtualized month.
    let mut d_mv = Data::new_file();
    let s_alex_mv = d_mv.add_income_schedule(alex(day(2026, 12, 4), None));
    d_mv.add_income_schedule(ScheduleInput {
        source: "Daily".into(), amount: Money::from_units(10), cadence: Cadence::Daily,
        first_date: day(2026, 12, 1), end_date: None, pay_link: None,
    });
    d_mv.set_occurrence_exception(s_alex_mv, day(2026, 12, 4), Some(day(2027, 1, 31)), None, String::new(), false);
    let mut rt_mv = boxed_runtime(App::scene(d_mv, Route::CashFlow));
    rt_mv.update(|s, _| {
        s.cashflow.view = View::Schedules;
        s.cashflow.schedules_month = Some(day(2026, 12, 1));
    });
    frames(&mut rt_mv, 2);
    let moved_link = format!("cashflow/upcoming/moved-{s_alex_mv}-2026-12-04");
    rt_mv.click(&moved_link);
    frames(&mut rt_mv, 6);
    let target_row = format!("cashflow/upcoming/row-{s_alex_mv}-2026-12-04");
    assert!(rt_mv.find(&target_row).is_some(), "Moved to Jan 31 must mount and reveal distant virtual row");
    assert_eq!(crate::testutil::focused_key(&rt_mv).as_deref(), Some(target_row.as_str()), "Moved to Jan 31 must focus the target row");
    assert!(
        rt_mv.scroll_offset_f64("cashflow/upcoming/scroll").is_some_and(|(_, y)| y > 500.0),
        "virtualized scroll container must advance to distant row"
    );
    assert!(shows_text(&rt_mv.accessibility_json(), "Jan 31, 2027"), "Jan 31 row must be mounted and visible");

    // Also verify `Show payment` in the Undo bar reveals and mounts the distant row.
    rt_mv.update(|s, _| {
        s.cashflow.schedules_month = Some(day(2026, 12, 1));
        s.cashflow.schedules_undo = Some(crate::model::schedules::ExceptionUndo {
            schedule: s_alex_mv,
            nominal: day(2026, 12, 4),
            previous: None,
            message: "Moved Alex to Jan 31, 2027.".into(),
            moved_to: Some(day(2027, 1, 31)),
        });
    });
    frames(&mut rt_mv, 2);
    rt_mv.click("cashflow/upcoming/undo-show");
    frames(&mut rt_mv, 6);
    assert!(rt_mv.find(&target_row).is_some(), "Show payment must mount and reveal distant virtual row");
    assert_eq!(crate::testutil::focused_key(&rt_mv).as_deref(), Some(target_row.as_str()), "Show payment must focus the target row");
    assert!(
        rt_mv.scroll_offset_f64("cashflow/upcoming/scroll").is_some_and(|(_, y)| y > 500.0),
        "Show payment must scroll virtualized list to distant row"
    );

    // 5. Astra R5 #8: Negative spending history (refunds > bills) keeps refund explanation during a trial.
    let mut d5 = Data::new_file();
    let cat = d5.categories[0].id;
    d5.add_bill(crate::model::expenses::BillInput {
        date: day(2026, 10, 5), category: cat, amount: Money::from_units(-200),
        payee: "Refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new()
    });
    d5.add_income_schedule(alex(day(2026, 12, 4), None));
    let mut rt5 = boxed_runtime(App::scene(d5, Route::CashFlow));
    rt5.update(|s, _| {
        s.cashflow.view = View::Next12Months;
        s.cashflow.ahead_custom = Some(Money::from_units(1000));
        s.cashflow.ahead_draft = Some(crate::ui::AmountDraft::grouped(Some(Money::from_units(1000))));
    });
    frames(&mut rt5, 2);
    let a11y = rt5.accessibility_json();
    assert!(shows_text(&a11y, "Refunds exceeded bills"), "must keep refund explanation on trial");
    assert!(!shows_text(&a11y, "No past bills to compare with."), "must not say no past bills when refunds exist");
}

#[test]
fn round10_ui_batch_review_scroll_drill_instant_compact_reveal_and_copy() {
    // 1. Astra R10 #1 & Neon R10 #2: Batch review (`Just recorded`) scrolls cleanly via wheel over >9 receipts.
    let mut d_batch = Data::new_file();
    d_batch.add_income_schedule(ScheduleInput {
        source: "Daily".into(), amount: Money::from_units(50), cadence: Cadence::Daily,
        first_date: day(2026, 10, 1), end_date: None, pay_link: None,
    });
    let mut rt_batch = runtime(App::new(d_batch, None, day(2026, 11, 20)));
    rt_batch.update(|s, _| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Income;
        s.run_due_schedules();
    });
    frames(&mut rt_batch, 2);
    assert_eq!(rt_batch.state.data.receipts.len(), 51, "Oct 1..Nov 20 daily = 51 receipts");
    rt_batch.click("cashflow/recorded/review");
    frames(&mut rt_batch, 2);
    assert!(rt_batch.state.cashflow.review_batch.is_some(), "Review income must open Just recorded batch");
    let (_, max_y) = rt_batch.scroll_max_f64("cashflow/receipts-scroll").expect("receipts-scroll must exist");
    assert!(max_y > 1000.0, "batch review of 51 receipts must have >1000pt scroll range, got {max_y}");
    let (cx, cy) = rt_batch.find("cashflow/receipts-scroll").expect("scroll center");
    let mid_id = rt_batch.state.data.receipts.iter().find(|r| r.date == day(2026, 10, 26)).unwrap().id;
    let mid_key = format!("cashflow/receipt-{mid_id}");
    assert!(rt_batch.find(&mid_key).is_none(), "middle receipt starts below virtualized viewport");
    rt_batch.wheel(cx, cy, -1000.0);
    frames(&mut rt_batch, 30);
    let (_, off_y) = rt_batch.scroll_offset_f64("cashflow/receipts-scroll").expect("scroll offset");
    assert!(off_y > 400.0, "wheel must scroll batch review viewport, got {off_y}");
    assert!(rt_batch.find(&mid_key).is_some(), "middle receipt (Oct 26) must be mounted after wheel scroll");

    // 2. Neon R10 #1, Astra R10 #4 & Opus R10 #1: Following `Moved to …` out of a forecast drill lands the switch.
    let mut d_drill = Data::new_file();
    let s_dr = d_drill.add_income_schedule(alex(day(2026, 12, 4), None));
    d_drill.set_occurrence_exception(s_dr, day(2026, 12, 4), Some(day(2027, 1, 8)), None, String::new(), false);
    let mut rt_dr = runtime(App::scene(d_drill, Route::CashFlow));
    rt_dr.update(|s, tx| {
        s.drill_schedules_month(day(2026, 12, 1), tx);
        s.land_switch(tx);
    });
    frames(&mut rt_dr, 2);
    assert_eq!(rt_dr.state.unlanded, 0);
    let link_key = format!("cashflow/upcoming/moved-{s_dr}-2026-12-04");
    rt_dr.click(&link_key);
    frames(&mut rt_dr, 4);
    assert!(rt_dr.state.cashflow.schedules_drill.is_none(), "drill cleared on jump to Jan");
    assert_eq!(rt_dr.state.unlanded, 0, "clearing drill via moved link must land switch instantly");
    assert_eq!(
        crate::testutil::focused_key(&rt_dr).as_deref(),
        Some(format!("cashflow/upcoming/row-{s_dr}-2026-12-04").as_str())
    );

    // 3. Astra R10 #3 & Opus R10 #2: Compact (860x560) `Show payment` after `Use schedule` keeps target inside viewport.
    let mut d_cmp = Data::new_file();
    for name in ["Daily A", "Daily B", "Daily C"] {
        d_cmp.add_income_schedule(ScheduleInput {
            source: name.into(), amount: Money::from_units(10), cadence: Cadence::Daily,
            first_date: day(2026, 12, 1), end_date: None, pay_link: None,
        });
    }
    let s_alex_c = d_cmp.add_income_schedule(ScheduleInput {
        source: "Alex".into(), amount: Money::from_cents(268_667), cadence: Cadence::Monthly { last_day: false },
        first_date: day(2027, 1, 25), end_date: None, pay_link: None,
    });
    d_cmp.set_occurrence_exception(s_alex_c, day(2027, 1, 25), Some(day(2026, 12, 4)), None, String::new(), false);
    let app_cmp = App::new(d_cmp, None, day(2026, 12, 1));
    let mut rt_cmp = crate::rune_app()
        .init(move || app_cmp)
        .headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0));
    rt_cmp.set_strict_keys(true);
    rt_cmp.update(|s, _| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
        s.cashflow.schedules_month = Some(day(2026, 12, 1));
    });
    frames(&mut rt_cmp, 2);
    rt_cmp.update(|s, tx| {
        s.open_change_payment(s_alex_c, day(2027, 1, 25), tx);
        s.reset_change_payment_draft();
        assert!(s.submit_change_payment(tx));
    });
    frames(&mut rt_cmp, 2);
    rt_cmp.click("cashflow/upcoming/undo-show");
    frames(&mut rt_cmp, 6);
    let cmp_target = format!("cashflow/upcoming/row-{s_alex_c}-2027-01-25");
    let (_, vp_cy) = rt_cmp.find("cashflow/upcoming/scroll").expect("compact scroll viewport");
    let (_, row_cy) = rt_cmp.find(&cmp_target).expect("compact target row must be mounted");
    assert_eq!(crate::testutil::focused_key(&rt_cmp).as_deref(), Some(cmp_target.as_str()));
    assert!(
        (row_cy - vp_cy).abs() <= 60.0,
        "target row center {row_cy} must sit inside compact 160pt viewport centered at {vp_cy}"
    );

    // 4. Astra R10 #2 & Neon R10 NB #1: Cross-month moved skip with Next date set to moved date discloses the payment.
    let mut d_cm = Data::new_file();
    let s_cm = d_cm.add_income_schedule(alex(day(2026, 12, 4), None));
    d_cm.set_occurrence_exception(s_cm, day(2026, 12, 4), Some(day(2027, 1, 2)), None, String::new(), true);
    let mut rt_cm = runtime(App::new(d_cm, None, day(2026, 12, 1)));
    rt_cm.update(|s, tx| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(s_cm, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.first_date = crate::ui::DateDraft::new(day(2027, 1, 2));
        }
        assert!(!s.submit_schedule_form(tx));
    });
    frames(&mut rt_cm, 2);
    let cm_a11y = rt_cm.accessibility_json();
    assert!(shows_text(&cm_a11y, "no longer include Dec 4, 2026"));
    assert!(shows_text(&cm_a11y, "Jan 2, 2027 payment of $2,686.67 will be recorded instead"));
    assert!(!shows_text(&cm_a11y, "no longer include Jan 2, 2027"));

    // 5. Astra R10 #5: Directly entering a consumed original anchor (`Dec 4`) on Edit is refused inline.
    let mut d_ca = Data::new_file();
    let s_ca = d_ca.add_income_schedule(alex(day(2026, 12, 4), None));
    d_ca.set_occurrence_exception(s_ca, day(2026, 12, 4), Some(day(2026, 11, 25)), None, String::new(), false);
    d_ca.process_due_schedules(day(2026, 11, 25));
    let mut rt_ca = runtime(App::new(d_ca, None, day(2026, 11, 25)));
    rt_ca.update(|s, tx| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Schedules;
        s.open_edit_schedule(s_ca, tx);
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            assert_eq!(f.first_date.date(), Some(day(2026, 12, 18)));
            f.first_date = crate::ui::DateDraft::new(day(2026, 12, 4));
        }
        assert!(!s.submit_schedule_form(tx), "must refuse consumed original anchor when explicitly entered");
        let err = s.cashflow.schedule_form.as_ref().and_then(|f| f.first_date.error.as_deref());
        assert_eq!(err, Some("That date was already recorded for this schedule. Choose a later date."));
    });
}
