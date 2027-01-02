//! Made-up households with a known truth: how often ordinary spending is listed, and how many
//! planted bills are found. The rates are in `docs/choices/unusual-purchases.md`; run with
//! `--nocapture` to see them.

use super::*;
use crate::model::expenses::BillInput;

const BOOKS: u64 = 60;

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

/// Splitmix64: the same books every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn unit(&mut self) -> f64 {
        self.below(1 << 52) as f64 / (1u64 << 52) as f64
    }
}

struct Household {
    data: Data,
    random: Random,
}

impl Household {
    fn add(&mut self, category: &str, payee: &str, date: Date, units: f64) -> BillId {
        let category = self.data.categories.iter().find(|c| c.name == category).unwrap().id;
        let amount = Money::from_cents((units * 100.0).round().max(1.0) as i64);
        self.data.add_bill(BillInput { date, category, amount, payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() })
    }

    /// About `middle`, by a factor of up to e^(±2.5 `spread`): most shops' amounts.
    fn about(&mut self, middle: f64, spread: f64) -> f64 {
        let bell = (0..12).map(|_| self.random.unit()).sum::<f64>() - 6.0;
        middle * (bell.clamp(-2.5, 2.5) * spread).exp()
    }

    /// Three years: groceries, fuel, a department store, restaurants seen once, coffee, utilities
    /// with winter heating, subscriptions that rise, yearly insurance, doctors and trips.
    fn new(seed: u64) -> Household {
        let mut h = Household { data: Data::new_file(), random: Random(seed) };
        h.data.add_category("Travel", false);
        h.data.add_category("Dining", false);
        let scale = h.about(1.0, 0.3);
        let mut plan = 12.0;
        for month in 0..36 {
            let first = on(2024, 1, 1).add_months(month);
            let winter = ((f64::from(first.month()) - 1.0) / 12.0 * std::f64::consts::TAU).cos().max(0.0);
            for week in 0..4 {
                let day = |h: &mut Household| first.add_days(week * 7 + h.random.below(7) as i64);
                let (a, b, c) = (day(&mut h), day(&mut h), day(&mut h));
                let (x, y) = (h.about(95.0 * scale, 0.35), h.about(48.0, 0.18));
                h.add("Groceries", "Fresh Market", a, x);
                h.add("Transport", "Shell", b, y);
                let meal = h.about(38.0 * scale, 0.45);
                let place = h.random.below(400);
                h.add("Dining", &format!("Kitchen {place}"), c, meal);
                for _ in 0..h.random.below(4) {
                    let (when, price) = (day(&mut h), [4.25, 4.75, 5.5][h.random.below(3) as usize]);
                    h.add("Dining", "Bean Bar", when, price);
                }
            }
            for _ in 0..h.random.below(3) {
                let (when, x) = (first.add_days(h.random.below(28) as i64), h.about(70.0 * scale, 0.8));
                h.add("Other", "Harper & Lane", when, x);
            }
            let (power, heat, water) = (h.about(105.0, 0.14), h.about(35.0 + 140.0 * winter, 0.12), h.about(48.0, 0.1));
            h.add("Electricity", "City Power", first.add_days(11), power);
            h.add("Gas", "Northern Gas", first.add_days(15), heat);
            h.add("Water", "Municipal Water", first.add_days(20), water);
            if h.random.below(14) == 0 { plan += 3.0; }
            h.add("Subscriptions", "StreamFlix", first.add_days(13), plan + 0.99);
            h.add("Health", "Peak Fitness", first, 45.0);
            h.add("Insurance", "Homestead Mutual", first.add_days(4), 128.0);
            if first.month() == 6 {
                let fee = 620.0 + 15.0 * f64::from(month / 12);
                h.add("Insurance", "Roadway Insurance", first.add_days(8), fee);
                let trip = [h.about(420.0, 0.5), h.about(160.0, 0.5), h.about(60.0, 0.6), h.about(25.0, 0.6)];
                for (i, x) in trip.into_iter().enumerate() {
                    h.add("Travel", ["Blue Air", "Harbor Hotel", "City Cabs", "Museum"][i], first.add_days(10 + i as i64), x);
                }
            }
            if h.random.below(5) == 0 {
                let x = h.about(60.0, 0.7);
                let n = h.random.below(6);
                h.add("Health", &format!("Clinic {n}"), first.add_days(17), x);
            }
        }
        h
    }

    fn listed(&self, year: i32) -> Vec<Finding> {
        self.data.unusual_review(Period::year(year)).to_review
    }
}

/// How many of `BOOKS` have the bill `plant` adds listed, and whether as a duplicate.
fn found(plant: impl Fn(&mut Household, Date) -> BillId) -> f64 {
    let hits = (0..BOOKS).filter(|seed| {
        let mut h = Household::new(*seed);
        let month = on(2026, 1 + (seed % 12) as u32, 1);
        let bill = plant(&mut h, month);
        h.data.unusual_review(Period { from: month, to: month.last_of_month() }).to_review.iter().any(|f| f.bills.contains(&bill))
    });
    hits.count() as f64 / BOOKS as f64
}

#[test]
fn ordinary_spending_lists_few_and_planted_bills_are_found() {
    // The first year has no winter before it to compare its heating with.
    let [_, _, a_year] = [2024, 2025, 2026].map(|year| {
        let mut reasons: std::collections::BTreeMap<String, usize> = Default::default();
        let (mut listed, mut bills) = (0, 0);
        for seed in 0..BOOKS {
            let h = Household::new(seed);
            bills += h.data.bills.iter().filter(|b| b.date.year() == year).count();
            for f in h.listed(year) {
                listed += 1;
                let payee = h.data.bill(f.bill()).unwrap().payee.split_whitespace().next().unwrap_or_default().to_owned();
                *reasons.entry(format!("{payee} {:?}", f.reason)).or_default() += 1;
            }
        }
        let rate = listed as f64 / BOOKS as f64;
        println!("listed in {year}: {rate:.2} of {} bills; {reasons:?}", bills / BOOKS as usize);
        rate
    });

    let power = |times: f64| found(move |h, m| h.add("Electricity", "City Power", m.add_days(12), 105.0 * times));
    let groceries = |times: f64| found(move |h, m| h.add("Groceries", "Fresh Market", m.add_days(12), 95.0 * times));
    let clinic = found(|h, m| h.add("Health", "New Dentist", m.add_days(12), 1_450.0));
    let again = |payee: &'static str, days: i64| found(move |h, m| {
        let b = h.data.bills.iter().filter(|b| b.payee == payee && b.date >= m.add_days(6)).min_by_key(|b| b.date).unwrap().clone();
        let name = h.data.category(b.category).unwrap().name.clone();
        let to = b.date.add_days(days).min(m.last_of_month());
        h.add(&name, payee, to, b.amount.to_units_f64())
    });
    let rates = [
        ("electricity x2", power(2.0), 0.8), ("electricity x2.5", power(2.5), 0.95), ("electricity x3.7", power(3.7), 1.0),
        ("groceries x3", groceries(3.0), 0.3), ("groceries x4", groceries(4.0), 0.5), ("groceries x6", groceries(6.0), 0.9),
        ("a large first visit", clinic, 0.8),
        ("groceries twice in a day", again("Fresh Market", 0), 0.95), ("a plan twice in a day", again("StreamFlix", 0), 0.9),
        ("groceries twice in 2 days", again("Fresh Market", 2), 0.9), ("fuel twice in 2 days", again("Shell", 2), 0.8),
    ];
    for (what, rate, least) in rates {
        println!("{what}: {rate:.2}");
        assert!(rate >= least, "{what}: {rate:.2} found");
    }
    assert!(a_year <= 1.0, "{a_year:.2} ordinary bills a year listed");
}
