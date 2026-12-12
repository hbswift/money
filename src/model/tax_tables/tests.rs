//! The bundle as a whole: it parses, every year, status and state is there or explicitly
//! absent, the schedules are well formed, and the arithmetic. Figures read from the primary
//! sources are in `spot_tests.rs`.

use super::*;

fn usd(dollars: i64) -> Money {
    Money::from_units(dollars)
}

fn flat(over: i64, ppm: u32) -> Schedule {
    Schedule::new(vec![Bracket { over: usd(over), rate: Rate(ppm) }])
}

const CODES: [&str; 51] = [
    "AK", "AL", "AR", "AZ", "CA", "CO", "CT", "DC", "DE", "FL", "GA", "HI", "IA", "ID", "IL", "IN", "KS", "KY", "LA", "MA", "MD", "ME", "MI", "MN", "MO", "MS",
    "MT", "NC", "ND", "NE", "NH", "NJ", "NM", "NV", "NY", "OH", "OK", "OR", "PA", "RI", "SC", "SD", "TN", "TX", "UT", "VA", "VT", "WA", "WI", "WV", "WY",
];
const NO_WAGE_TAX: [&str; 9] = ["AK", "FL", "NH", "NV", "SD", "TN", "TX", "WA", "WY"];

#[test]
fn the_bundle_parses_and_says_which_years_it_has() {
    assert_eq!(federal_years(), [2025, 2026, 2027]);
    assert_eq!(state_years(), [2025, 2026]);
    assert_eq!(latest_state_year(), Some(2026));
    assert_eq!((state_as_of(2025), state_as_of(2026), state_as_of(2027)), (Some("2025-01-01"), Some("2026-01-01"), None));
    // A file that isn't the script's gives nothing rather than half a table.
    assert!(data::parse("{}", "{}").is_none());
    assert!(data::parse("not json", include_str!("states.json")).is_none());
    assert!(data::parse(include_str!("federal.json"), r#"{"years":{"soon":{"as_of":"","states":{},"notes":{}}}}"#).is_none());
}

#[test]
fn every_federal_year_has_all_four_filing_statuses() {
    for year in federal_years() {
        for filing in Filing::ALL {
            let f = federal(year, filing).unwrap_or_else(|| panic!("{year} {filing:?}"));
            assert_eq!((f.year, f.filing), (year, filing));
            let rates: Vec<u32> = f.schedule.brackets().iter().map(|b| b.rate.0).collect();
            assert_eq!(rates, [100_000, 120_000, 220_000, 240_000, 320_000, 350_000, 370_000], "{year} {filing:?}");
            let overs: Vec<i64> = f.schedule.brackets().iter().map(|b| b.over.cents()).collect();
            assert_eq!(overs[0], 0);
            assert!(overs.windows(2).all(|w| w[0] < w[1]), "{year} {filing:?}: {overs:?}");
            assert!(f.standard_deduction > usd(10_000) && f.standard_deduction < usd(40_000));
        }
        let of = |filing| federal(year, filing).map(|f| f.standard_deduction).unwrap_or_default();
        // The joint deduction is twice the single one; filing separately gets the single one.
        assert_eq!(of(Filing::MarriedJoint).cents(), 2 * of(Filing::Single).cents(), "{year}");
        assert_eq!(of(Filing::MarriedSeparate), of(Filing::Single), "{year}");
        assert!(of(Filing::HeadOfHousehold) > of(Filing::Single) && of(Filing::HeadOfHousehold) < of(Filing::MarriedJoint));
    }
    // Thresholds only ever rise from one year to the next.
    for filing in Filing::ALL {
        let first = |year| federal(year, filing).map(|f| f.schedule.brackets()[1].over).unwrap_or_default();
        assert!(first(2025) < first(2026) && first(2026) < first(2027), "{filing:?}");
    }
    assert!(federal(2024, Filing::Single).is_none() && federal(2028, Filing::Single).is_none());
}

#[test]
fn every_state_and_dc_is_there_for_each_published_year() {
    assert_eq!(state_names().iter().map(|(code, _)| *code).collect::<Vec<_>>(), CODES);
    assert!(state_names().contains(&("DC", "District of Columbia")) && state_names().contains(&("CA", "California")));
    for year in state_years() {
        for code in CODES {
            let found = state(year, code).unwrap_or_else(|e| panic!("{year} {code}: {e:?}"));
            match found {
                StateTax::Wages(table) => {
                    assert!(!NO_WAGE_TAX.contains(&code), "{year} {code}");
                    assert_eq!(table.code, code);
                    for filing in [StateFiling::Single, StateFiling::Joint] {
                        let brackets = table.schedule(filing).brackets();
                        assert!(!brackets.is_empty() && brackets.len() <= 12, "{year} {code}");
                        assert!(brackets[0].over >= Money::ZERO, "{year} {code}");
                        assert!(brackets.windows(2).all(|w| w[0].over < w[1].over && w[0].rate < w[1].rate), "{year} {code}: rising brackets and rates");
                        // No state's top rate is near 15%, and none charges under a hundredth of a percent.
                        assert!(brackets.iter().all(|b| b.rate.0 < 150_000), "{year} {code}");
                        assert!(brackets.last().is_some_and(|b| b.rate.0 >= 2_500), "{year} {code}");
                    }
                }
                StateTax::NoWageTax { capital_gains } => {
                    assert!(NO_WAGE_TAX.contains(&code), "{year} {code}");
                    assert_eq!(capital_gains.is_some(), code == "WA", "{year} {code}: only Washington taxes capital gains alone");
                }
            }
        }
    }
    // Codes are read as people write them.
    assert!(matches!(state(2026, " ca "), Ok(StateTax::Wages(t)) if t.name == "California"));
}

#[test]
fn not_published_is_told_apart_from_no_income_tax() {
    // Texas has no income tax, in a year that is published.
    assert_eq!(state(2026, "TX"), Ok(StateTax::NoWageTax { capital_gains: None }));
    // 2027: the federal tables are out, the states' are not. That is not "no tax", for a
    // state that taxes and for one that doesn't alike.
    assert!(federal(2027, Filing::Single).is_some());
    for code in ["CA", "TX", "WA", "DC"] {
        assert_eq!(state(2027, code), Err(Unavailable::NotPublished { latest: Some(2026) }), "{code}");
    }
    assert_eq!(state(2031, "NY"), Err(Unavailable::NotPublished { latest: Some(2026) }));
    // Before the bundle begins, and a code that is no state's.
    assert_eq!(state(2024, "NY"), Err(Unavailable::NotBundled));
    for year in [2024, 2026, 2027] {
        assert_eq!(state(year, "ZZ"), Err(Unavailable::UnknownState), "{year}");
        assert_eq!(state(year, ""), Err(Unavailable::UnknownState), "{year}");
    }
    assert!(caveats(2027, "CA").is_empty());
}

#[test]
fn deductions_and_exemptions_keep_what_kind_they_are() {
    let table = |year, code| match state(year, code) {
        Ok(StateTax::Wages(t)) => t,
        other => panic!("{year} {code}: {other:?}"),
    };
    let al = table(2026, "AL");
    assert_eq!(al.standard_deduction(StateFiling::Single), Allowance::Deduction(usd(3_000)));
    assert_eq!(al.standard_deduction(StateFiling::Joint), Allowance::Deduction(usd(8_500)));
    assert_eq!((al.personal_exemption(StateFiling::Single), al.personal_exemption(StateFiling::Joint)), (Allowance::Deduction(usd(1_500)), Allowance::Deduction(usd(3_000))));
    assert_eq!(al.dependent_exemption(), Allowance::Deduction(usd(1_000)));
    // An exemption given as a credit against the tax is not a deduction from income.
    let ca = table(2026, "CA");
    assert_eq!(ca.standard_deduction(StateFiling::Single), Allowance::Deduction(usd(5_540)));
    assert_eq!(ca.personal_exemption(StateFiling::Joint), Allowance::Credit(usd(306)));
    // Utah's standard deduction is itself a credit.
    let ut = table(2026, "UT");
    assert_eq!((ut.standard_deduction(StateFiling::Single), ut.standard_deduction(StateFiling::Joint)), (Allowance::Credit(usd(966)), Allowance::Credit(usd(1_932))));
    assert_eq!((ut.personal_exemption(StateFiling::Single), ut.dependent_exemption()), (Allowance::None, Allowance::Deduction(usd(2_111))));
    // Pennsylvania has neither.
    let pa = table(2025, "PA");
    assert_eq!((pa.standard_deduction(StateFiling::Single), pa.personal_exemption(StateFiling::Joint), pa.dependent_exemption()), (Allowance::None, Allowance::None, Allowance::None));
    // Washington's capital gains table carries its own deduction; it is not a wage tax.
    match state(2026, "WA") {
        Ok(StateTax::NoWageTax { capital_gains: Some(wa) }) => {
            assert_eq!(wa.standard_deduction(StateFiling::Single), Allowance::Deduction(usd(278_000)));
            assert_eq!(wa.schedule(StateFiling::Single).brackets().len(), 2);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_sources_footnotes_and_the_caveats_found_travel_with_the_tables() {
    let notes = |year, code| match state(year, code) {
        Ok(StateTax::Wages(t)) => t.notes().join(" | "),
        other => panic!("{other:?}"),
    };
    // What the tables don't compute is at least said.
    assert!(notes(2026, "NY").contains("tax benefit recapture"));
    assert!(notes(2026, "NY").contains("Local income taxes are excluded"));
    assert!(notes(2026, "CA").contains("mental health services tax"));
    assert!(notes(2026, "CA").contains("structured as a tax credit"));
    assert!(notes(2025, "CT").contains("phaseout"));
    // A year's caveats come first, then the state's own.
    let ca = caveats(2025, "ca");
    assert!(ca.len() >= 2 && ca[0].state.is_empty() && ca[0].text.contains("as of 1 January 2025"));
    assert!(ca.iter().any(|c| c.state == "CA" && c.text.contains("tax year 2024") && c.checked.starts_with("https://www.ftb.ca.gov/")));
    assert!(caveats(2026, "NY").iter().all(|c| c.state.is_empty()));
    assert!(!caveats(2026, "NY").is_empty());
}

#[test]
fn the_arithmetic_of_a_schedule() {
    // The header's worked example: federal 2026, single, $60,000 taxable.
    let single = federal(2026, Filing::Single).unwrap_or_else(|| panic!("2026 single"));
    assert_eq!(single.schedule.tax(usd(60_000)), usd(7_912));
    // Each piece of it.
    assert_eq!(single.schedule.tax(usd(12_400)), usd(1_240));
    assert_eq!(single.schedule.tax(usd(50_400)), usd(1_240 + 4_560));
    // Nothing on nothing, or on less.
    assert_eq!(single.schedule.tax(Money::ZERO), Money::ZERO);
    assert_eq!(single.schedule.tax(usd(-5_000)), Money::ZERO);
    assert_eq!(Schedule::default().tax(usd(1_000_000)), Money::ZERO);
    // One cent into the first bracket: 10% of a cent is a tenth of a cent, which is nothing.
    assert_eq!(single.schedule.tax(Money::from_cents(4)), Money::ZERO);
    assert_eq!(single.schedule.tax(Money::from_cents(5)), Money::from_cents(1), "half a cent rounds away from zero");
    // Rounded once, at the end: 5.525% of $1,234.56 is 68.20944.
    assert_eq!(flat(0, 55_250).tax(Money::from_cents(123_456)), Money::from_cents(6_821));
    // 5% of $0.10 is exactly half a cent: up. Of $0.09 it is 0.45 of a cent: down.
    assert_eq!(flat(0, 50_000).tax(Money::from_cents(10)), Money::from_cents(1));
    assert_eq!(flat(0, 50_000).tax(Money::from_cents(9)), Money::ZERO);
    // A first bracket that starts above zero taxes nothing below it (Ohio: 2.75% over $26,050).
    let ohio = match state(2026, "OH") {
        Ok(StateTax::Wages(t)) => t.schedule(StateFiling::Single),
        other => panic!("{other:?}"),
    };
    assert_eq!(ohio.tax(usd(26_050)), Money::ZERO);
    assert_eq!(ohio.tax(usd(26_051)), Money::from_cents(3), "2.75% of a dollar, to the cent");
    assert_eq!(ohio.tax(usd(100_000)), Money::from_cents(203_363), "2.75% of $73,950 is $2,033.625: up");
    // Two brackets by hand: 2% to $1,000, 5% above; $1,500 taxable.
    let two = Schedule::new(vec![Bracket { over: usd(0), rate: Rate(20_000) }, Bracket { over: usd(1_000), rate: Rate(50_000) }]);
    assert_eq!(two.tax(usd(1_500)), usd(20 + 25));
    // The largest amount the app holds doesn't overflow.
    assert_eq!(flat(0, 370_000).tax(Money::from_cents(crate::model::MAX_CENTS)), Money::from_cents(36_999_999_999_999 + 1));
}

#[test]
fn rates_are_written_as_people_write_them() {
    assert_eq!(Rate(220_000).words(), "22%");
    assert_eq!(Rate(55_250).words(), "5.525%");
    assert_eq!(Rate(30_700).words(), "3.07%");
    assert_eq!(Rate(2_500).words(), "0.25%");
    assert_eq!(Rate(0).words(), "0%");
    assert!((Rate(55_250).percent() - 5.525).abs() < 1e-9);
    assert_eq!(Filing::ALL.map(Filing::label), ["Single", "Married filing jointly", "Married filing separately", "Head of household"]);
}
