//! A realistic, deterministic sample document for scenes and tests. Never saved: `App` built
//! for a scene has no store.
//!
//! "Today" in the demo is [`today`] (2026-11-20): eighteen monthly snapshots from June 2025 to
//! November 2026, bills from December 2024 to today across every default category with seasonal
//! utilities, and the three default scenarios with assumptions for every active account.

use super::{
    AccountCategory as C, AccountId, Assumption, Balance, Bill, BillId, CategoryId, Data, Date, Money, ScenarioPreset,
};

/// The demo's "today". Scenes set `App::today` to this.
pub fn today() -> Date {
    Date::new(2026, 11, 20).unwrap_or_else(Date::today)
}

/// Deterministic xorshift, so every run builds the same document.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[lo, hi)`.
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn money(units: f64) -> Money {
    Money::from_units_f64(units)
}

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(today)
}

/// The sample document.
pub fn data() -> Data {
    let mut d = Data::new_file();
    d.settings.icon = super::BookIcon::House;
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let accounts = add_accounts(&mut d);
    add_snapshots(&mut d, &accounts, &mut rng);
    add_bills(&mut d, &mut rng);
    add_assumptions(&mut d, &accounts);
    d
}

/// The demo's accounts by role.
struct Accounts {
    checking: AccountId,
    savings: AccountId,
    old_savings: AccountId,
    brokerage: AccountId,
    k401: AccountId,
    roth: AccountId,
    home: AccountId,
    car: AccountId,
    mortgage: AccountId,
    auto_loan: AccountId,
    card: AccountId,
    student: AccountId,
}

fn add_accounts(d: &mut Data) -> Accounts {
    let a = Accounts {
        checking: d.add_account("Everyday Checking", C::Cash),
        savings: d.add_account("High-Yield Savings", C::Cash),
        old_savings: d.add_account("Credit Union Savings", C::Cash),
        brokerage: d.add_account("Brokerage", C::Investment),
        k401: d.add_account("401(k)", C::Retirement),
        roth: d.add_account("Roth IRA", C::Retirement),
        home: d.add_account("Home", C::Property),
        car: d.add_account("Subaru Outback", C::Vehicle),
        mortgage: d.add_account("Mortgage", C::Mortgage),
        auto_loan: d.add_account("Auto Loan", C::Loan),
        card: d.add_account("Visa Signature", C::CreditCard),
        student: d.add_account("Student Loan", C::Loan),
    };
    // Closed in December 2025 and moved into the high-yield account: archived, history kept.
    if let Some(acc) = d.accounts.iter_mut().find(|x| x.id == a.old_savings) {
        acc.archived = true;
    }
    a
}

/// Monthly snapshots on the 1st, June 2025 to November 2026.
fn add_snapshots(d: &mut Data, a: &Accounts, rng: &mut Rng) {
    let mut savings = 16_500.0;
    let mut old_savings = 9_200.0;
    let mut brokerage = 61_800.0;
    let mut k401 = 146_500.0;
    let mut roth = 40_700.0;
    let mut home = 515_000.0;
    let mut car = 31_400.0;
    let mut mortgage = 404_300.0;
    let mut auto_loan = 21_900.0;
    let mut student = 15_200.0;
    let first = date(2025, 6, 1);
    for i in 0..18 {
        let on = first.add_months(i);
        // One shared market move per month, so the investment accounts rise and fall together.
        let market = rng.range(-0.035, 0.045);
        let mut b = Vec::new();
        let mut put = |account: AccountId, units: f64| b.push(Balance { account, amount: money(units), by: Default::default() });
        put(a.checking, rng.range(3_100.0, 6_400.0));
        if i < 6 {
            put(a.old_savings, old_savings);
            old_savings *= 1.002;
        } else if i == 6 {
            savings += old_savings;
        }
        put(a.savings, savings);
        put(a.brokerage, brokerage);
        put(a.k401, k401);
        put(a.roth, roth);
        put(a.home, home);
        put(a.car, car);
        put(a.mortgage, mortgage);
        put(a.auto_loan, auto_loan);
        put(a.card, rng.range(700.0, 3_300.0));
        put(a.student, student);
        let note = match i {
            0 => "Started tracking",
            6 => "Closed the credit union account",
            12 => "Annual home appraisal",
            _ => "",
        };
        d.upsert_snapshot(on, note, b);

        savings = savings * (1.0 + 0.042 / 12.0) + 450.0;
        brokerage = brokerage * (1.0 + market + rng.range(-0.008, 0.008)) + 500.0;
        k401 = k401 * (1.0 + market * 0.85) + 1_650.0;
        roth = roth * (1.0 + market * 1.1) + 550.0;
        if i % 12 == 11 {
            home *= 1.034;
        }
        car *= 0.989;
        mortgage = (mortgage * (1.0 + 0.0625 / 12.0) - 2_640.0).max(0.0);
        auto_loan = (auto_loan * (1.0 + 0.059 / 12.0) - 520.0).max(0.0);
        student = (student * (1.0 + 0.045 / 12.0) - 310.0).max(0.0);
    }
}

/// Bills from December 2024 to [`today`].
fn add_bills(d: &mut Data, rng: &mut Rng) {
    let cat = |d: &Data, name: &str| d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_default();
    let ids: Vec<CategoryId> = [
        "Electricity", "Gas", "Water", "Internet", "Phone", "Trash", "Housing", "Insurance", "Groceries", "Transport",
        "Subscriptions", "Health", "Other",
    ]
    .iter()
    .map(|n| cat(d, n))
    .collect();
    let [elec, gas, water, internet, phone, trash, housing, insurance, groceries, transport, subs, health, other] =
        ids[..]
    else {
        return;
    };
    let end = today();
    let mut bills: Vec<(Date, CategoryId, f64, &str, &str)> = Vec::new();
    let mut month = date(2024, 12, 1);
    while month <= end {
        let (y, m) = (month.year(), month.month());
        let on = |day: u32| date(y, m, day.min(month.last_of_month().day()));
        let summer = matches!(m, 6..=8);
        let winter = matches!(m, 12 | 1 | 2);
        let elec_base = if summer { 168.0 } else if winter { 122.0 } else { 88.0 };
        bills.push((on(12), elec, elec_base + rng.range(-12.0, 18.0), "City Power & Light", ""));
        let gas_base = match m {
            12 | 1 | 2 => 138.0,
            3 | 11 => 86.0,
            4 | 10 => 54.0,
            _ => 27.0,
        };
        bills.push((on(16), gas, gas_base + rng.range(-8.0, 12.0), "Northern Gas Co.", ""));
        let water_base = if summer { 78.0 } else { 52.0 };
        bills.push((on(21), water, water_base + rng.range(-5.0, 7.0), "Municipal Water", ""));
        bills.push((on(3), internet, if y >= 2026 { 84.99 } else { 79.99 }, "Fiberlink", ""));
        bills.push((on(8), phone, 65.0 + rng.range(0.0, 6.0), "Carrier Mobile", ""));
        if matches!(m, 1 | 4 | 7 | 10) {
            bills.push((on(5), trash, 96.0, "Waste Services", "Quarterly"));
        }
        bills.push((on(1), housing, 285.0, "Maple Ridge HOA", "HOA dues"));
        if m == 3 {
            bills.push((on(15), insurance, 1_842.0, "Homestead Mutual", "Home insurance, annual"));
        }
        if matches!(m, 1 | 7) {
            bills.push((on(10), insurance, 694.0, "Roadway Insurance", "Auto, 6 months"));
        }
        for week in 0..4 {
            let store = ["Fresh Market", "Costco", "Corner Grocer"][rng.below(3) as usize];
            bills.push((on(2 + week * 7 + rng.below(3) as u32), groceries, rng.range(92.0, 196.0), store, ""));
        }
        for fill in 0..(2 + rng.below(2) as u32) {
            bills.push((on(6 + fill * 9), transport, rng.range(42.0, 68.0), "Shell", "Fuel"));
        }
        bills.push((on(14), subs, 15.49, "StreamFlix", ""));
        bills.push((on(19), subs, 10.99, "Tunes", ""));
        bills.push((on(19), subs, 2.99, "Cloud Storage", ""));
        bills.push((on(1), health, 45.0, "Peak Fitness", "Gym"));
        if rng.below(3) == 0 {
            bills.push((on(11 + rng.below(10) as u32), health, rng.range(30.0, 240.0), "Riverside Clinic", "Copay"));
        }
        for _ in 0..rng.below(3) {
            let what = ["Hardware store", "Gift", "Haircut", "Dry cleaning"][rng.below(4) as usize];
            bills.push((on(1 + rng.below(27) as u32), other, rng.range(18.0, 260.0), what, ""));
        }
        month = month.add_months(1);
    }
    bills.retain(|b| b.0 <= end);
    bills.sort_by_key(|b| b.0);
    for (date, category, amount, payee, note) in bills {
        let id = BillId(d.new_id());
        d.bills.push(Bill { id, date, category, amount: money(amount), payee: payee.into(), note: note.into(), tags: Vec::new(), debt: None, splits: Vec::new(), files: Vec::new() });
    }
}

/// Explicit assumptions for every active account in each default scenario.
fn add_assumptions(d: &mut Data, a: &Accounts) {
    // (account, [conservative, expected, optimistic] rate in bp, monthly in units)
    let rows: [(AccountId, [i32; 3], [f64; 3]); 11] = [
        (a.checking, [0, 0, 0], [0.0, 0.0, 0.0]),
        (a.savings, [300, 400, 450], [300.0, 450.0, 600.0]),
        (a.brokerage, [400, 650, 850], [300.0, 500.0, 800.0]),
        (a.k401, [400, 650, 850], [1_650.0, 1_650.0, 1_900.0]),
        (a.roth, [400, 650, 850], [500.0, 550.0, 583.0]),
        (a.home, [150, 300, 450], [0.0, 0.0, 0.0]),
        (a.car, [-1500, -1200, -1000], [0.0, 0.0, 0.0]),
        (a.mortgage, [625, 625, 625], [2_640.0, 2_640.0, 2_900.0]),
        (a.auto_loan, [590, 590, 590], [520.0, 520.0, 700.0]),
        (a.card, [0, 0, 0], [0.0, 0.0, 0.0]),
        (a.student, [450, 450, 450], [310.0, 310.0, 450.0]),
    ];
    for s in &mut d.scenarios {
        let column = match s.preset {
            Some(ScenarioPreset::Conservative) => 0,
            Some(ScenarioPreset::Optimistic) => 2,
            _ => 1,
        };
        s.assumptions = rows
            .iter()
            .map(|(account, rate, monthly)| Assumption {
                account: *account,
                annual_rate_bp: rate[column],
                monthly: money(monthly[column]),
            })
            .collect();
    }
}


/// A document at the edges, for robustness tests and the `*-extreme` scenes: amounts at the
/// limit, a 60-character account name, a hundred accounts, an emoji scenario and payee, dates
/// from year 1 to 9999.
pub fn extreme() -> Data {
    let mut d = Data::new_file();
    let long = "A very long account name that goes on and on for sixty chars";
    let mut ids = vec![d.add_account(long, C::Investment)];
    for i in 0..99 {
        let category = if i % 4 == 0 { C::Loan } else { C::Cash };
        ids.push(d.add_account(&format!("Account {i:02}"), category));
    }
    let max = Money::from_cents(super::MAX_CENTS);
    for (on, scale) in [(date(1, 1, 1), 1), (date(2026, 10, 1), 2), (today(), 3)] {
        let balances = ids
            .iter()
            .enumerate()
            .map(|(i, id)| Balance { account: *id, amount: if i < 3 { max } else { Money::from_cents(12_345 * scale * i as i64) }, by: Default::default() })
            .collect();
        d.upsert_snapshot(on, "", balances);
    }
    let Some(cat) = d.categories.first().map(|c| c.id) else { return d };
    for (on, cents) in [(date(1, 1, 1), super::MAX_CENTS), (date(2026, 3, 4), super::MAX_CENTS), (date(2026, 3, 5), super::MAX_CENTS), (date(9999, 12, 31), -super::MAX_CENTS)] {
        d.add_bill(super::expenses::BillInput { date: on, category: cat, amount: Money::from_cents(cents), payee: "🧾 Ünïcödé payee".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    let sc = d.add_scenario("🏖️ Retire by the sea 🌴", Some(ScenarioPreset::Optimistic));
    for id in &ids[..5] {
        d.set_assumption(sc, Assumption { account: *id, annual_rate_bp: 5_000, monthly: max });
    }
    d
}

#[cfg(test)]
#[path = "demo_tests.rs"]
mod tests;
