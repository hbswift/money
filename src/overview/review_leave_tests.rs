//! Leaving the monthly review and coming back to something else: a posted CSV draft, a lock, another
//! book, and the shortcuts of the screen it opened.

use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::review_actions::{At, Row};
use super::review_tests::{click, on, press_key, show, start};
use super::scenes_review::{full, unfinished};
use crate::app::{App, Route};
use crate::books::folder;
use crate::books::lock_tests::{launch, with_private};
use crate::books::vault::Vault;
use crate::expenses::View;
use crate::model::csv_import::ReviewAction;
use crate::model::{Data, Money};
use crate::testutil::{DT, TempDir, boxed_runtime_at, focused_key, frames, saved, settle, shows_text, type_text};

fn command(rt: &mut Runtime<App>, c: char) {
    rt.key(KeyEvent { key: Key::Command(c), mods: Mods::CMD });
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    frames(rt, 30);
}

#[test]
fn a_posted_draft_comes_back_to_the_month_it_was_opened_from() {
    for by_keys in [false, true] {
        let mut d = unfinished();
        let category = d.categories[0].id;
        let rows = d.import.draft.as_ref().unwrap().rows.iter().map(|r| r.id).collect();
        d.step_import_draft(ReviewAction::SetCategoryRows { rows, category }, crate::model::demo::today()).unwrap();
        let mut rt = start(d);
        assert!(shows_text(&rt.accessibility_json(), "To do. 3 transactions from October ready to add"), "{}", rt.accessibility_json());
        assert!(shows_text(&rt.accessibility_json(), "Spent: $4,719.30. 19 bills"));
        show(&mut rt, Row::Import.key());
        click(&mut rt, Row::Import.key());
        click(&mut rt, "import/footer/review-post");
        click(&mut rt, "import/post/confirm");
        assert!(!rt.state.has_import_draft() && rt.state.route == Route::Expenses && rt.state.expenses.view == View::Spending);
        assert!(shows_text(&rt.accessibility_json(), "Imported 5"), "Expenses says what was added");
        if by_keys { press_key(&mut rt, Key::Escape) } else { click(&mut rt, "review/return") }
        assert_eq!((rt.state.review_shown(), focused_key(&rt).as_deref()), (Some(on(10, 1)), Some(Row::Bills.key())));
        assert!(rt.find(Row::Import.key()).is_none(), "its row is gone");
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "Spent: $4,869.10. 22 bills") && shows_text(&tree, "0 of 4 done"), "{tree}");
    }
}

#[test]
fn a_screens_own_shortcut_ends_the_review_it_was_opened_from() {
    for (row, key) in [(Row::Spending, '3'), (Row::CashFlow, '4'), (Row::Worth, '2'), (Row::Goals, '5')] {
        let mut rt = start(full());
        show(&mut rt, row.key());
        click(&mut rt, row.key());
        assert!(rt.find("review/return").is_some());
        command(&mut rt, key);
        assert!(!rt.state.review_waits() && rt.find("review/return").is_none(), "{row:?}");
        assert!(rt.state.expenses.drill.is_none() && rt.state.cashflow.drill.is_none() && rt.state.back_step().is_none(), "{row:?}");
    }
    // So does Manage books in the sidebar's menu.
    let mut rt = start(full());
    show(&mut rt, Row::CashFlow.key());
    click(&mut rt, Row::CashFlow.key());
    click(&mut rt, "books/switcher-trigger");
    click(&mut rt, "books/menu/manage");
    assert!(rt.state.route == Route::Settings && !rt.state.review_waits() && rt.state.back_step().is_none());
    // One that only opens something over the screen leaves the way back.
    let mut rt = start(full());
    show(&mut rt, Row::CashFlow.key());
    click(&mut rt, Row::CashFlow.key());
    command(&mut rt, 'i');
    press_key(&mut rt, Key::Escape);
    assert!(rt.state.cashflow.form.is_none() && rt.state.review_waits());
}

#[test]
fn the_open_reminders_show_whichever_list_was_chosen_before() {
    let mut app = super::scenes_review::review(unfinished());
    app.expenses.reminder_filter = crate::expenses::recurring::Filter::Paused;
    let mut rt = boxed_runtime_at(app, crate::shell::MIN_WINDOW_SIZE);
    frames(&mut rt, 5);
    show(&mut rt, Row::Bills.key());
    click(&mut rt, Row::Bills.key());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Municipal Water") && shows_text(&tree, "Fiberlink"), "{tree}");
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)));
    assert!(rt.state.expenses.reminder_filter == crate::expenses::recurring::Filter::Paused, "and it is back on leaving");
}

#[test]
fn the_dates_compared_before_are_back_after_a_breakdown() {
    for leave in [|rt: &mut Runtime<App>| press_key(rt, Key::Escape), |rt: &mut Runtime<App>| click(rt, "nav/networth"), |rt: &mut Runtime<App>| command(rt, '2')] {
        let mut rt = start(full());
        let id = |m: u32| rt.state.data.snapshot_on(on(m, 1)).map(|s| s.id);
        let (aug, sep, oct) = (id(8), id(9), id(10));
        rt.update(move |s, _| (s.networth.compare.from, s.networth.compare.to) = (aug, sep));
        show(&mut rt, Row::Worth.key());
        click(&mut rt, Row::Worth.key());
        assert_eq!(rt.state.networth.compare.from, oct);
        leave(&mut rt);
        assert_eq!((rt.state.networth.compare.from, rt.state.networth.compare.to), (aug, sep));
    }
}

#[test]
fn a_long_list_of_months_opens_at_the_one_shown() {
    let mut d = full();
    d.bills[0].date = crate::model::Date::new(2011, 1, 5).unwrap();
    let mut rt = start(d);
    rt.update(|s, tx| s.show_review_month(crate::model::Date::new(2017, 3, 1).unwrap(), tx));
    frames(&mut rt, 3);
    click(&mut rt, "overview/review/month-button");
    let (_, y) = rt.find("overview/review/month-2017-03").unwrap();
    assert!((60.0..crate::shell::MIN_WINDOW_SIZE.1).contains(&y), "{y}");
    click(&mut rt, "overview/review/month-2017-02");
    assert_eq!(rt.state.review_shown(), crate::model::Date::new(2017, 2, 1));
}

#[test]
fn a_budgets_bills_go_back_to_budgets_first() {
    let mut rt = start(full());
    show(&mut rt, Row::Spending.key());
    click(&mut rt, Row::Spending.key());
    rt.update(|s, tx| { s.set_expenses_view(View::Budgets); s.land_switch(tx); });
    frames(&mut rt, 3);
    let gas = rt.state.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
    let row = format!("expenses/budget-monthly-{gas}");
    let key = row.clone();
    rt.update(move |_, tx| tx.scroll_center_in_instant("expenses/page", key));
    frames(&mut rt, 3);
    click(&mut rt, &row);
    assert!(rt.state.expenses.view == View::Spending && rt.state.review_waits());
    press_key(&mut rt, Key::Escape);
    assert!(rt.state.expenses.view == View::Budgets && rt.state.review_waits());
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)));
}

#[test]
fn a_draft_opens_on_all_its_rows_and_a_saved_one_comes_back() {
    let mut rt = start(unfinished());
    rt.state.import.filter.bucket = Some(crate::model::csv_import::RowBucket::Skipped);
    show(&mut rt, Row::Import.key());
    click(&mut rt, Row::Import.key());
    assert!(shows_text(&rt.accessibility_json(), "Garden Centre"), "{}", rt.accessibility_json());
    rt.update(|s, _| s.import.draft_saved = true);
    frames(&mut rt, 5);
    assert!(shows_text(&rt.accessibility_json(), "Back to monthly review"));
    click(&mut rt, "import/draft-saved/expenses");
    assert!(rt.state.has_import_draft() && !rt.state.import.open);
    assert_eq!((rt.state.review_shown(), focused_key(&rt).as_deref()), (Some(on(10, 1)), Some(Row::Import.key())));
}

#[test]
fn reminders_say_how_many_were_answered_and_skipped() {
    let mut d = full();
    let due: Vec<_> = d.reminders.iter().flat_map(|r| r.resolved.iter().chain(&[]).map(|x| (r.id, x.occurrence, r.date_of(x.occurrence)))).filter(|(.., on)| on.month() == 10 && on.year() == 2026).collect();
    assert_eq!(due.len(), 3);
    for (i, words) in ["Done. 2 reminders answered, 1 skipped", "Done. 1 reminder answered, 2 skipped", "Done. 3 reminders skipped"].iter().enumerate() {
        let (id, occurrence, _) = due[i];
        d.reminders.iter_mut().find(|r| r.id == id).unwrap().resolved.iter_mut().find(|x| x.occurrence == occurrence).unwrap().bill = None;
        assert!(shows_text(&start(d.clone()).accessibility_json(), words), "{words}");
    }
}

#[test]
fn a_gap_between_the_two_snapshots_leaves_the_change_whole() {
    let mut d = full();
    let some = d.snapshot_on(on(10, 1)).unwrap().balances.iter().take(3).cloned().collect();
    d.upsert_snapshot(on(10, 15), "", some);
    let tree = start(d).accessibility_json();
    assert!(shows_text(&tree, "3,517.31. Oct 1 to Nov 1") && !shows_text(&tree, "incomplete"), "{tree}");
    assert!(shows_text(&tree, "8 accounts have no balance on a date between the two, so Money can\u{2019}t say why they changed."), "{tree}");
}

#[test]
fn halfway_through_this_month_its_first_day_is_asked_for() {
    for (today, asked) in [(on(11, 5), on(11, 5)), (on(11, 15), on(11, 1))] {
        let mut d = full();
        d.snapshots.retain(|s| s.date <= on(10, 1));
        d.prune_paid_in();
        let mut app = super::scenes_review::review(d);
        app.today = today;
        app.overview.review.month = Some(on(11, 1));
        let mut rt = boxed_runtime_at(app, crate::shell::MIN_WINDOW_SIZE);
        frames(&mut rt, 5);
        show(&mut rt, Row::Worth.key());
        click(&mut rt, Row::Worth.key());
        assert_eq!(rt.state.networth.update.as_ref().unwrap().date.date(), Some(asked));
        // Its end is still to come: nothing more to record there, and the focus goes to the first row.
        click(&mut rt, "networth/update/submit");
        if asked != today {
            assert!(rt.state.networth.update.is_some(), "every amount is empty");
            let key = format!("networth/update/amount-{}", rt.state.data.accounts[0].id);
            rt.update(move |_, tx| tx.focus(key, true));
            type_text(&mut rt, "6500");
            click(&mut rt, "networth/update/submit");
        }
        assert!(rt.find(Row::Worth.key()).is_none() && rt.find(Row::Balances.key()).is_some());
        assert_eq!(focused_key(&rt).as_deref(), Some(Row::Bills.key()));
    }
}

#[test]
fn spending_the_same_as_before_reads_as_one_sentence() {
    let (october, september) = (Money::from_cents(5_000), Money::from_cents(7_000));
    for (now, words) in [(october, "$20.00 less than September, the same as October 2025"), (september, "The same as September, $20.00 more than October 2025")] {
        let mut d = Data::new_file();
        let category = d.categories[0].id;
        for (date, amount) in [(on(10, 3), now), (on(9, 3), september), (crate::model::Date::new(2025, 10, 3).unwrap(), october)] {
            d.add_bill(crate::model::expenses::BillInput { date, category, amount, payee: "Bakery".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        }
        let tree = start(d).accessibility_json();
        assert!(shows_text(&tree, words), "{words}: {tree}");
    }
}

#[test]
fn a_first_snapshot_is_asked_for_near_the_months_end() {
    let mut d = full();
    d.snapshots.clear();
    d.prune_paid_in();
    let mut rt = start(d);
    show(&mut rt, Row::Balances.key());
    click(&mut rt, Row::Balances.key());
    let form = rt.state.networth.update.as_ref().unwrap();
    assert_eq!(form.date.date(), Some(on(11, 1)), "today's are too late to stand for it");
}

#[test]
fn a_clock_put_back_while_this_month_shows_moves_to_the_month_it_is() {
    let mut rt = start(full());
    rt.update(|s, tx| s.show_review_month(on(11, 1), tx));
    frames(&mut rt, 3);
    show(&mut rt, "overview/review/note/edit");
    click(&mut rt, "overview/review/note/edit");
    type_text(&mut rt, "November's");
    rt.update(|s, _| s.today = on(10, 30));
    frames(&mut rt, 3);
    assert_eq!(rt.state.review_shown(), Some(on(10, 1)));
    assert!(shows_text(&rt.accessibility_json(), "so far"));
    assert!(rt.state.back_step() == Some(crate::back::Step::Review), "Escape is for the page, not a note that isn't on it");
    show(&mut rt, "overview/review/note/edit");
    click(&mut rt, "overview/review/note/edit");
    type_text(&mut rt, "October's");
    click(&mut rt, "overview/review/note/done");
    let note = |m: u32| rt.state.data.reviewed_month(on(m, 1)).unwrap().note.as_str();
    assert_eq!((note(10), note(11)), ("October's", "November's"));
}

/// The sentence under "Why net worth…" for one account with `paid` in and `growth`, in cents.
#[test]
fn the_sentence_says_no_more_than_the_two_sums() {
    use crate::model::{AccountCategory, Balance};
    for (paid, growth, words) in [
        (100, -100, "Deposits and payments added as much as growth and costs took away."),
        (-100, 100, "Growth after costs added as much as was taken out."),
        (0, 0, "Deposits and payments came to zero, and so did growth and costs."),
        (200, -100, "Deposits and payments added more than growth and costs took away."),
        (100, -200, "Growth and costs took away more than deposits and payments added."),
        (-200, 100, "More was taken out than growth after costs added."),
        (0, 100, "All of it is growth and costs."),
    ] {
        let mut d = Data::new_file();
        let account = d.add_account("Savings", AccountCategory::Cash);
        for (day, cents) in [(on(10, 1), 100_000), (on(11, 1), 100_000 + paid + growth)] {
            d.upsert_snapshot(day, "", vec![Balance { account, amount: Money::from_cents(cents), by: Default::default() }]);
        }
        let (a, b) = (d.snapshots[0].id, d.snapshots[1].id);
        d.set_paid_in(account, a, b, Some(Money::from_cents(paid)), None);
        assert!(shows_text(&start(d).accessibility_json(), words), "{words}");
    }
}

fn write_note(rt: &mut Runtime<App>, words: &str) {
    rt.update(|s, tx| s.open_review(tx));
    frames(rt, 5);
    show(rt, "overview/review/note/edit");
    click(rt, "overview/review/note/edit");
    type_text(rt, words);
}

#[test]
fn a_note_being_written_is_kept_when_the_book_locks_or_another_opens() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let month = rt.state.review_month();
    write_note(&mut rt, "Before the lock");
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked() && rt.find("review/return").is_none());
    assert!(!shows_text(&rt.accessibility_json(), "Before the lock"));
    rt.update(|s, _| {
        s.books.locked.as_mut().unwrap().password = crate::ui::PasswordDraft::holding("hunter2");
        s.submit_unlock();
    });
    settle(&mut rt);
    assert_eq!(rt.state.data.reviewed_month(month).unwrap().note, "Before the lock");
    write_note(&mut rt, ", and after");
    rt.update(|s, _| s.switch_book("Home"));
    settle(&mut rt);
    assert_eq!((rt.state.book.as_deref(), rt.state.overview.review.at, rt.state.data.reviewed_months.len()), (Some("Home"), At::Closed, 0));
    // The other way, to a file that can be read.
    write_note(&mut rt, "Home's own");
    rt.update(|s, _| s.switch_book("Private"));
    settle(&mut rt);
    assert_eq!(rt.state.data.reviewed_month(month).unwrap().note, "Before the lock, and after");
    assert_eq!(saved(&dir.0, "Home").reviewed_month(month).unwrap().note, "Home's own");
}

/// An imported, a copied and an older book.
#[test]
fn a_copy_of_the_book_has_its_notes_and_an_older_book_has_none() {
    let dir = TempDir::new("review-copy");
    let mut d = full();
    d.set_review_note(on(10, 1), "Quote due\nand one more");
    d.set_review_finished(on(9, 1), Some(on(10, 2)));
    folder::create(&dir.0, "Home", &d).unwrap();
    let copy = folder::read(&folder::book_path(&dir.0, "Home")).unwrap();
    assert_eq!(copy.reviewed_months, d.reviewed_months);
    let mut old = serde_json::to_value(Data::new_file()).unwrap();
    old["level"] = 2.into();
    assert!(old.get("reviewed_months").is_none());
    assert!(serde_json::from_value::<Data>(old).unwrap().reviewed_months.is_empty());
}
