//! The bill list for the selected year: newest first, in the kit's virtualised `Table` (smooth
//! with thousands of bills), filterable by category, with Edit / Delete for the selected bill.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::{Cell, Kit, Select, SelectOption, SortDir, Table, TableColumn, TableStyle, TextInput};

use super::summary::{bill_category_summary, bill_split_tooltip, category_label};
use super::Lower;
use crate::instant::PickNow;
use crate::app::App;
use crate::model::expenses::Scope;
use crate::model::spending::SpendingBundle;
use crate::model::{BillId, CategoryId, Data};
use crate::ui::{self, MoneyText, badges, icons, theme};

/// Rows shown before the list scrolls.
const VISIBLE_ROWS: usize = 12;

/// The table's row id for a bill, and back.
pub fn row_id(id: BillId) -> String {
    format!("bill-{id}")
}

pub fn parse_row_id(s: &str) -> Option<BillId> {
    s.strip_prefix("bill-")?.parse().ok().map(BillId)
}

/// The selected bill, if it is in the list shown.
#[cfg(test)]
pub fn selected(s: &App, shown: &[BillId]) -> Option<BillId> {
    s.expenses.bills.cursor().filter(|id| s.expenses.bills.is_selected(id)).and_then(parse_row_id).filter(|id| shown.contains(id))
}

fn selected_in(s: &App, shown: &[(BillId, usize)]) -> Option<BillId> {
    s.expenses.bills.cursor().filter(|id| s.expenses.bills.is_selected(id)).and_then(parse_row_id).filter(|id| shown.iter().any(|(b, _)| b == id))
}

/// Show the first few bills and the controls above them, moving only as far as needed.
pub(crate) fn reveal_list(tx: &mut Tx) {
    tx.scroll_to_y("expenses/bills/table/viewport-scroll-area/viewport", 0.0);
    reveal_list_page(tx);
}

/// Show a selected bill in the table and bring it into view on the page.
pub(crate) fn reveal_selected(row: String, tx: &mut Tx) {
    reveal_list_page(tx);
    tx.scroll_into_view_in("expenses/page", "expenses/bills/selected");
    tx.scroll_key_to(row, 0.0);
}

fn reveal_list_page(tx: &mut Tx) {
    for key in ["expenses/bills/preview", "expenses/bills/none", "expenses/period-empty", "expenses/lower/head"] {
        tx.scroll_into_view_in("expenses/page", key);
    }
}

/// The list and the grid share the year, scope and tag choices. Category
/// and free-text filters are local to the list.
pub fn lower(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, b: &SpendingBundle, width: f32, layout: crate::ui::Layout) -> El {
    let w = &b.window;
    let within = w.in_words();
    let ui = &s.expenses;
    let compact = width < 682.0;
    let grid_label = if ui.scope == Scope::Utilities { "Utilities by month" } else { "Month by category" };
    let labels = ["Bills", grid_label, "Payees", "Receipts"];
    let tabs = rune_kit::SegmentedControl::new(&labels, Lower::ALL.iter().position(|t| *t == ui.lower))
        .width(Some(theme::segments_width(k, &labels)))
        .label("Show").as_tabs().scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_lower_tab(i))
        .build(&theme::segments(k)).key("expenses/lower-tabs");
    let mut import_btn = rune_kit::Button::new("Import CSV").variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small).icon(&icons::IMPORT)
        .disabled(s.read_only());
    if s.read_only() {
        import_btn = import_btn.help(crate::import::NEWER);
    }
    let import_btn = import_btn
        .on_press(|s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .build(k).key("expenses/import-csv");
    let export = rune_kit::Button::new("Export CSV").variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small).icon(&icons::FILE)
        .disabled(s.read_only());
    let export = if s.read_only() { export.help(crate::csv::NEWER) } else { export };
    let export = export.on_press(|s: &mut App, _: &mut Tx| {
            let from = match s.expenses.lower {
                Lower::Payees => crate::csv::Origin::Payees,
                Lower::Grid => crate::csv::Origin::Grid,
                Lower::Bills | Lower::Receipts => crate::csv::Origin::Bills,
            };
            s.open_csv_export(Some(from));
        })
        .build(k).key("expenses/export-csv");
    let csv_btns = row().key("expenses/csv-buttons").gap(8.0).items_center().child(import_btn).child(export);
    // Payees has no Tags control, so it takes no room there.
    let tags = (!ui.tags.is_active() && ui.lower != Lower::Payees).then(|| super::tags::menu(s, k, layer, w)).flatten();
    // Wide: one row (tabs, count, spacer, filters, Import CSV + Export CSV). Compact: tabs and
    // CSV buttons on the first line, the count and filters on the second (77), as they are beside
    // the charts when one line can't hold them.
    let beside = layout.wide() && !ui.flow.on;
    // The review's button is here only when the view row has no room for it.
    let unusual = super::unusual::narrow_button(k, layout);
    let two_lines = compact || unusual.is_some() || (ui.lower != Lower::Grid && one_line_width(d, k, b.count, ui, &labels, tags.is_some()) > width);
    let lay = |count: Option<El>, controls: Vec<El>| -> El {
        if two_lines {
            col().key("expenses/lower/head").w_full().gap(8.0)
                .child(row().w_full().gap(12.0).items_center().child(tabs.clone()).child(el().grow(1.0)).child(csv_btns.clone()))
                .child(row().w_full().gap(12.0).items_center().flex_wrap().justify_end().children(count).children(unusual.clone()).child(el().grow(1.0))
                    .child(row().gap(12.0).items_center().children(controls)))
        } else {
            row().key("expenses/lower/head").w_full().gap(12.0).items_center().flex_wrap().child(tabs.clone()).children(count)
                .child(el().grow(1.0)).child(row().gap(12.0).items_center().children(controls)).child(csv_btns.clone())
        }
    };
    if ui.lower == Lower::Receipts {
        let list = s.receipt_list();
        let mut controls = vec![filter(s, d, k, layer, &b.used_categories)];
        controls.extend(super::tags::menu(s, k, layer, w));
        controls.push(super::receipts_tab::export_button(k, &list));
        let controls = row().gap(12.0).items_center().children(controls);
        let head = if compact || unusual.is_some() {
            col().key("expenses/lower/head").w_full().gap(8.0).child(row().w_full().items_center().child(tabs).child(el().grow(1.0)).children(unusual)).child(row().w_full().child(el().grow(1.0)).child(controls))
        } else {
            row().key("expenses/lower/head").w_full().gap(12.0).items_center().child(tabs).child(el().grow(1.0)).child(controls)
        };
        return col().key("expenses/lower").w_full().gap(24.0).child(head).child(super::receipts_tab::body(s, d, k, w, &list, layout));
    }
    let strip = crate::import::draft_strip(s, k);
    let lower = |head: El, body: El| {
        let list = col().w_full().gap(8.0).child(head).child(body);
        let wrap = col().key("expenses/lower").w_full().gap(ui::SECTION_PAD).children(strip).child(list);
        if beside { wrap } else { wrap.pt(ui::SECTION_PAD).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak) }
    };
    if ui.lower == Lower::Payees {
        let ranking = super::payees::ranking(s, d, w);
        let count = text(super::payees::count_words(&ranking)).font(k.ty.small).color(k.c.text_muted).single_line();
        let head = lay(Some(count), vec![filter(s, d, k, layer, &b.used_categories), super::payees::search(s, k)]);
        let body = super::payees::list(s, d, k, w, ranking, width, layout);
        return lower(head, body);
    }
    let (head, body) = if ui.lower == Lower::Grid {
        (lay(None, tags.into_iter().collect()), super::tables::grid(s, d, k, w, width, layout))
    } else {
        let rows = ui.caches.bill_rows.get_or_compute(
            (s.data_revision, w.full, ui.scope, ui.tags.clone(), ui.category, ui.search.text.clone(), ui.payee.clone(), ui.linked_only),
            || {
                let tags_active = ui.tags.is_active();
                let payee_key = ui.payee.as_deref();
                let linked_only = ui.linked_only;
                s.data.matching_bill_indices(w.full, ui.scope, ui.category, &ui.search.text, |bill| {
                    (!tags_active || ui.tags.matches(bill))
                        && (!linked_only || bill.debt.is_some())
                        && payee_key.is_none_or(|k| crate::model::payees::key(&bill.payee) == k)
                })
            },
        );
        let current = selected_in(s, &rows);
        let count = crate::model::book::plural(rows.len(), "bill");
        let order = if ui.bills.sort() == Some(("date", SortDir::Ascending)) { "oldest first" } else { "newest first" };
        let count_el = (ui.payee.is_none()).then(|| text(count.clone()).font(k.ty.small).color(k.c.text_muted)
            .label(format!("{count} {within} \u{b7} {order}")).single_line());
        let mut controls = vec![filter(s, d, k, layer, &b.used_categories)];
        controls.extend(tags);
        controls.push(search(s, k));
        let mut head = lay(count_el, controls);
        if let Some(key) = &ui.payee {
            let ids: Vec<BillId> = rows.iter().map(|(id, _)| *id).collect();
            head = col().w_full().gap(12.0).child(head).child(super::payees::drill_line(s, d, k, key, &ids));
        }
        if ui.linked_only {
            head = col().w_full().gap(12.0).child(head).child(row().w_full().gap(12.0).items_center()
                .child(crate::ui::chip::Chip::new("Linked loan bills").on_remove("expenses/linked-chip/remove", |s: &mut App, _: &mut Tx| s.expenses.linked_only = false).build(k).key("expenses/linked-chip")));
        }
        if let Some(drill) = &ui.drill {
            let ids: Vec<BillId> = rows.iter().map(|(id, _)| *id).collect();
            head = col().w_full().gap(12.0).child(head).child(budget_line(s, d, k, drill, &ids));
        }
        let mut list = col().w_full().gap(8.0);
        if rows.is_empty() {
            let what = ui.category.and_then(|c| d.category(c)).map_or("bills".to_owned(), |c| format!("{} bills", c.name));
            let tagged = if ui.tags.is_active() { format!(" tagged {}", ui.tags.words()) } else { String::new() };
            let matching = if ui.search.text.is_empty() { String::new() } else { format!(" matching \u{201c}{}\u{201d}", ui.search.text.trim()) };
            let words = match &ui.payee {
                Some(_) => "No bills for this payee in this period.".to_owned(),
                None => format!("No {what}{tagged}{matching} {within}."),
            };
            list = list.child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap().key("expenses/bills/none").py(16.0));
        } else {
            list = list.child(table(s, k, &rows, current, b.has_tags_in_period, width, layout));
        }
        let mut hint = row().w_full().items_center().gap(8.0)
            .child(text("Double-click a bill or press Return to edit.")
                .font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0).grow(1.0));
        if let Some(cat_id) = ui.category.filter(|&id| {
            ui.payee.is_none()
                && (b.used_categories.contains(&id) || b.categories.iter().any(|r| r.category == id))
        }) {
            let name = category_label(d, cat_id);
            let _looking = crate::ui::edits::looking();
            hint = hint.child(
                ui::buttons::section_action("See trend")
                    .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                        s.open_trend_from_spending(
                            crate::model::spending_trend::TrendSubject::Category(
                                crate::model::spending_trend::TrendCategory::Category(cat_id),
                            ),
                            tx,
                        );
                    }))
                    .build(k)
                    .label(format!("See spending trend for {name}"))
                    .key("expenses/bills/category-trend"),
            );
        }
        // Edit and Delete are always under the list, off until a bill is chosen: in the header
        // they would wrap it, moving the rows from under a double-click.
        hint = hint.child(actions(k, current));
        (head, list.child(hint))
    };
    lower(head, body)
}

/// What the list's controls take on one line beside the charts (the kit's button and field
/// sizes, checked against the drawn ones in `wide_tests`). The count is measured at its widest
/// for the period and a selected bill isn't in it, so neither typing a search nor choosing a
/// bill moves the list.
fn one_line_width(d: &Data, k: &Kit, bill_count: usize, ui: &super::Ui, tabs: &[&str], tags: bool) -> f32 {
    use crate::ui::layout::text_width;
    let bills = bill_count.to_string().len();
    let count = match ui.payee {
        Some(_) if ui.lower != Lower::Payees => 0.0,
        _ => text_width(&format!("{} {}", "0".repeat(bills), if ui.lower == Lower::Payees { "payees" } else { "bills" }), k.ty.small) + 12.0,
    };
    let category = ui.category.map_or_else(|| "All categories".to_owned(), |c| category_label(d, c));
    let filter = (text_width(&category, k.ty.ui) + 32.0).min(FILTER_MAX_W);
    let tags = if tags { super::tags::MENU_W + 12.0 } else { 0.0 };
    theme::segments_width(k, tabs) + count + filter + tags + SEARCH_WIDTH + IMPORT_W + 8.0 + EXPORT_W + 4.0 * 12.0
}

pub(super) const SEARCH_WIDTH: f32 = 156.0;
const FILTER_MAX_W: f32 = 186.0;
const IMPORT_W: f32 = 104.0;
const EXPORT_W: f32 = 104.0;

/// A drill's line: a budget's (the category chip, removable; the dates; the way back to
/// Budgets) or a Cash flow month's (its dates as a chip whose removal puts Spending back).
pub fn budget_line(s: &App, d: &Data, k: &Kit, drill: &super::Drill, ids: &[BillId]) -> El {
    let utilities = d.utility_id_set();
    let sum: crate::model::Money = ids
        .iter()
        .filter_map(|id| d.bill(*id))
        .filter_map(|b| b.visible_amount(s.expenses.scope, s.expenses.category, &utilities))
        .sum();
    let mut line = row().key("expenses/budget-line").w_full().gap(12.0).items_center().flex_wrap();
    let dates = crate::model::periods::range_words(drill.span);
    let Some(category) = drill.category else {
        return line.child(crate::ui::chip::Chip::new(dates.clone()).max_width(260.0)
                .on_remove("expenses/drill-dates/remove", crate::instant::switching(|s: &mut App, _: &mut Tx| s.end_drill()))
                .build(k).key("expenses/drill-dates").label(dates))
            .child(text(format!("{}  \u{b7}  {}", crate::model::book::plural(ids.len(), "bill"), sum.format(s.money_fmt()))).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line());
    };
    if s.expenses.category == Some(category) {
        let name = category_label(d, category);
        line = line.child(crate::ui::chip::Chip::new(name.clone()).max_width(220.0)
            .on_remove("expenses/budget-chip/remove", |s: &mut App, _: &mut Tx| s.clear_bill_category())
            .build(k).key("expenses/budget-chip").label(name));
    }
    line.child(text(dates).font(k.ty.ui).color(k.c.text_muted).single_line())
        .child(text(format!("{}  \u{b7}  {}", crate::model::book::plural(ids.len(), "bill"), sum.format(s.money_fmt()))).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line())
        .child(el().grow(1.0))
        .child(ui::buttons::back(k, "Budgets", crate::instant::switching(App::leave_drill))
            .label("Back to budgets").key("expenses/budget-back").mr(ui::buttons::BACK_END))
}

fn actions(k: &Kit, current: Option<BillId>) -> El {
    row().items_center().gap(4.0)
        .child(ui::buttons::row_edit("Edit").disabled(current.is_none() || crate::ui::edits::locked())
            .on_press(move |s: &mut App, tx: &mut Tx| {
                if let Some(id) = current { s.open_edit_bill_focused(id, tx); }
            }).build(k).key("expenses/bills/edit"))
        .child(ui::buttons::build_danger(
            ui::buttons::row_danger("Delete").disabled(current.is_none() || crate::ui::edits::locked())
                .on_press(move |s: &mut App, _: &mut Tx| {
                    if let Some(id) = current { s.ask_delete_bill(id); }
                }),
            k,
        ).key("expenses/bills/delete"))
}

fn search(s: &App, k: &Kit) -> El {
    let search = TextInput::new(&s.expenses.search).width(Some(SEARCH_WIDTH)).height(32.0).label("Search bills")
        .placeholder("Search bills").leading_icon(&icons::SEARCH).leading_icon_size(16.0)
        .on_edit(|s: &mut App| &mut s.expenses.search)
        .on_change(|s: &mut App, _: &mut Tx| s.expenses.bills.clear_selection());
    let search = if s.expenses.search.text.is_empty() { search } else {
        search.clear_button().on_action(|s: &mut App, tx: &mut Tx| {
            s.clear_bill_search();
            tx.focus("expenses/bills/search", false);
        })
    };
    search.build(k).key("expenses/bills/search")
}

/// The category filter: all categories, or one of those in scope with bills this year.
fn filter(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, used: &[CategoryId]) -> El {
    let ui = &s.expenses;
    let mut options = vec![SelectOption::new("all", "All categories")];
    options.extend(
        d.categories
            .iter()
            .filter(|c| used.contains(&c.id) || Some(c.id) == ui.category)
            .filter(|c| ui.scope == Scope::All || c.utility)
            .map(|c| SelectOption::new(c.id.to_string(), category_label(d, c.id))),
    );
    let current = ui.category.map_or("all".to_owned(), |c| c.to_string());
    let mut look = k.clone();
    look.c.text_base = k.c.text_muted;
    look.ty.ui_medium = k.ty.ui;
    Select::options("expenses/bills/filter", &options)
        .label("Category")
        .current(Some(&current))
        .open_state(&ui.filter_menu, |s: &mut App| &mut s.expenses.filter_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.expenses.category = id.parse().ok().map(CategoryId);
            s.expenses.flow.category_from = None;
        })
        .build(&look, layer).max_w(FILTER_MAX_W)
}

/// `width`: the room the table has, which the Tags column gives way to in a narrow window
/// so the amounts stay in view.
fn table(s: &App, k: &Kit, matched: &Rc<Vec<(BillId, usize)>>, picked: Option<BillId>, has_tags: bool, width: f32, layout: crate::ui::Layout) -> El {
    let asc = s.expenses.bills.sort() == Some(("date", SortDir::Ascending));
    let count = matched.len();
    let idx_at = move |rows: &[(BillId, usize)], i: usize| -> Option<usize> {
        let pos = if asc { count.checked_sub(i + 1)? } else { i };
        rows.get(pos).map(|(_, j)| *j)
    };
    let style = TableStyle {
        row_height: 44.0, header_height: 32.0, cell_pad: 4.0, font: k.ty.ui,
        header_font: k.ty.small_medium, text: k.c.text_base, selected: theme::selected(k),
        rule: k.c.border_weak, ..theme::table_style(k)
    };
    let visible = count.min(layout.size(VISIBLE_ROWS as f32, 20.0) as usize);
    let height = style.header_height + style.row_height * visible as f32 + 2.0;
    let kit = k.clone();
    let chosen = theme::selected_inks(k);
    let picked_idx = picked.and_then(|id| {
        let pos = matched.iter().position(|(b, _)| *b == id)?;
        Some(if asc { count - 1 - pos } else { pos })
    });
    let symbol = s.money_fmt().to_owned();
    let (cells, ids_of) = (matched.clone(), matched.clone());
    // A tag from another year should still be manageable, without
    // reserving a whole column for empty cells. Keep columns stable
    // while typing in Search or narrowing to one category.
    let tagged = width >= 545.0 && (has_tags || s.expenses.tags.is_active() && s.data.bills_in(s.expenses.choice(s.today).resolve(s.today), s.expenses.scope).any(|b| !b.tags.is_empty()));
    let category_weight = if width < 740.0 || tagged { 0.74 } else { 1.28 };
    let table = Table::new(
        |s: &App| &s.expenses.bills,
        |s: &mut App| &mut s.expenses.bills,
        move |_: &App| count,
        move |s: &App, i| Cow::Owned(idx_at(&ids_of, i).and_then(|j| s.data.bills.get(j)).map(|b| row_id(b.id)).unwrap_or_default()),
    )
    .name("Bills").style(style)
    .column(TableColumn::new("date", "Date").width(if width > 780.0 { 146.0 } else { 104.0 }).min(90.0).sortable())
    .column(TableColumn::new("detail", "Payee").flex(1.0).min(78.0))
    .column(TableColumn::new("category", "Category").flex(category_weight).min(70.0));
    // The chips yield space to the amount as the window narrows.
    let table = if tagged {
        table.column(TableColumn::new("tags", "Tags").width((width * 0.19).clamp(80.0, 165.0)).min(66.0))
    } else { table };
    // Only once the book has a receipt, and then on every row, so nothing moves between bills.
    let table = if s.data.bills.iter().any(|b| !b.files.is_empty()) {
        table.column(TableColumn::new("files", "").label("Receipts").width(28.0).min(28.0).resizable(false))
    } else { table };
    let amount_w = if width >= 740.0 { 125.0 } else { 93.0 };
    let amount_min = 84.0;
    let cell_w = s.expenses.bills.column_width("amount").unwrap_or(amount_w).max(amount_min) - 2.0 * style.cell_pad;
    let scope = s.expenses.scope;
    let cat_filter = s.expenses.category;
    let utilities = Rc::new(s.data.utility_id_set());
    let table = table
    .column(TableColumn::new("amount", "Amount").width(amount_w).min(amount_min).align(Align::End))
    .column(TableColumn::new("open", "").label("Edit bill").width(32.0).min(32.0).resizable(false))
    .cell(move |s: &App, i, column| {
        let Some(b) = idx_at(&cells, i).and_then(|j| s.data.bills.get(j)) else { return Cell::text("") };
        match column {
            "date" => Cell::text(b.date.short()),
            "category" => {
                let summary = bill_category_summary(&s.data, b);
                if let Some(tip) = bill_split_tooltip(&s.data, b, symbol.as_fmt()) {
                    let k = if picked == Some(b.id) { &chosen } else { &kit };
                    Cell::el(text(summary).font(k.ty.ui).color(k.c.text_base).single_line().truncate().help(tip))
                } else {
                    Cell::text(summary)
                }
            }
            "detail" => {
                let badge_cat = cat_filter
                    .filter(|&c| b.has_category(c))
                    .or_else(|| {
                        (scope == Scope::Utilities)
                            .then(|| b.parts().find(|(c, _)| utilities.contains(c)).map(|(c, _)| c))
                            .flatten()
                    })
                    .unwrap_or(b.category);
                let badge_name = category_label(&s.data, badge_cat);
                let summary = bill_category_summary(&s.data, b);
                let payee = if b.payee.is_empty() { &summary } else { &b.payee };
                let mut lead = col().w(0.0).min_w(0.0).grow(1.0)
                    .child(text(payee.clone()).font(kit.ty.ui_medium).color(kit.c.text_base).single_line().truncate().help_when_truncated(payee.clone()));
                let pays = b.debt.map(|d| format!("Pays {}", s.data.debt_label(d)));
                let second = match (pays, b.note.is_empty()) {
                    (Some(p), true) => Some(p),
                    (Some(p), false) => Some(format!("{p}  \u{b7}  {}", b.note)),
                    (None, false) => Some(b.note.clone()),
                    (None, true) => None,
                };
                if let Some(second) = second {
                    lead = lead.child(text(second.clone()).font(kit.ty.small).color(kit.c.text_muted).single_line().truncate().help_when_truncated(second));
                }
                Cell::el(row().w_full().gap(8.0).items_center().child(badges::bill(&kit, &badge_name, payee).disc(24.0)).child(lead))
            }
            "files" if b.files.is_empty() => Cell::text(""),
            "files" => {
                let k = if picked == Some(b.id) { &chosen } else { &kit };
                let words = crate::model::book::plural(b.files.len(), "receipt");
                Cell::el(icon(&icons::PAPERCLIP, 16.0).color(k.c.icon_muted).label(words.clone()).help(words))
            }
            "open" => {
                let id = b.id;
                Cell::el(row().size(24.0, 24.0).radius(8.0).center().key(format!("expenses/bills/open-{id}"))
                    .cursor(rune::Cursor::Pointer).hover_fill(kit.c.hover).role("button").label("Edit bill")
                    .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_bill_focused(id, tx))
                    .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(kit.c.icon_muted)))
            }
            // Chips, on one line: a long tag shortens with an ellipsis, and what doesn't fit
            // the column is cut at its edge (widen the column, or open the bill, to see all).
            "tags" => {
                if b.tags.is_empty() {
                    Cell::text("")
                } else {
                    let chips = b.tags.iter().map(|t| crate::ui::chip::Chip::<()>::new(t.clone()).shrink_to(48.0).build(&kit).key(format!("tag-{}", crate::model::tags::tag_key(t))));
                    Cell::el(rune::row().w_full().gap(4.0).items_center().clip_rounded(0.0).label(b.tags.join(", ")).help(b.tags.join(", ")).children(chips))
                }
            }
            _ => {
                let k = if picked == Some(b.id) { &chosen } else { &kit };
                let shown = b.visible_amount(scope, cat_filter, &utilities).unwrap_or(b.amount);
                let main = MoneyText::new(shown, symbol.as_fmt()).compact_if_huge().style(k.ty.ui_medium).column(k, cell_w);
                if shown != b.amount {
                    let of_whole = format!("of {}", MoneyText::new(b.amount, symbol.as_fmt()).compact_if_huge().shown());
                    Cell::el(
                        col()
                            .w(cell_w)
                            .items_end()
                            .child(main)
                            .child(
                                text(of_whole.clone())
                                    .font(theme::tabular(k.ty.small))
                                    .color(k.c.text_muted)
                                    .single_line()
                                    .truncate()
                                    .help_when_truncated(of_whole)
                                    .align(Align::End)
                                    .w(cell_w),
                            ),
                    )
                } else {
                    Cell::el(main)
                }
            }
        }
    })
    .on_open(|s: &mut App, id: &str, tx: &mut Tx| {
        if let Some(id) = parse_row_id(id) {
            s.open_edit_bill_focused(id, tx);
        }
    })
    .row({
        let rule = k.c.border_weak;
        move |_, _, r| r.border_sides([0.0, 0.0, 1.0, 0.0], rule)
    })
    .scroll_bar(true)
    .build(s, k)
    .h(height);
    let peek = style.header_height + style.row_height * count.min(3) as f32 + 2.0;
    let (sel_y, sel_h) = picked_idx.map_or((0.0, 0.0), |idx| {
        let scroll_y = (idx.min(count.saturating_sub(visible)) as f32) * style.row_height;
        (style.header_height + idx as f32 * style.row_height - scroll_y, style.row_height + 2.0)
    });
    col().w_full()
        .child(table)
        .child(el().key("expenses/bills/preview").w(0.0).h(peek).absolute(0.0, 0.0).a11y_hidden())
        .child(el().key("expenses/bills/selected").w(0.0).h(sel_h).absolute(0.0, sel_y).a11y_hidden())
}
