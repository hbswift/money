use rune::{Env, Key, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::cashflow_calendar::{CalendarFilter, EntryId};
use crate::model::household::household;
use crate::model::reminders::Reminder;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{Data, Date, Money, ReminderId};
use crate::testutil::{focused_key, frames, node, press, runtime, shows_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn busy_data() -> Data {
    let today = on(2026, 11, 20);
    let mut d = household();
    d.create_income_schedule(ScheduleInput {
        source: "Alex".into(), amount: Money::from_cents(268_667), cadence: Cadence::EveryTwoWeeks,
        first_date: today, end_date: None, pay_link: None,
    }, today, false, false);
    d.create_income_schedule(ScheduleInput {
        source: "Sam".into(), amount: Money::from_cents(397_494), cadence: Cadence::Monthly { last_day: true },
        first_date: on(2026, 11, 30), end_date: None, pay_link: None,
    }, today, false, false);
    d.add_income_schedule(ScheduleInput {
        source: "Daily Delivery".into(), amount: Money::from_cents(8_500), cadence: Cadence::Daily,
        first_date: on(2026, 12, 1), end_date: None, pay_link: None,
    });
    d
}

fn sized_runtime(app: App, size: (f32, f32)) -> Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

#[test]
fn virtualized_list_arrow_scrolls_keeps_focus_and_opens_selected_entry() {
    let mut app = App::scene(busy_data(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 1)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let first_entry = rt.state.calendar_data().entries[0].id;
    let first_key = format!("cashflow/calendar/entry-{}", first_entry.key_suffix());
    rt.update(move |_, tx| tx.focus(first_key.clone(), true));
    frames(&mut rt, 2);

    // Step Down 14 times past the visible 9 rows: focus must follow selection inside viewport!
    for _ in 0..14 {
        press(&mut rt, Key::Down);
        frames(&mut rt, 2);
    }
    let selected = rt.state.cashflow.calendar.selected_entry.expect("selected entry");
    let expected_key = format!("cashflow/calendar/entry-{}", selected.key_suffix());
    assert_eq!(focused_key(&rt).as_deref(), Some(expected_key.as_str()));

    let els = rt.elements();
    let row_el = els.iter().find(|e| e.key.as_deref() == Some(expected_key.as_str())).expect("focused row mounted");
    assert!(row_el.visible[3] > 10.0, "focused row is visible inside viewport: {row_el:?}");

    // Pressing Enter opens the dialog for the selected entry (never an older row).
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    match selected {
        EntryId::UpcomingIncome { schedule, nominal } => {
            let cp = rt.state.cashflow.change_payment.as_ref().expect("opened change payment");
            assert_eq!((cp.schedule, cp.nominal), (schedule, nominal));
        }
        EntryId::ReminderOccurrence { reminder, occurrence } => {
            let form = rt.state.expenses.form.as_ref().expect("opened bill form");
            assert_eq!(form.from, Some((reminder, occurrence)));
        }
        other => panic!("unexpected entry kind: {other:?}"),
    }

    // Roving tabindex: Tab from the focused list row lands on the action bar in 1 press (not every row).
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    let key_again = expected_key.clone();
    rt.update(move |_, tx| tx.focus(key_again.clone(), true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Tab);
    frames(&mut rt, 2);
    let next_focus = focused_key(&rt).unwrap_or_default();
    assert!(
        next_focus.starts_with("cashflow/calendar/action-"),
        "single Tab should leave listbox to action bar, got {next_focus}"
    );
}

#[test]
fn month_change_and_today_reset_list_scroll_and_arrows_reveal_at_860x560() {
    let mut app = App::scene(busy_data(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 31)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Click Dec 31 to scroll list to the bottom of December, then step Next month -> Jan 1 visible!
    rt.click("cashflow/calendar/day-2026-12-31");
    frames(&mut rt, 3);
    rt.click("cashflow/calendar/next-month");
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2027, 1));
    let jan1_id = rt.state.calendar_data().entries[0].id;
    let jan1_key = format!("cashflow/calendar/entry-{}", jan1_id.key_suffix());
    let els = rt.elements();
    let jan1_el = els.iter().find(|e| e.key.as_deref() == Some(jan1_key.as_str())).expect("Jan 1 mounted");
    assert!(jan1_el.visible[3] > 10.0, "Jan 1 visible after Next month: {jan1_el:?}");

    // At 860x560, arrowing down across 4 weeks keeps focused cell visible inside the page.
    let mut narrow = App::scene(busy_data(), Route::CashFlow);
    narrow.cashflow.view = View::Calendar;
    narrow.set_calendar_month(2027, 1, Some(on(2027, 1, 3)));
    let mut nrt = sized_runtime(narrow, (860.0, 560.0));
    nrt.update(|_, tx| tx.focus("cashflow/calendar/day-2027-01-03", true));
    frames(&mut nrt, 2);
    for _ in 0..4 {
        press(&mut nrt, Key::Down);
        frames(&mut nrt, 2);
    }
    assert_eq!(focused_key(&nrt).as_deref(), Some("cashflow/calendar/day-2027-01-31"));
    let els = nrt.elements();
    let cell = els.iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/day-2027-01-31")).expect("Jan 31");
    assert!(cell.visible[3] > 20.0, "arrowed cell stays visible at 860x560: {cell:?}");
}

#[test]
fn change_payment_undo_and_refund_status_stay_on_calendar_without_leaking() {
    let mut app = App::scene(busy_data(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 18)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Select Alex Dec 18 and move it to Jan 5, 2027 via Change payment.
    let alex_id = rt.state.data.income_schedules.iter().find(|s| s.source == "Alex").unwrap().id;
    let dec18_id = EntryId::UpcomingIncome { schedule: alex_id, nominal: on(2026, 12, 18) };
    rt.update(move |s, tx| s.open_calendar_entry(dec18_id, on(2026, 12, 18), tx));
    frames(&mut rt, 3);
    rt.update(|s, _| {
        let cp = s.cashflow.change_payment.as_mut().unwrap();
        cp.date = crate::ui::DateDraft::new(on(2027, 1, 5));
    });
    frames(&mut rt, 2);
    rt.click("cashflow/payment/submit");
    frames(&mut rt, 3);

    // Undo bar shows on Calendar (NOT schedules_undo!) with Show payment + Undo.
    assert!(rt.state.cashflow.schedules_undo.is_none(), "must not leak undo to Schedules");
    assert!(rt.state.cashflow.calendar.undo.is_some());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Moved Alex to Jan 5, 2027."));
    assert!(node(&tree, "cashflow/calendar/undo-show").is_some());

    // Clicking Show payment jumps to Jan 2027 and highlights Jan 5.
    rt.click("cashflow/calendar/undo-show");
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2027, 1));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2027, 1, 5)));

    // Clicking Undo restores Dec 18.
    rt.click("cashflow/calendar/undo");
    frames(&mut rt, 3);
    assert!(rt.state.cashflow.calendar.undo.is_none());
    let dec = rt.state.data.cashflow_calendar(2026, 12, on(2026, 11, 20));
    assert!(dec.entries_on(on(2026, 12, 18), CalendarFilter::Income).iter().any(|e| e.title == "Alex"));

    // Logging a refund on Cedar Mortgage from Calendar shows status on Calendar (not expenses.status).
    rt.update(|s, tx| s.set_calendar_month_tx(2026, 12, Some(on(2026, 12, 5)), tx));
    frames(&mut rt, 3);
    let cedar_occ = rt.state.calendar_data().entries_on(on(2026, 12, 5), CalendarFilter::Bills)[0].id;
    rt.update(move |s, tx| s.open_calendar_entry(cedar_occ, on(2026, 12, 5), tx));
    frames(&mut rt, 3);
    rt.update(|s, _| {
        s.expenses.form.as_mut().unwrap().amount.set_text("-100.00");
    });
    frames(&mut rt, 2);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.status.is_none(), "must not leak status to Expenses");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Refund recorded. The reminder is still open."));
}

#[test]
fn rollover_after_today_filter_empty_book_and_a11y_labels() {
    let mut d = busy_data();
    let cat = d.categories[0].id;
    let unk_id = ReminderId(d.new_id());
    d.reminders.push(Reminder {
        id: unk_id, payee: "Unknown Co".into(), category: cat, debt: None, seed: None,
        every: 1, anchor: on(2026, 12, 22), paused: false, fill_amount: true,
        resolved: Vec::new(), earlier: Vec::new(),
    });
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.view = View::Calendar;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Filter switch and clicking a day in the current month keep Calendar unpinned across roll_date.
    rt.click("cashflow/calendar/filter/segment2");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/day-2026-11-15");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.calendar.month, None);
    rt.update(|s, _| { s.roll_date(on(2026, 12, 1)); });
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2026, 12), "unpinned calendar follows rollover after filter/day clicks");

    // Step away, click Today, then roll_date -> still follows rollover!
    rt.click("cashflow/calendar/next-month");
    frames(&mut rt, 2);
    assert_eq!(rt.state.calendar_month(), (2027, 1));
    rt.click("cashflow/calendar/today-button");
    frames(&mut rt, 2);
    assert_eq!(rt.state.calendar_month(), (2026, 12));
    assert_eq!(rt.state.cashflow.calendar.month, None);
    rt.update(|s, _| { s.roll_date(on(2027, 1, 1)); });
    assert_eq!(rt.state.calendar_month(), (2027, 1));

    // Out-of-month cell in Jan 2027 (Dec 31, 2026) says "switch to December 2026", NOT "no entries".
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let dec31_node = node(&tree, "cashflow/calendar/day-2026-12-31").expect("leading Dec 31 cell");
    let dec31_name = dec31_node.get("name").and_then(|v| v.as_str()).unwrap_or("");
    assert!(dec31_name.contains("switch to December 2026"), "got: {dec31_name}");
    assert!(!dec31_name.contains("no entries"), "must not falsely claim no entries: {dec31_name}");

    // Choose month dialog validates bad year and jumps on valid year.
    rt.update(|s, _| s.open_calendar_choose_month());
    frames(&mut rt, 3);
    rt.update(|s, _| { s.cashflow.calendar.choose_month.as_mut().unwrap().year_draft = crate::ui::TextDraft::new("0"); });
    rt.click("cashflow/calendar/choose-month/submit");
    frames(&mut rt, 2);
    assert!(rt.state.cashflow.calendar.choose_month.is_some());
    rt.update(|s, _| {
        let cm = s.cashflow.calendar.choose_month.as_mut().unwrap();
        cm.month = 2;
        cm.year_draft = crate::ui::TextDraft::new("2028");
    });
    rt.click("cashflow/calendar/choose-month/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2028, 2));

    // Past month with reopened reminder headlines "Recorded bills" (not "Estimated bills").
    let mut past_data = household();
    let oct_cedar = past_data.bills.iter().find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5)).unwrap().id;
    past_data.reopen_for_bill(oct_cedar);
    past_data.delete_bill(oct_cedar);
    let mut past_app = App::scene(past_data, Route::CashFlow);
    past_app.cashflow.view = View::Calendar;
    past_app.set_calendar_month(2026, 10, None);
    let mut prt = runtime(past_app);
    prt.frame(0.0);
    frames(&mut prt, 3);
    let ptree = prt.accessibility_json();
    assert!(shows_text(&ptree, "Recorded bills"));
    assert!(shows_text(&ptree, "estimated unlogged"));

    // Empty book hides toolbar month context and Escape does not trigger CalendarFilter.
    let mut empty_app = App::scene(Data::new_file(), Route::CashFlow);
    empty_app.cashflow.view = View::Calendar;
    empty_app.cashflow.calendar.filter = CalendarFilter::Bills;
    let mut ert = runtime(empty_app);
    ert.frame(0.0);
    frames(&mut ert, 2);
    let etree = ert.accessibility_json();
    assert!(node(&etree, "cashflow/calendar/month-button").is_none());
    assert!(ert.state.back_step().is_none());
}

#[test]
fn scrolled_list_keeps_tab_access_and_860x560_down_and_escape_keep_rows_visible() {
    // 1. Busy scene at 1180x760: scroll list to bottom (unmounting Dec 5), Tab from grid still enters list!
    let mut app = App::scene(busy_data(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 5)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.update(|_, tx| {
        tx.scroll_to_y("cashflow/calendar/list-scroll", 2000.0);
        tx.focus("cashflow/calendar/day-2026-12-05", true);
    });
    frames(&mut rt, 3);
    press(&mut rt, Key::Tab);
    frames(&mut rt, 4);
    let focused = focused_key(&rt).unwrap_or_default();
    assert!(focused.starts_with("cashflow/calendar/entry-"), "Tab enters scrolled virtualized list: got {focused}");
    let row = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(focused.as_str())).expect("focused row");
    assert!(row.visible[3] > 10.0, "focused row scrolled back into view: {row:?}");
    // Shift+Tab leaves the list back to the grid in 1 press (no focus trap).
    rt.key(rune::KeyEvent { key: Key::Tab, mods: rune::Mods::SHIFT });
    frames(&mut rt, 3);
    assert_eq!(focused_key(&rt).as_deref(), Some("cashflow/calendar/day-2026-12-05"));

    // 2. At 860x560: Down in the list reveals the focused row inside cashflow/page.
    let mut narrow = App::scene(busy_data(), Route::CashFlow);
    narrow.cashflow.view = View::Calendar;
    narrow.set_calendar_month(2026, 12, Some(on(2026, 12, 3)));
    let mut nrt = sized_runtime(narrow, (860.0, 560.0));
    nrt.update(|_, tx| tx.focus("cashflow/calendar/day-2026-12-03", true));
    frames(&mut nrt, 2);
    press(&mut nrt, Key::Tab);
    frames(&mut nrt, 4);
    press(&mut nrt, Key::Down);
    frames(&mut nrt, 3);
    let fk = focused_key(&nrt).expect("focused list row at 860x560");
    assert!(fk.starts_with("cashflow/calendar/entry-"), "got {fk}");
    let el = nrt.elements().into_iter().find(|e| e.key.as_deref() == Some(fk.as_str())).expect("mounted row");
    assert!(el.visible[3] > 20.0, "Down row visible in page at 860x560: {el:?}");

    // 3. At 860x560: Income filter -> select Dec 31 -> Escape clears filter and keeps Dec 31 visible!
    nrt.update(|s, tx| {
        s.set_calendar_filter_tx(CalendarFilter::Income, tx);
        s.select_calendar_date(on(2026, 12, 31), true, tx);
    });
    frames(&mut nrt, 3);
    press(&mut nrt, Key::Escape);
    frames(&mut nrt, 3);
    assert_eq!(nrt.state.cashflow.calendar.filter, CalendarFilter::All);
    let dec31_id = nrt.state.calendar_data().entries_on(on(2026, 12, 31), CalendarFilter::All)[0].id;
    let dec31_key = format!("cashflow/calendar/entry-{}", dec31_id.key_suffix());
    let dec31_el = nrt.elements().into_iter().find(|e| e.key.as_deref() == Some(dec31_key.as_str())).expect("Dec 31 mounted");
    assert!(dec31_el.visible[3] > 10.0, "Dec 31 stays visible after Escape at 860x560: {dec31_el:?}");

    // 4. Selecting an empty day (Dec 21) after Dec 20 does NOT jump inner list scroll back to top.
    let mut mid = App::scene(household(), Route::CashFlow);
    mid.cashflow.view = View::Calendar;
    mid.set_calendar_month(2026, 12, Some(on(2026, 12, 20)));
    let mut mrt = sized_runtime(mid, (860.0, 560.0));
    mrt.update(|s, tx| s.select_calendar_date(on(2026, 12, 20), true, tx));
    frames(&mut mrt, 3);
    let water_id = mrt.state.calendar_data().entries_on(on(2026, 12, 20), CalendarFilter::All)[0].id;
    let water_key = format!("cashflow/calendar/entry-{}", water_id.key_suffix());
    let rel_y = |rt: &Runtime<App>| {
        let els = rt.elements();
        let sc = els.iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/list-scroll")).unwrap().rect[1];
        let rw = els.iter().find(|e| e.key.as_deref() == Some(water_key.as_str())).unwrap().rect[1];
        rw - sc
    };
    let y_before = rel_y(&mrt);
    mrt.update(|s, tx| s.select_calendar_date(on(2026, 12, 21), false, tx));
    frames(&mut mrt, 3);
    let y_after = rel_y(&mrt);
    assert!((y_before - y_after).abs() < 1.0, "empty day must not jump list scroll: {y_before} -> {y_after}");
}

#[test]
fn reminder_status_replaces_undo_show_payment_clears_bills_filter_and_opening_tab_scrolls() {
    // 1. Open Undo strip, then log a refund -> refund status immediately replaces Undo strip!
    let mut app = App::scene(busy_data(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 18)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let alex_id = rt.state.data.income_schedules.iter().find(|s| s.source == "Alex").unwrap().id;
    let dec18_id = EntryId::UpcomingIncome { schedule: alex_id, nominal: on(2026, 12, 18) };
    rt.update(move |s, tx| s.open_calendar_entry(dec18_id, on(2026, 12, 18), tx));
    frames(&mut rt, 2);
    rt.update(|s, _| { s.cashflow.change_payment.as_mut().unwrap().date = crate::ui::DateDraft::new(on(2027, 1, 5)); });
    rt.click("cashflow/payment/submit");
    frames(&mut rt, 3);
    assert!(rt.state.cashflow.calendar.undo.is_some());

    // Switch filter to Bills, click Show payment -> resets filter to All so Jan 5 income is shown!
    rt.click("cashflow/calendar/filter/segment2");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.calendar.filter, CalendarFilter::Bills);
    rt.click("cashflow/calendar/undo-show");
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.calendar.filter, CalendarFilter::All);
    assert_eq!(rt.state.calendar_month(), (2027, 1));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2027, 1, 5)));

    // With Undo strip STILL open, log a refund against Cedar Mortgage -> status replaces Undo!
    let cedar_occ = rt.state.calendar_data().entries_on(on(2027, 1, 5), CalendarFilter::Bills)[0].id;
    rt.update(move |s, tx| s.open_calendar_entry(cedar_occ, on(2027, 1, 5), tx));
    frames(&mut rt, 2);
    rt.update(|s, _| { s.expenses.form.as_mut().unwrap().amount.set_text("-50.00"); });
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    assert!(rt.state.cashflow.calendar.undo.is_none());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Refund recorded. The reminder is still open."));

    // 2. Opening Calendar tab late in a busy month scrolls the highlighted today row into view!
    let mut late = App::scene(busy_data(), Route::CashFlow);
    late.today = on(2026, 12, 28);
    late.cashflow.view = View::Months;
    let mut lrt = runtime(late);
    lrt.frame(0.0);
    frames(&mut lrt, 3);
    lrt.click("cashflow/view/segment3");
    frames(&mut lrt, 4);
    let dec28_id = lrt.state.calendar_data().entries_on(on(2026, 12, 28), CalendarFilter::All)[0].id;
    let dec28_key = format!("cashflow/calendar/entry-{}", dec28_id.key_suffix());
    let el = lrt.elements().into_iter().find(|e| e.key.as_deref() == Some(dec28_key.as_str())).expect("Dec 28 mounted");
    assert!(el.visible[3] > 10.0, "opening Calendar tab late in month reveals Dec 28: {el:?}");

    // 3. Returning to Calendar preserves selected Dec 31 scroll position!
    lrt.click("cashflow/calendar/day-2026-12-31");
    frames(&mut lrt, 3);
    lrt.click("cashflow/view/segment0");
    frames(&mut lrt, 2);
    lrt.click("cashflow/view/segment3");
    frames(&mut lrt, 3);
    let dec31_id = lrt.state.calendar_data().entries_on(on(2026, 12, 31), CalendarFilter::All)[0].id;
    let dec31_key = format!("cashflow/calendar/entry-{}", dec31_id.key_suffix());
    let dec31_el = lrt.elements().into_iter().find(|e| e.key.as_deref() == Some(dec31_key.as_str())).expect("Dec 31 mounted");
    assert!(dec31_el.visible[3] > 10.0, "returning to Calendar preserves Dec 31 scroll: {dec31_el:?}");
}

#[test]
fn page_up_across_week_counts_narrow_feedback_and_keyboard_log_bill_focus() {
    // 1. PageUp from 6-row Jan 31, 2027 to 5-row Dec 31, 2026 shows BOTH Dec 31 entries at 2316x1417.
    let mut wide = App::scene(busy_data(), Route::CashFlow);
    wide.cashflow.view = View::Calendar;
    wide.set_calendar_month(2027, 1, Some(on(2027, 1, 31)));
    let mut wrt = sized_runtime(wide, (2316.0, 1417.0));
    wrt.update(|_, tx| tx.focus("cashflow/calendar/day-2027-01-31", true));
    frames(&mut wrt, 2);
    press(&mut wrt, Key::PageUp);
    frames(&mut wrt, 4);
    assert_eq!(wrt.state.calendar_month(), (2026, 12));
    let dec31_ids: Vec<EntryId> = wrt.state.calendar_data().entries_on(on(2026, 12, 31), CalendarFilter::All).iter().map(|e| e.id).collect();
    assert_eq!(dec31_ids.len(), 2);
    let els = wrt.elements();
    for id in dec31_ids {
        let k = format!("cashflow/calendar/entry-{}", id.key_suffix());
        let el = els.iter().find(|e| e.key.as_deref() == Some(k.as_str())).expect("Dec 31 entry mounted");
        assert!(el.visible[3] > 10.0, "Dec 31 entry visible after 6->5 PageUp at 2316x1417: {el:?}");
    }

    // 2. At 860x560 scrolled to the list, logging a refund brings the status bar into view!
    let mut narrow = App::scene(busy_data(), Route::CashFlow);
    narrow.cashflow.view = View::Calendar;
    narrow.set_calendar_month(2026, 12, Some(on(2026, 12, 5)));
    let mut nrt = sized_runtime(narrow, (860.0, 560.0));
    nrt.update(|s, tx| s.select_calendar_date(on(2026, 12, 5), true, tx));
    frames(&mut nrt, 3);
    let cedar_occ = nrt.state.calendar_data().entries_on(on(2026, 12, 5), CalendarFilter::Bills)[0].id;
    nrt.update(move |s, tx| s.open_calendar_entry(cedar_occ, on(2026, 12, 5), tx));
    frames(&mut nrt, 2);
    nrt.update(|s, _| { s.expenses.form.as_mut().unwrap().amount.set_text("-50.00"); });
    nrt.click("expenses/bill/submit");
    frames(&mut nrt, 4);
    let bar = nrt.elements().into_iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/status-bar")).expect("status bar");
    assert!(bar.visible[3] > 20.0, "status bar scrolled into view at 860x560: {bar:?}");

    // 3. Logging a bill (changing date to Dec 29) scrolls to & focuses new RecordedBill without mouse ring!
    let mut kapp = App::scene(busy_data(), Route::CashFlow);
    kapp.cashflow.view = View::Calendar;
    kapp.set_calendar_month(2026, 12, Some(on(2026, 12, 5)));
    let mut krt = runtime(kapp);
    krt.frame(0.0);
    frames(&mut krt, 3);
    let occ = krt.state.calendar_data().entries_on(on(2026, 12, 5), CalendarFilter::Bills)[0].id;
    let occ_key = format!("cashflow/calendar/entry-{}", occ.key_suffix());
    krt.update(move |_, tx| tx.focus(occ_key.clone(), true));
    frames(&mut krt, 2);
    press(&mut krt, Key::Enter);
    frames(&mut krt, 3);
    krt.update(|s, _| { s.expenses.form.as_mut().unwrap().date = crate::ui::DateDraft::new(on(2026, 12, 29)); });
    krt.click("expenses/bill/submit");
    frames(&mut krt, 4);
    let rec = krt.state.calendar_data().entries_on(on(2026, 12, 29), CalendarFilter::Bills)[0].id;
    let rec_key = format!("cashflow/calendar/entry-{}", rec.key_suffix());
    assert_eq!(focused_key(&krt).as_deref(), Some(rec_key.as_str()));
    let rec_el = krt.elements().into_iter().find(|e| e.key.as_deref() == Some(rec_key.as_str())).expect("Dec 29 mounted");
    assert!(rec_el.visible[3] > 10.0 && !rec_el.focus_visible, "scrolled into view without mouse ring: {rec_el:?}");
}
