//! Scenes for Expenses › What changed? (`--scene <name>`).

use super::View;
use crate::app::{App, Route, Scene};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::periods::Choice;
use crate::model::spending_change::{ChangeGroup, ChangeUnit};
use crate::model::{Data, Date, Money, currency::Currency, household};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn home_changed(s: &mut App) {
    *s = App::scene(household::household(), Route::Expenses);
    s.set_expenses_view(View::WhatChanged);
}

pub const SCENES: &[Scene] = &[
    // Exact issue #24 worked example: Home 2026 vs 2025, Health +$500.59, Riverside Clinic 3 bills.
    ("expenses-what-changed", home_changed),
    ("expenses-what-changed-percent", |s| {
        home_changed(s);
        s.set_what_changed_unit(ChangeUnit::Percent);
    }),
    ("expenses-what-changed-other", |s| {
        home_changed(s);
        if let Some(other) = s.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id) {
            s.expenses.what_changed.selected_group = Some(ChangeGroup::Category(other));
        }
    }),
    ("expenses-what-changed-utilities", |s| {
        home_changed(s);
        s.set_expense_scope(Scope::Utilities);
    }),
    ("expenses-what-changed-rolling", |s| {
        home_changed(s);
        s.set_spending_period(Choice::Last12);
    }),
    ("expenses-what-changed-tags", |s| {
        *s = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
        s.set_expenses_view(View::WhatChanged);
        s.toggle_tag_filter("reimbursable");
    }),
    ("expenses-what-changed-refund", |s| {
        home_changed(s);
        let subs = s.data.categories.iter().find(|c| c.name == "Subscriptions").map(|c| c.id);
        let other = s.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id);
        if let Some(c) = subs {
            s.data.add_bill(BillInput {
                date: on(2026, 6, 10),
                category: c,
                amount: Money::from_cents(-42_000),
                payee: "StreamFlix".into(),
                note: "Annual plan refund".into(),
                tags: Vec::new(),
                debt: None, splits: Vec::new()
            });
            s.expenses.what_changed.selected_group = Some(ChangeGroup::Category(c));
        }
        if let Some(c) = other {
            s.data.add_bill(BillInput {
                date: on(2026, 8, 12),
                category: c,
                amount: Money::from_cents(-18_500),
                payee: "Outdoor Co-op".into(),
                note: "Return".into(),
                tags: Vec::new(),
                debt: None, splits: Vec::new()
            });
        }
    }),
    ("expenses-what-changed-no-prior", |s| {
        home_changed(s);
        s.set_spending_period(Choice::Dates(Period { from: on(2024, 12, 1), to: on(2025, 6, 30) }));
    }),
    ("expenses-what-changed-empty", |s| {
        *s = App::scene(Data::new_file(), Route::Expenses);
        s.set_expenses_view(View::WhatChanged);
    }),
    ("expenses-what-changed-unchanged", |s| {
        let mut d = Data::new_file();
        let housing = d.categories.iter().find(|c| c.name == "Housing").map(|c| c.id).unwrap();
        let health = d.categories.iter().find(|c| c.name == "Health").map(|c| c.id).unwrap();
        for y in [2025, 2026] {
            d.add_bill(BillInput { date: on(y, 3, 1), category: housing, amount: Money::from_units(2_500), payee: "Maple Ridge HOA".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
            d.add_bill(BillInput { date: on(y, 3, 5), category: health, amount: Money::from_units(45), payee: "Peak Fitness".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
        }
        *s = App::scene(d, Route::Expenses);
        s.set_expenses_view(View::WhatChanged);
    }),
    ("expenses-what-changed-all-down", |s| {
        let mut d = Data::new_file();
        let groceries = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
        let transport = d.categories.iter().find(|c| c.name == "Transport").map(|c| c.id).unwrap();
        d.add_bill(BillInput { date: on(2025, 4, 1), category: groceries, amount: Money::from_cents(45_000), payee: "Costco".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
        d.add_bill(BillInput { date: on(2026, 4, 1), category: groceries, amount: Money::from_cents(30_000), payee: "Costco".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
        d.add_bill(BillInput { date: on(2025, 4, 2), category: transport, amount: Money::from_cents(12_000), payee: "Shell".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
        d.add_bill(BillInput { date: on(2026, 4, 2), category: transport, amount: Money::from_cents(9_500), payee: "Shell".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
        *s = App::scene(d, Route::Expenses);
        s.set_expenses_view(View::WhatChanged);
    }),
    ("expenses-what-changed-long", |s| {
        home_changed(s);
        if let Some(c) = Currency::by_code("CHF") {
            s.data.set_currency(c);
        }
        for c in &mut s.data.categories {
            c.name = format!("{} of the long and winding kind", c.name);
        }
        for b in &mut s.data.bills {
            if !b.payee.is_empty() {
                b.payee = format!("{} Regional Medical & Wellness Collective", b.payee);
            }
            b.amount = Money::from_cents(b.amount.cents() * 1_237 + 42);
        }
    }),
    ("expenses-what-changed-newer", |s| {
        home_changed(s);
        s.data.level = crate::model::LEVEL + 1;
    }),
];
