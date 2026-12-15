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

/// Astra 10: an account that became a debt, or is gone, never counts toward a goal, and a
/// goal holding one can't be saved until it is unticked.
#[test]
fn a_goal_counts_only_accounts_that_are_still_assets() {
    let mut d = crate::model::household::household();
    let savings = d.accounts.iter().find(|a| !a.is_liability() && !a.archived).map(|a| a.id).unwrap_or_else(|| panic!("an asset"));
    assert!(d.goal_balance(&[savings]).is_some());
    let name = d.account(savings).map(|a| a.name.clone()).unwrap_or_default();
    d.update_account(savings, &name, crate::model::AccountCategory::Loan);
    assert_eq!(d.goal_balance(&[savings]), None, "a debt doesn't count");
    let other = d.accounts.iter().find(|a| !a.is_liability() && !a.archived).map(|a| a.id).unwrap_or_else(|| panic!("an asset"));
    let input = GoalInput { name: "Fund".into(), target: Some(Money::from_cents(100)), by: None, accounts: vec![savings, other] };
    assert!(d.check_goal(&input, None).accounts.is_some(), "the debt must be unticked first");
    let input = GoalInput { accounts: vec![other], ..input };
    assert!(d.check_goal(&input, None).accounts.is_none());
}

/// Astra round 2, 16: an archived account recorded at zero is a known balance (flat at zero);
/// a goal counting it still has a status, and one whose account has no balance doesn't.
#[test]
fn an_archived_account_recorded_at_zero_keeps_the_goal_known() {
    let mut d = crate::model::household::with_goals(crate::model::household::household());
    let hys = d.accounts.iter().find(|a| a.name == "High-Yield Savings").map(|a| a.id).unwrap_or_else(|| panic!("hys"));
    let checking = d.accounts.iter().find(|a| a.name == "Everyday Checking").map(|a| a.id).unwrap_or_else(|| panic!("checking"));
    if let Some(s) = d.snapshots.last_mut()
        && let Some(b) = s.balances.iter_mut().find(|b| b.account == hys)
    {
        b.amount = Money::ZERO;
    }
    if let Some(a) = d.accounts.iter_mut().find(|a| a.id == hys) { a.archived = true; }
    let g = goal(&d, "Emergency fund").clone();
    assert_eq!(d.goal_balance(&g.accounts), Some(Money::ZERO));
    let status = d.goal_status(&g, 10).unwrap_or_else(|| panic!("known"));
    assert!(status.tracks.iter().all(|t| t.end == Money::ZERO));
    // Mixed with another account, the other's progress shows.
    let both = [hys, checking];
    assert!(d.goal_path(&d.scenarios[0], &both, 12).is_some());
    // Not recorded at all: unknown.
    if let Some(s) = d.snapshots.last_mut() { s.balances.retain(|b| b.account != hys); }
    assert!(d.goal_status(&g, 10).is_none());
}

/// The owner's call (2026-12-13): a goal's percentage rounds an exact half away from zero, as
/// every other figure in Money does, not half to even as the handoff's shared rule says.
#[test]
fn a_goals_percentage_rounds_an_exact_half_away_from_zero() {
    let at = |balance: i64| Status { balance: Money::from_cents(balance), as_of: crate::model::demo::today(), due_months: None, months: 0, tracks: Vec::new(), observed: None };
    let target = Money::from_cents(10_000_000);
    assert_eq!(at(625_000).percent_tenths(target), 63, "6.25% reads 6.3%");
    assert_eq!(at(635_000).percent_tenths(target), 64, "6.35% reads 6.4%");
    assert_eq!(at(-625_000).percent_tenths(target), -63);
}

/// A goal for $100,000 in Jan 2066, chosen while the latest snapshot was Jan 2026 (480
/// months), then that snapshot deleted: the latest is Nov 2025 and the month is 482 on.
pub(crate) fn beyond_forty_years() -> (Data, GoalId) {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::projection::Assumption;
    let mut d = Data::new_file();
    let savings = d.add_account("Savings", AccountCategory::Investment);
    let balance = |units| vec![Balance { account: savings, amount: Money::from_units(units), by: Default::default() }];
    d.upsert_snapshot(Date::new(2025, 11, 1).unwrap(), "", balance(10_000));
    let later = d.upsert_snapshot(Date::new(2026, 1, 1).unwrap(), "", balance(11_000));
    for sc in &mut d.scenarios {
        sc.set_assumption(Assumption { account: savings, annual_rate_bp: 700, monthly: Money::from_units(500) });
    }
    let input = GoalInput { name: "College".into(), target: Some(Money::from_units(100_000)), by: Some((2066, 1)), accounts: vec![savings] };
    assert!(d.check_goal(&input, None).is_empty(), "480 months on is allowed");
    let id = d.add_goal(&input);
    assert!(d.delete_snapshot(later));
    (d, id)
}

#[test]
fn a_target_month_beyond_forty_years_has_no_balance_at_it() {
    let (d, id) = beyond_forty_years();
    let st = d.goal_status(d.goal(id).unwrap(), 10).unwrap();
    assert_eq!(st.due_months, Some(482));
    assert_eq!(st.months, 480);
    assert!(st.beyond());
    assert!(st.tracks.iter().all(|t| t.at_due.is_none() && matches!(t.first, First::At(m) if m < 150)));
    // At 480 months exactly it is still worked out.
    let mut on = d.clone();
    on.goals[0].by = Some((2065, 11));
    let st = on.goal_status(on.goal(id).unwrap(), 10).unwrap();
    assert!(!st.beyond());
    assert!(st.tracks.iter().all(|t| t.at_due == Some(t.end)));
    // The list keeps it among the dated goals, by its month.
    let mut more = d.clone();
    let near = more.add_goal(&GoalInput { name: "Nearer".into(), target: Some(Money::from_units(1_000_000)), by: Some((2030, 1)), accounts: more.goals[0].accounts.clone() });
    let order: Vec<GoalId> = more.goal_order(10).iter().map(|(g, _)| g.id).collect();
    assert_eq!(order, [near, id]);
}
