//! A date in Update balances selects the defaults. A date in Edit snapshot moves the record.
use rune::Key;

use crate::app::{App, Route};
use crate::model::prices::By;
use crate::model::{AccountCategory, AccountId, Balance, Data, Date, Money, demo};
use crate::testutil::{TempDir, focused_key, frames, press, runtime, saved, shows_text, store, type_text};

struct Book {
    data: Data,
    cash: AccountId,
    house: AccountId,
    card: AccountId,
}

fn book(day: Date) -> Book {
    let mut data = Data::new_file();
    let cash = data.add_account("Spending", AccountCategory::Cash);
    let house = data.add_account("House", AccountCategory::Property);
    let card = data.add_account("Store Card", AccountCategory::CreditCard);
    data.upsert_snapshot(day.add_days(-1), "Before", vec![
        Balance { account: cash, amount: Money::from_units(-50), by: By::Typed },
        Balance { account: house, amount: Money::from_units(300_000), by: By::Typed },
    ]);
    data.upsert_snapshot(day, "Card in credit", vec![
        Balance { account: card, amount: Money::from_units(-120), by: By::Carried },
        Balance { account: cash, amount: Money::from_units(-50), by: By::Priced },
    ]);
    data.set_archived(card, true);
    Book { data, cash, house, card }
}

fn open(dir: &TempDir, data: Data) -> rune::Runtime<App> {
    let mut app = App::new(data, Some(store(&dir.0)), demo::today());
    app.route = Route::NetWorth;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    rt
}

fn change_day(rt: &mut rune::Runtime<App>, key: Key) {
    rt.click("networth/update/date-day");
    frames(rt, 2);
    press(rt, key);
    frames(rt, 2);
}

fn save(rt: &mut rune::Runtime<App>, dir: &TempDir) -> Data {
    rt.click("networth/update/submit");
    frames(rt, 3);
    assert!(rt.state.networth.update.is_none());
    rt.state.flush();
    saved(&dir.0, "Home")
}

#[test]
fn replacement_keeps_blanks_archived_credit_note_and_origin_after_reopen() {
    for offset in [0, -1] {
        let dir = TempDir::new("replace");
        let Book { data, card, house, .. } = book(demo::today().add_days(offset));
        let mut rt = open(&dir, data.clone());
        if offset < 0 {
            assert!(rt.find(&format!("networth/update/line-{card}")).is_none());
            change_day(&mut rt, Key::Down);
        }
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "Replace snapshot"));
        assert!(shows_text(&tree, "New net worth $70.00"));
        assert!(shows_text(&tree, "Card in credit"));
        assert!(shows_text(&tree, "Store Card · archived"));
        let lines = &rt.state.networth.update.as_ref().unwrap().lines;
        assert!(lines.iter().find(|l| l.account == house).unwrap().amount.edit.text.is_empty());
        let reopened = save(&mut rt, &dir);
        rt.update(|s, _| s.networth.tab = super::Tab::Accounts);
        frames(&mut rt, 2);
        // An archived balance is always on the table when it contributes to the total.
        assert!(rt.find(&format!("networth/account-{card}")).is_some());
        assert!(rt.find("networth/show-archived").is_none());
        assert_eq!(reopened.snapshots, data.snapshots);
        assert_eq!(reopened.current_totals().net_worth, Money::from_units(70));
    }
}

#[test]
fn switching_dates_keeps_hand_edits_even_clears_but_reloads_the_rest() {
    let dir = TempDir::new("replace-edits");
    let day = demo::today().add_days(-1);
    let Book { data, cash, house, card } = book(day);
    let mut rt = open(&dir, data);
    type_text(&mut rt, "222");
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Backspace);
    rt.update(|_, tx| tx.focus("networth/update/note", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "My note");
    change_day(&mut rt, Key::Down);
    assert!(shows_text(&rt.accessibility_json(), "New net worth $342.00"));
    change_day(&mut rt, Key::Down);
    assert!(!shows_text(&rt.accessibility_json(), "Store Card · archived"));
    let reopened = save(&mut rt, &dir);
    let replaced = reopened.snapshot_on(day.add_days(-1)).unwrap();
    assert_eq!(replaced.balance(cash), Some(Money::from_units(222)));
    assert_eq!(replaced.by(cash), Some(By::Typed));
    assert_eq!(replaced.balance(house), None);
    assert_eq!(replaced.balance(card), None);
    assert_eq!(replaced.note, "My note");
    assert_eq!(reopened.snapshot_on(day).unwrap().note, "Card in credit");
}

#[test]
fn moving_over_another_snapshot_uses_the_source_even_for_identical_amounts() {
    let dir = TempDir::new("move");
    let day = demo::today();
    let Book { data, cash, house, card } = book(day);
    let from = data.snapshot_on(day).unwrap().id;
    let mut rt = open(&dir, data);
    rt.update(move |s, _| s.open_update_balances(Some(from)));
    frames(&mut rt, 2);
    change_day(&mut rt, Key::Down);
    assert!(shows_text(&rt.accessibility_json(), "Replace snapshot"));
    let reopened = save(&mut rt, &dir);
    assert_eq!(reopened.snapshots.len(), 1);
    assert!(reopened.snapshot_on(day).is_none());
    let moved = reopened.snapshot_on(day.add_days(-1)).unwrap();
    assert_eq!(moved.by(cash), Some(By::Priced));
    assert_eq!(moved.by(card), Some(By::Carried));
    assert_eq!(moved.balance(house), None);
    assert_eq!(moved.note, "Card in credit");
}

#[test]
fn tab_to_account_and_return_follow_keyboard_navigation() {
    for enabled in [false, true] {
        let mut app = App::scene(demo::data(), Route::NetWorth);
        app.networth.tab = super::Tab::Accounts;
        let mut rt = runtime(app);
        rt.set_full_keyboard_access(enabled);
        rt.frame(0.0);
        let id = rt.state.data.accounts[0].id;
        let row = format!("networth/account-{id}");
        let reached = (0..40).any(|_| {
            press(&mut rt, Key::Tab);
            focused_key(&rt).as_deref() == Some(&row)
        });
        assert_eq!(reached, enabled);
        if enabled {
            press(&mut rt, Key::Enter);
            assert_eq!(rt.state.networth.account, Some(id));
        }
    }
}
