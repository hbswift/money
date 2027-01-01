//! Spending Flow and Month-picker scenes (`--scene <name>`).

use crate::app::{App, Route, Scene};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::flow::FlowKind;
use crate::model::periods::{Choice, whole_month};
use crate::model::{Data, Date, Money, demo, demo_more};

fn flow_demo(s: &mut App) {
    *s = App::scene(demo::data(), Route::Expenses);
    s.set_expenses_flow(true);
}

fn many_data() -> Data {
    let mut d = demo::data();
    let extra = [
        "Dining out", "Travel", "Repairs", "Clothing", "Education", "Pets", "Gifts", "Garden",
        "Books", "Donations", "Electronics", "Sport", "Music", "Postage", "Childcare", "Parking",
        "Home office", "Coffee", "Lunch", "Hobbies", "Tolls", "Laundry", "Supplies", "Bank fees",
        "Bicycle", "Tickets", "Printing", "Storage",
    ];
    let payees = ["Park Street", "Briar Hill", "Linden", "Westside", "Bay View", "Cedar Lane"];
    for (i, name) in extra.iter().enumerate() {
        let id = d.add_category(name, false);
        let cents = if i == 27 { 7 } else { (16_750.0 * 0.892_f64.powi(i as i32)).round() as i64 };
        let day = 1 + (i as u32 % 19);
        d.add_bill(BillInput {
            date: Date::new(2026, 11, day).unwrap_or_else(demo::today),
            category: id,
            amount: Money::from_cents(cents),
            payee: payees[i % payees.len()].into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    }
    d
}

fn all_refund_data(tags: &[&str]) -> Data {
    let mut d = Data::new_file();
    let subs = d.categories.iter().find(|c| c.name == "Subscriptions").map(|c| c.id);
    let health = d.categories.iter().find(|c| c.name == "Health").map(|c| c.id);
    let day = Date::new(2026, 11, 10).unwrap_or_else(demo::today);
    let tags: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
    if let Some(c) = subs {
        d.add_bill(BillInput { date: day, category: c, amount: Money::from_cents(-9_583), payee: "StreamFlix".into(), note: "Refund".into(), tags: tags.clone(), debt: None, splits: Vec::new() });
    }
    if let Some(c) = health {
        d.add_bill(BillInput { date: day, category: c, amount: Money::from_cents(4_500), payee: "Clinic".into(), note: String::new(), tags: tags.clone(), debt: None, splits: Vec::new() });
        d.add_bill(BillInput { date: day, category: c, amount: Money::from_cents(-4_500), payee: "Clinic".into(), note: "Reversal".into(), tags, debt: None, splits: Vec::new() });
    }
    d
}

pub const SCENES: &[Scene] = &[
    ("expenses-flow", flow_demo),
    ("expenses-flow-month", |s| {
        flow_demo(s);
        let nov = Date::new(2026, 11, 1).unwrap_or(s.today);
        s.set_spending_period(Choice::Dates(whole_month(nov)));
    }),
    ("expenses-flow-refund", |s| {
        flow_demo(s);
        if let Some(subs) = s.data.categories.iter().find(|c| c.name == "Subscriptions").map(|c| c.id) {
            s.data.add_bill(BillInput {
                date: Date::new(2026, 11, 20).unwrap_or(s.today),
                category: subs,
                amount: Money::from_cents(-42_000),
                payee: "StreamFlix".into(),
                note: "Annual plan refund".into(),
                tags: Vec::new(),
                debt: None, splits: Vec::new()
            });
        }
    }),
    ("expenses-flow-utilities", |s| {
        flow_demo(s);
        s.set_expense_scope(Scope::Utilities);
    }),
    ("expenses-flow-many", |s| {
        *s = App::scene(many_data(), Route::Expenses);
        s.set_expenses_flow(true);
    }),
    ("expenses-flow-overflow", |s| {
        *s = App::scene(many_data(), Route::Expenses);
        s.set_expenses_flow(true);
        s.expenses.flow.overflow = true;
    }),
    ("expenses-flow-empty", |s| {
        flow_demo(s);
        let jan = Date::new(2024, 1, 1).unwrap_or(s.today);
        s.set_spending_period(Choice::Dates(whole_month(jan)));
    }),
    ("expenses-flow-all-refund", |s| {
        *s = App::scene(all_refund_data(&[]), Route::Expenses);
        s.set_expenses_flow(true);
    }),
    ("expenses-flow-all-refund-tags", |s| {
        *s = App::scene(all_refund_data(&["conference", "reimbursable"]), Route::Expenses);
        s.set_expenses_flow(true);
        s.toggle_tag_filter("conference");
        s.toggle_tag_filter("reimbursable");
    }),
    ("expenses-flow-one", |s| {
        let mut d = Data::new_file();
        if let Some(g) = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id) {
            d.add_bill(BillInput { date: Date::new(2026, 11, 12).unwrap_or_else(demo::today), category: g, amount: Money::from_cents(44_720), payee: "Costco".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        }
        *s = App::scene(d, Route::Expenses);
        s.set_expenses_flow(true);
    }),
    ("expenses-flow-tags", |s| {
        *s = App::scene(demo_more::tagged(), Route::Expenses);
        s.set_expenses_flow(true);
        s.toggle_tag_filter("conference");
        s.toggle_tag_filter("reimbursable");
    }),
    ("expenses-flow-hover", |s| {
        flow_demo(s);
        if let Some(g) = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id) {
            s.expenses.flow.focus = Some(FlowKind::Category(g));
        }
    }),
    ("expenses-period-month-menu", |s| {
        flow_demo(s);
        let nov = Date::new(2026, 11, 1).unwrap_or(s.today);
        s.set_spending_period(Choice::Dates(whole_month(nov)));
        s.expenses.period_menu = true;
        s.expenses.period_month_menu = true;
    }),
    ("expenses-flow-dates", |s| {
        flow_demo(s);
        let p = Period {
            from: Date::new(2026, 9, 1).unwrap_or(s.today),
            to: Date::new(2026, 11, 20).unwrap_or(s.today),
        };
        s.set_spending_period(Choice::Dates(p));
    }),
];
