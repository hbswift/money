//! Headless tests for places: groups and subtotals in the accounts table, "Held at" in the
//! account dialogs, the same groups in Update balances, Overview and Projections.

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Route};
use crate::model::places::group_by_place;
use crate::model::{Account, AccountId, Data, demo, demo_more};
use crate::testutil::{frames, has_state, node, press, runtime, shows_text, type_text};

fn tall(data: Data, route: Route) -> Runtime<App> {
    let mut app = App::scene(data, route);
    if route == Route::NetWorth {
        app.networth.tab = super::Tab::Accounts;
    }
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 2400.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    rt
}

fn id(rt: &Runtime<App>, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn name_of<'a>(tree: &'a rune::rune_json::Value, key: &str) -> &'a str {
    node(tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown"))
}

#[test]
fn the_table_groups_accounts_by_place_with_subtotals_and_folds() {
    let mut rt = tall(demo_more::placed(), Route::NetWorth);
    let tree = rt.accessibility_json();
    // Fidelity holds three accounts; its subtotal is their sum in the later snapshot.
    let d = &rt.state.data;
    let latest = d.latest_snapshot().cloned().unwrap_or_else(|| panic!("a snapshot"));
    let fidelity: Vec<&Account> = d.accounts.iter().filter(|a| a.place() == Some("Fidelity")).collect();
    let sum = group_by_place(fidelity)[0].subtotal(&latest).unwrap_or_default();
    assert_eq!(name_of(&tree, "networth/place-assets-fidelity"), format!("Fidelity, 3 accounts, {}", sum.format(crate::model::MoneyFmt::visible("$"))));
    // The bank is under Assets and again under Liabilities, never netted.
    assert!(node(&tree, "networth/place-assets-cascade bank").is_some());
    assert!(node(&tree, "networth/place-liabilities-cascade bank").is_some());
    assert!(shows_text(&tree, "also under Liabilities") && shows_text(&tree, "also under Assets"));
    // The cross-reference fits in the unused sparkline space at the default width.
    let rows = rt.elements();
    let height = |key| rows.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().visible[3];
    assert_eq!(height("networth/place-assets-cascade bank"), height("networth/place-assets-fidelity"));
    // Accounts without a place sit under "No place", last in each half.
    assert!(name_of(&tree, "networth/place-assets-").starts_with("No place, 2 accounts"));
    assert!(name_of(&tree, "networth/place-liabilities-").starts_with("No place, 1 account,"));
    let totals = name_of(&tree, "networth/total-assets").to_owned();

    // Folding a place hides its accounts and changes no figure.
    let roth = format!("networth/account-{}", id(&rt, "Roth IRA"));
    assert!(node(&tree, &roth).is_some());
    rt.click("networth/place-assets-fidelity");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &roth).is_none(), "folded");
    assert!(node(&tree, "networth/place-assets-fidelity").is_some_and(|n| has_state(n, "collapsed")));
    assert_eq!(name_of(&tree, "networth/total-assets"), totals);
    // From the keyboard too: Space on the heading opens it again.
    rt.update(|_, tx| tx.focus("networth/place-assets-fidelity", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), &roth).is_some());
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_book_without_places_is_listed_flat_as_before() {
    let rt = tall(demo::data(), Route::NetWorth);
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "No place"));
    assert!(node(&tree, &format!("networth/account-{}", id(&rt, "Roth IRA"))).is_some());
}

#[test]
fn held_at_is_typed_once_kept_by_add_another_and_offered_afterwards() {
    let mut rt = runtime(App::scene(Data::new_file(), Route::NetWorth));
    rt.frame(0.0);
    rt.update(|s, _| s.open_add_account());
    frames(&mut rt, 2);
    type_text(&mut rt, "Brokerage");
    for _ in 0..3 {
        press(&mut rt, Key::Tab); // category, balance, held at
    }
    type_text(&mut rt, "Fidelity");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::CMD });
    frames(&mut rt, 2);
    let form = rt.state.networth.add.as_ref().unwrap_or_else(|| panic!("still open"));
    assert_eq!(form.place.value(), "Fidelity", "the place is kept for the next account");
    assert!(shows_text(&rt.accessibility_json(), "Added Brokerage · Cash · Fidelity."));
    // The next one: a different spelling joins the same place.
    type_text(&mut rt, "Roth IRA");
    for _ in 0..3 {
        press(&mut rt, Key::Tab);
    }
    // Tab selected the kept place, so typing replaces it.
    type_text(&mut rt, "fidelity ");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none());
    let places: Vec<Option<&str>> = rt.state.data.accounts.iter().map(Account::place).collect();
    assert_eq!(places, [Some("Fidelity"), Some("Fidelity")]);

    // A third account: the place in use is offered under the field, and a click fills it.
    rt.update(|s, _| s.open_add_account());
    frames(&mut rt, 2);
    type_text(&mut rt, "House");
    rt.click("networth/add/place-pick-fidelity");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.add.as_ref().map(|f| f.place.value().to_owned()).as_deref(), Some("Fidelity"));
    assert!(node(&rt.accessibility_json(), "networth/add/place-pick-fidelity").is_none(), "nothing left to offer once it's typed");
    // Too long a name is refused under the field.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.add {
            f.place.set_text("x".repeat(41));
        }
    });
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Use at most 40 characters."));
    assert_eq!(rt.state.data.accounts.len(), 2);
}

#[test]
fn edit_account_moves_it_to_another_place_or_none() {
    let mut rt = tall(demo_more::placed(), Route::NetWorth);
    let roth = id(&rt, "Roth IRA");
    rt.update(move |s, _| s.open_edit_account(roth));
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.edit.as_ref().map(|f| f.place.value().to_owned()).as_deref(), Some("Fidelity"));
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.edit {
            f.place.set_text("Vanguard");
        }
    });
    rt.click("networth/edit/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.account(roth).and_then(Account::place), Some("Vanguard"));
    assert!(rt.state.is_dirty() || rt.state.networth.edit.is_none());
    let tree = rt.accessibility_json();
    assert!(name_of(&tree, "networth/place-assets-vanguard").starts_with("Vanguard, 1 account"));
    assert!(name_of(&tree, "networth/place-assets-fidelity").starts_with("Fidelity, 2 accounts"));
    // Cleared: it joins "No place".
    rt.update(move |s, _| {
        s.open_edit_account(roth);
        if let Some(f) = &mut s.networth.edit {
            f.place.set_text("");
        }
        s.submit_edit_account();
    });
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.account(roth).and_then(Account::place), None);
    assert!(node(&rt.accessibility_json(), "networth/place-assets-vanguard").is_none(), "a place exists only while an account names it");
}

#[test]
fn update_balances_lists_the_same_groups_and_tab_walks_straight_down() {
    let mut rt = tall(demo_more::placed(), Route::NetWorth);
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let d = &rt.state.data;
    // Each heading sums what is typed under it (the latest balances, to start).
    let checking = d.latest_balance(id(&rt, "Everyday Checking")).unwrap_or_default();
    let savings = d.latest_balance(id(&rt, "High-Yield Savings")).unwrap_or_default();
    assert_eq!(name_of(&tree, "networth/update/place-assets-cascade bank"), format!("Cascade Bank, {}", (checking + savings).format(crate::model::MoneyFmt::visible("$"))));
    assert!(node(&tree, "networth/update/place-liabilities-cascade bank").is_some());
    // Tab goes down the amounts in the order shown: place by place, not the order accounts were added.
    let order = ["Everyday Checking", "High-Yield Savings", "Brokerage", "401(k)", "Roth IRA", "Home", "Subaru Outback", "Mortgage", "Visa Signature", "Auto Loan", "Student Loan"];
    for (i, name) in order.iter().enumerate() {
        if i > 0 {
            press(&mut rt, Key::Tab);
        }
        let key = format!("networth/update/amount-{}", id(&rt, name));
        let input = node(&rt.accessibility_json(), &key).and_then(|n| node(n, "input")).cloned();
        assert!(input.is_some_and(|n| has_state(&n, "focused")), "Tab {i} reached {name}");
    }
    // Typing changes the place's sum.
    let checking_id = id(&rt, "Everyday Checking");
    rt.update(move |s, _| {
        if let Some(l) = s.networth.update.as_mut().and_then(|f| f.lines.iter_mut().find(|l| l.account == checking_id)) {
            l.amount.set_text("1000");
        }
    });
    frames(&mut rt, 2);
    let want = (crate::model::Money::from_cents(100_000) + savings).format(crate::model::MoneyFmt::visible("$"));
    assert_eq!(name_of(&rt.accessibility_json(), "networth/update/place-assets-cascade bank"), format!("Cascade Bank, {want}"));
}

#[test]
fn overview_reads_the_biggest_changes_by_place_and_projections_carry_the_headings() {
    let mut rt = tall(demo_more::placed(), Route::Overview);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("overview/change-{}", id(&rt, "Everyday Checking"))).is_some(), "by account to start");
    rt.update(|s, _| s.overview.changes_by_place = true);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let moved = rt.state.data.biggest_place_changes(5);
    assert!(!moved.is_empty());
    assert!(node(&tree, "overview/place-change-assets-fidelity").is_some());
    assert!(node(&tree, "overview/place-change-liabilities-cascade bank").is_some_and(|n| shows_text(n, "owed")));
    assert!(node(&tree, &format!("overview/change-{}", id(&rt, "Everyday Checking"))).is_none());
    // A book that names no places isn't offered the choice.
    let plain = tall(demo::data(), Route::Overview);
    assert!(node(&plain.accessibility_json(), "overview/changes-by").is_none());

    let rt = tall(demo_more::placed(), Route::Projections);
    let tree = rt.accessibility_json();
    assert!(name_of(&tree, "projections/place-assets-fidelity").starts_with("Fidelity, $"));
    assert!(node(&tree, "projections/place-liabilities-cascade bank").is_some());
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_place_whose_debts_are_in_credit_reads_as_a_credit_in_update_balances() {
    // The card is $120 in credit and the only debt held where it is: the place's sum is a
    // credit, as the card's own line is everywhere else, never a minus in the loss colour.
    let mut d = demo_more::overpaid();
    for a in d.accounts.iter_mut().filter(|a| a.name == "Visa Signature") {
        a.place = "Card Co".into();
    }
    let mut rt = tall(d, Route::NetWorth);
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let said = name_of(&tree, "networth/update/place-liabilities-card co");
    assert!(said.ends_with("$120.00 credit") && !said.contains('\u{2212}'), "{said}");
}
