use super::*;
use crate::model::projection::simulate;
use crate::model::{AccountCategory, Balance, demo};

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("valid date"))
}

/// One cash account worth `units`, recorded on `on`.
fn one_account(units: i64, on: Date) -> Data {
    let mut d = Data::new_file();
    let a = d.add_account("Checking", AccountCategory::Cash);
    d.upsert_snapshot(on, "", vec![Balance { account: a, amount: Money::from_units(units), by: Default::default() }]);
    d
}

#[test]
fn net_worth_now_matches_the_latest_snapshot_and_its_change() {
    let d = demo::data();
    let now = d.net_worth_now(demo::today()).unwrap_or_else(|| panic!("demo has snapshots"));
    let latest = d.latest_snapshot().unwrap_or_else(|| panic!("latest"));
    let previous = d.previous_snapshot().unwrap_or_else(|| panic!("previous"));
    assert_eq!(now.date, latest.date);
    assert_eq!(now.totals, d.current_totals());
    assert_eq!(now.previous, Some((previous.date, previous.totals(&d.accounts))));
    let change = now.change().unwrap_or_else(|| panic!("change"));
    assert_eq!(change.net_worth, now.totals.net_worth - previous.totals(&d.accounts).net_worth);
    // The same change the Net worth screen's comparison gives.
    assert_eq!(Some(change), d.latest_comparison().map(|c| c.change()));
    assert_eq!(now.age_days, 19, "Nov 1 to Nov 20");
    assert!(!now.is_stale());
}

#[test]
fn net_worth_now_needs_a_snapshot() {
    assert_eq!(Data::new_file().net_worth_now(demo::today()), None);
    let one = one_account(1_000, demo::today());
    let now = one.net_worth_now(demo::today()).unwrap_or_else(|| panic!("one snapshot"));
    assert_eq!(now.totals.net_worth, Money::from_units(1_000));
    assert_eq!((now.previous, now.change(), now.ratio()), (None, None, None));
}

#[test]
fn a_snapshot_goes_stale_after_a_month() {
    let today = date(2026, 11, 20);
    let at = |days: i64| one_account(1, today.add_days(-days)).net_worth_now(today).map(|n| n.is_stale());
    assert_eq!(at(0), Some(false));
    assert_eq!(at(31), Some(false));
    assert_eq!(at(32), Some(true));
    assert_eq!(at(400), Some(true));
    // A snapshot dated after today is fresh, not negatively old.
    let future = one_account(1, date(2026, 12, 1)).net_worth_now(today);
    assert_eq!(future.map(|n| n.age_days), Some(0));
}

#[test]
fn ages_read_naturally() {
    assert_eq!(age_words(0), "today");
    assert_eq!(age_words(-3), "today");
    assert_eq!(age_words(1), "yesterday");
    assert_eq!(age_words(19), "19 days ago");
    assert_eq!(age_words(32), "5 weeks ago");
    assert_eq!(age_words(45), "6 weeks ago");
    assert_eq!(age_words(60), "2 months ago");
    assert_eq!(age_words(80), "2 months ago");
    assert_eq!(age_words(90), "3 months ago");
    assert_eq!(age_words(364), "12 months ago");
    assert_eq!(age_words(365), "over a year ago");
}

#[test]
fn the_ratio_is_against_the_previous_net_worth() {
    let mut d = one_account(1_000, date(2026, 10, 1));
    let a = d.accounts[0].id;
    d.upsert_snapshot(date(2026, 11, 1), "", vec![Balance { account: a, amount: Money::from_units(1_100), by: Default::default() }]);
    let now = d.net_worth_now(date(2026, 11, 2)).unwrap_or_else(|| panic!("snapshots"));
    assert_eq!(now.change().map(|c| c.net_worth), Some(Money::from_units(100)));
    assert!(now.ratio().is_some_and(|r| (r - 0.1).abs() < 1e-12));
}

#[test]
fn the_expected_scenario_is_found_by_name_then_preset_then_position() {
    let mut d = Data::new_file();
    let expected = d.scenarios[1].id;
    assert_eq!(d.expected_scenario().map(|s| s.id), Some(expected));

    // Renamed: still found by its preset.
    d.rename_scenario(expected, "Middle road");
    assert_eq!(d.expected_scenario().map(|s| s.id), Some(expected));

    // A scenario the user named Expected wins over the preset.
    let mine = d.add_scenario("  expected ", None);
    assert_eq!(d.expected_scenario().map(|s| s.id), Some(mine));

    // Neither: the first one.
    d.delete_scenario(mine);
    d.delete_scenario(expected);
    assert_eq!(d.expected_scenario().map(|s| s.id), d.scenarios.first().map(|s| s.id));

    d.scenarios.clear();
    assert!(d.expected_scenario().is_none());
}

#[test]
fn the_outlook_is_the_expected_projection_with_the_range_across_scenarios() {
    let d = demo::data();
    let o = d.outlook(OUTLOOK_YEARS).unwrap_or_else(|| panic!("demo projects"));
    let expected = d.expected_scenario().unwrap_or_else(|| panic!("expected"));
    assert_eq!((o.scenario, o.name.as_str(), o.is_expected), (expected.id, "Expected", true));
    let at10 = |s: &Scenario| d.project(s, 10).map(|p| p.at_year(10).net_worth);
    assert_eq!(Some(o.net_worth), at10(expected));
    assert_eq!(o.start, d.current_totals().net_worth);
    let all: Vec<Money> = d.scenarios.iter().filter_map(at10).collect();
    assert_eq!(Some(o.low), all.iter().min().copied());
    assert_eq!(Some(o.high), all.iter().max().copied());
    assert!(o.low < o.net_worth && o.net_worth < o.high, "{o:?}");
    assert_eq!(o.scenarios, 3);
    assert!(o.has_range());
}

#[test]
fn the_outlook_matches_the_engine_for_one_account() {
    // $10,000 cash at Expected's default 2% for ten years.
    let d = one_account(10_000, demo::today());
    let o = d.outlook(10).unwrap_or_else(|| panic!("projects"));
    let start = d.projection_starts(&d.scenarios[1]).unwrap_or_default();
    assert_eq!(o.net_worth, simulate(o.scenario, &start, 10).at_year(10).net_worth);
    assert_eq!(o.net_worth, Money::from_units_f64(10_000.0 * (1.0f64 + 0.02 / 12.0).powi(120)));
}

#[test]
fn a_lone_scenario_stands_in_for_expected_and_has_no_range() {
    let mut d = one_account(10_000, demo::today());
    d.scenarios.retain(|s| s.preset == Some(ScenarioPreset::Optimistic));
    let o = d.outlook(10).unwrap_or_else(|| panic!("projects"));
    assert_eq!((o.name.as_str(), o.is_expected, o.scenarios), ("Optimistic", false, 1));
    assert!(!o.has_range());
}

#[test]
fn no_outlook_without_a_snapshot_or_scenarios() {
    let mut d = Data::new_file();
    d.add_account("Checking", AccountCategory::Cash);
    assert!(d.outlook(10).is_none(), "no snapshot");
    let mut d = one_account(5, demo::today());
    d.scenarios.clear();
    assert!(d.outlook(10).is_none(), "no scenarios");
}

#[test]
fn composition_groups_the_latest_balances_by_category() {
    use crate::model::accounts::AccountKind;
    let d = demo::data();
    let assets = d.composition(AccountKind::Asset);
    let total: f64 = assets.iter().map(|s| s.ratio).sum();
    assert!((total - 1.0).abs() < 1e-9, "{total}");
    assert_eq!(assets.first().map(|s| s.category), Some(AccountCategory::Property), "largest first");
    assert!(assets.windows(2).all(|w| w[0].amount >= w[1].amount));
    let sum: Money = assets.iter().map(|s| s.amount).sum();
    assert_eq!(sum, d.current_totals().assets);
    assert_eq!(d.composition(AccountKind::Liability).first().map(|s| s.category), Some(AccountCategory::Mortgage));
    assert!(Data::new_file().composition(AccountKind::Asset).is_empty());

    // An overdrawn account takes no share; a side of nothing has no parts.
    let mut d = Data::new_file();
    let a = d.add_account("A", AccountCategory::Cash);
    let b = d.add_account("B", AccountCategory::Investment);
    d.upsert_snapshot(demo::today(), "", vec![Balance { account: a, amount: Money::from_units(-50), by: Default::default() }, Balance { account: b, amount: Money::from_units(100), by: Default::default() }]);
    let parts = d.composition(AccountKind::Asset);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].ratio, 1.0);
    assert!(d.composition(AccountKind::Liability).is_empty());
}

#[test]
fn biggest_changes_and_latest_bills() {
    let d = demo::data();
    let moves = d.biggest_changes(5);
    assert_eq!(moves.len(), 5);
    assert!(moves.windows(2).all(|w| w[0].change().abs() >= w[1].change().abs()));
    assert!(moves.iter().all(|r| !r.change().is_zero()));
    assert!(Data::new_file().biggest_changes(5).is_empty());
    let bills = d.latest_bills(5);
    assert_eq!(bills.len(), 5);
    assert!(bills.windows(2).all(|w| w[0].date >= w[1].date));
    assert_eq!(bills.first().map(|b| b.date), d.bills.iter().map(|b| b.date).max());
}

#[test]
fn an_account_left_out_of_the_latest_snapshot_isnt_a_change_to_zero() {
    let mut d = Data::new_file();
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let day = |n| date(2026, 10, n);
    let bal = |account, cents| Balance { account, amount: Money::from_cents(cents), by: Default::default() };
    d.upsert_snapshot(day(1), "", vec![bal(savings, 500_000), bal(checking, 100_000)]);
    // Savings left blank this time: not recorded, which isn't the same as zero.
    d.upsert_snapshot(day(20), "", vec![bal(checking, 90_000)]);
    let moves = d.biggest_changes(5);
    assert_eq!(moves.iter().map(|r| r.account).collect::<Vec<_>>(), [checking], "{moves:?}");
}

#[test]
fn a_debt_in_credit_raises_net_worth_and_is_never_a_share_or_a_payment() {
    use crate::model::{AccountKind, demo_more};
    let (plain, d) = (demo_more::placed(), demo_more::overpaid());
    let card = d.accounts.iter().find(|a| a.name == "Visa Signature").map(|a| a.id).unwrap_or_else(|| panic!("the card"));
    let owed = plain.latest_balance(card).unwrap_or_else(|| panic!("a balance"));
    assert!(owed.is_positive());
    assert_eq!(d.latest_balance(card), Some(Money::from_cents(-12_000)), "the bank owes $120.00");
    // Net worth = assets − liabilities, with the credit counted as it is: what was owed is
    // gone, and the credit comes off the liabilities too.
    let (before, now) = (plain.current_totals(), d.current_totals());
    assert_eq!(now.assets, before.assets);
    assert_eq!(now.liabilities, before.liabilities - owed - Money::from_cents(12_000));
    assert_eq!(now.net_worth, before.net_worth + owed + Money::from_cents(12_000));
    assert_eq!(now.net_worth, now.assets - now.liabilities);
    // Every liability in credit: the liabilities' total is itself below zero, and net worth
    // is assets plus that credit.
    let mut only = Data::new_file();
    let cash = only.add_account("Cash", AccountCategory::Cash);
    let visa = only.add_account("Visa", AccountCategory::CreditCard);
    only.upsert_snapshot(
        date(2026, 11, 1),
        "",
        vec![Balance { account: cash, amount: Money::from_units(1_000), by: Default::default() }, Balance { account: visa, amount: Money::from_units(-50), by: Default::default() }],
    );
    let t = only.current_totals();
    assert_eq!((t.assets, t.liabilities, t.net_worth), (Money::from_units(1_000), Money::from_units(-50), Money::from_units(1_050)));
    // The bar of what liabilities are made of has no negative part: a credit takes no share,
    // and with nothing owed at all there is no bar.
    let shares = d.composition(AccountKind::Liability);
    assert!(shares.iter().all(|s| s.ratio > 0.0 && s.amount.is_positive()));
    assert!((shares.iter().map(|s| s.ratio).sum::<f64>() - 1.0).abs() < 1e-9);
    assert!(shares.iter().all(|s| s.category != AccountCategory::CreditCard), "the card is owed nothing");
    assert!(only.composition(AccountKind::Liability).is_empty());
    // Among the biggest changes it is a fall in what is owed (good), by all of it.
    let row = d.biggest_changes(20).into_iter().find(|r| r.account == card).unwrap_or_else(|| panic!("the card moved"));
    assert!(row.is_liability() && row.change().is_negative());
    assert_eq!(row.to, Some(Money::from_cents(-12_000)));
    // Projections: a debt that starts in credit is held there (nothing is owed, so nothing is
    // paid and no interest runs), so "Now" is Net worth's figure and the credit never grows.
    let scenario = d.scenarios.first().unwrap_or_else(|| panic!("a scenario"));
    let p = d.project(scenario, 10).unwrap_or_else(|| panic!("a projection"));
    assert_eq!(p.at_year(0).net_worth, now.net_worth);
    let path = p.accounts.iter().find(|a| a.account == card).unwrap_or_else(|| panic!("the card's path"));
    assert_eq!((path.start, path.end, path.liability), (Money::from_cents(-12_000), Money::from_cents(-12_000), true));
    assert_eq!(path.payoff, Some(crate::model::projection::Payoff::Clear));
    // Retirement never counts a debt, in credit or not.
    assert_eq!(d.retirement_counted(), plain.retirement_counted());
    assert!(d.retirement_accounts().iter().all(|a| !a.is_liability()));
}
