//! Review round 3 on Holdings across accounts (Astra 8, 16; Gemini 7).

use crate::app::{App, Route};
use crate::model::demo_more::held;
use crate::model::{AccountId, Data};
use crate::testutil::{runtime, shows_text};

fn id(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("{name}"))
}

/// Astra 8: a balance from an older snapshot is never shown under the newer one's date.
#[test]
fn review_balances_dates_each_balance_when_they_differ() {
    let mut d = held();
    let brokerage = id(&d, "Brokerage");
    let (older, newer) = {
        let n = d.snapshots.len();
        (d.snapshots[n - 2].date, d.snapshots[n - 1].date)
    };
    if let Some(snap) = d.snapshots.last_mut() {
        snap.balances.retain(|b| b.account != brokerage);
    }
    let review = d.holdings_review();
    let line = review.iter().find(|r| r.account == brokerage).unwrap_or_else(|| panic!("brokerage"));
    assert_eq!(line.on, Some(older));
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Holdings;
    app.networth.portfolio.review = true;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let stamp = format!("{} {} balance", newer.month_short(), newer.day());
    assert!(!shows_text(&tree, &stamp), "{tree}");
    assert!(shows_text(&tree, "Last balance"), "{tree}");
    assert!(shows_text(&tree, &older.short()), "{tree}");
    assert!(shows_text(&tree, &newer.short()), "{tree}");
}

/// With every balance from one snapshot, its date heads the column.
#[test]
fn review_balances_names_the_one_date_they_share() {
    let d = held();
    let newer = d.snapshots.last().map(|s| s.date).unwrap_or_else(|| panic!("snapshot"));
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Holdings;
    app.networth.portfolio.review = true;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("{} {} balance", newer.month_short(), newer.day())), "{tree}");
}

/// Gemini 7 / Astra 16: one holding with no price is unknown ("—"), not "Prices vary", and a
/// group worth nothing has no shares (no 0.0%, no 100%).
#[test]
fn a_holding_with_no_price_is_unknown_and_a_group_worth_nothing_has_no_shares() {
    let mut d = crate::model::household::held_costs();
    d.holdings.retain(|h| h.ticker == "AAPL");
    for h in &mut d.holdings {
        h.value = crate::model::Money::ZERO;
        h.quote = None;
        h.cost = None;
    }
    let key = d.portfolio(crate::model::portfolio::By::Holding, None).groups.first().map(|g| g.key.clone());
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Holdings;
    app.networth.portfolio.group = key;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Value per share"), "{tree}");
    assert!(!shows_text(&tree, "Prices vary"), "{tree}");
    assert!(!shows_text(&tree, "0.0%"), "{tree}");
    assert!(!shows_text(&tree, "100%"), "{tree}");
}

/// Holdings of an account that is now a debt aren't shown: the tab is its empty state alone,
/// without the grouping control and a second Add holding… over it.
#[test]
fn the_holdings_tab_has_no_controls_over_its_empty_state() {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::holdings::{HoldingInput, Quantity};
    use crate::model::{Date, Money};
    let mut d = Data::new_file();
    let acc = d.add_account("Brokerage", AccountCategory::Investment);
    d.upsert_snapshot(Date::new(2026, 3, 1).unwrap(), "", vec![Balance { account: acc, amount: Money::from_units(50_000), by: Default::default() }]);
    d.add_holding(acc, HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse("100").unwrap(), value: Money::from_units(30_000), ..Default::default() });
    let shown = |d: Data| {
        let mut app = App::scene(d, Route::NetWorth);
        app.networth.tab = super::Tab::Holdings;
        let mut rt = runtime(app);
        rt.frame(0.0);
        let tree = rt.accessibility_json();
        (crate::testutil::node(&tree, "networth/portfolio/empty").is_some(), crate::testutil::node(&tree, "networth/portfolio/add").is_some(), shows_text(&tree, "By holding"))
    };
    assert_eq!(shown(d.clone()), (false, true, true), "an asset's holdings: the controls, no empty state");
    assert!(d.update_account(acc, "Brokerage", AccountCategory::Loan));
    assert_eq!(shown(d), (true, false, false), "a debt's: the empty state alone");
}

/// Removing the last eligible holding while drilled into a kind returns to the empty state
/// without leaving the Holdings controls or stale kind filter behind.
#[test]
fn removing_the_last_holding_while_filtered_by_kind_shows_empty_state_without_controls() {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::holdings::{HoldingInput, Quantity};
    use crate::model::portfolio::KindKey;
    use crate::model::{Date, Money};
    let mut d = Data::new_file();
    let acc = d.add_account("Brokerage", AccountCategory::Investment);
    d.upsert_snapshot(Date::new(2026, 3, 1).unwrap(), "", vec![Balance { account: acc, amount: Money::from_units(50_000), by: Default::default() }]);
    let holding = d.add_holding(acc, HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse("100").unwrap(), value: Money::from_units(30_000), ..Default::default() });
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Holdings;
    app.networth.portfolio.kind = Some(KindKey::Ticker);
    app.open_account(acc);
    app.networth.delete_holding = Some(holding);
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("networth/remove-holding/confirm");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.unlanded, 0, "clearing an off-screen kind filter does not trigger an unlanded switch");
    rt.click("networth/account/back");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.unlanded, 0);
    assert_eq!(rt.state.networth.portfolio.kind, None);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::node(&tree, "networth/portfolio/empty").is_some(), "{tree}");
    assert!(crate::testutil::node(&tree, "networth/portfolio/add").is_none(), "{tree}");
    assert!(crate::testutil::node(&tree, "networth/portfolio/by-trigger").is_none(), "{tree}");
}

/// Archiving, reclassifying, or deleting the account holding the last eligible holding clears
/// the Holdings kind filter so a newly added holding of another kind shows up immediately.
#[test]
fn archiving_the_last_filtered_accounts_holding_clears_kind_for_new_holdings() {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::holdings::{HoldingInput, Quantity};
    use crate::model::portfolio::KindKey;
    use crate::model::{Date, Money};
    let mut d = Data::new_file();
    let brok = d.add_account("Brokerage", AccountCategory::Investment);
    let other = d.add_account("Savings", AccountCategory::Cash);
    d.upsert_snapshot(Date::new(2026, 3, 1).unwrap(), "", vec![
        Balance { account: brok, amount: Money::from_units(50_000), by: Default::default() },
        Balance { account: other, amount: Money::from_units(10_000), by: Default::default() },
    ]);
    d.add_holding(brok, HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse("100").unwrap(), value: Money::from_units(30_000), ..Default::default() });
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Holdings;
    app.networth.portfolio.kind = Some(KindKey::Ticker);
    app.open_account(brok);
    let mut rt = runtime(app);
    rt.frame(0.0);
    // Archive Brokerage from its account page.
    rt.click("networth/account/edit");
    crate::testutil::frames(&mut rt, 2);
    rt.click("networth/edit/manage");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.unlanded, 0);
    assert_eq!(rt.state.networth.portfolio.kind, None);
    // Return to Holdings: empty state, no stale filter; adding an Other holding shows it at once.
    rt.click("networth/account/back");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.unlanded, 0);
    assert!(crate::testutil::node(&rt.accessibility_json(), "networth/portfolio/empty").is_some());
    rt.update(move |s, _| {
        s.edit(|d| {
            d.add_holding(other, HoldingInput { name: "Treasury bill".into(), value: Money::from_units(5_000), ..Default::default() });
        });
    });
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Treasury bill"), "new holding is visible, not hidden by stale Ticker filter: {tree}");
}
