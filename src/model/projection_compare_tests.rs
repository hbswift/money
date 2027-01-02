//! A saved forecast beside later snapshots: whole, partial, moved and removed, in each date's own
//! money and in today's.

use super::*;
use crate::model::{Assumption, Balance, SavedForecastId, demo};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn units(u: i64) -> Money {
    Money::from_units(u)
}

fn record(d: &mut Data, date: Date, balances: &[(AccountId, i64)]) {
    let balances = balances.iter().map(|&(account, u)| Balance { account, amount: units(u), by: Default::default() }).collect();
    d.upsert_snapshot(date, "", balances);
}

/// From Nov 1, 2025 at 0%: $10,000 in Savings and $500 more a month, $20,000 in a fund, a $9,000
/// car and a $6,000 loan paid $250 a month. Net worth $33,000, and $42,000 a year on.
fn book() -> (Data, [AccountId; 4], SavedForecastId) {
    let mut d = Data::new_file();
    d.scenarios.truncate(1);
    let ids = [("Savings", AccountCategory::Cash, 500), ("Fund", AccountCategory::Investment, 0), ("Car", AccountCategory::Vehicle, 0), ("Loan", AccountCategory::Loan, 250)]
        .map(|(name, category, monthly)| {
            let account = d.add_account(name, category);
            d.scenarios[0].set_assumption(Assumption { account, annual_rate_bp: 0, monthly: units(monthly) });
            account
        });
    let [savings, fund, car, loan] = ids;
    record(&mut d, on(2025, 11, 1), &[(savings, 10_000), (fund, 20_000), (car, 9_000), (loan, 6_000)]);
    let id = d.save_forecast(d.scenarios[0].id, 2, "", on(2025, 11, 1)).unwrap();
    (d, ids, id)
}

fn against(d: &Data, id: SavedForecastId, date: Date) -> Comparison {
    let f = d.forecast(id).unwrap();
    d.compare_forecast(f, &f.path(), d.snapshot_on(date).unwrap(), None)
}

fn sides(c: &Comparison) -> Vec<(&str, Side, i64)> {
    c.rows.iter().map(|r| (r.name.as_str(), r.side, r.effect().cents() / 100)).collect()
}

#[test]
fn the_issues_test_the_comparison_keeps_to_the_forecast_that_was_saved() {
    let (mut d, [savings, fund, car, loan], id) = book();
    record(&mut d, on(2026, 11, 1), &[(savings, 16_500), (fund, 21_000), (car, 8_000), (loan, 3_400)]);
    let before = against(&d, id, on(2026, 11, 1));
    assert_eq!((before.forecast(), before.recorded(), before.difference()), (units(42_000), units(42_100), units(100)));
    assert_eq!(sides(&before), [("Savings", Side::Both, 500), ("Fund", Side::Both, 1_000), ("Car", Side::Both, -1_000), ("Loan", Side::Both, -400)]);
    // The live scenario, the account's own rate, the starting snapshot and the inflation rate.
    for account in [savings, fund, car, loan] {
        d.set_assumption(d.scenarios[0].id, Assumption { account, annual_rate_bp: 1_500, monthly: units(2_000) });
    }
    record(&mut d, on(2025, 11, 1), &[(savings, 1)]);
    d.inflation.custom_bp = Some(900);
    assert_eq!(against(&d, id, on(2026, 11, 1)), before);
    // What was recorded is read as it is now.
    record(&mut d, on(2026, 11, 1), &[(savings, 15_000), (fund, 21_000), (car, 8_000), (loan, 3_400)]);
    assert_eq!(against(&d, id, on(2026, 11, 1)).difference(), units(-1_400));
}

#[test]
fn groups_add_up_and_owing_more_counts_against_net_worth() {
    let (mut d, [savings, fund, car, loan], id) = book();
    record(&mut d, on(2026, 11, 1), &[(savings, 16_500), (fund, 21_000), (car, 8_000), (loan, 3_400)]);
    let parts: Vec<(Group, i64, i64, i64)> = against(&d, id, on(2026, 11, 1)).parts().iter()
        .map(|p| (p.group, p.forecast.cents() / 100, p.recorded.cents() / 100, p.effect().cents() / 100)).collect();
    assert_eq!(parts, [(Group::Cash, 16_000, 16_500, 500), (Group::Investments, 20_000, 21_000, 1_000), (Group::Property, 9_000, 8_000, -1_000), (Group::Liabilities, 3_000, 3_400, -400)]);
}

#[test]
fn an_account_on_one_side_is_named_and_counted_as_net_worth_counts_it() {
    let (mut d, [savings, fund, car, loan], id) = book();
    let day = on(2026, 11, 1);
    let coins = d.add_account("Coins", AccountCategory::Crypto);
    // Savings left blank and a new account.
    record(&mut d, day, &[(fund, 20_500), (car, 9_000), (loan, 3_000), (coins, 700)]);
    let c = against(&d, id, day);
    assert_eq!(sides(&c), [("Savings", Side::Unrecorded, -16_000), ("Fund", Side::Both, 500), ("Coins", Side::New, 700), ("Car", Side::Both, 0), ("Loan", Side::Both, 0)]);
    assert_eq!(c.recorded(), d.snapshot_on(day).unwrap().totals(&d.accounts).net_worth, "the figure Net worth has");
    assert_eq!(c.difference(), units(-14_800));
    assert_eq!(c.matched().difference(), units(500));
    d.set_archived(savings, true);
    assert_eq!(against(&d, id, day).rows[0].side, Side::Archived);
    d.accounts.retain(|a| a.id != savings);
    let gone = against(&d, id, day);
    assert_eq!((gone.rows[0].side, gone.rows[0].name.as_str(), gone.rows[0].was.as_deref()), (Side::Deleted, "Savings", None), "the name it was saved with");
    assert_eq!(gone.difference(), units(-14_800));
}

#[test]
fn an_account_edited_since_stays_where_it_was_forecast() {
    let (mut d, [savings, fund, car, loan], id) = book();
    let day = on(2026, 11, 1);
    record(&mut d, day, &[(savings, 16_000), (fund, 20_000), (car, 9_000), (loan, 3_000)]);
    d.update_account(savings, "House fund", AccountCategory::Investment);
    let c = against(&d, id, day);
    assert_eq!((c.rows[0].name.as_str(), c.rows[0].was.as_deref(), c.rows[0].group, c.rows[0].side), ("House fund", Some("Savings"), Group::Cash, Side::Both));
    assert_eq!(c.difference(), Money::ZERO);
    // Now a debt: what was forecast is gone from Cash, and what is owed is in Liabilities.
    d.update_account(savings, "Overdraft", AccountCategory::OtherLiability);
    let c = against(&d, id, day);
    assert_eq!(sides(&c), [("Overdraft", Side::Moved, -16_000), ("Fund", Side::Both, 0), ("Car", Side::Both, 0), ("Loan", Side::Both, 0), ("Overdraft", Side::Moved, -16_000)]);
    assert_eq!(c.recorded(), d.snapshot_on(day).unwrap().totals(&d.accounts).net_worth);
    assert_eq!((c.forecast(), c.difference()), (units(42_000), units(-32_000)));
}

#[test]
fn an_account_with_no_balance_when_saved_is_forecast_from_nothing() {
    let (mut d, [savings, ..], _) = book();
    let [empty, plan] = ["Empty", "Plan"].map(|name| d.add_account(name, AccountCategory::Investment));
    d.set_assumption(d.scenarios[0].id, Assumption { account: plan, annual_rate_bp: 0, monthly: units(100) });
    let id = d.save_forecast(d.scenarios[0].id, 2, "", on(2025, 11, 2)).unwrap();
    let day = on(2026, 11, 1);
    let of = |d: &Data, account| against(d, id, day).rows.iter().find(|r| r.account == account).map(|r| (r.side, r.forecast, r.recorded));
    record(&mut d, day, &[(savings, 16_000)]);
    assert_eq!(of(&d, empty), Some((Side::Unrecorded, Some(Money::ZERO), None)), "a row whatever was to be paid in, or hiding amounts would tell");
    assert_eq!(of(&d, plan), Some((Side::Unrecorded, Some(units(1_200)), None)));
    record(&mut d, day, &[(savings, 15_950), (plan, 1_000), (empty, 50)]);
    assert_eq!(of(&d, empty), Some((Side::Both, Some(Money::ZERO), Some(units(50)))));
    assert_eq!(of(&d, plan), Some((Side::Both, Some(units(1_200)), Some(units(1_000)))));
}

#[test]
fn snapshots_from_the_first_day_through_the_last_are_compared() {
    let (mut d, [savings, ..], id) = book();
    let days = [on(2025, 10, 1), on(2025, 11, 1), on(2025, 11, 20), on(2025, 11, 21), on(2027, 11, 1), on(2027, 11, 2)];
    for day in days { record(&mut d, day, &[(savings, 10_000)]); }
    let dates = |d: &Data| d.forecast_snapshots(d.forecast(id).unwrap()).iter().map(|s| s.date).collect::<Vec<_>>();
    assert_eq!(dates(&d), days[1..5]);
    let first = d.snapshot_on(on(2025, 11, 1)).unwrap().id;
    d.delete_snapshot(first);
    assert_eq!(dates(&d), days[2..5]);
    // Partway through a month: 19 of November's 30 days, of $500 in and $250 off the loan.
    let c = against(&d, id, on(2025, 11, 20));
    assert_eq!(c.rows[0].forecast, Some(Money::from_cents(1_031_667)));
    assert_eq!(c.forecast(), Money::from_cents(3_300_000 + 31_667 + 15_833));
}

#[test]
fn the_starting_snapshot_is_watched_and_never_followed() {
    let (mut d, [savings, fund, car, loan], id) = book();
    let start = |d: &Data| d.forecast_start(d.forecast(id).unwrap());
    assert_eq!(start(&d), Start::AsSaved);
    d.update_account(savings, "Rainy day", AccountCategory::Cash);
    assert_eq!(start(&d), Start::AsSaved, "a name isn't a balance");
    let day = on(2025, 11, 1);
    let same = [(savings, 10_000), (fund, 20_000), (car, 9_000), (loan, 6_000)];
    record(&mut d, day, &same[..3]);
    assert_eq!(start(&d), Start::Changed, "a balance taken out");
    let extra = d.add_account("Extra", AccountCategory::Cash);
    record(&mut d, day, &[same[0], same[1], same[2], same[3], (extra, 0)]);
    assert_eq!(start(&d), Start::Changed, "one put in");
    record(&mut d, day, &same);
    assert_eq!(start(&d), Start::AsSaved);
    // Closed at zero before a forecast was saved: it is in it at that, as it would be at any other
    // balance, and nothing has changed.
    record(&mut d, day, &[same[0], same[1], same[2], same[3], (extra, 0)]);
    d.set_archived(extra, true);
    let later = d.save_forecast(d.scenarios[0].id, 2, "", day).unwrap();
    assert_eq!(d.forecast_start(d.forecast(later).unwrap()), Start::AsSaved);
    let kept = d.forecast(later).unwrap().accounts.last().cloned().unwrap();
    assert_eq!((kept.account, kept.start, kept.annual_rate_bp, kept.monthly), (extra, Some(Money::ZERO), 0, Money::ZERO));
    record(&mut d, day, &same);
    let first = d.latest_snapshot().unwrap().id;
    d.delete_snapshot(first);
    assert_eq!(start(&d), Start::Gone);
    assert_eq!(d.forecast(id).unwrap().path().at(0.0)[0], units(10_000));
}

#[test]
fn todays_money_is_one_months_on_both_sides_at_the_rate_saved() {
    let (mut d, [savings, fund, car, loan], id) = book();
    let (half, year) = (on(2026, 5, 1), on(2026, 11, 1));
    record(&mut d, half, &[(savings, 13_000), (fund, 20_000), (car, 9_000), (loan, 4_500)]);
    record(&mut d, year, &[(savings, 17_000), (fund, 20_000), (car, 9_000), (loan, 3_000)]);
    let f = d.forecast(id).unwrap().clone();
    let c = |d: &Data, day| d.compare_forecast(&f, &f.path(), d.snapshot_on(day).unwrap(), Some(year));
    // 1.03 ^ 0.5 = 1.014889…, on each balance: $13,000 is $13,193.56.
    let may = c(&d, half);
    assert_eq!(may.rows[0].recorded, Some(Money::from_cents(1_319_356)));
    assert_eq!(may.rows[0].recorded, may.rows[0].forecast);
    assert_eq!(may.difference(), Money::ZERO);
    assert_eq!(c(&d, year), against(&d, id, year), "the latest date is in its own money");
    d.inflation.custom_bp = Some(0);
    assert_eq!(c(&d, half), may);
}

/// Worked out by hand. From Mar 10, 2026: $12,000 at half a percent a month and $300 in, a $5,000
/// loan at one percent a month and $400 paid, and an $8,000 car losing one percent a month. Month 1
/// is $12,360, $4,650 and $7,920, and month 2 $12,721.80, $4,296.50 and $7,840.80. Apr 22 is 12 of
/// the 30 days between them. The car has no balance that day.
#[test]
fn a_day_between_two_months_with_a_balance_missing_is_as_worked_out_by_hand() {
    let mut d = Data::new_file();
    d.scenarios.truncate(1);
    let [savings, loan, car] = [("Savings", AccountCategory::Cash, 600, 300), ("Loan", AccountCategory::Loan, 1_200, 400), ("Car", AccountCategory::Vehicle, -1_200, 0)]
        .map(|(name, category, annual_rate_bp, monthly)| {
            let account = d.add_account(name, category);
            d.scenarios[0].set_assumption(Assumption { account, annual_rate_bp, monthly: units(monthly) });
            account
        });
    let (start, day, year_later) = (on(2026, 3, 10), on(2026, 4, 22), on(2027, 4, 22));
    record(&mut d, start, &[(savings, 12_000), (loan, 5_000), (car, 8_000)]);
    let id = d.save_forecast(d.scenarios[0].id, 5, "", start).unwrap();
    record(&mut d, day, &[(savings, 12_400), (loan, 4_600)]);
    record(&mut d, year_later, &[(savings, 12_400), (loan, 4_600)]);
    let f = d.forecast(id).unwrap();
    let figures = |money| {
        let c = d.compare_forecast(f, &f.path(), d.snapshot_on(day).unwrap(), money);
        let rows: Vec<_> = c.rows.iter().map(|r| (r.name.clone(), r.side, r.forecast.map(Money::cents), r.recorded.map(Money::cents), r.effect().cents())).collect();
        (rows, [c.forecast(), c.recorded(), c.difference(), c.matched().difference()].map(Money::cents))
    };
    let row = |name: &str, side, forecast, recorded, effect| (name.to_owned(), side, Some(forecast), recorded, effect);
    assert_eq!(figures(None), (vec![
        row("Savings", Side::Both, 1_250_472, Some(1_240_000), -10_472),
        row("Car", Side::Unrecorded, 788_832, None, -788_832),
        row("Loan", Side::Both, 450_860, Some(460_000), -9_140),
    ], [1_588_444, 780_000, -808_444, -19_612]));
    // In the money of a year later, at the 3% saved with it: every balance times 1.03.
    assert_eq!(figures(Some(year_later)), (vec![
        row("Savings", Side::Both, 1_287_986, Some(1_277_200), -10_786),
        row("Car", Side::Unrecorded, 812_497, None, -812_497),
        row("Loan", Side::Both, 464_386, Some(473_800), -9_414),
    ], [1_636_097, 803_400, -832_697, -20_200]));
}

#[test]
fn a_share_is_given_only_where_it_says_something() {
    let c = |forecast: i64, recorded: i64| {
        let row = Row { account: AccountId(1), name: "A".into(), was: None, group: Group::Cash, side: Side::Both, forecast: Some(units(forecast)), recorded: Some(units(recorded)) };
        Comparison { date: demo::today(), rows: vec![row] }.ratio()
    };
    assert_eq!(c(100, 110), Some(0.1));
    assert_eq!(c(100, 0), Some(-1.0));
    assert_eq!(c(100, 100), Some(0.0));
    assert_eq!(c(0, 50), None, "from nothing");
    assert_eq!(c(-100, 50), None, "from less than nothing");
    assert_eq!(c(100, -50), None);
    assert_eq!(c(3, 5_000), None, "1,666 times");
    assert_eq!((c(100, 999), c(100, 1_000)), (Some(8.99), None), "up to ten times");
}

#[test]
fn the_story_follows_the_figures() {
    let tell = |effects: &[(Group, i64)]| {
        let rows = effects.iter().enumerate().map(|(i, &(group, by))| {
            let recorded = if group == Group::Liabilities { 1_000 - by } else { 1_000 + by };
            Row { account: AccountId(i as u64), name: String::new(), was: None, group, side: Side::Both, forecast: Some(units(1_000)), recorded: Some(units(recorded)) }
        }).collect();
        let named = |p: Part| (p.group, p.effect().cents() / 100);
        match (Comparison { date: demo::today(), rows }).story() {
            Story::Level => ("level", vec![]),
            Story::One(p) => ("one", vec![named(p)]),
            Story::Most(p) => ("most", vec![named(p)]),
            Story::Against { lead, other } => ("against", vec![named(lead), named(other)]),
            Story::Even { up, down } => ("even", vec![named(up), named(down)]),
        }
    };
    use Group::{Cash, Investments, Liabilities, Property};
    assert_eq!(tell(&[]), ("level", vec![]));
    assert_eq!(tell(&[(Cash, 0), (Liabilities, 0)]), ("level", vec![]));
    assert_eq!(tell(&[(Cash, 0), (Liabilities, -40)]), ("one", vec![(Liabilities, -40)]));
    assert_eq!(tell(&[(Cash, 5), (Investments, 9), (Liabilities, 2)]), ("most", vec![(Investments, 9)]));
    assert_eq!(tell(&[(Cash, 832), (Investments, 5_566), (Property, -1_472), (Liabilities, -730)]), ("against", vec![(Investments, 5_566), (Property, -1_472)]));
    assert_eq!(tell(&[(Cash, 3), (Investments, -50), (Liabilities, 20)]), ("against", vec![(Investments, -50), (Liabilities, 20)]));
    // The furthest of all can be the one that went the other way.
    assert_eq!(tell(&[(Cash, 3), (Investments, 4), (Property, -5)]), ("against", vec![(Investments, 4), (Property, -5)]));
    assert_eq!(tell(&[(Cash, 30), (Property, -30)]), ("even", vec![(Cash, 30), (Property, -30)]));
    assert_eq!(tell(&[(Cash, 7), (Investments, 7)]), ("most", vec![(Cash, 7)]), "the first of a tie");
}

/// Small deterministic dice: the same books every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

#[test]
fn the_rows_add_up_to_the_difference_in_any_book() {
    for seed in 0..120 {
        let mut dice = Dice(seed);
        let mut d = Data::new_file();
        let category = |dice: &mut Dice| AccountCategory::ALL[dice.roll(11) as usize];
        let cents = |dice: &mut Dice| Money::from_cents(dice.roll(90_000_000) as i64 - 9_000_000);
        for i in 0..1 + dice.roll(7) {
            let account = { let c = category(&mut dice); d.add_account(&format!("Account {i}"), c) };
            let assumption = Assumption { account, annual_rate_bp: dice.roll(3_000) as i32 - 1_200, monthly: Money::from_cents(dice.roll(300_000) as i64) };
            d.set_assumption(d.scenarios[0].id, assumption);
        }
        let snapshot = |d: &mut Data, dice: &mut Dice, date| {
            let mut balances = Vec::new();
            for a in &d.accounts {
                if dice.roll(4) > 0 { balances.push(Balance { account: a.id, amount: cents(dice), by: Default::default() }); }
            }
            d.upsert_snapshot(date, "", balances);
        };
        let from = on(2025, 1, 1 + dice.roll(31) as u32);
        snapshot(&mut d, &mut dice, from);
        let id = d.save_forecast(d.scenarios[0].id, 1 + dice.roll(5) as u32, "", from).unwrap();
        for _ in 0..8 {
            let day = from.add_days(dice.roll(1_500) as i64);
            snapshot(&mut d, &mut dice, day);
        }
        // Opened, moved, archived and gone.
        let c = category(&mut dice);
        d.add_account("Opened since", c);
        for a in d.accounts.clone() {
            match dice.roll(6) {
                0 => { let c = category(&mut dice); d.update_account(a.id, "Moved", c); }
                1 => d.set_archived(a.id, true),
                2 => d.accounts.retain(|x| x.id != a.id),
                _ => {}
            }
        }
        let last = from.add_days(1_600);
        snapshot(&mut d, &mut dice, last);
        if seed % 5 == 0 { let twice = d.forecasts[0].accounts[0].clone(); d.forecasts[0].accounts.push(twice); }
        let f = d.forecast(id).unwrap();
        let path = f.path();
        for s in &d.snapshots {
            let own = d.compare_forecast(f, &path, s, None);
            assert_eq!(own.recorded(), s.totals(&d.accounts).net_worth, "seed {seed}, {}: as Net worth has it", s.date);
            for money in [None, Some(last)] {
                let c = d.compare_forecast(f, &path, s, money);
                assert_eq!(c.forecast(), f.net_worth(&path, months_between(f.from, s.date), money), "the line is drawn through the same figure");
                assert_eq!(c.rows.iter().map(Row::effect).sum::<Money>(), c.difference(), "seed {seed}, {}", s.date);
                assert_eq!(c.parts().iter().map(Part::effect).sum::<Money>(), c.difference());
                let alone: Money = c.one_sided().map(Row::effect).sum();
                assert_eq!(c.matched().difference() + alone, c.difference());
                assert!(c.rows.iter().all(|r| (r.side == Side::Both) == (r.forecast.is_some() && r.recorded.is_some())));
            }
        }
    }
}
