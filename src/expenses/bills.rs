//! The bill list for the selected year: newest first, in the kit's virtualised `Table` (smooth
//! with thousands of bills), filterable by category, with Edit / Delete for the selected bill.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{Align, El, Tx, col, row, text};
use rune_kit::{Cell, Kit, Select, SelectOption, Table, TableColumn};

use super::summary::category_label;
use crate::app::App;
use crate::model::expenses::{Period, Scope};
use crate::model::{BillId, CategoryId, Data};
use crate::ui::{self, MoneyText};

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
    s.expenses.bills.cursor().and_then(parse_row_id).filter(|id| shown.contains(id))
}

/// The card under the charts: a switch between the year's bills and the month-by-category
/// grid, with the bills' actions (Edit…, Delete…, the category filter) at the heading's end.
pub fn lower(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, year: i32, width: f32) -> El {
    let ui = &s.expenses;
    let grid_label = if ui.scope == Scope::Utilities { "Utilities by month" } else { "Month by category" };
    let tabs = rune_kit::SegmentedControl::new(&["Bills", grid_label], Some(usize::from(ui.grid_tab)))
        .label("Show")
        .as_tabs()
        .scrolls(false)
        .fit()
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.expenses.grid_tab = i == 1)
        .build(k)
        .key("expenses/lower-tabs");
    let (trailing, body) = if ui.grid_tab {
        (None, super::tables::grid(s, d, k, year, width))
    } else {
        let (t, b) = section(s, d, k, layer, year, width);
        (Some(t), b)
    };
    let mut head = row().w_full().gap(12.0).items_center().flex_wrap().child(tabs).child(row().grow(1.0));
    if let Some(t) = trailing {
        head = head.child(t);
    }
    ui::card(k).key("expenses/lower").padding(16.0).gap(12.0).child(head).child(body)
}

/// The bill list's heading items and body.
fn section(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, year: i32, width: f32) -> (El, El) {
    let ui = &s.expenses;
    let ids = d.bill_list(year, ui.scope, ui.category);
    let current = selected(s, &ids);
    let count = format!("{} in {year} \u{b7} newest first", crate::model::book::plural(ids.len(), "bill"));
    // Edit… and Delete… act on the selected bill, as Edit… and Delete… on Net worth's snapshots.
    let trailing = row()
        .key("expenses/bills")
        .gap(6.0)
        .items_center()
        .child(text(count).font(k.ty.small).color(k.c.text_muted).single_line().mr(6.0))
        .child(
            ui::buttons::section_action("Edit…")
                .disabled(current.is_none())
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Some(id) = current {
                        s.open_edit_bill_focused(id, tx);
                    }
                })
                .build(k)
                .key("expenses/bills/edit"),
        )
        .child(
            ui::buttons::section_action("Delete…")
                .disabled(current.is_none())
                .on_press(move |s: &mut App, _: &mut Tx| {
                    if let Some(id) = current {
                        s.ask_delete_bill(id);
                    }
                })
                .build(k)
                .key("expenses/bills/delete"),
        )
        .child(filter(s, d, k, layer, year));
    let body = if ids.is_empty() {
        let what = ui.category.and_then(|c| d.category(c)).map_or("bills".to_owned(), |c| format!("{} bills", c.name));
        let tagged = if ui.tags.is_active() { format!(" tagged {}", ui.tags.words()) } else { String::new() };
        text(format!("No {what}{tagged} in {year}.")).font(k.ty.ui).color(k.c.text_muted).key("expenses/bills/none")
    } else {
        col()
            .w_full()
            .gap(8.0)
            .child(table(s, k, &ids, width))
            .child(
                text("Select a bill to edit or delete it; double-click or press Return to edit.")
                    .font(k.ty.small)
                    .color(k.c.text_muted),
            )
    };
    (trailing, body)
}

/// The category filter: all categories, or one of those in scope with bills this year.
fn filter(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, year: i32) -> El {
    let ui = &s.expenses;
    let used: Vec<CategoryId> = d.bills_in(Period::year(year), ui.scope).map(|b| b.category).collect();
    let mut options = vec![SelectOption::new("all", "All categories")];
    options.extend(
        d.categories
            .iter()
            .filter(|c| used.contains(&c.id) || Some(c.id) == ui.category)
            .filter(|c| ui.scope == Scope::All || c.utility)
            .map(|c| SelectOption::new(c.id.to_string(), category_label(d, c.id))),
    );
    let current = ui.category.map_or("all".to_owned(), |c| c.to_string());
    Select::options("expenses/bills/filter", &options)
        .label("Category")
        .current(Some(&current))
        .open_state(&ui.filter_menu, |s: &mut App| &mut s.expenses.filter_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.expenses.category = id.parse().ok().map(CategoryId);
        })
        .build(k, layer)
}

/// `width`: the room the table has, which the Tags column gives way to in a narrow window
/// so the amounts stay in view.
fn table(s: &App, k: &Kit, ids: &[BillId], width: f32) -> El {
    let d = &s.data;
    // Positions in `data.bills`, so cells look bills up without searching.
    let pos: HashMap<BillId, usize> = d.bills.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
    let rows: Rc<Vec<usize>> = Rc::new(ids.iter().filter_map(|id| pos.get(id).copied()).collect());
    let count = rows.len();
    let height = k.text_size(30.0) + k.text_size(28.0) * count.min(VISIBLE_ROWS) as f32 + 2.0;
    let kit = k.clone();
    let symbol = s.symbol().to_owned();
    let (cells, ids_of) = (rows.clone(), rows);
    let table = Table::new(
        |s: &App| &s.expenses.bills,
        |s: &mut App| &mut s.expenses.bills,
        move |_: &App| count,
        move |s: &App, i| Cow::Owned(ids_of.get(i).and_then(|j| s.data.bills.get(*j)).map(|b| row_id(b.id)).unwrap_or_default()),
    )
    .name("Bills")
    .column(TableColumn::new("date", "Date").width(110.0).min(96.0))
    .column(TableColumn::new("category", "Category").width(140.0).min(90.0))
    .column(TableColumn::new("detail", "Payee and note").flex(1.0).min(100.0));
    // The Tags column appears with the book's first tag.
    let table = if d.bills.iter().any(|b| !b.tags.is_empty()) { table.column(TableColumn::new("tags", "Tags").width((width - 110.0 - 140.0 - 112.0 - 120.0).clamp(84.0, 150.0)).min(70.0)) } else { table };
    let table = table
    .column(TableColumn::new("amount", "Amount").width(112.0).min(84.0).align(Align::End))
    .cell(move |s: &App, i, col| {
        let Some(b) = cells.get(i).and_then(|j| s.data.bills.get(*j)) else { return Cell::text("") };
        match col {
            "date" => Cell::text(b.date.short()),
            "category" => Cell::text(category_label(&s.data, b.category)),
            "detail" => match (b.payee.trim(), b.note.trim()) {
                ("", "") => Cell::text("—").muted(),
                (p, "") => Cell::text(p),
                ("", n) => Cell::text(n).muted(),
                (p, n) => Cell::text(format!("{p} · {n}")),
            },
            // Chips, on one line: a long tag shortens with an ellipsis, and what doesn't fit
            // the column is cut at its edge (widen the column, or open the bill, to see all).
            "tags" => {
                if b.tags.is_empty() {
                    Cell::text("")
                } else {
                    let chips = b.tags.iter().map(|t| crate::ui::chip::Chip::<()>::new(t.clone()).shrink_to(48.0).build(&kit).key(format!("tag-{}", crate::model::tags::tag_key(t))));
                    Cell::el(rune::row().w_full().gap(4.0).items_center().clip_rounded(0.0).label(b.tags.join(", ")).children(chips))
                }
            }
            _ => Cell::el(MoneyText::new(b.amount, &symbol).compact_if_huge().style(kit.ty.text_small).build(&kit).w_full()),
        }
    })
    .on_open(|s: &mut App, id: &str, tx: &mut Tx| {
        if let Some(id) = parse_row_id(id) {
            s.open_edit_bill_focused(id, tx);
        }
    })
    .zebra(true)
    .scroll_bar(true)
    .build(s, k)
    .h(height);
    col().w_full().clip_rounded(k.radius.md).child(table)
}
