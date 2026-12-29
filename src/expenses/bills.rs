//! The bill list for the selected year: newest first, in the kit's virtualised `Table` (smooth
//! with thousands of bills), filterable by category, with Edit / Delete for the selected bill.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::{Cell, Kit, Select, SelectOption, SortDir, Table, TableColumn, TableStyle, TextInput};

use super::summary::category_label;
use crate::instant::PickNow;
use crate::app::App;
use crate::model::expenses::Scope;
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
pub fn selected(s: &App, shown: &[BillId]) -> Option<BillId> {
    s.expenses.bills.cursor().filter(|id| s.expenses.bills.is_selected(id)).and_then(parse_row_id).filter(|id| shown.contains(id))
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
pub fn lower(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, w: &crate::model::spending::Window, width: f32, layout: crate::ui::Layout) -> El {
    let within = w.in_words();
    let ui = &s.expenses;
    let compact = width < 682.0;
    let grid_label = if ui.scope == Scope::Utilities { "Utilities by month" } else { "Month by category" };
    let tab = if ui.payees_tab { 2 } else { usize::from(ui.grid_tab) };
    let labels = ["Bills", grid_label, "Payees"];
    let tabs = rune_kit::SegmentedControl::new(&labels, Some(tab))
        .label("Show").as_tabs().scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_lower_tab(i))
        .build(&theme::segments(k)).key("expenses/lower-tabs");
    let mut import_btn = rune_kit::Button::new("Import CSV").variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small).icon(&icons::IMPORT)
        .disabled(s.read_only());
    if s.read_only() {
        import_btn = import_btn.help(crate::import::NEWER);
    }
    let mut import_kit = k.clone();
    import_kit.c.text_base = k.c.text_accent;
    import_kit.c.icon_base = k.c.text_accent;
    let import_btn = import_btn
        .on_press(|s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .build(&import_kit).key("expenses/import-csv");
    let export = rune_kit::Button::new("Export CSV").variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small).icon(&icons::FILE)
        .disabled(s.read_only());
    let export = if s.read_only() { export.help(crate::csv::NEWER) } else { export };
    let export = export.on_press(|s: &mut App, _: &mut Tx| {
            let from = if s.expenses.payees_tab { crate::csv::Origin::Payees } else if s.expenses.grid_tab { crate::csv::Origin::Grid } else { crate::csv::Origin::Bills };
            s.open_csv_export(Some(from));
        })
        .build(k).key("expenses/export-csv");
    let csv_btns = row().key("expenses/csv-buttons").gap(8.0).items_center().child(import_btn).child(export);
    // Payees has no Tags control, so it takes no room there.
    let tags = (!ui.tags.is_active() && !ui.payees_tab).then(|| super::tags::menu(s, k, layer, w)).flatten();
    // Wide: one row (tabs, count, spacer, filters, Import CSV + Export CSV). Compact: tabs and
    // CSV buttons on the first line, the count and filters on the second (77), as they are beside
    // the charts when one line can't hold them.
    let beside = layout.wide() && !ui.flow.on;
    let two_lines = compact || (beside && !ui.grid_tab && one_line_width(d, k, w, ui, &labels, tags.is_some()) > width);
    let lay = |count: Option<El>, actions: Option<El>, controls: Vec<El>| -> El {
        if two_lines {
            col().key("expenses/lower/head").w_full().gap(8.0)
                .child(row().w_full().gap(14.0).items_center().child(tabs.clone()).child(el().grow(1.0)).child(csv_btns.clone()))
                .child(row().w_full().gap(14.0).items_center().flex_wrap().children(count).children(actions).child(el().grow(1.0)).children(controls))
        } else {
            row().key("expenses/lower/head").w_full().gap(14.0).items_center().flex_wrap().child(tabs.clone()).children(count).children(actions)
                .child(el().grow(1.0)).child(row().gap(12.0).items_center().children(controls)).child(csv_btns.clone())
        }
    };
    let strip = crate::import::draft_strip(s, k);
    let lower = |gap: f32, head: El, body: El| {
        let list = col().w_full().gap(gap).child(head).child(body);
        if let Some(st) = strip.clone() {
            let wrap = col().key("expenses/lower").w_full().gap(ui::SECTION_PAD).child(st).child(list);
            if beside { wrap } else { wrap.mt(3.0).pt(ui::SECTION_PAD).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base) }
        } else {
            let wrap = col().key("expenses/lower").w_full().child(list);
            if beside { wrap } else { wrap.mt(3.0).pt(19.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base) }
        }
    };
    if ui.payees_tab {
        let ranking = super::payees::ranking(s, d, w);
        let count = text(super::payees::count_words(&ranking)).font(k.ty.small).color(k.c.text_muted).single_line();
        let head = lay(Some(count), None, vec![filter(s, d, k, layer, w), super::payees::search(s, k)]);
        let body = super::payees::list(s, d, k, w, ranking, width, layout);
        return lower(13.0, head, body);
    }
    let (head, body) = if ui.grid_tab {
        (lay(None, None, tags.into_iter().collect()), super::tables::grid(s, d, k, w, width, layout))
    } else {
        let mut ids = d.matching_in(w.full, ui.scope, ui.category, &ui.search.text);
        if let Some(key) = &ui.payee {
            ids = super::payees::drill_ids(d, ids, key);
        }
        if ui.linked_only {
            ids.retain(|id| d.bill(*id).is_some_and(|b| b.debt.is_some()));
        }
        let current = selected(s, &ids);
        let count = crate::model::book::plural(ids.len(), "bill");
        let order = if ui.bills.sort() == Some(("date", SortDir::Ascending)) { "oldest first" } else { "newest first" };
        let count_el = (ui.payee.is_none()).then(|| text(count.clone()).font(k.ty.small).color(k.c.text_muted)
            .label(format!("{count} {within} \u{b7} {order}")).single_line());
        // Beside the charts Edit and Delete stay under the list, off until a bill is chosen: in
        // the header they would wrap it, moving the rows from under a double-click.
        let under = layout.wide();
        let actions_el = (current.is_some() && !under).then(|| actions(k, current));
        let mut controls = vec![filter(s, d, k, layer, w)];
        controls.extend(tags);
        controls.push(search(s, k));
        let mut head = lay(count_el, actions_el, controls);
        if let Some(key) = &ui.payee {
            head = col().w_full().gap(12.0).child(head).child(super::payees::drill_line(s, d, k, key, &ids));
        }
        if ui.linked_only {
            head = col().w_full().gap(12.0).child(head).child(row().w_full().gap(12.0).items_center()
                .child(crate::ui::chip::Chip::new("Linked loan bills").on_remove("expenses/linked-chip/remove", |s: &mut App, _: &mut Tx| s.expenses.linked_only = false).build(k).key("expenses/linked-chip")));
        }
        if let Some(drill) = &ui.drill {
            head = col().w_full().gap(12.0).child(head).child(budget_line(s, d, k, drill, &ids));
        }
        let mut list = col().w_full().gap(8.0);
        if ids.is_empty() {
            let what = ui.category.and_then(|c| d.category(c)).map_or("bills".to_owned(), |c| format!("{} bills", c.name));
            let tagged = if ui.tags.is_active() { format!(" tagged {}", ui.tags.words()) } else { String::new() };
            let matching = if ui.search.text.is_empty() { String::new() } else { format!(" matching \u{201c}{}\u{201d}", ui.search.text.trim()) };
            let words = match &ui.payee {
                Some(_) => "No bills for this payee in this period.".to_owned(),
                None => format!("No {what}{tagged}{matching} {within}."),
            };
            list = list.child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap().key("expenses/bills/none").py(18.0));
        } else {
            list = list.child(table(s, k, &ids, width, layout));
        }
        let mut hint = row().w_full().items_center().gap(8.0)
            .child(text("Select a bill to edit or delete it. Double-click or press Return to edit.")
                .font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0).grow(1.0));
        if current.is_none() || under { hint = hint.child(actions(k, current)); }
        (head, list.child(hint))
    };
    lower(10.0, head, body)
}

/// What the list's controls take on one line beside the charts (the kit's button and field
/// sizes, checked against the drawn ones in `wide_tests`). The count is measured at its widest
/// for the period and a selected bill isn't in it, so neither typing a search nor choosing a
/// bill moves the list.
fn one_line_width(d: &Data, k: &Kit, w: &crate::model::spending::Window, ui: &super::Ui, tabs: &[&str], tags: bool) -> f32 {
    use crate::ui::layout::text_width;
    let bills = d.bills_in(w.full, ui.scope).count().to_string().len();
    let count = match ui.payee {
        Some(_) if !ui.payees_tab => 0.0,
        _ => text_width(&format!("{} {}", "0".repeat(bills), if ui.payees_tab { "payees" } else { "bills" }), k.ty.small) + 14.0,
    };
    let category = ui.category.map_or_else(|| "All categories".to_owned(), |c| category_label(d, c));
    let filter = (text_width(&category, FILTER_FONT) + 32.0).min(FILTER_MAX_W);
    let tags = if tags { super::tags::MENU_W + 12.0 } else { 0.0 };
    theme::segments_width(k, tabs) + 14.0 + count + filter + 12.0 + tags + 155.0 + 14.0 + IMPORT_W + 8.0 + EXPORT_W + 14.0
}

/// The category filter's words and the most room it takes.
const FILTER_FONT: rune::TextStyle = theme::body(12.8, 485.0, 18.0);
const FILTER_MAX_W: f32 = 186.0;
const IMPORT_W: f32 = 104.0;
const EXPORT_W: f32 = 104.0;

/// A drill's line: a budget's (the category chip, removable; the dates; the way back to
/// Budgets) or a Cash flow month's (its dates as a chip whose removal puts Spending back).
/// "Bill added outside this period." with Show bill: above the page's figures, so it is there
/// with no bill in the period and on every tab (B10).
pub fn outside_line(s: &App, k: &Kit) -> Option<El> {
    s.outside_bill()?;
    Some(row().key("expenses/outside").w_full().gap(10.0).items_center().role("status")
        .child(text("Bill added outside this period.").font(k.ty.ui).color(k.c.text_muted))
        .child(ui::buttons::section_action("Show bill").on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| s.show_outside_bill(tx))).build(k).key("expenses/outside/show"))
        .child(ui::buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.expenses.outside = None).build(k).key("expenses/outside/dismiss")))
}

pub fn budget_line(s: &App, d: &Data, k: &Kit, drill: &super::Drill, ids: &[BillId]) -> El {
    let sum: crate::model::Money = ids.iter().filter_map(|id| d.bill(*id)).map(|b| b.amount).sum();
    let mut line = row().key("expenses/budget-line").w_full().gap(12.0).items_center().flex_wrap();
    let dates = crate::model::periods::range_words(drill.span);
    let Some(category) = drill.category else {
        return line.child(crate::ui::chip::Chip::new(dates.clone()).max_width(260.0)
                .on_remove("expenses/drill-dates/remove", crate::instant::switching(|s: &mut App, _: &mut Tx| s.end_drill()))
                .build(k).key("expenses/drill-dates").label(dates))
            .child(text(format!("{}  \u{b7}  {}", crate::model::book::plural(ids.len(), "bill"), sum.format(s.symbol()))).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line());
    };
    if s.expenses.category == Some(category) {
        let name = category_label(d, category);
        line = line.child(crate::ui::chip::Chip::new(name.clone()).max_width(220.0)
            .on_remove("expenses/budget-chip/remove", |s: &mut App, _: &mut Tx| s.clear_bill_category())
            .build(k).key("expenses/budget-chip").label(name));
    }
    line.child(text(dates).font(k.ty.ui).color(k.c.text_muted).single_line())
        .child(text(format!("{}  \u{b7}  {}", crate::model::book::plural(ids.len(), "bill"), sum.format(s.symbol()))).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line())
        .child(el().grow(1.0))
        .child(ui::buttons::back(k, "Budgets", crate::instant::switching(App::leave_drill))
            .label("Back to budgets").key("expenses/budget-back").mr(ui::buttons::BACK_END))
}

fn actions(k: &Kit, current: Option<BillId>) -> El {
    row().items_center().gap(6.0)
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
    let mut look = k.clone();
    look.c.bg_base = theme::group(k);
    look.ty.ui_compact = theme::body(12.5, 450.0, 17.0);
    look.elevation = look.elevation.with_input(Vec::new());
    look.metrics.field = Some(rune_kit::FieldMetrics { radius: 15.0, padding_x: 10.0, ..rune_kit::FieldMetrics::kit(k) });
    let search = TextInput::new(&s.expenses.search).width(Some(154.0)).height(30.0).label("Search bills")
        .placeholder("Search bills").leading_icon(&icons::SEARCH).leading_icon_size(15.0)
        .on_edit(|s: &mut App| &mut s.expenses.search)
        .on_change(|s: &mut App, _: &mut Tx| s.expenses.bills.clear_selection());
    let search = if s.expenses.search.text.is_empty() { search } else {
        search.clear_button().on_action(|s: &mut App, tx: &mut Tx| {
            s.clear_bill_search();
            tx.focus("expenses/bills/search", false);
        })
    };
    search.build(&look).key("expenses/bills/search")
}

/// The category filter: all categories, or one of those in scope with bills this year.
fn filter(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, w: &crate::model::spending::Window) -> El {
    let ui = &s.expenses;
    let used: Vec<CategoryId> = d.bills_in(w.full, ui.scope).map(|b| b.category).collect();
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
    look.ty.ui_medium = FILTER_FONT;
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
fn table(s: &App, k: &Kit, ids: &[BillId], width: f32, layout: crate::ui::Layout) -> El {
    let d = &s.data;
    // Positions in `data.bills`, so cells look bills up without searching.
    let pos: HashMap<BillId, usize> = d.bills.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
    let mut rows: Vec<usize> = ids.iter().filter_map(|id| pos.get(id).copied()).collect();
    if s.expenses.bills.sort() == Some(("date", SortDir::Ascending)) { rows.reverse(); }
    let rows = Rc::new(rows);
    let count = rows.len();
    let style = TableStyle {
        row_height: 43.0, header_height: 33.0, cell_pad: 2.0, font: k.ty.ui,
        header_font: theme::body(12.5, 475.0, 18.0), text: k.c.text_base, selected: theme::selected(k),
        rule: k.c.border_weak, ..theme::table_style(k)
    };
    let visible = count.min(layout.size(VISIBLE_ROWS as f32, 20.0) as usize);
    let height = style.header_height + style.row_height * visible as f32 + 2.0;
    let kit = k.clone();
    let chosen = theme::selected_inks(k);
    let picked = selected(s, ids);
    let picked_idx = picked
        .and_then(|id| rows.iter().position(|&j| d.bills.get(j).is_some_and(|b| b.id == id)));
    let symbol = s.symbol().to_owned();
    let (cells, ids_of) = (rows.clone(), rows);
    // A tag from another year should still be manageable, without
    // reserving a whole column for empty cells. Keep columns stable
    // while typing in Search or narrowing to one category.
    let tagged = width >= 545.0 && d.bills_in(s.expenses.choice(s.today).resolve(s.today), s.expenses.scope)
        .any(|b| !b.tags.is_empty());
    let category_weight = if width < 740.0 || tagged { 0.74 } else { 1.28 };
    let table = Table::new(
        |s: &App| &s.expenses.bills,
        |s: &mut App| &mut s.expenses.bills,
        move |_: &App| count,
        move |s: &App, i| Cow::Owned(ids_of.get(i).and_then(|j| s.data.bills.get(*j)).map(|b| row_id(b.id)).unwrap_or_default()),
    )
    .name("Bills").style(style)
    .column(TableColumn::new("date", "Date").width(if width > 780.0 { 146.0 } else { 104.0 }).min(90.0).sortable())
    .column(TableColumn::new("detail", "Payee").flex(1.0).min(78.0))
    .column(TableColumn::new("category", "Category").flex(category_weight).min(70.0));
    // The chips yield space to the amount as the window narrows.
    let table = if tagged {
        table.column(TableColumn::new("tags", "Tags").width((width * 0.19).clamp(80.0, 165.0)).min(66.0))
    } else { table };
    let amount_w = if width >= 740.0 { 125.0 } else { 93.0 };
    let amount_min = 84.0;
    let cell_w = s.expenses.bills.column_width("amount").unwrap_or(amount_w).max(amount_min) - 2.0 * style.cell_pad;
    let table = table
    .column(TableColumn::new("amount", "Amount").width(amount_w).min(amount_min).align(Align::End))
    .column(TableColumn::new("open", "").label("Edit bill").width(27.0).min(24.0).resizable(false))
    .cell(move |s: &App, i, column| {
        let Some(b) = cells.get(i).and_then(|j| s.data.bills.get(*j)) else { return Cell::text("") };
        match column {
            "date" => Cell::text(b.date.short()),
            "category" => Cell::text(category_label(&s.data, b.category)),
            "detail" => {
                let category = category_label(&s.data, b.category);
                let payee = if b.payee.is_empty() { &category } else { &b.payee };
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
                    lead = lead.child(text(second.clone()).font(kit.ty.small).color(kit.c.text_base).single_line().truncate().help_when_truncated(second));
                }
                Cell::el(row().w_full().gap(9.0).items_center().child(badges::bill(&kit, &category, payee).disc(28.0)).child(lead))
            }
            "open" => {
                let id = b.id;
                Cell::el(row().size(23.0, 26.0).radius(8.0).center().key(format!("expenses/bills/open-{id}"))
                    .cursor(rune::Cursor::Pointer).hover_fill(kit.c.hover).role("button").label("Edit bill")
                    .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_bill_focused(id, tx))
                    .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(kit.c.icon_muted)))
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
                Cell::el(MoneyText::new(b.amount, &symbol).compact_if_huge().style(k.ty.ui_medium).column(k, cell_w))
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
