//! Saved forecasts' scenes: the designed household with a forecast a year old, and the view's
//! other states.

use super::View;
use crate::app::{App, Route, Scene};
use crate::model::household::{household, with_life_events, with_saved_forecast};
use crate::model::projection_compare::Group;
use crate::model::{AccountCategory, Data, Date, MAX_CENTS, Money, Snapshot};
use crate::ui::TextDraft;

fn open(s: &mut App, d: Data) {
    *s = App::scene(d, Route::Projections);
    s.projections.view = View::Saved;
}

fn saved(s: &mut App) {
    open(s, with_saved_forecast(household()));
}

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

/// Keeps the snapshots `keep` says to.
fn only(d: &mut Data, keep: impl Fn(&Snapshot) -> bool) {
    d.snapshots.retain(keep);
}

/// Every way an account can be on one side only on the latest date, and one renamed.
pub(super) fn one_sided(d: &mut Data) {
    let id = |d: &Data, name: &str| d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_default();
    let (savings, roth, car, student, checking) = (id(d, "High-Yield Savings"), id(d, "Roth IRA"), id(d, "Subaru Outback"), id(d, "Student Loan"), id(d, "Everyday Checking"));
    let coins = d.add_account("Coins", AccountCategory::Crypto);
    if let Some(s) = d.snapshots.last_mut() {
        s.balances.retain(|b| b.account != savings && b.account != car);
        s.balances.push(crate::model::Balance { account: coins, amount: Money::from_units(2_400), by: Default::default() });
    }
    d.set_archived(car, true);
    d.update_account(student, "Loan to a friend", AccountCategory::OtherAsset);
    d.update_account(checking, "Joint checking", AccountCategory::Cash);
    d.accounts.retain(|a| a.id != roth);
}

pub const SCENES: &[Scene] = &[
    ("projections-saved", saved),
    // Less was put away in the forecast than in the year that followed.
    ("projections-saved-ahead", |s| {
        let mut d = with_saved_forecast(household());
        if let Some(f) = d.forecasts.first_mut() {
            let closed = f.accounts.iter().find(|a| a.name == "Credit Union Savings").map(|a| a.account);
            f.accounts.retain(|a| Some(a.account) != closed);
            for x in &mut d.snapshots { x.balances.retain(|b| Some(b.account) != closed); }
            for a in f.accounts.iter_mut().filter(|a| a.category == AccountCategory::Retirement || a.category == AccountCategory::Investment) { (a.monthly, a.annual_rate_bp) = (Money::ZERO, 200); }
        }
        open(s, d);
    }),
    ("projections-saved-difference", |s| {
        saved(s);
        s.projections.saved.difference = true;
    }),
    ("projections-saved-hover", |s| {
        saved(s);
        s.projections.saved.hover = Some(7);
        s.projections.saved.open = vec![Group::Cash, Group::Liabilities];
    }),
    // An earlier date, in the latest one's money.
    ("projections-saved-today", |s| {
        saved(s);
        s.set_todays_money(true);
        s.projections.saved.picked = s.data.snapshot_on(on(2026, 3, 1)).map(|x| x.id);
    }),
    ("projections-saved-empty", |s| open(s, household())),
    ("projections-saved-no-snapshot", |s| {
        let mut d = household();
        d.snapshots.clear();
        open(s, d);
    }),
    ("projections-saved-waiting", |s| {
        let mut d = household();
        let today = crate::model::demo::today();
        if let Some(sc) = d.expected_scenario().map(|sc| sc.id) { d.save_forecast(sc, 10, "Before the move", today); }
        open(s, d);
    }),
    ("projections-saved-one-sided", |s| {
        let mut d = with_saved_forecast(household());
        one_sided(&mut d);
        open(s, d);
        s.projections.saved.open = vec![Group::Cash, Group::Investments, Group::Other];
    }),
    // The starting snapshot deleted, one gap of months and then another.
    ("projections-saved-gaps", |s| {
        let mut d = with_saved_forecast(household());
        only(&mut d, |x| [1, 2, 7, 8, 11].contains(&x.date.month()) && x.date > on(2025, 11, 1));
        open(s, d);
    }),
    ("projections-saved-gap", |s| {
        let mut d = with_saved_forecast(household());
        only(&mut d, |x| x.date <= on(2026, 1, 1) || x.date >= on(2026, 7, 1));
        if let Some(b) = d.snapshots.iter_mut().find(|x| x.date == on(2025, 11, 1)).and_then(|x| x.balances.first_mut()) { b.amount = Money::from_units(9_000); }
        open(s, d);
        s.projections.saved.difference = true;
    }),
    ("projections-saved-ended", |s| {
        let mut d = with_saved_forecast(household());
        let shift = |x: Date| x.add_months(-5);
        if let Some(f) = d.forecasts.first_mut() { (f.years, f.from, f.saved) = (1, shift(f.from), shift(f.saved)); }
        open(s, d);
    }),
    ("projections-saved-unrecorded", |s| {
        let mut d = with_saved_forecast(household());
        if let Some(f) = d.forecasts.first_mut() { (f.years, f.from) = (1, on(2023, 3, 1)); }
        open(s, d);
    }),
    // Two dates a few days apart, both in the book's first month.
    ("projections-saved-days", |s| {
        let mut d = with_saved_forecast(household());
        only(&mut d, |x| x.date >= on(2025, 11, 1) && x.date <= on(2025, 12, 1));
        if let Some(x) = d.snapshots.last_mut() { x.date = on(2025, 11, 18); }
        open(s, d);
    }),
    ("projections-saved-many", |s| {
        let mut d = with_saved_forecast(household());
        let scenarios: Vec<_> = d.scenarios.iter().map(|sc| sc.id).collect();
        for i in 0..30_u32 {
            let name = if i % 3 == 0 { format!("Plan {}", i / 3 + 1) } else { String::new() };
            d.save_forecast(scenarios[i as usize % scenarios.len()], 5 + i, &name, on(2026, 11, 2 + i / 2));
        }
        open(s, d);
        s.projections.saved.chosen = s.data.forecasts.first().map(|f| f.id);
        s.projections.saved.picker.open();
    }),
    ("projections-saved-extreme", |s| {
        let mut d = household();
        for a in &mut d.accounts { a.name = format!("{} held jointly at the bank on the corner", a.name); }
        for sc in &mut d.scenarios { sc.name = format!("{} until the children leave home", sc.name).chars().take(40).collect(); }
        let mut d = with_saved_forecast(d);
        if let Some(f) = d.forecasts.first_mut() { f.name = "What we thought before the house was sold".chars().take(40).collect(); }
        if let Some(x) = d.snapshots.last_mut() {
            for (b, cents) in x.balances.iter_mut().zip([98_765_432_178, 12_345_678_912, -MAX_CENTS / 4]) { b.amount = Money::from_cents(cents); }
        }
        open(s, d);
        s.projections.saved.open = vec![Group::Cash];
    }),
    ("projections-saved-assumptions", |s| {
        saved(s);
        s.projections.saved.assumptions = true;
    }),
    ("projections-saved-form", |s| {
        open(s, with_life_events(with_saved_forecast(household())));
        s.set_projection_horizon(7);
        s.open_forecast_form();
    }),
    ("projections-saved-invalid", |s| {
        saved(s);
        s.open_forecast_form();
        if let Some(f) = &mut s.projections.saved.form { f.name = TextDraft::new("Everything we hoped for when we moved into the flat"); }
        s.submit_forecast_form();
    }),
    ("projections-saved-rename", |s| {
        saved(s);
        if let Some(id) = s.shown_forecast().map(|f| f.id) { s.open_forecast_rename(id); }
    }),
    ("projections-saved-remove", |s| {
        saved(s);
        s.projections.saved.removing = s.shown_forecast().map(|f| f.id);
    }),
];
