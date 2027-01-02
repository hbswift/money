//! What becomes of receipts as the book is left with something still going on: quitting, locking,
//! a dialog open.

use super::race_tests::protect;
use super::tests::{attach, draw, edit, home, open, pdf, picked, save};
use super::{Target, form};
use crate::books::folder::{self, book_path};
use crate::books::receipts;
use crate::model::household::household;
use crate::model::{Date, Money};
use crate::testutil::{TempDir, frames, saved, settle, type_text};

#[test]
fn quitting_waits_for_a_file_on_its_way_from_the_receipts_tab() {
    let (dir, mut rt, bills) = home("rr-tab-quit");
    rt.state.add_receipt_paths(Target::Bill(bills[0]), picked(&dir, &["a.pdf"]));
    std::fs::write(receipts::dir(&dir.0, "Home"), "blocked").unwrap();
    assert!(!rt.state.may_quit() && rt.state.receipts.problem.is_some(), "it stays to say so");
    std::fs::remove_file(receipts::dir(&dir.0, "Home")).unwrap();
    rt.state.add_receipt_paths(Target::Bill(bills[0]), picked(&dir, &["a.pdf"]));
    assert!(rt.state.may_quit());
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 1);
}

#[test]
fn quitting_says_first_that_a_readable_receipt_is_left() {
    let (dir, mut rt, bills) = home("rh-quit");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    let live = receipts::dir(&dir.0, "Home");
    let away = dir.0.join("away");
    let file = live.join(rt.state.data.attachments().next().unwrap().1.stored_name().unwrap());
    std::fs::rename(&live, &away).unwrap();
    protect(&mut rt);
    edit(&mut rt, bills[0]);
    std::fs::rename(&away, &live).unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    let cat=dir.0.join("Backups/catalog.json");
    std::fs::set_permissions(&cat, std::fs::Permissions::from_mode(0o000)).unwrap();
    rt.update(|s, tx| { crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx); });
    draw(&mut rt);
    assert!(rt.state.receipts.unprotected);
    let quit = rt.state.may_quit();
    std::fs::set_permissions(&cat, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(!quit || std::fs::read(&file).ok() != Some(pdf("pages=3")), "{:?}", rt.state.notice);
}

#[test]
fn a_bill_is_saved_as_the_book_locks_though_one_of_its_files_was_refused() {
    let (dir, mut rt, bills) = home("rh-read");
    protect(&mut rt);
    edit(&mut rt, bills[0]);
    rt.update(|_, tx| tx.focus("expenses/bill/note", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "typed");
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.state.add_receipt_paths(Target::Form, picked(&dir, &["a.pdf","notes.txt"]));
    rt.state.submit_bill_form();
    rt.update(|s, _| s.power_changed(rune::PowerEvent::WillSleep));
    go.send(()).unwrap();
    settle(&mut rt);
    let (d,_) = folder::read_with(&book_path(&dir.0,"Home"),folder::Access::Password("one")).unwrap();
    assert!(rt.state.is_locked());
    assert!(d.bill(bills[0]).unwrap().note.contains("typed"));
}

#[test]
fn staying_after_a_quit_that_took_too_long_keeps_a_receipt_encrypted_meanwhile() {
    let (dir, mut rt, bills) = home("rr-slow-quit");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    let (live, away) = (receipts::dir(&dir.0, "Home"), dir.0.join("away"));
    std::fs::rename(&live, &away).unwrap();
    protect(&mut rt);
    edit(&mut rt, bills[1]);
    std::fs::rename(&away, &live).unwrap();
    rt.update(|s, tx| { crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx); });
    draw(&mut rt);
    // Slower than quitting waits; then the person stays, and saves the form.
    let go = rt.state.store.as_ref().unwrap().pause();
    assert!(!rt.state.may_quit());
    frames(&mut rt, 3);
    rt.click("exit/failed/cancel");
    frames(&mut rt, 3);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    go.send(()).unwrap();
    settle(&mut rt);
    rt.state.flush();
    settle(&mut rt);
    let (d, _) = folder::read_with(&book_path(&dir.0, "Home"), folder::Access::Password("one")).unwrap();
    let a = &d.bill(bills[0]).unwrap().files[0];
    assert_eq!(receipts::read(&live, a), Ok(pdf("pages=3")));
    assert_eq!(rt.state.data.bill(bills[0]).unwrap().files[0], *a, "the app and the book agree");
}

#[test]
fn a_refusal_for_one_bill_is_said_though_anothers_file_arrives() {
    let (dir, mut rt, bills) = home("rr-overlap");
    std::fs::write(dir.0.join("Picked/bad.pdf"), "cut").unwrap();
    rt.state.set_lower_tab(3);
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.state.add_receipt_paths(Target::Bill(bills[0]), picked(&dir, &["bad.pdf"]));
    rt.state.add_receipt_paths(Target::Bill(bills[1]), picked(&dir, &["a.pdf"]));
    go.send(()).unwrap();
    let quit = rt.state.may_quit();
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 1);
    assert!(!quit && rt.state.receipts.problem.is_some(), "quit={quit} problem={:?}", rt.state.receipts.problem);
}

#[test]
fn a_receipt_whose_save_failed_as_money_quits_is_there_for_the_next() {
    use std::{fs, os::unix::fs::PermissionsExt as _, time::Duration};
    let (dir, mut rt, bills) = home("rk-quit");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    let live = receipts::dir(&dir.0, "Home");
    let away = dir.0.join("away");
    let original = live.join(rt.state.data.attachments().next().unwrap().1.stored_name().unwrap());
    fs::rename(&original, &away).unwrap();
    protect(&mut rt);
    edit(&mut rt, bills[1]);
    let png = super::draw::tests::png(42, 42);
    rt.paste_content(rune::ClipboardContent::new("").with_image(rune::ClipboardImage::from_png(png.clone()).unwrap()));
    settle(&mut rt);
    rt.state.submit_bill_form();
    assert!(rt.state.store.as_ref().unwrap().flush(Duration::from_secs(5)));
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.state.poll();
    let new = rt.state.data.bill(bills[1]).unwrap().files[0].clone();
    assert_eq!(receipts::read(&live,&new), Ok(png.clone()));
    let store = rt.state.store.as_ref().unwrap();
    store.run(crate::store::Job::List);
    let resume = store.pause();
    let books = dir.0.join("Books");
    fs::set_permissions(&books,fs::Permissions::from_mode(0o500)).unwrap();
    let repair = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        go.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        fs::set_permissions(books,fs::Permissions::from_mode(0o700)).unwrap();
        fs::rename(away,original).unwrap();
        resume.send(()).unwrap();
    });
    assert!(!rt.state.may_quit());
    repair.join().unwrap();
    assert!(rt.state.save_error.is_some());
    assert!(rt.state.data.bill(bills[0]).unwrap().files[0].key.is_some());
    rt.state.flush();
    let (d,_) = folder::read_with(&book_path(&dir.0,"Home"),folder::Access::Password("one")).unwrap();
    assert_eq!(d.attachments().count(),2);
    assert_eq!(receipts::read(&live, &d.bill(bills[1]).unwrap().files[0]).map(|bytes|bytes.len()), Ok(png.len()));
}

#[test]
fn a_file_refused_as_the_book_locks_isnt_named_on_the_lock_screen() {
    let (dir,mut rt,bills)=home("rl-name");
    protect(&mut rt);
    edit(&mut rt,bills[0]);
    let go=rt.state.store.as_ref().unwrap().pause();
    rt.state.add_receipt_paths(Target::Form,picked(&dir,&["a.pdf","notes.txt"]));
    rt.state.submit_bill_form();
    rt.update(|s,_|s.power_changed(rune::PowerEvent::WillSleep));
    go.send(()).unwrap();
    settle(&mut rt);
    frames(&mut rt,8);
    assert!(rt.state.is_locked());
    assert!(!crate::testutil::shows_text(&rt.accessibility_json(),"notes.txt"),"{:?}",rt.state.notice);
}

#[test]
fn a_save_dialog_left_open_holds_nothing_of_a_locked_book() {
    let (dir,mut rt,bills)=home("rl-dialog");
    protect(&mut rt);
    edit(&mut rt,bills[0]);
    attach(&mut rt,&dir,form::ATTACH,&["a.pdf"]);
    rt.update(|s,tx|s.view_form_receipt(1,tx));
    draw(&mut rt);
    let super::files::Held::Waiting(bytes) = &rt.state.expenses.form.as_ref().unwrap().files.files[0].held else {panic!()};
    let tracked = std::sync::Arc::downgrade(bytes);
    rt.click("receipts/viewer/save");
    frames(&mut rt,2);
    assert!(rt.file_dialog().is_some());
    rt.update(|s,_|s.power_changed(rune::PowerEvent::WillSleep));
    settle(&mut rt);
    frames(&mut rt,30);
    assert!(rt.state.is_locked());
    let held=tracked.strong_count();
    rt.resolve_file_dialog(None).unwrap();
    settle(&mut rt);
    assert_eq!((held,tracked.strong_count()),(0,0));
}

#[test]
fn a_receipt_written_by_a_save_that_was_cancelled_can_be_saved_as_a_copy() {
    let dir = TempDir::new("u1");
    let day = |m, d| Date::new(2026, m, d).unwrap();
    let mut d = household();
    let m = d.accounts.iter().find(|a| a.name == "Mortgage").unwrap().id;
    let (e, l) = (d.snapshot_on(day(10, 1)).unwrap().id, d.snapshot_on(day(11, 1)).unwrap().id);
    let bill = d.bills.iter().find(|b| b.payee == "Cedar Mortgage" && b.date == day(10, 5)).unwrap().id;
    d.bills.iter_mut().find(|b| b.id == bill).unwrap().debt = None;
    d.set_paid_in(m, e, l, Some(Money::from_cents(264_000)), None);
    crate::books::folder::create(&dir.0, "Home", &d).unwrap();
    std::fs::create_dir(dir.0.join("Picked")).unwrap();
    std::fs::write(dir.0.join("Picked/a.pdf"), pdf("pages=3")).unwrap();
    let mut rt = open(&dir.0);
    let mut f = crate::expenses::BillForm::new(day(10, 20), rt.state.data.categories.first().map(|c| c.id));
    f.debt = Some(m);
    f.amount = crate::ui::AmountDraft::grouped(Some(Money::from_cents(5_000)));
    rt.state.expenses.form = Some(f);
    frames(&mut rt, 3);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    save(&mut rt);
    assert!(rt.state.networth.link_question.is_some(), "asked");
    frames(&mut rt, 3);
    rt.click("networth/link-question/cancel");
    frames(&mut rt, 3);
    rt.update(|s, tx| s.view_form_receipt(1, tx));
    draw(&mut rt);
    rt.click("receipts/viewer/save");
    frames(&mut rt, 2);
    let dest = dir.0.join("copy.pdf");
    rt.resolve_file_dialog(Some(dest.clone())).unwrap();
    settle(&mut rt);
    assert_eq!(std::fs::read(dest).ok(), Some(pdf("pages=3")));
}
