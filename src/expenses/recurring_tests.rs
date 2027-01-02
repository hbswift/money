//! Recurring bills (B3): a reminder answered by a bill logged from it, skipped and undone, a
//! refund that leaves it open, a deleted bill reopening it, a bill already logged used for it.

use crate::app::{App, Route};
use crate::model::household::{bill_on, household, missing_student_loan};
use crate::model::{Date, Money, ReminderId};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn reminder(app: &App, payee: &str) -> ReminderId {
    app.data.reminders.iter().find(|r| r.payee == payee).map(|r| r.id).unwrap_or_else(|| panic!("no {payee}"))
}

#[test]
fn logging_the_water_bill_answers_its_reminder_once() {
    let mut app = App::scene(household(), Route::Expenses);
    let water = reminder(&app, "Municipal Water");
    assert_eq!(app.data.pending_reminders(app.today).first().map(|p| p.0), Some(water));
    let mut tx = rune::Tx::default();
    app.open_reminder_bill(water, 0, &mut tx);
    let f = app.expenses.form.as_ref().unwrap_or_else(|| panic!("the bill form"));
    assert_eq!(f.amount.edit.text, "47.68", "the last amount, filled in");
    assert_eq!(f.date.date(), Some(day(2026, 11, 20)));
    assert_eq!(f.hint.as_deref(), Some("Last bill on Oct 21  \u{b7}  Check this month\u{2019}s amount."));
    let before = app.data.bills.len();
    let id = app.submit_bill_form().unwrap_or_else(|| panic!("saved"));
    assert_eq!(app.data.bills.len(), before + 1);
    let r = app.data.reminder(water).unwrap_or_else(|| panic!("reminder"));
    assert!(r.resolves(id));
    assert_eq!(app.data.reminder_next(r).1, day(2026, 12, 20));
    let year = crate::model::expenses::Period::year(2026);
    assert_eq!(app.data.total(crate::model::expenses::Period { from: year.from, to: app.today }, crate::model::expenses::Scope::All), Money::from_cents(5_965_105));
}

#[test]
fn skipping_once_moves_on_and_undo_brings_it_back() {
    let mut app = App::scene(household(), Route::Expenses);
    let water = reminder(&app, "Municipal Water");
    app.skip_reminder(water, 0);
    assert!(app.data.pending_reminders(app.today).is_empty());
    assert_eq!(app.expenses.status.as_ref().map(|s| s.words.as_str()), Some("Skipped Municipal Water for Nov 20."));
    app.undo_skip();
    assert_eq!(app.data.pending_reminders(app.today).first().map(|p| p.0), Some(water));
}

#[test]
fn skip_onces_undo_goes_at_the_next_reminder_action_and_on_leaving_the_view() {
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Recurring);
    let water = reminder(&app, "Municipal Water");
    let undo = |app: &App| app.expenses.status.as_ref().and_then(|s| s.undo);
    app.skip_reminder(water, 0);
    assert_eq!(undo(&app), Some((water, 0, day(2026, 11, 20))));
    // Opening a reminder's form is another reminder action: the line stays, Undo goes.
    let mut tx = rune::Tx::default();
    app.open_edit_reminder(water, &mut tx);
    assert_eq!(undo(&app), None);
    assert!(app.expenses.status.is_some());
    app.expenses.reminder_form = None;
    // Undo now changes nothing.
    app.undo_skip();
    assert!(app.data.reminder(water).is_some_and(|r| r.resolution(0).is_some()));
    // Skipping again (the next one, Dec 20), then leaving the view.
    app.skip_reminder(water, 1);
    assert!(undo(&app).is_some());
    app.set_expenses_view(super::View::Spending);
    assert_eq!(undo(&app), None);
    app.set_expenses_view(super::View::Recurring);
    app.skip_reminder(water, 2);
    app.navigate(Route::Overview);
    assert_eq!(undo(&app), None);
}

#[test]
fn skip_onces_undo_checks_the_date_after_the_schedule_moved() {
    let mut app = App::scene(household(), Route::Expenses);
    let water = reminder(&app, "Municipal Water");
    app.skip_reminder(water, 0);
    app.skip_reminder(water, 1);
    // The next date edited back a month behind Undo's back (as the form would after it).
    app.edit(|d| if let Some(r) = d.reminder_mut(water) { r.reschedule(1, day(2026, 10, 20)); });
    app.undo_skip();
    let r = app.data.reminder(water).unwrap_or_else(|| panic!("reminder"));
    assert!(r.resolution(1).is_some(), "Nov 20's skip stays");
    assert!(r.resolution(2).is_some(), "Dec 20's skip stays: Undo was made for occurrence 1 on Dec 20");
}

#[test]
fn a_refund_logged_from_a_reminder_leaves_it_open() {
    let mut app = App::scene(missing_student_loan(), Route::Expenses);
    let ed = reminder(&app, "EdLoan Services");
    let (i, _) = app.data.reminder(ed).map(|r| app.data.reminder_next(r)).unwrap_or_else(|| panic!("next"));
    let mut tx = rune::Tx::default();
    app.open_reminder_bill(ed, i, &mut tx);
    if let Some(f) = &mut app.expenses.form {
        f.amount.set_text("-20.00");
    }
    app.submit_bill_form();
    assert_eq!(app.expenses.status.as_ref().map(|s| s.words.as_str()), Some("Refund recorded. The reminder is still open."));
    assert!(app.data.pending_reminders(app.today).iter().any(|p| p.0 == ed));
}

#[test]
fn deleting_a_bill_that_answered_a_reminder_opens_it_again() {
    let mut app = App::scene(household(), Route::Expenses);
    let ed = reminder(&app, "EdLoan Services");
    let bill = bill_on(&app.data, "EdLoan Services", day(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    app.expenses.delete = Some(bill);
    app.confirm_delete_bill();
    assert_eq!(app.expenses.status.as_ref().map(|s| s.words.as_str()), Some("The Nov 15, 2026 reminder for EdLoan Services is open again."));
    assert!(app.data.pending_reminders(app.today).iter().any(|p| p.0 == ed));
}

#[test]
fn using_a_bill_already_logged_links_it_to_the_loan_and_changes_no_spending() {
    let mut app = App::scene(missing_student_loan(), Route::Expenses);
    let other = app.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
    let bill = app.data.add_bill(crate::model::expenses::BillInput { date: day(2026, 11, 15), category: other, amount: Money::from_cents(31_000), payee: "EdLoan Services".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let ed = reminder(&app, "EdLoan Services");
    let (i, _) = app.data.reminder(ed).map(|r| app.data.reminder_next(r)).unwrap_or_else(|| panic!("next"));
    let total = app.data.bills.iter().map(|b| b.amount).sum::<Money>();
    app.open_reminder_match(ed, i, false);
    assert_eq!(app.expenses.matching.as_ref().and_then(|m| m.chosen), Some(bill), "the one candidate is chosen");
    app.use_bill_for_reminder(ed, i, bill);
    let student = app.data.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id);
    assert_eq!(app.data.bill(bill).and_then(|b| b.debt), student);
    assert_eq!(app.data.bills.iter().map(|b| b.amount).sum::<Money>(), total);
    assert!(!app.data.pending_reminders(app.today).iter().any(|p| p.0 == ed));
}

#[test]
fn a_new_reminder_needs_a_payee_category_and_date_and_is_never_a_duplicate() {
    let mut app = App::scene(household(), Route::Expenses);
    let mut tx = rune::Tx::default();
    app.open_new_reminder(&mut tx);
    if let Some(f) = &mut app.expenses.reminder_form {
        f.first = crate::ui::DateDraft::default();
    }
    app.save_reminder();
    let f = app.expenses.reminder_form.as_ref().unwrap_or_else(|| panic!("form"));
    assert_eq!(f.payee.error.as_deref(), Some("Enter a payee."));
    assert_eq!(f.category_error.as_deref(), Some("Choose a category."));
    assert_eq!(f.first.error.as_deref(), Some("Enter a date."));
    let water = app.data.categories.iter().find(|c| c.name == "Water").map(|c| c.id);
    if let Some(f) = &mut app.expenses.reminder_form {
        f.payee = crate::ui::TextDraft::new(" municipal  water ");
        f.category = water;
        f.first = crate::ui::DateDraft::new(day(2026, 11, 20));
    }
    let n = app.data.reminders.len();
    app.save_reminder();
    assert!(app.expenses.reminder_form.as_ref().is_some_and(|f| f.duplicate.is_some()));
    assert_eq!(app.data.reminders.len(), n);
}

/// Editing a loan reminder whose months were all answered: a new next date keeps every bill
/// it was answered with, and the date is the one chosen.
#[test]
fn editing_a_reminder_keeps_its_answers_and_the_date_chosen() {
    let mut app = App::scene(household(), Route::Expenses);
    let cedar = reminder(&app, "Cedar Mortgage");
    let answered: Vec<_> = app.data.reminder(cedar).map(|r| r.resolved.iter().filter_map(|x| x.bill).collect()).unwrap_or_default();
    assert!(answered.len() > 2);
    let mut tx = rune::Tx::default();
    app.open_edit_reminder(cedar, &mut tx);
    if let Some(f) = &mut app.expenses.reminder_form {
        f.first = crate::ui::DateDraft::new(day(2026, 12, 31));
    }
    app.save_reminder();
    assert!(app.expenses.reminder_form.is_none(), "saved");
    let r = app.data.reminder(cedar).unwrap_or_else(|| panic!("reminder"));
    assert_eq!(app.data.reminder_next(r).1, day(2026, 12, 31));
    assert!(answered.iter().all(|b| r.resolves(*b)), "every bill still answers it");
}

/// Astra 9: a reminder paused because its debt was archived can't be resumed on that debt.
#[test]
fn resuming_a_reminder_on_an_archived_debt_asks_for_another() {
    let mut app = App::scene(household(), Route::Expenses);
    let cedar = reminder(&app, "Cedar Mortgage");
    let mortgage = app.data.reminder(cedar).and_then(|r| r.debt).unwrap_or_else(|| panic!("debt"));
    app.edit(|d| d.set_archived(mortgage, true));
    assert!(app.data.reminder(cedar).is_some_and(|r| r.paused));
    let mut tx = rune::Tx::default();
    app.open_edit_reminder(cedar, &mut tx);
    if let Some(f) = &mut app.expenses.reminder_form { f.paused = false; }
    app.save_reminder();
    let f = app.expenses.reminder_form.as_ref().unwrap_or_else(|| panic!("still open"));
    assert_eq!(f.debt_error.as_deref(), Some("The account is archived. Choose another debt or None before resuming."));
    assert!(app.data.reminder(cedar).is_some_and(|r| r.paused));
    // None: it resumes as an ordinary reminder.
    if let Some(f) = &mut app.expenses.reminder_form { f.debt = None; }
    app.save_reminder();
    assert!(app.data.reminder(cedar).is_some_and(|r| !r.paused && r.debt.is_none()));
}

/// Astra round 2, 7 (B3 workflows 5 and 9): resuming proposes the original schedule's first
/// date on or after today, shows it in the form, and keeps the day of the month: a reminder
/// on the 31st paused at Feb 28 resumes on Mar 31, then Apr 30, then May 31.
#[test]
fn a_resumed_reminder_keeps_its_day_of_the_month() {
    let mut app = App::scene(crate::model::Data::new_file(), Route::Expenses);
    app.today = day(2027, 3, 10);
    let cat = app.data.categories[0].id;
    let id = app.edit(|d| {
        let id = ReminderId(d.new_id());
        d.reminders.push(crate::model::reminders::Reminder { id, payee: "Gym".into(), category: cat, debt: None, seed: None, every: 1, anchor: day(2027, 1, 31), paused: true, fill_amount: true, resolved: vec![crate::model::reminders::Resolution { occurrence: 0, bill: None }], earlier: Vec::new() });
        id
    });
    assert_eq!(app.data.reminder(id).map(|r| app.data.reminder_next(r).1), Some(day(2027, 2, 28)));
    app.set_expenses_view(super::View::Recurring);
    let mut tx = rune::Tx::default();
    app.open_edit_reminder(id, &mut tx);
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/reminder/pause", true));
    crate::testutil::frames(&mut rt, 1);
    crate::testutil::press(&mut rt, rune::Key::Text(" ".into()));
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.reminder_form.clone().and_then(|mut f| f.first.validate()), Some(day(2027, 3, 31)), "the proposal is shown");
    rt.update(|s, _| s.save_reminder());
    let r = rt.state.data.reminder(id).cloned().unwrap_or_else(|| panic!("reminder"));
    assert!(!r.paused);
    assert_eq!(rt.state.data.reminder_next(&r).1, day(2027, 3, 31));
    assert_eq!(rt.state.data.pending_reminders(day(2027, 3, 10)).iter().find(|p| p.0 == r.id), None, "nothing missed while paused is due");
    assert_eq!((r.date_of(rt.state.data.reminder_next(&r).0 + 1), r.date_of(rt.state.data.reminder_next(&r).0 + 2)), (day(2027, 4, 30), day(2027, 5, 31)));
}

/// Astra round 2, 6 (B3 workflow 10): deleting a bill that answered a reminder says first that
/// the occurrence will be open again, and after, on Spending, that it is.
#[test]
fn deleting_an_answering_bill_says_the_reminder_opens_again() {
    let mut app = App::scene(household(), Route::Expenses);
    let bill = bill_on(&app.data, "EdLoan Services", day(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    app.expenses.delete = Some(bill);
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    assert!(crate::testutil::shows_text(&rt.accessibility_json(), "The Nov 15, 2026 reminder for EdLoan Services will be open again."));
    rt.update(|s, _| s.confirm_delete_bill());
    crate::testutil::frames(&mut rt, 30);
    assert!(crate::testutil::shows_text(&rt.accessibility_json(), "The Nov 15, 2026 reminder for EdLoan Services is open again."));
}

/// Round 4's follow-up: Use an existing bill with every candidate listed, at the smallest
/// window: the list is three rows, so the question and "This also links the bill to …" sit
/// above the footer, not below the body's fold (at the default size, with five rows, too).
#[test]
fn use_existing_keeps_its_question_in_view_at_the_smallest_window() {
    let scene = super::scenes_more::SCENES.iter().find(|(n, _)| *n == "expenses-recurring-choose-many").unwrap_or_else(|| panic!("scene"));
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
        let mut app = App::scene(household(), Route::Expenses);
        (scene.1)(&mut app);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.set_strict_keys(true);
        rt.frame(0.0);
        crate::testutil::frames(&mut rt, 3);
        let rect = |key: &str| rt.presented(key).map(|r| r.0).unwrap_or_else(|| panic!("no {key}"));
        let (links, question, submit) = (rect("expenses/match/links"), rect("expenses/match/question"), rect("expenses/match/submit"));
        assert!(question[1] < links[1] && links[1] + links[3] <= submit[1], "{size:?}: question {question:?}, links {links:?}, submit {submit:?}");
    }
}

/// Round 4's follow-ups, review 1: a skip's line is Recurring bills' own. Spending never shows
/// it, however it is reached (the segment, another screen and back, a reminder action first),
/// and Recurring bills keeps it, without Undo once Undo has gone.
#[test]
fn a_skip_line_stays_on_recurring_bills() {
    use crate::testutil::{frames, node, shows_text};
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Recurring);
    let water = reminder(&app, "Municipal Water");
    let mut rt = crate::testutil::runtime(app);
    frames(&mut rt, 3);
    let skipped = "Skipped Municipal Water";
    let skip = |rt: &mut rune::Runtime<App>| {
        rt.click("expenses/due/skip");
        frames(rt, 3);
        assert!(shows_text(&rt.accessibility_json(), skipped));
    };
    let to = |rt: &mut rune::Runtime<App>, segment: usize| {
        rt.click(&format!("expenses/view/segment{segment}"));
        frames(rt, 30);
    };
    // (a) The Spending segment.
    skip(&mut rt);
    to(&mut rt, 0);
    assert!(!shows_text(&rt.accessibility_json(), skipped), "not on Spending");
    to(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, skipped), "still on Recurring bills");
    assert!(node(&tree, "expenses/recurring-undo").is_none(), "without Undo");
    assert!(node(&tree, "expenses/recurring-dismiss").is_some());
    // (b) Another screen and back (Expenses opens on Spending).
    let again = |rt: &mut rune::Runtime<App>| {
        // Nov 20's skip taken back behind the line's back, so Skip once is offered again.
        rt.update(|s, _| {
            s.expenses.status = None;
            s.edit(|d| d.unskip_reminder(water, 0, day(2026, 11, 20)));
        });
        frames(rt, 3);
    };
    again(&mut rt);
    skip(&mut rt);
    rt.update(|s, _| s.navigate(Route::Overview));
    frames(&mut rt, 30);
    rt.update(|s, _| s.navigate(Route::Expenses));
    frames(&mut rt, 30);
    assert_eq!(rt.state.expenses.view, super::View::Spending);
    assert!(!shows_text(&rt.accessibility_json(), skipped), "not on Spending after another screen");
    to(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), skipped));
    // (c) A reminder action (Edit reminder, cancelled), then Spending.
    again(&mut rt);
    skip(&mut rt);
    rt.update(|s, tx| s.open_edit_reminder(water, tx));
    frames(&mut rt, 3);
    rt.update(|s, _| s.expenses.reminder_form = None);
    frames(&mut rt, 30);
    to(&mut rt, 0);
    assert!(!shows_text(&rt.accessibility_json(), skipped), "not on Spending after a reminder action");
    to(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, skipped));
    assert!(node(&tree, "expenses/recurring-undo").is_none());
}

/// Round 4's follow-ups, review 3: choosing Recurring bills again while on it isn't leaving
/// it, so the skip's Undo stays and still works.
#[test]
fn choosing_recurring_bills_again_keeps_undo() {
    use crate::testutil::{frames, node};
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Recurring);
    let water = reminder(&app, "Municipal Water");
    let mut rt = crate::testutil::runtime(app);
    frames(&mut rt, 3);
    rt.click("expenses/due/skip");
    frames(&mut rt, 3);
    rt.click("expenses/view/segment2");
    frames(&mut rt, 30);
    assert!(node(&rt.accessibility_json(), "expenses/recurring-undo").is_some(), "Undo still offered");
    rt.click("expenses/recurring-undo");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.pending_reminders(rt.state.today).first().map(|p| p.0), Some(water));
}

#[test]
fn next_reminder_dates_align_under_the_heading_with_space_before_the_chevron() {
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
        let mut app = App::scene(household(), Route::Expenses);
        app.set_expenses_view(super::View::Recurring);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.frame(0.0);
        let all = rt.elements();
        let right = |r: [f32; 4]| r[0] + r[2];
        let heading = all.iter().find(|e| e.text.as_deref() == Some("Next reminder")).unwrap();
        let key = format!("expenses/reminder-{}", reminder(&rt.state, "Municipal Water"));
        let row = all.iter().position(|e| e.key.as_deref() == Some(&key)).unwrap();
        let mut cells = all.iter().enumerate().rev().filter(|(_, e)| e.parent == Some(row));
        let (slot, _) = cells.next().unwrap();
        let (_, date) = cells.next().unwrap();
        let arrow = all.iter().find(|e| e.parent == Some(slot)).unwrap();
        assert!((right(date.rect) - right(heading.rect)).abs() < 0.5);
        assert!(arrow.rect[0] - right(date.rect) >= 7.0, "{size:?}");
        assert_eq!(right(arrow.rect), right(all[row].rect));
    }
}

#[test]
fn saving_a_duplicate_from_the_bottom_reveals_it_and_a_later_missing_date_clears_it() {
    use crate::testutil::{frames, press, shows_text};
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Recurring);
    let cedar = reminder(&app, "Cedar Mortgage");
    let water = app.data.categories.iter().find(|c| c.name == "Water").map(|c| c.id);
    let mut rt = crate::rune_app().init(move || app).headless_runtime(crate::shell::MIN_WINDOW_SIZE, rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);

    rt.update(move |s, tx| s.open_edit_reminder(cedar, tx));
    frames(&mut rt, 3);
    rt.update(move |s, _| {
        if let Some(f) = &mut s.expenses.reminder_form {
            f.payee = crate::ui::TextDraft::new("Municipal Water");
            f.category = water;
            f.first = crate::ui::DateDraft::new(day(2026, 11, 20));
        }
    });
    frames(&mut rt, 3);

    // Scroll to the bottom of the dialog so the top (where the duplicate banner mounts) is out of view.
    let payee_top_y = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/payee")).unwrap().rect[1];
    let first = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/first")).unwrap().rect;
    rt.wheel(first[0] + 10.0, first[1] + 10.0, -500.0);
    frames(&mut rt, 6);
    rt.settle_all();
    let payee_before = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/payee")).unwrap();
    assert!(payee_before.rect[1] < payee_top_y - 50.0, "precondition: scrolled down, before={payee_top_y}, after={:?}", payee_before.rect);

    // Saving a duplicate scrolls the warning into view.
    rt.click("expenses/reminder/submit");
    frames(&mut rt, 10);
    rt.settle_all();
    let dup = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/duplicate")).expect("duplicate banner");
    assert!(dup.visible[3] >= dup.rect[3] - 1.0, "duplicate banner must be in view: rect={:?} visible={:?}", dup.rect, dup.visible);

    // Scroll back down to the date field, clear the day, and save again.
    let first = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/first")).unwrap().rect;
    rt.wheel(first[0] + 10.0, first[1] + 10.0, -500.0);
    frames(&mut rt, 6);
    rt.settle_all();
    rt.click("expenses/reminder/first-day");
    frames(&mut rt, 2);
    press(&mut rt, rune::Key::Backspace);
    frames(&mut rt, 2);
    let first_y_before = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/first")).unwrap().rect[1];

    rt.click("expenses/reminder/submit");
    frames(&mut rt, 10);
    rt.settle_all();
    assert!(rt.state.expenses.reminder_form.as_ref().is_some_and(|f| f.duplicate.is_none()), "stale duplicate cleared");
    assert!(rt.find("expenses/reminder/duplicate").is_none(), "no duplicate warning");
    assert!(shows_text(&rt.accessibility_json(), "Enter a date."));
    let first_after = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/reminder/first")).unwrap();
    assert!(first_after.visible[3] >= first_after.rect[3] - 1.0, "date field still in view");
    assert!((first_after.rect[1] - first_y_before).abs() < 80.0, "did not jump to top: before={first_y_before}, after={}", first_after.rect[1]);
}
