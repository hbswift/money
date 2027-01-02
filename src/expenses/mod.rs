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
mod bill_actions;
mod bill_form;
#[cfg(test)] mod entry_tests;
#[cfg(test)] mod figure_tests;
mod bills;
pub(crate) use bills::reveal_list;
mod change;
mod change_actions;
mod change_bills;
mod change_chart;
mod change_detail;
#[cfg(test)] mod change_edge_tests;
mod flow;
mod budget_editor;
#[cfg(test)] mod budget_tests;
mod budget_grid;
pub mod budgets;
mod categories;
pub mod recurring;
#[cfg(test)] mod recurring_tests;
mod reminder_form;
mod payees;
pub mod period;
pub mod receipts_tab;
pub use receipts_tab::Lower;
pub mod scenes;
pub mod scenes_change;
pub mod scenes_flow;
pub mod scenes_more;
pub mod scenes_split;
#[cfg(test)] mod split_tests;
mod trend_actions;
mod trend_breakdown;
mod trend_chart;
mod trend_detail;
mod trends;
pub mod scenes_trends;
#[cfg(test)] mod trend_edge_tests;
#[cfg(test)] mod flow_tests;
#[cfg(test)] mod flow_nav_tests;
#[cfg(test)] mod flow_scroll_tests;
mod subscription_actions;
mod subscription_detail;
mod subscription_dialogs;
#[cfg(test)] mod subscription_tests;
mod subscriptions;
mod unusual;
mod unusual_actions;
mod unusual_chart;
mod unusual_detail;
#[cfg(test)] mod unusual_nav_tests;
#[cfg(test)] mod unusual_tests;
pub mod scenes_unusual;
pub use subscription_actions::Page as RecurringPage;
pub use unusual_actions::{From as UnusualFrom, Page as UnusualPage};
pub(crate) use unusual::after_import_button as unusual_button;
mod summary;
mod spending;
pub mod scenes_subscriptions;
mod split_draft;
pub(crate) mod split_editor;
mod tables;
pub(crate) mod tag_input;
mod tags;
#[cfg(test)] mod tags_drill_tests;
#[cfg(test)] mod tags_menu_tests;
#[cfg(test)] mod tags_tests;
#[cfg(test)] mod tests;
#[cfg(test)] mod drill_tests;
#[cfg(test)] mod toolbar_tests;
#[cfg(test)] mod wide_tests;

use rune::{Cx, El, Tx};
use rune_kit::{Kit, SegmentedControl, SelectState, TableState};

pub use bill_form::{BillForm, FIRST_FIELD};

/// The bill form and its delete confirmation, for screens that open them (the Overview,
/// Saved vs grew).
pub fn shared_dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    bill_form::dialog(s, k, layer);
    bill_form::delete_dialog(s, k, layer);
    recurring_dialogs(s, k, layer);
}

fn recurring_dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    // Away from Reminders only a match review opens (never Use an existing bill's list).
    reminder_form::dialogs(s, k, layer, false);
}

/// A category's name as Expenses shows it (archived and unknown marked).
pub fn category_name(d: &Data, id: CategoryId) -> String {
    summary::category_label(d, id)
}
pub use summary::{bill_category_summary, categories_summary};
pub use categories::{CategoriesDialog, CategoryForm};
#[cfg(test)]
pub use tables::Column;
pub use tags::TagsDialog;

use crate::instant::PickNow;
use crate::app::App;
use crate::model::expenses::{Period, Scope};
use crate::model::periods::Choice;
use crate::model::{BillId, CategoryId, Data, Date};
use crate::ui::{Screen, buttons, icons};
use spending::scope_switch;

/// Expenses' five views, behind the switch under the toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Spending,
    Budgets,
    Recurring,
    WhatChanged,
    Trends,
}

/// Bills shown on Spending for another screen (B1 workflow 5, B2 workflow 2): a budget's
/// (its category, until its chip is removed) or a Cash flow month's (none), under temporary
/// dates. The filters that could hide them are set aside and put back when it ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drill {
    /// The budget's category; `None` for a Cash flow month.
    pub category: Option<CategoryId>,
    pub span: Period,
    pub before: Before,
    /// The budget row or month cell to reveal, and whether the keyboard opened it.
    budget_origin: Option<(String, bool)>,
}

/// Spending's filters before a drill: put back when it ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Before {
    pub category: Option<CategoryId>,
    pub scope: Scope,
    pub tags: crate::model::tags::TagFilter,
    /// The bill search, the exact payee (a Payees drill), the payee search and the lower tab.
    pub search: String,
    pub payee: Option<String>,
    pub payee_search: String,
    pub lower: Lower,
}

/// Expenses' transient view state.
pub struct Ui {
    /// Budgets: month, year or grid.
    pub budget_view: budgets::BudgetView,
    /// Budgets' year, month and grid page (seeded from Spending on first arrival).
    pub budget_place: Option<budgets::Place>,
    /// The Budgets year menu beside the title, while open.
    pub budget_year_menu: bool,
    pub budget_month_menu: SelectState,
    /// The budget editor, while open.
    pub budget_editor: Option<budget_editor::BudgetEditor>,
    /// A budget's bills on Spending, while shown.
    pub drill: Option<Drill>,
    /// Recurring bills: what was just done (Skipped …, with Undo).
    pub status: Option<recurring::Status>,
    /// The pending reminder chosen in "{i} of {n}".
    pub pending_pick: Option<crate::model::ReminderId>,
    pub pending_menu: SelectState,
    pub reminder_filter: recurring::Filter,
    pub reminder_filter_menu: SelectState,
    pub reminder_form: Option<reminder_form::ReminderForm>,
    pub matching: Option<reminder_form::Matching>,
    pub delete_reminder: Option<crate::model::ReminderId>,
    /// Recurring bills' other page.
    pub subscriptions: subscription_actions::State,
    /// Spending's review of unusual purchases.
    pub unusual: unusual_actions::State,
    /// The bill list narrowed to bills linked to a loan (from Cash flow's month detail).
    pub linked_only: bool,
    /// A bill just added on a date the period shown leaves out (B10 workflow 7).
    pub outside: Option<BillId>,
    /// "Find a payee" over the bills to repeat.
    pub suggest_search: rune::TextEdit,
    /// Payee and category of bills opened this session, oldest first (they lead the bills
    /// offered to repeat).
    pub seen_bills: Vec<(String, CategoryId)>,
    /// Spending, Budgets or Recurring bills.
    pub view: View,
    /// The Spending period; `None` follows today's calendar year (across New Year too).
    pub period: Option<Choice>,
    /// The period menu is open.
    pub period_menu: bool,
    /// The Month submenu inside the period menu is open.
    pub period_month_menu: bool,
    /// The last dates chosen in Choose dates, offered again when it reopens.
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
    /// The kit may call the date edit lens on blur after Return closed the form.
    closed_date: crate::ui::DateDraft,
    pub(crate) split_scratch: split_editor::SplitScratch,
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
    /// The focused headline shows its cents. Bar focus survives the pointer leaving.
    pub focused_figure: Option<String>,
    pub focused_month: Option<usize>,
    /// The monthly chart's hovered bar.
    pub hover: Option<usize>,
    /// By category › Flow view state.
    pub flow: flow::State,
    /// What changed? view state.
    pub what_changed: change::State,
    /// Trends view state.
    pub trends: trends::State,
    /// What is under the charts.
    pub lower: Lower,
    /// The bill list narrowed to one payee's exact key (the drill from Payees).
    pub payee: Option<String>,
    /// "Find a payee".
    pub payee_search: rune::TextEdit,
    /// The ranking's table (its sort: Spent, high to low first).
    pub payees: TableState,
    pub(crate) caches: summary::Caches,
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
            budget_year_menu: false,
            budget_month_menu: SelectState::default(),
            budget_editor: None,
            drill: None,
            status: None,
            pending_pick: None,
            pending_menu: SelectState::default(),
            reminder_filter: Default::default(),
            reminder_filter_menu: SelectState::default(),
            reminder_form: None,
            matching: None,
            delete_reminder: None,
            subscriptions: Default::default(),
            unusual: Default::default(),
            linked_only: false,
            outside: None,
            suggest_search: Default::default(),
            seen_bills: Vec::new(),
            view: View::Spending,
            period: None,
            period_menu: false,
            period_month_menu: false,
            last_dates: None,
            dates: None,
            period_info: false,
            scope: Scope::All,
            category: None,
            tags: Default::default(),
            tags_menu: false,
            tags_dialog: None,
            form: None,
            closed_date: Default::default(),
            split_scratch: Default::default(),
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
            focused_figure: None,
            focused_month: None,
            hover: None,
            flow: flow::State::default(),
            what_changed: change::State::default(),
            trends: trends::State::default(),
            lower: Lower::default(),
            payee: None,
            payee_search: Default::default(),
            payees,
            caches: Default::default(),
        }
    }
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    if s.import.open && s.has_import_draft() {
        return crate::import::view(s, cx, k, layer);
    }
    bill_form::dialog(s, k, layer);
    bill_form::delete_dialog(s, k, layer);
    categories::dialog(s, k, layer);
    tags::dialogs(s, k, layer);
    let add = |primary: bool| if primary { buttons::primary("Add bill") } else { buttons::secondary("Add bill") }
        .icon(&icons::PLUS)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/add-bill");
    match s.expenses.view {
        View::Spending if s.expenses.unusual.page != UnusualPage::Closed => unusual::view(s, cx, k, layer, add(true)),
        View::Spending => spending::view(s, cx, k, layer, add(true)),
        View::Budgets => budgets::view(s, cx, k, layer, add(!s.data.has_targets(s.budget_place().year)), |scope| view_row(s, k, scope)),
        View::Recurring if s.expenses.subscriptions.page == RecurringPage::Subscriptions => {
            // The reminder form opens here too (Add reminder, Edit reminder).
            recurring_dialogs(s, k, layer);
            subscriptions::view(s, cx, k, layer, add(true), view_row(s, k, Some(subscriptions::switch(s, k))))
        }
        View::Recurring => recurring::view(s, cx, k, layer, add(false), view_row(s, k, Some(subscriptions::switch(s, k)))),
        View::WhatChanged => change::view(s, cx, k, layer, add(true), |scope| view_row(s, k, scope)),
        View::Trends => trends::view(s, cx, k, layer, add(true), |scope| view_row(s, k, scope)),
    }
}

const VIEWS: [&str; 5] = ["Spending", "Budgets", "Recurring bills", "What changed?", "Trends"];

/// The fixed row under the toolbar: the view switch at the leading edge and the view's own
/// scope at the trailing edge.
fn view_row(s: &App, k: &Kit, scope: Option<El>) -> El {
    let index = match s.expenses.view { View::Spending => 0, View::Budgets => 1, View::Recurring => 2, View::WhatChanged => 3, View::Trends => 4 };
    let switch = SegmentedControl::new(&VIEWS, Some(index))
        .label("Expenses view")
        .as_tabs()
        .scrolls(false)
        .width(Some(crate::ui::theme::segments_width(k, &VIEWS)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_expenses_view(match i { 1 => View::Budgets, 2 => View::Recurring, 3 => View::WhatChanged, 4 => View::Trends, _ => View::Spending }))
        .build(&crate::ui::theme::segments(k))
        .key("expenses/view");
    crate::ui::view_row("expenses/view-row", switch, scope)
}

/// `1 bill`, `2 bills`.
pub(super) fn plural(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{} {noun}s", crate::model::group_thousands(n as u64)) }
}

impl Ui {
    pub fn choice(&self, today: Date) -> Choice {
        self.drill.as_ref().map_or_else(|| self.period.unwrap_or(Choice::Year(today.year())), |d| Choice::Dates(d.span))
    }

    pub fn dialog_open(&self) -> bool {
        self.form.is_some() || self.delete.is_some() || self.categories.is_some() || self.tags_dialog.is_some()
            || self.budget_editor.is_some() || self.dates.is_some() || self.reminder_form.is_some() || self.matching.is_some()
            || self.delete_reminder.is_some() || self.subscriptions.dialog.is_some()
    }
}
