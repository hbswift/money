//! The projection engine against figures worked out independently (closed-form compound
//! interest, annuity and amortisation formulas, computed outside this code), plus rates as typed
//! and scenario editing.

use super::*;
use crate::model::{AccountCategory, Balance, Date, demo};

fn asset(balance: f64, rate: f64, monthly: f64) -> AccountStart {
    AccountStart { account: AccountId(1), liability: false, balance, annual_rate: rate, monthly }
}

fn debt(balance: f64, rate: f64, monthly: f64) -> AccountStart {
    AccountStart { account: AccountId(2), liability: true, balance, annual_rate: rate, monthly }
}

fn cents(units: f64) -> Money {
    Money::from_units_f64(units)
}

fn run(starts: &[AccountStart], years: u32) -> Projection {
    simulate(ScenarioId(9), starts, years)
}

#[test]
fn compound_growth_matches_the_closed_form() {
    // 10,000 × (1 + 0.06/12)^120 = 18,193.97
    let p = run(&[asset(10_000.0, 0.06, 0.0)], 10);
    assert_eq!(p.at_year(10).assets, cents(18_193.97));
    assert_eq!(p.at_year(10).net_worth, cents(18_193.97));
    assert_eq!(p.start().assets, cents(10_000.0));
}

#[test]
fn contributions_follow_the_annuity_formula() {
    // Growth, then the contribution, each month: 500 × ((1.005^360 − 1) / 0.005) = 502,257.52
    let p = run(&[asset(0.0, 0.06, 500.0)], 30);
    assert_eq!(p.end().assets, cents(502_257.52));
    assert_eq!(p.at_month(1).assets, cents(500.0), "nothing to grow in the first month");
}

#[test]
fn a_loan_pays_off_in_the_month_the_formula_says() {
    // n = −ln(1 − rB/P) / ln(1 + r) = 57.68 → the 58th payment clears 10,000 at 6% with 200/month.
    let loan = debt(10_000.0, 0.06, 200.0);
    assert_eq!(loan.payoff(), Some(Payoff::InMonths(58)));
    let p = run(&[loan], 5);
    assert!(p.at_month(57).liabilities.is_positive());
    assert_eq!(p.at_month(58).liabilities, Money::ZERO);
    assert_eq!(p.end().liabilities, Money::ZERO, "stays at zero; never negative");
}

#[test]
fn payoff_uses_the_full_interest_even_within_half_a_cent_of_the_payment() {
    // At 24% a year these loans accrue $20.004, $20 and $19.996 in month one.
    let over = debt(1_000.20, 0.24, 20.0);
    let flat = debt(1_000.00, 0.24, 20.0);
    let under = debt(999.80, 0.24, 20.0);
    assert_eq!(over.payoff(), Some(Payoff::Grows));
    assert_eq!(flat.payoff(), Some(Payoff::Never));
    assert_eq!(under.payoff(), Some(Payoff::InMonths(431)));
    let projection = run(&[under], 40);
    assert!(projection.at_month(430).liabilities.is_positive());
    assert_eq!(projection.at_month(431).liabilities, Money::ZERO);
    assert_eq!(projection.end().liabilities, Money::ZERO);
}

#[test]
fn a_thirty_year_mortgage_amortises_in_360_months() {
    // The level payment on 200,000 at 6% over 360 months is 1,199.10105…; at 1,199.11 the
    // 360th payment clears it, at 1,199.10 a few cents remain into month 361.
    assert_eq!(debt(200_000.0, 0.06, 1_199.11).payoff(), Some(Payoff::InMonths(360)));
    assert_eq!(debt(200_000.0, 0.06, 1_199.10).payoff(), Some(Payoff::InMonths(361)));
    let p = run(&[debt(200_000.0, 0.06, 1_199.11)], 30);
    assert_eq!(p.end().liabilities, Money::ZERO);
    assert!(p.at_year(29).liabilities > cents(13_000.0) && p.at_year(29).liabilities < cents(14_000.0));
}

#[test]
fn zero_rates_are_plain_sums() {
    let p = run(&[asset(1_000.0, 0.0, 100.0), debt(1_200.0, 0.0, 100.0)], 1);
    assert_eq!(p.end().assets, cents(2_200.0));
    assert_eq!(p.end().liabilities, Money::ZERO);
    assert_eq!(p.at_month(6).net_worth, cents(1_600.0 - 600.0));
    assert_eq!(debt(1_200.0, 0.0, 100.0).payoff(), Some(Payoff::InMonths(12)));
    // No payment and no interest: it never falls, and that's not "growing".
    assert_eq!(debt(500.0, 0.0, 0.0).payoff(), Some(Payoff::Never));
}

#[test]
fn negative_rates_depreciate_but_never_below_zero() {
    // A car losing 12% a year, compounded monthly: 30,000 × 0.99^12 = 26,591.55
    let p = run(&[asset(30_000.0, -0.12, 0.0)], 1);
    assert_eq!(p.end().assets, cents(26_591.55));
    // The steepest rate allowed, for forty years: shrinks toward zero, never past it.
    let p = run(&[asset(30_000.0, -0.5, 0.0)], 40);
    assert!(p.points.iter().all(|t| !t.assets.is_negative()));
    assert!(p.end().assets < cents(1.0));
    // An asset already below zero (an overdrawn account) doesn't compound.
    assert_eq!(asset(-100.0, 0.5, 0.0).step(-100.0), -100.0);
}

#[test]
fn a_payment_smaller_than_the_interest_grows_and_is_flagged() {
    // 2% a month on 10,000 is 200 of interest; paying 150 leaves
    // 10,000 × 1.02^12 − 150 × (1.02^12 − 1) / 0.02 = 10,670.60 after a year.
    let card = debt(10_000.0, 0.24, 150.0);
    assert_eq!(card.payoff(), Some(Payoff::Grows));
    let p = run(&[card], 1);
    assert_eq!(p.end().liabilities, cents(10_670.60));
    assert_eq!(p.growing_debts().collect::<Vec<_>>(), vec![AccountId(2)]);
    // Paying exactly the interest holds it flat: never paid off, but not growing.
    let flat = debt(10_000.0, 0.24, 200.0);
    assert_eq!(flat.payoff(), Some(Payoff::Never));
    assert_eq!(run(&[flat], 3).end().liabilities, cents(10_000.0));
    // Barely more than the interest: it falls, slowly. −ln(1 − 200/200.05) / ln(1.02) = 418.8,
    // so 419 months; at 1% on 100,000, 83.34 against 83.33 of interest takes 11,325 months,
    // more than the century the engine looks ahead.
    assert_eq!(debt(10_000.0, 0.24, 200.05).payoff(), Some(Payoff::InMonths(419)));
    assert_eq!(debt(100_000.0, 0.01, 83.34).payoff(), Some(Payoff::Beyond));
}

#[test]
fn a_payment_larger_than_the_balance_stops_at_zero_and_goes_nowhere_else() {
    let p = run(&[asset(1_000.0, 0.0, 0.0), debt(500.0, 0.20, 1_000.0)], 1);
    assert_eq!(p.at_month(1).liabilities, Money::ZERO);
    assert_eq!(p.end().liabilities, Money::ZERO);
    assert_eq!(p.end().assets, cents(1_000.0), "the stopped payment isn't added to an asset");
    assert_eq!(p.end().net_worth, cents(1_000.0));
    assert_eq!(debt(500.0, 0.2, 1_000.0).payoff(), Some(Payoff::InMonths(1)));
    assert_eq!(debt(0.0, 0.2, 1_000.0).payoff(), Some(Payoff::Clear));
    assert_eq!(asset(1.0, 0.0, 0.0).payoff(), None);
}

#[test]
fn one_and_forty_year_horizons() {
    let one = run(&[asset(1_000.0, 0.07, 0.0)], 1);
    assert_eq!(one.points.len(), 13);
    assert_eq!(one.years(), 1);
    // 1,000 × (1 + 0.07/12)^480 = 16,311.41
    let forty = run(&[asset(1_000.0, 0.07, 0.0)], 40);
    assert_eq!(forty.points.len(), 481);
    assert_eq!(forty.years(), 40);
    assert_eq!(forty.end().assets, cents(16_311.41));
    assert_eq!(forty.at_year(40), forty.end());
    // Out-of-range horizons are clamped, not trusted.
    assert_eq!(run(&[], 0).years(), 1);
    assert_eq!(run(&[], 99).years(), 40);
    assert_eq!(run(&[], 5).end(), Totals::default());
}

#[test]
fn milestones_within_the_horizon_always_end_on_it() {
    assert_eq!(milestone_years(1), vec![1]);
    assert_eq!(milestone_years(5), vec![1, 5]);
    assert_eq!(milestone_years(7), vec![1, 5, 7]);
    assert_eq!(milestone_years(10), vec![1, 5, 10]);
    assert_eq!(milestone_years(25), vec![1, 5, 10, 20, 25]);
    assert_eq!(milestone_years(40), vec![1, 5, 10, 20, 30, 40]);
    assert_eq!(milestone_years(0), vec![1]);
}

#[test]
fn net_worth_is_assets_minus_liabilities_in_cents() {
    let p = run(&[asset(250_000.0, 0.05, 1_000.0), debt(180_000.0, 0.065, 1_400.0)], 20);
    for t in &p.points {
        assert_eq!(t.net_worth, t.assets - t.liabilities);
    }
}

// ---- From the document ----

fn small_file() -> (Data, AccountId, AccountId) {
    let mut d = Data::new_file();
    let fund = d.add_account("Index fund", AccountCategory::Investment);
    let loan = d.add_account("Car loan", AccountCategory::Loan);
    let on = Date::new(2026, 11, 1).unwrap_or_else(demo::today);
    d.upsert_snapshot(on, "", vec![
        Balance { account: fund, amount: cents(10_000.0), by: Default::default() },
        Balance { account: loan, amount: cents(10_000.0), by: Default::default() },
    ]);
    (d, fund, loan)
}

#[test]
fn projections_start_from_the_latest_snapshot_and_use_defaults() {
    let (d, fund, loan) = small_file();
    let expected = d.scenarios.iter().find(|s| s.preset == Some(ScenarioPreset::Expected)).cloned();
    let expected = expected.unwrap_or_else(|| panic!("a new file has Expected"));
    let p = d.project(&expected, 10).unwrap_or_else(|| panic!("there's a snapshot"));
    assert_eq!(p.start(), d.current_totals());
    // Expected's defaults: investments 6% (10,000 × 1.005^120), loans 7% with no payment.
    assert_eq!(p.account(fund).map(|a| a.end), Some(cents(18_193.97)));
    assert_eq!(p.account(loan).and_then(|a| a.payoff), Some(Payoff::Grows));
    // Setting the loan's payment changes it.
    let mut d2 = d.clone();
    d2.set_assumption(expected.id, Assumption { account: loan, annual_rate_bp: 600, monthly: cents(200.0) });
    let s = d2.scenario(expected.id).cloned().unwrap_or_else(|| panic!("still there"));
    let p = d2.project(&s, 10).unwrap_or_else(|| panic!("projects"));
    assert_eq!(p.account(loan).and_then(|a| a.payoff), Some(Payoff::InMonths(58)));
    assert_eq!(p.end().liabilities, Money::ZERO);
}

#[test]
fn archived_accounts_and_missing_balances() {
    let (mut d, fund, _) = small_file();
    let extra = d.add_account("New savings", AccountCategory::Cash);
    let starts = d.projection_starts(&d.scenarios[0]).unwrap_or_default();
    assert_eq!(starts.iter().find(|a| a.account == extra).map(|a| a.balance), Some(0.0), "no balance yet: starts at zero");
    if let Some(a) = d.accounts.iter_mut().find(|a| a.id == fund) {
        a.archived = true;
    }
    // Archived with a balance still in the latest snapshot: held flat, so "now" is still the
    // net worth Net worth shows.
    let starts = d.projection_starts(&d.scenarios[0]).unwrap_or_default();
    let held = starts.iter().find(|a| a.account == fund);
    assert_eq!(held.map(|a| (a.balance, a.annual_rate, a.monthly)), Some((10_000.0, 0.0, 0.0)));
    for s in d.scenarios.clone() {
        let p = d.project(&s, 10).unwrap_or_else(|| panic!("projects"));
        assert_eq!(p.start(), d.current_totals(), "{}", s.name);
        assert_eq!(p.account(fund).map(|a| a.end), Some(cents(10_000.0)), "held at its balance");
    }
    // Once a later snapshot records it at zero (or leaves it out), it drops out.
    let on = Date::new(2026, 12, 1).unwrap_or_else(demo::today);
    d.record_balance(on, fund, Money::ZERO);
    let starts = d.projection_starts(&d.scenarios[0]).unwrap_or_default();
    assert!(starts.iter().all(|a| a.account != fund), "an archived account at zero isn't projected");
    assert_eq!(d.project(&d.scenarios[0], 1).map(|p| p.start()), Some(d.current_totals()));
}

#[test]
fn nothing_to_project_without_a_snapshot() {
    let mut d = Data::new_file();
    d.add_account("Checking", AccountCategory::Cash);
    assert!(d.project(&d.scenarios[0], 10).is_none());
    assert!(d.project_all(10).is_empty());
}

#[test]
fn the_demo_scenarios_fan_out() {
    let d = demo::data();
    let all = d.project_all(20);
    assert_eq!(all.len(), 3);
    for p in &all {
        assert_eq!(p.start(), d.current_totals(), "every line starts at today's net worth");
        assert_eq!(p.points.len(), 241);
    }
    let at10: Vec<Money> = all.iter().map(|p| p.at_year(10).net_worth).collect();
    assert!(at10[0] < at10[1] && at10[1] < at10[2], "conservative < expected < optimistic: {at10:?}");
    assert!(all.iter().all(|p| p.growing_debts().next().is_none()));
}

// ---- Rates as typed ----

#[test]
fn rates_parse_as_people_type_them() {
    assert_eq!(parse_rate("6.5"), Ok(650));
    assert_eq!(parse_rate(" 6.5% "), Ok(650));
    assert_eq!(parse_rate("7"), Ok(700));
    assert_eq!(parse_rate("6.25"), Ok(625));
    assert_eq!(parse_rate(".5"), Ok(50));
    assert_eq!(parse_rate("6."), Ok(600));
    assert_eq!(parse_rate("-12"), Ok(-1200));
    assert_eq!(parse_rate("\u{2212}1.5"), Ok(-150));
    assert_eq!(parse_rate("+3"), Ok(300));
    assert_eq!(parse_rate("0"), Ok(0));
    assert_eq!(parse_rate("50"), Ok(5000));
    assert_eq!(parse_rate("-50"), Ok(-5000));
    assert_eq!(parse_rate(""), Err(RateError::Empty));
    assert_eq!(parse_rate("abc"), Err(RateError::Invalid));
    assert_eq!(parse_rate("6,5"), Err(RateError::Invalid));
    assert_eq!(parse_rate("-"), Err(RateError::Invalid));
    assert_eq!(parse_rate("."), Err(RateError::Invalid));
    assert_eq!(parse_rate("1.2.3"), Err(RateError::Invalid));
    assert_eq!(parse_rate("6.125"), Err(RateError::TooManyDecimals));
    assert_eq!(parse_rate("50.01"), Err(RateError::OutOfRange));
    assert_eq!(parse_rate("-75"), Err(RateError::OutOfRange));
    assert_eq!(parse_rate("99999999999999"), Err(RateError::OutOfRange));
    assert!(RateError::OutOfRange.to_string().contains("50%"));
}

#[test]
fn rates_format_back_to_what_parses() {
    for bp in [0, 5, 50, 600, 625, 650, -1200, -150, 5000, -5000, 1] {
        assert_eq!(parse_rate(&format_rate(bp)), Ok(bp), "{bp}");
    }
    assert_eq!(format_rate(650), "6.5");
    assert_eq!(format_rate(625), "6.25");
    assert_eq!(format_rate(5), "0.05");
    assert_eq!(format_rate(-1200), "-12");
    assert_eq!(format_rate_percent(-1200), "\u{2212}12%");
    assert_eq!(format_rate_percent(725), "7.25%");
}

// ---- Editing scenarios ----

#[test]
fn scenarios_add_duplicate_rename_delete() {
    let (mut d, fund, _) = small_file();
    let expected = d.scenarios[1].id;
    d.set_assumption(expected, Assumption { account: fund, annual_rate_bp: 900, monthly: cents(50.0) });

    let copy = d.duplicate_scenario(expected).unwrap_or_else(|| panic!("duplicated"));
    assert_eq!(d.scenarios[2].id, copy, "right after the original");
    assert_eq!(d.scenarios[2].name, "Expected copy");
    assert_eq!(d.scenarios[2].assumptions, d.scenarios[1].assumptions);
    assert_eq!(d.scenarios[2].preset, Some(ScenarioPreset::Expected));
    let again = d.duplicate_scenario(expected);
    assert_eq!(again.and_then(|id| d.scenario(id)).map(|s| s.name.as_str()), Some("Expected copy 2"));

    assert!(d.rename_scenario(copy, "  Retire at 55 "));
    assert_eq!(d.scenario(copy).map(|s| s.name.as_str()), Some("Retire at 55"));
    assert!(d.scenario_name_taken("retire AT 55", None));
    assert!(!d.scenario_name_taken("retire at 55", Some(copy)), "its own name isn't taken");

    let added = d.add_scenario("Lean years", Some(ScenarioPreset::Conservative));
    assert_eq!(d.scenarios.last().map(|s| s.id), Some(added));

    let ids: Vec<ScenarioId> = d.scenarios.iter().map(|s| s.id).collect();
    for id in &ids[1..] {
        assert!(d.delete_scenario(*id));
    }
    assert_eq!(d.scenarios.len(), 1);
    assert!(!d.delete_scenario(ids[0]), "the last one stays");
    assert!(!d.delete_scenario(ScenarioId(999)));
}

#[test]
fn assumptions_set_and_reset_to_default() {
    let (mut d, fund, _) = small_file();
    let id = d.scenarios[0].id;
    let account = d.account(fund).cloned().unwrap_or_else(|| panic!("exists"));
    assert!(!d.scenarios[0].is_custom(fund));
    assert_eq!(d.scenarios[0].assumption(&account).annual_rate_bp, 400, "Conservative investment default");

    d.set_assumption(id, Assumption { account: fund, annual_rate_bp: 550, monthly: cents(300.0) });
    d.set_assumption(id, Assumption { account: fund, annual_rate_bp: 575, monthly: cents(300.0) });
    assert_eq!(d.scenarios[0].assumptions.len(), 1, "replaced, not added");
    assert!(d.scenarios[0].is_custom(fund));
    assert_eq!(d.scenarios[0].assumption(&account).annual_rate_bp, 575);

    assert!(d.reset_assumption(id, fund));
    assert!(!d.reset_assumption(id, fund));
    assert!(!d.scenarios[0].is_custom(fund));
    assert_eq!(d.scenarios[0].assumption(&account), d.scenarios[0].default_assumption(&account));
}

#[test]
fn default_scenarios_can_be_restored() {
    let mut d = Data::default();
    assert!(d.scenarios.is_empty());
    d.add_default_scenarios();
    let names: Vec<&str> = d.scenarios.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Conservative", "Expected", "Optimistic"]);
}
