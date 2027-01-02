//! Life events against figures worked out by hand (and, with rates, in exact decimals outside
//! this code), and what they must never change: the scenario, the book, and each other.

use super::*;
use crate::model::projection::Payoff;
use crate::model::{AccountCategory, Assumption, Balance, demo};

const SAVINGS: &str = "Savings";
const BROKERAGE: &str = "Brokerage";

fn units(u: i64) -> Money {
    Money::from_units(u)
}

/// A book from Nov 1, 2026 with one scenario: each account's category, balance, yearly rate in
/// basis points and monthly amount.
fn book(accounts: &[(&str, AccountCategory, i64, i32, i64)]) -> Data {
    let mut d = Data::new_file();
    d.scenarios.truncate(1);
    let mut balances = Vec::new();
    for &(name, category, balance, annual_rate_bp, monthly) in accounts {
        let account = d.add_account(name, category);
        balances.push(Balance { account, amount: units(balance), by: Default::default() });
        d.scenarios[0].set_assumption(Assumption { account, annual_rate_bp, monthly: units(monthly) });
    }
    d.upsert_snapshot(Date::new(2026, 11, 1).unwrap(), "", balances);
    d
}

fn account(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap()
}

fn event(d: &mut Data, on: &str, flow: Flow, amount: i64, when: When) -> LifeEventId {
    let account = Some(account(d, on));
    d.add_life_event(&EventInput { name: "Event".into(), account, flow, amount: Some(units(amount)), when }).unwrap()
}

fn examples(d: &mut Data) {
    event(d, SAVINGS, Flow::Withdrawal, 20_000, When::Once((2028, 5)));
    event(d, BROKERAGE, Flow::Deposit, 500, When::From((2029, 1)));
    event(d, SAVINGS, Flow::Withdrawal, 4_000, When::Between { first: (2031, 7), last: (2031, 12) });
}

fn outlook(d: &Data, years: u32) -> Outlook {
    d.life_events_outlook(&d.scenarios[0], years).unwrap()
}

fn base(d: &Data, years: u32) -> Projection {
    d.project(&d.scenarios[0], years).unwrap()
}

fn standing(d: &Data, id: LifeEventId, years: u32) -> Standing {
    d.life_event_standing(d.life_event(id).unwrap(), years).unwrap()
}

/// Each account that runs short: since when, and where it is furthest in future amounts.
fn shorts(o: &Outlook) -> Vec<(AccountId, u32, Depth)> {
    o.strains.iter().filter_map(|x| match *x { Strain::Short { account, from, furthest, .. } => Some((account, from, furthest)), Strain::Cleared { .. } => None }).collect()
}

fn worth(p: &Projection, month: u32) -> Money {
    p.at_month(month).net_worth
}

#[test]
fn the_issues_example_without_growth_is_plain_sums() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 60_000, 0, 0), (BROKERAGE, AccountCategory::Investment, 10_000, 0, 0)]);
    examples(&mut d);
    let o = outlook(&d, 10);
    // (month, savings and brokerage together)
    for (month, expected) in [
        (0, 70_000), (17, 70_000), (18, 50_000), (25, 50_000), (26, 50_500), (27, 51_000),
        (55, 65_000), (56, 61_500), (57, 58_000), (61, 44_000), (62, 44_500), (120, 73_500),
    ] {
        assert_eq!(worth(&o.projection, month), units(expected), "month {month}");
    }
    assert_eq!(o.projection.account(account(&d, SAVINGS)).unwrap().end, units(60_000 - 20_000 - 6 * 4_000));
    assert_eq!(o.projection.account(account(&d, BROKERAGE)).unwrap().end, units(10_000 + 95 * 500));
    assert!(o.strains.is_empty());
}

#[test]
fn the_issues_example_with_growth_and_monthly_amounts_to_the_cent() {
    // Savings 50,000 at 3% with 300 a month, Brokerage 20,000 at 6% with 250: each month grows
    // the balance by a twelfth of the rate, then adds the monthly amount and the events.
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 50_000, 300, 300), (BROKERAGE, AccountCategory::Investment, 20_000, 600, 250)]);
    examples(&mut d);
    let (with, without) = (outlook(&d, 10).projection, base(&d, 10));
    for (month, expected, scenario) in [
        (17, 8_356_538, 8_356_538), (18, 6_438_978, 8_438_978), (25, 6_989_300, 9_024_563), (26, 7_119_097, 9_109_449),
        (55, 11_132_312, 11_711_884), (56, 10_879_701, 11_806_688), (61, 9_611_087, 12_286_015), (62, 9_756_255, 12_382_953),
        (120, 19_357_440, 18_674_787),
    ] {
        assert_eq!(worth(&with, month), Money::from_cents(expected), "with the events, month {month}");
        assert_eq!(worth(&without, month), Money::from_cents(scenario), "the scenario alone, month {month}");
    }
    // −20,000 × 1.0025^102 − 4,000 × Σ 1.0025^(64..59) + 500 × (1.005^95 − 1) ÷ 0.005
    assert_eq!(worth(&with, 120) - worth(&without, 120), Money::from_cents(682_653));
}

#[test]
fn a_debt_takes_extra_payments_and_more_borrowing() {
    // 10,000 at 6% with 200 a month; 3,000 more paid in month 12, 1,500 borrowed in month 50.
    let mut d = book(&[("Loan", AccountCategory::Loan, 10_000, 600, 200)]);
    event(&mut d, "Loan", Flow::Deposit, 3_000, When::Once((2027, 11)));
    let borrowed = event(&mut d, "Loan", Flow::Withdrawal, 1_500, When::Once((2031, 1)));
    let loan = account(&d, "Loan");
    let o = outlook(&d, 5);
    for (month, cents) in [(11, 830_813), (12, 514_967), (13, 497_541), (39, 12_593), (40, 0), (49, 0), (50, 150_000), (51, 130_750), (60, 0)] {
        assert_eq!(o.projection.at_month(month).liabilities, Money::from_cents(cents), "month {month}");
    }
    assert_eq!(o.strains, [Strain::Cleared { account: loan, from: 40, until: Some(50), again: Some(58), unused: Money::ZERO }]);
    assert_eq!(o.projection.account(loan).unwrap().payoff, None, "no payoff is claimed for a debt the events change");
    d.switch_life_event(borrowed, false);
    d.life_events.iter_mut().for_each(|e| e.on = false);
    assert_eq!(outlook(&d, 5).projection.account(loan).unwrap().payoff, Some(Payoff::InMonths(58)));
}

#[test]
fn what_is_paid_once_nothing_is_owed_does_nothing_and_is_counted() {
    let mut d = book(&[("Loan", AccountCategory::Loan, 1_000, 0, 100)]);
    event(&mut d, "Loan", Flow::Deposit, 250, When::From((2027, 1)));
    let loan = account(&d, "Loan");
    let o = outlook(&d, 1);
    // 900, then 550, then 200; in month 4 100 of the 200 is the scenario's own payment and 100
    // the event's, which leaves 150 of that one and eight whole ones unused.
    let owed: Vec<i64> = o.projection.points.iter().map(|t| t.liabilities.cents() / 100).collect();
    assert_eq!(owed, [1_000, 900, 550, 200, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(o.strains, [Strain::Cleared { account: loan, from: 4, until: None, again: None, unused: units(150 + 8 * 250) }]);

    // A card in credit keeps its credit, and borrowing uses it up first.
    let mut d = book(&[("Card", AccountCategory::CreditCard, -120, 2_200, 50)]);
    event(&mut d, "Card", Flow::Withdrawal, 100, When::Once((2026, 12)));
    event(&mut d, "Card", Flow::Withdrawal, 100, When::Once((2027, 1)));
    let owed: Vec<i64> = outlook(&d, 1).projection.points.iter().take(4).map(|t| t.liabilities.cents()).collect();
    assert_eq!(owed, [-12_000, -2_000, 8_000, 3_147], "80 owed, then 1.47 interest and 50 paid off");
}

fn cents(points: &[crate::model::Totals], of: fn(&crate::model::Totals) -> Money) -> Vec<i64> {
    points.iter().map(|t| of(t).cents()).collect()
}

#[test]
fn a_debt_cleared_early_and_borrowed_on_again_to_the_cent() {
    // 5,000 at 9% with 150 a month, 400 more from month 3 on, and 1,400 borrowed in month 18, when
    // that month's 400 comes off it at once. Each month adds a twelfth of 9% and takes the payments.
    let mut d = book(&[("Loan", AccountCategory::Loan, 5_000, 900, 150)]);
    event(&mut d, "Loan", Flow::Deposit, 400, When::From((2027, 2)));
    event(&mut d, "Loan", Flow::Withdrawal, 1_400, When::Once((2028, 5)));
    let loan = account(&d, "Loan");
    let o = outlook(&d, 2);
    assert_eq!(cents(&o.projection.points, |t| t.liabilities), [
        500_000, 488_750, 477_416, 425_996, 374_191, 321_998, 269_413, 216_433, 163_056, 109_279, 55_099, 512,
        0, 0, 0, 0, 0, 0, 100_000, 45_750, 0, 0, 0, 0, 0,
    ]);
    // 5.16 is left in month 12, which the scenario's own 150 covers: none of that month's 400 is
    // needed, nor of the five after it, 89.07 of month 20's, nor of the four after that.
    assert_eq!(o.strains, [Strain::Cleared { account: loan, from: 12, until: Some(18), again: Some(20), unused: Money::from_cents(408_907) }]);
}

#[test]
fn a_debt_the_scenario_clears_first_says_when_that_was() {
    let mut d = book(&[("Loan", AccountCategory::Loan, 300, 0, 100), ("Card", AccountCategory::CreditCard, 0, 0, 0)]);
    event(&mut d, "Loan", Flow::Deposit, 50, When::Once((2027, 7)));
    event(&mut d, "Card", Flow::Deposit, 50, When::Once((2027, 7)));
    assert_eq!(outlook(&d, 1).strains, [
        Strain::Cleared { account: account(&d, "Loan"), from: 3, until: None, again: None, unused: units(50) },
        Strain::Cleared { account: account(&d, "Card"), from: 0, until: None, again: None, unused: units(50) },
    ]);
}

#[test]
fn an_overdrawn_account_recovers_and_grows_again() {
    // 2,000 at 6% with 100 a month; 1,500 out in months 2 to 4, and 6,000 in in month 9.
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 2_000, 600, 100)]);
    event(&mut d, SAVINGS, Flow::Withdrawal, 1_500, When::Between { first: (2027, 1), last: (2027, 3) });
    event(&mut d, SAVINGS, Flow::Deposit, 6_000, When::Once((2027, 8)));
    let o = outlook(&d, 1);
    assert_eq!(cents(&o.projection.points, |t| t.assets), [
        200_000, 211_000, 72_055, -67_585, -207_585, -197_585, -187_585, -177_585, -167_585, 442_415, 454_627, 466_900, 479_235,
    ]);
    assert_eq!(shorts(&o), [(account(&d, SAVINGS), 3, Depth { at: 4, below: Money::from_cents(207_585) })]);
}

#[test]
fn todays_money_has_a_furthest_month_of_its_own() {
    // 30,000 with 50 a month going out; 90,000 withdrawn in month 18 leaves 60,900 missing, and
    // 66,000 by month 120. At 3% a year that is 58,258.79 and then 49,110.20 in today's money.
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 30_000, 0, -50)]);
    event(&mut d, SAVINGS, Flow::Withdrawal, 90_000, When::Once((2028, 5)));
    assert_eq!(outlook(&d, 10).strains, [Strain::Short {
        account: account(&d, SAVINGS), from: 18,
        furthest: Depth { at: 120, below: units(66_000) },
        furthest_today: Depth { at: 18, below: Money::from_cents(5_825_879) },
    }]);
}

#[test]
fn an_event_under_way_at_the_snapshot_counts_from_the_next_month() {
    // 10,000 at 3.6% with 50 a month; 200 out each month from September 2026 through February 2027.
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 10_000, 360, 50)]);
    event(&mut d, SAVINGS, Flow::Withdrawal, 200, When::Between { first: (2026, 9), last: (2027, 2) });
    assert_eq!(cents(&outlook(&d, 1).projection.points, |t| t.assets)[..5], [1_000_000, 988_000, 975_964, 963_892, 971_784]);
}

#[test]
fn a_withdrawal_counts_in_full_and_says_the_account_runs_short() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 1_000, 1_200, 0)]);
    event(&mut d, SAVINGS, Flow::Withdrawal, 600, When::Between { first: (2026, 12), last: (2027, 3) });
    event(&mut d, SAVINGS, Flow::Deposit, 5_000, When::Once((2027, 6)));
    let o = outlook(&d, 1);
    // 1,000 × 1.01 − 600 = 410; × 1.01 − 600 = −185.90; then nothing grows below zero.
    let held: Vec<i64> = o.projection.points.iter().map(|t| t.assets.cents()).collect();
    assert_eq!(held[..8], [100_000, 41_000, -18_590, -78_590, -138_590, -138_590, -138_590, 361_410]);
    assert_eq!(shorts(&o), [(account(&d, SAVINGS), 2, Depth { at: 4, below: Money::from_cents(138_590) })]);

    // Exactly everything is not short, and an account that began overdrawn isn't put down to a deposit.
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 600, 0, 0), ("Checking", AccountCategory::Cash, -25, 0, 0)]);
    event(&mut d, SAVINGS, Flow::Withdrawal, 600, When::Once((2027, 1)));
    event(&mut d, "Checking", Flow::Deposit, 10, When::Once((2027, 1)));
    assert!(outlook(&d, 1).strains.is_empty());
    event(&mut d, "Checking", Flow::Withdrawal, 100, When::Once((2027, 3)));
    assert_eq!(shorts(&outlook(&d, 1)), [(account(&d, "Checking"), 4, Depth { at: 4, below: units(115) })]);
}

#[test]
fn months_in_the_balances_already_and_past_the_horizon_dont_count() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 10_000, 0, 0)]);
    let now = event(&mut d, SAVINGS, Flow::Withdrawal, 1, When::Once((2026, 11)));
    let past = event(&mut d, SAVINGS, Flow::Withdrawal, 2, When::Between { first: (2025, 1), last: (2026, 6) });
    let next = event(&mut d, SAVINGS, Flow::Withdrawal, 4, When::Once((2026, 12)));
    let under_way = event(&mut d, SAVINGS, Flow::Withdrawal, 8, When::Between { first: (2026, 10), last: (2027, 1) });
    let since = event(&mut d, SAVINGS, Flow::Deposit, 16, When::From((2020, 1)));
    let last = event(&mut d, SAVINGS, Flow::Withdrawal, 32, When::Once((2027, 11)));
    let after = event(&mut d, SAVINGS, Flow::Withdrawal, 64, When::Once((2027, 12)));
    let across = event(&mut d, SAVINGS, Flow::Withdrawal, 128, When::Between { first: (2027, 11), last: (2028, 1) });
    for (id, expected) in [
        (now, Standing::Before),
        (past, Standing::Before),
        (next, Standing::Counts { from: 1, to: 1, started: false, cut: false }),
        (under_way, Standing::Counts { from: 1, to: 2, started: true, cut: false }),
        (since, Standing::Counts { from: 1, to: 12, started: true, cut: false }),
        (last, Standing::Counts { from: 12, to: 12, started: false, cut: false }),
        (after, Standing::After),
        (across, Standing::Counts { from: 12, to: 12, started: false, cut: true }),
    ] {
        assert_eq!(standing(&d, id, 1), expected);
    }
    let p = outlook(&d, 1).projection;
    assert_eq!(worth(&p, 1), units(10_000 - 4 - 8 + 16));
    assert_eq!(worth(&p, 2), units(10_000 - 4 - 2 * 8 + 2 * 16));
    assert_eq!(worth(&p, 12), units(10_000 - 4 - 2 * 8 + 12 * 16 - 32 - 128));
    assert!(standing(&d, after, 2).counts(), "a longer horizon takes it in");

    // A newer snapshot has May's purchase in it: the event stays in the list and stops counting.
    let savings = account(&d, SAVINGS);
    d.upsert_snapshot(Date::new(2026, 12, 31).unwrap(), "", vec![Balance { account: savings, amount: units(9_000), by: Default::default() }]);
    assert_eq!(standing(&d, next, 1), Standing::Before);
    assert!(d.life_event(next).is_some());
}

#[test]
fn an_account_that_cant_take_an_event_says_so_and_keeps_it() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 10_000, 0, 0), (BROKERAGE, AccountCategory::Investment, 5_000, 0, 0)]);
    let id = event(&mut d, SAVINGS, Flow::Withdrawal, 100, When::Once((2027, 1)));
    let savings = account(&d, SAVINGS);
    assert_eq!(d.life_events_using(savings), 1);

    // An account with balances is archived rather than deleted, and held flat.
    assert!(d.delete_account(savings));
    assert_eq!(standing(&d, id, 1), Standing::Archived);
    assert_eq!(outlook(&d, 1).projection, base(&d, 1));
    d.set_archived(savings, false);
    assert!(standing(&d, id, 1).counts(), "and counts again once restored");

    // One added since the snapshot starts empty, as its assumptions do.
    let fresh = d.add_account("Car fund", AccountCategory::Cash);
    let on_fresh = event(&mut d, "Car fund", Flow::Withdrawal, 300, When::Once((2027, 2)));
    d.switch_life_event(id, false);
    assert_eq!(shorts(&outlook(&d, 1)), [(fresh, 3, Depth { at: 3, below: units(300) })]);

    // Deleted for good: the event stays, counts for nothing, and no new account takes its place.
    assert!(!d.delete_account(fresh));
    assert_eq!(standing(&d, on_fresh, 1), Standing::Deleted);
    assert_eq!(outlook(&d, 1).projection, base(&d, 1));
    d.next_id = 1;
    d.normalize();
    assert_ne!(d.add_account("Another", AccountCategory::Cash), fresh);
    assert_eq!(standing(&d, on_fresh, 1), Standing::Deleted);
}

/// Numbers that look random and are the same every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

fn random_book(dice: &mut Dice) -> Data {
    let mut d = Data::new_file();
    let mut balances = Vec::new();
    for i in 0..=dice.roll(5) {
        let category = AccountCategory::ALL[dice.roll(AccountCategory::ALL.len() as u64) as usize];
        let account = d.add_account(&format!("Account {i}"), category);
        if dice.roll(6) > 0 {
            balances.push(Balance { account, amount: Money::from_cents(dice.roll(30_000_000) as i64 - 1_000_000), by: Default::default() });
        }
        for sc in &mut d.scenarios {
            if dice.roll(3) > 0 {
                sc.set_assumption(Assumption { account, annual_rate_bp: dice.roll(4_000) as i32 - 1_000, monthly: Money::from_cents(dice.roll(300_000) as i64) });
            }
        }
    }
    d.upsert_snapshot(Date::new(2026, 11, 1 + dice.roll(30) as u32).unwrap(), "", balances);
    for _ in 0..dice.roll(12) {
        let on = d.accounts[dice.roll(d.accounts.len() as u64) as usize].id;
        let month = |dice: &mut Dice| (2026 + dice.roll(14) as i32, 1 + dice.roll(12) as u32);
        let (a, b) = (month(dice), month(dice));
        let when = match dice.roll(3) {
            0 => When::Once(a),
            1 => When::From(a),
            _ => When::Between { first: a.min(b), last: a.max(b) },
        };
        let flow = if dice.roll(2) == 0 { Flow::Deposit } else { Flow::Withdrawal };
        d.add_life_event(&EventInput { name: "Event".into(), account: Some(on), flow, amount: Some(Money::from_cents(1 + dice.roll(5_000_000) as i64)), when });
    }
    if dice.roll(4) == 0 && let Some(id) = d.accounts.first().map(|a| a.id) {
        d.delete_account(id);
    }
    d
}

#[test]
fn with_every_event_off_the_scenario_is_untouched_at_every_month() {
    let mut dice = Dice(22);
    for round in 0..150 {
        let mut d = random_book(&mut dice);
        let years = 1 + dice.roll(40) as u32;
        let scenarios: Vec<Projection> = d.project_all(years);
        for (i, sc) in d.scenarios.iter().enumerate() {
            // The events that are on never reach what the other views show.
            assert_eq!(d.project(sc, years).unwrap(), scenarios[i], "round {round}");
        }
        d.life_events.iter_mut().for_each(|e| e.on = false);
        for (sc, alone) in d.scenarios.iter().zip(&scenarios) {
            let o = d.life_events_outlook(sc, years).unwrap();
            assert_eq!(o.projection, *alone, "round {round}, {} events, {years} years", d.life_events.len());
            assert!(o.strains.is_empty());
        }
    }
}

#[test]
fn the_order_of_events_changes_nothing() {
    let mut dice = Dice(23);
    for round in 0..80 {
        let mut d = random_book(&mut dice);
        let years = 1 + dice.roll(20) as u32;
        let sc = d.scenarios[round % 3].clone();
        let before = d.life_events_outlook(&sc, years).unwrap();
        for i in (1..d.life_events.len()).rev() {
            let j = dice.roll(i as u64 + 1) as usize;
            d.life_events.swap(i, j);
        }
        assert_eq!(d.life_events_outlook(&sc, years).unwrap(), before, "round {round}");
    }
}

#[test]
fn a_projection_in_todays_money_converts_the_result_and_not_the_events() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 10_000, 0, 0)]);
    event(&mut d, SAVINGS, Flow::Deposit, 2_060, When::Once((2027, 11)));
    // 12,060 a year on at 3% is 11,708.74 today; the deposit itself stays 2,060.
    let real = outlook(&d, 1).projection.in_todays_money(300);
    assert_eq!(real.end().net_worth, Money::from_cents(1_170_874));
    assert_eq!(base(&d, 1).in_todays_money(300).end().net_worth, Money::from_cents(970_874));
}

#[test]
fn events_are_listed_by_month_and_then_as_entered() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 10_000, 0, 0)]);
    let later = event(&mut d, SAVINGS, Flow::Deposit, 1, When::From((2030, 1)));
    let first = event(&mut d, SAVINGS, Flow::Deposit, 2, When::Once((2028, 5)));
    let same_month = event(&mut d, SAVINGS, Flow::Deposit, 3, When::Between { first: (2028, 5), last: (2029, 1) });
    d.switch_life_event(first, false);
    let ids: Vec<LifeEventId> = d.life_events_in_order().iter().map(|e| e.id).collect();
    assert_eq!(ids, [first, same_month, later], "off or on, a number stays with its event");
}

#[test]
fn the_form_is_checked_field_by_field() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 10_000, 0, 0)]);
    let savings = account(&d, SAVINGS);
    let good = EventInput { name: " New roof ".into(), account: Some(savings), flow: Flow::Withdrawal, amount: Some(units(9_000)), when: When::Once((2026, 12)) };
    assert_eq!(d.check_life_event(&good, None), EventErrors::default());
    let bad = EventInput { name: "  ".into(), account: None, amount: Some(Money::ZERO), when: When::Between { first: (2026, 11), last: (2026, 10) }, ..good.clone() };
    let e = d.check_life_event(&bad, None);
    assert_eq!(e.name.as_deref(), Some("Enter a name for the event."));
    assert_eq!(e.account.as_deref(), Some("Choose an account."));
    assert_eq!(e.amount.as_deref(), Some("Enter a positive amount."));
    assert_eq!(e.first.as_deref(), Some("Choose a month from Dec 2026 through Nov 2066."), "the snapshot's own month is in the balances");
    assert_eq!(e.last.as_deref(), Some("Choose the first month or a later one."));
    let far = EventInput { name: "x".repeat(41), amount: None, when: When::Between { first: (2066, 11), last: (2066, 12) }, ..good.clone() };
    let e = d.check_life_event(&far, None);
    assert_eq!((e.name.as_deref(), e.amount.as_deref(), e.first, e.last.is_some()), (Some("Use at most 40 characters."), Some("Enter an amount."), None, true));

    // A past month and an archived account it already had don't stop a rename.
    let id = d.add_life_event(&good).unwrap();
    assert_eq!(d.life_event(id).unwrap().name, "New roof");
    d.upsert_snapshot(Date::new(2027, 3, 1).unwrap(), "", vec![Balance { account: savings, amount: units(1), by: Default::default() }]);
    d.set_archived(savings, true);
    let renamed = EventInput { name: "Roof".into(), ..good.clone() };
    assert_eq!(d.check_life_event(&renamed, Some(id)), EventErrors::default());
    let e = d.check_life_event(&renamed, None);
    assert!(e.account.is_some() && e.first.is_some(), "a new event can have neither");
    d.switch_life_event(id, false);
    d.update_life_event(id, &renamed);
    assert_eq!((d.life_event(id).unwrap().name.as_str(), d.life_event(id).unwrap().on), ("Roof", false));
    d.delete_life_event(id);
    assert!(d.life_events.is_empty());
}

#[test]
fn a_file_says_events_plainly_and_nothing_without_any() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 60_000, 0, 0), (BROKERAGE, AccountCategory::Investment, 10_000, 0, 0)]);
    assert!(serde_json::to_value(&d).unwrap().get("life_events").is_none());
    examples(&mut d);
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(json["level"], 3);
    assert_eq!(json["life_events"][0]["when"], serde_json::json!({ "once": [2028, 5] }));
    assert_eq!(json["life_events"][1]["when"], serde_json::json!({ "from": [2029, 1] }));
    assert_eq!(json["life_events"][2]["when"], serde_json::json!({ "between": { "first": [2031, 7], "last": [2031, 12] } }));
    assert_eq!((&json["life_events"][0]["flow"], &json["life_events"][0]["amount"]), (&"withdrawal".into(), &2_000_000.into()));
    assert_eq!(serde_json::from_value::<Data>(json).unwrap(), d);
}

#[test]
fn a_hand_edited_event_that_makes_no_sense_counts_for_nothing_and_stays() {
    let mut d = book(&[(SAVINGS, AccountCategory::Cash, 60_000, 0, 0)]);
    let id = event(&mut d, SAVINGS, Flow::Deposit, 5, When::Once((2027, 1)));
    let savings = account(&d, SAVINGS);
    for (amount, when) in [
        (units(5), When::Once((2027, 13))),
        (units(5), When::Between { first: (2028, 1), last: (2027, 1) }),
        (units(5), When::Between { first: (2028, 1), last: (2028, 0) }),
        (units(-5), When::Once((2027, 1))),
        (Money::ZERO, When::Once((2027, 1))),
    ] {
        let e = d.life_events.iter_mut().find(|e| e.id == id).unwrap();
        (e.amount, e.when) = (amount, when);
        d.normalize();
        assert_eq!(standing(&d, id, 40), Standing::Unusable);
        let input = EventInput { name: "Event".into(), account: Some(savings), flow: Flow::Deposit, amount: Some(amount), when };
        assert_ne!(d.check_life_event(&input, Some(id)), EventErrors::default(), "the form asks for what is wrong");
        assert_eq!(outlook(&d, 40).projection, base(&d, 40));
    }
    // A missing switch reads as on; years far away and amounts at the limit are only large.
    let mut json = serde_json::to_value(&d).unwrap();
    json["life_events"][0].as_object_mut().unwrap().remove("on");
    json["life_events"][0]["amount"] = crate::model::MAX_CENTS.into();
    json["life_events"][0]["when"] = serde_json::json!({ "between": { "first": [-9999, 1], "last": [9999, 12] } });
    let d: Data = serde_json::from_value(json).unwrap();
    assert!(d.life_events[0].on);
    assert_eq!(worth(&outlook(&d, 40).projection, 480), Money::from_cents(crate::model::MAX_CENTS));
}

#[test]
fn the_designed_household_matches_the_mockup() {
    // The mockup's own figures: $1,555,932 in ten years, $4,369 more than Expected, and the
    // first $1 million in Sep 2032, three months later.
    let d = crate::model::household::with_life_events(demo::data());
    let expected = d.expected_scenario().unwrap();
    let (with, without) = (d.life_events_outlook(expected, 10).unwrap().projection, d.project(expected, 10).unwrap());
    let first = |p: &Projection| p.points.iter().position(|t| t.net_worth >= units(1_000_000));
    assert_eq!(with.end().net_worth.cents() / 100, 1_555_932);
    assert_eq!((with.end().net_worth - without.end().net_worth).cents() / 100, 4_369);
    assert_eq!((first(&with), first(&without)), (Some(70), Some(67)));
}
