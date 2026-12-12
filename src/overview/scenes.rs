//! Headless scenes for this screen (`--scene <name>`), and the documents behind them (the
//! tests use the same ones).

use crate::app::{App, Route, Scene};
use crate::model::{AccountCategory, Data, Date, ScenarioPreset, demo};

fn on(data: Data) -> impl FnOnce(&mut App) {
    move |s: &mut App| *s = App::scene(data, Route::Overview)
}

pub const SCENES: &[Scene] = &[
    ("overview", |s| on(demo::data())(s)),
    ("overview-empty", |s| on(Data::new_file())(s)),
    ("overview-no-snapshot", |s| on(accounts_only())(s)),
    ("overview-one-snapshot", |s| on(one_snapshot())(s)),
    ("overview-no-bills", |s| on(no_bills())(s)),
    ("overview-bills-only", |s| on(bills_only())(s)),
    ("overview-stale", |s| on(stale())(s)),
    ("overview-new-year", |s| {
        // January 4, 2027, before any 2027 bill: the spending tiles have nothing yet.
        on(demo::data())(s);
        s.today = Date::new(2027, 1, 4).unwrap_or(s.today);
    }),
    ("overview-one-scenario", |s| on(one_scenario())(s)),
    ("overview-hover", |s| {
        on(demo::data())(s);
        s.overview.hover = Some(12);
    }),
    ("overview-liability-credit", |s| {
        // A credit card in credit: among the biggest changes, as a credit and a good change.
        on(crate::model::demo_more::overpaid())(s);
    }),
    ("overview-places", |s| {
        // Accounts held at places: "Biggest changes" read by place.
        on(crate::model::demo_more::placed())(s);
        s.overview.changes_by_place = true;
    }),
];

/// Accounts, no balances, no bills.
pub fn accounts_only() -> Data {
    let mut d = Data::new_file();
    d.add_account("Everyday Checking", AccountCategory::Cash);
    d.add_account("Brokerage", AccountCategory::Investment);
    d.add_account("Visa Signature", AccountCategory::CreditCard);
    d
}

/// The demo with only its latest snapshot (bills kept).
pub fn one_snapshot() -> Data {
    let mut d = demo::data();
    let n = d.snapshots.len();
    d.snapshots.drain(..n.saturating_sub(1));
    d
}

/// The demo without bills.
pub fn no_bills() -> Data {
    let mut d = demo::data();
    d.bills.clear();
    d
}

/// The demo's bills, and no accounts or snapshots.
pub fn bills_only() -> Data {
    let mut d = demo::data();
    d.accounts.clear();
    d.snapshots.clear();
    for s in &mut d.scenarios {
        s.assumptions.clear();
    }
    d
}

/// The demo as if nothing had been recorded since September 1: 80 days old on the demo's today.
pub fn stale() -> Data {
    let mut d = demo::data();
    let cut = Date::new(2026, 9, 15).unwrap_or_else(demo::today);
    d.snapshots.retain(|s| s.date <= cut);
    d
}

/// The demo with one scenario of the user's own (no Expected): the outlook names it.
pub fn one_scenario() -> Data {
    let mut d = demo::data();
    d.scenarios.retain(|s| s.preset == Some(ScenarioPreset::Optimistic));
    if let Some(s) = d.scenarios.first_mut() {
        s.name = "Retire at 55".into();
        s.preset = None;
    }
    d
}
