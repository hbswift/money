use rune::{Env, Key, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::cashflow_calendar::{CalendarFilter, EntryId};
use crate::model::expenses::BillInput;
use crate::model::household::household;
use crate::model::reminders::Reminder;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{Data, Date, Money, ReminderId};
use crate::testutil::{TempDir, focused_key, frames, node, press, runtime, shows_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn home_with_schedules() -> Data {
    let today = on(2026, 11, 20);
    let mut d = household();
    d.create_income_schedule(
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
    d.create_income_schedule(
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
fn acceptance_check_dec4_payday_and_dec5_mortgage_logged_removes_estimate() {
    let mut app = App::scene(home_with_schedules(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    // Starts on current month (Nov 2026), move to Dec 2026 via Next month button.
    assert_eq!(rt.state.calendar_month(), (2026, 11));
    rt.click("cashflow/calendar/next-month");
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2026, 12));

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$9,348.28"), "scheduled income total");
    assert!(shows_text(&tree, "$3,699.08"), "estimated bills total");
    assert!(shows_text(&tree, "9 entries"));
    assert!(shows_text(&tree, "Alex"));
    assert!(shows_text(&tree, "Cedar Mortgage"));
    // Never show or suggest a checking balance.
    assert!(!shows_text(&tree, "checking balance"));
    assert!(!shows_text(&tree, "running balance"));

    // Click Dec 5 on the grid -> highlights Cedar Mortgage in the list and offers Log bill.
    rt.click("cashflow/calendar/day-2026-12-05");
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 5)));

    // Open Log bill from the entry bar and save the prefilled Cedar Mortgage bill.
    rt.click("cashflow/calendar/action-primary");
    frames(&mut rt, 4);
    assert!(rt.state.expenses.form.is_some(), "Log bill opened the bill form");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 4);
    assert!(rt.state.expenses.form.is_none(), "bill form closed after save");

    // Still on Calendar in Dec 2026, Dec 5 selected; estimate removed and replaced by single recorded bill!
    assert_eq!(rt.state.route, Route::CashFlow);
    assert_eq!(rt.state.cashflow.view, View::Calendar);
    assert_eq!(rt.state.calendar_month(), (2026, 12));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 5)));
    let cal = rt.state.calendar_data();
    assert_eq!(cal.entries_on(on(2026, 12, 5), CalendarFilter::All).len(), 1);
    assert_eq!(cal.estimated_bills, Some(Money::from_cents(369_908 - 264_000)));
    assert_eq!(cal.recorded_bills, Some(Money::from_cents(264_000)));

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$1,059.08"));
    assert!(shows_text(&tree, "$2,640.00 already recorded"));
}

#[test]
fn viewing_any_month_on_calendar_never_writes_or_records() {
    let dir = TempDir::new("calendar-readonly-view");
    let mut d = household();
    // Add an unprocessed due schedule on today so we prove viewing Calendar never triggers recording!
    d.add_income_schedule(ScheduleInput {
        source: "Due Today".into(),
        amount: Money::from_cents(100_000),
        cadence: Cadence::Monthly { last_day: false },
        first_date: on(2026, 11, 20),
        end_date: None,
        pay_link: None,
    });
    let initial_receipts = d.receipts.len();
    let initial_bills = d.bills.len();

    let mut app = App::new(d, Some(crate::testutil::store(&dir.0)), on(2026, 11, 20));
    app.route = Route::CashFlow;
    app.cashflow.view = View::Calendar;
    let initial_rev = app.data_revision;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Move across months (prev, next, next, today), switch filters, click dates, arrow across month end.
    rt.click("cashflow/calendar/prev-month");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/next-month");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/next-month");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/filter/segment1");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/filter/segment2");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/filter/segment0");
    frames(&mut rt, 2);
    rt.click("cashflow/calendar/day-2026-12-31");
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.focus("cashflow/calendar/day-2026-12-31", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);

    assert!(!rt.state.is_dirty(), "viewing calendar must never dirty the book");
    assert_eq!(rt.state.data_revision, initial_rev, "viewing calendar must never edit data");
    assert_eq!(rt.state.data.receipts.len(), initial_receipts);
    assert_eq!(rt.state.data.bills.len(), initial_bills);
    assert!(!dir.0.join("Books").join("Home.json").exists(), "no file written just from viewing");
}

#[test]
fn five_tabs_fit_at_860x560_and_stacked_reveal_has_no_pointer_focus_ring() {
    let mut app = App::scene(home_with_schedules(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 4)));
    let mut rt = sized_runtime(app, (860.0, 560.0));

    // All 5 tabs fit within the 860px window with sidebar open!
    let els = rt.elements();
    let tabs = els.iter().find(|e| e.key.as_deref() == Some("cashflow/view")).expect("view tabs");
    assert!(tabs.rect[0] + tabs.rect[2] <= 860.0 - 24.0, "5 tabs fit inside 860px window: {tabs:?}");
    for i in 0..5 {
        let pos = rt.find(&format!("cashflow/view/segment{i}")).expect("tab segment");
        assert!(pos.0 > 200.0 && pos.0 < 840.0, "tab {i} fits cleanly: {pos:?}");
    }

    // Toolbar context trigger aligns with By month's period button at the same (x, y).
    let cal_trigger = els.iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/month-button")).expect("cal trigger").rect;
    rt.update(|s, _| s.set_cashflow_view(View::Months));
    frames(&mut rt, 3);
    let period_trigger = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("cashflow/period-button")).expect("period trigger").rect;
    assert!((cal_trigger[0] - period_trigger[0]).abs() < 1.0 && (cal_trigger[1] - period_trigger[1]).abs() < 1.0,
        "Calendar month trigger matches By month trigger position: cal={cal_trigger:?} period={period_trigger:?}");
    rt.update(|s, _| s.set_cashflow_view(View::Calendar));
    frames(&mut rt, 3);

    // Stacked layout: list sits below the grid.
    let els = rt.elements();
    let grid = els.iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/grid")).expect("grid");
    let list = els.iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/list")).expect("list");
    assert!(list.rect[1] >= grid.rect[1] + grid.rect[3], "list sits below grid at 860x560");

    // Clicking Dec 5 reveals the list below the fold and does NOT draw a keyboard focus ring.
    rt.click("cashflow/calendar/day-2026-12-05");
    frames(&mut rt, 4);
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 5)));
    let after = rt.elements();
    let list_after = after.iter().find(|e| e.key.as_deref() == Some("cashflow/calendar/list")).unwrap();
    assert!(list_after.visible[3] > 20.0, "list revealed on screen after date click at 860x560: {list_after:?}");
    let focus_ring_visible = after.iter().any(|e| {
        e.key.as_deref() == Some("cashflow/calendar/day-2026-12-05") && e.focus_visible
    });
    assert!(!focus_ring_visible, "mouse click should not draw a keyboard focus ring");
}

#[test]
fn arrow_keys_cross_month_and_year_boundaries_and_keep_focus() {
    let mut app = App::scene(home_with_schedules(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 31)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    rt.update(|_, tx| tx.focus("cashflow/calendar/day-2026-12-31", true));
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some("cashflow/calendar/day-2026-12-31"));

    // Right across year boundary: Dec 31, 2026 -> Jan 1, 2027.
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2027, 1));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2027, 1, 1)));
    assert_eq!(focused_key(&rt).as_deref(), Some("cashflow/calendar/day-2027-01-01"));

    // Left back across year boundary -> Dec 31, 2026.
    press(&mut rt, Key::Left);
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2026, 12));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 31)));
    assert_eq!(focused_key(&rt).as_deref(), Some("cashflow/calendar/day-2026-12-31"));

    // Up moves 7 days earlier -> Dec 24, 2026.
    press(&mut rt, Key::Up);
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 24)));
    assert_eq!(focused_key(&rt).as_deref(), Some("cashflow/calendar/day-2026-12-24"));

    // PageDown moves to next month -> Jan 24, 2027.
    press(&mut rt, Key::PageDown);
    frames(&mut rt, 3);
    assert_eq!(rt.state.calendar_month(), (2027, 1));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2027, 1, 24)));
    assert_eq!(focused_key(&rt).as_deref(), Some("cashflow/calendar/day-2027-01-24"));
}

#[test]
fn choosing_entry_highlights_date_and_opens_existing_dialogs_preserving_state() {
    let mut app = App::scene(home_with_schedules(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 4)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Choose Alex Dec 18 entry in list -> highlights Dec 18 on grid.
    let alex_id = rt.state.data.income_schedules.iter().find(|s| s.source == "Alex").unwrap().id;
    let dec18_key = format!("cashflow/calendar/entry-{}", EntryId::UpcomingIncome { schedule: alex_id, nominal: on(2026, 12, 18) }.key_suffix());
    rt.click(&dec18_key);
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 18)));

    // Open Change payment from entry bar, cancel, verify month/date preserved.
    rt.click("cashflow/calendar/action-primary");
    frames(&mut rt, 3);
    assert!(rt.state.cashflow.change_payment.is_some());
    rt.click("cashflow/payment/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.view, View::Calendar);
    assert_eq!(rt.state.calendar_month(), (2026, 12));
    assert_eq!(rt.state.cashflow.calendar.selected_date, Some(on(2026, 12, 18)));

    // Open Edit schedule and save -> stays on Calendar (does NOT jump to Schedules).
    rt.click("cashflow/calendar/action-rule");
    frames(&mut rt, 3);
    assert!(rt.state.cashflow.schedule_form.is_some());
    rt.click("cashflow/schedule/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.view, View::Calendar);
    assert_eq!(rt.state.calendar_month(), (2026, 12));
}

#[test]
fn escape_clears_filter_goto_closes_menu_and_readonly_hides_editing() {
    let mut d = home_with_schedules();
    // Add an unknown-amount reminder so we check its wording in the tree too.
    let cat = d.categories[0].id;
    let rid = ReminderId(d.new_id());
    d.reminders.push(Reminder {
        id: rid,
        payee: "No Prior Bill Co".into(),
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
    let mut app = App::scene(d.clone(), Route::CashFlow);
    app.cashflow.view = View::Calendar;
    app.set_calendar_month(2026, 12, Some(on(2026, 12, 22)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 bill has no amount yet"));
    assert!(shows_text(&tree, "Amount unknown"));

    // Filter to Bills, press Escape -> back to All (stays on Dec 2026 Calendar).
    rt.click("cashflow/calendar/filter/segment2");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.calendar.filter, CalendarFilter::Bills);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.calendar.filter, CalendarFilter::All);
    assert_eq!(rt.state.cashflow.view, View::Calendar);
    assert_eq!(rt.state.calendar_month(), (2026, 12));

    // Open month menu, then open Go to -> App::close_menus shuts the month menu.
    rt.click("cashflow/calendar/month-button");
    frames(&mut rt, 5);
    assert!(rt.state.cashflow.calendar.month_menu);
    rt.update(|s, _| s.open_go_to());
    frames(&mut rt, 2);
    assert!(!rt.state.cashflow.calendar.month_menu, "close_menus must close calendar month_menu");

    // Read-only newer book: month nav & filters work, NO editing buttons shown, Enter opens nothing.
    d.level = crate::model::LEVEL + 1;
    let mut ro_app = App::scene(d, Route::CashFlow);
    ro_app.cashflow.view = View::Calendar;
    ro_app.set_calendar_month(2026, 12, Some(on(2026, 12, 5)));
    let mut ro_rt = runtime(ro_app);
    ro_rt.frame(0.0);
    frames(&mut ro_rt, 3);
    let ro_tree = ro_rt.accessibility_json();
    assert!(node(&ro_tree, "cashflow/calendar/action-primary").is_none(), "read-only hides editing actions");
    assert!(node(&ro_tree, "cashflow/calendar/entry-bar").is_none(), "read-only hides entry action bar");
    ro_rt.click("cashflow/calendar/next-month");
    frames(&mut ro_rt, 2);
    assert_eq!(ro_rt.state.calendar_month(), (2027, 1), "month nav still works in read-only book");

    // Day rollover: unpinned calendar follows today's month; pinned stays put.
    let mut roll_app = App::scene(home_with_schedules(), Route::CashFlow);
    roll_app.cashflow.view = View::Calendar;
    assert_eq!(roll_app.calendar_month(), (2026, 11));
    roll_app.roll_date(on(2026, 12, 1));
    assert_eq!(roll_app.calendar_month(), (2026, 12));
    roll_app.set_calendar_month(2026, 10, None);
    roll_app.roll_date(on(2026, 12, 2));
    assert_eq!(roll_app.calendar_month(), (2026, 10));
}

#[test]
fn reminder_with_possible_match_opens_match_review_and_replaces_estimate() {
    let mut d = Data::new_file();
    let cat = d.categories[0].id;
    let rid = ReminderId(d.new_id());
    d.reminders.push(Reminder {
        id: rid,
        payee: "City Water".into(),
        category: cat,
        debt: None,
        seed: None,
        every: 1,
        anchor: on(2026, 11, 20),
        paused: false,
        fill_amount: true,
        resolved: Vec::new(),
        earlier: Vec::new(),
    });
    let bid = d.add_bill(BillInput {
        date: on(2026, 11, 18),
        category: cat,
        amount: Money::from_cents(6_250),
        payee: "City Water".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });

    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.view = View::Calendar;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Usually logged by now"));
    assert!(shows_text(&tree, "Review match"));

    // Click Review match -> opens "Use the bill you logged?" -> confirm -> estimate replaced!
    rt.click("cashflow/calendar/action-primary");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.matching.is_some());
    rt.click("expenses/match/submit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.matching.is_none());

    let cal = rt.state.calendar_data();
    assert_eq!(cal.entries.len(), 1);
    assert_eq!(cal.entries[0].id, EntryId::RecordedBill(bid));
    assert_eq!(cal.recorded_bills, Some(Money::from_cents(6_250)));
    assert_eq!(cal.estimated_bills_count, 0);
}
