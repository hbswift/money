use super::*;
use crate::model::household::{household, with_goals};

fn goal<'a>(d: &'a Data, name: &str) -> &'a Goal {
    d.goals.iter().find(|g| g.name == name).unwrap_or_else(|| panic!("{name}"))
}

#[test]
fn the_households_goals_match_the_design_to_the_cent() {
    let d = with_goals(household());
    let e = d.goal_status(goal(&d, "Emergency fund"), 10).unwrap_or_else(|| panic!("status"));
    assert_eq!(e.balance, Money::from_cents(3_505_349));
    assert_eq!(e.percent_tenths(Money::from_cents(4_000_000)), 876);
    assert_eq!(e.due_months, Some(4));
    let firsts: Vec<First> = e.tracks.iter().map(|t| t.first).collect();
    assert_eq!(firsts, [First::At(13), First::At(9), First::At(7)]);
    let at: Vec<i64> = e.tracks.iter().map(|t| t.at_due.map_or(0, |m| m.cents())).collect();
    assert_eq!(at, [3_660_985, 3_733_223, 3_799_579]);

    let r = d.goal_status(goal(&d, "Retirement savings"), 10).unwrap_or_else(|| panic!("status"));
    assert_eq!(r.balance, Money::from_cents(21_838_933));
    assert_eq!(r.percent_tenths(Money::from_cents(25_000_000)), 874);
    let firsts: Vec<First> = r.tracks.iter().map(|t| t.first).collect();
    assert_eq!(firsts, [First::At(11), First::At(10), First::At(8)]);
    let at: Vec<i64> = r.tracks.iter().map(|t| t.at_due.map_or(0, |m| m.cents())).collect();
    assert_eq!(at, [25_656_036, 26_382_565, 27_306_374]);

    let c = d.goal_status(goal(&d, "Car repairs"), 10).unwrap_or_else(|| panic!("status"));
    assert_eq!(c.percent_tenths(Money::from_cents(300_000)), 1093);
    assert!(c.tracks.iter().all(|t| t.first == First::Now && t.at_due.is_none()));

    let order: Vec<&str> = d.goal_order(10).iter().map(|(g, _)| g.name.as_str()).collect();
    assert_eq!(order, ["Emergency fund", "Retirement savings", "Car repairs"]);
    assert_eq!(d.nearest_goal(10).map(|(g, _)| g.name.as_str()), Some("Emergency fund"));
}

#[test]
fn a_goal_is_checked_field_by_field() {
    let d = with_goals(household());
    let e = d.check_goal(&GoalInput::default(), None);
    assert_eq!(e.name.as_deref(), Some("Enter a name for the goal."));
    assert_eq!(e.target.as_deref(), Some("Enter an amount."));
    assert_eq!(e.accounts.as_deref(), Some("Choose at least one account."));
    let dup = GoalInput { name: " emergency  FUND ".into(), target: Some(Money::ZERO), ..GoalInput::default() };
    let e = d.check_goal(&dup, None);
    assert_eq!(e.name.as_deref(), Some("There\u{2019}s already a goal with this name."));
    assert_eq!(e.target.as_deref(), Some("Enter a positive amount."));
    let early = GoalInput { by: Some((2026, 10)), ..dup.clone() };
    assert_eq!(d.check_goal(&early, None).month.as_deref(), Some("Choose a month from Nov 2026 through Nov 2066."));
    // Editing a goal whose month has passed keeps it.
    let id = goal(&d, "Emergency fund").id;
    let mut later = d.clone();
    if let Some(g) = later.goals.iter_mut().find(|g| g.id == id) { g.by = Some((2026, 9)); }
    let kept = GoalInput { name: "Emergency fund".into(), target: Some(Money::from_cents(1)), by: Some((2026, 9)), accounts: goal(&d, "Emergency fund").accounts.clone() };
    assert!(later.check_goal(&kept, Some(id)).is_empty());
}

#[test]
fn an_account_without_a_balance_leaves_a_goal_undetermined_and_overlaps_are_allowed() {
    let mut d = with_goals(household());
    let hys = goal(&d, "Emergency fund").accounts[0];
    d.add_goal(&GoalInput { name: "House deposit".into(), target: Some(Money::from_cents(5_000_000)), by: None, accounts: vec![hys] });
    let s = d.goal_status(goal(&d, "House deposit"), 10).unwrap_or_else(|| panic!("status"));
    assert_eq!(s.balance, Money::from_cents(3_505_349));
    assert_eq!(d.goals_using(hys), 2);
    let new = d.add_account("New savings", crate::model::AccountCategory::Cash);
    d.add_goal(&GoalInput { name: "Unrecorded".into(), target: Some(Money::from_cents(100)), by: None, accounts: vec![new] });
    assert!(d.goal_status(goal(&d, "Unrecorded"), 10).is_none());
    assert_eq!(d.goal_order(10).last().map(|(g, _)| g.name.as_str()), Some("Unrecorded"));
}
