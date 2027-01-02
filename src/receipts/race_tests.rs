//! Attaching while something else goes on: two bills at once, a form open on the same bill, a
//! file taken off while it is written, another book opened.

use super::draw::{Key, Show, Source};
use super::tests::{attach, draw, edit, home, open, pdf, picked, save};
use super::{Target, form, picture};
use crate::app::App;
use crate::books::folder::{self, book_path};
use crate::books::receipts;
use crate::model::Data;
use crate::model::periods::Choice;
use crate::testutil::{frames, saved, settle, type_text};

#[test]
fn files_for_two_bills_or_twice_for_one_all_arrive() {
    let (dir, mut rt, bills) = home("rr-two");
    for (bill, file) in [(0, "a.pdf"), (1, "c.pdf"), (0, "b.png"), (0, "b.png")] {
        rt.state.add_receipt_paths(Target::Bill(bills[bill]), picked(&dir, &[file]));
    }
    settle(&mut rt);
    rt.state.flush();
    settle(&mut rt);
    let d = saved(&dir.0, "Home");
    assert_eq!((d.bill(bills[0]).unwrap().files.len(), d.bill(bills[1]).unwrap().files.len()), (2, 1));
    assert_eq!(receipts::stored_in(&receipts::dir(&dir.0, "Home")).len(), 3, "the one that came twice isn't kept twice");
}

#[test]
fn a_file_taken_off_while_it_is_written_leaves_the_others_as_they_are() {
    let (dir, mut rt, bills) = home("rr-off");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf", "c.pdf"]);
    rt.update(|s, tx| {
        s.submit_bill_form();
        s.view_form_receipt(1, tx);
        s.ask_remove_receipt(tx);
    });
    settle(&mut rt);
    rt.state.flush();
    settle(&mut rt);
    let d = saved(&dir.0, "Home");
    let live = receipts::dir(&dir.0, "Home");
    let files = &d.bill(bills[0]).unwrap().files;
    assert_eq!((files.len(), files[0].name.as_str()), (1, "c.pdf"));
    assert_eq!(receipts::read(&live, &files[0]), Ok(pdf("other")));
    assert_eq!(receipts::stored_in(&live).len(), 1);
}

#[test]
fn a_form_open_on_the_bill_keeps_a_file_that_arrives_meanwhile() {
    let (dir, mut rt, bills) = home("rr-open");
    rt.update(|s, tx| {
        s.add_receipt_paths(Target::Bill(bills[0]), picked(&dir, &["a.pdf"]));
        s.open_edit_bill_focused(bills[0], tx);
    });
    settle(&mut rt);
    save(&mut rt);
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 1);
}

#[test]
fn another_book_opens_once_the_file_is_on_its_bill() {
    let (dir, mut rt, bills) = home("rr-switch");
    crate::books::folder::create(&dir.0, "Cabin", &Data::new_file()).unwrap();
    rt.state.add_receipt_paths(Target::Bill(bills[0]), picked(&dir, &["a.pdf"]));
    rt.state.switch_book("Cabin");
    settle(&mut rt);
    assert_eq!(rt.state.book_name(), "Cabin");
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 1);
}

#[test]
fn a_picture_doesnt_outlive_its_file() {
    let (dir, mut rt, bills) = home("rr-damaged");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf", "b.png"]);
    save(&mut rt);
    rt.update(|s, _| {
        s.set_spending_period(Choice::Year(2026));
        s.set_lower_tab(3);
    });
    draw(&mut rt);
    let a = rt.state.data.attachments().next().unwrap().1.clone();
    std::fs::write(receipts::dir(&dir.0, "Home").join(a.stored_name().unwrap()), b"%PDF").unwrap();
    rt.state.look_for_receipts();
    draw(&mut rt);
    let key = Key { file: a.stored_name().unwrap(), page: 0, large: false };
    assert!(matches!(picture::picture(&rt.state, &key, &Source::Book(Box::new(a))), Some(Show::Failed(_))));
    frames(&mut rt, 1);
}

/// Sets a password on the open book, as its dialog does.
fn protect(rt: &mut rune::Runtime<App>) {
    rt.update(|s, _| {
        let new = Some(crate::books::crypt::Secret::new("one"));
        s.send_job(crate::store::Job::SetPassword { name: "Home".into(), data: Box::new(s.data.clone()), current: None, new }, crate::books::Busy::Securing("Home".into()));
    });
    settle(rt);
    rt.update(|s, _| s.backups.readable = None);
}

#[test]
fn a_book_that_has_to_lock_lets_a_save_finish_with_its_receipts() {
    let (dir, mut rt, bills) = home("rr-lock");
    protect(&mut rt);
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    rt.update(|_, tx| tx.focus("expenses/bill/note", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "typed");
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.click("expenses/bill/submit");
    rt.update(|s, _| s.power_changed(rune::PowerEvent::WillSleep));
    go.send(()).unwrap();
    settle(&mut rt);
    rt.state.flush();
    settle(&mut rt);
    let (d, _) = folder::read_with(&book_path(&dir.0, "Home"), folder::Access::Password("one")).unwrap();
    let b = d.bill(bills[0]).unwrap();
    assert!(b.note.contains("typed") && b.files.len() == 1);
    assert!(rt.state.is_locked(), "and then it locks");
}

#[test]
fn a_readable_file_that_cant_go_isnt_tried_without_end() {
    let (dir, mut rt, bills) = home("rr-loop");
    for (bill, file) in [(0, "a.pdf"), (1, "c.pdf")] {
        edit(&mut rt, bills[bill]);
        attach(&mut rt, &dir, form::ATTACH, &[file]);
        save(&mut rt);
    }
    // Both away as the password is set; one is taken off its bill, and comes back.
    let (live, away) = (receipts::dir(&dir.0, "Home"), dir.0.join("away"));
    let c = rt.state.data.bill(bills[1]).unwrap().files[0].clone();
    std::fs::rename(&live, &away).unwrap();
    protect(&mut rt);
    rt.update(|s, _| s.remove_receipt(c.id));
    rt.state.flush();
    settle(&mut rt);
    // A backup may list it and the history can't take it.
    let kept = crate::backups::history::backups_dir(&dir.0).join("Home/Receipts");
    std::fs::remove_dir_all(&kept).ok();
    let copy = kept.with_file_name("2026-12-30 090000");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::copy(book_path(&dir.0, "Home"), copy.join("Home.json")).unwrap();
    std::fs::write(&kept, "in the way").unwrap();
    drop(rt);
    std::fs::create_dir_all(&live).unwrap();
    std::fs::rename(away.join(c.stored_name().unwrap()), live.join(c.stored_name().unwrap())).unwrap();
    let mut rt = open(&dir.0);
    rt.update(|s, _| {
        s.books.locked.as_mut().unwrap().password.edit = rune::TextEdit::new("one");
        s.submit_unlock();
    });
    settle(&mut rt);
    rt.update(|s, _| {
        s.books.touch_id_offer = None;
        s.backups.readable = None;
        s.look_for_receipts();
    });
    for _ in 0..60 {
        frames(&mut rt, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let tries = rt.state.log.recent_text().matches("encrypt the readable receipts").count();
    assert!((1..=2).contains(&tries), "as the book opened and when asked to look again, not {tries} times");
    assert!(live.join(c.stored_name().unwrap()).exists());
    assert!(rt.state.notice.as_ref().is_some_and(|n| n.contains("can still be read")), "and it is said");
}

#[test]
fn a_receipt_that_comes_back_while_a_form_is_open_is_encrypted_when_it_closes() {
    let (dir, mut rt, bills) = home("rw-open-form");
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
    rt.update(|s, tx| { crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx); });
    draw(&mut rt);
    assert!(rt.state.receipts.lost.is_empty());
    rt.click("expenses/bill/cancel");
    settle(&mut rt);
    rt.update(|s, _| s.power_changed(rune::PowerEvent::WillSleep));
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert_ne!(std::fs::read(file).ok(), Some(pdf("pages=3")), "locked book still has a readable PDF");
}

#[test]
fn lock_now_waits_for_a_file_on_its_way_and_then_locks() {
    let (dir, mut rt, bills) = home("rw-manual-lock");
    protect(&mut rt);
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.state.add_receipt_paths(Target::Bill(bills[0]), picked(&dir, &["a.pdf"]));
    rt.update(|s, tx| {
        assert!(!crate::menu::dialog_open(s));
        let cmd = crate::menu::COMMANDS.iter().find(|c| c.id == "lock-now").unwrap();
        crate::menu::run(s, cmd, tx);
    });
    go.send(()).unwrap();
    settle(&mut rt);
    rt.state.flush();
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn a_receipt_looked_at_while_its_form_saves_closes_with_it() {
    let (dir, mut rt, bills) = home("rw-viewer");
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf", "c.pdf"]);
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    rt.click("expenses/bill/receipts/file-1");
    frames(&mut rt, 3);
    let viewed = rt.state.receipts.viewer.is_some();
    go.send(()).unwrap();
    settle(&mut rt);
    rt.state.flush();
    settle(&mut rt);
    assert!(viewed);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(saved(&dir.0, "Home").attachments().count(), 2);
    assert!(!crate::menu::dialog_open(&rt.state), "viewer {:?} outlived form", rt.state.receipts.viewer.is_some());
}

#[test]
fn a_receipt_that_came_back_under_a_form_is_encrypted_as_money_quits() {
    let (dir, mut rt, bills) = home("rv3-quit");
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
    rt.update(|s, tx| { crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx); });
    draw(&mut rt);
    assert!(rt.state.receipts.unprotected);
    assert!(rt.state.may_quit());
    rt.state.finish_quit();
    // The app ends here without dropping anything, as Rune ends it on a Mac.
    std::mem::forget(rt);
    assert_ne!(std::fs::read(file).ok(), Some(pdf("pages=3")));
}

#[test]
fn quitting_waits_for_a_bill_whose_receipts_couldnt_be_written() {
    let (dir, mut rt, bills) = home("rv3-refused");
    edit(&mut rt, bills[0]);
    rt.update(|_, tx| tx.focus("expenses/bill/note", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "typed");
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    std::fs::write(receipts::dir(&dir.0, "Home"), "blocked").unwrap();
    rt.state.submit_bill_form();
    assert!(rt.state.books_busy());
    let allow = rt.state.may_quit();
    let f = rt.state.expenses.form.as_ref().unwrap();
    assert!(f.note.edit.text.contains("typed") && !f.files.problems.is_empty());
    assert!(!allow);
}

#[test]
fn quitting_says_first_that_a_returned_receipt_cant_be_encrypted() {
    let (dir, mut rt, bills) = home("rf-quit");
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
    std::fs::write(live.join(".room"), "0").unwrap();
    rt.update(|s, tx| { crate::activity::window_event(s, &rune::WindowEvent::Focused(true), tx); });
    draw(&mut rt);
    assert!(rt.state.receipts.unprotected);
    assert!(!rt.state.may_quit(), "it stays, and says so");
    assert!(rt.state.notice.as_ref().is_some_and(|n| n.contains("can be read without its password")));
    // Room again, and the form still open is saved: the bill has its receipt.
    std::fs::remove_file(live.join(".room")).unwrap();
    assert!(rt.state.may_quit());
    settle(&mut rt);
    assert_ne!(std::fs::read(&file).ok(), Some(pdf("pages=3")));
    save(&mut rt);
    let (d, _) = folder::read_with(&book_path(&dir.0, "Home"), folder::Access::Password("one")).unwrap();
    assert_eq!(receipts::read(&live, &d.bill(bills[0]).unwrap().files[0]), Ok(pdf("pages=3")));
}

#[test]
fn a_bill_is_saved_without_its_receipts_when_they_fail_as_the_book_locks() {
    let (dir, mut rt, bills) = home("rf-lock");
    protect(&mut rt);
    edit(&mut rt, bills[0]);
    attach(&mut rt, &dir, form::ATTACH, &["a.pdf"]);
    rt.update(|_, tx| tx.focus("expenses/bill/note", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "typed");
    std::fs::write(receipts::dir(&dir.0, "Home"), "blocked").unwrap();
    let go = rt.state.store.as_ref().unwrap().pause();
    rt.click("expenses/bill/submit");
    rt.update(|s, _| s.power_changed(rune::PowerEvent::WillSleep));
    go.send(()).unwrap();
    settle(&mut rt);
    let (d, _) = folder::read_with(&book_path(&dir.0, "Home"), folder::Access::Password("one")).unwrap();
    assert!(d.bill(bills[0]).unwrap().note.contains("typed") );
    assert!(rt.state.is_locked() && rt.state.notice.as_ref().is_some_and(|n| n.contains("couldn\u{2019}t be saved with it")));
}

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
