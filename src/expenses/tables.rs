//! The year's tables: year over year by category (beside the monthly chart), and the
//! month-by-category grid (a tab under them, beside the bill list).

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, El, col, el, row, text};
use rune_kit::{Cell, Kit, Table, TableColumn};

use super::summary::{category_label, compared_over, day};
use crate::app::App;
use crate::model::expenses::{MonthGrid, Scope, YoyRow};
use crate::model::month_short;
use crate::ui::theme::{book_ink, card_fill, tabular};
use crate::ui::{MoneyText, percent, section};

/// Column widths of the year-over-year table.
const YOY_AMOUNT_W: f32 = 70.0;
const YOY_DIFF_W: f32 = 70.0;
const YOY_NAME_W: f32 = 104.0;

/// Per category: a bar of this year's amount, this year, last year and the difference.
pub fn year_over_year(s: &App, k: &Kit, year: i32) -> El {
    let d = &s.data;
    let yoy = d.year_over_year(year, s.today, s.expenses.scope);
    let cmp = yoy.cmp;
    let trailing = text(compared_over(&cmp)).font(k.ty.small).color(k.c.text_muted).single_line().shrink().truncate();
    if !yoy.has_last {
        let what = if s.expenses.scope == Scope::Utilities { "utility bills" } else { "bills" };
        let when = if cmp.to_date { format!(" by {}", day(cmp.last.to)) } else { String::new() };
        let msg = format!("There are no {what} from {}{when} to compare {year} with.", year - 1);
        let body = text(msg).font(k.ty.ui).color(k.c.text_muted).wrap();
        return section(k, "expenses/yoy", "By category", None, body);
    }
    let sym = s.symbol();
    let ink = book_ink(k, s.book_color());
    let most = yoy.rows.iter().map(|r| r.this.to_units_f64()).fold(0.0f64, f64::max);
    let head = |t: String, w: Option<f32>| {
        let t = text(t).font(k.ty.small).color(k.c.text_muted).single_line();
        match w {
            Some(w) => t.w(w).align(Align::End),
            None => t.grow(1.0).shrink().min_w(0.0),
        }
    };
    let header = row()
        .key("head")
        .w_full()
        .h(22.0)
        .gap(10.0)
        .items_center()
        .child(head("Category".into(), Some(YOY_NAME_W)).align(Align::Start))
        .child(row().grow(1.0).w(0.0))
        .child(head(year.to_string(), Some(YOY_AMOUNT_W)))
        .child(head((year - 1).to_string(), Some(YOY_AMOUNT_W)))
        .child(head("Difference".into(), Some(YOY_DIFF_W)));
    let line = |r: &YoyRow, total: bool| {
        let (name, key, font, utility) = match r.category {
            Some(id) => (category_label(d, id), format!("expenses/yoy-{id}"), k.ty.ui, d.category(id).is_some_and(|c| c.utility)),
            None => ("Total".to_owned(), "expenses/yoy-total".to_owned(), k.ty.ui_medium, false),
        };
        let bar = if total || most <= 0.0 {
            row().grow(1.0).w(0.0)
        } else {
            let frac = (r.this.to_units_f64() / most).clamp(0.0, 1.0) as f32;
            let color = if utility { ink } else { ink.alpha(0.38) };
            row()
                .grow(1.0)
                .w(0.0)
                .items_center()
                .child(el().grow(frac.max(0.02)).w(0.0).h(8.0).radius(2.0).fill(color))
                .child(el().grow(1.0 - frac.max(0.02)).w(0.0))
                .a11y_hidden()
        };
        let pct = r.ratio().map(|ratio| format!(" ({})", percent(ratio))).unwrap_or_default();
        let mut line = row()
            .key(key)
            .w_full()
            .h(21.0)
            .gap(10.0)
            .items_center()
            .label(format!("{name}: {} in {year}, {} in {}, difference {}{pct}", r.this.format_whole(sym), r.last.format_whole(sym), year - 1, r.diff().format_whole(sym)))
            .child(text(name).font(font).color(k.c.text_base).single_line().w(YOY_NAME_W).truncate())
            .child(bar)
            .child(MoneyText::new(r.this, sym).style(tabular(font)).whole().compact_if_huge().build(k).w(YOY_AMOUNT_W))
            .child(MoneyText::new(r.last, sym).style(tabular(font)).whole().compact_if_huge().muted().build(k).w(YOY_AMOUNT_W))
            .child(MoneyText::new(r.diff(), sym).style(tabular(font)).whole().change().good_when_down().compact_if_huge().build(k).w(YOY_DIFF_W));
        if total {
            line = line.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).mt(2.0);
        }
        line
    };
    let mut body = col().key("expenses/yoy/rows").w_full().child(header);
    for r in &yoy.rows {
        body = body.child(line(r, false));
    }
    body = body.child(line(&yoy.total, true));
    if let (Some(_), Some(first)) = (cmp.since, d.first_bill_date()) {
        let msg = format!(
            "Your bills start on {}, so both years are compared from {} on.",
            first.short(),
            cmp.this.from.month_long()
        );
        body = body.child(text(msg).font(k.ty.small).color(k.c.text_muted).wrap().pt(10.0));
    }
    section(k, "expenses/yoy", "By category", Some(trailing), body)
}

/// The narrowest the grid's columns get: category, twelve months, total.
const GRID_CATEGORY_MIN: f32 = 116.0;
const GRID_MONTH_MIN: f32 = 56.0;
const GRID_TOTAL_MIN: f32 = 60.0;

/// Whether the grid's columns don't fit in `width` points, so it scrolls sideways.
pub fn grid_scrolls(width: f32) -> bool {
    width < GRID_CATEGORY_MIN + 12.0 * GRID_MONTH_MIN + GRID_TOTAL_MIN
}

/// Spending by category (rows) and month (columns), with totals: the kit table, so it scrolls
/// sideways under a pinned category column when the window is narrow. `width` is about how wide
/// the section's body is; when the months don't fit, the heading says the table scrolls.
pub fn grid(s: &App, k: &Kit, year: i32, width: f32) -> El {
    let d = &s.data;
    let grid: Rc<MonthGrid> = Rc::new(d.month_grid(year, s.expenses.scope));
    let names: Rc<Vec<String>> = Rc::new(grid.rows.iter().map(|r| category_label(d, r.category)).collect());
    let ids: Rc<Vec<String>> =
        Rc::new(grid.rows.iter().map(|r| format!("cat-{}", r.category)).chain(["total".to_owned()]).collect());
    let count = ids.len();
    let row_h = k.text_size(28.0);
    let height = k.text_size(30.0) + row_h * count as f32 + 2.0;
    let kit = k.clone();
    let (g, n) = (grid.clone(), names.clone());
    let mut table = Table::new(
        |s: &App| &s.expenses.grid,
        |s: &mut App| &mut s.expenses.grid,
        move |_: &App| count,
        move |_: &App, i| Cow::Owned(ids.get(i).cloned().unwrap_or_default()),
    )
    .name(format!("Spending by category and month, {year}"))
    .scroll_wide(true)
    .scroll_bar(true)
    .frozen_columns(1)
    .column(TableColumn::new("category", "Category").flex(1.4).min(GRID_CATEGORY_MIN).resizable(false));
    for m in 1..=12u32 {
        table = table.column(TableColumn::new(format!("m{m}"), month_short(m)).flex(1.0).min(GRID_MONTH_MIN).align(Align::End).resizable(false));
    }
    table = table
        .column(TableColumn::new("total", "Total").flex(1.15).min(GRID_TOTAL_MIN).align(Align::End).resizable(false))
        .cell(move |_: &App, i, col| {
            let k = &kit;
            let total_row = i >= g.rows.len();
            let font = if total_row { k.ty.text_small_medium } else { k.ty.text_small };
            if col == "category" {
                let name = if total_row { "Total".to_owned() } else { n.get(i).cloned().unwrap_or_default() };
                return Cell::el(text(name).font(font).color(k.c.text_base).single_line().truncate().w_full());
            }
            let amount = match (col, g.rows.get(i)) {
                ("total", Some(r)) => r.total,
                ("total", None) => g.total,
                (m, r) => {
                    let idx = m.trim_start_matches('m').parse::<usize>().unwrap_or(1).clamp(1, 12) - 1;
                    r.map_or(g.months[idx], |r| r.months[idx])
                }
            };
            let font = if col == "total" { k.ty.text_small_medium } else { font };
            if amount.is_zero() {
                return Cell::el(text("–").font(font).color(k.c.text_faint).align(Align::End).w_full());
            }
            Cell::el(MoneyText::new(amount, "").whole().compact_if_huge().style(font).build(k).w_full())
        });
    // The pinned column and sticky header paint the kit's base fill; make it the card's.
    let mut on_card = k.clone();
    on_card.c.bg_base = card_fill(k);
    let table = table.build(s, &on_card).h(height);
    let rounded = format!("Rounded to whole {}", s.symbol());
    let note = if grid_scrolls(width) {
        row()
            .key("expenses/grid/scrolls")
            .gap(4.0)
            .items_center()
            .child(text(format!("{rounded} · Scroll sideways for every month")).font(k.ty.small).color(k.c.text_muted).single_line())
            .child(rune::icon(&crate::ui::icons::ARROW_RIGHT, 12.0).color(k.c.icon_muted))
    } else {
        text(rounded).font(k.ty.small).color(k.c.text_muted).single_line()
    };
    col().key("expenses/grid").w_full().gap(8.0).child(col().w_full().clip_rounded(k.radius.md).child(table)).child(note)
}
