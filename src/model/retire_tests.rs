use super::*;
use crate::model::{AccountCategory as C, Balance, Data, demo};

fn usd(units: i64) -> Money {
    Money::from_cents(units * 100)
}

fn pot(units: f64, kind: TaxTreatment) -> Pot {
    Pot { start: AccountStart { account: AccountId(0), liability: false, balance: units, annual_rate: 0.0, monthly: 0.0 }, kind, basis: 0.0 }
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
    assert_eq!(a.earliest, Some(vec![65]));
    assert_eq!(a.four_percent, FourPercent { needs: usd(300_000), has: usd(300_000) });
    assert!(a.four_percent.enough());
    // 420,000 pays for 35 years: 55 would do.
    let a = answer(&base, &[pot(420_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.earliest, Some(vec![55]));
    // 240,000 pays for 20: asking for 65 fails at 85, and 70 is the earliest that works.
    let a = answer(&base, &[pot(240_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.asked.runs_out_at, Some(85));
    assert_eq!(a.earliest, Some(vec![70]));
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
fn a_joint_suggestion_moves_each_earlier_until_they_reach_now_and_keeps_the_age_limits() {
    let mut r = Retirement { people: one(60, 65), monthly_spend: usd(1_000), ..Retirement::default() };
    r.people.extend(one(60, 62));
    let pots = [pot(1_000_000.0, TaxTreatment::Free)];
    // It kept the gap between the typed ages (63 & 60), though both could retire now.
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![60, 60]));
    r.people.reverse();
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![60, 60]));

    // Someone already past their age bounds nothing: with the other typed at the oldest age
    // allowed, both retire now (it used to find no age at all).
    r.people = one(60, 59);
    r.people.extend(one(65, MAX_RETIRE_AGE));
    r.end_age = 120;
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![60, 65]));
    r.people.reverse();
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![65, 60]));
    // No legal shift if the plan needs someone to retire after the maximum age.
    r.people = one(60, MAX_RETIRE_AGE);
    r.end_age = 120;
    assert_eq!(answer(&r, &[pot(10.0, TaxTreatment::Free)], 2026).earliest, None);
}

/// Alex is 56 and would retire at 65; Sam is 67 and typed 65 (two years past). Roth money only.
fn couple_one_past(saved: f64) -> (Retirement, Vec<Pot>) {
    let r = Retirement {
        people: vec![Retiree { name: "Alex".into(), born: 1970, retire_age: 65 }, Retiree { name: "Sam".into(), born: 1959, retire_age: 65 }],
        monthly_spend: usd(4_000),
        end_age: 95,
        growth_after_bp: 400,
        ..Retirement::default()
    };
    (r, vec![pot(saved, TaxTreatment::Free)])
}

#[test]
fn a_partner_past_their_age_retires_now_and_doesnt_bound_the_earliest() {
    let (r, pots) = couple_one_past(2_000_000.0);
    let a = answer(&r, &pots, 2026);
    assert!(a.asked.lasts());
    assert_eq!(a.asked_ages, [65, 67], "Sam retires now");
    // It said "the earliest that works is 2 years later, at 67" beside a plan that worked.
    let e = a.earliest.clone().unwrap();
    assert!(e[0] <= 65 && e[1] == 67, "{e:?}");
    // Retiring at those ages is the plan found, and finds the same answer again.
    let mut tried = r.clone();
    for (p, age) in tried.people.iter_mut().zip(&e) {
        p.retire_age = *age;
    }
    let again = answer(&tried, &pots, 2026);
    assert!(again.asked.lasts());
    assert_eq!(again.earliest, Some(e.clone()));
    assert_eq!(again.asked_ages, e);
    // Every earlier age than the answer runs short.
    let shift = e[0] as i32 - 65;
    assert!(((56 - 65)..shift).all(|s| !plan(&r, &pots, 2026, s).lasts()));
    assert!(plan(&r, &pots, 2026, shift).lasts());
}

/// Asserts what every answer must be for a couple whose second person is past their age: that
/// partner held at their age now, the first at their typed age moved, the plan found lasting,
/// and pressing Try (those ages typed) giving the same answer again.
fn held_now_and_stable(r: &Retirement, pots: &[Pot]) -> Vec<u32> {
    let a = answer(r, pots, 2026);
    let e = a.earliest.clone().unwrap_or_else(|| panic!("no age found for {:?}", r.people));
    assert_eq!(e[1], (2026 - r.people[1].born) as u32, "the partner past their age retires now: {e:?}");
    let shift = e[0] as i32 - r.people[0].retire_age as i32;
    assert!(plan(r, pots, 2026, shift).lasts());
    assert_eq!(retire_ages(r, 2026, shift), e);
    let mut tried = r.clone();
    for (p, age) in tried.people.iter_mut().zip(&e) {
        p.retire_age = *age;
    }
    let again = answer(&tried, pots, 2026);
    assert!(again.asked.lasts());
    assert_eq!(again.earliest, Some(e.clone()));
    e
}

#[test]
fn a_partner_past_their_age_stays_now_when_the_answer_is_later() {
    // 56 and 67, both typed 65, too little saved: Sam is already retired. The answer moved Sam
    // too ("…at 70, with your partner retiring at 70").
    let (mut r, _) = couple_one_past(0.0);
    r.monthly_spend = usd(1_000);
    r.inflation_bp = 0;
    r.growth_after_bp = 0;
    let pots = [pot(300_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    assert!(!a.asked.lasts());
    assert_eq!(a.asked_ages, [65, 67]);
    assert_eq!(held_now_and_stable(&r, &pots), [70, 67]);
    // Every shift between asked and answer runs short.
    assert!((0..5).all(|s| !plan(&r, &pots, 2026, s).lasts()));
}

#[test]
fn a_partner_past_their_age_doesnt_cap_how_late_the_other_can_retire() {
    // 44 and 79, typed 45 and 78: retiring at 79 lasts exactly, but the search stopped at
    // 110 − 78 years of shift (Alex at 77) and found nothing.
    let r = Retirement {
        people: vec![Retiree { name: String::new(), born: 2026 - 44, retire_age: 45 }, Retiree { name: String::new(), born: 2026 - 79, retire_age: 78 }],
        monthly_spend: usd(1_000),
        inflation_bp: 0,
        growth_after_bp: 0,
        end_age: 95,
        ..Retirement::default()
    };
    let pots = [pot(192_000.0, TaxTreatment::Free)];
    assert_eq!(held_now_and_stable(&r, &pots), [79, 79]);
    // 50 and 86, typed 60 and 85: Alex retiring at 92 lasts.
    let (mut r, _) = couple_one_past(0.0);
    r.people = vec![Retiree { name: String::new(), born: 1976, retire_age: 60 }, Retiree { name: String::new(), born: 1940, retire_age: 85 }];
    let pots = [pot(600_000.0, TaxTreatment::Free)];
    assert!(plan(&r, &pots, 2026, 32).lasts());
    let e = held_now_and_stable(&r, &pots);
    assert!(e[0] > 85 && e[0] <= 92, "{e:?}");
    // Reversed, the same answer reversed.
    let mut reversed = r.clone();
    reversed.people.reverse();
    let mut back = answer(&reversed, &pots, 2026).earliest.unwrap();
    back.reverse();
    assert_eq!(back, e);
}

#[test]
fn both_past_their_ages_retire_now_and_now_is_the_earliest() {
    let r = Retirement {
        people: vec![Retiree { name: String::new(), born: 1956, retire_age: 65 }, Retiree { name: String::new(), born: 1958, retire_age: 66 }],
        monthly_spend: usd(1_000),
        ..Retirement::default()
    };
    let a = answer(&r, &[pot(1_000_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.asked.years_to_retire, 0);
    assert_eq!(a.asked_ages, [70, 68]);
    assert_eq!(a.earliest, Some(vec![70, 68]));
    // Too little for now: the first ages that work, later, still from now.
    let a = answer(&r, &[pot(150_000.0, TaxTreatment::Free)], 2026);
    let e = a.earliest.unwrap();
    assert!(e[0] >= 70 && e[1] >= 68 && e != [70, 68], "{e:?}");
    assert!(!a.asked.lasts());
}

fn pot_full(units: f64, kind: TaxTreatment, basis: f64, rate: f64, monthly: f64) -> Pot {
    Pot { start: AccountStart { account: AccountId(0), liability: false, balance: units, annual_rate: rate, monthly }, kind, basis }
}

/// (withdrawn, tax, end) in cents, every year.
fn rows(p: &Plan) -> Vec<(i64, i64, i64)> {
    p.rows.iter().map(|y| (y.withdrawn.cents(), y.tax.cents(), y.end.cents())).collect()
}

fn gains_plan(r: &Retirement, pots: &[Pot]) -> Plan {
    plan(r, pots, 2026, 0)
}

/// The figures below come from an independent year-by-year computation of the rule as the
/// owner stated it (written apart from this code, in Python, from the brief's words).
#[test]
fn the_gains_rate_is_taken_on_the_gain_only_the_headers_example() {
    let r = Retirement { people: one(60, 60), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 63, growth_after_bp: 0, income_tax_bp: 2_000, gains_tax_bp: 1_000, ..Retirement::default() };
    let with = |basis| [pot_full(20_000.0, TaxTreatment::Taxable, basis, 0.0, 0.0), pot_full(20_000.0, TaxTreatment::Free, 0.0, 0.0, 0.0)];
    // A $15,000 cost: 2.5% is lost on the way, the pot runs out in year 2 and the rest comes
    // from the untaxed money.
    assert_eq!(rows(&gains_plan(&r, &with(15_000.0))), [(1_230_769, 30_769, 2_769_231), (1_219_231, 19_231, 1_550_000), (1_200_000, 0, 350_000)]);
    // No known cost: all of it is gain, as before.
    assert_eq!(rows(&gains_plan(&r, &with(0.0))), [(1_333_333, 133_333, 2_666_667), (1_266_667, 66_667, 1_400_000), (1_200_000, 0, 200_000)]);
    // All of it cost: nothing is taxed. A cost above the value counts as the value.
    let untaxed = [(1_200_000, 0, 2_800_000), (1_200_000, 0, 1_600_000), (1_200_000, 0, 400_000)];
    assert_eq!(rows(&gains_plan(&r, &with(20_000.0))), untaxed);
    assert_eq!(rows(&gains_plan(&r, &with(30_000.0))), untaxed);
}

#[test]
fn contributions_add_to_the_cost_and_growth_doesnt() {
    // 58, retiring at 60, until 66: a gains-taxed account of $10,000 (cost $5,000) at 6% with
    // $500 a month, and $30,000 taxed as income at 5% with $200; $1,500 a month at 3%
    // inflation, 4% after retirement, gains 15%, income 22%.
    let r = Retirement { people: one(58, 60), monthly_spend: usd(1_500), inflation_bp: 300, end_age: 66, growth_after_bp: 400, income_tax_bp: 2_200, gains_tax_bp: 1_500, ..Retirement::default() };
    let pots = [pot_full(10_000.0, TaxTreatment::Taxable, 5_000.0, 0.06, 500.0), pot_full(30_000.0, TaxTreatment::Deferred, 0.0, 0.05, 200.0)];
    let want = [(0, 0, 4_929_630), (0, 0, 5_860_402), (1_882_245, 82_245, 4_016_780), (2_223_242, 423_242, 1_810_951), (1_810_951, 398_409, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0)];
    let got = rows(&gains_plan(&r, &pots));
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g.0 - w.0).abs() <= 1 && (g.1 - w.1).abs() <= 1 && (g.2 - w.2).abs() <= 1, "{got:?}");
    }
    // Growth with no cost and nothing paid in is all gain: the rule before, to the cent.
    let r = Retirement { people: one(58, 60), monthly_spend: usd(2_000), inflation_bp: 300, end_age: 66, growth_after_bp: 500, gains_tax_bp: 1_500, ..Retirement::default() };
    let got = rows(&gains_plan(&r, &[pot_full(100_000.0, TaxTreatment::Taxable, 0.0, 0.06, 0.0)]));
    let want = [(0, 0, 10_307_552), (0, 0, 10_624_562), (2_823_529, 423_529, 7_952_509), (2_823_529, 423_529, 5_228_571), (2_823_529, 423_529, 2_451_742), (2_451_742, 367_761, 0), (0, 0, 0), (0, 0, 0)];
    for (g, w) in got.iter().zip(want) {
        assert!((g.0 - w.0).abs() <= 1 && (g.1 - w.1).abs() <= 1 && (g.2 - w.2).abs() <= 1, "{got:?}");
    }
}

#[test]
fn money_taken_out_before_retirement_takes_its_share_of_the_grown_balances_basis() {
    // $20,000 (cost $15,000) at 12% with −$500 a month (only a file can say so), for a year,
    // then $12,000 out at 20% on gains. Each month grows by 1% and then loses $500, taking
    // 500 ÷ the grown balance of the basis: $16,195.25 with a basis of $10,779.35, so the year
    // takes $12,860.12, $860.12 of it tax (exact fractions; it took the share of the balance
    // before growth and said $866.26).
    let r = Retirement { people: one(59, 60), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 61, growth_after_bp: 0, gains_tax_bp: 2_000, ..Retirement::default() };
    let p = plan(&r, &[pot_full(20_000.0, TaxTreatment::Taxable, 15_000.0, 0.12, -500.0)], 2026, 0);
    assert_eq!(p.at_retirement, Money::from_cents(1_619_525));
    let (withdrawn, tax, end) = rows(&p)[1];
    assert!((withdrawn - 1_286_012).abs() <= 1 && (tax - 86_012).abs() <= 1 && (end - 333_513).abs() <= 1, "{:?}", rows(&p));
}

#[test]
fn a_known_cost_can_only_bring_the_earliest_age_forward() {
    let r = Retirement { people: one(50, 65), monthly_spend: usd(3_000), inflation_bp: 0, end_age: 90, growth_after_bp: 0, gains_tax_bp: 3_000, ..Retirement::default() };
    let at = |basis| answer(&r, &[pot_full(800_000.0, TaxTreatment::Taxable, basis, 0.0, 0.0)], 2026).earliest.map(|e| e[0]);
    let (none, half, all) = (at(0.0), at(400_000.0), at(800_000.0));
    // All gain: 36,000 a year costs 51,428.57 out of 800,000: 15.6 years, so from 75. All cost:
    // 22.2 years, from 68. Half: 15% on everything taken.
    assert_eq!((none, all), (Some(75), Some(68)));
    assert!(half > all && half < none, "{half:?}");
}

#[test]
fn an_overdrawn_account_counts_as_nothing_at_retirement_too() {
    // Only a file can give an asset a negative monthly amount: this one is below zero by
    // retirement and used to take $10,000 off the other's $200,000.
    let r = Retirement { people: one(50, 60), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 65, growth_after_bp: 0, income_tax_bp: 0, gains_tax_bp: 0, ..Retirement::default() };
    let pots = [pot_full(10_000.0, TaxTreatment::Free, 0.0, 0.0, -1_000.0), pot_full(200_000.0, TaxTreatment::Free, 0.0, 0.0, 0.0)];
    let p = plan(&r, &pots, 2026, 0);
    assert_eq!(p.at_retirement, usd(200_000));
    assert!(p.rows.iter().all(|y| !y.end.is_negative() && !y.start.is_negative()));
    assert_eq!(p.rows[1].end, usd(200_000), "the overdrawn one is nothing, not a debt on the other");
}

#[test]
fn the_known_cost_is_counted_against_the_snapshot_the_plan_starts_from() {
    use crate::model::holdings::HoldingInput;
    // A recorded at $20,000 on Jan 1 with a holding costing $15,000; only B ($10,000, no cost)
    // recorded on Feb 1. The plan starts with $10,000 and no basis: the page said all $10,000
    // had a known cost, from an older balance of A.
    let mut d = Data::new_file();
    let a = d.add_account("A", C::Investment);
    let b = d.add_account("B", C::Investment);
    let bal = |account, units| Balance { account, amount: usd(units), by: Default::default() };
    d.upsert_snapshot(crate::model::Date::new(2026, 1, 1).unwrap(), "", vec![bal(a, 20_000)]);
    d.upsert_snapshot(crate::model::Date::new(2026, 2, 1).unwrap(), "", vec![bal(b, 10_000)]);
    d.add_holding(a, HoldingInput { name: "A fund".into(), value: usd(20_000), cost: Some(usd(15_000)), ..Default::default() });
    assert_eq!(d.known_cost(a), Money::ZERO);
    assert_eq!(d.retirement_gains_cost(), (usd(10_000), Money::ZERO));
    let pots = d.retirement_pots();
    assert_eq!(pots.iter().map(|p| (p.start.account, p.start.balance, p.basis)).collect::<Vec<_>>(), [(a, 0.0, 0.0), (b, 10_000.0, 0.0)]);
    // What the pots start with is what the page counts.
    let known: f64 = pots.iter().map(|p| p.basis).sum();
    assert_eq!(Money::from_units_f64(known), d.retirement_gains_cost().1);
}

#[test]
fn a_holdings_cost_is_what_the_plan_starts_with() {
    use crate::model::holdings::{HoldingInput, Quantity};
    let mut d = Data::new_file();
    let brokerage = d.add_account("Brokerage", C::Investment);
    let roth = d.add_account("Roth IRA", C::Retirement);
    d.upsert_snapshot(demo::today(), "", vec![
        Balance { account: brokerage, amount: usd(50_000), by: Default::default() },
        Balance { account: roth, amount: usd(20_000), by: Default::default() },
    ]);
    let h = |ticker: &str, value, cost| HoldingInput { ticker: ticker.into(), quantity: Quantity::parse("1").unwrap(), value: usd(value), cost, ..Default::default() };
    d.add_holding(brokerage, h("VTI", 30_000, Some(usd(18_000))));
    // A cost above the value counts as the value; one with no cost counts as all gain.
    d.add_holding(brokerage, h("BND", 10_000, Some(usd(12_000))));
    d.add_holding(brokerage, h("VXUS", 5_000, None));
    d.add_holding(roth, h("VOO", 20_000, Some(usd(1_000))));
    assert_eq!(d.known_cost(brokerage), usd(28_000));
    assert_eq!(d.retirement_gains_cost(), (usd(50_000), usd(28_000)), "the Roth isn't taxed on gains");
    let pots = d.retirement_pots();
    let basis: Vec<(AccountId, f64)> = pots.iter().map(|p| (p.start.account, p.basis)).collect();
    assert_eq!(basis, [(brokerage, 28_000.0), (roth, 0.0)]);
    // An account made a debt counts no holdings (and no longer counts at all).
    assert!(d.update_account(brokerage, "Brokerage", C::Loan));
    assert_eq!(d.known_cost(brokerage), Money::ZERO);
    assert_eq!(d.retirement_gains_cost(), (Money::ZERO, Money::ZERO));
}

/// A couple with untaxed money only, $1,000 a month, no growth or inflation, to 95.
fn couple(ages: [u32; 2], typed: [u32; 2]) -> Retirement {
    Retirement {
        people: vec![
            Retiree { name: "A".into(), born: 2026 - ages[0] as i32, retire_age: typed[0] },
            Retiree { name: "B".into(), born: 2026 - ages[1] as i32, retire_age: typed[1] },
        ],
        monthly_spend: usd(1_000),
        inflation_bp: 0,
        growth_after_bp: 0,
        end_age: 95,
        ..Retirement::default()
    }
}

/// Sets the typed ages to the answer (what Try does) and asserts the plan as asked then
/// lasts and the answer is the same.
fn tried_again(r: &Retirement, pots: &[Pot], e: &[u32]) {
    let mut tried = r.clone();
    for (p, age) in tried.people.iter_mut().zip(e) {
        p.retire_age = *age;
    }
    let again = answer(&tried, pots, 2026);
    assert!(again.asked.lasts(), "{:?} → {e:?}", r.people);
    assert_eq!(again.asked_ages, e, "{:?}", r.people);
    assert_eq!(again.earliest.as_deref(), Some(e), "{:?} → {e:?}", r.people);
}

#[test]
fn someone_at_their_age_doesnt_hold_back_a_partner_who_could_retire_sooner() {
    // A is 65 with 65 typed, B 60 with 65 typed. B could retire now (the plan at shift −5
    // lasts), but the search started where A reached now and said 65 & 65 was the earliest.
    let pots = [pot(2_000_000.0, TaxTreatment::Free)];
    let r = couple([65, 60], [65, 65]);
    assert!(plan(&r, &pots, 2026, -5).lasts());
    let a = answer(&r, &pots, 2026);
    assert_eq!(a.asked_ages, [65, 65]);
    assert_eq!(a.earliest, Some(vec![65, 60]));
    tried_again(&r, &pots, &[65, 60]);
    // 64 typed for A is the same plan (A retires now either way) and the same answer.
    assert_eq!(answer(&couple([65, 60], [64, 65]), &pots, 2026).earliest, Some(vec![65, 60]));
    // Reversed, reversed.
    assert_eq!(answer(&couple([60, 65], [65, 65]), &pots, 2026).earliest, Some(vec![60, 65]));
}

#[test]
fn both_ahead_by_different_gaps_each_move_until_they_reach_now() {
    // 60 and 62, both typed 65: it stopped at 62 & 62 and never tried A at 60. Moving the
    // first who reaches now like someone past their age would answer 62 & 62 and then, after
    // Try, 60 & 62.
    let pots = [pot(2_000_000.0, TaxTreatment::Free)];
    let r = couple([60, 62], [65, 65]);
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![60, 62]));
    tried_again(&r, &pots, &[60, 62]);
    // With too little money for now, both move later together from their typed ages: B is
    // held at now only until A's move takes B's typed age past it.
    let pots = [pot(360_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    let e = a.earliest.clone().unwrap_or_else(|| panic!("an age works"));
    assert_eq!(e, [65, 65], "30 years of $12,000 from when A, the younger, is 65 until A is 95: {e:?}");
    tried_again(&r, &pots, &e);
}

#[test]
fn everyone_exactly_at_their_age_retires_now_or_all_move_later() {
    let r = couple([60, 62], [60, 62]);
    let a = answer(&r, &[pot(2_000_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.asked_ages, [60, 62]);
    assert_eq!(a.earliest, Some(vec![60, 62]));
    // Too little for now: both move later by the same years.
    let pots = [pot(300_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    assert!(!a.asked.lasts());
    assert_eq!(a.earliest, Some(vec![70, 72]), "25 years of $12,000 to A's 95");
    tried_again(&r, &pots, &[70, 72]);
}

#[test]
fn a_partner_at_the_oldest_age_still_lets_an_answer_be_found() {
    // A partner aged 111, typed 110 the year before (so 111 after Try): the range of shifts
    // was empty and the page said "On track…" beside "No retirement age up to 95…".
    let pots = [pot(2_000_000.0, TaxTreatment::Free)];
    for typed in [110, 111] {
        let r = couple([70, 111], [79, typed]);
        let a = answer(&r, &pots, 2026);
        assert!(a.asked.lasts());
        assert_eq!(a.earliest, Some(vec![70, 111]), "typed {typed}");
        tried_again(&r, &pots, &[70, 111]);
        // Nobody ahead: everyone retires now.
        let r = couple([79, 111], [79, typed]);
        let a = answer(&r, &pots, 2026);
        assert!(a.asked.lasts());
        assert_eq!(a.earliest, Some(vec![79, 111]), "typed {typed}");
    }
}

#[test]
fn a_single_person_ahead_at_or_past_their_age() {
    let base = |age, typed| Retirement { people: one(age, typed), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 95, growth_after_bp: 0, ..Retirement::default() };
    let plenty = [pot(2_000_000.0, TaxTreatment::Free)];
    let short = [pot(240_000.0, TaxTreatment::Free)];
    for age in [60, 65, 70] {
        let r = base(age, 65);
        let a = answer(&r, &plenty, 2026);
        assert_eq!(a.asked_ages, [age.max(65)]);
        assert_eq!(a.earliest, Some(vec![age]), "plenty: retire now at {age}");
        // 20 years of $12,000 from 75 to 95, whatever the age now.
        assert_eq!(answer(&r, &short, 2026).earliest, Some(vec![75]), "age {age}");
    }
}

#[test]
fn every_couples_answer_lasts_is_found_when_the_plan_does_and_is_the_same_after_try() {
    let ages = [50, 58, 60, 62, 65, 67, 70, 80];
    let typed = [55, 60, 62, 65, 70, 80];
    for &a in &ages {
        for &b in &ages {
            for &ta in &typed {
                for &tb in &typed {
                    for saved in [150_000.0, 400_000.0, 2_000_000.0] {
                        let r = couple([a, b], [ta, tb]);
                        let pots = [pot(saved, TaxTreatment::Free)];
                        let ans = answer(&r, &pots, 2026);
                        if ans.asked.lasts() {
                            assert!(ans.earliest.is_some(), "{:?} lasts as asked", r.people);
                        }
                        // Each moves earlier until they reach now: when everyone retiring now
                        // lasts, that is the answer.
                        if plan(&couple([a, b], [a, b]), &pots, 2026, 0).lasts() {
                            assert_eq!(ans.earliest, Some(vec![a, b]), "{:?}", r.people);
                        }
                        let Some(e) = ans.earliest else { continue };
                        assert!(e[0] >= a && e[1] >= b, "{:?} → {e:?}", r.people);
                        // Nobody is moved later than the plan as asked when it lasts.
                        if ans.asked.lasts() {
                            assert!(e.iter().zip(&ans.asked_ages).all(|(e, x)| e <= x), "{:?} → {e:?}", r.people);
                        }
                        tried_again(&r, &pots, &e);
                    }
                }
            }
        }
    }
}
