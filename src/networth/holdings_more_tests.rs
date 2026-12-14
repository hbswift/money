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
