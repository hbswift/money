//! Expenses: the bill log, categories, annual and utility totals, year over year.
//!
//! One scrolling page for the selected year: the headline figures first (total spent and
//! utilities, each against last year), then the monthly chart, year over year by category, the
//! month-by-category grid, and the bill list. A year menu and an "All spending / Utilities"
//! switch above them apply to everything below. Bills are added and edited in a dialog that
//! stays open for the next bill; categories are managed in their own dialog.
//!
//! The arithmetic is in `model::expenses`; this module only lays it out.

mod actions;
mod bill_form;
mod bills;
mod budget_editor;
#[cfg(test)]
mod budget_tests;
mod budget_grid;
pub mod budgets;
mod categories;
mod payees;
pub mod period;
mod summary;
mod tables;
mod tag_input;
mod tags;
#[cfg(test)]
mod tags_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, row};
use rune_kit::{Kit, SegmentedControl, SelectState, TableState};

pub use bill_form::BillForm;
pub use categories::{CategoriesDialog, CategoryForm};
pub use tags::TagsDialog;

use crate::app::{App, Route, Scene};
use crate::model::expenses::{Period, Scope};
use crate::model::periods::Choice;
use crate::model::spending::Window;
use crate::model::{BillId, CategoryId, Data, Date, demo};
use crate::ui::{EmptyState, Screen, TopBar, buttons, icons, page};

/// Expenses' three views, behind the switch under the toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Spending,
    Budgets,
    Recurring,
}

/// A budget's bills shown on Spending: the category (until its chip is removed), the dates,
/// and the category filter there was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drill {
    pub category: CategoryId,
    pub span: Period,
    pub before: Option<CategoryId>,
}

/// Expenses' transient view state.
pub struct Ui {
    /// Budgets: month, year or grid.
    pub budget_view: budgets::BudgetView,
    /// Budgets' year, month and grid page (seeded from Spending on first arrival).
    pub budget_place: Option<budgets::Place>,
    pub budget_year_menu: SelectState,
    pub budget_month_menu: SelectState,
    /// The budget editor, while open.
    pub budget_editor: Option<budget_editor::BudgetEditor>,
    /// A budget's bills on Spending, while shown.
    pub drill: Option<Drill>,
    /// Spending, Budgets or Recurring bills.
    pub view: View,
    /// The Spending period; `None` follows today's calendar year (across New Year too).
    pub period: Option<Choice>,
    /// The period menu is open.
    pub period_menu: bool,
    /// The last dates chosen in Choose dates…, offered again when it reopens.
    pub last_dates: Option<Period>,
    /// The Choose dates dialog, while open.
    pub dates: Option<period::DatesForm>,
    /// "Which dates are compared?" is open.
    pub period_info: bool,
    /// All spending, or utilities only: applies to every figure, the chart, the tables and the
    /// bill list.
    pub scope: Scope,
    /// The bill list's category filter.
    pub category: Option<CategoryId>,
    /// The tag filter: like the year and the scope, it applies to everything on the screen.
    pub tags: crate::model::tags::TagFilter,
    /// The toolbar's Tags menu is open.
    pub tags_menu: bool,
    /// The Tags dialog (list, rename, delete), while open.
    pub tags_dialog: Option<TagsDialog>,
    /// The add / edit bill dialog, while open.
    pub form: Option<BillForm>,
    /// The bill waiting for delete confirmation.
    pub delete: Option<BillId>,
    /// The categories dialog, while open.
    pub categories: Option<CategoriesDialog>,
    /// The add / edit category form (shown while `categories` is `Edit`).
    pub category_form: CategoryForm,
    pub bills: TableState,
    pub grid: TableState,
    pub filter_menu: SelectState,
    /// Text search narrows the bill list only, like its category picker.
    pub search: rune::TextEdit,
    pub utilities_expanded: bool,
    pub comparison: tables::Column,
    pub comparison_menu: SelectState,
    /// The monthly chart's hovered bar.
    pub hover: Option<usize>,
    /// Under the charts: the bill list, or the month-by-category grid.
    pub grid_tab: bool,
    /// Under the charts: the payee ranking (takes the place of both).
    pub payees_tab: bool,
    /// The bill list narrowed to one payee's exact key (the drill from Payees).
    pub payee: Option<String>,
    /// "Find a payee".
    pub payee_search: rune::TextEdit,
    /// The ranking's table (its sort: Spent, high to low first).
    pub payees: TableState,
}

impl Default for Ui {
    fn default() -> Ui {
        let mut bills = TableState::new().key("expenses/bills/table");
        bills.set_sort("date", rune_kit::SortDir::Descending);
        let mut payees = TableState::new().key("expenses/payees/table");
        payees.set_sort("spent", rune_kit::SortDir::Descending);
        Ui {
            budget_view: Default::default(),
            budget_place: None,
            budget_year_menu: SelectState::default(),
            budget_month_menu: SelectState::default(),
            budget_editor: None,
            drill: None,
            view: View::Spending,
            period: None,
            period_menu: false,
            last_dates: None,
            dates: None,
            period_info: false,
            scope: Scope::All,
            category: None,
            tags: Default::default(),
            tags_menu: false,
            tags_dialog: None,
            form: None,
            delete: None,
            categories: None,
            category_form: CategoryForm::default(),
            bills,
            grid: TableState::new().key("expenses/grid/table"),
            filter_menu: SelectState::default(),
            search: Default::default(),
            utilities_expanded: false,
            comparison: Default::default(),
            comparison_menu: Default::default(),
            hover: None,
            grid_tab: false,
            payees_tab: false,
            payee: None,
            payee_search: Default::default(),
            payees,
        }
    }
}

impl Ui {
    /// The period shown (a budget's dates while its bills are shown).
    pub fn choice(&self, today: Date) -> Choice {
        if let Some(d) = self.drill {
            return Choice::Dates(d.span);
        }
        self.period.unwrap_or(Choice::Year(today.year()))
    }
}

fn tagged_scene(s: &mut App) {
    *s = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
}

/// The bill dialog over the tagged demo, its Tags field focused with `chips` and `typing`.
fn tag_field_scene(s: &mut App, chips: &[&str], typing: &str) {
    tagged_scene(s);
    s.open_add_bill();
    if let Some(f) = &mut s.expenses.form {
        f.category = s.data.categories.iter().find(|c| c.name == "Transport").map(|c| c.id);
        f.amount.edit = rune::TextEdit::new("48.50");
        f.payee.edit = rune::TextEdit::new("Metro Rail");
        f.tags.chips = chips.iter().map(|c| (*c).to_owned()).collect();
        f.tags.typing.edit = rune::TextEdit::new(typing);
        f.tags.typing.edit.set_caret(typing.len());
        f.tags.typing.edit.focused = true;
    }
}

/// The designed household (`model::household`): Home's 505 bills, its reminders, receipts and
/// budgets, on Nov 20, 2026.
pub fn home_scene(s: &mut App) {
    *s = App::scene(crate::model::household::household(), Route::Expenses);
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
            r.amount.edit = rune::TextEdit::new(*amount);
            r.cadence = if *yearly { crate::model::budgets::Cadence::Yearly } else { crate::model::budgets::Cadence::Monthly };
        }
    }
}

fn payees_scene(s: &mut App) {
    home_scene(s);
    s.expenses.payees_tab = true;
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

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("expenses", demo_scene),
    ("expenses-spending", home_scene),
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
        set_editor(s, &[("Housing", "3,000", false), ("Transport", "670", false), ("Groceries", "600", false), ("Insurance", "3,200", true), ("Electricity", "120", false), ("Health", "1,200", true), ("Gas", "80", false)]);
    }),
    ("expenses-budget-invalid", |s| {
        budget_scene(s);
        s.open_budget_editor();
        set_editor(s, &[("Gas", "0", false)]);
        s.save_budgets();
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
            s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 11, 18).unwrap_or(s.today), category, amount: crate::model::Money::from_cents(-10_000), payee: "Northern Gas Co.".into(), note: "Refund".into(), tags: Vec::new(), debt: None });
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
    ("expenses-budget-remove-last", |s| {
        budget_scene(s);
        let keep = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id);
        s.data.budgets.retain(|t| Some(t.category) == keep);
        s.open_budget_editor();
        set_editor(s, &[("Gas", "", false)]);
        s.save_budgets();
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
        s.expenses.payees_tab = true;
    }),
    ("expenses-payees-unnamed", |s| {
        home_scene(s);
        for b in &mut s.data.bills {
            b.payee.clear();
        }
        s.expenses.payees_tab = true;
    }),
    ("expenses-payees-spelling", |s| {
        home_scene(s);
        let mut n = 0;
        for b in s.data.bills.iter_mut().filter(|b| b.payee == "Costco" && b.date.year() == 2026) {
            b.payee = [" Costco ", "COSTCO", "Costco"][n % 3].into();
            n += 1;
        }
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.payee == "Shell" && b.date.year() == 2026) {
            b.payee = "Costco Gas".into();
        }
        s.expenses.payees_tab = true;
    }),
    ("expenses-payees-net-refund", |s| {
        home_scene(s);
        let groceries = s.data.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id);
        if let Some(category) = groceries {
            s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 6, 2).unwrap_or(s.today), category, amount: crate::model::Money::from_cents(-60_000), payee: "Pantry Co-op".into(), note: "Membership refund".into(), tags: Vec::new(), debt: None });
            s.data.add_bill(crate::model::expenses::BillInput { date: Date::new(2026, 5, 2).unwrap_or(s.today), category, amount: crate::model::Money::from_cents(4_200), payee: "Pantry Co-op".into(), note: String::new(), tags: Vec::new(), debt: None });
        }
        s.expenses.payees_tab = true;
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
        s.expenses.payees_tab = true;
    }),
    ("expenses-payees-tags", |s| {
        home_scene(s);
        for b in s.data.bills.iter_mut().filter(|b| b.payee == "Costco") {
            b.tags = vec!["bulk".into(), "family".into()];
        }
        s.toggle_tag_filter("bulk");
        s.toggle_tag_filter("family");
        s.expenses.payees_tab = true;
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
        s.expenses.payees_tab = true;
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
            s.data.add_bill(crate::model::expenses::BillInput { date, category, amount: crate::model::Money::from_cents(-2_500), payee: "Hardware refund".into(), note: String::new(), tags: Vec::new(), debt: None });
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
            f.amount.edit = rune::TextEdit::new("54.20");
            f.payee.edit = rune::TextEdit::new("Municipal Water");
        }
        s.submit_bill_form_and_stay();
    }),
    ("expenses-add-invalid", |s| {
        demo_scene(s);
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form {
            f.amount.edit = rune::TextEdit::new("12.345");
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
            name.edit = rune::TextEdit::new("reimbursable");
        }
    }),
];

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    bill_form::dialog(s, k, layer);
    bill_form::delete_dialog(s, k, layer);
    categories::dialog(s, k, layer);
    tags::dialogs(s, k, layer);
    let add = |primary: bool| if primary { buttons::primary("Add bill\u{2026}") } else { buttons::secondary("Add bill\u{2026}") }
        .icon(&icons::PLUS)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/add-bill");
    match s.expenses.view {
        View::Spending => spending(s, cx, k, layer, add(true)),
        View::Budgets => budgets::view(s, cx, k, layer, add(!s.data.has_targets(s.budget_place().year)), |scope| view_row(s, k, scope)),
        View::Recurring => {
            let add = add(true);
            let header = TopBar::new("Expenses").action(add).fixed_row(view_row(s, k, None));
            header.over(page(k, "expenses", []))
        }
    }
}

/// The fixed row under the toolbar: the view switch at the leading edge and the view's own
/// scope at the trailing edge.
fn view_row(s: &App, k: &Kit, scope: Option<El>) -> El {
    let index = match s.expenses.view { View::Spending => 0, View::Budgets => 1, View::Recurring => 2 };
    let switch = SegmentedControl::new(&["Spending", "Budgets", "Recurring bills"], Some(index))
        .label("Expenses view")
        .fit()
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.set_expenses_view(match i { 1 => View::Budgets, 2 => View::Recurring, _ => View::Spending }))
        .build(&crate::ui::theme::segments(k))
        .key("expenses/view");
    row().key("expenses/view-row").w_full().h(30.0).gap(8.0).items_center()
        .child(switch).child(rune::el().grow(1.0)).children(scope)
}

fn spending(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El) -> Screen {
    let ui = &s.expenses;
    // Under a tag filter every figure, chart, table and the list are computed from the bills
    // it lets through (`Data::tagged`); the period and the scope then apply as always.
    let tagged = ui.tags.is_active().then(|| s.data.tagged(&ui.tags));
    let d = tagged.as_ref().unwrap_or(&s.data);
    period::dates_dialog(s, d, k, layer);
    let w = d.window(ui.choice(s.today), s.today);
    let manage = buttons::secondary("Categories\u{2026}").icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_categories())
        .build(k)
        .key("expenses/manage-categories");
    let count = d.bills_in(w.full, ui.scope).count();
    let noun = if ui.scope == Scope::Utilities { "utility bill" } else { "bill" };
    let within = w.in_words();
    let subtitle = if s.data.bills.is_empty() {
        "Log each bill as you pay it".to_owned()
    } else if ui.tags.is_active() {
        let of = s.data.bills_in(w.full, ui.scope).count();
        format!("{count} of {} {within}", plural(of, noun))
    } else {
        format!("{} {within}", plural(count, noun))
    };
    let mut header = TopBar::new("Expenses").subtitle(subtitle.clone());
    let scope = (!s.data.bills.is_empty()).then(|| scope_switch(s, k));
    if !s.data.bills.is_empty() {
        header = header.context(period::picker(s, k, layer));
    }
    let header = header.action(manage).action(add).fixed_row(view_row(s, k, scope));
    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Log each bill as you pay it \u{2014} date, category and amount \u{2014} to see what a year of \
             utilities and everything else really costs.",
        )
        .icon(&icons::EXPENSES)
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k);
        return header.over(page(k, "expenses", [empty]));
    }
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
    let compact = page_w < 682.0;
    let mut sections = Vec::new();
    // A tag applies to the whole page. Keep the active filter and a way
    // to clear it above all the affected figures, even on empty periods.
    let has = d.has_bills(w.full, ui.scope);
    if (ui.tags.is_active() || !has)
        && let Some(menu) = tags::menu(s, k, layer, &w)
    {
        sections.push(row().w_full().gap(10.0).items_center().child(menu)
            .child(rune::text(subtitle.clone()).font(k.ty.ui).color(k.c.text_muted).shrink().wrap()));
    }
    if !w.choice.is_calendar() && !has && !ui.tags.is_active() {
        sections.push(no_bills_in_period(s, k, &w));
        return header.over(crate::ui::page_gapped(k, "expenses", 17.0, sections));
    }
    if !w.choice.is_calendar() && has {
        sections.push(period::date_line(s, d, k, layer, &w, compact));
    }
    sections.push(summary::strip(s, d, k, &w, page_w).description(subtitle));
    if has {
        let monthly = summary::monthly(s, d, k, &w, if page_w >= 833.0 { page_w * 1.42 / 2.42 - 16.0 } else { page_w });
        let yoy = tables::year_over_year(s, d, k, layer, &w);
        sections.push(if page_w >= 833.0 {
            row().key("expenses/charts").w_full().gap(38.0).items_start()
                .child(monthly.grow(1.42).w(0.0)).child(yoy.grow(1.0).w(0.0))
        } else {
            rune::col().key("expenses/charts").w_full().gap(22.0).child(monthly.w_full()).child(yoy.w_full())
        });
        sections.push(bills::lower(s, d, k, layer, &w, page_w));
    } else if ui.tags.is_active() {
        sections.push(tags::nothing_tagged(s, k, &w));
    } else {
        sections.push(no_bills_in_year(s, k, w.year().unwrap_or(s.today.year())));
    }
    let gap = if w.choice.is_calendar() { 20.0 } else if compact { 15.0 } else { 17.0 };
    header.over(crate::ui::page_gapped(k, "expenses", gap, sections))
}

/// All spending / Utilities only, at the trailing end of the view row: it sets what
/// everything below shows.
fn scope_switch(s: &App, k: &Kit) -> El {
    SegmentedControl::new(&["All spending", "Utilities only"], Some(usize::from(s.expenses.scope == Scope::Utilities)))
        .label("Show")
        .segment_size(98.0, 30.0)
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| {
            s.set_expense_scope(if i == 1 { Scope::Utilities } else { Scope::All });
        })
        .build(&crate::ui::theme::segments(k))
        .key("expenses/scope")
}

/// A period with no bills at all (66): what it covers, and two ways on.
fn no_bills_in_period(s: &App, k: &Kit, w: &Window) -> El {
    let message = format!(
        "{} has no bills from {} through {}. Choose another period or log a bill.",
        s.book_name(),
        if w.full.from.year() == w.full.to.year() { format!("{} {}", w.full.from.month_short(), w.full.from.day()) } else { w.full.from.short() },
        w.full.to.short()
    );
    EmptyState::new("No bills for these dates", message)
        .icon(&icons::CALENDAR)
        .before_action("expenses/period-empty-choose", "Choose dates\u{2026}", |s: &mut App, _: &mut Tx| s.open_choose_dates())
        .action_icon(&icons::PLUS)
        .action("expenses/period-empty-add", "Add bill\u{2026}", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/period-empty")
}

/// In place of the chart and tables for a year with no bills (in scope).
fn no_bills_in_year(s: &App, k: &Kit, year: i32) -> El {
    let scope = s.expenses.scope;
    let (title, mut message) = match scope {
        Scope::All => (format!("No bills in {year}"), format!("Bills you log dated {year} show up here.")),
        Scope::Utilities => (
            format!("No utility bills in {year}"),
            format!("Bills in utility categories dated {year} show up here. Switch to All spending to see the rest."),
        ),
    };
    // What last year had come to by the same date, for a sense of what's still to log.
    let cmp = s.data.comparison(year, s.today);
    let last = s.data.total(cmp.last, scope);
    if cmp.to_date && s.data.has_bills(cmp.last, scope) {
        let what = if scope == Scope::Utilities { "utility bills" } else { "bills" };
        message = format!("{message} By {} you had logged {} of {what}.", cmp.last.to.short(), last.format(s.symbol()));
    }
    EmptyState::new(title, message)
        .icon(&icons::EXPENSES)
        .action("expenses/year-empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/year-empty")
}

/// `1 bill`, `2 bills`.
fn plural(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{} {noun}s", crate::model::group_thousands(n as u64)) }
}
