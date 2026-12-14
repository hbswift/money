//! Review round 3: an approval is for the exact change it was asked about (Update balances'
//! "Change these snapshots?" and the question after it).

use crate::app::{App, Route};
use crate::model::household::{household, with_paid_in};
use crate::model::{AccountId, Data, Date, Money};
use crate::testutil::{frames, runtime, shows_text};
use crate::ui::{AmountDraft, DateDraft};

fn day(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap_or_else(|| panic!("date"))
}

fn id(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("{name}"))
}

/// The household with amounts entered for Oct 1 → Nov 1 and a −$100 Mortgage adjustment.
fn book() -> Data {
    let mut d = with_paid_in(household());
    let (e, l) = (d.snapshot_on(day(10, 1)).map(|s| s.id), d.snapshot_on(day(11, 1)).map(|s| s.id));
    let (Some(e), Some(l)) = (e, l) else { panic!("snapshots") };
    let m = id(&d, "Mortgage");
    d.set_paid_in(m, e, l, None, Some(Money::from_units(-100)));
    d
}

fn clear(s: &mut App, name: &str) {
    let a = id(&s.data, name);
    if let Some(f) = &mut s.networth.update
        && let Some(ln) = f.lines.iter_mut().find(|ln| ln.account == a)
    {
        ln.amount = AmountDraft::default();
    }
}

/// Edit Oct 1, move it to Oct 6 and clear High-Yield Savings: "Change these snapshots?"
/// (Continue), then "Remove this adjustment?" (Cancel).
fn cancel_the_second_question() -> rune::Runtime<App> {
    let d = book();
    let e = d.snapshot_on(day(10, 1)).map(|s| s.id);
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    rt.update(|s, _| {
        s.open_update_balances(e);
        if let Some(f) = &mut s.networth.update { f.date = DateDraft::new(day(10, 6)); }
        clear(s, "High-Yield Savings");
    });
    frames(&mut rt, 3);
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Change these snapshots?"));
    rt.click("networth/update/break/confirm");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Remove this adjustment?"));
    rt.click("networth/link-question/cancel");
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_some(), "Update balances stays open");
    rt
}

#[test]
fn a_cancelled_question_takes_the_approval_before_it_with_it() {
    let mut rt = cancel_the_second_question();
    let before = rt.state.data.paid_in.clone();
    // Back to Oct 1, and Brokerage cleared too (Astra's sequence: two amounts now).
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.update { f.date = DateDraft::new(day(10, 1)); }
        clear(s, "Brokerage");
    });
    frames(&mut rt, 3);
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "This change will remove 2 amounts between snapshots."), "asked again");
    assert_eq!(rt.state.data.paid_in, before, "nothing removed yet");
    rt.click("networth/update/break/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.paid_in, before);
}

#[test]
fn the_same_count_for_other_accounts_is_asked_again() {
    let mut rt = cancel_the_second_question();
    let before = rt.state.data.paid_in.clone();
    let hys = id(&rt.state.data, "High-Yield Savings");
    let savings = rt.state.data.snapshot_on(day(10, 1)).and_then(|s| s.balances.iter().find(|b| b.account == hys)).map(|b| b.amount);
    // High-Yield Savings back, Brokerage cleared instead: still one amount, another account.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.update { f.date = DateDraft::new(day(10, 1)); }
        let a = id(&s.data, "High-Yield Savings");
        if let Some(f) = &mut s.networth.update
            && let Some(ln) = f.lines.iter_mut().find(|ln| ln.account == a)
        {
            ln.amount = AmountDraft::grouped(savings);
        }
        clear(s, "Brokerage");
    });
    frames(&mut rt, 3);
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "This change will remove 1 amount between snapshots."), "asked again");
    assert_eq!(rt.state.data.paid_in, before);
}

#[test]
fn an_approval_is_only_for_the_change_it_was_given_for() {
    let d = book();
    let e = d.snapshot_on(day(10, 1)).map(|s| s.id);
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    rt.update(|s, _| {
        s.open_update_balances(e);
        clear(s, "High-Yield Savings");
    });
    frames(&mut rt, 3);
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    // An approval for this change, then the change is a different one before it is saved.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.update { f.break_ok = f.breaking.take().map(|(_, p)| p); }
        clear(s, "Brokerage");
    });
    frames(&mut rt, 3);
    let before = rt.state.data.paid_in.clone();
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "This change will remove 2 amounts between snapshots."));
    assert_eq!(rt.state.data.paid_in, before);
    // Continue to that one saves it.
    rt.click("networth/update/break/confirm");
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_none());
    assert_eq!(rt.state.data.paid_in.len(), before.len() - 2);
}

/// Astra round 3, 3 (left as a known limit): a snapshot that Add account inserts between a
/// pair with amounts leaves the amounts in the book. Removing that snapshot brings them back,
/// and nothing removes them later without the question that counts them.
#[test]
fn an_inserted_snapshot_never_deletes_the_amounts_around_it() {
    let mut d = crate::model::household::held_costs();
    let start = d.latest_snapshot().cloned().unwrap_or_else(|| panic!("snapshot"));
    let end = d.upsert_snapshot(day(12, 1), "", start.balances.clone());
    let brokerage = id(&d, "Brokerage");
    d.set_paid_in(brokerage, start.id, end, Some(Money::from_units(555)), None);
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    rt.update(|s, _| {
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name = crate::ui::TextDraft::new("New bank");
            f.balance = AmountDraft::grouped(Some(Money::from_units(500)));
        }
        assert!(s.submit_add_account().is_some());
    });
    let inserted = rt.state.data.snapshot_on(rt.state.today).map(|s| s.id).unwrap_or_else(|| panic!("today's snapshot"));
    assert_eq!(rt.state.data.paid_in.len(), 1, "the amount stays in the book");
    assert_eq!(rt.state.data.broken_paid_in(), 1);
    // A later save that would remove it asks first, counting it.
    rt.update(|s, _| s.open_update_balances(Some(inserted)));
    frames(&mut rt, 2);
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "This change will remove 1 amount between snapshots."));
    rt.click("networth/update/break/cancel");
    rt.click("networth/update/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.paid_in.len(), 1);
    // Deleting the inserted snapshot brings the pair back, amount and all.
    rt.update(|s, _| {
        s.networth.delete_snapshot = Some(inserted);
        s.confirm_delete_snapshot();
    });
    assert_eq!(rt.state.data.broken_paid_in(), 0);
    assert_eq!(rt.state.data.paid_in.len(), 1);
}
