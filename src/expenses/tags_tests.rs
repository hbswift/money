//! Headless tests for tags: typing them on a bill (Tab completes, Return saves), the filter
//! that applies to the whole screen, and tidying them in the Tags dialog.

use rune::{Key, Runtime};

use crate::app::{App, Route};
use crate::model::expenses::{Period, Scope};
use crate::model::tags::TagFilter;
use crate::model::{demo, demo_more};
use crate::testutil::{focused_key, frames, node, press, runtime, shows_text, type_text};

fn start() -> Runtime<App> {
    let mut rt = runtime(App::scene(demo_more::tagged(), Route::Expenses));
    rt.frame(0.0);
    rt
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

fn tags_text(rt: &Runtime<App>) -> String {
    rt.state.expenses.form.as_ref().map(|f| f.tags.edit.text.clone()).unwrap_or_default()
}

#[test]
fn tab_completes_a_tag_and_return_saves_the_bill() {
    let mut rt = start();
    let before = rt.state.data.bills.len();
    rt.update(|s, tx| {
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form {
            f.category = s.data.categories.iter().find(|c| c.name == "Transport").map(|c| c.id);
            f.amount.edit = rune::TextEdit::new("48.50");
        }
        tx.focus_when_shown("expenses/bill/tags", false);
    });
    frames(&mut rt, 3);
    type_text(&mut rt, "conf");
    assert!(shows_text(&rt.accessibility_json(), "Tab adds “conference”."));
    press(&mut rt, Key::Tab);
    assert_eq!(tags_text(&rt), "conference, ", "Tab took the offered tag");
    assert_eq!(focused_key(&rt).as_deref(), Some("input"), "and focus stayed in the field");
    // The caret is at the end: typing goes on from there.
    type_text(&mut rt, "RE");
    press(&mut rt, Key::Tab);
    assert_eq!(tags_text(&rt), "conference, reimbursable, ");
    type_text(&mut rt, "client  dinner");
    assert!(shows_text(&rt.accessibility_json(), "A new word is a new tag."));
    // Return still saves the bill, from the Tags field.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.data.bills.len(), before + 1);
    let saved = rt.state.data.bills.last().map(|b| b.tags.clone()).unwrap_or_default();
    assert_eq!(saved, ["conference", "reimbursable", "client dinner"]);

    // With nothing offered, Tab leaves the field as usual.
    rt.update(|s, tx| {
        s.open_add_bill();
        tx.focus_when_shown("expenses/bill/tags", false);
    });
    frames(&mut rt, 3);
    type_text(&mut rt, "zzz");
    press(&mut rt, Key::Tab);
    assert_eq!(tags_text(&rt), "zzz");
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/cancel"), "Tab moved on to the buttons");
}

#[test]
fn add_another_clears_the_tags_and_a_long_tag_is_refused() {
    let mut app = App::scene(demo_more::tagged(), Route::Expenses);
    app.open_add_bill();
    let before = app.data.bills.len();
    if let Some(f) = &mut app.expenses.form {
        f.category = app.data.categories.first().map(|c| c.id);
        f.amount.edit = rune::TextEdit::new("5");
        f.tags.edit = rune::TextEdit::new("x".repeat(41));
    }
    assert!(app.submit_bill_form_and_stay().is_none());
    assert_eq!(app.expenses.form.as_ref().and_then(|f| f.tags.error.clone()).as_deref(), Some("A tag can be at most 40 characters."));
    if let Some(f) = &mut app.expenses.form {
        f.tags.edit = rune::TextEdit::new("Reimbursable, one-off");
    }
    assert!(app.submit_bill_form_and_stay().is_some());
    assert_eq!(app.data.bills.len(), before + 1);
    assert_eq!(app.data.bills.last().map(|b| b.tags.clone()).unwrap_or_default(), ["reimbursable", "one-off"], "the spelling in use is kept");
    assert!(app.expenses.form.as_ref().is_some_and(|f| f.tags.edit.text.is_empty()), "everything but the date and category is cleared");
}

#[test]
fn the_tag_filter_applies_to_every_figure_the_chart_and_the_list() {
    let mut rt = start();
    let all_total = name_of(&rt, "expenses/total");
    // Tick a tag in the toolbar's menu; it stays open for more.
    rt.click("expenses/tags-menu-trigger");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.tags_menu);
    rt.click("expenses/tag-pick-reimbursable");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.tags_menu, "ticking leaves the menu open");
    assert_eq!(rt.state.expenses.tags.tags, ["reimbursable"]);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(!rt.state.expenses.tags_menu);

    let d = &rt.state.data;
    let filter = TagFilter { tags: vec!["reimbursable".into()], all: false };
    let shown = d.tagged(&filter);
    let year = Period::year(2026);
    let total = shown.total(year, Scope::All);
    assert!(!total.is_zero() && total != d.total(year, Scope::All));
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", total.format("$")));
    assert_ne!(name_of(&rt, "expenses/total"), all_total);
    // The toolbar says how many of the year's bills show, and one tag shows its all-years total.
    let (n, of) = (shown.bills_in(year, Scope::All).count(), d.bills_in(year, Scope::All).count());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("{n} of {of} bills in 2026")), "{n} of {of}");
    let all_years = d.tag_total("reimbursable", Scope::All);
    assert_eq!(name_of(&rt, "expenses/tag-total"), format!("“reimbursable” in all years: {}", all_years.total.format("$")));
    assert!(shows_text(&tree, &format!("{n} bills in 2026 · newest first")));
    assert!(node(&tree, "expenses/average").is_none());

    // A second tag: any of them, then all of them.
    rt.update(|s, _| s.toggle_tag_filter("conference"));
    frames(&mut rt, 2);
    let any = rt.state.data.tagged(&rt.state.expenses.tags).total(year, Scope::All);
    assert_eq!(any, total, "every conference bill is reimbursable too");
    assert!(node(&rt.accessibility_json(), "expenses/average").is_some(), "two tags: the average is back");
    rt.click("expenses/tags-menu-trigger");
    frames(&mut rt, 3);
    rt.click("expenses/tags-all");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.tags.all);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    let both = rt.state.data.tagged(&rt.state.expenses.tags).total(year, Scope::All);
    assert!(both < total && !both.is_zero());
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", both.format("$")));
    // "Show all bills" puts everything back.
    rt.click("expenses/tags-menu-trigger");
    frames(&mut rt, 3);
    rt.click("expenses/tags-clear");
    frames(&mut rt, 30);
    assert!(!rt.state.expenses.tags.is_active() && !rt.state.expenses.tags_menu);
    assert_eq!(name_of(&rt, "expenses/total"), all_total);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_year_without_the_tag_says_so_and_offers_the_way_out() {
    let mut rt = start();
    rt.update(|s, _| {
        s.toggle_tag_filter("kitchen remodel");
        s.set_expense_year(2025);
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Nothing tagged in 2025"));
    assert!(shows_text(&tree, "Across all years it has 5 bills"));
    rt.click("expenses/tags-empty-clear");
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.tags.is_active());
    assert!(node(&rt.accessibility_json(), "expenses/tags-empty").is_none());
}

#[test]
fn tags_are_renamed_merged_and_deleted_in_the_tags_dialog() {
    let mut rt = start();
    let bills = rt.state.data.bills.len();
    let conference = rt.state.data.tag_total("conference", Scope::All).bills;
    let reimbursable = rt.state.data.tag_total("reimbursable", Scope::All).bills;
    rt.update(|s, _| {
        s.toggle_tag_filter("conference");
        s.open_tags();
    });
    frames(&mut rt, 3);
    // Menu commands wait while it's open.
    assert!(crate::menu::dialog_open(&rt.state));
    rt.click("expenses/tag-conference/rename");
    frames(&mut rt, 3);
    // The name is selected: typing replaces it. Renaming onto a tag that exists is a merge,
    // and the dialog says so before it happens.
    rt.update(|_, tx| tx.focus("expenses/tag-rename/name", false));
    frames(&mut rt, 1);
    rt.update(|s, _| {
        if let Some(super::TagsDialog::Rename { name, .. }) = &mut s.expenses.tags_dialog {
            name.edit = rune::TextEdit::new("Reimbursable");
        }
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "already exists"));
    assert!(node(&tree, "expenses/tag-rename/submit").is_some_and(|n| n["name"] == "Merge tags"));
    rt.click("expenses/tag-rename/submit");
    frames(&mut rt, 3);
    let d = &rt.state.data;
    assert_eq!(d.tag_total("conference", Scope::All).bills, 0);
    assert_eq!(d.tag_total("reimbursable", Scope::All).bills, reimbursable.max(conference), "the conference bills were all reimbursable already");
    assert_eq!(rt.state.expenses.tags.tags, ["reimbursable"], "the filter follows the tag");
    assert!(rt.state.is_dirty() || !rt.state.saves());
    assert!(matches!(rt.state.expenses.tags_dialog, Some(super::TagsDialog::List)), "back to the list");

    // Delete takes the tag off its bills; the bills stay. Return confirms.
    rt.click("expenses/tag-vacation 2027/delete");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "It comes off 1 bill."));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.bills.len(), bills);
    assert!(rt.state.data.tags().iter().all(|t| t.name != "vacation 2027"));
    // A name with a comma is refused.
    rt.update(|s, _| {
        s.open_rename_tag("kitchen remodel");
        if let Some(super::TagsDialog::Rename { name, .. }) = &mut s.expenses.tags_dialog {
            name.edit = rune::TextEdit::new("kitchen, remodel");
        }
        s.submit_rename_tag();
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "A tag can't contain a comma."));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.tags_dialog.is_none(), "Done closes the dialog");
}

#[test]
fn a_book_without_tags_shows_no_tags_control_or_column() {
    let mut rt = runtime(App::scene(demo::data(), Route::Expenses));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-menu-trigger").is_none());
    assert!(!shows_text(&tree, "Tags"));
}
