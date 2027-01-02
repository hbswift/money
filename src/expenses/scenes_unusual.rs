//! Scenes for Spending › Review unusual purchases (`--scene <name>`, issue #38). Made-up payees.

use rune::Tx;

use super::unusual_actions::{From, Page};
use crate::app::{App, Route, Scene};
use crate::model::csv_import::PostOutcome;
use crate::model::expenses::{BillInput, Period};
use crate::model::periods::Choice;
use crate::model::{Data, Date, Money, currency::Currency, household};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn add(d: &mut Data, category: &str, payee: &str, date: Date, cents: i64) {
    let category = d.categories.iter().find(|c| c.name == category).map(|c| c.id).unwrap_or_default();
    d.add_bill(BillInput { date, category, amount: Money::from_cents(cents), payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
}

/// The household, with a large grocery bill, StreamFlix twice in a day, a large electricity bill,
/// a first visit to a dentist and a storage unit whose rent went up, all in November.
fn book() -> Data {
    let mut d = household::household();
    for (i, cents) in [8_412, 11_004, 10_240, 9_896, 12_610, 10_560].into_iter().enumerate() {
        add(&mut d, "Groceries", "Corner Grocer", on(2026, 9, 9).add_days(i as i64 * 11), cents);
    }
    add(&mut d, "Groceries", "Corner Grocer", on(2026, 11, 18), 64_870);
    add(&mut d, "Subscriptions", "StreamFlix", on(2026, 11, 14), 1_549);
    if let Some(b) = d.bills.iter_mut().find(|b| b.payee == "City Power & Light" && b.date == on(2026, 11, 12)) {
        b.amount = Money::from_cents(39_000);
    }
    for m in 0..8 {
        add(&mut d, "Health", "Riverside Clinic", on(2026, 2, 17).add_months(m), 3_500 + i64::from(m % 3) * 1_250);
    }
    add(&mut d, "Health", "Bright Dental", on(2026, 11, 9), 145_000);
    for m in 0..7 {
        add(&mut d, "Other", "Northside Storage", on(2026, 5, 6).add_months(m), if m == 6 { 21_000 } else { 12_000 });
    }
    d
}

fn november() -> Choice {
    Choice::Dates(Period { from: on(2026, 11, 1), to: on(2026, 11, 30) })
}

fn show(s: &mut App, d: Data, choice: Choice) {
    *s = App::scene(d, Route::Expenses);
    s.set_spending_period(choice);
    s.open_unusual(From::GoTo, &mut Tx::default());
}

/// November, on `payee`'s suggestion.
fn at(s: &mut App, payee: &str) {
    show(s, book(), november());
    choose(s, payee);
}

fn choose(s: &mut App, payee: &str) {
    let review = s.unusual_review();
    let list = s.expenses.unusual.list(&review);
    s.expenses.unusual.chosen = list.iter().map(|f| f.bill()).find(|b| s.data.bill(*b).is_some_and(|b| b.payee.starts_with(payee)));
}

/// Two looked at, and one payee hidden.
fn settled(s: &mut App) {
    at(s, "Corner Grocer");
    for payee in ["StreamFlix", "Bright Dental"] {
        choose(s, payee);
        if let Some(b) = s.expenses.unusual.chosen { s.unusual_looks_right(b, &mut Tx::default()); }
    }
    choose(s, "Northside Storage");
    if let Some(b) = s.expenses.unusual.chosen { s.hide_unusual_payee(b, &mut Tx::default()); }
}

/// Twenty payees with a large bill, more than are listed at a time.
fn many() -> Data {
    let mut d = household::household();
    for i in 0..20u32 {
        let payee = format!("Harbor Supply {}", i + 1);
        for (m, cents) in [10_000, 11_000, 10_500, 9_900, 10_100, 60_000 + i64::from(i) * 1_500].into_iter().enumerate() {
            add(&mut d, "Other", &payee, on(2026, 6, 1 + i).add_months(m as i32), cents);
        }
    }
    d
}

pub const SCENES: &[Scene] = &[
    ("expenses-unusual", |s| at(s, "Corner Grocer")),
    ("expenses-unusual-twice", |s| at(s, "StreamFlix")),
    ("expenses-unusual-category", |s| at(s, "Bright Dental")),
    ("expenses-unusual-recurring", |s| at(s, "Northside Storage")),
    ("expenses-unusual-settled", settled),
    ("expenses-unusual-reviewed", |s| {
        settled(s);
        s.set_unusual_page(Page::Reviewed);
    }),
    ("expenses-unusual-hidden", |s| {
        at(s, "Corner Grocer");
        s.hide_amounts = true;
    }),
    ("expenses-unusual-twice-hidden", |s| {
        at(s, "StreamFlix");
        s.hide_amounts = true;
    }),
    ("expenses-unusual-long", |s| {
        let mut d = book();
        if let Some(c) = Currency::by_code("CHF") { d.set_currency(c); }
        d.bills.iter_mut().filter(|b| !b.payee.is_empty()).for_each(|b| {
            b.payee = format!("{} International Regional Provisioning & Supply Collective", b.payee);
            b.amount = Money::from_cents(b.amount.cents() * 12_037);
        });
        show(s, d, november());
        choose(s, "Corner Grocer");
    }),
    ("expenses-unusual-many", |s| show(s, many(), Choice::Year(2026))),
    // Opened from the line after an import of three, with the period on one day.
    ("expenses-unusual-imported", |s| {
        show(s, book(), Choice::Dates(Period { from: on(2026, 11, 18), to: on(2026, 11, 18) }));
        let created_bills: Vec<_> = s.data.bills.iter().filter(|b| b.payee == "Corner Grocer" && b.date >= on(2026, 11, 1) || b.payee == "Cloud Storage" && b.date.month() == 10 && b.date.year() == 2026).map(|b| b.id).collect();
        s.import.last_post = Some(PostOutcome { bills: created_bills.len(), entries: created_bills.len(), created_bills, ..Default::default() });
        s.open_unusual(From::Import, &mut Tx::default());
    }),
    // Spending with the fullest bill toolbar: the Tags menu and a long category.
    ("expenses-unusual-button", |s| {
        let mut d = crate::model::demo_more::tagged();
        let groceries = d.categories.iter_mut().find(|c| c.name == "Groceries").map(|c| {
            c.name = "Groceries, household supplies and pharmacy".into();
            c.id
        });
        *s = App::scene(d, Route::Expenses);
        s.expenses.category = groceries;
    }),
    ("expenses-unusual-only-hidden", |s| {
        let mut d = book();
        d.hide_unusual_payee("Corner Grocer");
        show(s, d, Choice::Dates(Period { from: on(2026, 11, 18), to: on(2026, 11, 18) }));
    }),
    ("expenses-unusual-none", |s| show(s, household::household(), november())),
    ("expenses-unusual-all-reviewed", |s| {
        let mut d = household::household();
        add(&mut d, "Subscriptions", "StreamFlix", on(2026, 11, 14), 1_549);
        show(s, d, november());
        choose(s, "StreamFlix");
        if let Some(b) = s.expenses.unusual.chosen { s.unusual_looks_right(b, &mut Tx::default()); }
    }),
    ("expenses-unusual-too-little", |s| {
        let mut d = Data::new_file();
        for (m, dd, cents) in [(9, 3, 8_412), (10, 17, 12_960), (11, 6, 44_725)] {
            add(&mut d, "Groceries", "Fresh Market", on(2026, m, dd), cents);
        }
        show(s, d, Choice::Year(2026));
    }),
    ("expenses-unusual-no-bills", |s| show(s, household::household(), Choice::Dates(Period { from: on(2023, 1, 1), to: on(2023, 3, 31) }))),
    ("expenses-unusual-empty", |s| show(s, Data::new_file(), Choice::Year(2026))),
    ("expenses-unusual-newer", |s| {
        let mut d = book();
        d.level = crate::model::LEVEL + 1;
        show(s, d, november());
    }),
];
