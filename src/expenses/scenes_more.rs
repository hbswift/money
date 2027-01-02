//! Expenses' scenes for Budgets and Recurring bills (windows 14–18, 23–27, 73, 74, 79, 80
//! and their chapters' other states).

use super::scenes::home_scene;
use super::{View, budgets, recurring};
use crate::app::{App, Route, Scene};
use crate::model::expenses::Period;
use crate::model::{CategoryId, Data, Date, demo};

fn recurring_scene(s: &mut App) {
    home_scene(s);
    s.set_expenses_view(View::Recurring);
}

fn reminder_of(s: &App, payee: &str) -> Option<crate::model::ReminderId> {
    s.data.reminders.iter().find(|r| r.payee == payee).map(|r| r.id)
}

/// Fiberlink's reminder made on its Oct 3 bill and due Nov 3, before the Nov 3 bill answers
/// it (27).
fn fiberlink_due(s: &mut App) {
    let oct = crate::model::household::bill_on(&s.data, "Fiberlink", Date::new(2026, 10, 3).unwrap_or(s.today));
    if let Some(id) = reminder_of(s, "Fiberlink")
        && let Some(r) = s.data.reminder_mut(id)
    {
        r.seed = oct;
        r.anchor = Date::new(2026, 11, 3).unwrap_or(r.anchor);
        r.resolved.clear();
    }
}

/// No reminders yet, with four bills opened this session (24).
fn first_scene(s: &mut App, mut data: Data) {
    data.reminders.clear();
    *s = App::scene(data, Route::Expenses);
    s.set_expenses_view(View::Recurring);
    for (payee, (y, m, d)) in [("Waste Services", (2026, 10, 5)), ("City Power & Light", (2026, 11, 12)), ("Fiberlink", (2026, 11, 3)), ("Municipal Water", (2026, 10, 21))] {
        if let Some(id) = crate::model::household::bill_on(&s.data, payee, Date::new(y, m, d).unwrap_or(s.today))
            && let Some(b) = s.data.bill(id)
        {
            s.expenses.seen_bills.push((crate::model::payees::key(&b.payee), b.category));
        }
    }
}

fn repeat_scene(s: &mut App, payee: &str, (y, m, d): (i32, u32, u32)) {
    if let Some(id) = crate::model::household::bill_on(&s.data, payee, Date::new(y, m, d).unwrap_or(s.today)) {
        let mut tx = rune::Tx::default();
        s.open_repeat_bill(id, &mut tx);
    }
}

fn budget_scene(s: &mut App) {
    home_scene(s);
    s.set_expenses_view(View::Budgets);
}

fn set_target(s: &mut App, name: &str, cents: i64, cadence: crate::model::budgets::Cadence) {
    if let Some(id) = s.data.categories.iter().find(|c| c.name == name).map(|c| c.id) {
        s.data.set_targets(2026, &[(id, Some((crate::model::Money::from_cents(cents), cadence)))]);
    }
}

/// Types into the open budget editor: `(category, amount, yearly)`.
fn set_editor(s: &mut App, rows: &[(&str, &str, bool)]) {
    let names: Vec<(CategoryId, String)> = s.data.categories.iter().map(|c| (c.id, c.name.clone())).collect();
    let Some(e) = &mut s.expenses.budget_editor else { return };
    for (name, amount, yearly) in rows {
        let Some(id) = names.iter().find(|(_, n)| n == name).map(|(id, _)| *id) else { continue };
        if let Some(r) = e.rows.iter_mut().find(|r| r.category == id) {
            r.amount.set_text(*amount);
            r.cadence = if *yearly { crate::model::budgets::Cadence::Yearly } else { crate::model::budgets::Cadence::Monthly };
        }
    }
}

pub const SCENES: &[Scene] = &[
    ("expenses-budget-month", budget_scene),
    ("expenses-budget-year", |s| {
        budget_scene(s);
        s.expenses.budget_view = budgets::BudgetView::Year;
    }),
    ("expenses-budget-grid", |s| {
        budget_scene(s);
        s.expenses.budget_view = budgets::BudgetView::Grid;
    }),
    ("expenses-budget-empty", |s| {
        budget_scene(s);
        s.data.budgets.clear();
    }),
    ("expenses-budget-edit", |s| {
        budget_scene(s);
        s.data.budgets.clear();
        s.open_budget_editor();
        set_editor(s, &[("Housing", "3000", false), ("Transport", "670", false), ("Groceries", "600", false), ("Insurance", "3200", true), ("Electricity", "120", false), ("Health", "1200", true), ("Gas", "80", false)]);
    }),
    ("expenses-budget-edit-next-year", |s| {
        // Set budgets for 2027 on Nov 20, 2026: "In 2026" counts bills through today over the
        // months elapsed (a bill dated ahead in December left out).
        budget_scene(s);
        let gas = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id);
        if let Some(category) = gas {
            s.data.add_bill(crate::model::expenses::BillInput { date: crate::model::Date::new(2026, 12, 15).unwrap_or(s.today), category, amount: crate::model::Money::from_units(900), payee: "Ahead".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
        }
        s.expenses.budget_place = Some(super::budgets::Place { year: 2027, month: 1, grid_end: 1 });
        s.open_budget_editor();
    }),
    ("expenses-budget-invalid", |s| {
        budget_scene(s);
        s.open_budget_editor();
        set_editor(s, &[("Gas", "0", false)]);
        s.save_budgets(&mut rune::Tx::default());
    }),
    ("expenses-budget-all-under", |s| {
        budget_scene(s);
        set_target(s, "Gas", 10_000, crate::model::budgets::Cadence::Monthly);
    }),
    ("expenses-budget-over", |s| {
        budget_scene(s);
        set_target(s, "Groceries", 20_000, crate::model::budgets::Cadence::Monthly);
    }),
    ("expenses-budget-exact", |s| {
        budget_scene(s);
        set_target(s, "Internet", 8_499, crate::model::budgets::Cadence::Monthly);
    }),
    ("expenses-budget-refund", |s| {
        budget_scene(s);
        if let Some(category) = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id) {
            s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 11, 18).unwrap_or(s.today), category, amount: crate::model::Money::from_cents(-10_000), payee: "Northern Gas Co.".into(), note: "Refund".into(), tags: Vec::new(), debt: None, splits: Vec::new() });
        }
    }),
    ("expenses-budget-no-bills", |s| {
        budget_scene(s);
        s.data.bills.clear();
    }),
    ("expenses-budget-yearly-only", |s| {
        budget_scene(s);
        let monthly: Vec<CategoryId> = s.data.budgets.iter().filter(|t| t.cadence == crate::model::budgets::Cadence::Monthly).map(|t| t.category).collect();
        s.data.budgets.retain(|t| !monthly.contains(&t.category));
    }),
    ("expenses-budget-partial", |s| {
        budget_scene(s);
        let start = Date::new(2026, 7, 1).unwrap_or(s.today);
        s.data.bills.retain(|b| b.date >= start);
    }),
    ("expenses-budget-bills", |s| {
        budget_scene(s);
        if let Some(gas) = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id) {
            let from = Date::new(2026, 11, 1).unwrap_or(s.today);
            s.show_budget_bills(gas, Period { from, to: s.today });
        }
    }),
    ("expenses-budget-bills-no-bills", |s| {
        budget_scene(s);
        s.data.bills.clear();
        if let Some(gas) = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id) {
            let from = Date::new(2026, 11, 1).unwrap_or(s.today);
            s.show_budget_bills(gas, Period { from, to: s.today });
        }
    }),
    ("expenses-budget-bills-ahead", |s| {
        budget_scene(s);
        if let (Some(gas), Some(first)) = (s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id), Date::new(2027, 1, 1)) {
            s.expenses.budget_place = Some(super::budgets::Place { year: 2027, month: 1, grid_end: 1 });
            s.show_budget_bills(gas, Period { from: first, to: first });
        }
    }),
    ("expenses-budget-remove-last", |s| {
        budget_scene(s);
        let keep = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id);
        s.data.budgets.retain(|t| Some(t.category) == keep);
        s.open_budget_editor();
        set_editor(s, &[("Gas", "", false)]);
        s.save_budgets(&mut rune::Tx::default());
    }),
    ("expenses-budget-long", |s| {
        budget_scene(s);
        if let Some(c) = crate::model::currency::Currency::by_code("EUR") {
            s.data.set_currency(c);
        }
        for i in 0..23 {
            let id = s.data.add_category(&format!("Household project number {i} with a very long descriptive name"), false);
            s.data.set_targets(2026, &[(id, Some((crate::model::Money::from_cents(10_000 + i * 100), crate::model::budgets::Cadence::Monthly)))]);
        }
    }),
    ("expenses-recurring", recurring_scene),
    ("expenses-recurring-first", |s| first_scene(s, crate::model::household::household())),
    ("expenses-recurring-repeat", |s| {
        first_scene(s, crate::model::household::household());
        repeat_scene(s, "Municipal Water", (2026, 10, 21));
        // The illustration's first reminder: Nov 20.
        if let Some(f) = &mut s.expenses.reminder_form {
            f.first = crate::ui::DateDraft::new(s.today);
        }
    }),
    ("expenses-recurring-log", |s| {
        recurring_scene(s);
        if let Some(id) = reminder_of(s, "Municipal Water") {
            let mut tx = rune::Tx::default();
            s.open_reminder_bill(id, 0, &mut tx);
        }
    }),
    ("expenses-recurring-match", |s| {
        recurring_scene(s);
        fiberlink_due(s);
        if let Some(id) = reminder_of(s, "Fiberlink") {
            s.expenses.pending_pick = Some(id);
            s.open_reminder_match(id, 0, false);
        }
    }),
    ("expenses-recurring-loan-setup", |s| {
        first_scene(s, crate::model::household::missing_student_loan());
        if let Some(id) = crate::model::household::bill_on(&s.data, "EdLoan Services", Date::new(2026, 10, 15).unwrap_or(s.today)) {
            let key = crate::model::payees::key("EdLoan Services");
            let cat = s.data.bill(id).map(|b| b.category).unwrap_or_default();
            s.expenses.seen_bills.push((key, cat));
        }
        repeat_scene(s, "EdLoan Services", (2026, 10, 15));
    }),
    ("expenses-recurring-loan-due", |s| {
        *s = App::scene(crate::model::household::missing_student_loan(), Route::Expenses);
        s.set_expenses_view(View::Recurring);
        s.expenses.pending_pick = reminder_of(s, "EdLoan Services");
    }),
    ("expenses-linked-bills", home_scene),
    ("expenses-mortgage-bill", |s| {
        home_scene(s);
        if let Some(id) = crate::model::household::bill_on(&s.data, "Cedar Mortgage", Date::new(2026, 11, 5).unwrap_or(s.today)) {
            s.open_edit_bill(id);
        }
    }),
    ("expenses-recurring-empty-book", |s| {
        *s = App::scene(Data::new_file(), Route::Expenses);
        s.set_expenses_view(View::Recurring);
    }),
    ("expenses-recurring-new", |s| {
        recurring_scene(s);
        let mut tx = rune::Tx::default();
        s.open_new_reminder(&mut tx);
    }),
    ("expenses-recurring-invalid", |s| {
        recurring_scene(s);
        let mut tx = rune::Tx::default();
        s.open_new_reminder(&mut tx);
        if let Some(f) = &mut s.expenses.reminder_form {
            f.every = 3;
            f.first = crate::ui::DateDraft::default();
        }
        s.save_reminder();
    }),
    ("expenses-recurring-duplicate", |s| {
        recurring_scene(s);
        let mut tx = rune::Tx::default();
        s.open_new_reminder(&mut tx);
        let water = s.data.categories.iter().find(|c| c.name == "Water").map(|c| c.id);
        if let Some(f) = &mut s.expenses.reminder_form {
            f.payee = crate::ui::TextDraft::new("Municipal Water");
            f.category = water;
        }
        s.save_reminder();
    }),
    ("expenses-recurring-upcoming", |s| {
        recurring_scene(s);
        for (id, _, _) in s.data.pending_reminders(s.today) {
            if let Some(r) = s.data.reminder_mut(id) {
                r.anchor = r.anchor.add_months(1);
            }
        }
    }),
    ("expenses-recurring-past-due", |s| {
        recurring_scene(s);
        fiberlink_due(s);
    }),
    ("expenses-recurring-blank-amount", |s| {
        recurring_scene(s);
        if let Some(id) = reminder_of(s, "Municipal Water") {
            if let Some(r) = s.data.reminder_mut(id) {
                r.fill_amount = false;
            }
            let mut tx = rune::Tx::default();
            s.open_reminder_bill(id, 0, &mut tx);
        }
    }),
    ("expenses-recurring-choose-bill", |s| {
        recurring_scene(s);
        if let Some(id) = reminder_of(s, "Municipal Water") {
            s.open_reminder_match(id, 0, true);
            if let Some(m) = &mut s.expenses.matching {
                m.search = rune::TextEdit::new("water");
            }
        }
    }),
    ("expenses-recurring-choose-loan-bill", |s| {
        // Round 4: Use existing on a loan's reminder, with a payment logged under another
        // name and not linked: the question says the bill gains the link.
        let mut d = crate::model::household::missing_student_loan();
        let h = crate::model::household::household();
        let nov = crate::model::Date::new(2026, 11, 15);
        let paid = nov.and_then(|on| crate::model::household::bill_on(&h, "EdLoan Services", on)).and_then(|b| h.bill(b).cloned());
        let chosen = paid.as_ref().map(|b| b.id);
        if let Some(mut b) = paid {
            b.debt = None;
            b.payee = "EdLoan EFT".into();
            d.bills.push(b);
        }
        *s = App::scene(d, crate::app::Route::Expenses);
        s.set_expenses_view(View::Recurring);
        if let Some(id) = reminder_of(s, "EdLoan Services") {
            let i = s.data.reminder(id).map_or(0, |r| s.data.reminder_next(r).0);
            s.open_reminder_match(id, i, true);
            if let Some(m) = &mut s.expenses.matching {
                m.search = rune::TextEdit::new("EdLoan");
                m.chosen = chosen;
            }
        }
    }),
    ("expenses-recurring-choose-many", |s| {
        // Round 4's follow-up: Use existing with every candidate listed (no search) and the
        // loan's payment chosen: at 860x560 the list is three rows, so the question and "This
        // also links the bill to …" stay in view.
        let mut d = crate::model::household::missing_student_loan();
        let h = crate::model::household::household();
        let nov = crate::model::Date::new(2026, 11, 15);
        let paid = nov.and_then(|on| crate::model::household::bill_on(&h, "EdLoan Services", on)).and_then(|b| h.bill(b).cloned());
        let chosen = paid.as_ref().map(|b| b.id);
        if let Some(mut b) = paid {
            b.debt = None;
            b.payee = "EdLoan EFT".into();
            d.bills.push(b);
        }
        *s = App::scene(d, crate::app::Route::Expenses);
        s.set_expenses_view(View::Recurring);
        if let Some(id) = reminder_of(s, "EdLoan Services") {
            let i = s.data.reminder(id).map_or(0, |r| s.data.reminder_next(r).0);
            s.open_reminder_match(id, i, true);
            if let Some(m) = &mut s.expenses.matching {
                m.chosen = chosen;
            }
        }
    }),
    ("expenses-recurring-no-match", |s| {
        recurring_scene(s);
        if let Some(id) = reminder_of(s, "Municipal Water") {
            s.open_reminder_match(id, 0, true);
            if let Some(m) = &mut s.expenses.matching {
                m.search = rune::TextEdit::new("Bakery");
            }
        }
    }),
    ("expenses-recurring-linked", |s| {
        recurring_scene(s);
        fiberlink_due(s);
        if let (Some(id), Some(bill)) = (reminder_of(s, "Fiberlink"), crate::model::household::bill_on(&s.data, "Fiberlink", Date::new(2026, 11, 3).unwrap_or(s.today))) {
            s.use_bill_for_reminder(id, 0, bill);
        }
    }),
    ("expenses-recurring-saved", |s| {
        recurring_scene(s);
        if let Some(id) = reminder_of(s, "Municipal Water") {
            let mut tx = rune::Tx::default();
            s.open_reminder_bill(id, 0, &mut tx);
            s.submit_bill_form();
        }
    }),
    ("expenses-recurring-paused", |s| {
        recurring_scene(s);
        if let Some(id) = reminder_of(s, "Municipal Water")
            && let Some(r) = s.data.reminder_mut(id)
        {
            r.paused = true;
        }
        s.expenses.reminder_filter = recurring::Filter::Paused;
    }),
    ("expenses-recurring-end-of-month", |s| {
        recurring_scene(s);
        s.today = Date::new(2027, 3, 1).unwrap_or(s.today);
        if let Some(id) = reminder_of(s, "Municipal Water")
            && let Some(r) = s.data.reminder_mut(id)
        {
            r.anchor = Date::new(2027, 1, 31).unwrap_or(r.anchor);
            r.resolved = vec![crate::model::reminders::Resolution { occurrence: 0, bill: None }];
        }
    }),
    ("expenses-recurring-delete", |s| {
        recurring_scene(s);
        s.expenses.delete_reminder = reminder_of(s, "Waste Services");
    }),
    ("expenses-bill-no-debts", |s| {
        *s = App::scene(demo::data(), Route::Expenses);
        s.data.accounts.retain(|a| !matches!(a.category, crate::model::AccountCategory::Mortgage | crate::model::AccountCategory::Loan | crate::model::AccountCategory::OtherLiability));
        s.open_add_bill();
    }),
    ("expenses-recurring-loan-match", |s| {
        *s = App::scene(crate::model::household::missing_student_loan(), Route::Expenses);
        let other = s.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
        s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 11, 15).unwrap_or(s.today), category: other, amount: crate::model::Money::from_cents(31_000), payee: "EdLoan Services".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        s.set_expenses_view(View::Recurring);
        if let Some(id) = reminder_of(s, "EdLoan Services") {
            s.expenses.pending_pick = Some(id);
            let i = s.data.reminder(id).map(|r| s.data.reminder_next(r).0).unwrap_or(0);
            s.open_reminder_match(id, i, false);
        }
    }),
    ("expenses-recurring-loan-refund", |s| {
        *s = App::scene(crate::model::household::missing_student_loan(), Route::Expenses);
        s.set_expenses_view(View::Recurring);
        if let Some(id) = reminder_of(s, "EdLoan Services") {
            let i = s.data.reminder(id).map(|r| s.data.reminder_next(r).0).unwrap_or(0);
            let mut tx = rune::Tx::default();
            s.open_reminder_bill(id, i, &mut tx);
            if let Some(f) = &mut s.expenses.form {
                f.amount.set_text("-20.00");
            }
            s.submit_bill_form();
        }
    }),
    ("expenses-recurring-loan-archived", |s| {
        recurring_scene(s);
        let auto = s.data.accounts.iter().find(|a| a.name == "Auto Loan").map(|a| a.id);
        for a in &mut s.data.accounts {
            if Some(a.id) == auto {
                a.archived = true;
            }
        }
        for r in &mut s.data.reminders {
            if r.debt.is_some() && r.debt == auto {
                r.paused = true;
            }
        }
        s.expenses.reminder_filter = recurring::Filter::All;
    }),
];
