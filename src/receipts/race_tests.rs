//! Attaching while something else goes on: two bills at once, a form open on the same bill, a
//! file taken off while it is written, another book opened.

use super::draw::{Key, Show, Source};
use super::tests::{attach, draw, edit, home, pdf, picked, save};
use super::{Target, form, picture};
use crate::books::receipts;
use crate::model::Data;
use crate::model::periods::Choice;
use crate::testutil::{frames, saved, settle};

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
