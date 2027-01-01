//! Scenes for Expenses › Trends (`--scene <name>`).

use super::View;
use crate::app::{App, Route, Scene};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::periods::Choice;
use crate::model::spending_trend::{TrendCategory, TrendMode};
use crate::model::{Data, Date, Money, currency::Currency, household};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn home_trends(s: &mut App) {
    *s = App::scene(household::household(), Route::Expenses);
    s.set_expenses_view(View::Trends);
    if let Some(groc) = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id) {
        s.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    }
}

pub const SCENES: &[Scene] = &[
    // Issue #37 default: Home 2026 Groceries with 3-month avg, Oct selected, and Costco/Fresh Market/Corner Grocer breakdown.
    ("expenses-trends", home_trends),
    ("expenses-trends-payee", |s| {
        home_trends(s);
        s.expenses.trends.mode = TrendMode::Payee;
        s.expenses.trends.selected_payee = Some("costco".into());
    }),
    ("expenses-trends-utilities", |s| {
        home_trends(s);
        s.set_expense_scope(Scope::Utilities);
    }),
    ("expenses-trends-rolling", |s| {
        home_trends(s);
        s.set_spending_period(Choice::Last12);
    }),
    ("expenses-trends-tags", |s| {
        *s = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
        s.set_expenses_view(View::Trends);
        s.toggle_tag_filter("reimbursable");
    }),
    ("expenses-trends-refund", |s| {
        home_trends(s);
        if let Some(other) = s.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id) {
            s.data.add_bill(BillInput {
                date: on(2026, 8, 14),
                category: other,
                amount: Money::from_cents(-48_000),
                payee: "Outdoor Co-op".into(),
                note: "Returned gear".into(),
                tags: Vec::new(),
                debt: None, splits: Vec::new()
            });
            s.expenses.trends.selected_category = Some(TrendCategory::Category(other));
            s.expenses.trends.selected_month = Some((2026, 8));
        }
    }),
    ("expenses-trends-single", |s| {
        let mut d = Data::new_file();
        let groc = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
        d.add_bill(BillInput {
            date: on(2026, 6, 12),
            category: groc,
            amount: Money::from_cents(14_250),
            payee: "Fresh Market".into(),
            note: "Weekly groceries".into(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
        *s = App::scene(d, Route::Expenses);
        s.set_expenses_view(View::Trends);
        s.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    }),
    ("expenses-trends-gaps", |s| {
        let mut d = Data::new_file();
        let groc = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
        let elec = d.categories.iter().find(|c| c.name == "Electricity").map(|c| c.id).unwrap();
        // Records begin Mar 2026 (Jan-Feb BeforeRecords); May has 0 bills anywhere (RecordGap);
        // Apr has Electricity only ($0 Groceries, Complete); Jun-Oct give a 3-month run from Aug;
        // Nov is InProgress.
        for (m, amt) in [(3, 42_000), (6, 58_000), (7, 51_000), (8, 54_000), (9, 64_000), (10, 61_500), (11, 29_000)] {
            d.add_bill(BillInput {
                date: on(2026, m, 10),
                category: groc,
                amount: Money::from_cents(amt),
                payee: "Costco".into(),
                note: String::new(),
                tags: Vec::new(),
                debt: None, splits: Vec::new()
            });
        }
        d.add_bill(BillInput {
            date: on(2026, 4, 15),
            category: elec,
            amount: Money::from_cents(11_500),
            payee: "City Power".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
        *s = App::scene(d, Route::Expenses);
        s.set_expenses_view(View::Trends);
        s.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
        s.expenses.trends.selected_month = Some((2026, 5));
    }),
    ("expenses-trends-history", |s| {
        let mut d = Data::new_file();
        let groc = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
        for y in 2024..=2026 {
            let max_m = if y == 2026 { 11 } else { 12 };
            for m in 1..=max_m {
                d.add_bill(BillInput {
                    date: on(y, m, 12),
                    category: groc,
                    amount: Money::from_units(420 + i64::from(y - 2024) * 55 + i64::from(m % 4) * 30),
                    payee: "Costco".into(),
                    note: String::new(),
                    tags: Vec::new(),
                    debt: None, splits: Vec::new()
                });
            }
        }
        *s = App::scene(d, Route::Expenses);
        s.set_expenses_view(View::Trends);
        s.set_spending_period(Choice::Dates(Period { from: on(2024, 1, 1), to: on(2026, 11, 20) }));
        s.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    }),
    ("expenses-trends-long", |s| {
        home_trends(s);
        if let Some(c) = Currency::by_code("CHF") {
            s.data.set_currency(c);
        }
        for c in &mut s.data.categories {
            c.name = format!("{} of the long and winding kind", c.name);
        }
        for b in &mut s.data.bills {
            if !b.payee.is_empty() {
                b.payee = format!("{} Regional Market & Provisioners", b.payee);
            }
            b.amount = Money::from_cents(b.amount.cents() * 1_237 + 42);
        }
    }),
    ("expenses-trends-newer", |s| {
        home_trends(s);
        s.data.level = crate::model::LEVEL + 1;
    }),
    ("expenses-trends-empty", |s| {
        *s = App::scene(Data::new_file(), Route::Expenses);
        s.set_expenses_view(View::Trends);
    }),
];
