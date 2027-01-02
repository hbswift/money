//! Recurring bills › Subscriptions in the real app: confirming and dismissing, pausing,
//! archiving and restoring, and the reminder that goes with one. Made-up payees throughout.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::View;
use super::subscription_actions::{Dialog, Listed, Page};
use crate::app::{App, Route};
use crate::model::subscriptions::{Phase, ReminderState, Stage, Step};
use crate::model::{Date, SubscriptionId};
use crate::testutil::{TempDir, boxed_runtime, boxed_runtime_at, focused_key, frames, node, press, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("{y}-{m}-{d}"))
}

fn scene(name: &str) -> App {
    let (_, setup) = super::scenes_subscriptions::SCENES.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    let mut app = App::scene(crate::model::Data::new_file(), Route::Expenses);
    setup(&mut app);
    app
}

/// Tall enough to have the whole page in view.
fn open(name: &str) -> Box<Runtime<App>> {
    start(scene(name))
}

fn start(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime_at(app, (1180.0, 1400.0));
    rt.frame(0.0);
    frames(&mut rt, 5);
    rt
}

fn click(rt: &mut Runtime<App>, key: &str) {
    assert!(rt.find(key).is_some(), "{key} is on screen");
    rt.click(key);
    frames(rt, 30);
}

fn id(rt: &Runtime<App>, payee: &str) -> SubscriptionId {
    rt.state.data.subscriptions.iter().find(|s| s.payee == payee).map(|s| s.id).unwrap_or_else(|| panic!("{payee}"))
}

fn last_bill(rt: &Runtime<App>, payee: &str) -> crate::model::BillId {
    rt.state.subscriptions().possible.iter().find(|t| t.payee == payee).and_then(|t| t.last()).map(|c| c.bill).unwrap_or_else(|| panic!("{payee}"))
}

fn shows(rt: &Runtime<App>, words: &str) -> bool {
    shows_text(&rt.accessibility_json(), words)
}

fn phase(rt: &Runtime<App>, id: SubscriptionId) -> Option<Phase> {
    rt.state.data.subscription(id).map(|s| s.phase(rt.state.today))
}

#[test]
fn nothing_is_looked_for_until_the_page_is_shown() {
    let mut app = scene("expenses-subscriptions-first");
    app.set_recurring_page(Page::Reminders);
    let mut rt = start(app);
    assert_eq!(rt.state.expenses.caches.subscriptions.revision(), 0);
    click(&mut rt, "expenses/recurring-page/segment1");
    let worked_out = rt.state.expenses.caches.subscriptions.revision();
    assert!(worked_out > 0 && shows(&rt, "Possible subscriptions"));
    frames(&mut rt, 20);
    assert_eq!(rt.state.expenses.caches.subscriptions.revision(), worked_out, "once, not once a frame");
}

#[test]
fn a_suggestion_is_reviewed_confirmed_and_undone() {
    let mut rt = open("expenses-subscriptions-first");
    let (bills, reminders) = (rt.state.data.bills.clone(), rt.state.data.reminders.clone());
    let bill = last_bill(&rt, "StreamFlix");
    click(&mut rt, &format!("expenses/subscriptions/review-{bill}"));
    // The evidence: how many, since when, each bill, and what changed.
    for words in ["24 bills from Dec 14, 2024 to Nov 14, 2026.", "$185.88 a year", "Nov 14, 2026", "Up $2.00 in July. That adds $24 a year."] {
        assert!(shows(&rt, words), "{words}");
    }
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    let stream = id(&rt, "StreamFlix");
    assert_eq!(phase(&rt, stream), Some(Phase::Active));
    assert!(shows(&rt, "StreamFlix is a subscription now.") && shows(&rt, "$15.49") && shows(&rt, "1 confirmed"));
    assert_eq!((&rt.state.data.bills, &rt.state.data.reminders), (&bills, &reminders), "no bill and no reminder came of it");
    click(&mut rt, "expenses/subscriptions/undo");
    assert!(rt.state.data.subscriptions.is_empty());
    assert!(node(&rt.accessibility_json(), &format!("expenses/subscriptions/review-{bill}")).is_some(), "suggested again");
}

#[test]
fn a_dismissed_one_stays_away_until_it_may_be_suggested_again() {
    let mut rt = open("expenses-subscriptions");
    let bill = last_bill(&rt, "Book Corner");
    click(&mut rt, &format!("expenses/subscriptions/dismiss-{bill}"));
    assert!(rt.state.subscriptions().possible.iter().all(|t| t.payee != "Book Corner"));
    assert!(shows(&rt, "Book Corner won\u{2019}t be suggested again."));
    rt.update(|s, _| s.expenses.subscriptions.listed = Listed::Dismissed);
    frames(&mut rt, 5);
    let book = id(&rt, "Book Corner");
    click(&mut rt, &format!("expenses/subscriptions/row-{book}"));
    click(&mut rt, "expenses/subscriptions/suggest-again");
    assert!(rt.state.subscriptions().possible.iter().any(|t| t.payee == "Book Corner"));
}

#[test]
fn pausing_says_when_it_resumes_and_resuming_ends_it() {
    let mut rt = open("expenses-subscriptions");
    let fiber = id(&rt, "Fiberlink");
    let bills = rt.state.data.bills.clone();
    click(&mut rt, &format!("expenses/subscriptions/row-{fiber}"));
    click(&mut rt, "expenses/subscriptions/pause");
    assert!(shows(&rt, "It resumes on Dec 20, 2026.") && shows(&rt, "Its reminder pauses and resumes with it."));
    click(&mut rt, "expenses/subscriptions/pause/length/segment2");
    assert!(shows(&rt, "It resumes on Feb 20, 2027."));
    click(&mut rt, "expenses/subscriptions/pause-form/submit");
    assert!(matches!(phase(&rt, fiber), Some(Phase::Paused(p)) if p.until == day(2027, 2, 20)));
    for words in ["Fiberlink is paused until Feb 20, 2027.", "1 paused", "Paused until Feb 20, 2027", "Mar 3, 2027", "Its reminder is paused too"] {
        assert!(shows(&rt, words), "{words}");
    }
    // Change date: on the date it has, and only a day after today will do.
    click(&mut rt, "expenses/subscriptions/change-date");
    rt.update(|s, _| if let Some(Dialog::Pause(f)) = &mut s.expenses.subscriptions.dialog { f.date = crate::ui::DateDraft::new(s.today) });
    frames(&mut rt, 2);
    click(&mut rt, "expenses/subscriptions/pause-form/submit");
    assert!(shows(&rt, "Choose a date after today."));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(rt.state.expenses.subscriptions.dialog.is_none());
    click(&mut rt, "expenses/subscriptions/resume");
    assert_eq!(phase(&rt, fiber), Some(Phase::Active));
    assert_eq!(rt.state.data.bills, bills);
}

#[test]
fn archiving_moves_it_stops_its_reminder_and_restoring_leaves_that_paused() {
    let mut rt = open("expenses-subscriptions");
    let fiber = id(&rt, "Fiberlink");
    let (bills, today) = (rt.state.data.bills.clone(), rt.state.today);
    let reminder = |rt: &Runtime<App>| rt.state.data.subscription(fiber).and_then(|s| s.reminder).and_then(|r| rt.state.data.reminder(r)).map(|r| rt.state.data.reminder_state(r, today));
    assert_eq!(reminder(&rt), Some(ReminderState::Active));
    click(&mut rt, &format!("expenses/subscriptions/row-{fiber}"));
    click(&mut rt, "expenses/subscriptions/archive");
    assert!(shows(&rt, "Its last bill is dated Nov 3, 2026.") && shows(&rt, "Its reminder stops too."));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(phase(&rt, fiber), Some(Phase::Archived { ended: day(2026, 11, 3) }), "the date of its last bill");
    assert_eq!(reminder(&rt), Some(ReminderState::Paused));
    assert!(shows(&rt, "4 confirmed") && node(&rt.accessibility_json(), &format!("expenses/subscriptions/row-{fiber}")).is_none());
    // In Archived, from the list's menu; Escape goes back to Active.
    click(&mut rt, "expenses/subscriptions/list-trigger");
    click(&mut rt, "expenses/subscriptions/list-option-archived");
    assert!(shows(&rt, "Ended on Nov 3, 2026.") && shows(&rt, "View 24 bills"));
    rt.update(|_, tx| tx.blur());
    frames(&mut rt, 2);
    assert_eq!(rt.state.back_step(), Some(crate::back::Step::SubscriptionList));
    rt.key(KeyEvent::from(Key::Escape));
    frames(&mut rt, 2);
    assert_eq!((rt.state.expenses.subscriptions.listed, rt.state.back_step()), (Listed::Active, None));
    rt.update(move |s, tx| s.show_subscription(fiber, tx));
    frames(&mut rt, 10);
    click(&mut rt, "expenses/subscriptions/restore");
    assert_eq!(phase(&rt, fiber), Some(Phase::Active));
    assert!(shows(&rt, "Its reminder is still paused.") && shows(&rt, "Its reminder is paused"));
    assert_eq!(reminder(&rt), Some(ReminderState::Paused));
    assert_eq!(rt.state.data.bills, bills);
}

#[test]
fn a_reminder_is_added_once_and_linked() {
    let mut rt = open("expenses-subscriptions");
    let stream = id(&rt, "StreamFlix");
    let before = rt.state.data.reminders.len();
    click(&mut rt, "expenses/subscriptions/add-reminder");
    let f = rt.state.expenses.reminder_form.clone().unwrap_or_else(|| panic!("the reminder form"));
    assert_eq!((f.every, f.first.date(), f.payee.value().to_owned()), (1, Some(day(2026, 12, 14)), "StreamFlix".to_owned()));
    click(&mut rt, "expenses/reminder/submit");
    assert_eq!(rt.state.data.reminders.len(), before + 1);
    assert_eq!(rt.state.data.subscription(stream).and_then(|s| s.reminder), rt.state.data.reminders.last().map(|r| r.id));
    assert!(shows(&rt, "Reminder on Dec 14") && node(&rt.accessibility_json(), "expenses/subscriptions/add-reminder").is_none());
    // One made by hand for a charge with none is offered, never doubled.
    let tunes = id(&rt, "Tunes");
    rt.update(move |s, _| s.edit(|d| {
        let mut r = d.reminders.last().cloned().unwrap_or_else(|| panic!());
        (r.id, r.payee, r.seed) = (crate::model::ReminderId(d.new_id()), "tunes".into(), None);
        d.reminders.push(r);
    }));
    click(&mut rt, &format!("expenses/subscriptions/row-{tunes}"));
    assert!(node(&rt.accessibility_json(), "expenses/subscriptions/add-reminder").is_none());
    click(&mut rt, "expenses/subscriptions/link-reminder");
    assert_eq!((rt.state.data.reminders.len(), rt.state.data.subscription(tunes).is_some_and(|s| s.reminder.is_some())), (before + 2, true));
}

#[test]
fn a_reminder_paused_with_its_subscription_says_so_in_its_form() {
    let mut rt = open("expenses-subscriptions-edit-reminder");
    assert!(shows(&rt, "Paused with its subscription until Mar 1, 2027. Change that in Subscriptions."));
    assert!(node(&rt.accessibility_json(), "expenses/reminder/pause").is_none());
    let form = |rt: &Runtime<App>| rt.state.expenses.reminder_form.clone().unwrap_or_else(|| panic!("form"));
    assert_eq!(form(&rt).first.date(), Some(day(2027, 3, 3)), "the first after the pause");
    rt.update(|s, _| {
        if let Some(f) = &mut s.expenses.reminder_form { f.first = crate::ui::DateDraft::new(day(2027, 1, 15)); }
        s.save_reminder();
    });
    assert_eq!(form(&rt).first.error.as_deref(), Some("It\u{2019}s paused then. Choose Mar 1, 2027 or later."));
}

#[test]
fn deleting_the_reminder_offers_another() {
    let mut rt = open("expenses-subscriptions");
    let fiber = id(&rt, "Fiberlink");
    click(&mut rt, &format!("expenses/subscriptions/row-{fiber}"));
    click(&mut rt, "expenses/subscriptions/edit-reminder");
    click(&mut rt, "expenses/reminder/delete");
    click(&mut rt, "expenses/delete-reminder/confirm");
    assert_eq!(rt.state.data.subscription(fiber).map(|s| s.reminder), Some(None));
    assert!(node(&rt.accessibility_json(), "expenses/subscriptions/add-reminder").is_some());
}

#[test]
fn what_may_still_be_charging_is_pointed_out() {
    let mut rt = open("expenses-subscriptions-paused-charged");
    assert!(shows(&rt, "StreamFlix may still be charging. A bill for $15.49 is dated Nov 14, 2026, during its pause."));
    let mut app = scene("expenses-subscriptions-archived");
    app.expenses.subscriptions.listed = Listed::Active;
    rt = start(app);
    assert!(shows(&rt, "Tunes may still be charging. 2 bills since Oct 19, 2026 are dated after it ended on Sep 19, 2026."));
    click(&mut rt, "expenses/subscriptions/still-charging-show");
    assert_eq!((rt.state.expenses.subscriptions.listed, rt.state.expenses.subscriptions.chosen), (Listed::Archived, Some(id(&rt, "Tunes"))));
    // Its end date moved on: nothing to point out.
    let tunes = id(&rt, "Tunes");
    rt.update(move |s, _| { s.edit(|d| d.step_subscription(tunes, Step::Archive { ended: day(2026, 11, 19) }, day(2026, 11, 20))); });
    frames(&mut rt, 30);
    assert!(!shows(&rt, "may still be charging"));
}

#[test]
fn its_bills_open_from_the_list() {
    let mut rt = open("expenses-subscriptions");
    click(&mut rt, "expenses/subscriptions/view-bills");
    let bill = rt.state.data.bills.iter().filter(|b| b.payee == "StreamFlix").map(|b| (b.date, b.id)).max().unwrap_or_else(|| panic!()).1;
    rt.update(move |_, tx| tx.focus(format!("expenses/subscriptions/bill-{bill}"), true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 30);
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.editing), Some(bill));
    assert!(rt.state.expenses.subscriptions.dialog.is_none(), "one dialog at a time");
}

#[test]
fn the_page_is_walked_with_the_keyboard_in_the_order_it_is_read() {
    let mut rt = open("expenses-subscriptions");
    let order = std::iter::once("expenses/subscriptions/list-trigger".to_owned())
        .chain(rt.state.subscriptions().current.iter().map(|e| format!("expenses/subscriptions/row-{}", e.id)))
        .chain(["view-bills", "pause", "archive", "add-reminder"].map(|k| format!("expenses/subscriptions/{k}")))
        .chain(rt.state.subscriptions().possible.iter().filter_map(|t| t.last()).flat_map(|c| [format!("expenses/subscriptions/dismiss-{}", c.bill), format!("expenses/subscriptions/review-{}", c.bill)]))
        .collect::<Vec<_>>();
    rt.update(|_, tx| tx.focus("expenses/add-bill", true));
    frames(&mut rt, 2);
    let mut met = Vec::new();
    for _ in 0..40 {
        press(&mut rt, Key::Tab);
        frames(&mut rt, 1);
        met.extend(focused_key(&rt).filter(|k| order.contains(k) && !met.contains(k)));
    }
    assert_eq!(met, order);
    // Return on a row shows its history.
    let tunes = id(&rt, "Tunes");
    rt.update(move |_, tx| tx.focus(format!("expenses/subscriptions/row-{tunes}"), true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 5);
    assert!(shows(&rt, "Tunes price history"));
}

#[test]
fn a_newer_moneys_book_is_looked_at_and_never_changed() {
    let mut rt = open("expenses-subscriptions-newer");
    let before = rt.state.data.clone();
    click(&mut rt, "expenses/subscriptions/view-bills");
    assert!(shows(&rt, "Nov 14, 2026"));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert!(rt.state.expenses.subscriptions.dialog.is_none());
    for key in ["expenses/subscriptions/pause", "expenses/subscriptions/archive", "expenses/subscriptions/add-reminder"] {
        click(&mut rt, key);
        assert!(rt.state.expenses.subscriptions.dialog.is_none() && rt.state.expenses.reminder_form.is_none(), "{key}");
    }
    let bill = last_bill(&rt, "Book Corner");
    rt.update(move |s, _| s.settle_suggestion(bill, Stage::Active));
    assert_eq!(rt.state.data, before);
}

#[test]
fn hidden_amounts_stay_hidden_in_its_dialogs() {
    let mut app = scene("expenses-subscriptions-mixed");
    app.hide_amounts = true;
    let mut rt = start(app);
    for key in ["expenses/subscriptions/view-bills", "expenses/subscriptions/pause", "expenses/subscriptions/archive"] {
        click(&mut rt, key);
        let tree = rt.accessibility_json();
        assert!(rt.state.expenses.subscriptions.dialog.is_some() && !shows_text(&tree, "$"), "{key}");
        press(&mut rt, Key::Escape);
        frames(&mut rt, 30);
    }
}

#[test]
fn a_reminder_made_since_is_paused_with_it() {
    let mut app = scene("expenses-subscriptions");
    let fiber = app.data.subscriptions.iter().find(|s| s.payee == "Fiberlink").map(|s| (s.id, s.reminder)).unwrap_or_else(|| panic!());
    app.data.unlink_reminder(fiber.1.unwrap_or_else(|| panic!("a reminder")), app.today);
    app.expenses.subscriptions.chosen = Some(fiber.0);
    let mut rt = start(app);
    assert!(node(&rt.accessibility_json(), "expenses/subscriptions/link-reminder").is_some());
    click(&mut rt, "expenses/subscriptions/pause");
    assert!(shows(&rt, "Its reminder pauses and resumes with it."), "said before it is paused");
    click(&mut rt, "expenses/subscriptions/pause-form/submit");
    assert_eq!(rt.state.data.subscription(fiber.0).and_then(|s| s.reminder), fiber.1);
    assert!(shows(&rt, "Its reminder is paused too"));
}

#[test]
fn a_reminder_given_another_payee_leaves_the_pause() {
    let mut rt = open("expenses-subscriptions-edit-reminder");
    let fiber = id(&rt, "Fiberlink");
    let r = rt.state.data.subscription(fiber).and_then(|s| s.reminder).unwrap_or_else(|| panic!());
    assert!(!shows(&rt, "pause or stop with its subscription"));
    rt.update(|s, _| if let Some(f) = &mut s.expenses.reminder_form { f.payee = crate::ui::TextDraft::new("Gigawire") });
    frames(&mut rt, 3);
    assert!(shows(&rt, "It won\u{2019}t pause or stop with its subscription any more."));
    click(&mut rt, "expenses/reminder/submit");
    assert_eq!(rt.state.data.subscription(fiber).and_then(|s| s.reminder), None);
    let today = rt.state.today;
    assert_eq!(rt.state.data.reminder(r).map(|r| (rt.state.data.reminder_state(r, today), rt.state.data.reminder_next(r).1)), Some((ReminderState::Active, day(2027, 3, 3))), "the date its form showed");
}

#[test]
fn a_long_payee_can_have_a_reminder() {
    let mut app = scene("expenses-subscriptions-long");
    let stream = app.data.subscriptions.iter().find(|s| s.payee.starts_with("StreamFlix") && s.payee.chars().count() > 60).map(|s| s.id).unwrap_or_else(|| panic!());
    let longer = "StreamFlix ".repeat(9);
    app.data.bills.iter_mut().filter(|b| b.payee.starts_with("StreamFlix")).for_each(|b| b.payee = longer.clone());
    app.data_revision += 1;
    app.open_subscription_reminder(stream, &mut rune::Tx::default());
    app.save_reminder();
    let r = app.data.subscription(stream).and_then(|s| s.reminder).unwrap_or_else(|| panic!("linked"));
    // And resumed after the subscription is archived and restored.
    let today = app.today;
    app.edit(|d| d.step_subscription(stream, Step::Archive { ended: today }, today) && d.step_subscription(stream, Step::Restore, today));
    app.open_edit_reminder(r, &mut rune::Tx::default());
    if let Some(f) = &mut app.expenses.reminder_form { f.paused = false; }
    app.save_reminder();
    assert!(app.expenses.reminder_form.is_none() && app.data.reminder(r).is_some_and(|r| !r.paused));
}

#[test]
fn a_reminder_leaving_with_a_date_of_its_own_is_due_then() {
    let mut app = scene("expenses-subscriptions-edit-reminder");
    app.today = day(2027, 3, 10);
    if let Some(f) = &mut app.expenses.reminder_form {
        (f.payee, f.first) = (crate::ui::TextDraft::new("Gigawire"), crate::ui::DateDraft::new(day(2027, 2, 1)));
    }
    let r = app.expenses.reminder_form.as_ref().and_then(|f| f.editing).unwrap_or_else(|| panic!());
    app.save_reminder();
    assert_eq!(app.data.reminder(r).map(|r| app.data.reminder_next(r).1), Some(day(2027, 2, 1)), "though the pause covered it");
}

#[test]
fn an_end_date_is_a_day_it_could_have_ended() {
    let mut rt = open("expenses-subscriptions-archive");
    let fiber = id(&rt, "Fiberlink");
    let first = rt.state.subscription_entry(fiber).and_then(|e| e.track.charges.first().map(|c| c.date)).unwrap_or_else(|| panic!());
    for (date, words) in [(rt.state.today.add_days(1), "Choose today or an earlier day.".to_owned()), (first.add_days(-1), format!("Its first bill is dated {}. Choose that day or later.", first.short()))] {
        rt.update(move |s, _| if let Some(Dialog::Archive { ended, .. }) = &mut s.expenses.subscriptions.dialog { *ended = crate::ui::DateDraft::new(date) });
        frames(&mut rt, 2);
        click(&mut rt, "expenses/subscriptions/archive-form/submit");
        assert!(shows(&rt, &words) && phase(&rt, fiber) == Some(Phase::Active), "{words}");
    }
}

#[test]
fn what_stopped_is_said_beside_the_figure_it_is_still_in() {
    let rt = open("expenses-subscriptions-stopped");
    assert!(shows(&rt, "5 confirmed  \u{b7}  1 with no recent bill") && shows(&rt, "No bill since Jun 19, 2026."));
}

#[test]
fn archived_and_dismissed_ones_are_reached_with_nothing_active() {
    let mut rt = open("expenses-subscriptions-archived-possible");
    click(&mut rt, "expenses/subscriptions/list-trigger");
    click(&mut rt, "expenses/subscriptions/list-option-archived");
    assert!(shows(&rt, "StreamFlix price history"));
    let mut app = scene("expenses-subscriptions-archived-only");
    app.data.subscriptions.iter_mut().for_each(|s| s.stage = Stage::Dismissed);
    app.data_revision += 1;
    rt = start(app);
    assert!(shows(&rt, "One is dismissed."));
    click(&mut rt, "expenses/subscriptions/show-kept");
    assert!(node(&rt.accessibility_json(), "expenses/subscriptions/suggest-again").is_some());
}

/// The price card is there, and reads the same, whether a price rose, fell or stayed.
#[test]
fn hidden_amounts_say_nothing_of_a_price_rise() {
    let card = |cents: Option<i64>| {
        let mut app = scene("expenses-subscriptions");
        if let Some(cents) = cents {
            let confirmed: Vec<String> = app.data.subscriptions.iter().filter(|s| s.stage == Stage::Active).map(|s| s.payee.clone()).collect();
            let july = day(2026, 7, 1);
            app.data.bills.iter_mut().filter(|b| confirmed.contains(&b.payee)).for_each(|b| b.amount = crate::model::Money::from_cents(if b.date < july { 1_000 } else { cents }));
            app.data_revision += 1;
        }
        app.hide_amounts = true;
        let rt = start(app);
        let tree = rt.accessibility_json();
        assert!(node(&tree, "expenses/subscriptions/prices").is_some());
        ["Price changes", "Compared with November 2025.", "/mo", "went", "No price changes"].map(|w| shows_text(&tree, w))
    };
    let [rose, same, fell] = [card(None), card(Some(1_000)), card(Some(800))];
    assert_eq!((rose, same), (same, fell));
    assert_eq!(rose, [true, true, false, false, false]);
}

/// The pause is saved once; the book opened after it has passed is active again by itself.
#[test]
fn a_pause_is_over_in_a_book_closed_across_it() {
    let dir = TempDir::new("subscription-pause");
    let mut app = App::new(scene("expenses-subscriptions").data, Some(crate::testutil::store(&dir.0)), crate::model::demo::today());
    app.route = Route::Expenses;
    app.set_expenses_view(View::Recurring);
    app.set_recurring_page(Page::Subscriptions);
    let mut rt = start(app);
    let fiber = id(&rt, "Fiberlink");
    rt.update(move |s, _| {
        s.open_pause(fiber);
        s.submit_pause();
    });
    frames(&mut rt, 2);
    rt.state.flush();
    drop(rt);
    let data = crate::testutil::saved(&dir.0, "Home");
    let mut app = App::new(data, None, day(2027, 1, 10));
    app.route = Route::Expenses;
    app.set_expenses_view(View::Recurring);
    app.set_recurring_page(Page::Subscriptions);
    app.expenses.subscriptions.chosen = Some(fiber);
    let rt = start(app);
    assert_eq!(phase(&rt, fiber), Some(Phase::Active));
    // December 3 fell in the pause and is not caught up on; January 3 is due.
    let r = rt.state.data.subscription(fiber).and_then(|s| s.reminder).unwrap_or_else(|| panic!());
    assert!(rt.state.data.pending_reminders(rt.state.today).iter().any(|p| p.0 == r && p.2 == day(2027, 1, 3)));
    assert!(!rt.state.is_dirty(), "nothing had to be saved for it to end");
}

#[test]
fn typing_a_resume_date() {
    let mut rt = boxed_runtime(scene("expenses-subscriptions-pause"));
    rt.frame(0.0);
    frames(&mut rt, 20);
    click(&mut rt, "expenses/subscriptions/pause/length/segment4");
    rt.update(|_, tx| tx.focus("expenses/subscriptions/pause/date", true));
    frames(&mut rt, 3);
    type_text(&mut rt, "20270401");
    frames(&mut rt, 3);
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::NONE });
    frames(&mut rt, 30);
    let fiber = id(&rt, "Fiberlink");
    assert!(matches!(phase(&rt, fiber), Some(Phase::Paused(p)) if p.until == day(2027, 4, 1)), "{:?}", phase(&rt, fiber));
}

/// Choosing a row moves nothing when its card is beside the table, and brings the card into view
/// when it is under it.
#[test]
fn choosing_a_row_shows_its_card() {
    for (size, moves) in [(crate::shell::WINDOW_SIZE, false), (crate::shell::MIN_WINDOW_SIZE, true)] {
        let mut rt = boxed_runtime_at(scene("expenses-subscriptions"), size);
        rt.frame(0.0);
        frames(&mut rt, 10);
        let fiber = id(&rt, "Fiberlink");
        let key = format!("expenses/subscriptions/row-{fiber}");
        let before = rt.find(&key);
        rt.click(&key);
        frames(&mut rt, 90);
        assert_eq!(rt.state.expenses.subscriptions.chosen, Some(fiber));
        assert_eq!(rt.find(&key) != before, moves, "{size:?}");
    }
}
