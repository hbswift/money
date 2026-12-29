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
#[cfg(test)] mod entry_tests;
#[cfg(test)] mod figure_tests;
mod bills;
pub(crate) use bills::reveal_list;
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
pub mod scenes;
pub mod scenes_flow;
pub mod scenes_more;
#[cfg(test)] mod flow_tests;
#[cfg(test)] mod flow_nav_tests;
#[cfg(test)] mod flow_scroll_tests;
mod summary;
mod tables;
pub(crate) mod tag_input;
mod tags;
#[cfg(test)] mod tags_menu_tests;
#[cfg(test)] mod tags_tests;
#[cfg(test)] mod tests;
#[cfg(test)] mod drill_tests;
#[cfg(test)] mod toolbar_tests;
#[cfg(test)] mod wide_tests;

use rune::{Cx, El, Tx, row};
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
    // Off Expenses only a match review opens (never Use an existing bill's list).
    reminder_form::dialogs(s, k, layer, false);
}

/// A category's name as Expenses shows it (archived and unknown marked).
pub fn category_name(d: &Data, id: CategoryId) -> String {
    summary::category_label(d, id)
}
pub use categories::{CategoriesDialog, CategoryForm};
pub use tags::TagsDialog;

use crate::instant::PickNow;
use crate::app::App;
use crate::model::expenses::{Period, Scope};
use crate::model::periods::Choice;
use crate::model::{BillId, CategoryId, Data, Date};
use crate::ui::{EmptyState, Screen, TopBar, buttons, icons, page};

/// Expenses' three views, behind the switch under the toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Spending,
    Budgets,
    Recurring,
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
    pub grid_tab: bool,
    pub payees_tab: bool,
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
        if let Some(d) = &self.drill {
            return Choice::Dates(d.span);
        }
        self.period.unwrap_or(Choice::Year(today.year()))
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
        View::Spending => spending(s, cx, k, layer, add(true)),
        View::Budgets => budgets::view(s, cx, k, layer, add(!s.data.has_targets(s.budget_place().year)), |scope| view_row(s, k, scope)),
        View::Recurring => recurring::view(s, cx, k, layer, add(false), |scope| view_row(s, k, scope)),
    }
}

/// The fixed row under the toolbar: the view switch at the leading edge and the view's own
/// scope at the trailing edge.
fn view_row(s: &App, k: &Kit, scope: Option<El>) -> El {
    let index = match s.expenses.view { View::Spending => 0, View::Budgets => 1, View::Recurring => 2 };
    let switch = SegmentedControl::new(&["Spending", "Budgets", "Recurring bills"], Some(index))
        .label("Expenses view")
        .as_tabs()
        .scrolls(false)
        .width(Some(crate::ui::theme::segments_width(k, &["Spending", "Budgets", "Recurring bills"])))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_expenses_view(match i { 1 => View::Budgets, 2 => View::Recurring, _ => View::Spending }))
        .build(&crate::ui::theme::segments(k))
        .key("expenses/view");
    crate::ui::view_row("expenses/view-row", switch, scope)
}

fn spending(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El) -> Screen {
    let ui = &s.expenses;
    // Under a tag filter every figure, chart, table and the list are computed from the bills
    // it lets through (`Data::tagged`); the period and the scope then apply as always.
    let tagged = ui.tags.is_active().then(|| s.data.tagged(&ui.tags));
    let d = tagged.as_ref().unwrap_or(&s.data);
    period::dates_dialog(s, d, k, layer);
    let layout = crate::ui::Layout::new(s, cx);
    let w = d.window(ui.choice(s.today), s.today);
    let manage = buttons::secondary("Categories").icon(&icons::SLIDERS)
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
    // A budget's month (or a Cash flow month) opened in a book with no bills at all still
    // keeps its chip and its way back over the empty dates (B1 workflow 5).
    if s.data.bills.is_empty()
        && let Some(drill) = &ui.drill
    {
        let w = s.data.window(ui.choice(s.today), s.today);
        let mut sections = vec![bills::budget_line(s, &s.data, k, drill, &[])];
        sections.extend(crate::import::draft_strip(s, k));
        sections.push(period::no_bills(s, k, &w));
        return header.over(crate::ui::page_gapped(k, layout, "expenses", 17.0, sections));
    }
    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Log each bill as you pay it \u{2014} date, category and amount \u{2014} to see what a year of \
             utilities and everything else really costs.",
        )
        .icon(&icons::EXPENSES)
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k);
        let items: Vec<El> = crate::import::post_banner(s, k).into_iter().chain(crate::import::draft_strip(s, k)).chain([empty]).collect();
        return header.over(page(k, layout, "expenses", items));
    }
    let page_w = layout.width;
    let compact = page_w < 682.0;
    let mut sections = Vec::new();
    // What a bill's edit or delete did to a reminder ("… is open again") is said where it
    // was done (a skip, with its Undo, stays on Recurring bills).
    if let Some(st) = s.expenses.status.as_ref().filter(|st| !st.skipped) {
        sections.push(recurring::status_line(k, st));
    }
    sections.extend(crate::import::post_banner(s, k));
    sections.extend(bills::outside_line(s, k));
    // A tag applies to the whole page. Keep the active filter and a way
    // to clear it above all the affected figures, even on empty periods.
    let has = d.has_bills(w.full, ui.scope);
    if !has {
        sections.extend(crate::import::draft_strip(s, k));
    }
    if (ui.tags.is_active() || !has)
        && let Some(menu) = tags::menu(s, k, layer, &w)
    {
        sections.push(row().w_full().gap(10.0).items_center().child(menu)
            .child(rune::text(subtitle.clone()).font(k.ty.ui).color(k.c.text_muted).shrink().wrap()));
    }
    if ui.flow.on {
        if has {
            sections.push(flow::section(s, d, k, &w, layout));
            sections.push(bills::lower(s, d, k, layer, &w, page_w, layout));
        } else {
            sections.push(flow::header(s, k));
            if !w.choice.is_calendar() && !ui.tags.is_active() {
                if let Some(drill) = &ui.drill { sections.push(bills::budget_line(s, d, k, drill, &[])); }
                sections.push(period::no_bills(s, k, &w));
            } else if ui.tags.is_active() {
                sections.push(tags::nothing_tagged(s, k, &w));
            } else {
                sections.push(no_bills_in_year(s, k, w.year().unwrap_or(s.today.year())));
            }
        }
        let gap = if compact { 15.0 } else { 18.0 };
        return header.over(if layout.wide() { layout.page(k, "expenses", layout.gap(), sections) } else { crate::ui::page_gapped(k, layout, "expenses", gap, sections) });
    }
    if !w.choice.is_calendar() && !has && !ui.tags.is_active() {
        // A drill into dates with no bill keeps its chip and its way back (B1 workflow 5).
        if let Some(drill) = &ui.drill {
            sections.push(bills::budget_line(s, d, k, drill, &[]));
        }
        sections.push(period::no_bills(s, k, &w));
        return header.over(crate::ui::page_gapped(k, layout, "expenses", 17.0, sections));
    }
    if !w.choice.is_calendar() && has {
        sections.push(period::date_line(s, d, k, layer, &w, compact));
    }
    sections.push(summary::strip(s, d, k, &w, layout).description(subtitle));
    if has {
        let room = if layout.wide() { (page_w * 0.415).round() }
            else if page_w >= 833.0 { page_w * 1.42 / 2.42 - 16.0 } else { page_w };
        let side_by_side = !layout.wide() && page_w >= 833.0;
        let monthly = summary::monthly(s, d, k, &w, room, layout.size(145.0, 330.0), side_by_side);
        let yoy = tables::year_over_year(s, d, k, layer, &w, layout);
        if layout.wide() {
            let charts = rune::col().key("expenses/charts").gap(layout.gap()).child(monthly.w_full()).child(yoy.w_full());
            let list = bills::lower(s, d, k, layer, &w, page_w - room - layout.gap(), layout);
            sections.push(layout.columns(charts, room, list));
            return header.over(layout.page(k, "expenses", layout.gap(), sections));
        }
        sections.push(if page_w >= 833.0 {
            row().key("expenses/charts").w_full().gap(38.0).items_start()
                .child(monthly.grow(1.42).w(0.0)).child(yoy.grow(1.0).w(0.0))
        } else {
            rune::col().key("expenses/charts").w_full().gap(22.0).child(monthly.w_full()).child(yoy.w_full())
        });
        sections.push(bills::lower(s, d, k, layer, &w, page_w, layout));
    } else if ui.tags.is_active() {
        sections.push(tags::nothing_tagged(s, k, &w));
    } else {
        sections.push(no_bills_in_year(s, k, w.year().unwrap_or(s.today.year())));
    }
    let gap = if w.choice.is_calendar() { 20.0 } else if compact { 15.0 } else { 17.0 };
    header.over(crate::ui::page_gapped(k, layout, "expenses", gap, sections))
}

/// All spending / Utilities only, at the trailing end of the view row: it sets what
/// everything below shows.
fn scope_switch(s: &App, k: &Kit) -> El {
    SegmentedControl::new(&["All spending", "Utilities only"], Some(usize::from(s.expenses.scope == Scope::Utilities)))
        .label("Show")
        .width(Some(crate::ui::theme::segments_width(k, &["All spending", "Utilities only"])))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.set_expense_scope(if i == 1 { Scope::Utilities } else { Scope::All });
        })
        .build(&crate::ui::theme::segments(k))
        .key("expenses/scope")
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
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .action("expenses/year-empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/year-empty")
}

/// `1 bill`, `2 bills`.
fn plural(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{} {noun}s", crate::model::group_thousands(n as u64)) }
}

impl Ui {
    /// A dialog of Expenses' is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.form.is_some() || self.delete.is_some() || self.categories.is_some() || self.tags_dialog.is_some()
            || self.budget_editor.is_some() || self.dates.is_some() || self.reminder_form.is_some() || self.matching.is_some()
            || self.delete_reminder.is_some()
    }
}
