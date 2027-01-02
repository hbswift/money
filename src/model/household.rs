//! The designed household (the design handoff's "exact Home scene"): the demo with what B1,
//! B2, B3 and B9 add. `demo::data()` stays as it was for the scenes and tests that rely on
//! it; this is the same book plus:
//!
//! - **72 loan bills**, one for each of three debts each month from Dec 2024 to Nov 2026,
//!   each saying which debt it pays: Cedar Mortgage $2,640.00 (Housing, the Mortgage) on the
//!   5th, Metro Auto Finance $520.00 (Transport, the Auto Loan) on the 10th, EdLoan Services
//!   $310.00 (Other, the Student Loan) on the 15th. 505 bills in all, each loan bill after the
//!   day's other bills, as the design's fixture orders them.
//! - **Seven reminders**: Municipal Water, Fiberlink and City Power & Light monthly, Waste
//!   Services every 3 months (each from its last bill), and one per loan from Dec 2024, every
//!   occurrence so far answered by its loan bill.
//! - **34 receipts** in 2026: Alex's paychecks every 14 days from Jan 2 (five $2,680.42,
//!   eighteen $2,842.81) and a $3,900 bonus on Mar 23; Sam's month-end deposits of $4,365.83.
//! - **Budget targets** for 2026: monthly Housing $3,000, Transport $670, Groceries $600,
//!   Electricity $120, Gas $80; yearly Insurance $3,200, Health $1,200.
//! - The couple's Pay (`demo_more::paid`, income tax from the tables), whose take-home per payday the income form
//!   offers.

use super::budgets::Cadence;
use super::expenses::Bill;
use super::reminders::{Reminder, Resolution};
use super::{AccountId, BillId, Data, Date, Money, ReceiptId, ReminderId, demo, demo_more};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(demo::today)
}

/// The three loans: payee, category, debt account, amount, day of the month.
const LOANS: [(&str, &str, &str, i64, u32); 3] = [
    ("Cedar Mortgage", "Housing", "Mortgage", 264_000, 5),
    ("Metro Auto Finance", "Transport", "Auto Loan", 52_000, 10),
    ("EdLoan Services", "Other", "Student Loan", 31_000, 15),
];

/// The 34 receipts: date, source, cents, note.
fn receipts() -> Vec<(Date, &'static str, i64, &'static str)> {
    let mut v = Vec::new();
    let mut day = on(2026, 1, 2);
    let mut n = 0;
    while n < 23 {
        v.push((day, "Alex", if n < 5 { 268_042 } else { 284_281 }, "Paycheck"));
        n += 1;
        day = day.add_days(14);
    }
    v.push((on(2026, 3, 23), "Alex", 390_000, "Bonus"));
    for m in 1..=10 {
        v.push((on(2026, m, 1).last_of_month(), "Sam", 436_583, "Monthly pay"));
    }
    // Entered in date order (the bonus on its day, Sam after Alex on a shared day).
    v.sort_by_key(|r| (r.0, r.1 == "Sam"));
    v
}

fn account(d: &Data, name: &str) -> Option<AccountId> {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

/// The designed household (see the module docs).
pub fn household() -> Data {
    let mut d = demo_more::paid();
    d.settings.icon = super::BookIcon::House;
    let cat = |d: &Data, n: &str| d.categories.iter().find(|c| c.name == n).map(|c| c.id).unwrap_or_default();
    // The loan bills, merged in after each day's own bills; every bill numbered again in that
    // order so entry order matches the fixture's.
    let mut loans: Vec<Bill> = Vec::new();
    let mut month = on(2024, 12, 1);
    while month <= on(2026, 11, 1) {
        for (payee, category, debt, cents, day) in LOANS {
            loans.push(Bill {
                id: BillId(0),
                date: on(month.year(), month.month(), day),
                category: cat(&d, category),
                amount: Money::from_cents(cents),
                payee: payee.into(),
                note: String::new(),
                tags: Vec::new(),
                debt: account(&d, debt), splits: Vec::new(), files: Vec::new()
            });
        }
        month = month.add_months(1);
    }
    let own = std::mem::take(&mut d.bills);
    let mut merged: Vec<Bill> = Vec::with_capacity(own.len() + loans.len());
    let mut loans = loans.into_iter().peekable();
    for b in own {
        while loans.peek().is_some_and(|l| l.date < b.date) {
            merged.extend(loans.next());
        }
        merged.push(b);
    }
    merged.extend(loans);
    for mut b in merged {
        b.id = BillId(d.new_id());
        d.bills.push(b);
    }
    // Reminders.
    let last_bill = |d: &Data, payee: &str| d.bills.iter().filter(|b| b.payee == payee && b.amount > Money::ZERO).max_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id))).map(|b| (b.id, b.category));
    for (payee, every, next) in [("Municipal Water", 1, on(2026, 11, 20)), ("Fiberlink", 1, on(2026, 12, 3)), ("City Power & Light", 1, on(2026, 12, 12)), ("Waste Services", 3, on(2027, 1, 5))] {
        let Some((seed, category)) = last_bill(&d, payee) else { continue };
        let id = ReminderId(d.new_id());
        d.reminders.push(Reminder { id, payee: payee.into(), category, debt: None, seed: Some(seed), every, anchor: next, paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() });
    }
    for (payee, category, debt, _, day) in LOANS {
        let debt = account(&d, debt);
        let paid: Vec<BillId> = d.bills.iter().filter(|b| b.payee == payee && b.debt == debt).map(|b| b.id).collect();
        let id = ReminderId(d.new_id());
        let resolved = paid.iter().enumerate().map(|(i, b)| Resolution { occurrence: i as u32, bill: Some(*b) }).collect();
        d.reminders.push(Reminder { id, payee: payee.into(), category: cat(&d, category), debt, seed: None, every: 1, anchor: on(2024, 12, day), paused: false, fill_amount: true, resolved, earlier: Vec::new() });
    }
    for (date, source, cents, note) in receipts() {
        let id = ReceiptId(d.new_id());
        d.receipts.push(super::income::Receipt { id, date, amount: Money::from_cents(cents), source: source.into(), note: note.into(), scheduled_origin: None });
    }
    let targets: Vec<(super::CategoryId, Option<(Money, Cadence)>)> = [
        ("Housing", 3_000, Cadence::Monthly),
        ("Transport", 670, Cadence::Monthly),
        ("Groceries", 600, Cadence::Monthly),
        ("Electricity", 120, Cadence::Monthly),
        ("Gas", 80, Cadence::Monthly),
        ("Insurance", 3_200, Cadence::Yearly),
        ("Health", 1_200, Cadence::Yearly),
    ]
    .iter()
    .map(|(n, units, c)| (cat(&d, n), Some((Money::from_cents(units * 100), *c))))
    .collect();
    d.set_targets(2026, &targets);
    d
}

/// The bill of `payee` dated `date`.
pub fn bill_on(d: &Data, payee: &str, date: Date) -> Option<BillId> {
    d.bills.iter().find(|b| b.payee == payee && b.date == date).map(|b| b.id)
}

/// Removes loan bills (by payee and date), and the reminder resolutions they answered (the
/// design's missing-payment variants: 501 is EdLoan on Nov 15, 2026).
pub fn without_bills(mut d: Data, which: &[(&str, Date)]) -> Data {
    for (payee, date) in which {
        if let Some(id) = bill_on(&d, payee, *date) {
            d.reopen_for_bill(id);
            d.bills.retain(|b| b.id != id);
        }
    }
    d
}

/// The household missing the Student Loan's November bill (windows 67, 69, 74, 76).
pub fn missing_student_loan() -> Data {
    without_bills(household(), &[("EdLoan Services", on(2026, 11, 15))])
}

/// The household missing all three November loan bills (window 68).
pub fn missing_november_loans() -> Data {
    without_bills(household(), &[("Cedar Mortgage", on(2026, 11, 5)), ("Metro Auto Finance", on(2026, 11, 10)), ("EdLoan Services", on(2026, 11, 15))])
}

/// The household with no bill or reminder saying it pays the Student Loan (windows 70, 71).
pub fn unlinked_student_loan() -> Data {
    let mut d = household();
    let student = account(&d, "Student Loan");
    for b in &mut d.bills {
        if b.debt == student {
            b.debt = None;
        }
    }
    for r in &mut d.reminders {
        if r.debt == student {
            r.debt = None;
        }
    }
    d
}

#[cfg(test)]
#[path = "household_tests.rs"]
mod tests;

/// What the owner entered between the Oct 1 and Nov 1, 2026 snapshots (B4, window 30):
/// every account but the three loans, whose payments come from their linked bills.
pub fn with_paid_in(mut d: Data) -> Data {
    let (Some(e), Some(l)) = (d.snapshot_on(on(2026, 10, 1)).map(|s| s.id), d.snapshot_on(on(2026, 11, 1)).map(|s| s.id)) else { return d };
    for (name, cents) in [("Everyday Checking", -310_903), ("High-Yield Savings", 45_000), ("Brokerage", 50_000), ("401(k)", 165_000), ("Roth IRA", 55_000), ("Home", 0), ("Subaru Outback", 0), ("Visa Signature", 77_216)] {
        if let Some(a) = account(&d, name) {
            d.set_paid_in(a, e, l, Some(Money::from_cents(cents)), None);
        }
    }
    d
}

/// Window 32: only Brokerage, the 401(k) and the Roth IRA entered.
pub fn partly_paid_in(mut d: Data) -> Data {
    d = with_paid_in(d);
    let keep: Vec<AccountId> = ["Brokerage", "401(k)", "Roth IRA"].iter().filter_map(|n| account(&d, n)).collect();
    d.paid_in.retain(|p| keep.contains(&p.account));
    d
}

/// The placed Home with holdings (`demo_more::held`) and Brokerage's costs (B4, window 34):
/// VTI $32,400, VXUS $15,600, AAPL $6,500, BND none.
pub fn held_costs() -> Data {
    let mut d = demo_more::held();
    for (ticker, cents) in [("VTI", 3_240_000), ("VXUS", 1_560_000), ("AAPL", 650_000)] {
        let brokerage = account(&d, "Brokerage");
        if let Some(h) = d.holdings.iter_mut().find(|h| h.ticker == ticker && Some(h.account) == brokerage) {
            h.cost = Some(Money::from_cents(cents));
        }
    }
    d
}

/// The household with B6's three goals: Emergency fund (High-Yield Savings, $40,000 by Mar
/// 2027), Retirement savings (401(k) and Roth IRA, $250,000 by Dec 2027) and Car repairs
/// (Everyday Checking, $3,000, no month).
pub fn with_goals(mut d: Data) -> Data {
    use super::goals::GoalInput;
    let id = |d: &Data, name: &str| d.accounts.iter().find(|a| a.name == name).map(|a| a.id);
    let goals = [
        ("Emergency fund", 4_000_000, Some((2027, 3)), vec!["High-Yield Savings"]),
        ("Retirement savings", 25_000_000, Some((2027, 12)), vec!["401(k)", "Roth IRA"]),
        ("Car repairs", 300_000, None, vec!["Everyday Checking"]),
    ];
    for (name, cents, by, accounts) in goals {
        let accounts = accounts.iter().filter_map(|a| id(&d, a)).collect();
        d.add_goal(&GoalInput { name: name.into(), target: Some(Money::from_cents(cents)), by, accounts });
    }
    d
}

/// The household with issue #22's three events: $20,000 out of High-Yield Savings in May 2028,
/// $500 more into Brokerage each month from January 2029, and $4,000 a month out of High-Yield
/// Savings from July through December 2031.
pub fn with_life_events(mut d: Data) -> Data {
    use super::life_events::{EventInput, Flow, When};
    let events = [
        ("Renovate the kitchen", "High-Yield Savings", Flow::Withdrawal, 2_000_000, When::Once((2028, 5))),
        ("Invest more each month", "Brokerage", Flow::Deposit, 50_000, When::From((2029, 1))),
        ("Take six months off", "High-Yield Savings", Flow::Withdrawal, 400_000, When::Between { first: (2031, 7), last: (2031, 12) }),
    ];
    for (name, on, flow, cents, when) in events {
        let account = account(&d, on);
        d.add_life_event(&EventInput { name: name.into(), account, flow, amount: Some(Money::from_cents(cents)), when });
    }
    d
}

/// The household with five milestones: three on a day with a snapshot, and two on one day between
/// two of them.
pub fn with_milestones(mut d: Data) -> Data {
    for (name, date, note) in [
        ("Emergency fund complete", on(2025, 9, 1), "Six months of expenses set aside."),
        ("Combined savings", on(2025, 12, 1), "Moved the credit union balance to High-Yield Savings."),
        ("Bought a car", on(2026, 6, 12), ""),
        ("First day at the new job", on(2026, 6, 12), "Sam\u{2019}s move to the hospital."),
        ("Home appraisal", on(2026, 9, 1), "Updated the house value after the annual appraisal."),
    ] {
        d.add_milestone(&super::milestones::MilestoneInput { name: name.into(), date: Some(date), note: note.into() });
    }
    d
}

/// `d` with Expected's forecast over ten years, saved on Nov 1, 2025 from that day's snapshot: the
/// twelve monthly snapshots after it came later.
pub fn with_saved_forecast(mut d: Data) -> Data {
    let mut then = d.clone();
    then.snapshots.retain(|s| s.date <= on(2025, 11, 1));
    if let Some(sc) = then.expected_scenario().map(|sc| sc.id) {
        then.save_forecast(sc, 10, "", on(2025, 11, 1));
    }
    (d.forecasts, d.next_id) = (then.forecasts, then.next_id);
    d
}
