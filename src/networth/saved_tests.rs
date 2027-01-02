//! Saved vs grew end to end: a loan payment logged once, from its reminder, fills the debt's
//! net paid in with nothing typed here; the entry dialog saves; an adjustment is a delta.

use crate::app::{App, Route};
use crate::model::household::{household, with_paid_in, without_bills};
use crate::model::{Date, Money};
use crate::testutil::{frames, runtime, shows_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

#[test]
fn a_loan_bill_logged_from_its_reminder_shows_up_without_any_entry() {
    let data = without_bills(household(), &[("EdLoan Services", day(2026, 10, 15))]);
    let mut app = App::scene(data, Route::NetWorth);
    let student = app.data.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id).unwrap_or_else(|| panic!("loan"));
    let (e, l) = (app.data.snapshot_on(day(2026, 10, 1)).map(|s| s.id).unwrap_or_default(), app.data.snapshot_on(day(2026, 11, 1)).map(|s| s.id).unwrap_or_default());
    assert_eq!(app.data.paid_pair(student, e, l).amount, None, "nothing for October yet");
    // Phase 2's flow: Log bill from the EdLoan reminder's open October occurrence.
    let r = app.data.reminders.iter().find(|r| r.payee == "EdLoan Services").map(|r| (r.id, app.data.reminder_next(r).0)).unwrap_or_else(|| panic!("reminder"));
    let mut tx = rune::Tx::default();
    app.open_reminder_bill(r.0, r.1, &mut tx);
    assert_eq!(app.expenses.form.as_ref().and_then(|f| f.debt), Some(student));
    app.submit_bill_form().unwrap_or_else(|| panic!("saved"));
    let p = app.data.paid_pair(student, e, l);
    assert_eq!((p.amount, p.bills), (Some(Money::from_cents(31_000)), 1));
    assert!(app.data.paid_in.is_empty(), "nothing typed: the bill is the figure");
    app.networth.tab = super::Tab::Saved;
    app.networth.saved_view = super::SavedView::ByAccount;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Student Loan, net paid in +$310.00"));
}

#[test]
fn money_in_and_out_saves_entries_and_an_adjustment() {
    let mut app = App::scene(household(), Route::NetWorth);
    app.networth.tab = super::Tab::Saved;
    app.open_saved_amounts();
    let checking = app.data.accounts.iter().find(|a| a.name == "Everyday Checking").map(|a| a.id).unwrap_or_default();
    let mortgage = app.data.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_default();
    if let Some(f) = &mut app.networth.saved
        && let Some(l) = f.lines.iter_mut().find(|l| l.account == checking)
    {
        l.draft.set_text("-3,109.03");
    }
    app.open_saved_payments(mortgage);
    if let Some(f) = &mut app.networth.saved
        && let Some(a) = &mut f.adjust
    {
        a.draft.set_text("-100");
    }
    app.apply_saved_adjustment();
    app.save_saved_amounts();
    assert!(app.networth.saved.is_none());
    let (e, l) = (app.data.snapshot_on(day(2026, 10, 1)).map(|s| s.id).unwrap_or_default(), app.data.snapshot_on(day(2026, 11, 1)).map(|s| s.id).unwrap_or_default());
    assert_eq!(app.data.paid_pair(checking, e, l).amount, Some(Money::from_cents(-310_903)));
    assert_eq!(app.data.paid_pair(mortgage, e, l).amount, Some(Money::from_cents(254_000)));
    // Cash flow still counts the bill in full.
    let oct = crate::model::expenses::Period { from: day(2026, 10, 1), to: day(2026, 10, 31) };
    assert!(app.data.bills_in(oct, crate::model::expenses::Scope::All).any(|b| b.amount == Money::from_cents(264_000)));
}

#[test]
fn the_household_split_matches_the_design() {
    let app = App::scene(with_paid_in(household()), Route::NetWorth);
    let (e, l) = (app.data.snapshot_on(day(2026, 10, 1)).map(|s| s.id).unwrap_or_default(), app.data.snapshot_on(day(2026, 11, 1)).map(|s| s.id).unwrap_or_default());
    let s = app.data.split(e, l).unwrap_or_else(|| panic!("split"));
    assert_eq!((s.paid, s.growth, s.change), (Money::from_cents(428_313), Money::from_cents(-780_044), Money::from_cents(-351_731)));
}

/// Astra round 3, 15: the same snapshot in both pickers is "Choose two different snapshots",
/// with no Enter amounts and no empty interval picker.
#[test]
fn the_same_snapshot_twice_asks_for_two() {
    let d = crate::model::household::with_paid_in(household());
    let nov = d.snapshot_on(day(2026, 11, 1)).map(|x| x.id);
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Saved;
    app.networth.compare.from = nov;
    app.networth.compare.to = nov;
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Choose two different snapshots"), "{tree}");
    assert!(crate::testutil::node(&tree, "networth/saved/enter").is_none());
    assert!(crate::testutil::shows_text(&tree, "Earlier snapshot") && crate::testutil::shows_text(&tree, "Later snapshot"), "the pickers stay: {tree}");
    rt.update(|s, _| s.open_saved_amounts());
    assert!(rt.state.networth.choose.is_none());
    assert!(rt.state.networth.saved.is_none());
}
