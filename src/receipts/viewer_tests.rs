//! The viewer and the Receipts tab, clicked through the real app: paging, zooming, renaming,
//! removing, saving a copy, the keyboard, the filters and the export.

use rune::{Key as Press, KeyEvent};

use super::tests::{attach, draw, drafts, edit, home, open, save};
use super::viewer::Doing;
use crate::app::App;
use crate::books::receipts;
use crate::model::periods::Choice;
use crate::model::{BillId, Money};
use crate::testutil::{TempDir, focused_key, frames, node, press, saved, settle, shows_text, type_text};

type Runtime = rune::Runtime<App>;

/// The issue's example, attached: four files on three of the four HSA bills, on the tab.
fn example(tag: &str) -> (TempDir, Runtime, Vec<BillId>) {
    let (dir, mut rt, bills) = home(tag);
    for (bill, files) in [(0, &["a.pdf", "b.png"][..]), (1, &["c.pdf"]), (2, &["b.png"])] {
        edit(&mut rt, bills[bill]);
        attach(&mut rt, &dir, super::form::ATTACH, files);
        save(&mut rt);
    }
    rt.update(|s, tx| {
        s.expenses.tags.tags = vec!["HSA".into()];
        s.choose_spending_period(Choice::All(s.data.all_years(s.today)), tx);
        s.set_lower_tab(3);
        s.land_switch(tx);
    });
    draw(&mut rt);
    (dir, rt, bills)
}

fn first_file(rt: &Runtime, bill: BillId) -> String {
    crate::expenses::receipts_tab::file_key(rt.state.data.bill(bill).unwrap().files[0].id)
}

fn says(rt: &Runtime, words: &str) -> bool {
    shows_text(&rt.accessibility_json(), words)
}

fn viewer(rt: &Runtime) -> (usize, usize, bool) {
    let v = rt.state.receipts.viewer.as_ref().expect("open");
    (v.at, v.page, v.zoomed)
}

#[test]
fn the_tab_shows_the_issues_example_and_follows_every_filter() {
    let (_dir, mut rt, bills) = example("rv-tab");
    for words in ["Total for 4 bills: $549.11", "With receipts: $500.61", "Without receipts: $48.50", "4 files on 3 bills", "1 of 4 bills has no receipt"] {
        assert!(says(&rt, words), "{words}");
    }
    assert_eq!(rt.state.receipts.previews.ready(), 4);
    assert!(rt.find(&format!("expenses/receipts/attach-{}", bills[3])).is_some());
    // Another tag, a year without them, a category, utilities only.
    rt.update(|s, _| s.expenses.tags.tags = vec!["Fitness".into()]);
    frames(&mut rt, 2);
    assert_eq!((rt.state.receipt_list().files, rt.state.receipt_list().bills()), (0, 1));
    rt.update(|s, _| {
        s.expenses.tags.tags = vec!["HSA".into()];
        s.expenses.category = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id);
    });
    frames(&mut rt, 2);
    assert!(rt.state.receipt_list().bills() == 0 && says(&rt, "No Groceries bills tagged HSA"));
    press(&mut rt, Press::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.category.is_none() && rt.state.receipt_list().bills() == 4, "Escape clears the category first");
    rt.update(|s, _| s.set_expense_scope(crate::model::expenses::Scope::Utilities));
    assert_eq!(rt.state.receipt_list().bills(), 0);
    rt.update(|s, _| s.set_expense_scope(Default::default()));
    // A split bill counts its part under a category filter.
    rt.update(|s, _| {
        let other = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
        s.edit(|d| {
            let b = d.bills.iter_mut().find(|b| b.id == bills[0]).unwrap();
            b.splits = vec![crate::model::SplitLine { category: b.category, amount: Money::from_cents(20_000) }, crate::model::SplitLine { category: other, amount: Money::from_cents(1_604) }];
        });
        s.expenses.category = Some(other);
    });
    frames(&mut rt, 2);
    assert!(says(&rt, "Total for 1 bill: $16.04") && says(&rt, "of $216.04"));
}

#[test]
fn all_years_reaches_a_bill_added_outside_it() {
    let (_dir, mut rt, bills) = example("rv-years");
    rt.update(|s, _| s.edit(|d| d.bills.iter_mut().find(|b| b.id == bills[3]).unwrap().date = crate::model::Date::new(2019, 5, 1).unwrap()));
    frames(&mut rt, 2);
    assert_eq!(rt.state.receipt_list().bills(), 4);
    rt.click("expenses/period-button");
    frames(&mut rt, 30);
    rt.click("expenses/period-2026");
    frames(&mut rt, 30);
    assert_eq!(rt.state.receipt_list().bills(), 3);
    rt.click("expenses/period-button");
    frames(&mut rt, 30);
    rt.click("expenses/period-all");
    frames(&mut rt, 30);
    assert_eq!((rt.state.receipt_list().bills(), rt.state.unlanded), (4, 0));
    assert!(says(&rt, "All years"));
}

#[test]
fn a_tag_with_no_bill_in_the_period_is_kept_while_looking_through_all_years() {
    let (_dir, mut rt, _) = example("rv-other-years");
    rt.update(|s, tx| {
        s.expenses.tags.tags = vec!["HSA".into()];
        s.choose_spending_period(Choice::Year(2025), tx);
    });
    frames(&mut rt, 30);
    assert!(says(&rt, "Nothing tagged"));
    rt.click("expenses/tags-empty-years");
    frames(&mut rt, 30);
    assert_eq!((rt.state.receipt_list().bills(), rt.state.unlanded), (4, 0));
    assert!(rt.state.expenses.tags.is_active() && rt.state.expenses.lower == crate::expenses::Lower::Receipts);
    // A tag no bill has anywhere offers nothing that wouldn't help.
    rt.update(|s, tx| {
        s.expenses.tags.tags = vec!["nothing".into()];
        s.choose_spending_period(Choice::Year(2026), tx);
    });
    frames(&mut rt, 30);
    assert!(says(&rt, "Nothing tagged") && !says(&rt, "Show all years"));
}

#[test]
fn a_receipt_is_attached_from_the_tab_and_saved_at_once() {
    let (dir, mut rt, bills) = example("rv-attach");
    attach(&mut rt, &dir, &format!("expenses/receipts/attach-{}", bills[3]), &["c.pdf", "notes.txt"]);
    settle(&mut rt);
    assert!(says(&rt, "Attached 1 file to East Pier Pharmacy.") && says(&rt, "\u{201c}notes.txt\u{201d} isn\u{2019}t"));
    assert!(rt.state.receipt_list().without.is_empty());
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").bill(bills[3]).unwrap().files.len(), 1);
}

#[test]
fn the_viewer_pages_zooms_and_gives_the_focus_back() {
    let (_dir, mut rt, bills) = example("rv-page");
    let first = first_file(&rt, bills[0]);
    rt.update(|_, tx| tx.focus(first.clone(), true));
    frames(&mut rt, 2);
    press(&mut rt, Press::Enter);
    draw(&mut rt);
    assert!(says(&rt, "File 1 of 4") && says(&rt, "Page 1 of 3") && says(&rt, "Riverside Clinic"));
    assert!(says(&rt, "A saved copy isn\u{2019}t encrypted."));
    press(&mut rt, Press::PageDown);
    draw(&mut rt);
    rt.click("receipts/viewer/page-on");
    draw(&mut rt);
    assert_eq!(viewer(&rt), (0, 2, false));
    press(&mut rt, Press::PageDown);
    assert_eq!(viewer(&rt).1, 2, "the last page");
    rt.click("receipts/viewer/zoom");
    frames(&mut rt, 3);
    assert!(viewer(&rt).2 && says(&rt, "Fit"));
    press(&mut rt, Press::Right);
    draw(&mut rt);
    assert_eq!(viewer(&rt), (1, 0, false), "the next file starts at its first page, whole");
    assert!(!says(&rt, "Page 1 of"), "a picture has no pages");
    for _ in 0..6 {
        press(&mut rt, Press::Right);
    }
    assert_eq!(viewer(&rt).0, 3);
    rt.click("receipts/viewer/previous");
    frames(&mut rt, 2);
    assert_eq!(viewer(&rt).0, 2);
    press(&mut rt, Press::Escape);
    frames(&mut rt, 30);
    assert!(rt.state.receipts.viewer.is_none());
    assert_eq!(focused_key(&rt).as_deref(), Some(first.as_str()));
    assert!(rt.state.expenses.tags.is_active(), "Escape closed the viewer and nothing else");
}

#[test]
fn a_receipt_is_renamed_and_removed_from_the_tab() {
    let (dir, mut rt, bills) = example("rv-rename");
    let first = first_file(&rt, bills[0]);
    rt.click(&first);
    draw(&mut rt);
    rt.click("receipts/viewer/rename");
    frames(&mut rt, 4);
    type_text(&mut rt, "Invoice/March");
    press(&mut rt, Press::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.bill(bills[0]).unwrap().files[0].name, "Invoice March.pdf");
    assert!(rt.state.receipts.viewer.is_some(), "Return saved the name and left the viewer open");
    // Nothing typed is no name; Escape leaves the name as it was, then the viewer.
    rt.click("receipts/viewer/rename");
    frames(&mut rt, 4);
    rt.update(|s, _| *s.receipt_name_edit() = rune::TextEdit::new("  "));
    frames(&mut rt, 2);
    rt.click("receipts/viewer/rename-save");
    frames(&mut rt, 2);
    assert!(says(&rt, "Enter a name for the file."));
    press(&mut rt, Press::Escape);
    frames(&mut rt, 4);
    assert!(rt.state.receipts.viewer.as_ref().is_some_and(|v| v.doing == Doing::Looking));
    // Removing asks, with Cancel the answer to Return.
    rt.click("receipts/viewer/remove");
    frames(&mut rt, 4);
    press(&mut rt, Press::Enter);
    frames(&mut rt, 4);
    assert_eq!(rt.state.data.attachments().count(), 4);
    rt.click("receipts/viewer/remove");
    frames(&mut rt, 4);
    rt.click("receipts/viewer/remove-confirm");
    frames(&mut rt, 4);
    assert_eq!((rt.state.data.attachments().count(), viewer(&rt).0), (3, 0), "the next one takes its place");
    rt.state.flush();
    settle(&mut rt);
    assert_eq!(receipts::stored_in(&receipts::dir(&dir.0, "Home")).len(), 3);
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 3);
}

#[test]
fn from_the_form_changes_wait_for_save() {
    let (dir, mut rt, bills) = example("rv-form");
    edit(&mut rt, bills[0]);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/bill-dialog", "expenses/bill/receipts"));
    frames(&mut rt, 3);
    rt.click(&super::form::file_key(2));
    draw(&mut rt);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/bill").is_none() && shows_text(&tree, "File 2 of 2"), "the viewer has the form's place");
    rt.click("receipts/viewer/rename");
    frames(&mut rt, 4);
    type_text(&mut rt, "Till");
    rt.click("receipts/viewer/rename-save");
    frames(&mut rt, 3);
    rt.click("receipts/viewer/previous");
    frames(&mut rt, 3);
    rt.click("receipts/viewer/remove");
    frames(&mut rt, 4);
    rt.click("receipts/viewer/done");
    frames(&mut rt, 30);
    assert_eq!(drafts(&rt), ["Till.png"]);
    assert_eq!(rt.state.data.bill(bills[0]).unwrap().files.len(), 2, "the book is as it was");
    press(&mut rt, Press::Escape);
    settle(&mut rt);
    assert!(rt.state.expenses.form.is_none() && rt.state.data.bill(bills[0]).unwrap().files.len() == 2);
    edit(&mut rt, bills[0]);
    rt.update(|s, tx| s.view_form_receipt(1, tx));
    frames(&mut rt, 3);
    rt.click("receipts/viewer/remove");
    frames(&mut rt, 3);
    rt.click("receipts/viewer/done");
    frames(&mut rt, 30);
    save(&mut rt);
    assert_eq!(saved(&dir.0, "Home").bill(bills[0]).unwrap().files.len(), 1);
    assert_eq!(receipts::stored_in(&receipts::dir(&dir.0, "Home")).len(), 3);
}

#[test]
fn a_copy_is_saved_where_chosen_and_said_not_to_be_encrypted() {
    let (dir, mut rt, bills) = example("rv-copy");
    rt.click(&first_file(&rt, bills[1]));
    draw(&mut rt);
    rt.click("receipts/viewer/save");
    frames(&mut rt, 2);
    assert_eq!(rt.file_dialog().and_then(|(_, o)| o.file_name.clone()).as_deref(), Some("c.pdf"));
    let dest = dir.0.join("copy.pdf");
    rt.resolve_file_dialog(Some(dest.clone())).unwrap();
    settle(&mut rt);
    assert_eq!(std::fs::read(&dest).unwrap(), std::fs::read(dir.0.join("Picked/c.pdf")).unwrap());
    assert!(says(&rt, "Saved a copy to") && says(&rt, "It isn\u{2019}t encrypted."));
}

#[test]
fn a_missing_receipt_says_where_money_looked() {
    let (dir, mut rt, bills) = example("rv-missing");
    std::fs::remove_dir_all(receipts::dir(&dir.0, "Home")).unwrap();
    drop(rt);
    rt = open(&dir.0);
    rt.update(|s, tx| {
        s.expenses.tags.tags = vec!["HSA".into()];
        s.set_lower_tab(3);
        let id = s.data.bill(bills[1]).unwrap().files[0].id;
        s.view_tab_receipt(id, tx);
    });
    draw(&mut rt);
    assert!(says(&rt, "Receipt not found") && says(&rt, "Money looked in") && says(&rt, "Home Receipts"));
    assert!(says(&rt, "Save a copy"));
    rt.click("receipts/viewer/save");
    frames(&mut rt, 2);
    assert!(rt.file_dialog().is_none(), "there is nothing to save");
}

#[test]
fn hidden_amounts_cover_every_picture() {
    let (_dir, mut rt, bills) = example("rv-hidden");
    rt.update(|s, tx| s.set_hide_amounts(true, tx));
    frames(&mut rt, 3);
    assert!(!says(&rt, "549") && !says(&rt, "216"));
    rt.click(&first_file(&rt, bills[0]));
    frames(&mut rt, 3);
    assert!(says(&rt, "Receipts are covered while amounts are hidden"));
    rt.click("receipts/viewer/show-amounts");
    draw(&mut rt);
    assert!(says(&rt, "Page 1 of 3"));
    rt.update(|s, tx| {
        s.close_receipt(tx);
        s.set_hide_amounts(true, tx);
        s.open_receipt_export();
    });
    frames(&mut rt, 3);
    assert!(says(&rt, "Amounts are hidden in Money, but the files\u{2019} names and the list hold them in full."));
}

#[test]
fn the_receipts_shown_are_exported_to_a_folder() {
    let (dir, mut rt, _) = example("rv-export");
    rt.click("expenses/export-receipts");
    frames(&mut rt, 3);
    assert!(says(&rt, "4 files named by date, payee and amount.") && says(&rt, "Exported files aren\u{2019}t encrypted."));
    rt.click("receipts/export/submit");
    frames(&mut rt, 2);
    let out = dir.0.join("Out");
    std::fs::create_dir(&out).unwrap();
    rt.resolve_file_dialog(Some(out.clone())).unwrap();
    settle(&mut rt);
    assert!(rt.state.receipts.export.is_none() && says(&rt, "Exported 4 files and a list to Out."));
    let names: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(names.len(), 5, "{names:?}");
    assert!(names.contains(&"2026-03-14 Riverside Clinic $216.04.pdf".to_owned()) && names.contains(&"Home - Receipts.csv".to_owned()));
}

#[test]
fn the_keyboard_reaches_the_forms_receipts_in_their_order() {
    let (_dir, mut rt, bills) = example("rv-tabs");
    edit(&mut rt, bills[0]);
    rt.update(|_, tx| tx.focus("expenses/bill/note", true));
    frames(&mut rt, 2);
    let mut seen = Vec::new();
    for _ in 0..3 {
        rt.key(KeyEvent::from(Press::Tab));
        frames(&mut rt, 2);
        seen.extend(focused_key(&rt));
    }
    assert_eq!(seen, [super::form::ATTACH.to_owned(), super::form::file_key(1), super::form::file_key(2)]);
}

#[test]
fn removing_is_about_the_file_it_was_asked_of() {
    let (dir, mut rt, bills) = example("rw-next");
    let second = rt.state.data.bill(bills[0]).unwrap().files[1].id;
    rt.click(&first_file(&rt, bills[0]));
    draw(&mut rt);
    rt.click("receipts/viewer/remove");
    frames(&mut rt, 20);
    rt.click("receipts/viewer/next");
    frames(&mut rt, 20);
    if rt.find("receipts/viewer/remove-confirm").is_some() {
        rt.click("receipts/viewer/remove-confirm");
        settle(&mut rt);
    }
    rt.state.flush();
    assert!(saved(&dir.0, "Home").attachment(second).is_some());
}

#[test]
fn one_file_missing_of_two_says_where_money_looked() {
    let (dir, mut rt, bills) = example("rf-partial");
    let name = rt.state.data.bill(bills[0]).unwrap().files[0].stored_name().unwrap();
    std::fs::remove_file(receipts::dir(&dir.0, "Home").join(name)).unwrap();
    rt.state.look_for_receipts();
    draw(&mut rt);
    assert_eq!(rt.state.receipt_list().files_lost, 1);
    assert!(rt.state.receipt_list().lost.is_empty());
    assert!(says(&rt, "Home Receipts"));
}

#[test]
fn a_receipt_opened_from_a_split_bills_form_names_its_categories() {
    let (_dir, mut rt, bills) = example("rv-split-form");
    rt.update(|s, _| {
        let other = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
        s.edit(|d| {
            let b = d.bills.iter_mut().find(|b| b.id == bills[0]).unwrap();
            b.splits = vec![crate::model::SplitLine { category: b.category, amount: Money::from_cents(20_000) }, crate::model::SplitLine { category: other, amount: Money::from_cents(1_604) }];
        });
    });
    rt.update(|s, tx| {
        s.open_edit_bill_focused(bills[0], tx);
        s.view_form_receipt(1, tx);
    });
    let summary = crate::expenses::bill_category_summary(&rt.state.data, rt.state.data.bill(bills[0]).unwrap());
    assert!(summary.contains("Groceries"));
    assert_eq!(rt.state.shown_receipt().unwrap().category, summary);
}
