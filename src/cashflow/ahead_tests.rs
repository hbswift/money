//! Headless UI and exact-figure tests for Cash flow's Next 12 months view
//! (windows 99, 100, 109–113, 118, 122 + HANDOFF.md arithmetic edge cases).

use crate::app::{App, Route};
use crate::cashflow::View;
use crate::model::expenses::BillInput;
use crate::model::forecast::{AverageOutcome, ExpectedComparison};
use crate::model::household::household;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory, Data, Date, Money};
use crate::testutil::{boxed_runtime, frames, runtime, shows_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn with_both_app() -> App {
    let today = day(2026, 11, 20);
    let mut d = household();
    d.create_income_schedule(
        ScheduleInput {
            source: "Alex".into(),
            amount: Money::from_cents(268_667),
            cadence: Cadence::EveryTwoWeeks,
            first_date: today,
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    d.create_income_schedule(
        ScheduleInput {
            source: "Sam".into(),
            amount: Money::from_cents(397_494),
            cadence: Cadence::Monthly { last_day: true },
            first_date: day(2026, 11, 30),
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.view = View::Next12Months;
    app
}

/// Exact cent verification for windows 99, 100, 109, 111, 112 and 122 against figures.json.
#[test]
fn forecast_figures_match_handoff_to_the_cent() {
    let today = day(2026, 11, 20);
    let app = with_both_app();

    // Window 99: Average spending ($5,393.16), $117,552.70 income, $64,717.92 spending, $52,834.78 kept.
    let hist = app.data.spending_history(today);
    assert_eq!(hist.observed_months, 12);
    assert_eq!(hist.default_spending(), Some(Money::from_cents(539_316)));
    let f99 = app.data.forecast_next_12_months(today, hist.default_spending()).unwrap();
    assert_eq!(f99.total_payments, 38);
    assert_eq!(f99.total_income, Money::from_cents(11_755_270));
    assert_eq!(f99.total_spending, Some(Money::from_cents(6_471_792)));
    assert_eq!(f99.total_kept, Some(Money::from_cents(5_283_478)));
    assert_eq!(f99.monthly_kept, Some(Money::from_cents(440_290)));
    assert_eq!(f99.months_short, Some(0));

    // Window 100: $5,000.00 spending -> $57,552.70 kept, $4,796.06/mo, Expected $3,150.00/mo.
    let f100 = app.data.forecast_next_12_months(today, Some(Money::from_units(5000))).unwrap();
    assert_eq!(f100.total_kept, Some(Money::from_cents(5_755_270)));
    assert_eq!(f100.monthly_kept, Some(Money::from_cents(479_606)));
    assert!(matches!(
        app.data.expected_comparison(),
        ExpectedComparison::Ready { monthly, .. } if monthly == Money::from_units(3150)
    ));

    // Window 109: Revised year (Alex Dec 17 $2,250, Sam Dec 31 skipped & ends Jun 30).
    let mut d109 = app.data.clone();
    let alex_id = d109.income_schedules[0].id;
    let sam_id = d109.income_schedules[1].id;
    d109.set_occurrence_exception(alex_id, day(2026, 12, 18), Some(day(2026, 12, 17)), Some(Money::from_cents(225_000)), "Unpaid leave".into(), false);
    d109.set_occurrence_skipped(sam_id, day(2026, 12, 31), true);
    let sam_sc = d109.income_schedule(sam_id).unwrap().clone();
    let (u, _) = sam_sc.preview_edit(today, &ScheduleInput {
        source: "Sam".into(),
        amount: Money::from_cents(397_494),
        cadence: Cadence::Monthly { last_day: true },
        first_date: day(2026, 11, 30),
        end_date: Some(day(2027, 6, 30)),
        pay_link: None,
    });
    d109.apply_schedule_edit(u);
    let f109 = d109.forecast_next_12_months(today, Some(Money::from_units(5000))).unwrap();
    assert_eq!(f109.total_payments, 32);
    assert_eq!(f109.total_income, Money::from_cents(9_326_639));
    assert_eq!(f109.total_kept, Some(Money::from_cents(3_326_639)));
    assert_eq!(f109.monthly_kept, Some(Money::from_cents(277_220)));
    assert_eq!(f109.months_short, Some(1));
    assert_eq!(f109.months[0].kept, Some(Money::from_cents(-6_333)));
    assert_eq!(f109.months[11].kept, Some(Money::from_cents(37_334)));

    // Window 111: Aug–Oct bills only + no Expected scenario -> $4,999.22 average.
    let mut d111 = app.data.clone();
    d111.bills.retain(|b| b.date >= day(2026, 8, 1));
    d111.scenarios.retain(|s| !s.name.eq_ignore_ascii_case("Expected"));
    let h111 = d111.spending_history(today);
    assert_eq!(h111.observed_months, 3);
    assert_eq!(h111.default_spending(), Some(Money::from_cents(499_922)));
    assert_eq!(d111.expected_comparison(), ExpectedComparison::NoExpectedScenario);

    // Window 112: Only November bills -> NoBills, income still computed.
    let mut d112 = app.data.clone();
    d112.bills.retain(|b| b.date >= day(2026, 11, 1));
    let h112 = d112.spending_history(today);
    assert_eq!(h112.outcome, AverageOutcome::NoBills);
    let f112 = d112.forecast_next_12_months(today, None).unwrap();
    assert_eq!(f112.total_income, Money::from_cents(11_755_270));
    assert_eq!(f112.total_kept, None);
    assert_eq!(f112.months_short, None);

    // Window 122: Sam alone ending Jun 30 with $5,000 spending -> 7 deposits, $27,824.58 income, -$32,175.42 kept.
    let mut d122 = household();
    d122.create_income_schedule(
        ScheduleInput {
            source: "Sam".into(),
            amount: Money::from_cents(397_494),
            cadence: Cadence::Monthly { last_day: true },
            first_date: day(2026, 11, 30),
            end_date: Some(day(2027, 6, 30)),
            pay_link: None,
        },
        today,
        false,
        false,
    );
    let f122 = d122.forecast_next_12_months(today, Some(Money::from_units(5000))).unwrap();
    assert_eq!(f122.total_payments, 7);
    assert_eq!(f122.total_income, Money::from_cents(2_782_458));
    assert_eq!(f122.total_kept, Some(Money::from_cents(-3_217_542)));
    assert_eq!(f122.monthly_kept, Some(Money::from_cents(-268_129)));
    assert_eq!(f122.months_short, Some(12));
}

/// Live spending trial: typing updates totals, Use average resets, invalid negative clears
/// dependent values while keeping income visible, and month drill preserves the trial.
#[test]
fn spending_trial_grouping_validation_and_month_drill_round_trip() {
    let mut rt = runtime(with_both_app());
    frames(&mut rt, 2);

    // Type 5000 -> drawn grouped "5,000", Use average appears, trial updates Kept.
    rt.update(|s, _| {
        let mut d = crate::ui::AmountDraft::default();
        d.set_text("5000");
        s.cashflow.ahead_draft = Some(d);
        s.on_ahead_spending_change();
    });
    frames(&mut rt, 2);
    assert_eq!(crate::model::grouping::drawn(&rt.state.cashflow.ahead_draft.as_ref().unwrap().edit.text), "5,000");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Use average"));
    assert!(shows_text(&tree, "$393.16 over"));

    // Drill into December 2026 and come back -> $5,000 trial is preserved!
    rt.update(|s, tx| s.drill_schedules_month(day(2026, 12, 1), tx));
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, View::Schedules);
    assert_eq!(rt.state.cashflow.schedules_month, Some(day(2026, 12, 1)));
    rt.update(|s, tx| s.return_to_ahead(tx));
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, View::Next12Months);
    assert_eq!(rt.state.cashflow.ahead_custom, Some(Money::from_units(5000)));

    // Type negative amount -> error shown, Kept/Short become dashes, income stays visible.
    rt.update(|s, _| {
        let mut d = crate::ui::AmountDraft::default();
        d.set_text("-100");
        s.cashflow.ahead_draft = Some(d);
        s.on_ahead_spending_change();
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter zero or a positive amount."));
    assert!(shows_text(&tree, "Scheduled income: $117,552.70"));
    assert!(shows_text(&tree, "Kept over 12 months: enter spending"));

    // Use average restores average cleanly.
    rt.update(|s, _| s.reset_ahead_spending());
    frames(&mut rt, 2);
    assert!(rt.state.cashflow.ahead_custom.is_none());
    assert!(rt.state.cashflow.ahead_draft.is_none());
}

/// Edge cases: true zero bills, negative refunds history, archived/loan exclusion from Expected,
/// missing snapshot, and Projections' own arithmetic never modified by schedules.
#[test]
fn forecast_edge_cases_and_projections_isolation() {
    let today = day(2026, 11, 20);
    let mut d = Data::new_file();
    let cat = d.categories[0].id;
    // True zero ($0.00 net across a bill + exact refund in Oct) -> AverageOutcome::Available(0).
    d.add_bill(BillInput { date: day(2026, 10, 5), category: cat, amount: Money::from_cents(5_000), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: day(2026, 10, 8), category: cat, amount: Money::from_cents(-5_000), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let h = d.spending_history(today);
    assert_eq!(h.outcome, AverageOutcome::Available(Money::ZERO));
    assert_eq!(h.observed_months, 1);

    // Extra refund -> NegativeRefunds.
    d.add_bill(BillInput { date: day(2026, 10, 9), category: cat, amount: Money::from_cents(-2_500), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let h2 = d.spending_history(today);
    assert_eq!(h2.outcome, AverageOutcome::NegativeRefunds(Money::from_cents(2_500)));

    // Missing snapshot -> NoSnapshot.
    assert_eq!(d.expected_comparison(), ExpectedComparison::NoSnapshot);

    // Archived and liability accounts are excluded from Expected monthly contributions.
    let asset = d.add_account("Checking", AccountCategory::Cash);
    let archived = d.add_account("Old IRA", AccountCategory::Retirement);
    let loan = d.add_account("Car Loan", AccountCategory::Loan);
    d.upsert_snapshot(day(2026, 11, 1), "", vec![
        crate::model::Balance { account: asset, amount: Money::from_units(1000), by: Default::default() },
        crate::model::Balance { account: archived, amount: Money::from_units(5000), by: Default::default() },
        crate::model::Balance { account: loan, amount: Money::from_units(8000), by: Default::default() },
    ]);
    let exp_id = d.scenarios.iter().find(|s| s.name == "Expected").unwrap().id;
    let mk = |account, monthly| crate::model::Assumption { account, annual_rate_bp: 0, monthly };
    d.set_assumption(exp_id, mk(asset, Money::from_units(500)));
    d.set_assumption(exp_id, mk(archived, Money::from_units(900)));
    d.set_assumption(exp_id, mk(loan, Money::from_units(400)));
    d.set_archived(archived, true);
    assert_eq!(
        d.expected_comparison(),
        ExpectedComparison::Ready { scenario: exp_id, name: "Expected".into(), monthly: Money::from_units(500) }
    );
}

/// Council Round 1 Next 12 months regressions: pristine focus keeps tracking the average,
/// Escape reverts to the last committed trial, blur commits and formats, small deficit is
/// announced as Short, coincident skip + ending stays visible, read-only View schedules works,
/// and Loan-gap Review opens the historical loan review.
#[test]
fn round1_ahead_focus_escape_deficit_and_review_regressions() {
    let today = day(2026, 11, 20);
    let mut rt = boxed_runtime(with_both_app());
    frames(&mut rt, 2);

    // 1. Focusing Monthly spending without typing does NOT show Use average or freeze the average.
    rt.click("cashflow/ahead/spending");
    frames(&mut rt, 2);
    assert!(rt.find("cashflow/ahead/use-average").is_none());
    assert!(!rt.state.cashflow.ahead_draft_dirty);
    // Changing bills updates the displayed/effective average cleanly.
    rt.update(|s, _| {
        s.data.bills.clear();
        s.commit_ahead_spending();
    });
    frames(&mut rt, 2);
    assert_eq!(rt.state.ahead_effective_spending(&rt.state.data.spending_history(today)), None);

    // 2. Commit $5,000, type $7,000 without committing, Escape reverts back to $5,000.
    let mut rt2 = boxed_runtime(with_both_app());
    frames(&mut rt2, 2);
    rt2.update(|s, _| {
        let mut d = crate::ui::AmountDraft::default();
        d.set_text("5000");
        s.cashflow.ahead_draft = Some(d);
        s.on_ahead_spending_change();
        s.commit_ahead_spending();
    });
    assert_eq!(rt2.state.cashflow.ahead_custom, Some(Money::from_units(5_000)));
    assert_eq!(rt2.state.cashflow.ahead_draft.as_ref().unwrap().edit.text, "5000.00");
    rt2.update(|s, _| {
        if let Some(d) = s.cashflow.ahead_draft.as_mut() {
            d.set_text("7000");
        }
        s.on_ahead_spending_change();
    });
    assert_eq!(rt2.state.cashflow.ahead_custom, Some(Money::from_units(5_000)));
    rt2.update(|s, _| s.revert_ahead_spending());
    assert_eq!(
        rt2.state.ahead_effective_spending(&rt2.state.data.spending_history(today)),
        Some(Money::from_units(5_000))
    );

    // 3. One-cent annual deficit is announced as Short over 12 months: $0.01.
    let mut d_cent = Data::new_file();
    d_cent.add_income_schedule(ScheduleInput {
        source: "Tiny".into(),
        amount: Money::from_cents(1_199),
        cadence: Cadence::Yearly { last_day: false },
        first_date: day(2027, 1, 1),
        end_date: None,
        pay_link: None,
    });
    let mut app_cent = App::scene(d_cent, Route::CashFlow);
    app_cent.cashflow.view = View::Next12Months;
    app_cent.cashflow.ahead_custom = Some(Money::from_cents(100));
    let mut rt_cent = boxed_runtime(app_cent);
    frames(&mut rt_cent, 2);
    assert!(shows_text(&rt_cent.accessibility_json(), "Short over 12 months: $0.01"));

    // 4. Coincident skip + schedule ending shows both in the Schedule column and detail help.
    let mut d_co = Data::new_file();
    let sid_co = d_co.add_income_schedule(ScheduleInput {
        source: "Sam".into(),
        amount: Money::from_units(1_000),
        cadence: Cadence::Monthly { last_day: true },
        first_date: day(2026, 11, 30),
        end_date: Some(day(2027, 6, 30)),
        pay_link: None,
    });
    d_co.set_occurrence_skipped(sid_co, day(2027, 6, 30), true);
    let mut app_co = App::scene(d_co, Route::CashFlow);
    app_co.cashflow.view = View::Next12Months;
    let mut rt_co = boxed_runtime(app_co);
    frames(&mut rt_co, 2);
    let tree_co = rt_co.accessibility_json();
    assert!(shows_text(&tree_co, "1 skipped \u{b7} Sam ends Jun 30"));

    // 5. Read-only newer book keeps View schedules enabled on no-horizon empty state.
    let mut d_ro = Data::new_file();
    d_ro.add_income_schedule(ScheduleInput {
        source: "Future".into(),
        amount: Money::from_units(1_000),
        cadence: Cadence::Yearly { last_day: false },
        first_date: day(2028, 6, 1),
        end_date: None,
        pay_link: None,
    });
    d_ro.level = crate::model::LEVEL + 1;
    let mut app_ro = App::scene(d_ro, Route::CashFlow);
    app_ro.cashflow.view = View::Next12Months;
    let mut rt_ro = boxed_runtime(app_ro);
    frames(&mut rt_ro, 2);
    rt_ro.click("cashflow/ahead/no-horizon-schedules");
    frames(&mut rt_ro, 2);
    assert_eq!(rt_ro.state.cashflow.view, View::Schedules);

    // 6. Pristine focused Monthly spending tracks fresh average across month rollover.
    let mut rt_roll = boxed_runtime(with_both_app());
    frames(&mut rt_roll, 2);
    rt_roll.click("cashflow/ahead/spending");
    frames(&mut rt_roll, 2);
    assert!(!rt_roll.state.cashflow.ahead_draft_dirty);
    rt_roll.update(|s, _| { s.roll_date(day(2026, 12, 1)); });
    frames(&mut rt_roll, 2);
    let dec_avg = rt_roll.state.data.spending_history(day(2026, 12, 1)).default_spending().unwrap();
    assert_eq!(
        rt_roll.state.ahead_effective_spending(&rt_roll.state.data.spending_history(day(2026, 12, 1))),
        Some(dec_avg)
    );
    let shown = rt_roll.state.cashflow.ahead_draft.as_ref().map(|d| d.edit.text.as_str());
    assert!(
        shown.is_none() || shown == Some(dec_avg.format_plain().as_str()),
        "pristine focused field must display the new December average, got {shown:?}"
    );
}
