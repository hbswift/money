use super::*;

fn plan(units: i64, cadence: Cadence, at_beginning: bool, rate_bp: i32, years: u32, compounding: Compounding) -> InvestPlan {
    InvestPlan { start: Money::ZERO, amount: Money::from_cents(units * 100), cadence, at_beginning, annual_rate_bp: rate_bp, years, compounding }
}

/// Whole units, rounded: how the screen shows a figure.
fn whole(m: Money) -> i64 {
    (m.cents() + 50).div_euclid(100)
}

/// The owner's example in TODO.md: $1,500 at the beginning of each month, 10% a year, 20
/// years: $1,085,980 compounded yearly, $1,148,545 compounded monthly.
#[test]
fn the_owners_example_gives_both_stated_figures() {
    let p = plan(1_500, Cadence::Monthly, true, 1_000, 20, Compounding::Yearly);
    let o = p.outcome();
    assert_eq!(whole(o.value), 1_085_980);
    assert_eq!((o.deposits, o.paid_in), (240, Money::from_cents(36_000_000)));
    assert_eq!(whole(o.growth()), 725_980);
    assert_eq!(whole(p.other_outcome().value), 1_148_545, "the same plan compounded monthly");
    let monthly = InvestPlan { compounding: Compounding::Monthly, ..p };
    assert_eq!(whole(monthly.outcome().value), 1_148_545);
    assert_eq!(whole(monthly.other_outcome().value), 1_085_980);
}

/// The design's other worked figures (computed independently for the mockups).
#[test]
fn the_designs_other_figures_come_out_too() {
    let p = plan(1_500, Cadence::Monthly, true, 1_000, 20, Compounding::Yearly);
    assert_eq!(whole(p.after(5, 1_000, Compounding::Yearly).value), 115_758);
    assert_eq!(whole(p.after(20, 800, Compounding::Yearly).value), 858_990);
    assert_eq!(whole(p.after(20, 1_200, Compounding::Yearly).value), 1_379_786);
    // $700 at the end of every two weeks (26 a year), 7%, 30 years.
    let q = plan(700, Cadence::EveryTwoWeeks, false, 700, 30, Compounding::Monthly);
    let o = q.outcome();
    assert_eq!((whole(o.value), o.deposits, whole(o.paid_in)), (1_853_191, 780, 546_000));
    assert_eq!(whole(q.other_outcome().value), 1_776_366);
    assert_eq!(whole(q.after(10, 700, Compounding::Monthly).value), 262_924);
}

#[test]
fn a_deposit_at_the_end_of_a_single_year_earns_nothing_and_at_the_beginning_a_years_growth() {
    let end = plan(1_000, Cadence::Yearly, false, 1_000, 1, Compounding::Yearly);
    assert_eq!(end.outcome().value, Money::from_cents(100_000));
    let begin = InvestPlan { at_beginning: true, ..end };
    assert_eq!(begin.outcome().value, Money::from_cents(110_000));
    // Three yearly deposits at the beginning: 1000 × (1.1³ + 1.1² + 1.1).
    assert_eq!(begin.after(3, 1_000, Compounding::Yearly).value, Money::from_cents(364_100));
    // Compounded monthly, a year grows by (1 + 0.1/12)^12.
    let monthly = InvestPlan { compounding: Compounding::Monthly, ..begin };
    assert_eq!(monthly.outcome().value, Money::from_cents(110_471));
}

#[test]
fn zero_and_negative_rates() {
    let flat = plan(100, Cadence::Weekly, true, 0, 2, Compounding::Yearly);
    let o = flat.outcome();
    assert_eq!((o.deposits, o.value, o.growth()), (104, Money::from_cents(1_040_000), Money::ZERO));
    let losing = plan(100, Cadence::Monthly, false, -1_000, 10, Compounding::Monthly);
    let o = losing.outcome();
    assert!(o.value < o.paid_in && o.value.is_positive(), "{o:?}");
    // Nothing typed yet: nothing comes of it.
    assert_eq!(InvestPlan::default().outcome().value, Money::ZERO);
}

#[test]
fn what_the_rate_comes_to_over_a_year_and_a_month() {
    let yearly = plan(1, Cadence::Monthly, true, 1_000, 20, Compounding::Yearly);
    let (year, month) = yearly.effective();
    assert!((year - 0.10).abs() < 1e-12 && (month - 0.00797414).abs() < 1e-8, "one month earns 0.797%");
    let monthly = plan(1, Cadence::Monthly, true, 700, 30, Compounding::Monthly);
    let (year, month) = monthly.effective();
    assert!((year - 0.0722901).abs() < 1e-6 && (month - 0.07 / 12.0).abs() < 1e-12, "7% ÷ 12 each month is 7.23% over a year");
}

#[test]
fn the_path_and_the_table_rows() {
    let p = plan(1_500, Cadence::Monthly, true, 1_000, 20, Compounding::Yearly);
    let path = p.path();
    assert_eq!(path.len(), 21);
    assert_eq!((path[0].value, path[0].paid_in), (Money::ZERO, Money::ZERO));
    assert_eq!(path[20], p.outcome());
    assert!(path.windows(2).all(|w| w[0].value < w[1].value));
    assert_eq!(p.milestone_years(), [5, 10, 15, 20]);
    assert_eq!(InvestPlan { years: 30, ..p }.milestone_years(), [15, 20, 25, 30]);
    assert_eq!(InvestPlan { years: 1, ..p }.milestone_years(), [1]);
    assert_eq!(InvestPlan { years: 3, ..p }.milestone_years(), [1, 2, 3]);
    assert_eq!(p.nearby_rates(), (800, 1_200));
}

#[test]
fn years_are_a_whole_number_in_range() {
    assert_eq!(parse_years(" 20 "), Ok(20));
    assert!(parse_years("").is_err() && parse_years("0").is_err() && parse_years("61").is_err() && parse_years("2.5").is_err() && parse_years("-3").is_err());
}

#[test]
fn the_untouched_plan_isnt_written_and_an_old_file_reads() {
    let d = crate::model::Data::new_file();
    assert!(!serde_json::to_string(&d).unwrap_or_default().contains("invest"));
    let mut e = d.clone();
    e.invest.amount = Money::from_cents(150_000);
    e.invest.cadence = Cadence::EveryTwoWeeks;
    let json = serde_json::to_string(&e).unwrap_or_default();
    assert!(json.contains("every_two_weeks"));
    let back: crate::model::Data = serde_json::from_str(&json).unwrap_or_else(|x| panic!("{x}"));
    assert_eq!(back.invest, e.invest);
}

fn with_start(start: i64, units: i64, at_beginning: bool, rate_bp: i32, years: u32, compounding: Compounding) -> InvestPlan {
    InvestPlan { start: Money::from_cents(start * 100), ..plan(units, Cadence::Monthly, at_beginning, rate_bp, years, compounding) }
}

/// Every figure here was computed independently, period by period (a deposit added, a
/// period's growth, at 50 significant digits), not from the closed form.
#[test]
fn a_starting_amount_grows_for_the_whole_term_beside_the_deposits() {
    let c = |p: InvestPlan| p.outcome().value.cents();
    // The header's example.
    let p = with_start(10_000, 500, true, 700, 10, Compounding::Yearly);
    assert_eq!(c(p), 10_568_095);
    assert_eq!(p.outcome().paid_in, Money::from_units(70_000));
    assert_eq!(p.outcome().growth(), Money::from_cents(3_568_095));
    assert_eq!(p.other_outcome().value.cents(), 10_714_385, "compounded monthly");
    assert_eq!(c(with_start(10_000, 500, false, 700, 10, Compounding::Yearly)), 10_519_738);
    assert_eq!(c(with_start(10_000, 500, true, 700, 10, Compounding::Monthly)), 10_714_385);
    assert_eq!(c(with_start(10_000, 500, false, 700, 10, Compounding::Monthly)), 10_663_902);
    // At 0% nothing grows; at −5% both shrink.
    assert_eq!(c(with_start(10_000, 500, true, 0, 10, Compounding::Yearly)), 7_000_000);
    assert_eq!(c(with_start(10_000, 500, false, -500, 10, Compounding::Yearly)), 5_302_524);
    assert_eq!(c(with_start(10_000, 500, true, -500, 10, Compounding::Monthly)), 5_315_423);
    // A starting amount alone is a real calculation: $25,000 at 6% for 30 years.
    let alone = with_start(25_000, 0, true, 600, 30, Compounding::Yearly);
    assert!(alone.has_amounts());
    assert_eq!((c(alone), alone.outcome().paid_in), (14_358_728, Money::from_units(25_000)));
    assert_eq!(alone.other_outcome().value.cents(), 15_056_438);
    // Weekly deposits too.
    let weekly = InvestPlan { start: Money::from_units(1_000), ..plan(100, Cadence::Weekly, false, 800, 5, Compounding::Yearly) };
    assert_eq!(c(weekly), 3_315_680);
    // Two points either side, and year zero: the start and (at the beginning) nothing yet grown.
    assert_eq!(p.after(10, 500, Compounding::Yearly).value.cents(), 9_378_497);
    assert_eq!(p.after(10, 900, Compounding::Yearly).value.cents(), 11_921_665);
    assert_eq!(p.after(0, 700, Compounding::Yearly).value, Money::from_units(10_000));
    assert_eq!(p.path()[0].paid_in, Money::from_units(10_000));
    // In today's money at 3%: the start at its face value, each deposit at its value then.
    let real = p.after_real(10, 700, Compounding::Yearly, 300);
    assert_eq!((real.value.cents(), real.paid_in.cents()), (7_863_656, 6_200_916));
    // Nothing typed in either amount: still the example.
    assert!(!InvestPlan::default().has_amounts());
}

#[test]
fn a_starting_amount_is_saved_only_when_there_is_one() {
    let none = serde_json::to_string(&InvestPlan { amount: Money::from_units(100), ..InvestPlan::default() }).unwrap();
    assert!(!none.contains("start"), "{none}");
    let some = InvestPlan { start: Money::from_units(5_000), ..InvestPlan::default() };
    let json = serde_json::to_string(&some).unwrap();
    assert!(json.contains("\"start\":500000"), "{json}");
    assert_eq!(serde_json::from_str::<InvestPlan>(&json).unwrap(), some);
    // A file from before level 5 has none.
    let old: InvestPlan = serde_json::from_str(r#"{"amount":150000,"cadence":"monthly","at_beginning":true,"annual_rate_bp":1000,"years":20,"compounding":"yearly"}"#).unwrap();
    assert_eq!(old.start, Money::ZERO);
}

#[test]
fn a_starting_amount_comes_to_the_same_cent_whatever_the_cadence() {
    // $100.45 at 10% for a year, no deposits: 11,049 cents weekly and quarterly and 11,050
    // monthly and yearly, from growing it through each cadence's period rate.
    for compounding in [Compounding::Yearly, Compounding::Monthly] {
        let base = InvestPlan { start: Money::from_cents(10_045), amount: Money::ZERO, years: 1, annual_rate_bp: 1_000, compounding, ..InvestPlan::default() };
        let want = match compounding {
            Compounding::Yearly => 11_050,
            Compounding::Monthly => (10_045.0f64 * (1.0 + 0.1 / 12.0f64).powi(12)).round() as i64,
        };
        for years in [1, 7, 30, 60] {
            let mut seen = Vec::new();
            for cadence in Cadence::ALL {
                for at_beginning in [true, false] {
                    let p = InvestPlan { cadence, at_beginning, years, ..base };
                    let o = p.outcome();
                    // The chart's last point, the years table (its last row is `after` at the
                    // plan's own rate) and today's money at 0% are the same figure.
                    assert_eq!(p.path().last().map(|x| x.value), Some(o.value));
                    assert_eq!(p.after(years, p.annual_rate_bp, compounding).value, o.value);
                    assert_eq!(p.after_real(years, p.annual_rate_bp, compounding, 0).value, o.value);
                    // In today's money it is the nominal figure deflated, whatever the cadence.
                    seen.push((o.value, p.after_real(years, p.annual_rate_bp, compounding, 300).value));
                }
            }
            assert!(seen.windows(2).all(|w| w[0] == w[1]), "{compounding:?} {years}: {seen:?}");
            if years == 1 {
                assert_eq!(seen[0].0.cents(), want, "{compounding:?}");
            }
        }
    }
}
