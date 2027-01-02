//! Attaching receipts by clicking through the real app over a real book in a temp folder:
//! chosen, dropped, pasted, refused, cancelled, saved, missing and back.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune::{ClipboardContent, Key as Press, KeyEvent, Mods, Runtime};

use super::draw::tests::{Fake, png};
use crate::app::{App, Route};
use crate::books::receipts::{self, Lost};
use crate::expenses::Lower;
use crate::model::attachments::tests::example;
use crate::model::periods::Choice;
use crate::model::{BillId, Data};
use crate::testutil::{TempDir, frames, focused_key, node, press, runtime, saved, settle, shows_text, start, type_text};

pub fn pdf(text: &str) -> Vec<u8> {
    format!("%PDF-1.4 {text}").into_bytes()
}

/// A book called Home in a folder of its own, holding the issue's bills without receipts, and
/// beside it files to attach: `a.pdf` (three pages), `b.png`, `c.pdf` and `notes.txt`.
pub fn home(tag: &str) -> (TempDir, Runtime<App>, Vec<BillId>) {
    let dir = TempDir::new(tag);
    let (mut d, bills) = example();
    d.bills.iter_mut().for_each(|b| b.files.clear());
    crate::books::folder::create(&dir.0, "Home", &d).unwrap();
    let picked = dir.0.join("Picked");
    std::fs::create_dir(&picked).unwrap();
    for (name, bytes) in [("a.pdf", pdf("pages=3")), ("b.png", png(60, 90)), ("c.pdf", pdf("other")), ("notes.txt", b"hello".to_vec())] {
        std::fs::write(picked.join(name), bytes).unwrap();
    }
    let rt = open(&dir.0);
    (dir, rt, bills)
}

/// The app as `main` starts it over `root`, on Expenses.
pub fn open(root: &Path) -> Runtime<App> {
    let mut app = start(root, Some("Home"));
    app.receipt_system = Arc::new(Fake);
    app.route = Route::Expenses;
    let mut rt = runtime(app);
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

pub fn picked(dir: &TempDir, names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|n| dir.0.join("Picked").join(n)).collect()
}

pub fn edit(rt: &mut Runtime<App>, bill: BillId) {
    rt.update(|s, tx| s.open_edit_bill_focused(bill, tx));
    frames(rt, 3);
}

/// Attach file, and `names` chosen in the system's dialog.
pub fn attach(rt: &mut Runtime<App>, dir: &TempDir, button: &str, names: &[&str]) {
    rt.update(|s, tx| {
        let to = if button.ends_with("bill/receipts/attach") { super::Target::Form } else { super::Target::Bill(BillId(button.rsplit('-').next().unwrap().parse().unwrap())) };
        s.choose_receipts(to, tx);
    });
    frames(rt, 2);
    assert!(rt.file_dialog_multiple(), "several at once");
    rt.resolve_file_dialog_files(Some(picked(dir, names))).unwrap();
    settle(rt);
    frames(rt, 2);
}

pub fn drafts(rt: &Runtime<App>) -> Vec<String> {
    rt.state.expenses.form.as_ref().map(|f| f.files.files.iter().map(|f| f.name.clone()).collect()).unwrap_or_default()
}

pub fn save(rt: &mut Runtime<App>) {
    rt.click("expenses/bill/submit");
    settle(rt);
    rt.state.flush();
    settle(rt);
}

fn on_disk(dir: &TempDir) -> usize {
    receipts::stored_in(&receipts::dir(&dir.0, "Home")).len()
}

/// Runs frames until every picture asked for has been drawn.
pub fn draw(rt: &mut Runtime<App>) {
    for _ in 0..60 {
        settle(rt);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
}

#[test]
fn files_wait_for_save_and_cancel_leaves_nothing() {
    let (dir, mut rt, bills) = home("rx-stage");
    edit(&mut rt, bills[0]);
    rt.click("expenses/bill/receipts/attach");
    frames(&mut rt, 2);
    rt.resolve_file_dialog_files(Some(picked(&dir, &["a.pdf", "b.png"]))).unwrap();
    settle(&mut rt);
    assert_eq!(drafts(&rt), ["a.pdf", "b.png"]);
    assert!(!receipts::dir(&dir.0, "Home").exists(), "nothing is written for a form that isn't saved");
    rt.click("expenses/bill/cancel");
    settle(&mut rt);
    assert!(rt.state.expenses.form.is_none() && !rt.state.is_dirty());
    assert!(!receipts::dir(&dir.0, "Home").exists());
    // Saved, they are the bill's, in the book and on disk.
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf", "b.png"]);
    save(&mut rt);
    assert!(rt.state.expenses.form.is_none());
    let book = saved(&dir.0, "Home");
    assert_eq!(book.bill(bills[0]).unwrap().files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.pdf", "b.png"]);
    assert_eq!(on_disk(&dir), 2);
    assert!(picked(&dir, &["a.pdf"])[0].exists(), "the original isn't touched");
    // And still there after quitting, with the originals gone.
    drop(rt);
    std::fs::remove_dir_all(dir.0.join("Picked")).unwrap();
    let mut rt = open(&dir.0);
    edit(&mut rt, bills[0]);
    draw(&mut rt);
    assert_eq!(drafts(&rt), ["a.pdf", "b.png"]);
    assert_eq!(rt.state.receipts.previews.ready(), 2, "both are drawn");
}

#[test]
fn what_cant_be_attached_is_said_and_nothing_typed_is_lost() {
    let (dir, mut rt, bills) = home("rx-refused");
    edit(&mut rt, bills[1]);
    rt.update(|_, tx| tx.focus("expenses/bill/note", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "typed");
    std::fs::write(dir.0.join("Picked/empty.pdf"), b"").unwrap();
    attach(&mut rt, &dir, super::form::ATTACH, &["notes.txt", "empty.pdf", "a.pdf", "gone.pdf"]);
    let tree = rt.accessibility_json();
    for words in ["\u{201c}notes.txt\u{201d} isn\u{2019}t a PDF, PNG, JPEG or HEIC file.", "\u{201c}empty.pdf\u{201d} is empty.", "Money couldn\u{2019}t read \u{201c}gone.pdf\u{201d}."] {
        assert!(shows_text(&tree, words), "{words}");
    }
    assert_eq!(drafts(&rt), ["a.pdf"], "the good one is there");
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf"]);
    assert!(shows_text(&rt.accessibility_json(), "is already on this bill"));
    assert_eq!(drafts(&rt).len(), 1);
    // A folder that can't be written: the bill stays in the form, with the reason.
    std::fs::write(receipts::dir(&dir.0, "Home"), "in the way").unwrap();
    save(&mut rt);
    let f = rt.state.expenses.form.as_ref().expect("the form stays open");
    assert!(f.note.edit.text.contains("typed") && f.files.files.len() == 1 && !f.files.busy());
    assert!(!f.files.problems.is_empty());
    assert!(saved(&dir.0, "Home").bill(bills[1]).unwrap().files.is_empty());
    std::fs::remove_file(receipts::dir(&dir.0, "Home")).unwrap();
    save(&mut rt);
    let b = saved(&dir.0, "Home").bill(bills[1]).unwrap().clone();
    assert!(b.files.len() == 1 && b.note.contains("typed"));
}

#[test]
fn files_can_be_dropped_on_the_form_and_pasted_in_and_out_of_a_field() {
    let (dir, mut rt, bills) = home("rx-paste");
    edit(&mut rt, bills[0]);
    let at = rt.find("expenses/bill/row-note").expect("the form");
    rt.drop_files(picked(&dir, &["a.pdf"]), Some(at));
    settle(&mut rt);
    assert_eq!(drafts(&rt), ["a.pdf"]);
    let image = || ClipboardContent::new("").with_image(rune::ClipboardImage::from_png(png(40, 40)).unwrap());
    // A screenshot while the amount has the focus, and with none of the fields focused.
    let amount = rt.state.expenses.form.as_ref().unwrap().amount.edit.text.clone();
    rt.update(|_, tx| tx.focus("expenses/bill/amount", true));
    frames(&mut rt, 2);
    rt.paste_content(image());
    settle(&mut rt);
    assert_eq!(drafts(&rt), ["a.pdf", "Screenshot.png"]);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, amount, "the amount is as it was");
    rt.update(|_, tx| tx.focus(super::form::ATTACH, true));
    frames(&mut rt, 2);
    rt.paste_content(ClipboardContent::new("").with_image(rune::ClipboardImage::from_png(png(41, 40)).unwrap()));
    settle(&mut rt);
    assert_eq!(drafts(&rt), ["a.pdf", "Screenshot.png", "Screenshot 2.png"]);
    for field in ["expenses/bill/payee", "expenses/bill/note", "expenses/bill/tags", "expenses/bill/amount", "expenses/bill/date", "expenses/bill/split/amt-1"] {
        if field.contains("split") {
            rt.update(|s, tx| s.start_bill_split(tx));
            frames(&mut rt, 3);
        }
        rt.update(|s, tx| {
            s.expenses.form.as_mut().unwrap().files.files.truncate(1);
            tx.focus(field, true);
        });
        frames(&mut rt, 2);
        // Files copied in Finder come with their names as text.
        rt.paste_content(ClipboardContent::new("b.png").with_files(picked(&dir, &["b.png"])));
        settle(&mut rt);
        assert_eq!(drafts(&rt), ["a.pdf", "b.png"], "{field}");
    }
    // Words, and a cell from a spreadsheet with its picture, are text in a field.
    rt.update(|s, tx| {
        s.expenses.form.as_mut().unwrap().splits = None;
        s.expenses.form.as_mut().unwrap().payee = Default::default();
        tx.focus("expenses/bill/payee", true);
    });
    frames(&mut rt, 2);
    rt.paste("Corner ");
    frames(&mut rt, 2);
    rt.paste_content(image_and("Shop"));
    frames(&mut rt, 2);
    let f = rt.state.expenses.form.as_ref().unwrap();
    assert_eq!((f.payee.edit.text.as_str(), f.files.files.len()), ("Corner Shop", 2));
    save(&mut rt);
    assert_eq!(saved(&dir.0, "Home").bill(bills[0]).unwrap().files.len(), 2);
}

fn image_and(text: &str) -> ClipboardContent {
    ClipboardContent::new(text).with_image(rune::ClipboardImage::from_png(png(42, 40)).unwrap())
}

#[test]
fn a_pasted_amount_still_replaces_a_hidden_one() {
    let (_dir, mut rt, bills) = home("rx-hidden-paste");
    rt.update(|s, _| s.hide_amounts = true);
    edit(&mut rt, bills[0]);
    rt.update(|s, tx| {
        let e = &mut s.expenses.form.as_mut().unwrap().amount.edit;
        e.set_caret(e.text.len());
        tx.focus("expenses/bill/amount", false);
    });
    frames(&mut rt, 2);
    rt.paste("75.00");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "75.00");
}

#[test]
fn add_another_saves_the_receipts_and_starts_the_next_bill_clean() {
    let (dir, mut rt, _) = home("rx-another");
    rt.update(|s, tx| s.open_add_bill_focused(tx));
    frames(&mut rt, 3);
    let health = rt.state.data.categories.iter().find(|c| c.name == "Health").map(|c| c.id);
    rt.update(|s, _| {
        let f = s.expenses.form.as_mut().unwrap();
        f.category = health;
        f.amount = crate::ui::AmountDraft::with_text("12");
    });
    attach(&mut rt, &dir, super::form::ATTACH, &["c.pdf"]);
    rt.key(KeyEvent { key: Press::Enter, mods: Mods::CMD });
    settle(&mut rt);
    frames(&mut rt, 3);
    let f = rt.state.expenses.form.as_ref().expect("the form stays");
    assert!(f.added.len() == 1 && f.files.files.is_empty());
    assert_eq!(focused_key(&rt).as_deref(), Some(crate::expenses::FIRST_FIELD), "at the first field again");
    assert_eq!(rt.state.data.bill(rt.state.expenses.form.as_ref().unwrap().added[0]).unwrap().files.len(), 1);
}

#[test]
fn the_bill_list_marks_bills_with_receipts_and_keeps_its_columns() {
    let (dir, mut rt, bills) = home("rx-clip");
    rt.update(|s, _| s.set_spending_period(Choice::Year(2026)));
    frames(&mut rt, 2);
    assert!(!shows_text(&rt.accessibility_json(), "1 receipt"));
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    frames(&mut rt, 30);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/bills/table"));
    frames(&mut rt, 4);
    assert!(shows_text(&rt.accessibility_json(), "1 receipt"));
    let chevrons: Vec<f32> = bills.iter().filter_map(|b| rt.find(&format!("expenses/bills/open-{b}"))).map(|e| e.0).collect();
    assert!(chevrons.len() > 2 && chevrons.iter().all(|x| *x == chevrons[0]), "{chevrons:?}");
}

#[test]
fn a_missing_folder_is_quiet_and_its_receipts_come_back_by_themselves() {
    let (dir, mut rt, bills) = home("rx-folder");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf", "b.png"]);
    save(&mut rt);
    let (live, away) = (receipts::dir(&dir.0, "Home"), dir.0.join("away"));
    let list = |rt: &Runtime<App>| {
        let l = rt.state.receipt_list();
        (l.files, l.with.len(), l.lost.len(), l.without.len())
    };
    rt.update(|s, _| {
        s.set_spending_period(Choice::Year(2026));
        s.expenses.tags.tags = vec!["HSA".into()];
        s.set_lower_tab(3);
    });
    settle(&mut rt);
    assert_eq!(list(&rt), (2, 1, 0, 3));
    // Gone while the book is open. Coming back to the window is when Money looks again.
    std::fs::rename(&live, &away).unwrap();
    let focus = |rt: &mut Runtime<App>| {
        rt.update(|s, tx| { crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx); });
        settle(rt);
    };
    focus(&mut rt);
    assert_eq!(list(&rt), (0, 0, 1, 3), "told apart from the bills that never had one");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 bill\u{2019}s receipt can\u{2019}t be found") && shows_text(&tree, "Home Receipts"), "and where Money looked");
    assert!(rt.state.notice.is_none());
    std::fs::rename(&away, &live).unwrap();
    focus(&mut rt);
    draw(&mut rt);
    assert_eq!(list(&rt), (2, 1, 0, 3), "put back, they show by themselves");
    assert_eq!(rt.state.receipts.previews.ready(), 2);
    // Quit without the folder: the book opens with no error and keeps its list.
    std::fs::rename(&live, &away).unwrap();
    drop(rt);
    let mut rt = open(&dir.0);
    assert!(rt.state.notice.is_none() && rt.state.data.attachments().count() == 2);
    rt.update(|s, _| s.edit(|d| d.bills[3].note = "edited".into()));
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 2);
    drop(rt);
    std::fs::rename(&away, &live).unwrap();
    let rt = open(&dir.0);
    assert!(rt.state.receipts.lost.is_empty());
}

#[test]
fn a_damaged_file_is_found_out_when_it_is_read_and_stays_so_until_it_is_right() {
    let (dir, mut rt, bills) = home("rx-damaged");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    let live = receipts::dir(&dir.0, "Home");
    let path = live.join(&receipts::stored_in(&live)[0]);
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, [b"%PDF-1.5".as_slice(), &good[8..]].concat()).unwrap();
    rt.update(|s, _| {
        s.set_spending_period(Choice::Year(2026));
        s.set_lower_tab(3);
    });
    draw(&mut rt);
    assert_eq!(rt.state.receipts.lost.values().collect::<Vec<_>>(), [&Lost::Damaged]);
    rt.update(|s, _| s.look_for_receipts());
    draw(&mut rt);
    assert_eq!(rt.state.receipts.lost.len(), 1, "its size says nothing is wrong, and it still is");
    std::fs::write(&path, good).unwrap();
    rt.update(|s, _| s.look_for_receipts());
    draw(&mut rt);
    assert!(rt.state.receipts.lost.is_empty());
    assert_eq!(rt.state.receipt_list().with.len(), 1);
}

#[test]
fn a_newer_book_shows_its_receipts_and_changes_none() {
    let (dir, mut rt, bills) = home("rx-newer");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    drop(rt);
    let path = crate::books::folder::book_path(&dir.0, "Home");
    let text = std::fs::read_to_string(&path).unwrap().replacen(&format!("\"level\": {}", crate::model::LEVEL), "\"level\": 99", 1);
    std::fs::write(&path, &text).unwrap();
    let mut rt = open(&dir.0);
    assert!(rt.state.read_only());
    edit(&mut rt, bills[0]);
    draw(&mut rt);
    assert_eq!(rt.state.receipts.previews.ready(), 1);
    rt.drop_files(picked(&dir, &["b.png"]), Some((590.0, 300.0)));
    settle(&mut rt);
    assert_eq!(drafts(&rt), ["a.pdf"], "nothing can be added");
    rt.update(|s, tx| s.view_form_receipt(1, tx));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "receipts/viewer/save").is_some() && node(&tree, "receipts/viewer/rename").is_none() && node(&tree, "receipts/viewer/remove").is_none());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn an_encrypted_book_keeps_no_picture_once_it_is_locked_even_one_being_drawn() {
    let (dir, mut rt, bills) = home("rx-lock");
    std::fs::write(dir.0.join("Picked/slow.pdf"), pdf("slow")).unwrap();
    rt.update(|s, _| {
        let job = crate::store::Job::SetPassword { name: "Home".into(), data: Box::new(s.data.clone()), current: None, new: Some(crate::books::crypt::Secret::new("one")) };
        s.send_job(job, crate::books::Busy::Securing("Home".into()));
    });
    settle(&mut rt);
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["b.png", "slow.pdf"]);
    save(&mut rt);
    assert!(receipts::stored_in(&receipts::dir(&dir.0, "Home")).iter().all(|n| n.ends_with(".enc")));
    rt.update(|s, _| {
        s.set_spending_period(Choice::Year(2026));
        s.set_lower_tab(3);
    });
    settle(&mut rt);
    std::thread::sleep(std::time::Duration::from_millis(60));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked());
    std::thread::sleep(std::time::Duration::from_millis(400));
    frames(&mut rt, 4);
    assert_eq!(rt.state.receipts.previews.ready(), 0, "the one being drawn came to nobody");
    assert!(rt.state.receipts.lost.is_empty() && rt.state.data.bills.is_empty());
}

#[test]
fn deleting_a_bill_says_how_many_receipts_go() {
    let (dir, mut rt, bills) = home("rx-delete");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, super::form::ATTACH, &["a.pdf", "b.png"]);
    save(&mut rt);
    rt.update(|s, _| s.ask_delete_bill(bills[0]));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Its 2 receipts go with it."));
    press(&mut rt, Press::Enter);
    rt.state.flush();
    settle(&mut rt);
    assert_eq!(on_disk(&dir), 0);
}

#[test]
fn a_book_without_receipts_never_gets_a_folder() {
    let (dir, mut rt, bills) = home("rx-none");
    edit(&mut rt, bills[0]);
    save(&mut rt);
    rt.update(|s, _| s.edit(|d: &mut Data| d.bills[0].note = "x".into()));
    rt.state.flush();
    assert!(!receipts::dir(&dir.0, "Home").exists());
    assert!(!std::fs::read_to_string(crate::books::folder::book_path(&dir.0, "Home")).unwrap().contains("\"files\""));
    assert_eq!(rt.state.expenses.lower, Lower::Bills);
}
