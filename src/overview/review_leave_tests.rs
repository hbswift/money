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
use crate::model::Data;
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
