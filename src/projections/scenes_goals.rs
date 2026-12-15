//! B6's scenes: Goals (windows 41–45 and the chapter's other states), from the designed
//! household with its three goals.

use super::View;
use crate::app::{App, Route, Scene};
use crate::model::goals::GoalInput;
use crate::model::household::{household, with_goals};
use crate::model::{AccountCategory, Date, Money};
use crate::ui::AmountDraft;

fn goals(s: &mut App) {
    *s = App::scene(with_goals(household()), Route::Projections);
    s.projections.view = View::Goals;
}

fn target(s: &mut App, units: i64) {
    s.projections.goals.target = Some(super::goals::draft(Some(Money::from_units(units))));
}

fn goal_id(s: &App, name: &str) -> Option<crate::model::GoalId> {
    s.data.goals.iter().find(|g| g.name == name).map(|g| g.id)
}

fn set_goal(s: &mut App, name: &str, f: impl FnOnce(&mut crate::model::goals::Goal)) {
    if let Some(g) = s.data.goals.iter_mut().find(|g| g.name == name) {
        f(g);
    }
}

pub const SCENES: &[Scene] = &[
    ("projections-goals", |s| {
        goals(s);
        target(s, 1_500_000);
    }),
    ("projections-goals-empty", |s| {
        *s = App::scene(household(), Route::Projections);
        s.projections.view = View::Goals;
    }),
    ("projections-goals-add", |s| {
        *s = App::scene(household(), Route::Projections);
        s.projections.view = View::Goals;
        s.open_goal_form(None);
        let ids: Vec<_> = s.data.accounts.iter().filter(|a| a.name == "401(k)" || a.name == "Roth IRA").map(|a| a.id).collect();
        if let Some(f) = &mut s.projections.goals.form {
            f.name = crate::ui::TextDraft::new("Retirement savings");
            f.target = super::goals::draft(Some(Money::from_units(250_000)));
            f.target.edit.focused = true;
            f.by = Some((2027, 12));
            f.accounts = ids;
        }
    }),
    ("projections-goals-behind", |s| {
        goals(s);
        s.projections.goals.open = goal_id(s, "Emergency fund");
    }),
    ("projections-goals-today", |s| {
        goals(s);
        s.set_todays_money(true);
    }),
    ("projections-goals-no-snapshot", |s| {
        let mut d = with_goals(household());
        d.snapshots.clear();
        *s = App::scene(d, Route::Projections);
        s.projections.view = View::Goals;
    }),
    ("projections-goals-no-assets", |s| {
        let mut d = household();
        d.accounts.retain(|a| a.is_liability());
        *s = App::scene(d, Route::Projections);
        s.projections.view = View::Goals;
    }),
    ("projections-goals-question-invalid", |s| {
        goals(s);
        s.projections.goals.target = Some(AmountDraft::grouped(Some(Money::ZERO)));
    }),
    ("projections-goals-reached-now", |s| {
        goals(s);
        target(s, 400_000);
    }),
    ("projections-goals-unreached", |s| {
        goals(s);
        target(s, 3_000_000);
    }),
    ("projections-goals-invalid", |s| {
        goals(s);
        s.open_goal_form(None);
        if let Some(f) = &mut s.projections.goals.form {
            f.target = AmountDraft::grouped(Some(Money::ZERO));
        }
        s.save_goal_form();
    }),
    ("projections-goals-overlap", |s| {
        goals(s);
        let hys = s.data.accounts.iter().find(|a| a.name == "High-Yield Savings").map(|a| a.id);
        s.data.add_goal(&GoalInput { name: "House deposit".into(), target: Some(Money::from_units(60_000)), by: Some((2029, 6)), accounts: hys.into_iter().collect() });
    }),
    ("projections-goals-archived", |s| {
        let mut d = with_goals(household());
        let old = d.add_account("Credit union savings", AccountCategory::Cash);
        let fresh = d.add_account("Car fund", AccountCategory::Cash);
        if let Some(day) = d.latest_snapshot().map(|x| x.date) {
            d.record_balance(day, old, Money::from_cents(250_000));
        }
        if let Some(a) = d.accounts.iter_mut().find(|a| a.id == old) { a.archived = true; }
        d.add_goal(&GoalInput { name: "Holiday".into(), target: Some(Money::from_units(5_000)), by: None, accounts: vec![old] });
        d.add_goal(&GoalInput { name: "Next car".into(), target: Some(Money::from_units(20_000)), by: Some((2028, 6)), accounts: vec![fresh] });
        *s = App::scene(d, Route::Projections);
        s.projections.view = View::Goals;
    }),
    ("projections-goals-on-time", |s| {
        goals(s);
        set_goal(s, "Emergency fund", |g| g.by = Some((2027, 8)));
    }),
    ("projections-goals-undated", |s| {
        goals(s);
        set_goal(s, "Emergency fund", |g| g.by = None);
    }),
    ("projections-goals-beyond", |s| {
        // A goal for Jan 2066, chosen within 40 years of a snapshot later deleted: beyond what
        // Money projects, said so, never another month's figure or today's balance.
        let (d, _) = beyond();
        *s = App::scene(d, Route::Projections);
        s.projections.view = View::Goals;
    }),
    ("projections-goals-beyond-page", |s| {
        let (d, id) = beyond();
        *s = App::scene(d, Route::Projections);
        s.projections.view = View::Goals;
        s.projections.goals.open = Some(id);
    }),
    ("projections-goals-past", |s| {
        let mut d = with_goals(household());
        if let Some(last) = d.snapshots.last().cloned() {
            let mut later = last;
            later.id = crate::model::SnapshotId(d.new_id());
            later.date = Date::new(2027, 5, 1).unwrap_or(later.date);
            d.snapshots.push(later);
        }
        *s = App::scene(d, Route::Projections);
        s.today = Date::new(2027, 5, 3).unwrap_or(s.today);
        s.projections.view = View::Goals;
        s.projections.goals.open = goal_id(s, "Emergency fund");
    }),
    ("projections-goals-edit", |s| {
        goals(s);
        let id = goal_id(s, "Retirement savings");
        s.open_goal_form(id);
    }),
    ("projections-goals-delete", |s| {
        *s = App::scene(household(), Route::Projections);
        s.projections.view = View::Goals;
        target(s, 1_500_000);
        let hys = s.data.accounts.iter().find(|a| a.name == "High-Yield Savings").map(|a| a.id);
        let id = s.data.add_goal(&GoalInput { name: "Emergency fund".into(), target: Some(Money::from_units(40_000)), by: Some((2027, 3)), accounts: hys.into_iter().collect() });
        s.projections.goals.deleting = Some(id);
    }),
];

/// A $100,000 goal for Jan 2066 on a savings account, chosen while the latest snapshot was Jan
/// 2026 (480 months on), then that snapshot deleted: now 482 months on.
fn beyond() -> (crate::model::Data, crate::model::GoalId) {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::goals::GoalInput;
    use crate::model::projection::Assumption;
    use crate::model::{Data, Money};
    let mut d = Data::new_file();
    let savings = d.add_account("Savings", AccountCategory::Investment);
    let balance = |units| vec![Balance { account: savings, amount: Money::from_units(units), by: Default::default() }];
    d.upsert_snapshot(Date::new(2025, 11, 1).unwrap_or_else(crate::model::demo::today), "", balance(10_000));
    let later = d.upsert_snapshot(Date::new(2026, 1, 1).unwrap_or_else(crate::model::demo::today), "", balance(11_000));
    for sc in &mut d.scenarios {
        sc.set_assumption(Assumption { account: savings, annual_rate_bp: 700, monthly: Money::from_units(500) });
    }
    let id = d.add_goal(&GoalInput { name: "College".into(), target: Some(Money::from_units(100_000)), by: Some((2066, 1)), accounts: vec![savings] });
    d.delete_snapshot(later);
    (d, id)
}
