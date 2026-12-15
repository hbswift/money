use super::*;
use crate::model::{AccountCategory as C, Balance, demo};

fn usd(units: i64) -> Money {
    Money::from_cents(units * 100)
}

fn pot(units: f64, kind: TaxTreatment) -> Pot {
    Pot { start: AccountStart { account: AccountId(0), liability: false, balance: units, annual_rate: 0.0, monthly: 0.0 }, kind }
}

fn one(age: u32, retire_age: u32) -> Vec<Retiree> {
    vec![Retiree { name: String::new(), born: 2026 - age as i32, retire_age }]
}

/// The worked example in the module's header: no growth, no inflation, retiring now at 60,
/// paid for until 63.
fn worked(free: f64) -> (Retirement, Vec<Pot>) {
    let r = Retirement {
        people: one(60, 60),
        monthly_spend: usd(1_000),
        inflation_bp: 0,
        end_age: 63,
        growth_after_bp: 0,
        income_tax_bp: 2_000,
        gains_tax_bp: 1_000,
        ..Retirement::default()
    };
    (r, vec![pot(10_000.0, TaxTreatment::Taxable), pot(20_000.0, TaxTreatment::Deferred), pot(free, TaxTreatment::Free)])
}

#[test]
fn the_worked_example_withdrawals_are_grossed_up_in_the_stated_order() {
    let (r, pots) = worked(11_000.0);
    let p = plan(&r, &pots, 2026, 0);
    assert_eq!(p.years_to_retire, 0);
    assert_eq!(p.at_retirement, usd(41_000));
    let rows: Vec<(u32, i64, i64, i64)> = p.rows.iter().map(|y| (y.ages[0], y.withdrawn.cents(), y.tax.cents(), y.end.cents())).collect();
    assert_eq!(
        rows,
        [
            // 10,000 gains-taxed leaves 9,000; the other 3,000 takes 3,750 income-taxed.
            (60, 1_375_000, 175_000, 2_725_000),
            // 12,000 after 20% tax takes 15,000.
            (61, 1_500_000, 300_000, 1_225_000),
            // The last 1,250 gives 1,000; the untaxed pot gives the other 11,000.
            (62, 1_225_000, 25_000, 0),
        ]
    );
    assert!(p.rows.iter().all(|y| y.spending == usd(12_000) && y.unmet.is_zero() && y.retired));
    assert!(p.lasts() && p.left().is_zero(), "exactly enough");
    // After tax, every year's withdrawal is the year's spending.
    assert!(p.rows.iter().all(|y| y.withdrawn - y.tax == y.spending));

    // A thousand less and the last year can't be paid: it runs out at 62.
    let (r, pots) = worked(10_000.0);
    let p = plan(&r, &pots, 2026, 0);
    assert_eq!(p.runs_out_at, Some(62));
    assert_eq!(p.rows[2].unmet, usd(1_000));
}

/// Real against nominal: 5% growth and 3% inflation, untaxed money only. Each year the
/// spending is taken at its start, inflated; what is left grows; the table is in today's money.
#[test]
fn results_are_in_todays_money() {
    let r = Retirement { people: one(60, 60), monthly_spend: usd(1_000), inflation_bp: 300, end_age: 62, growth_after_bp: 500, ..Retirement::default() };
    let p = plan(&r, &[pot(100_000.0, TaxTreatment::Free)], 2026, 0);
    // Year 1: (100,000 − 12,000) × 1.05 = 92,400 nominal, ÷ 1.03 = 89,708.74 in today's money.
    assert_eq!(p.rows[0].end, Money::from_cents(8_970_874));
    // Year 2: spending 12,360 nominal is still 12,000 today; (92,400 − 12,360) × 1.05 =
    // 84,042, ÷ 1.03² = 79,217.65.
    assert_eq!(p.rows[1].spending, usd(12_000));
    assert_eq!(p.rows[1].start, Money::from_cents(8_970_874));
    assert_eq!(p.rows[1].end, Money::from_cents(7_921_765));
    assert!(p.lasts());
}

#[test]
fn other_income_covers_spending_first_and_a_taxed_one_loses_the_income_rate() {
    let (mut r, pots) = worked(11_000.0);
    r.incomes = vec![
        Income { id: 1, name: "Pension".into(), monthly: usd(500), person: 0, from_age: 61, to_age: None, taxed: true },
        Income { id: 2, name: "Rent".into(), monthly: usd(100), person: 0, from_age: 60, to_age: Some(61), taxed: false },
    ];
    let p = plan(&r, &pots, 2026, 0);
    // 60: rent 1,200. 61 and 62: the pension, 6,000 less 20% = 4,800.
    assert_eq!(p.rows.iter().map(|y| y.income.cents()).collect::<Vec<_>>(), [120_000, 480_000, 480_000]);
    assert_eq!(p.rows[1].withdrawn - p.rows[1].tax, usd(12_000) - usd(4_800));
    assert!(p.lasts() && p.left().is_positive());
    // Income beyond the year's spending isn't saved and takes nothing out.
    r.incomes[1].monthly = usd(5_000);
    let p = plan(&r, &pots, 2026, 0);
    assert!(p.rows[0].withdrawn.is_zero() && p.rows[0].end == usd(41_000));
}

#[test]
fn before_retirement_the_accounts_move_as_projections_moves_them() {
    let mut d = Data::new_file();
    let brokerage = d.add_account("Brokerage", C::Investment);
    let k401 = d.add_account("401(k)", C::Retirement);
    let roth = d.add_account("Roth IRA", C::Retirement);
    let house = d.add_account("House", C::Property);
    let mortgage = d.add_account("Mortgage", C::Mortgage);
    let bal = |account, units: i64| Balance { account, amount: usd(units), by: Default::default() };
    d.upsert_snapshot(demo::today(), "", vec![bal(brokerage, 50_000), bal(k401, 200_000), bal(roth, 40_000), bal(house, 500_000), bal(mortgage, 300_000)]);
    let expected = d.retirement_scenario().map(|s| (s.id, s.name.clone())).unwrap_or_else(|| panic!("a scenario"));
    assert_eq!(expected.1, "Expected");
    d.set_assumption(expected.0, crate::model::Assumption { account: k401, annual_rate_bp: 600, monthly: usd(1_000) });
    // The guesses: a brokerage account is taxed on gains, a 401(k) as income, a Roth not at
    // all; the house and the mortgage don't count.
    let pots = d.retirement_pots();
    assert_eq!(pots.iter().map(|p| (p.start.account, p.kind)).collect::<Vec<_>>(), [(brokerage, TaxTreatment::Taxable), (k401, TaxTreatment::Deferred), (roth, TaxTreatment::Free)]);
    d.retire.people = one(55, 65);
    d.retire.monthly_spend = usd(4_000);
    d.retire.inflation_bp = 0;
    let a = d.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    assert_eq!(a.asked.years_to_retire, 10);
    // Savings at retirement equal Projections' figure for the same accounts ten years on.
    let projected = d.project(d.retirement_scenario().unwrap_or_else(|| panic!()), 10).unwrap_or_else(|| panic!("a projection"));
    let counted: Money = [brokerage, k401, roth].iter().filter_map(|id| projected.account(*id)).map(|x| x.end).sum();
    assert!((a.asked.at_retirement - counted).abs() <= Money::from_cents(2), "{:?} vs {counted:?}", a.asked.at_retirement);
    assert!(a.asked.rows[..10].iter().all(|y| !y.retired && y.withdrawn.is_zero()));
    assert!(a.asked.rows[10].retired);
    // Unticking an account, and ticking the house, change what counts.
    d.retire.counted = vec![(roth, false), (house, true)];
    assert_eq!(d.retirement_pots().iter().map(|p| p.start.account).collect::<Vec<_>>(), [brokerage, k401, house]);
    // A treatment set by hand wins over the guess.
    if let Some(acc) = d.accounts.iter_mut().find(|x| x.id == brokerage) {
        acc.tax = Some(TaxTreatment::Free);
    }
    assert_eq!(d.retirement_pots()[0].kind, TaxTreatment::Free);
}

#[test]
fn the_earliest_age_is_the_first_that_lasts_and_the_four_percent_rule_sits_beside_it() {
    // Untaxed money, no growth or inflation, 12,000 a year, to 90.
    let base = Retirement { people: one(50, 65), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 90, growth_after_bp: 0, ..Retirement::default() };
    // 300,000 pays for 25 years: retiring at 65 it lasts to 90 exactly, and no earlier does.
    let a = answer(&base, &[pot(300_000.0, TaxTreatment::Free)], 2026);
    assert!(a.asked.lasts());
    assert_eq!(a.earliest, Some(65));
    assert_eq!(a.four_percent, FourPercent { needs: usd(300_000), has: usd(300_000) });
    assert!(a.four_percent.enough());
    // 420,000 pays for 35 years: 55 would do.
    let a = answer(&base, &[pot(420_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.earliest, Some(55));
    // 240,000 pays for 20: asking for 65 fails at 85, and 70 is the earliest that works.
    let a = answer(&base, &[pot(240_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.asked.runs_out_at, Some(85));
    assert_eq!(a.earliest, Some(70));
    assert!(!a.four_percent.enough());
    // Nothing saved: no age works.
    assert_eq!(answer(&base, &[], 2026).earliest, None);
    // A couple: retired once both are; the money must last until the younger is 90.
    let couple = Retirement { people: vec![Retiree { name: "A".into(), born: 1966, retire_age: 62 }, Retiree { name: "B".into(), born: 1970, retire_age: 60 }], ..base.clone() };
    let p = plan(&couple, &[pot(500_000.0, TaxTreatment::Free)], 2026, 0);
    assert_eq!(p.years_to_retire, 4, "B is 56 and retires at 60; A reaches 62 sooner");
    assert_eq!(p.rows.len(), 34, "until B is 90");
    assert_eq!(p.rows[4].ages, [64, 60]);
}

#[test]
fn the_untouched_page_isnt_written_and_an_old_file_reads() {
    let d = Data::new_file();
    let json = serde_json::to_string(&d).unwrap_or_default();
    assert!(!json.contains("retire") && !json.contains("\"tax\""));
    assert!(d.retirement_answer(demo::today()).is_none(), "nothing to test yet");
    let mut e = d.clone();
    e.retire.people = one(40, 60);
    e.retire.monthly_spend = usd(3_000);
    e.retire.incomes.push(Income { id: 99, name: "Social Security".into(), monthly: usd(2_000), person: 0, from_age: 67, to_age: None, taxed: true });
    let back: Data = serde_json::from_str(&serde_json::to_string(&e).unwrap_or_default()).unwrap_or_else(|x| panic!("{x}"));
    assert_eq!(back.retire, e.retire);
    let old: Account = serde_json::from_str(r#"{"id":7,"name":"Roth IRA","category":"retirement"}"#).unwrap_or_else(|x| panic!("{x}"));
    assert_eq!((old.tax, old.tax_treatment()), (None, TaxTreatment::Free));
}

#[test]
fn a_plan_that_tests_no_retired_year_doesnt_last() {
    let base = Retirement { people: one(50, 90), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 90, growth_after_bp: 0, ..Retirement::default() };
    // Retiring at the end age: there is no retired year, so nothing was asked of the money.
    let p = plan(&base, &[], 2026, 0);
    assert!(!p.tested() && p.runs_out_at.is_none());
    assert!(!p.lasts(), "nothing tested isn't \"it works\"");
    assert!(!answer(&base, &[], 2026).asked.lasts());
    // A couple with nothing saved. Moving both later pushes the partner's retirement past the
    // end of the test, which used to count as a plan that works.
    let couple = Retirement {
        people: vec![Retiree { name: "A".into(), born: 1976, retire_age: 50 }, Retiree { name: "B".into(), born: 1996, retire_age: 85 }],
        ..base.clone()
    };
    let shifted = plan(&couple, &[], 2026, 5);
    assert!(!shifted.tested() && !shifted.lasts());
    assert_eq!(answer(&couple, &[], 2026).earliest, None, "no age works with nothing saved");
    // With money it is a real answer again.
    assert!(plan(&couple, &[pot(1_000_000.0, TaxTreatment::Free)], 2026, 0).lasts());
}

#[test]
fn an_archived_account_that_still_has_a_balance_is_listed_so_the_total_is_what_the_plan_starts_from() {
    let mut d = Data::new_file();
    let (savings, old) = (d.add_account("Savings", C::Cash), d.add_account("Old 401(k)", C::Retirement));
    let bal = |account, units| Balance { account, amount: usd(units), by: Default::default() };
    d.upsert_snapshot(demo::today(), "", vec![bal(savings, 10_000), bal(old, 500_000)]);
    d.set_archived(old, true);
    let listed: Vec<AccountId> = d.retirement_accounts().iter().map(|a| a.id).collect();
    assert_eq!(listed, [savings, old], "the archived one is there to untick");
    let counted = |d: &Data| -> Money {
        d.retirement_accounts().iter().filter(|a| d.counts_toward_retirement(a)).filter_map(|a| d.latest_balance(a.id)).fold(Money::ZERO, |x, y| x + y)
    };
    let starts = |d: &Data| Money::from_units_f64(d.retirement_pots().iter().map(|p| p.start.balance).sum());
    assert_eq!((counted(&d), starts(&d)), (usd(510_000), usd(510_000)));
    d.retire.counted.push((old, false));
    assert_eq!((counted(&d), starts(&d)), (usd(10_000), usd(10_000)));
    // An archived account recorded at zero isn't held, and isn't listed.
    d.upsert_snapshot(demo::today(), "", vec![bal(savings, 10_000), bal(old, 0)]);
    assert_eq!(d.retirement_accounts().len(), 1);
}

#[test]
fn an_overdrawn_account_counts_as_nothing_in_the_total_as_in_the_plan() {
    let mut d = Data::new_file();
    let (savings, checking) = (d.add_account("Savings", C::Cash), d.add_account("Checking", C::Cash));
    let bal = |account, units| Balance { account, amount: usd(units), by: Default::default() };
    d.upsert_snapshot(demo::today(), "", vec![bal(savings, 12_000), bal(checking, -1_000)]);
    d.retire.people = one(60, 60);
    d.retire.monthly_spend = usd(100);
    d.retire.inflation_bp = 0;
    // The plan can't spend a negative balance and doesn't take it off the savings: it
    // starts from 12,000. The page's total says the same, not 11,000.
    let starts = d.retirement_answer(demo::today()).map(|a| a.asked.rows[0].start);
    assert_eq!(starts, Some(usd(12_000)));
    assert_eq!(d.retirement_counted(), usd(12_000));
    d.retire.counted.push((savings, false));
    assert_eq!(d.retirement_counted(), Money::ZERO);
}

#[test]
fn a_joint_suggestion_preserves_the_requested_gap_and_both_age_limits() {
    let mut r = Retirement { people: one(60, 65), monthly_spend: usd(1_000), ..Retirement::default() };
    r.people.extend(one(60, 62));
    let pots = [pot(1_000_000.0, TaxTreatment::Free)];
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(63));
    r.people.reverse();
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(60));

    // No legal shift if someone would have to retire after the maximum age.
    r.people = one(60, 59);
    r.people.extend(one(65, MAX_RETIRE_AGE));
    r.end_age = 120;
    assert_eq!(answer(&r, &pots, 2026).earliest, None);
    r.people.reverse();
    assert_eq!(answer(&r, &pots, 2026).earliest, None);
}
