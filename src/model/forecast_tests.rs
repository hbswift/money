use super::*;
use crate::model::expenses::BillInput;
use crate::model::household::household;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory, Data, Date, Money, ScenarioPreset};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn home_with_base_schedules() -> (Data, IncomeScheduleId, IncomeScheduleId) {
    let mut data = household();
    let today = d(2026, 11, 20);
    let (alex, _) = data.create_income_schedule(
        ScheduleInput { source: "Alex".into(), amount: Money::from_cents(268_667), cadence: Cadence::EveryTwoWeeks, first_date: today, end_date: None, pay_link: None },
        today,
        false,
        false,
    );
    let (sam, _) = data.create_income_schedule(
        ScheduleInput { source: "Sam".into(), amount: Money::from_cents(397_494), cadence: Cadence::Monthly { last_day: true }, first_date: d(2026, 11, 30), end_date: None, pay_link: None },
        today,
        false,
        false,
    );
    (data, alex, sam)
}

#[test]
fn household_spending_history_and_expected_match_figures_json() {
    let data = household();
    let today = d(2026, 11, 20);
    let hist = data.spending_history(today);
    assert_eq!(hist.observed_months, 12);
    assert_eq!(hist.contiguous, Some((d(2025, 11, 1), d(2026, 10, 1))));
    assert_eq!(hist.outcome, AverageOutcome::Available(Money::from_cents(539_316)));
    assert!(!hist.has_loan_gap);

    let cmp = data.expected_comparison();
    match cmp {
        ExpectedComparison::Ready { name, monthly, .. } => {
            assert_eq!(name, "Expected");
            assert_eq!(monthly, Money::from_cents(315_000));
        }
        other => panic!("expected Ready, got {other:?}"),
    }
}

#[test]
fn windows_99_100_109_111_112_122_match_exact_cents() {
    let today = d(2026, 11, 20);
    let (mut data, alex, sam) = home_with_base_schedules();

    // Window 99: default spending ($5,393.16)
    let f99 = data.forecast_next_12_months(today, Some(Money::from_cents(539_316))).unwrap();
    assert_eq!(f99.total_payments, 38);
    assert_eq!(f99.total_income, Money::from_cents(11_755_270));
    assert_eq!(f99.total_spending, Some(Money::from_cents(6_471_792)));
    assert_eq!(f99.total_kept, Some(Money::from_cents(5_283_478)));
    assert_eq!(f99.monthly_kept, Some(Money::from_cents(440_290)));
    assert_eq!(f99.months_short, Some(0));
    assert_eq!(f99.months[0].income, Money::from_cents(934_828));
    assert_eq!(f99.months[0].kept, Some(Money::from_cents(395_512)));
    assert_eq!(f99.months[1].income, Money::from_cents(1_203_495));
    assert_eq!(f99.months[1].kept, Some(Money::from_cents(664_179)));

    // Window 100: $5,000.00 trial
    let f100 = data.forecast_next_12_months(today, Some(Money::from_cents(500_000))).unwrap();
    assert_eq!(f100.total_income, Money::from_cents(11_755_270));
    assert_eq!(f100.total_spending, Some(Money::from_cents(6_000_000)));
    assert_eq!(f100.total_kept, Some(Money::from_cents(5_755_270)));
    assert_eq!(f100.monthly_kept, Some(Money::from_cents(479_606)));
    assert_eq!(f100.months_short, Some(0));

    // Window 112: unknown spending
    let f112 = data.forecast_next_12_months(today, None).unwrap();
    assert_eq!(f112.total_income, Money::from_cents(11_755_270));
    assert_eq!(f112.total_kept, None);
    assert_eq!(f112.months_short, None);

    // Window 111: short history (Aug–Oct 2026 only) -> $4,999.22
    let mut short = data.clone();
    short.bills.retain(|b| b.date >= d(2026, 8, 1));
    let sh = short.spending_history(today);
    assert_eq!(sh.observed_months, 3);
    assert_eq!(sh.contiguous, Some((d(2026, 8, 1), d(2026, 10, 1))));
    assert_eq!(sh.outcome, AverageOutcome::Available(Money::from_cents(499_922)));
    let f111 = short.forecast_next_12_months(today, sh.default_spending()).unwrap();
    assert_eq!(f111.total_spending, Some(Money::from_cents(5_999_064)));
    assert_eq!(f111.total_kept, Some(Money::from_cents(5_756_206)));
    assert_eq!(f111.months[0].kept, Some(Money::from_cents(434_906)));
    assert_eq!(f111.months[1].kept, Some(Money::from_cents(703_573)));

    // Window 109: Dec 18->17 ($2,250, Unpaid leave), Sam Dec 31 skipped, Sam ends Jun 30.
    data.set_occurrence_exception(alex, d(2026, 12, 18), Some(d(2026, 12, 17)), Some(Money::from_cents(225_000)), "Unpaid leave".into(), false);
    data.set_occurrence_skipped(sam, d(2026, 12, 31), true);
    data.income_schedule_mut(sam).unwrap().end_date = Some(d(2027, 6, 30));
    let f109 = data.forecast_next_12_months(today, Some(Money::from_cents(500_000))).unwrap();
    assert_eq!(f109.total_payments, 32);
    assert_eq!(f109.total_income, Money::from_cents(9_326_639));
    assert_eq!(f109.total_kept, Some(Money::from_cents(3_326_639)));
    assert_eq!(f109.monthly_kept, Some(Money::from_cents(277_220)));
    assert_eq!(f109.months_short, Some(1));
    assert_eq!(f109.single_short_month, Some(d(2026, 12, 1)));
    assert_eq!(f109.months[0].income, Money::from_cents(493_667));
    assert_eq!(f109.months[0].kept, Some(Money::from_cents(-6_333)));
    assert_eq!(f109.months[0].changed, 1);
    assert_eq!(f109.months[0].skipped, 1);
    assert_eq!(f109.months[6].endings.len(), 1);
    assert_eq!(f109.months[7].income, Money::from_cents(806_001));
    assert_eq!(f109.months[8].income, Money::from_cents(537_334));

    // Window 122: Sam only through Jun 30 (unskipped) at $5,000 -> -32,175.42, avg -2,681.29, 12 short.
    data.delete_income_schedule(alex);
    data.set_occurrence_skipped(sam, d(2026, 12, 31), false);
    let f122 = data.forecast_next_12_months(today, Some(Money::from_cents(500_000))).unwrap();
    assert_eq!(f122.total_payments, 7);
    assert_eq!(f122.total_income, Money::from_cents(2_782_458));
    assert_eq!(f122.total_kept, Some(Money::from_cents(-3_217_542)));
    assert_eq!(f122.monthly_kept, Some(Money::from_cents(-268_129)));
    assert_eq!(f122.months_short, Some(12));
    assert_eq!(f122.single_short_month, None);
}

#[test]
fn edge_cases_refunds_zero_gaps_and_expected_selection() {
    let mut data = Data::new_file();
    let cat = data.categories[0].id;
    let today = d(2026, 11, 20);

    let none = data.spending_history(today);
    assert_eq!((none.observed_months, none.contiguous), (0, None));
    assert_eq!(none.outcome, AverageOutcome::NoBills);

    // Refund exceeding bills -> NegativeRefunds.
    data.add_bill(BillInput { date: d(2026, 10, 5), category: cat, amount: Money::from_cents(-5_000), payee: "Refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let h = data.spending_history(today);
    assert_eq!(h.outcome, AverageOutcome::NegativeRefunds(Money::from_cents(5_000)));

    // True zero observed month (bill + equal refund) -> Available($0.00).
    data.add_bill(BillInput { date: d(2026, 10, 6), category: cat, amount: Money::from_cents(5_000), payee: "Purchase".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let h0 = data.spending_history(today);
    assert_eq!(h0.observed_months, 1);
    assert_eq!(h0.contiguous, Some((d(2026, 10, 1), d(2026, 10, 1))));
    assert_eq!(h0.outcome, AverageOutcome::Available(Money::ZERO));

    // Non-contiguous gap (Jan and Oct only): observed = 2, contiguous = None.
    data.add_bill(BillInput { date: d(2026, 1, 10), category: cat, amount: Money::from_cents(10_001), payee: "Store".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let hg = data.spending_history(today);
    assert_eq!(hg.observed_months, 2);
    assert_eq!(hg.contiguous, None);
    // 10001 / 2 = 5000.5 -> half away from zero = 5001.
    assert_eq!(hg.outcome, AverageOutcome::Available(Money::from_cents(5_001)));

    // No snapshot -> NoSnapshot.
    assert_eq!(data.expected_comparison(), ExpectedComparison::NoSnapshot);

    // Add snapshot + renamed Expected preset -> uses renamed name.
    let checking = data.add_account("Checking", AccountCategory::Cash);
    let archived = data.add_account("Old Savings", AccountCategory::Cash);
    data.set_archived(archived, true);
    data.upsert_snapshot(today, "", vec![crate::model::Balance { account: checking, amount: Money::from_units(1_000), by: Default::default() }]);
    let exp = data.scenarios.iter_mut().find(|s| s.preset == Some(ScenarioPreset::Expected)).unwrap();
    exp.name = "Baseline".into();
    exp.set_assumption(crate::model::Assumption { account: checking, annual_rate_bp: 200, monthly: Money::from_units(300) });
    exp.set_assumption(crate::model::Assumption { account: archived, annual_rate_bp: 200, monthly: Money::from_units(999) });
    match data.expected_comparison() {
        ExpectedComparison::Ready { name, monthly, .. } => {
            assert_eq!(name, "Baseline");
            // Excludes archived account!
            assert_eq!(monthly, Money::from_units(300));
        }
        other => panic!("expected Ready, got {other:?}"),
    }

    // Two Expected-preset scenarios without one named "Expected" -> ambiguous -> NoExpectedScenario.
    let dup = crate::model::Scenario { id: crate::model::ScenarioId(data.new_id()), name: "Custom".into(), preset: Some(ScenarioPreset::Expected), assumptions: Vec::new() };
    data.scenarios.push(dup);
    assert_eq!(data.expected_comparison(), ExpectedComparison::NoExpectedScenario);

    // Year 9999 -> OutOfSupportedRange.
    assert_eq!(data.forecast_next_12_months(d(9999, 6, 1), None), Err(ForecastError::OutOfSupportedRange));

    // Astra R4 #9: Loan gap in an entirely unlogged historical month still flags has_loan_gap.
    let mut hdata = household();
    hdata.bills.retain(|b| !(b.date.year() == 2026 && b.date.month() == 10));
    let h_gap = hdata.spending_history(d(2026, 11, 20));
    assert!(h_gap.has_loan_gap, "loan gap in unlogged October must still be surfaced");
    assert_eq!(h_gap.loan_gap_month, Some(d(2026, 10, 1)));
}
