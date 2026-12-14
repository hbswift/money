//! "Use the linked bills instead?" and "Remove this adjustment?" end to end (B4, points 3
//! and 4): nothing the owner entered is replaced or dropped without the question.

use crate::app::{App, Route};
use crate::model::household::household;
use crate::model::{AccountId, BillId, Date, Data, Money, SnapshotId};
use crate::testutil::{frames, runtime, shows_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn ids(d: &Data) -> (AccountId, SnapshotId, SnapshotId, BillId) {
    let m = d.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let (e, l) = (d.snapshot_on(day(2026, 10, 1)).map(|s| s.id).unwrap_or_default(), d.snapshot_on(day(2026, 11, 1)).map(|s| s.id).unwrap_or_default());
    let bill = d.bills.iter().find(|b| b.payee == "Cedar Mortgage" && b.date == day(2026, 10, 5)).map(|b| b.id).unwrap_or_else(|| panic!("bill"));
    (m, e, l, bill)
}

/// The household with the Oct 5 mortgage bill unlinked and $2,640 entered for October.
fn typed() -> Data {
    let mut d = household();
    let (m, e, l, bill) = ids(&d);
    if let Some(b) = d.bills.iter_mut().find(|b| b.id == bill) { b.debt = None; }
    d.set_paid_in(m, e, l, Some(Money::from_cents(264_000)), None);
    d
}

fn link(rt: &mut rune::Runtime<App>) {
    rt.update(|s, _| {
        let (m, _, _, bill) = ids(&s.data);
        s.open_link_bill_span(m, day(2026, 10, 1), day(2026, 11, 1));
        if let Some(l) = &mut s.cashflow.link { l.chosen = Some(bill); }
    });
    frames(rt, 2);
    rt.click("cashflow/link/submit");
    frames(rt, 3);
}

#[test]
fn linking_over_a_typed_amount_asks_and_cancel_changes_nothing() {
    let mut rt = runtime(App::scene(typed(), Route::NetWorth));
    rt.frame(0.0);
    let before = rt.state.data.clone();
    link(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Use the linked bills instead?"));
    assert!(shows_text(&tree, "Mortgage already has $2,640.00 entered for Oct 1 through Oct 31, 2026. Using the bills replaces this entry."));
    rt.click("networth/link-question/cancel");
    frames(&mut rt, 3);
    assert!(rt.state.networth.link_question.is_none());
    assert_eq!(rt.state.data.bills, before.bills, "the bill isn't linked");
    assert_eq!(rt.state.data.paid_in, before.paid_in, "the typed amount stays");
    assert!(rt.state.cashflow.link.is_some(), "Link a bill is still open");
}

#[test]
fn use_bills_links_the_bill_and_clears_the_typed_amount_in_one_edit() {
    let mut rt = runtime(App::scene(typed(), Route::NetWorth));
    rt.frame(0.0);
    link(&mut rt);
    rt.click("networth/link-question/confirm");
    frames(&mut rt, 3);
    let d = &rt.state.data;
    let (m, e, l, bill) = ids(d);
    assert_eq!(d.bill(bill).and_then(|b| b.debt), Some(m));
    assert!(d.paid_in.iter().all(|p| p.account != m), "the typed $2,640 is gone");
    assert_eq!(d.paid_pair(m, e, l).amount, Some(Money::from_cents(264_000)), "exactly $2,640, from the bill");
    assert!(rt.state.cashflow.link.is_none());
}

#[test]
fn a_draft_typed_in_money_in_and_out_gets_the_same_question() {
    let mut d = household();
    let (m, e, l, bill) = ids(&d);
    if let Some(b) = d.bills.iter_mut().find(|b| b.id == bill) { b.debt = None; }
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    rt.update(move |s, _| {
        s.open_saved_pair(e, l);
        if let Some(f) = &mut s.networth.saved
            && let Some(ln) = f.lines.iter_mut().find(|x| x.account == m)
        {
            ln.draft = crate::ui::AmountDraft::grouped(Some(Money::from_cents(250_000)));
        }
    });
    frames(&mut rt, 2);
    link(&mut rt);
    assert!(shows_text(&rt.accessibility_json(), "Mortgage already has $2,500.00 entered"));
    rt.click("networth/link-question/confirm");
    frames(&mut rt, 3);
    let draft = rt.state.networth.saved.as_ref().and_then(|f| f.lines.iter().find(|x| x.account == m)).map(|x| x.draft.edit.text.clone());
    assert_eq!(draft.as_deref(), Some(""), "the draft is cleared, never kept as an adjustment");
    assert_eq!(rt.state.data.paid_pair(m, e, l).amount, Some(Money::from_cents(264_000)));
}

#[test]
fn deleting_the_last_linked_bill_says_the_adjustment_goes() {
    let mut d = household();
    let (m, e, l, bill) = ids(&d);
    d.set_paid_in(m, e, l, None, Some(Money::from_cents(-10_000)));
    let mut rt = runtime(App::scene(d, Route::Expenses));
    rt.frame(0.0);
    rt.update(move |s, _| s.ask_delete_bill(bill));
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "This also removes the \u{2212}$100.00 adjustment for Mortgage from Oct 1 through Oct 31, 2026."));
    rt.click("expenses/delete-bill/confirm");
    frames(&mut rt, 3);
    assert!(rt.state.data.bill(bill).is_none());
    assert!(rt.state.data.paid_in.iter().all(|p| p.account != m), "no phantom adjustment");
    assert_eq!(rt.state.data.paid_pair(m, e, l).amount, None, "unknown again");
}

#[test]
fn todays_money_follows_a_renamed_book() {
    let mut app = App::scene(household(), Route::Projections);
    app.set_todays_money(true);
    app.renamed("Home", "Household");
    assert_eq!(app.projections.real_books, ["Household"]);
    assert!(app.todays_money());
}

#[test]
fn a_new_bill_paying_the_debt_asks_before_it_replaces_the_typed_amount() {
    let mut app = App::scene(typed(), Route::Expenses);
    let (m, e, l, _) = ids(&app.data);
    let mut f = crate::expenses::BillForm::new(day(2026, 10, 20), app.data.categories.first().map(|c| c.id));
    f.debt = Some(m);
    f.amount = crate::ui::AmountDraft::grouped(Some(Money::from_cents(5_000)));
    app.expenses.form = Some(f);
    let bills = app.data.bills.len();
    assert!(app.submit_bill_form().is_none(), "asked, not saved");
    assert!(app.networth.link_question.is_some());
    assert_eq!(app.data.bills.len(), bills);
    let mut tx = rune::Tx::default();
    app.answer_link_question(&mut tx);
    assert_eq!(app.data.bills.len(), bills + 1);
    assert!(app.expenses.form.is_none());
    assert_eq!(app.data.paid_pair(m, e, l).amount, Some(Money::from_cents(5_000)), "the bill is what was paid in");
}

/// `typed()` with the Oct 5 bill no longer answering the mortgage reminder: (reminder,
/// occurrence).
fn unanswered(d: &mut Data, bill: BillId) -> (crate::model::ReminderId, u32) {
    let r = d.reminders.iter_mut().find(|r| r.payee == "Cedar Mortgage").unwrap_or_else(|| panic!("reminder"));
    let at = r.resolved.iter().position(|x| x.bill == Some(bill)).unwrap_or_else(|| panic!("resolution"));
    let i = r.resolved.remove(at).occurrence;
    (r.id, i)
}

#[test]
fn answering_a_reminder_with_a_logged_bill_asks_before_it_replaces_the_typed_amount() {
    let mut d = typed();
    let (m, e, l, bill) = ids(&d);
    let (rid, i) = unanswered(&mut d, bill);
    let mut rt = runtime(App::scene(d, Route::Expenses));
    rt.frame(0.0);
    let before = rt.state.data.clone();
    rt.update(move |s, _| s.use_bill_for_reminder(rid, i, bill));
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Mortgage already has $2,640.00 entered for Oct 1 through Oct 31, 2026."));
    rt.click("networth/link-question/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data, before, "Cancel links nothing and answers nothing");
    rt.update(move |s, _| s.use_bill_for_reminder(rid, i, bill));
    frames(&mut rt, 3);
    rt.click("networth/link-question/confirm");
    frames(&mut rt, 3);
    let d = &rt.state.data;
    assert_eq!(d.bill(bill).and_then(|b| b.debt), Some(m));
    assert!(d.paid_in.iter().all(|p| p.account != m), "the typed $2,640 is gone");
    assert!(d.reminder(rid).is_some_and(|r| r.resolved.iter().any(|x| x.occurrence == i && x.bill == Some(bill))));
    assert_eq!(d.paid_pair(m, e, l).amount, Some(Money::from_cents(264_000)));
}

/// A saved amount shown again in Money in and out: Use bills clears both the draft and the
/// saved amount, so losing the bill later leaves the pair unknown, not the old amount.
#[test]
fn use_bills_over_a_saved_amount_shown_as_a_draft_clears_both() {
    let mut rt = runtime(App::scene(typed(), Route::NetWorth));
    rt.frame(0.0);
    let (m, e, l, bill) = ids(&rt.state.data);
    rt.update(move |s, _| s.open_saved_pair(e, l));
    frames(&mut rt, 2);
    let shown = rt.state.networth.saved.as_ref().and_then(|f| f.lines.iter().find(|x| x.account == m)).map(|x| x.draft.edit.text.clone());
    assert!(shown.is_some_and(|t| !t.trim().is_empty()), "the saved amount is prefilled");
    link(&mut rt);
    rt.click("networth/link-question/confirm");
    frames(&mut rt, 3);
    assert!(rt.state.data.paid_in.iter().all(|p| p.account != m), "the saved $2,640 went too");
    // Cancel Money in and out, then take the bill's link away again: nothing comes back.
    rt.update(|s, _| s.networth.saved = None);
    rt.update(move |s, _| s.edit(|d| if let Some(b) = d.bills.iter_mut().find(|b| b.id == bill) { b.debt = None; }));
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.paid_pair(m, e, l).amount, None);
}

/// Gemini 14: deleting the last linked bill from inside a debt's payments goes back to Money
/// in and out rather than leaving the payments open over no bills.
#[test]
fn the_payments_close_when_their_last_bill_goes() {
    let d = household();
    let (m, e, l, bill) = ids(&d);
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    rt.update(move |s, _| {
        s.open_saved_pair(e, l);
        s.open_saved_payments(m);
    });
    frames(&mut rt, 2);
    assert!(rt.state.networth.saved.as_ref().is_some_and(|f| f.adjust.is_some()));
    rt.update(move |s, _| {
        s.expenses.delete = Some(bill);
        s.confirm_delete_bill();
    });
    frames(&mut rt, 2);
    assert!(rt.state.networth.saved.as_ref().is_some_and(|f| f.adjust.is_none()), "back to Money in and out");
}

/// Astra round 2, 4 and Gemini round 2, 7: an adjustment staged in Money in and out (not
/// saved yet) that an edit would leave with no bill is asked about first; agreeing clears
/// it with the open draft, so linking the bill again never brings it back.
#[test]
fn a_staged_adjustment_is_asked_about_and_goes_with_its_last_bill() {
    let mut app = App::scene(household(), Route::NetWorth);
    let (m, e, l, bill) = ids(&app.data);
    app.open_saved_pair(e, l);
    app.open_saved_payments(m);
    if let Some(a) = app.networth.saved.as_mut().and_then(|f| f.adjust.as_mut()) {
        a.draft.edit = rune::TextEdit::new("-100");
    }
    app.apply_saved_adjustment();
    app.open_saved_payments(m);
    // The only bill's link cleared from its form.
    app.open_edit_bill(bill);
    if let Some(f) = &mut app.expenses.form { f.debt = None; }
    assert!(app.submit_bill_form().is_none(), "asked, not saved");
    let q = app.networth.link_question.clone().unwrap_or_else(|| panic!("no question"));
    assert_eq!(q.changes.iter().map(|c| c.amount).collect::<Vec<_>>(), [Money::from_cents(-10_000)]);
    // Continue: the bill is unlinked and the staged adjustment and its draft go.
    let mut tx = rune::Tx::default();
    app.answer_link_question(&mut tx);
    assert_eq!(app.data.bill(bill).and_then(|b| b.debt), None);
    let f = app.networth.saved.as_ref().unwrap_or_else(|| panic!("Money in and out stays"));
    assert!(f.adjust.is_none());
    assert!(f.lines.iter().all(|ln| ln.adjustment.is_none()));
    // Linked again and saved: the bill alone.
    app.edit(|d| if let Some(b) = d.bills.iter_mut().find(|b| b.id == bill) { b.debt = Some(m); });
    app.save_saved_amounts();
    assert_eq!(app.data.paid_pair(m, e, l).amount, Some(Money::from_cents(264_000)));
}
