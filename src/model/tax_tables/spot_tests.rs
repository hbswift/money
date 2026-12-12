//! Figures read, by a person, in the primary sources (December 2026) and typed here: the
//! bundle must agree with them, or the disagreement is pinned and explained. When the tables
//! are regenerated for a new year, add that year's figures from the new documents.
//!
//! Federal, every bracket of every filing status:
//! - 2025: Form 1040-ES (2025), "2025 Tax Rate Schedules" (irs.gov/pub/irs-prior/f1040es--2025.pdf);
//!   the standard deduction from Rev. Proc. 2025-32, section 3.01 (rp-25-32.pdf), because the
//!   form prints the amounts from before the One Big Beautiful Bill Act.
//! - 2026: Form 1040-ES (2026), its schedules and its standard deduction chart.
//! - 2027: Rev. Proc. 2026-35, section 3.01 (tables 1 to 4) and section 3.15 (rp-26-35.pdf).
//!
//! Each schedule there gives the tax at the start of every bracket ("$5,800.00 plus 22% of
//! the excess over $50,400"), which checks the thresholds, the rates and our arithmetic at once.
//!
//! States, against their revenue departments' own pages: California (FTB tax rate schedules
//! for 2024, 2025 and 2026), New York (IT-201-I for 2025, IT-2105-I for 2026), Illinois,
//! Pennsylvania and North Carolina (flat rates), Idaho, and South Dakota, Alaska and
//! Washington (no individual income tax).

use super::*;

fn usd(dollars: i64) -> Money {
    Money::from_units(dollars)
}

/// `$1,192.50` as cents from `1_192.50`.
fn cents(dollars: f64) -> Money {
    Money::from_units_f64(dollars)
}

/// One IRS schedule: the standard deduction, then for each bracket where it starts, its rate
/// in percent, and the tax the IRS prints at its start.
type Irs = (i64, [(i64, u32, f64); 7]);

fn check_federal(year: u16, filing: Filing, (deduction, rows): Irs) {
    let f = federal(year, filing).unwrap_or_else(|| panic!("{year} {filing:?}"));
    assert_eq!(f.standard_deduction, usd(deduction), "{year} {filing:?} standard deduction");
    let brackets = f.schedule.brackets();
    assert_eq!(brackets.len(), rows.len());
    for (bracket, (over, percent, tax_at_start)) in brackets.iter().zip(rows) {
        assert_eq!((bracket.over, bracket.rate), (usd(over), Rate(percent * 10_000)), "{year} {filing:?} bracket at {over}");
        assert_eq!(f.schedule.tax(usd(over)), cents(tax_at_start), "{year} {filing:?}: the tax at {over}");
    }
}

#[test]
fn federal_2025_is_form_1040_es_with_the_amended_standard_deduction() {
    check_federal(2025, Filing::Single, (15_750, [(0, 10, 0.0), (11_925, 12, 1_192.50), (48_475, 22, 5_578.50), (103_350, 24, 17_651.00), (197_300, 32, 40_199.00), (250_525, 35, 57_231.00), (626_350, 37, 188_769.75)]));
    check_federal(2025, Filing::MarriedJoint, (31_500, [(0, 10, 0.0), (23_850, 12, 2_385.00), (96_950, 22, 11_157.00), (206_700, 24, 35_302.00), (394_600, 32, 80_398.00), (501_050, 35, 114_462.00), (751_600, 37, 202_154.50)]));
    check_federal(2025, Filing::MarriedSeparate, (15_750, [(0, 10, 0.0), (11_925, 12, 1_192.50), (48_475, 22, 5_578.50), (103_350, 24, 17_651.00), (197_300, 32, 40_199.00), (250_525, 35, 57_231.00), (375_800, 37, 101_077.25)]));
    check_federal(2025, Filing::HeadOfHousehold, (23_625, [(0, 10, 0.0), (17_000, 12, 1_700.00), (64_850, 22, 7_442.00), (103_350, 24, 15_912.00), (197_300, 32, 38_460.00), (250_500, 35, 55_484.00), (626_350, 37, 187_031.50)]));
    // Known disagreement between two IRS documents, recorded rather than hidden: Form 1040-ES
    // (2025) was printed before the One Big Beautiful Bill Act and says $15,000, $22,500 and
    // $30,000. Rev. Proc. 2025-32, section 3.01, gives the enacted amounts, bundled here.
    let printed_on_the_form = [(Filing::Single, 15_000), (Filing::HeadOfHousehold, 22_500), (Filing::MarriedJoint, 30_000)];
    for (filing, old) in printed_on_the_form {
        assert!(federal(2025, filing).is_some_and(|f| f.standard_deduction > usd(old)), "{filing:?}");
    }
}

#[test]
fn federal_2026_is_form_1040_es() {
    check_federal(2026, Filing::Single, (16_100, [(0, 10, 0.0), (12_400, 12, 1_240.00), (50_400, 22, 5_800.00), (105_700, 24, 17_966.00), (201_775, 32, 41_024.00), (256_225, 35, 58_448.00), (640_600, 37, 192_979.25)]));
    check_federal(2026, Filing::MarriedJoint, (32_200, [(0, 10, 0.0), (24_800, 12, 2_480.00), (100_800, 22, 11_600.00), (211_400, 24, 35_932.00), (403_550, 32, 82_048.00), (512_450, 35, 116_896.00), (768_700, 37, 206_583.50)]));
    check_federal(2026, Filing::MarriedSeparate, (16_100, [(0, 10, 0.0), (12_400, 12, 1_240.00), (50_400, 22, 5_800.00), (105_700, 24, 17_966.00), (201_775, 32, 41_024.00), (256_225, 35, 58_448.00), (384_350, 37, 103_291.75)]));
    check_federal(2026, Filing::HeadOfHousehold, (24_150, [(0, 10, 0.0), (17_700, 12, 1_770.00), (67_450, 22, 7_740.00), (105_700, 24, 16_155.00), (201_750, 32, 39_207.00), (256_200, 35, 56_631.00), (640_600, 37, 191_171.00)]));
}

#[test]
fn federal_2027_is_rev_proc_2026_35() {
    check_federal(2027, Filing::Single, (16_600, [(0, 10, 0.0), (12_800, 12, 1_280.00), (52_025, 22, 5_987.00), (109_125, 24, 18_549.00), (208_325, 32, 42_357.00), (264_550, 35, 60_349.00), (661_375, 37, 199_237.75)]));
    check_federal(2027, Filing::MarriedJoint, (33_200, [(0, 10, 0.0), (25_600, 12, 2_560.00), (104_050, 22, 11_974.00), (218_250, 24, 37_098.00), (416_650, 32, 84_714.00), (529_100, 35, 120_698.00), (793_650, 37, 213_290.50)]));
    check_federal(2027, Filing::MarriedSeparate, (16_600, [(0, 10, 0.0), (12_800, 12, 1_280.00), (52_025, 22, 5_987.00), (109_125, 24, 18_549.00), (208_325, 32, 42_357.00), (264_550, 35, 60_349.00), (396_825, 37, 106_645.25)]));
    check_federal(2027, Filing::HeadOfHousehold, (24_925, [(0, 10, 0.0), (18_250, 12, 1_825.00), (69_650, 22, 7_993.00), (109_100, 24, 16_672.00), (208_300, 32, 40_480.00), (264_550, 35, 58_480.00), (661_350, 37, 197_360.00)]));
}

fn wages(year: u16, code: &str) -> &'static StateTable {
    match state(year, code) {
        Ok(StateTax::Wages(table)) => table,
        other => panic!("{year} {code}: {other:?}"),
    }
}

/// The schedule's brackets as `(over in dollars, rate in parts per million)`.
fn rows(table: &StateTable, filing: StateFiling) -> Vec<(i64, u32)> {
    table.schedule(filing).brackets().iter().map(|b| (b.over.cents() / 100, b.rate.0)).collect()
}

#[test]
fn flat_rate_states_are_their_revenue_departments_rates() {
    // Illinois Department of Revenue: "Individual Income Tax, effective July 1, 2017: 4.95
    // percent of net income". Pennsylvania Department of Revenue: personal income tax 3.07
    // percent. North Carolina Department of Revenue: 4.25% for taxable years beginning in
    // 2025, 3.99% after 2025.
    for (year, code, ppm) in [(2025, "IL", 49_500), (2026, "IL", 49_500), (2025, "PA", 30_700), (2026, "PA", 30_700), (2025, "NC", 42_500), (2026, "NC", 39_900)] {
        for filing in [StateFiling::Single, StateFiling::Joint] {
            assert_eq!(rows(wages(year, code), filing), [(0, ppm)], "{year} {code}");
        }
    }
    assert_eq!(wages(2026, "NC").schedule(StateFiling::Single).tax(usd(80_000)), usd(3_192));
    assert_eq!(wages(2025, "PA").schedule(StateFiling::Joint).tax(usd(100_000)), usd(3_070));
}

#[test]
fn states_without_an_income_tax_say_so() {
    // South Dakota Department of Revenue: "one of seven states that does not impose a state
    // income tax". Alaska Department of Revenue: "currently does not have an individual
    // income tax". Washington Department of Revenue: "does not currently have an individual
    // income tax" (its capital gains excise is what the sheet lists).
    for year in [2025, 2026] {
        assert_eq!(state(year, "SD"), Ok(StateTax::NoWageTax { capital_gains: None }));
        assert_eq!(state(year, "AK"), Ok(StateTax::NoWageTax { capital_gains: None }));
        assert!(matches!(state(year, "WA"), Ok(StateTax::NoWageTax { capital_gains: Some(_) })));
    }
}

#[test]
fn new_york_is_its_tax_departments_rate_schedule() {
    // 2025: Instructions for Form IT-201 (2025), "New York State tax rate schedule". The
    // schedule prints the tax at each bracket's start in whole dollars.
    let single_2025 = [(0, 40_000, 0), (8_500, 45_000, 340), (11_700, 52_500, 484), (13_900, 55_000, 600), (80_650, 60_000, 4_271), (215_400, 68_500, 12_356), (1_077_550, 96_500, 71_413), (5_000_000, 103_000, 449_929), (25_000_000, 109_000, 2_509_929)];
    let joint_2025 = [(0, 40_000, 0), (17_150, 45_000, 686), (23_600, 52_500, 976), (27_900, 55_000, 1_202), (161_550, 60_000, 8_553), (323_200, 68_500, 18_252), (2_155_350, 96_500, 143_754), (5_000_000, 103_000, 418_263), (25_000_000, 109_000, 2_478_263)];
    // 2026: Instructions for Form IT-2105 (2026 estimated tax), "New York State tax rates":
    // the five lower rates are each a tenth of a point lower.
    let single_2026 = [(0, 39_000, 0), (8_500, 44_000, 332), (11_700, 51_500, 473), (13_900, 54_000, 586), (80_650, 59_000, 4_191), (215_400, 68_500, 12_141), (1_077_550, 96_500, 71_198), (5_000_000, 103_000, 449_714), (25_000_000, 109_000, 2_509_714)];
    let joint_2026 = [(0, 39_000, 0), (17_150, 44_000, 669), (23_600, 51_500, 953), (27_900, 54_000, 1_174), (161_550, 59_000, 8_391), (323_200, 68_500, 17_928), (2_155_350, 96_500, 143_430), (5_000_000, 103_000, 417_939), (25_000_000, 109_000, 2_477_939)];
    for (year, filing, printed) in [(2025, StateFiling::Single, single_2025), (2025, StateFiling::Joint, joint_2025), (2026, StateFiling::Single, single_2026), (2026, StateFiling::Joint, joint_2026)] {
        let table = wages(year, "NY");
        assert_eq!(rows(table, filing), printed.map(|(over, ppm, _)| (over, ppm)), "{year} {filing:?}");
        for (over, _, tax_at_start) in printed {
            let ours = table.schedule(filing).tax(usd(over));
            // New York rounds each printed figure to the dollar and builds the next on it.
            assert!((ours.cents() - usd(tax_at_start).cents()).abs() <= 100, "{year} {filing:?} at {over}: {ours:?} against {tax_at_start}");
        }
    }
}

/// The Franchise Tax Board's schedule X or Y for a year: each bracket's start and the tax it
/// prints there. Its top rates are 9.3%, 10.3%, 11.3% and 12.3%; the 1% mental health
/// services tax over $1,000,000 is separate there and folded into the rates here.
fn check_california(year: u16, filing: StateFiling, printed: &[(i64, f64)]) {
    let schedule = wages(year, "CA").schedule(filing);
    for (over, tax_at_start) in printed {
        assert!(schedule.brackets().iter().any(|b| b.over == usd(*over)), "{year} {filing:?}: a bracket at {over}");
        assert_eq!(schedule.tax(usd(*over)), cents(*tax_at_start), "{year} {filing:?}: the tax at {over}");
    }
    let rates: Vec<u32> = schedule.brackets().iter().map(|b| b.rate.0).collect();
    assert_eq!(rates, [10_000, 20_000, 40_000, 60_000, 80_000, 93_000, 103_000, 113_000, 123_000, 133_000]);
    assert!(schedule.brackets().iter().any(|b| b.over == usd(1_000_000)), "the mental health services tax's bracket");
}

#[test]
fn california_is_the_franchise_tax_boards_schedule_for_the_year_before() {
    // The table "as of 1 January 2026" holds the Franchise Tax Board's **2025** Tax Rate
    // Schedules (the sheet's note j says so): the brackets listed here and the tax at each.
    // The thresholds above the last one listed (the top brackets) aren't read against the
    // Board's schedule in this test.
    check_california(2026, StateFiling::Single, &[(11_079, 110.79), (26_264, 414.49), (41_452, 1_022.01), (57_542, 1_987.41), (72_724, 3_201.97), (371_479, 30_986.19)]);
    check_california(2026, StateFiling::Joint, &[(22_158, 221.58), (52_528, 828.98), (82_904, 2_044.02), (115_084, 3_974.82), (145_448, 6_403.94), (742_958, 61_972.37), (891_542, 77_276.52)]);
    // Known disagreement, recorded in the bundle's caveats: the Board's own 2026 schedules
    // start the 2% bracket at $11,456 (single) and $22,912 (joint). The bundle does not.
    let second = |year, filing| wages(year, "CA").schedule(filing).brackets()[1].over;
    assert_eq!((second(2026, StateFiling::Single), second(2026, StateFiling::Joint)), (usd(11_079), usd(22_158)));
    assert!(caveats(2026, "CA").iter().any(|c| c.text.contains("$11,456") && c.text.contains("$22,912")));
    // And another: the sheet's 2026 standard deduction for California is $5,540 and $11,080,
    // which the Board's 2025 booklet (Form 540, "Standard Deduction Chart") gives as $5,706
    // and $11,412. The bundle holds the sheet's figure and says so.
    let ca = wages(2026, "CA");
    assert_eq!((ca.standard_deduction(StateFiling::Single), ca.standard_deduction(StateFiling::Joint)), (Allowance::Deduction(usd(5_540)), Allowance::Deduction(usd(11_080))));
    assert!(caveats(2026, "CA").iter().any(|c| c.text.contains("$5,706") && c.text.contains("$11,412")));

    // The table "as of 1 January 2025" holds the Board's **2024** schedules.
    check_california(2025, StateFiling::Single, &[(10_756, 107.56), (25_499, 402.42), (40_245, 992.26), (55_866, 1_929.52), (70_606, 3_108.72), (360_659, 30_083.65)]);
    assert_eq!(rows(wages(2025, "CA"), StateFiling::Joint)[..5], [(0, 10_000), (21_512, 20_000), (50_998, 40_000), (80_490, 60_000), (111_732, 80_000)]);
    for (over, tax_at_start) in [(21_512, 215.12), (50_998, 804.84), (80_490, 1_984.52), (111_732, 3_859.04)] {
        assert_eq!(wages(2025, "CA").schedule(StateFiling::Joint).tax(usd(over)), cents(tax_at_start));
    }
    // Known disagreement, pinned so that a corrected source is noticed: the Board's 2024
    // schedule Y starts the 9.3% bracket at $141,212 (tax there $6,217.44, and $60,167.30 at
    // $721,318). The Tax Foundation's sheet says $141,732, so the bundle's tax from there up
    // is $6.76 lower than the Board's (1.3% of the $520 between them).
    let joint = wages(2025, "CA").schedule(StateFiling::Joint);
    assert_eq!(joint.brackets()[5].over, usd(141_732), "the sheet's figure; the Franchise Tax Board's is 141,212");
    assert_eq!(joint.tax(usd(721_318)), cents(60_167.30 - 6.76));
    assert!(caveats(2025, "CA").iter().any(|c| c.text.contains("$141,732") && c.text.contains("$141,212")));
}

#[test]
fn idaho_is_its_tax_commissions_schedule_for_the_year_before() {
    // Idaho State Tax Commission, "Individual income tax rate schedule". Year 2024: 0% to
    // $4,673 (single) or $9,346 (married), 5.695% above. Year 2025: 0% to $4,811 or $9,622,
    // 5.3% above. The table "as of 1 January 2025" has 2024's, and 2026's has 2025's.
    assert_eq!((rows(wages(2025, "ID"), StateFiling::Single), rows(wages(2025, "ID"), StateFiling::Joint)), (vec![(4_673, 56_950)], vec![(9_346, 56_950)]));
    assert_eq!((rows(wages(2026, "ID"), StateFiling::Single), rows(wages(2026, "ID"), StateFiling::Joint)), (vec![(4_811, 53_000)], vec![(9_622, 53_000)]));
    assert!(caveats(2025, "ID").iter().any(|c| c.state == "ID" && c.text.contains("5.3% over $4,811")));
    assert_eq!(wages(2026, "ID").schedule(StateFiling::Single).tax(usd(4_811)), Money::ZERO);
    assert_eq!(wages(2026, "ID").schedule(StateFiling::Single).tax(usd(54_811)), usd(2_650));
}
