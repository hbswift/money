//! The monthly review through the real app: out to every form and view and back to the same month,
//! place and button, by pointer and by keys; finishing, the note, and what is covered.

use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::review_actions::{At, Row};
use super::scenes_review::{SCENES, full, review, unfinished};
use crate::app::{App, Route};
use crate::cashflow::View as Cash;
use crate::expenses::View as Expenses;
use crate::model::{Data, Date, Money, demo};
use crate::testutil::{DT, TempDir, boxed_runtime, boxed_runtime_at, focused_key, frames, has_state, node, press, saved, settle, shows_text, store, type_text};

pub(super) fn on(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap()
}

/// The smallest window, where the page scrolls.
pub(super) fn start(data: Data) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime_at(review(data), crate::shell::MIN_WINDOW_SIZE);
    rt.frame(0.0);
    frames(&mut rt, 10);
    rt
}

fn scene(name: &str) -> App {
    let mut app = App::scene(Data::new_file(), Route::Overview);
    SCENES.iter().find(|(n, _)| *n == name).unwrap().1(&mut app);
    app
}

pub(super) fn show(rt: &mut Runtime<App>, key: &str) {
    let key = key.to_owned();
    rt.update(move |_, tx| tx.scroll_center_in_instant("overview/review/page", key));
    frames(rt, 3);
}

/// A press with a modifier let go in the same frame, which lands its own switch.
pub(super) fn press_key(rt: &mut Runtime<App>, key: Key) {
    let before = rt.state.unlanded;
    rt.key(KeyEvent::from(key));
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert_eq!(rt.state.unlanded, before);
    frames(rt, 30);
}

pub(super) fn click(rt: &mut Runtime<App>, key: &str) {
    let before = rt.state.unlanded;
    rt.click(key);
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert_eq!(rt.state.unlanded, before, "{key}");
    frames(rt, 30);
}

/// Where the page is, and which button has the focus.
fn place(rt: &Runtime<App>, row: Row) -> (Option<Date>, Option<i32>, Option<String>) {
    (rt.state.review_shown(), rt.find(row.key()).map(|(_, y)| y.round() as i32), focused_key(rt))
}

/// Opens `row` with Space, checks what opened, comes back and finds the page as it was.
fn there_and_back(rt: &mut Runtime<App>, row: Row, opened: impl Fn(&App) -> bool, back: impl Fn(&mut Runtime<App>)) {
    show(rt, row.key());
    rt.update(move |_, tx| tx.focus(row.key(), true));
    frames(rt, 2);
    let was = place(rt, row);
    assert!(was.1.is_some(), "{row:?}");
    press_key(rt, Key::Text(" ".into()));
    assert!(opened(&rt.state), "{row:?} opened something else");
    back(rt);
    frames(rt, 30);
    assert_eq!(place(rt, row), was, "{row:?}");
}

#[test]
fn overviews_link_opens_the_last_month_that_is_over_and_escape_goes_back_to_it() {
    let mut rt = boxed_runtime(App::scene(full(), Route::Overview));
    rt.frame(0.0);
    frames(&mut rt, 5);
    rt.update(|_, tx| tx.focus("overview/review-link", true));
    press_key(&mut rt, Key::Enter);
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)));
    let tree = rt.accessibility_json();
    for words in ["Monthly review", "Income: $10,051.45. 3 entries", "Spent: $5,029.30. 20 bills", "Kept: $5,022.15. 50.0% of income", "Net worth change: \u{2212}$3,517.31. Oct 1 to Nov 1", "Why net worth fell"] {
        assert!(shows_text(&tree, words), "{words}: {tree}");
    }
    press_key(&mut rt, Key::Escape);
    assert_eq!((rt.state.route, rt.state.review_shown(), focused_key(&rt).as_deref()), (Route::Overview, None, Some("overview/review-link")));
    assert!(rt.state.back_step().is_none());
    // Its own link does the same, and so does choosing another month first.
    rt.update(|s, tx| s.open_review(tx));
    frames(&mut rt, 3);
    click(&mut rt, "overview/review/month-button");
    click(&mut rt, "overview/review/month-2026-09");
    assert_eq!(rt.state.review_shown(), Some(on(9, 1)));
    assert!(shows_text(&rt.accessibility_json(), "Review September"));
    click(&mut rt, "overview/review/back");
    rt.update(|s, tx| s.open_review(tx));
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)), "it opens on the last month each time");
}

#[test]
fn every_view_comes_back_to_the_same_month_place_and_button() {
    let mut rt = start(full());
    rt.update(|s, tx| s.show_review_month(on(9, 1), tx));
    frames(&mut rt, 5);
    let september = crate::model::periods::whole_month(on(9, 1));
    type Opened = Box<dyn Fn(&App) -> bool>;
    let views: Vec<(Row, Opened)> = vec![
        (Row::Bills, Box::new(move |s| s.route == Route::Expenses && s.expenses.choice(s.today).resolve(s.today) == september && !s.expenses.linked_only)),
        (Row::Loans, Box::new(|s| s.route == Route::Expenses && s.expenses.linked_only)),
        (Row::Income, Box::new(move |s| s.cashflow.view == Cash::Income && s.cashflow_span() == september)),
        (Row::Balances, Box::new(|s| s.networth.tab == crate::networth::Tab::Snapshots)),
        (Row::Spending, Box::new(move |s| s.expenses.view == Expenses::WhatChanged && s.expenses.choice(s.today).resolve(s.today) == september)),
        (Row::CashFlow, Box::new(move |s| s.route == Route::CashFlow && s.cashflow.view == Cash::Months && s.cashflow_span() == september)),
        (Row::Worth, Box::new(|s| s.networth.tab == crate::networth::Tab::Saved && s.networth.compare.from == s.data.snapshot_on(on(9, 1)).map(|x| x.id))),
    ];
    for (row, opened) in &views {
        there_and_back(&mut rt, *row, |s| opened(s) && s.review_waits(), |rt| press_key(rt, Key::Escape));
        // The link in the toolbar too, which the keyboard reaches.
        there_and_back(&mut rt, *row, |s| s.review_waits(), |rt| {
            rt.update(|_, tx| tx.focus("review/return", true));
            press_key(rt, Key::Text(" ".into()));
        });
    }
    // What a button set aside there is back as it was.
    assert!(rt.state.expenses.drill.is_none() && rt.state.cashflow.drill.is_none() && rt.state.cashflow.period.is_none());
    rt.update(|s, tx| s.show_review_month(on(10, 1), tx));
    frames(&mut rt, 3);
    there_and_back(&mut rt, Row::Goals, |s| s.projections.view == crate::projections::View::Goals, |rt| press_key(rt, Key::Escape));
}

#[test]
fn a_filter_or_a_page_opened_on_the_way_goes_first() {
    let mut rt = start(full());
    show(&mut rt, Row::Worth.key());
    click(&mut rt, Row::Worth.key());
    let account = rt.state.data.accounts[0].id;
    rt.update(move |s, tx| { s.open_account(account); s.land_switch(tx); });
    frames(&mut rt, 3);
    assert!(rt.find("review/return").is_none(), "the account's page has its own way back");
    press_key(&mut rt, Key::Escape);
    assert!(rt.state.networth.account.is_none() && rt.find("review/return").is_some());
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)));
    // From Cash flow's month on to its bills, and straight back.
    show(&mut rt, Row::CashFlow.key());
    click(&mut rt, Row::CashFlow.key());
    click(&mut rt, "cashflow/month-2026-10-01");
    click(&mut rt, "cashflow/month-detail/bills");
    assert!(rt.state.route == Route::Expenses && rt.state.review_waits());
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)));
}

#[test]
fn the_sidebar_the_menu_and_go_to_leave_it() {
    for leave in [|s: &mut App, tx: &mut rune::Tx| { crate::menu::run(s, crate::menu::COMMANDS.iter().find(|c| c.id == "go-overview").unwrap(), tx); }, |s: &mut App, tx: &mut rune::Tx| s.go_to(0, tx)] {
        let mut rt = start(full());
        show(&mut rt, Row::CashFlow.key());
        click(&mut rt, Row::CashFlow.key());
        rt.update(leave);
        frames(&mut rt, 3);
        assert_eq!((rt.state.route, rt.state.review_shown(), rt.state.review_waits()), (Route::Overview, None, false));
    }
    let mut rt = start(full());
    click(&mut rt, "nav/expenses");
    assert!(!rt.state.review_waits() && rt.find("review/return").is_none());
    click(&mut rt, "nav/overview");
    assert_eq!(rt.state.review_shown(), None, "the sidebar goes to Overview itself");
}

#[test]
fn every_form_opens_over_the_page_and_cancelling_leaves_all_as_it_was() {
    let mut rt = start(unfinished());
    let was = rt.state.data.clone();
    there_and_back(&mut rt, Row::Loans, |s| s.cashflow.review == Some(on(10, 1)) && s.review_shown().is_some(), |rt| click(rt, "cashflow/review/cancel"));
    assert!(rt.state.cashflow.drill.is_none(), "Cash flow has its own dates as the dialog closes");
    there_and_back(&mut rt, Row::Income, |s| s.cashflow.pending_review.is_some(), |rt| press_key(rt, Key::Escape));
    there_and_back(&mut rt, Row::Balances, |s| s.networth.update.is_some(), |rt| click(rt, "networth/update/cancel"));
    there_and_back(&mut rt, Row::Worth, |s| s.networth.update.is_some(), |rt| press_key(rt, Key::Escape));
    there_and_back(&mut rt, Row::Bills, |s| s.expenses.view == Expenses::Recurring, |rt| press_key(rt, Key::Escape));
    there_and_back(&mut rt, Row::Import, |s| s.import.open, |rt| click(rt, "review/return"));
    there_and_back(&mut rt, Row::Import, |s| s.import.open, |rt| {
        press_key(rt, Key::Escape);
        assert!(rt.state.import.open && !rt.state.import.detail_open, "the open transaction's card goes first");
        press_key(rt, Key::Escape);
    });
    assert_eq!(rt.state.data, was, "opening and leaving changes nothing");
}

#[test]
fn a_row_that_is_gone_gives_its_focus_to_the_first() {
    let mut rt = start(unfinished());
    show(&mut rt, Row::Import.key());
    click(&mut rt, Row::Import.key());
    rt.update(|s, tx| { s.discard_import_draft().unwrap(); s.land_switch(tx); });
    frames(&mut rt, 3);
    assert!(rt.state.route == Route::Expenses && rt.find("review/return").is_some(), "Spending says what became of it");
    click(&mut rt, "review/return");
    assert!(rt.find(Row::Import.key()).is_none());
    assert_eq!((rt.state.review_shown(), focused_key(&rt).as_deref()), (Some(on(10, 1)), Some(Row::Bills.key())));
}

#[test]
fn a_loan_payment_logged_from_the_page_settles_its_row() {
    let mut rt = start(unfinished());
    assert!(shows_text(&rt.accessibility_json(), "0 of 5 done"));
    let student = rt.state.data.accounts.iter().find(|a| a.name == "Student Loan").unwrap().id;
    show(&mut rt, Row::Loans.key());
    click(&mut rt, Row::Loans.key());
    click(&mut rt, &format!("cashflow/review/{student}/log"));
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    type_text(&mut rt, "310");
    click(&mut rt, "expenses/bill/submit");
    assert!(rt.state.cashflow.review.is_none(), "nothing is left in Cash flow's review");
    assert_eq!((rt.state.review_shown(), focused_key(&rt).as_deref()), (Some(on(10, 1)), Some(Row::Loans.key())));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Done. Payments logged for 3 loans") && shows_text(&tree, "1 of 5 done"), "{tree}");
    assert!(shows_text(&tree, "Kept: $5,022.15"), "and what was kept is known");
    // Cash flow's own dates are untouched once it is opened.
    click(&mut rt, "nav/cashflow");
    assert!(rt.state.cashflow.drill.is_none() && rt.state.cashflow.period.is_none());
}

#[test]
fn a_held_payment_and_a_reminder_are_dealt_with_in_place() {
    let mut d = unfinished();
    d.reminders.retain(|r| r.payee != "Municipal Water");
    d.bills.retain(|b| !(b.payee == "Fiberlink" && b.date.month() == 10 && b.date.year() == 2026));
    let mut rt = start(d);
    show(&mut rt, Row::Income.key());
    click(&mut rt, Row::Income.key());
    let keep = crate::model::schedules_due::PendingResolution::KeepOne;
    rt.update(move |s, _| s.resolve_pending_review(keep));
    frames(&mut rt, 30);
    assert_eq!(focused_key(&rt).as_deref(), Some(Row::Income.key()));
    assert!(shows_text(&rt.accessibility_json(), "Done. 2 from Alex and 1 from Sam"));
    show(&mut rt, Row::Bills.key());
    click(&mut rt, Row::Bills.key());
    assert!(rt.state.expenses.form.as_ref().is_some_and(|f| f.date.date() == Some(on(10, 3))));
    click(&mut rt, "expenses/bill/submit");
    assert!(shows_text(&rt.accessibility_json(), "Done. All 3 reminders answered"), "{}", rt.accessibility_json());
    assert_eq!(focused_key(&rt).as_deref(), Some(Row::Bills.key()));
}

#[test]
fn balances_for_a_day_gone_by_offer_no_amounts_and_then_give_the_change() {
    let mut rt = start(unfinished());
    show(&mut rt, Row::Balances.key());
    click(&mut rt, Row::Balances.key());
    let form = rt.state.networth.update.as_ref().unwrap();
    assert_eq!(form.date.date(), Some(on(11, 1)));
    assert!(form.lines.iter().all(|l| l.amount.edit.text.is_empty()), "the latest amounts aren't that day's");
    let (first, n) = (form.lines[0].account, form.lines.len());
    let key = format!("networth/update/amount-{first}");
    rt.update(move |_, tx| tx.focus(key, true));
    type_text(&mut rt, "6500");
    click(&mut rt, "networth/update/submit");
    let snap = rt.state.data.snapshot_on(on(11, 1)).unwrap();
    assert_eq!((snap.balances.len(), snap.balance(first)), (1, Some(Money::from_cents(650_000))), "what was left blank stays unknown");
    assert_eq!(focused_key(&rt).as_deref(), Some(Row::Balances.key()));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("To do. 1 account recorded on Nov 1, {} missing", n - 1)), "{tree}");
    assert!(shows_text(&tree, "Oct 1 to Nov 1, incomplete"), "{tree}");
}

#[test]
fn soon_after_the_month_update_balances_starts_from_today() {
    let mut app = review(unfinished());
    app.today = on(11, 16);
    let mut rt = boxed_runtime(app);
    frames(&mut rt, 10);
    show(&mut rt, Row::Balances.key());
    click(&mut rt, Row::Balances.key());
    let form = rt.state.networth.update.as_ref().unwrap();
    assert_eq!(form.date.date(), Some(on(11, 16)));
    assert!(form.lines.iter().all(|l| !l.amount.edit.text.is_empty()), "the usual form");
    click(&mut rt, "networth/update/submit");
    assert!(shows_text(&rt.accessibility_json(), "Oct 1 to Nov 16"), "a snapshot sixteen days on stands for the month's end");
}

#[test]
fn a_month_without_balances_near_an_end_gives_no_change_and_offers_them() {
    let app = scene("overview-review-apart");
    let mut rt = boxed_runtime(app);
    frames(&mut rt, 10);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Net worth change: not known. No balances near Oct\u{a0}1 or Oct\u{a0}31"), "{tree}");
    assert!(shows_text(&tree, "There are no balances near Oct\u{a0}1 or Oct\u{a0}31, so there is no change to show. The nearest are from Sep 12, 2026 and Nov 20, 2026."), "{tree}");
    assert!(!shows_text(&tree, "Why net worth") && !shows_text(&tree, "Breakdown"));
    assert!(shows_text(&tree, "Kept: $5,022.15"), "the rest is as usual");
    click(&mut rt, "overview/review/finish");
    assert_eq!(rt.state.data.reviewed_month(on(10, 1)).unwrap().finished, Some(demo::today()));
}

#[test]
fn nothing_recorded_opens_the_forms_in_that_month() {
    let mut d = full();
    d.bills.retain(|b| b.date < on(10, 1) || b.date > on(10, 31));
    d.receipts.retain(|r| r.date < on(10, 1) || r.date > on(10, 31));
    d.reminders.clear();
    let mut rt = start(d);
    assert!(shows_text(&rt.accessibility_json(), "No income or bills recorded in October."));
    there_and_back(&mut rt, Row::Bills, |s| s.expenses.form.as_ref().is_some_and(|f| f.date.date() == Some(on(10, 31))), |rt| press_key(rt, Key::Escape));
    there_and_back(&mut rt, Row::Income, |s| s.cashflow.form.as_ref().is_some_and(|f| f.date.date() == Some(on(10, 31))), |rt| press_key(rt, Key::Escape));
    show(&mut rt, Row::Income.key());
    click(&mut rt, Row::Income.key());
    type_text(&mut rt, "1200");
    click(&mut rt, "cashflow/receipt/submit");
    assert!(shows_text(&rt.accessibility_json(), "Income: $1,200.00. 1 entry"), "{}", rt.accessibility_json());
}

#[test]
fn finishing_keeps_a_day_and_nothing_else_and_can_be_taken_back() {
    let dir = TempDir::new("review");
    let was = unfinished();
    let mut app = App::new(was.clone(), Some(store(&dir.0)), demo::today());
    app.overview.review.at = At::Open;
    let mut rt = boxed_runtime(app);
    frames(&mut rt, 5);
    click(&mut rt, "overview/review/finish");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Finished Nov 20, 2026") && shows_text(&tree, "0 of 5 done"), "what is open still shows: {tree}");
    assert_eq!(Data { reviewed_months: Vec::new(), ..rt.state.data.clone() }, was);
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").reviewed_months, rt.state.data.reviewed_months);
    // A bill deleted since simply shows.
    let id = rt.state.data.bills.iter().find(|b| b.payee == "Cedar Mortgage" && b.date == on(10, 5)).unwrap().id;
    rt.update(move |s, _| { s.ask_delete_bill(id); s.confirm_delete_bill(); });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Finished Nov 20, 2026") && shows_text(&tree, "No bill is linked to Mortgage and Student Loan"), "{tree}");
    click(&mut rt, "overview/review/finish");
    assert!(rt.state.data.reviewed_months.is_empty() && !shows_text(&rt.accessibility_json(), "Finished"));
}

#[test]
fn a_month_that_isnt_over_can_be_read_and_noted_but_not_finished() {
    let mut rt = boxed_runtime(scene("overview-review-current"));
    frames(&mut rt, 5);
    assert!(rt.find("overview/review/finish").is_none() && rt.find("overview/review/note/edit").is_some());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "so far") && shows_text(&tree, "November isn\u{2019}t over. Its change shows once there are balances near Nov\u{a0}30. The nearest are from Nov 1, 2026."), "{tree}");
}

#[test]
fn a_note_is_kept_however_it_is_left() {
    let mut rt = start(full());
    let note = |rt: &Runtime<App>, m: u32| rt.state.data.reviewed_month(on(m, 1)).map(|r| r.note.clone()).unwrap_or_default();
    let write = |rt: &mut Runtime<App>, words: &str| {
        show(rt, "overview/review/note/edit");
        click(rt, "overview/review/note/edit");
        type_text(rt, words);
    };
    // Return is a line break. Escape leaves the field, then closes it, with the words kept.
    write(&mut rt, "Kept it up");
    press(&mut rt, Key::Enter);
    type_text(&mut rt, "Quote due");
    press_key(&mut rt, Key::Escape);
    assert!(rt.state.overview.review.note.is_some(), "the first press only leaves the field");
    press_key(&mut rt, Key::Escape);
    assert_eq!((note(&rt, 10).as_str(), rt.state.overview.review.note.is_some()), ("Kept it up\nQuote due", false));
    assert_eq!((rt.state.review_shown(), focused_key(&rt).as_deref()), (Some(on(10, 1)), Some("overview/review/note/edit")));
    // Done, another month, another screen, and quitting.
    write(&mut rt, ".");
    click(&mut rt, "overview/review/note/done");
    assert_eq!(note(&rt, 10), "Kept it up\nQuote due.");
    write(&mut rt, " More");
    rt.update(|s, tx| s.show_review_month(on(9, 1), tx));
    frames(&mut rt, 3);
    assert_eq!((note(&rt, 10).as_str(), note(&rt, 9).as_str()), ("Kept it up\nQuote due. More", ""));
    write(&mut rt, "September's");
    click(&mut rt, "nav/expenses");
    assert_eq!(note(&rt, 9), "September's");
    // A note opened from a row that leaves the page is kept too.
    rt.update(|s, tx| s.open_review(tx));
    frames(&mut rt, 3);
    write(&mut rt, "!");
    show(&mut rt, Row::CashFlow.key());
    click(&mut rt, Row::CashFlow.key());
    assert!(note(&rt, 10).ends_with("More!"));
    press_key(&mut rt, Key::Escape);
    // Emptied, it is gone, and nothing is left of it.
    show(&mut rt, "overview/review/note/edit");
    click(&mut rt, "overview/review/note/edit");
    rt.key(KeyEvent { key: Key::Command('a'), mods: Mods::CMD });
    press(&mut rt, Key::Backspace);
    click(&mut rt, "overview/review/note/done");
    assert!(rt.state.data.reviewed_month(on(10, 1)).is_none());
}

#[test]
fn a_note_being_written_is_saved_on_quitting_and_has_a_limit() {
    let dir = TempDir::new("review-note");
    let mut app = App::new(full(), Some(store(&dir.0)), demo::today());
    app.overview.review.at = At::Open;
    let mut rt = boxed_runtime_at(app, crate::shell::MIN_WINDOW_SIZE);
    frames(&mut rt, 5);
    show(&mut rt, "overview/review/note/edit");
    click(&mut rt, "overview/review/note/edit");
    rt.paste("é".repeat(600));
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "500 of 500 characters"), "{}", rt.accessibility_json());
    assert!(rt.state.may_quit() || { settle(&mut rt); rt.state.may_quit() });
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").reviewed_months[0].note, "é".repeat(500));
}

#[test]
fn a_newer_moneys_book_is_read_and_not_changed() {
    let mut d = unfinished();
    d.level = crate::model::LEVEL + 1;
    let mut rt = start(d);
    let was = rt.state.data.clone();
    assert!(rt.find("overview/review/finish").is_none() && rt.find("overview/review/note").is_none(), "nothing to change, and no note to read");
    let tree = rt.accessibility_json();
    for row in [Row::Import, Row::Loans, Row::Income, Row::Balances] {
        assert!(has_state(node(&tree, row.key()).unwrap(), "disabled"), "{row:?}");
    }
    there_and_back(&mut rt, Row::CashFlow, |s| s.route == Route::CashFlow, |rt| press_key(rt, Key::Escape));
    assert_eq!(rt.state.data, was);
    let mut noted = full();
    noted.set_review_note(on(10, 1), "Quote due");
    noted.level = crate::model::LEVEL + 1;
    let rt = start(noted);
    assert!(shows_text(&rt.accessibility_json(), "Quote due") && rt.find("overview/review/note/edit").is_none());
}

#[test]
fn tab_goes_down_the_page_as_it_is_read() {
    let mut rt = boxed_runtime(scene("overview-review"));
    frames(&mut rt, 5);
    rt.update(|_, tx| tx.focus("overview/review/back", true));
    let mut seen = Vec::new();
    for _ in 0..9 {
        press(&mut rt, Key::Tab);
        frames(&mut rt, 2);
        seen.push(focused_key(&rt).unwrap_or_default());
    }
    let rows = [Row::Bills, Row::Loans, Row::Income, Row::Balances, Row::Spending, Row::Goals, Row::CashFlow, Row::Worth].map(|r| r.key().to_owned());
    assert_eq!(seen[..8], rows);
    assert_eq!(seen[8], "overview/review/note/edit");
}

/// Everything drawn and said, with its colours.
fn drawn(mut d: Data, worse: bool) -> Vec<(String, String)> {
    if worse {
        // Other amounts, and the other way round: short, more spent, net worth up.
        d.bills.iter_mut().filter(|b| b.date >= on(10, 1)).for_each(|b| b.amount = Money::from_cents(b.amount.cents() * 7 + 3));
        // Another goal is the nearest to its target.
        d.goals[0].target = Money::from_cents(1);
        d.snapshots.iter_mut().filter(|s| s.date > on(10, 1)).flat_map(|s| &mut s.balances).for_each(|b| b.amount = Money::from_cents(b.amount.cents() * 2 + 1));
    }
    let mut app = review(d);
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    frames(&mut rt, 10);
    let mut out: Vec<(String, String)> = rt.elements().into_iter().filter(|e| !e.exiting)
        .map(|e| (e.key.unwrap_or(e.path), format!("{:?} {:?} {:?}", e.text, e.text_color, e.rect.map(f32::round)))).collect();
    out.push(("said".into(), rt.accessibility_json().to_string()));
    out
}

#[test]
fn hidden_amounts_give_nothing_away() {
    let (a, b) = (drawn(full(), false), drawn(full(), true));
    let differ: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).take(4).collect();
    assert!(differ.is_empty() && a.len() == b.len(), "{differ:#?}");
    let said = &a.last().unwrap().1;
    for word in ["fell", "rose", "less than", "more than", "funded", "$", "5,029"] {
        assert!(!said.contains(word), "{word}: {said}");
    }
}
