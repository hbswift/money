//! Headless tests for tags: the bill dialog's chip field (search or create, Tab and comma,
//! the arrows, Backspace, Esc, Return saving), the filter
//! that applies to the whole screen, and tidying them in the Tags dialog.

use rune::{Key, Runtime};

use crate::app::{App, Route};
use crate::model::expenses::{Period, Scope};
use crate::model::tags::TagFilter;
use super::tag_input::INPUT;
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

fn chips(rt: &Runtime<App>) -> Vec<String> {
    rt.state.expenses.form.as_ref().map(|f| f.tags.chips.clone()).unwrap_or_default()
}

fn typed(rt: &Runtime<App>) -> String {
    rt.state.expenses.form.as_ref().map(|f| f.tags.typed().to_owned()).unwrap_or_default()
}

/// The bill dialog open on a bill that can be saved, with the Tags field focused.
fn tagging() -> Runtime<App> {
    let mut rt = start();
    rt.update(|s, tx| {
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form {
            f.category = s.data.categories.iter().find(|c| c.name == "Transport").map(|c| c.id);
            f.amount.set_text("48.50");
        }
        tx.focus_when_shown(INPUT, false);
    });
    frames(&mut rt, 3);
    rt
}

fn comma(rt: &mut Runtime<App>) {
    press(rt, Key::Text(",".into()));
}

#[test]
fn typing_searches_tags_tab_makes_a_chip_and_return_saves_the_bill() {
    let mut rt = tagging();
    let before = rt.state.data.bills.len();
    // Nothing typed: no list, and the hint says what the field does.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Type to find a tag or make a new one."));
    assert!(rt.find("expenses/bill/tag-list").is_none());
    // Typing searches the book's tags: the match, and last the row that creates what was typed.
    type_text(&mut rt, "conf");
    assert!(rt.find("expenses/bill/tag-option-conference").is_some() && rt.find("expenses/bill/tag-create").is_some());
    assert!(shows_text(&rt.accessibility_json(), "Tab adds “conference”."));
    press(&mut rt, Key::Tab);
    assert_eq!((chips(&rt), typed(&rt).as_str()), (vec!["conference".to_owned()], ""), "Tab took the top match as a chip");
    assert_eq!(focused_key(&rt).as_deref(), Some("input"), "and focus stayed in the field");
    assert!(rt.find("expenses/bill/tag-conference").is_some(), "the chip is in the field");
    assert!(rt.find("expenses/bill/tag-list").is_none(), "the list went with the text");
    // Ignoring case, and never offering a tag the bill already has.
    type_text(&mut rt, "RE");
    assert!(rt.find("expenses/bill/tag-option-reimbursable").is_some());
    type_text(&mut rt, "IMB");
    press(&mut rt, Key::Tab);
    assert_eq!(chips(&rt), ["conference", "reimbursable"], "in the spelling the book uses");
    type_text(&mut rt, "Conference");
    assert!(rt.find("expenses/bill/tag-list").is_none(), "already on the bill: nothing to offer");
    press(&mut rt, Key::Tab);
    assert_eq!((chips(&rt).len(), typed(&rt).as_str()), (2, ""), "not added twice; the text is cleared");
    // A tag that doesn't exist: the only row creates it.
    type_text(&mut rt, "client  dinner");
    assert!(rt.find("expenses/bill/tag-create").is_some() && rt.find("expenses/bill/tag-option-conference").is_none());
    assert!(shows_text(&rt.accessibility_json(), "Tab creates “client dinner”."));
    // Return still saves the bill, from the Tags field, taking the text not yet a chip.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.data.bills.len(), before + 1);
    let saved = rt.state.data.bills.last().map(|b| b.tags.clone()).unwrap_or_default();
    assert_eq!(saved, ["conference", "reimbursable", "client dinner"]);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_comma_adds_the_literal_text_even_when_a_match_is_highlighted() {
    let mut rt = tagging();
    type_text(&mut rt, "a");
    assert!(rt.find("expenses/bill/tag-option-reimbursable").is_some());
    type_text(&mut rt, ",b,");
    assert_eq!(chips(&rt), ["a", "b"]);
    assert_eq!(typed(&rt), "");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.data.bills.last().unwrap().tags, ["a", "b"]);
}

#[test]
fn a_comma_the_arrows_and_backspace_work_the_field_without_the_mouse() {
    let mut rt = tagging();
    // A comma takes the book's spelling for an exact match.
    type_text(&mut rt, "REIMBURSABLE");
    comma(&mut rt);
    assert_eq!((chips(&rt), typed(&rt).as_str()), (vec!["reimbursable".to_owned()], ""));
    // A comma with nothing typed does nothing.
    comma(&mut rt);
    assert_eq!((chips(&rt).len(), typed(&rt).as_str()), (1, ""));
    // A new tag by comma: the only row is the one that creates it.
    type_text(&mut rt, "zzz");
    comma(&mut rt);
    assert_eq!(chips(&rt), ["reimbursable", "zzz"]);
    // The arrows move in the list: "re" now finds the two tags that contain it ("reimbursable"
    // is on the bill already), then the row that creates.
    type_text(&mut rt, "re");
    assert!(shows_text(&rt.accessibility_json(), "Tab adds “conference”. ↑ ↓ choose another."));
    press(&mut rt, Key::Down);
    assert!(shows_text(&rt.accessibility_json(), "Tab adds “kitchen remodel”."));
    press(&mut rt, Key::Down);
    assert!(shows_text(&rt.accessibility_json(), "Tab creates “re”."));
    press(&mut rt, Key::Down);
    assert!(shows_text(&rt.accessibility_json(), "Tab adds “conference”."), "round to the top again");
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Tab);
    assert_eq!(chips(&rt), ["reimbursable", "zzz", "re"], "the Create row, chosen with the arrows");
    assert_eq!(focused_key(&rt).as_deref(), Some("input"));
    // Backspace deletes text first; in the empty field it takes the last chip away.
    type_text(&mut rt, "ab");
    press(&mut rt, Key::Backspace);
    assert_eq!((chips(&rt).len(), typed(&rt).as_str()), (3, "a"));
    press(&mut rt, Key::Backspace);
    assert_eq!((chips(&rt).len(), typed(&rt).as_str()), (3, ""));
    press(&mut rt, Key::Backspace);
    assert_eq!(chips(&rt), ["reimbursable", "zzz"]);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    assert!(chips(&rt).is_empty() && rt.state.expenses.form.is_some(), "nothing more to take, nothing else happens");
    // With nothing typed Tab moves on, as in any field.
    press(&mut rt, Key::Tab);
    assert!(rt.state.expenses.form.as_ref().is_some_and(|f| f.note.edit.focused), "Tab went to Note");
    press(&mut rt, Key::Tab);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/receipts/attach"), "Tab moved on to the buttons");
}

#[test]
fn escape_shuts_the_list_first_and_the_dialog_after() {
    let mut rt = tagging();
    type_text(&mut rt, "re");
    assert!(rt.find("expenses/bill/tag-list").is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_some(), "the dialog stays");
    assert!(rt.find("expenses/bill/tag-list").is_none(), "the list is shut");
    assert_eq!(typed(&rt), "re", "what was typed is kept");
    // Tab with the list shut still takes the best match (the hint goes back to the plain one).
    assert!(shows_text(&rt.accessibility_json(), "Type to find a tag or make a new one."));
    // Typing opens it again.
    type_text(&mut rt, "i");
    assert!(rt.find("expenses/bill/tag-option-reimbursable").is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_some());
    // The second Esc is the dialog's.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(rt.state.expenses.form.is_none(), "Esc closed the dialog once the list was shut");
}

#[test]
fn a_row_can_be_clicked_and_a_chip_removed_with_its_x() {
    let mut rt = tagging();
    type_text(&mut rt, "re");
    assert!(rt.find("expenses/bill/tag-option-reimbursable").is_some() && rt.find("expenses/bill/tag-option-conference").is_some());
    rt.click("expenses/bill/tag-option-kitchen remodel");
    frames(&mut rt, 3);
    assert_eq!((chips(&rt), typed(&rt).as_str()), (vec!["kitchen remodel".to_owned()], ""));
    assert_eq!(focused_key(&rt).as_deref(), Some("input"), "the field keeps the focus for the next tag");
    type_text(&mut rt, "brand new");
    rt.click("expenses/bill/tag-create");
    frames(&mut rt, 3);
    assert_eq!(chips(&rt), ["kitchen remodel", "brand new"]);
    // The x on a chip takes it away; it is a named button, and not a Tab stop.
    let tree = rt.accessibility_json();
    let x = node(&tree, "expenses/bill/tag-kitchen remodel/remove").unwrap_or_else(|| panic!("the chip's x"));
    assert_eq!((x["role"].as_str(), x["name"].as_str()), (Some("button"), Some("Remove kitchen remodel")));
    rt.click("expenses/bill/tag-kitchen remodel/remove");
    frames(&mut rt, 3);
    assert_eq!(chips(&rt), ["brand new"]);
    assert_eq!(focused_key(&rt).as_deref(), Some("input"));
    press(&mut rt, Key::Tab);
    assert!(rt.state.expenses.form.as_ref().is_some_and(|f| f.note.edit.focused), "Tab skips the chips' x");
}

#[test]
fn command_return_adds_another_with_the_typed_tag_and_clears_the_field() {
    let mut rt = tagging();
    let before = rt.state.data.bills.len();
    type_text(&mut rt, "conf");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "Reimbursable");
    // Command-Return from the Tags field: saved, with the text not yet a chip taken as a tag
    // as it stands (in the spelling the book uses), and the dialog stays for the next bill.
    rt.key(rune::KeyEvent { key: Key::Enter, mods: rune::Mods::CMD });
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.bills.len(), before + 1);
    assert_eq!(rt.state.data.bills.last().map(|b| b.tags.clone()).unwrap_or_default(), ["conference", "reimbursable"]);
    let f = rt.state.expenses.form.as_ref().unwrap_or_else(|| panic!("the dialog stays open"));
    assert!(f.tags.chips.is_empty() && f.tags.typed().is_empty(), "everything but the date and category is cleared");
    assert_eq!(focused_key(&rt).as_deref(), Some(super::bill_form::FIRST_FIELD), "focus is back on the first field");
    // An edited bill opens with its tags as chips.
    let id = rt.state.data.bills.last().map(|b| b.id).unwrap_or_default();
    rt.update(move |s, _| {
        s.cancel_bill_form();
        s.open_edit_bill(id);
    });
    frames(&mut rt, 3);
    assert_eq!(chips(&rt), ["conference", "reimbursable"]);
    assert!(rt.find("expenses/bill/tag-conference").is_some() && rt.find("expenses/bill/tag-reimbursable").is_some());
}

#[test]
fn a_tag_too_long_is_refused_and_pasted_commas_make_chips() {
    let mut app = App::scene(demo_more::tagged(), Route::Expenses);
    app.open_add_bill();
    let before = app.data.bills.len();
    let long = "x".repeat(41);
    if let Some(f) = &mut app.expenses.form {
        f.category = app.data.categories.first().map(|c| c.id);
        f.amount.set_text("5");
        f.tags.typing.set_text(long.clone());
    }
    // Saving with it typed is refused, with why under the field; so is making it a chip.
    assert!(app.submit_bill_form_and_stay().is_none());
    assert_eq!(app.expenses.form.as_ref().and_then(|f| f.tags.typing.error.clone()).as_deref(), Some("A tag can be at most 40 characters."));
    let data = app.data.clone();
    if let Some(f) = &mut app.expenses.form {
        f.tags.typing.error = None;
        assert!(f.tags.take(&data, None), "the key was used");
        assert!(f.tags.chips.is_empty() && f.tags.typed() == long && f.tags.typing.error.is_some());
        // Pasted text with commas: every finished part is a chip, the rest stays to be typed on.
        f.tags.typing.set_text("Reimbursable, one-off,, conf");
        f.tags.changed(&data);
        assert_eq!((f.tags.chips.clone(), f.tags.typed()), (vec!["reimbursable".to_owned(), "one-off".to_owned()], "conf"));
        assert!(f.tags.typing.error.is_none());
        // A part too long stops there, with why.
        f.tags.typing.set_text(format!("{long}, b"));
        f.tags.changed(&data);
        assert!(f.tags.chips.len() == 2 && f.tags.typing.error.is_some());
        f.tags.typing.set_text("conf");
        f.tags.changed(&data);
    }
    assert!(app.submit_bill_form_and_stay().is_some());
    assert_eq!(app.data.bills.len(), before + 1);
    assert_eq!(app.data.bills.last().map(|b| b.tags.clone()).unwrap_or_default(), ["reimbursable", "one-off", "conf"], "the pending text is a tag as it stands, not its best match");
    assert!(app.expenses.form.as_ref().is_some_and(|f| f.tags.chips.is_empty() && f.tags.typed().is_empty()));
}

#[test]
fn a_tag_is_a_chip_in_the_list_the_tags_dialog_and_the_filter() {
    let mut rt = start();
    // The toolbar's filter names one chosen tag as its chip, several by their number.
    rt.update(|s, _| s.toggle_tag_filter("reimbursable"));
    frames(&mut rt, 2);
    let trigger = |rt: &Runtime<App>| {
        let tree = rt.accessibility_json();
        let menu = node(&tree, "expenses/tags-menu-trigger").unwrap_or_else(|| panic!("the Tags control")).clone();
        crate::testutil::find(&menu, &|n| n["role"] == "button").and_then(|n| n["name"].as_str()).unwrap_or_default().to_owned()
    };
    assert_eq!(trigger(&rt), "Tag: reimbursable", "named in words, drawn as the tag's chip");
    rt.update(|s, _| s.toggle_tag_filter("conference"));
    frames(&mut rt, 2);
    assert_eq!(trigger(&rt), "2 tags");
    // The Tags dialog lists each tag.
    rt.update(|s, _| s.open_tags());
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "kitchen remodel") && shows_text(&tree, "vacation 2027"));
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
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", total.format(crate::model::MoneyFmt::visible("$"))));
    assert_ne!(name_of(&rt, "expenses/total"), all_total);
    // The toolbar says how many of the year's bills show, and one tag shows its all-years total.
    let (n, of) = (shown.bills_in(year, Scope::All).count(), d.bills_in(year, Scope::All).count());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("{n} of {of} bills in 2026")), "{n} of {of}");
    let all_years = d.tag_total("reimbursable", Scope::All);
    assert_eq!(name_of(&rt, "expenses/tag-total"), format!("“reimbursable” in all years: {}", all_years.total.format(crate::model::MoneyFmt::visible("$"))));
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
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", both.format(crate::model::MoneyFmt::visible("$"))));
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
            name.set_text("Reimbursable");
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
            name.set_text("kitchen, remodel");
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

#[test]
fn only_what_was_offered_is_taken_in_place_of_what_was_typed() {
    use super::tag_input::TagsDraft;
    let mut d = demo::data();
    d.bills[0].tags = vec!["tax".into()];
    d.bills[1].tags = vec!["tax 2026".into()];
    d.bills[2].tags = vec!["reimbursable".into()];
    // Typed in full, a tag the bill already has: nothing is offered (not the longer tag that
    // starts the same), and Tab or a comma only clears the text.
    let mut t = TagsDraft::of(&["tax".to_owned()]);
    t.typing = crate::ui::TextDraft::new("Tax");
    assert!(t.search(&d).is_empty() && !t.list_open(&d));
    assert!(t.take(&d, None));
    assert_eq!((t.chips.as_slice(), t.typed()), (&["tax".to_owned()][..], ""));
    // The start of a tag, with the list up: the highlighted match is taken.
    let mut t = TagsDraft { typing: crate::ui::TextDraft::new("re"), ..TagsDraft::default() };
    assert!(t.list_open(&d) && t.take(&d, None));
    assert_eq!(t.chips, ["reimbursable"]);
    // The same with the list shut by Esc: nothing is offered, so what was typed is the tag.
    let mut t = TagsDraft { typing: crate::ui::TextDraft::new("re"), closed: true, ..TagsDraft::default() };
    assert!(!t.list_open(&d) && t.take(&d, None));
    assert_eq!(t.chips, ["re"]);
}

#[test]
fn a_paste_with_one_tag_too_long_keeps_only_what_isnt_a_chip_yet() {
    use super::tag_input::TagsDraft;
    let d = demo::data();
    let long = "x".repeat(41);
    let mut t = TagsDraft { typing: crate::ui::TextDraft::new(&format!("tax, {long}, fuel")), ..TagsDraft::default() };
    t.changed(&d);
    // "tax" is a chip and has left the text; the tag that can't be one stays, with why.
    assert_eq!(t.chips, ["tax"]);
    assert_eq!(t.typed(), format!("{long}, fuel"));
    assert!(t.typing.error.is_some());
    // The chip taken away, the long tag mended: "tax" doesn't come back from the text.
    t.remove("tax");
    t.typing = crate::ui::TextDraft::new("short, fuel");
    t.changed(&d);
    assert_eq!((t.chips.as_slice(), t.typed()), (&["short".to_owned()][..], "fuel"));
}

#[test]
fn a_row_is_taken_by_a_press_that_lasts_longer_than_a_frame() {
    // A real click: the button goes down, frames pass, it comes up. (`rt.click` does both at
    // once, and so can't tell whether the press itself shut the list under the pointer.)
    let mut rt = tagging();
    type_text(&mut rt, "re");
    for key in ["expenses/bill/tag-option-kitchen remodel", "expenses/bill/tag-create"] {
        if key.ends_with("create") {
            type_text(&mut rt, "brand new");
        }
        frames(&mut rt, 3);
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is on screen"));
        rt.pointer_move(x + 20.0, y + 10.0);
        rt.pointer_down(x + 20.0, y + 10.0);
        frames(&mut rt, 6);
        rt.pointer_up(x + 20.0, y + 10.0);
        frames(&mut rt, 3);
    }
    assert_eq!(chips(&rt), ["kitchen remodel", "brand new"]);
    assert_eq!(focused_key(&rt).as_deref(), Some("input"), "the field keeps the focus for the next tag");
}

#[test]
fn mending_a_tag_too_long_where_it_is_doesnt_move_the_caret() {
    use super::tag_input::TagsDraft;
    let d = demo::data();
    let long = "x".repeat(42);
    let mut t = TagsDraft { typing: crate::ui::TextDraft::new(&format!("food, {long}, rent")), ..TagsDraft::default() };
    t.changed(&d);
    assert_eq!((t.chips.as_slice(), t.typed()), (&["food".to_owned()][..], format!("{long}, rent").as_str()));
    // One x deleted from the long tag, the caret just after it: still too long, and the
    // text is left as it is under the caret (replacing it would send the caret to the end,
    // and the next Backspace into "rent").
    let mended = format!("{}, rent", "x".repeat(41));
    let mut edit = rune::TextEdit::new(&mended);
    edit.set_caret(41);
    t.typing.edit = edit;
    t.changed(&d);
    assert_eq!(t.typed(), mended);
    assert_eq!((t.typing.edit.anchor, t.typing.edit.focus), (41, 41), "the caret stays where the mending is");
}
