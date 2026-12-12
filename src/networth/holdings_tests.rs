//! Headless tests for an account's page and its holdings.

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Route};
use crate::model::holdings::Quantity;
use crate::model::{AccountId, Money, demo_more};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, saved, shows_text, store, type_text};

fn start() -> Runtime<App> {
    let mut rt = runtime(App::scene(demo_more::held(), Route::NetWorth));
    rt.frame(0.0);
    rt
}

fn id(rt: &Runtime<App>, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

fn open(rt: &mut Runtime<App>, name: &str) -> AccountId {
    let a = id(rt, name);
    rt.update(move |_, tx| tx.focus(format!("networth/account-{a}"), false));
    frames(rt, 1);
    press(rt, Key::Text(" ".into()));
    frames(rt, 2);
    assert_eq!(rt.state.networth.account, Some(a), "the row opens the account's page");
    a
}

#[test]
fn an_accounts_page_shows_its_holdings_unallocated_and_a_total_equal_to_the_balance() {
    let mut rt = start();
    let a = open(&mut rt, "Brokerage");
    let d = &rt.state.data;
    let al = d.allocation(a);
    let balance = d.latest_balance(a).unwrap_or_default();
    assert_eq!(al.allocated + al.unallocated, balance);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Fidelity · Investment"), "where it's held and what it is");
    assert_eq!(name_of(&rt, "networth/account/balance"), format!("Balance on Nov 1, 2026: {}", balance.format("$")));
    assert_eq!(name_of(&rt, "networth/account/in-holdings"), format!("In 4 holdings: {}", al.allocated.format("$")));
    assert_eq!(name_of(&rt, "networth/holdings/unallocated"), format!("Unallocated: {}", al.unallocated.format("$")));
    assert_eq!(name_of(&rt, "networth/holdings/total"), format!("Brokerage: {}", balance.format("$")));
    for h in d.holdings_of(a) {
        assert_eq!(name_of(&rt, &format!("networth/holding-{}", h.id)), format!("{}, {}", h.label(), h.value.format("$")));
    }
    assert!(node(&tree, "networth/holdings/over-note").is_none());
    assert!(shows_text(&tree, "$291.40"), "the price a share works out to");

    // Back to the table; the sidebar's Net worth goes there too.
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert!(rt.state.networth.account.is_none());
    open(&mut rt, "Brokerage");
    rt.click("nav/networth");
    frames(&mut rt, 2);
    assert!(rt.state.networth.account.is_none() && node(&rt.accessibility_json(), "networth/accounts").is_some());

    // An account without holdings works as it always has; a debt has no holdings at all.
    open(&mut rt, "401(k)");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No holdings yet") && node(&tree, "networth/account/in-holdings").is_none());
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    let mortgage = id(&rt, "Mortgage");
    rt.update(move |s, _| s.open_account(mortgage));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Owed on Nov 1, 2026"));
    assert!(node(&tree, "networth/holdings").is_none() && node(&tree, "networth/account/add-holding").is_none());
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn holdings_are_added_by_keyboard_with_command_enter_for_a_run() {
    let dir = TempDir::new("holdings");
    let mut app = App::new(demo_more::held(), Some(store(&dir.0)), crate::model::demo::today());
    app.route = Route::NetWorth;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let a = id(&rt, "401(k)");
    rt.update(move |s, _| s.open_account(a));
    frames(&mut rt, 2);
    rt.click("networth/holdings/empty-add");
    frames(&mut rt, 3);
    assert!(rt.state.networth.holding.is_some());
    assert!(crate::menu::dialog_open(&rt.state), "menu commands wait");
    // Focus starts in Ticker. Ticker, Tab, shares, Tab, value; Command-Enter saves and stays.
    type_text(&mut rt, "vti");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "62.5");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "18,212.50");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$291.40 a share."));
    let balance = rt.state.data.latest_balance(a).unwrap_or_default();
    let left = balance - Money::from_cents(1_821_250);
    assert_eq!(name_of(&rt, "networth/holding/after"), format!("401(k) after this: {} of {} left unallocated.", left.format("$"), balance.format("$")));
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::CMD });
    frames(&mut rt, 2);
    let form = rt.state.networth.holding.as_ref().unwrap_or_else(|| panic!("still open"));
    assert!(form.with_ticker && form.ticker.edit.text.is_empty() && form.added.len() == 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Added VTI · $18,212.50."));
    let ticker = node(&tree, "networth/holding/ticker").and_then(|n| node(n, "input"));
    assert!(ticker.is_some_and(|n| has_state(n, "focused")), "focus is back in Ticker");

    // The next: something without a ticker is a name and an amount.
    rt.click("networth/holding/kind/segment1");
    frames(&mut rt, 3);
    type_text(&mut rt, "Stable value fund");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "40000");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.holding.is_none(), "Enter saves and closes");
    let held: Vec<(String, String, Money)> = rt.state.data.holdings_of(a).map(|h| (h.label().to_owned(), h.quantity.plain(), h.value)).collect();
    assert_eq!(held, [("VTI".to_owned(), "62.5".to_owned(), Money::from_cents(1_821_250)), ("Stable value fund".to_owned(), "0".to_owned(), Money::from_cents(4_000_000))]);
    assert_eq!(name_of(&rt, "networth/account/in-holdings"), "In 2 holdings: $58,212.50");

    // Saved with the book.
    rt.state.flush();
    let back = saved(&dir.0, "Home");
    assert_eq!(back.holdings_of(a).count(), 2);
    assert_eq!(back.holdings_of(a).next().map(|h| h.quantity), Quantity::parse("62.5").ok());
}

#[test]
fn bad_input_is_refused_inline() {
    let mut rt = start();
    let a = id(&rt, "Brokerage");
    let before = rt.state.data.holdings.len();
    rt.update(move |s, tx| {
        s.open_account(a);
        s.open_add_holding(a, tx);
    });
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a ticker, like VTI.") && shows_text(&tree, "Enter how many."));
    type_text(&mut rt, "not a ticker");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "1.123456789");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "12.345");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "A ticker is letters and digits"));
    assert!(shows_text(&tree, "Use at most eight decimal places."));
    assert!(shows_text(&tree, "Use at most two decimal places."));
    assert_eq!(rt.state.data.holdings.len(), before);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(rt.state.networth.holding.is_none());
}

#[test]
fn more_than_the_balance_is_flagged_and_one_button_records_the_holdings_total() {
    let mut rt = start();
    let a = id(&rt, "Roth IRA");
    rt.update(move |s, _| s.open_account(a));
    frames(&mut rt, 2);
    let al = rt.state.data.allocation(a);
    assert!(al.is_over());
    let net_worth = rt.state.data.current_totals().net_worth;
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/holdings/over-note").is_some());
    assert!(node(&tree, "networth/holdings/unallocated").is_none(), "never a negative Unallocated");
    assert_eq!(name_of(&rt, "networth/holdings/over"), format!("The holdings come to {} more than the balance", al.over.format("$")));
    assert_eq!(name_of(&rt, "networth/holdings/total"), format!("Roth IRA: {}", al.balance.format("$")), "the balance stays the truth");

    // Adding to it is allowed, and the dialog says what will happen.
    rt.click("networth/account/add-holding");
    frames(&mut rt, 3);
    type_text(&mut rt, "BND");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "10");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "730.60");
    assert!(name_of(&rt, "networth/holding/after").contains("You can add it anyway"));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.holdings_of(a).count(), 3);
    assert_eq!(rt.state.data.current_totals().net_worth, net_worth, "net worth doesn't move");

    // One button records the holdings' total as today's balance.
    let total = rt.state.data.allocation(a).allocated;
    rt.click("networth/holdings/set-balance");
    frames(&mut rt, 3);
    let d = &rt.state.data;
    assert_eq!(d.latest_balance(a), Some(total));
    assert_eq!(d.latest_snapshot().map(|s| s.date), Some(crate::model::demo::today()));
    assert!(!d.allocation(a).is_over());
    assert_eq!(d.current_totals().net_worth, net_worth + al.over + Money::from_cents(73_060));
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/holdings/over-note").is_none());
    assert_eq!(name_of(&rt, "networth/holdings/unallocated"), "Unallocated: $0.00");
}

#[test]
fn a_holding_is_edited_and_removed_from_its_row() {
    let mut rt = start();
    let a = open(&mut rt, "Brokerage");
    let aapl = rt.state.data.holdings_of(a).find(|h| h.ticker == "AAPL").map(|h| (h.id, h.value)).unwrap_or_else(|| panic!("AAPL"));
    let unallocated = rt.state.data.allocation(a).unallocated;
    rt.click(&format!("networth/holding-{}", aapl.0));
    frames(&mut rt, 3);
    let form = rt.state.networth.holding.as_ref().unwrap_or_else(|| panic!("the dialog opened"));
    assert_eq!((form.editing, form.ticker.value(), form.shares.value()), (Some(aapl.0), "AAPL", "26"));
    assert!(node(&rt.accessibility_json(), "networth/holding/secondary").is_none(), "no Add another when editing");
    // Fewer shares, a new value.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.holding {
            f.shares.edit = rune::TextEdit::new("20");
            f.value.edit = rune::TextEdit::new("4843.60");
        }
    });
    rt.click("networth/holding/submit");
    frames(&mut rt, 3);
    let h = rt.state.data.holding(aapl.0).cloned().unwrap_or_else(|| panic!("still there"));
    assert_eq!((h.quantity.plain().as_str(), h.value), ("20", Money::from_cents(484_360)));
    // Remove: confirmed, its value goes back to Unallocated.
    rt.click(&format!("networth/holding-{}", aapl.0));
    frames(&mut rt, 3);
    rt.click("networth/holding/remove");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Its $4,843.60 goes back to Unallocated."));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.data.holding(aapl.0).is_none());
    assert_eq!(rt.state.data.allocation(a).unallocated, unallocated + aapl.1);
}
