//! Saving a forecast, reading it, and what can never change it. The pinned figures were worked
//! out in exact decimals outside this code.

use super::*;
use crate::model::household::{household, with_life_events};
use crate::model::{Balance, Scenario, demo};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn cents(values: &[Money]) -> Vec<i64> {
    values.iter().map(|m| m.cents()).collect()
}

/// Each account: what it is, its balance and monthly amount in cents, and its rate.
fn forecast(accounts: &[(AccountCategory, Option<i64>, i32, i64)]) -> SavedForecast {
    let accounts = accounts.iter().enumerate().map(|(i, &(category, start, annual_rate_bp, monthly))| ForecastAccount {
        account: AccountId(i as u64 + 1), name: format!("Account {i}"), category, start: start.map(Money::from_cents), annual_rate_bp, monthly: Money::from_cents(monthly),
    }).collect();
    SavedForecast { id: SavedForecastId(99), name: String::new(), saved: on(2025, 11, 20), from: on(2025, 11, 17), scenario: "Expected".into(), years: 40, inflation_bp: 300, accounts }
}

/// The figures are of a forecast saved for good. If a change to the engine breaks this, old
/// forecasts would change too: keep the old arithmetic for them, and don't edit the figures.
#[test]
fn the_engine_still_says_what_old_forecasts_said() {
    use AccountCategory as C;
    let path = forecast(&[
        (C::Cash, Some(3_505_349), 425, 45_000),
        (C::Investment, Some(6_194_025), 725, 50_000),
        (C::Vehicle, Some(2_431_000), -1_200, 0),
        (C::Cash, Some(-31_075), 100, 6_000),
        (C::Mortgage, Some(39_482_892), 612, 264_000),
        (C::Loan, Some(918_040), 690, 52_000),
        (C::CreditCard, Some(-6_374), 2_200, 5_000),
        (C::Retirement, None, 600, 12_550),
    ]).path();
    for (month, expected) in [
        (1.0, [3_562_764, 6_281_447, 2_406_690, -25_075, 39_420_255, 871_319, -6_374, 12_550]),
        (12.0, [4_207_907, 7_278_663, 2_154_802, 41_025, 38_709_799, 339_310, -6_374, 154_811]),
        (20.0, [4_693_113, 8_046_556, 1_988_332, 89_439, 38_167_553, 0, -6_374, 263_288]),
        (120.0, [12_072_051, 21_535_465, 727_794, 722_646, 29_150_816, 0, -6_374, 2_056_686]),
        (480.0, [75_767_431, 252_417_392, 19_529, 3_493_118, 0, 0, -6_374, 24_993_209]),
        // Jan 3, 2027: 17 of the 31 days after month 13.
        (months_between(on(2025, 11, 17), on(2027, 1, 3)), [4_300_776, 7_424_485, 2_121_555, 50_371, 38_606_521, 261_657, -6_374, 175_479]),
    ] {
        assert_eq!(cents(&path.at(month)), expected, "{month}");
    }
}

#[test]
fn a_day_between_two_months_is_on_the_line_joining_them() {
    let from = on(2025, 11, 17);
    assert_eq!(months_between(from, from), 0.0);
    assert_eq!(months_between(from, on(2026, 11, 17)), 12.0);
    assert_eq!(months_between(from, on(2025, 12, 2)), 0.5, "15 of 30 days");
    assert_eq!(months_between(from, on(2025, 11, 2)), -15.0 / 31.0, "before it starts");
    // A month from the end of one is the end of the next, however short.
    let end = on(2025, 12, 31);
    assert_eq!(months_between(end, on(2026, 2, 28)), 2.0);
    assert_eq!(months_between(end, on(2026, 3, 30)), 2.0 + 30.0 / 31.0);
    assert_eq!(months_between(end, on(2026, 3, 31)), 3.0);
    let mut last = -1.0;
    for day in 0..1_500 {
        let months = months_between(end, end.add_days(day));
        assert!(months > last, "never goes back: {day}");
        last = months;
    }
    // $100 a month and no interest: half a month is half the deposit.
    let path = forecast(&[(AccountCategory::Cash, Some(100_000), 0, 10_000)]).path();
    assert_eq!(cents(&path.at(0.5)), [105_000]);
    assert_eq!(cents(&path.at(-3.0)), [100_000], "held at its ends");
    assert_eq!(cents(&path.at(9_999.0)), [100_000 + 480 * 10_000]);
}

#[test]
fn it_keeps_the_scenario_as_it_stands_and_not_the_life_events() {
    let mut d = with_life_events(household());
    let sc = d.expected_scenario().unwrap().clone();
    let id = d.save_forecast(sc.id, 10, "  Before the move ", on(2026, 11, 20)).unwrap();
    let f = d.forecast(id).unwrap();
    assert_eq!((f.name.as_str(), f.saved, f.from, f.scenario.as_str(), f.years, f.inflation_bp), ("Before the move", on(2026, 11, 20), on(2026, 11, 1), "Expected", 10, 300));
    assert_eq!(f.ends(), on(2036, 11, 1));
    assert_eq!(f.accounts.len(), 11, "the archived account has no balance to hold");
    // To the cent, the scenario's own accounts at the end, and its total within a cent for each.
    let live = d.project(&sc, 10).unwrap();
    let end = f.path().at(120.0);
    assert_eq!(end, live.accounts.iter().map(|a| a.end).collect::<Vec<_>>());
    let total: Money = f.accounts.iter().zip(&end).map(|(a, m)| if a.is_liability() { -*m } else { *m }).sum();
    assert!((total - live.end().net_worth).abs().cents() <= 11);
}

#[test]
fn nothing_done_to_the_book_later_changes_it() {
    let mut d = with_life_events(household());
    let id = d.save_forecast(d.expected_scenario().unwrap().id, 10, "", demo::today()).unwrap();
    let kept = d.forecast(id).unwrap().clone();
    let path = kept.path();
    let scenarios: Vec<ScenarioId> = d.scenarios.iter().map(|s| s.id).collect();
    for a in d.accounts.clone() {
        for sc in &scenarios {
            d.set_assumption(*sc, Assumption { account: a.id, annual_rate_bp: 4_900, monthly: Money::from_units(9_000) });
        }
        d.update_account(a.id, &format!("{} (old)", a.name), if a.is_liability() { AccountCategory::Cash } else { AccountCategory::Loan });
        d.delete_account(a.id);
    }
    d.inflation.custom_bp = Some(1_900);
    d.life_events.clear();
    let first = d.latest_snapshot().unwrap().id;
    d.upsert_snapshot(on(2026, 11, 1), "", Vec::new());
    d.delete_snapshot(first);
    d.rename_scenario(scenarios[1], "Another");
    for sc in &scenarios { d.delete_scenario(*sc); }
    d.scenarios.clear();
    d.accounts.clear();
    d.normalize();
    assert_eq!(*d.forecast(id).unwrap(), kept);
    assert_eq!(d.forecast(id).unwrap().path(), path);
}

#[test]
fn a_name_is_all_that_can_be_changed() {
    let mut d = household();
    let sc = d.scenarios[0].id;
    let [a, b, c] = [on(2026, 11, 20), on(2026, 11, 20), on(2026, 11, 21)].map(|day| d.save_forecast(sc, 5, "", day).unwrap());
    let title = |d: &Data, id| d.forecast_title(d.forecast(id).unwrap());
    assert_eq!([a, b, c].map(|id| title(&d, id)), ["Saved Nov 20, 2026", "Saved Nov 20, 2026 (2)", "Saved Nov 21, 2026"]);
    assert_eq!(d.forecasts_in_order().iter().map(|f| f.id).collect::<Vec<_>>(), [c, b, a], "the last saved first");
    let was = d.forecast(b).unwrap().clone();
    d.rename_forecast(b, " Plan B ");
    assert_eq!(*d.forecast(b).unwrap(), SavedForecast { name: "Plan B".into(), ..was });
    assert!(d.check_forecast_name("plan b", None).is_some() && d.check_forecast_name("Plan B", Some(b)).is_none());
    assert!(d.check_forecast_name("", None).is_none());
    assert!(d.check_forecast_name("saved nov 20, 2026", None).is_some(), "the first one goes by it");
    assert!(d.check_forecast_name(&"x".repeat(41), None).is_some() && d.check_forecast_name(&"x".repeat(40), None).is_none());
    d.rename_forecast(b, "");
    assert_eq!(title(&d, b), "Saved Nov 20, 2026 (2)");
    d.remove_forecast(a);
    assert_eq!(title(&d, b), "Saved Nov 20, 2026");
    assert_eq!(d.forecasts.len(), 2);
}

#[test]
fn there_is_nothing_to_save_without_balances() {
    let mut d = Data::new_file();
    d.add_account("Checking", AccountCategory::Cash);
    assert_eq!(d.save_forecast(d.scenarios[0].id, 10, "", demo::today()), None);
    let id = d.accounts[0].id;
    d.upsert_snapshot(demo::today(), "", vec![Balance { account: id, amount: Money::from_units(5), by: Default::default() }]);
    assert_eq!(d.save_forecast(ScenarioId(12_345), 10, "", demo::today()), None, "no such scenario");
    assert!(d.forecasts.is_empty());
    // An account opened since has no balance: that is kept, and nothing is made up for it.
    let later = d.add_account("New fund", AccountCategory::Investment);
    let kept = d.save_forecast(d.scenarios[0].id, 99, "", demo::today()).unwrap();
    let f = d.forecast(kept).unwrap();
    assert_eq!(f.years, 40);
    assert_eq!(f.accounts.iter().map(|a| (a.account, a.start)).collect::<Vec<_>>(), [(id, Some(Money::from_units(5))), (later, None)]);
}

#[test]
fn a_file_has_them_only_when_there_are_some_and_ids_stay_free() {
    let mut d = household();
    assert!(!serde_json::to_string(&d).unwrap().contains("forecasts"));
    let size = |d: &Data| serde_json::to_string_pretty(d).unwrap().len();
    let before = size(&d);
    let id = d.save_forecast(d.expected_scenario().unwrap().id, 10, "", demo::today()).unwrap();
    let text = serde_json::to_string(&d).unwrap();
    assert!((1_800..2_600).contains(&(size(&d) - before)), "eleven accounts, as the file has them: {} bytes", size(&d) - before);
    assert!(text.contains(r#""forecasts":[{"id":"#) && text.contains(r#""from":"2026-11-01","scenario":"Expected","years":10,"inflation_bp":300"#), "{text}");
    let mut back: Data = serde_json::from_str(&text).unwrap();
    back.normalize();
    assert_eq!(back, d);
    assert_eq!(back.level, 3, "no release has had level 3");
    // An account only a forecast still knows keeps its number to itself.
    back.accounts.clear();
    back.forecasts[0].accounts[0].account = AccountId(back.next_id + 500);
    back.normalize();
    assert!(back.new_id() > back.forecasts[0].accounts[0].account.0);
    assert_eq!(back.forecasts[0].id, id);
}

#[test]
fn a_hand_edited_forecast_is_read_within_bounds() {
    let mut f = forecast(&[(AccountCategory::Cash, Some(i64::MAX), 9_999_999, i64::MAX), (AccountCategory::Loan, Some(10), i32::MIN, -5)]);
    f.years = u32::MAX;
    assert_eq!(f.ends(), on(2065, 11, 17));
    assert_eq!(f.path().at(480.0).len(), 2);
    f.years = 0;
    assert_eq!(f.ends(), on(2026, 11, 17));
    f.accounts.clear();
    assert!(f.path().at(3.0).is_empty());
}

#[test]
fn a_scenario_with_no_defaults_saves_zero_rates() {
    let mut d = household();
    d.scenarios = vec![Scenario { id: ScenarioId(1), name: "Mine".into(), preset: None, assumptions: Vec::new() }];
    let id = d.save_forecast(ScenarioId(1), 1, "", demo::today()).unwrap();
    assert!(d.forecast(id).unwrap().accounts.iter().all(|a| a.annual_rate_bp == 0 && a.monthly.is_zero()));
}
