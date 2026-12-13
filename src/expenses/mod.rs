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
mod categories;
mod summary;
mod tables;
mod tag_input;
mod tags;
#[cfg(test)]
mod tags_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, row};
use rune_kit::{Kit, SegmentedControl, Select, SelectOption, SelectState, TableState};

pub use bill_form::BillForm;
pub use categories::{CategoriesDialog, CategoryForm};
pub use tags::TagsDialog;

use crate::app::{App, Route, Scene};
use crate::model::expenses::{Period, Scope};
use crate::model::{BillId, CategoryId, Data, Date, demo};
use crate::ui::{EmptyState, Screen, TopBar, buttons, icons, page};

/// Expenses' transient view state.
pub struct Ui {
    /// The year shown; `None` follows today's year.
    pub year: Option<i32>,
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
    pub year_menu: SelectState,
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
}

impl Default for Ui {
    fn default() -> Ui {
        let mut bills = TableState::new().key("expenses/bills/table");
        bills.set_sort("date", rune_kit::SortDir::Descending);
        Ui {
            year: None,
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
            year_menu: SelectState::default(),
            filter_menu: SelectState::default(),
            search: Default::default(),
            utilities_expanded: false,
            comparison: Default::default(),
            comparison_menu: Default::default(),
            hover: None,
            grid_tab: false,
        }
    }
}

impl Ui {
    /// The year shown.
    pub fn year(&self, today: Date) -> i32 {
        self.year.unwrap_or(today.year())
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

fn demo_scene(s: &mut App) {
    *s = App::scene(demo::data(), Route::Expenses);
}

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("expenses", demo_scene),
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
        s.expenses.year = Some(2025);
    }),
    ("expenses-2024", |s| {
        // Tracking began in December: a thin year with nothing before it to compare with.
        demo_scene(s);
        s.expenses.year = Some(2024);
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
        s.expenses.year = Some(2025);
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
    let ui = &s.expenses;
    // Under a tag filter every figure, chart, table and the list are computed from the bills
    // it lets through (`Data::tagged`); the year and the scope then apply as always.
    let tagged = ui.tags.is_active().then(|| s.data.tagged(&ui.tags));
    let d = tagged.as_ref().unwrap_or(&s.data);
    bill_form::dialog(s, k, layer);
    bill_form::delete_dialog(s, k, layer);
    categories::dialog(s, k, layer);
    tags::dialogs(s, k, layer);
    let year = ui.year(s.today);
    let manage = buttons::secondary("Categories").icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_categories())
        .build(k)
        .key("expenses/manage-categories");
    let add = buttons::primary("Add bill")
        .icon(&icons::PLUS)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/add-bill");
    let count = d.bills_in(Period::year(year), ui.scope).count();
    let noun = if ui.scope == Scope::Utilities { "utility bill" } else { "bill" };
    let subtitle = if s.data.bills.is_empty() {
        "Log each bill as you pay it".to_owned()
    } else if ui.tags.is_active() {
        let of = s.data.bills_in(Period::year(year), ui.scope).count();
        format!("{count} of {} in {year}", plural(of, noun))
    } else {
        format!("{} in {year}", plural(count, noun))
    };
    let mut header = TopBar::new("Expenses").subtitle(subtitle.clone());
    if !s.data.bills.is_empty() {
        let (years, scope) = toolbar(s, k, layer, year);
        header = header.context(years).scope(scope);
    }
    let header = header.action(manage).action(add);
    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Log each bill as you pay it — date, category and amount — to see what a year of \
             utilities and everything else really costs.",
        )
        .icon(&icons::EXPENSES)
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k);
        return header.over(page(k, "expenses", [empty]));
    }
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
    let mut sections = Vec::new();
    // A tag applies to the whole page. Keep the active filter and a way
    // to clear it above all the affected figures, even on empty years.
    if (ui.tags.is_active() || !d.has_bills(Period::year(year), ui.scope))
        && let Some(menu) = tags::menu(s, k, layer, year)
    {
        sections.push(row().w_full().gap(10.0).items_center().child(menu)
            .child(rune::text(subtitle.clone()).font(k.ty.ui).color(k.c.text_muted).shrink().wrap()));
    }
    sections.push(summary::strip(s, d, k, year, page_w).description(subtitle));
    if d.has_bills(Period::year(year), ui.scope) {
        let monthly = summary::monthly(s, d, k, year);
        let yoy = tables::year_over_year(s, d, k, layer, year);
        sections.push(if page_w >= 833.0 {
            row().key("expenses/charts").w_full().gap(38.0).items_start()
                .child(monthly.grow(1.42).w(0.0)).child(yoy.grow(1.0).w(0.0))
        } else {
            rune::col().key("expenses/charts").w_full().gap(22.0).child(monthly.w_full()).child(yoy.w_full())
        });
        sections.push(bills::lower(s, d, k, layer, year, page_w));
    } else if ui.tags.is_active() {
        sections.push(tags::nothing_tagged(s, k, year));
    } else {
        sections.push(no_bills_in_year(s, k, year));
    }
    header.over(page(k, "expenses", sections))
}

/// The year menu and the all / utilities switch (in the toolbar): they set what everything
/// below shows.
fn toolbar(s: &App, k: &Kit, layer: &mut Vec<El>, year: i32) -> (El, El) {
    let ui = &s.expenses;
    let years: Vec<SelectOption> =
        s.data.bill_years(s.today).into_iter().map(|y| SelectOption::new(y.to_string(), y.to_string())).collect();
    let current = year.to_string();
    let year_menu = Select::options("expenses/year", &years)
        .label("Year")
        .current(Some(&current))
        .open_state(&ui.year_menu, |s: &mut App| &mut s.expenses.year_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            if let Ok(y) = id.parse() {
                s.set_expense_year(y);
            }
        })
        .build(k, layer);
    let scope = SegmentedControl::new(&["All spending", "Utilities only"], Some(usize::from(ui.scope == Scope::Utilities)))
        .label("Show")
        .segment_size(98.0, 30.0)
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| {
            s.set_expense_scope(if i == 1 { Scope::Utilities } else { Scope::All });
        })
        .build(&crate::ui::theme::segments(k))
        .key("expenses/scope");
    (year_menu, scope)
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
