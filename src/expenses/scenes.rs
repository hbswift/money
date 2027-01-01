//! Expenses' scenes: Spending, its periods and payees (`--scene <name>`). Budgets and
//! recurring bills are in `scenes_more.rs`.

use super::TagsDialog;
use crate::app::{App, Route, Scene};
use crate::model::expenses::{Period, Scope};
use crate::model::periods::Choice;
use crate::model::{BillId, Data, Date, demo};

fn tagged_scene(s: &mut App) {
    *s = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
}

/// The bill dialog over the tagged demo, its Tags field focused with `chips` and `typing`.
fn tag_field_scene(s: &mut App, chips: &[&str], typing: &str) {
    tagged_scene(s);
    s.open_add_bill();
    if let Some(f) = &mut s.expenses.form {
        f.category = s.data.categories.iter().find(|c| c.name == "Transport").map(|c| c.id);
        f.amount.set_text("48.50");
        f.payee.set_text("Metro Rail");
        f.tags.chips = chips.iter().map(|c| (*c).to_owned()).collect();
        f.tags.typing.set_text(typing);
        f.tags.typing.edit.set_caret(typing.len());
        f.tags.typing.edit.focused = true;
    }
}

/// The designed household (`model::household`): Home's 505 bills, its reminders, receipts and
/// budgets, on Nov 20, 2026.
pub fn home_scene(s: &mut App) {
    *s = App::scene(crate::model::household::household(), Route::Expenses);
}

fn payees_scene(s: &mut App) {
    home_scene(s);
    s.expenses.lower = super::Lower::Payees;
}

fn dates_scene(s: &mut App, from: (i32, u32, u32), to: (i32, u32, u32)) {
    home_scene(s);
    let d = |(y, m, day): (i32, u32, u32)| Date::new(y, m, day).unwrap_or(s.today);
    let p = Period { from: d(from), to: d(to) };
    s.expenses.last_dates = Some(p);
    s.set_spending_period(Choice::Dates(p));
}

/// [`dates_scene`] on the book already set up.
fn dates_scene_keep(s: &mut App, from: (i32, u32, u32), to: (i32, u32, u32)) {
    let d = |(y, m, day): (i32, u32, u32)| Date::new(y, m, day).unwrap_or(s.today);
    let p = Period { from: d(from), to: d(to) };
    s.expenses.last_dates = Some(p);
    s.set_spending_period(Choice::Dates(p));
}

fn demo_scene(s: &mut App) {
    *s = App::scene(demo::data(), Route::Expenses);
}

/// Two completed years with a refund and a 40-cent January overage.
pub(super) fn cents() -> App {
    use crate::model::{Money, budgets::Cadence, expenses::BillInput};

    let mut s = App::scene(Data::new_file(), Route::Expenses);
    for (year, month, day, name, cents, payee) in [
        (2024, 1, 15, "Electricity", 10000, "City Power"),
        (2024, 3, 10, "Groceries", 20000, "Costco"),
        (2025, 1, 15, "Electricity", 12000, "City Power"),
        (2025, 1, 20, "Groceries", 8040, "Costco"),
        (2025, 2, 15, "Electricity", 11000, "City Power"),
        (2025, 2, 18, "Internet", 6000, "Fiberlink"),
        (2025, 3, 5, "Groceries", 15025, "costco"),
        (2025, 3, 9, "Housing", 100000, ""),
        (2025, 6, 1, "Groceries", -2000, "Costco"),
    ] {
        if let Some(c) = s.data.categories.iter().find(|c| c.name == name) {
            s.data.add_bill(BillInput {
                date: Date::new(year, month, day).unwrap_or(s.today),
                category: c.id, amount: Money::from_cents(cents),
                payee: payee.into(), tags: vec![], note: String::new(), debt: None, splits: Vec::new()
            });
        }
    }
    for c in s.data.categories.clone() {
        let target = match c.name.as_str() {
            "Groceries" | "Electricity" => (Money::from_units(100), Cadence::Monthly),
            "Housing" => (Money::from_units(1200), Cadence::Yearly),
            _ => continue,
        };
        s.data.set_targets(2025, &[(c.id, Some(target))]);
    }
    s.set_spending_period(Choice::Year(2025));
    s.expenses.budget_place = Some(super::budgets::Place { year: 2025, month: 1, grid_end: 1 });
    s
}

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("expenses", demo_scene),
    ("expenses-one-month", |s| {
        *s = cents();
        dates_scene_keep(s, (2025, 1, 1), (2025, 1, 31));
        s.expenses.hover = Some(0);
    }),
    ("expenses-overage", |s| {
        *s = cents();
        s.set_expenses_view(super::View::Budgets);
    }),
    ("expenses-grid-cents", |s| {
        *s = cents();
        s.expenses.lower = super::Lower::Grid;
        s.expenses.grid.select("total");
    }),
    ("expenses-grid-rolling", |s| {
        home_scene(s);
        s.set_spending_period(Choice::Last12);
        s.expenses.lower = super::Lower::Grid;
    }),
    ("expenses-spending", home_scene),
    ("expenses-payees", payees_scene),
    ("expenses-payees-list", payees_scene),
    ("expenses-payees-costco", |s| {
        home_scene(s);
        s.expenses.payee = Some("costco".into());
    }),
    ("expenses-payees-search-empty", |s| {
        payees_scene(s);
        s.expenses.payee_search = rune::TextEdit::new("Bakery");
    }),
    ("expenses-payees-no-bills", |s| {
        dates_scene(s, (2024, 1, 1), (2024, 3, 31));
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-payees-unnamed", |s| {
        home_scene(s);
        for b in &mut s.data.bills {
            b.payee.clear();
        }
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-payees-spelling", |s| {
        home_scene(s);
        for (n, b) in s.data.bills.iter_mut().filter(|b| b.payee == "Costco" && b.date.year() == 2026).enumerate() {
            b.payee = [" Costco ", "COSTCO", "Costco"][n % 3].into();
        }
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.payee == "Shell" && b.date.year() == 2026) {
            b.payee = "Costco Gas".into();
        }
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-payees-net-refund", |s| {
        home_scene(s);
        let groceries = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id);
        if let Some(category) = groceries {
            s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 6, 2).unwrap_or(s.today), category, amount: crate::model::Money::from_cents(-60_000), payee: "Pantry Co-op".into(), note: "Membership refund".into(), tags: Vec::new(), debt: None, splits: Vec::new() });
            s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 5, 2).unwrap_or(s.today), category, amount: crate::model::Money::from_cents(4_200), payee: "Pantry Co-op".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        }
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-payees-ascending", |s| {
        payees_scene(s);
        s.expenses.payees.set_sort("spent", rune_kit::SortDir::Ascending);
    }),
    ("expenses-payees-filtered", |s| {
        payees_scene(s);
        s.expenses.payee_search = rune::TextEdit::new("cost");
    }),
    ("expenses-payees-no-prior", |s| {
        dates_scene(s, (2024, 12, 1), (2025, 6, 30));
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-payees-tags", |s| {
        home_scene(s);
        for b in s.data.bills.iter_mut().filter(|b| b.payee == "Costco") {
            b.tags = vec!["bulk".into(), "family".into()];
        }
        s.toggle_tag_filter("bulk");
        s.toggle_tag_filter("family");
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-payees-empty-drill", |s| {
        home_scene(s);
        for b in s.data.bills.iter_mut().filter(|b| b.payee == "Tunes") {
            b.payee = "Tunes Family".into();
        }
        s.expenses.payee = Some("tunes".into());
    }),
    ("expenses-payees-overflow", |s| {
        home_scene(s);
        if let Some(c) = crate::model::currency::Currency::by_code("CHF") {
            s.data.set_currency(c);
        }
        for b in s.data.bills.iter_mut().filter(|b| b.payee == "Fresh Market") {
            b.payee = "Fresh Market & Delicatessen of the Willamette Valley Co-operative".into();
        }
        s.set_spending_period(Choice::Last12);
        s.expenses.lower = super::Lower::Payees;
    }),
    ("expenses-period-menu", |s| {
        home_scene(s);
        s.expenses.period_menu = true;
    }),
    ("expenses-period-rolling", |s| {
        home_scene(s);
        s.set_spending_period(Choice::Last12);
    }),
    ("expenses-period-comparison", |s| {
        home_scene(s);
        s.set_spending_period(Choice::Last12);
        s.expenses.period_info = true;
    }),
    ("expenses-period-dates", |s| {
        home_scene(s);
        s.expenses.last_dates = Some(Period { from: Date::new(2026, 9, 1).unwrap_or(s.today), to: s.today });
        s.open_choose_dates();
    }),
    ("expenses-period-invalid", |s| {
        home_scene(s);
        s.expenses.last_dates = Some(Period { from: Date::new(2026, 9, 1).unwrap_or(s.today), to: Date::new(2026, 8, 20).unwrap_or(s.today) });
        s.open_choose_dates();
    }),
    ("expenses-period-empty", |s| dates_scene(s, (2024, 1, 1), (2024, 3, 31))),
    ("expenses-period-full-months", |s| {
        home_scene(s);
        s.set_spending_period(Choice::Last12Full);
    }),
    ("expenses-period-fixed", |s| {
        dates_scene(s, (2026, 9, 1), (2026, 11, 20));
        // The next day: a fixed range doesn't move.
        s.today = s.today.add_days(1);
    }),
    ("expenses-period-one-day", |s| dates_scene(s, (2026, 11, 19), (2026, 11, 19))),
    // The latest bill just added to dates with no bill (Astra round 3, 10).
    ("expenses-period-outside", |s| {
        dates_scene(s, (2026, 11, 18), (2026, 11, 18));
        s.expenses.outside = s.data.bills.iter().filter(|b| b.date <= s.today).max_by_key(|b| b.date).map(|b| b.id);
    }),
    ("expenses-period-leap", |s| {
        // Feb 29, 2028 through today, on a book whose today is in 2028.
        home_scene(s);
        s.today = Date::new(2028, 3, 15).unwrap_or(s.today);
        s.set_spending_period(Choice::Dates(Period { from: Date::new(2028, 2, 29).unwrap_or(s.today), to: s.today }));
    }),
    ("expenses-period-no-prior", |s| dates_scene(s, (2024, 12, 1), (2025, 6, 30))),
    ("expenses-period-first-month", |s| {
        home_scene(s);
        s.today = Date::new(2025, 6, 20).unwrap_or(s.today);
        s.set_spending_period(Choice::Last12);
    }),
    ("expenses-period-tags", |s| {
        home_scene(s);
        let ids: Vec<BillId> = s.data.bills.iter().filter(|b| b.payee == "Costco").map(|b| b.id).collect();
        for b in s.data.bills.iter_mut().filter(|b| ids.contains(&b.id)) {
            b.tags.push("bulk".into());
        }
        s.set_spending_period(Choice::Last12);
        s.toggle_tag_filter("bulk");
    }),
    ("expenses-period-utilities", |s| {
        home_scene(s);
        s.set_spending_period(Choice::Last12);
        s.set_expense_scope(Scope::Utilities);
    }),
    ("expenses-period-refund", |s| {
        home_scene(s);
        let other = s.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id);
        if let Some(category) = other {
            let date = Date::new(2026, 10, 3).unwrap_or(s.today);
            s.data.add_bill(crate::model::expenses::BillInput { date, category, amount: crate::model::Money::from_cents(-2_500), payee: "Hardware refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        }
        dates_scene_keep(s, (2026, 10, 1), (2026, 10, 3));
    }),
    ("expenses-period-long", |s| dates_scene(s, (2023, 12, 1), (2026, 11, 30))),
    ("expenses-period-date-incomplete", |s| {
        home_scene(s);
        s.open_choose_dates();
        if let Some(f) = &mut s.expenses.dates {
            f.to = crate::ui::DateDraft::default();
            f.to.validate();
        }
    }),
    ("expenses-period-filter-empty", |s| {
        home_scene(s);
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.date.year() == 2025 && b.payee == "Costco") {
            b.tags.push("warehouse".into());
        }
        s.set_spending_period(Choice::Last12Full);
        s.toggle_tag_filter("warehouse");
    }),
    ("expenses-period-rollover", |s| {
        home_scene(s);
        s.set_spending_period(Choice::Last12);
        s.today = s.today.add_days(1);
    }),
    ("expenses-ledger", |s| {
        // There are tags to manage, though none apply to this year's bills.
        demo_scene(s);
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.date.year() == s.today.year() - 1) {
            b.tags.push("reimbursable".into());
        }
    }),
    ("expenses-hover", |s| {
        demo_scene(s);
        s.expenses.hover = Some(2);
    }),
    ("expenses-search", |s| {
        tagged_scene(s);
        s.expenses.search = rune::TextEdit::new("Costco");
    }),
    ("expenses-breakdown", |s| {
        demo_scene(s);
        s.expenses.utilities_expanded = true;
    }),
    ("expenses-empty", |s| *s = App::scene(Data::new_file(), Route::Expenses)),
    ("expenses-extreme", |s| *s = App::scene(demo::extreme(), Route::Expenses)),
    ("expenses-utilities", |s| {
        demo_scene(s);
        s.expenses.scope = Scope::Utilities;
    }),
    ("expenses-2025", |s| {
        demo_scene(s);
        s.expenses.period = Some(Choice::Year(2025));
    }),
    ("expenses-2024", |s| {
        // Tracking began in December: a thin year with nothing before it to compare with.
        demo_scene(s);
        s.expenses.period = Some(Choice::Year(2024));
    }),
    ("expenses-new-year", |s| {
        // January 2027 before any 2027 bill is logged: a year with no bills.
        demo_scene(s);
        s.today = Date::new(2027, 1, 4).unwrap_or(s.today);
    }),
    ("expenses-add", |s| {
        demo_scene(s);
        s.open_add_bill();
    }),
    ("expenses-add-next", |s| {
        // The dialog after saving one bill: ready for the next, with the date kept.
        demo_scene(s);
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form {
            f.category = s.data.categories.iter().find(|c| c.name == "Water").map(|c| c.id);
            f.amount.set_text("54.20");
            f.payee.set_text("Municipal Water");
        }
        s.submit_bill_form_and_stay();
    }),
    ("expenses-add-category", |s| {
        demo_scene(s);
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form { f.category_menu.open(); }
    }),
    ("expenses-add-invalid", |s| {
        demo_scene(s);
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form {
            f.amount.set_text("12.345");
        }
        s.submit_bill_form();
    }),
    ("expenses-edit", |s| {
        demo_scene(s);
        if let Some(id) = s.data.bill_list(2026, Scope::All, None).first().copied() {
            s.open_edit_bill(id);
        }
    }),
    ("expenses-delete", |s| {
        demo_scene(s);
        s.expenses.delete = s.data.bill_list(2026, Scope::All, None).first().copied();
    }),
    ("expenses-categories", |s| {
        demo_scene(s);
        // An unused category (deletable) and an archived one with bills.
        s.data.add_category("Pets", false);
        let old = s.data.categories.iter().find(|c| c.name == "Subscriptions").map(|c| c.id);
        if let Some(id) = old {
            s.data.set_category_archived(id, true);
        }
        s.open_categories();
    }),
    ("expenses-category-edit", |s| {
        demo_scene(s);
        s.open_categories();
        s.open_add_category();
    }),
    ("expenses-tags", |s| {
        // One tag chosen: everything on the screen is its bills, and the third figure is its
        // total across all years.
        tagged_scene(s);
        s.toggle_tag_filter("reimbursable");
    }),
    ("expenses-tags-menu", |s| {
        tagged_scene(s);
        s.toggle_tag_filter("conference");
        s.toggle_tag_filter("kitchen remodel");
        s.expenses.tags_menu = true;
    }),
    ("expenses-tags-none", |s| {
        // The tag has no bills in the year shown.
        tagged_scene(s);
        s.toggle_tag_filter("kitchen remodel");
        s.expenses.period = Some(Choice::Year(2025));
    }),
    ("expenses-add-filled", |s| {
        tag_field_scene(s, &["conference", "reimbursable"], "");
        if let Some(f) = &mut s.expenses.form {
            f.tags.typing.edit.focused = false;
            f.amount.edit.set_caret(f.amount.edit.text.len());
            f.amount.edit.focused = true;
        }
    }),
    ("expenses-add-tags", |s| {
        // The bill dialog's Tags field: one tag already a chip, another being typed, and the
        // list under the field with the match (Tab takes it) and the row that creates.
        tag_field_scene(s, &["conference"], "re");
    }),
    ("expenses-add-tags-create", |s| {
        // What is typed is no tag yet: the list's only row creates it.
        tag_field_scene(s, &["reimbursable"], "client dinner");
    }),
    ("expenses-add-tags-many", |s| {
        // A bill with many tags, one of them as long as a tag can be: the chips wrap inside
        // the field, and the long one is shortened.
        tag_field_scene(s, &["conference", "reimbursable", "kitchen remodel", "client dinner", "the summer house we rent every other year", "tax 2026", "shared with Nora", "one-off"], "");
    }),
    ("expenses-tags-long", |s| {
        // The bill list with tags as chips, one bill carrying a 40-character tag and several
        // more than its column shows.
        tagged_scene(s);
        if let Some(b) = s.data.bills.iter_mut().filter(|b| !b.tags.is_empty()).max_by_key(|b| b.date) {
            b.tags = vec!["the summer house we rent every other year".into(), "reimbursable".into(), "conference".into()];
        }
        // Only tagged bills, so the column is full of them.
        s.toggle_tag_filter("reimbursable");
    }),
    ("expenses-tags-dialog", |s| {
        tagged_scene(s);
        s.open_tags();
    }),
    ("expenses-tag-rename", |s| {
        // Renaming onto a tag that exists: the dialog says the two will merge.
        tagged_scene(s);
        s.open_rename_tag("conference");
        if let Some(TagsDialog::Rename { name, .. }) = &mut s.expenses.tags_dialog {
            name.set_text("reimbursable");
        }
    }),
];

