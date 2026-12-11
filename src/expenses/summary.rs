//! The year's figures: headline cards, the monthly chart, year over year by category, and the
//! month-by-category grid. All numbers come from `model::expenses`.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, El, col, row, text};
use rune_kit::{Cell, Kit, Table, TableColumn};

use crate::app::App;
use crate::model::expenses::{Comparison, Figure, MonthGrid, Period, Scope, YoyRow};
use crate::model::{CategoryId, Data, Date, month_short};
use crate::ui::theme::card_fill;
use crate::ui::{DeltaBadge, MoneyBarChart, MoneyText, StatCard, percent, section};

/// A category's name, marked when archived or unknown.
pub fn category_label(d: &Data, id: CategoryId) -> String {
    match d.category(id) {
        Some(c) if c.archived => format!("{} (archived)", c.name),
        Some(c) => c.name.clone(),
        None => "Unknown category".to_owned(),
    }
}

/// `Jan 4` / `Dec 31`.
fn day(d: Date) -> String {
    format!("{} {}", d.month_short(), d.day())
}

/// What a figure is compared with: "vs 2025", "vs 2025 to Nov 20", "vs Dec 1 – 31, 2024".
fn versus(cmp: &Comparison) -> String {
    let last = cmp.year - 1;
    match (cmp.since, cmp.to_date) {
        (Some(from), _) => format!("vs {} – {}, {last}", day(from), day(cmp.last.to)),
        (None, true) => format!("vs {last} to {}", day(cmp.last.to)),
        (None, false) => format!("vs {last}"),
    }
}

/// The periods both years are compared over, said in a line.
fn compared_over(cmp: &Comparison) -> String {
    let span = format!("{} – {}", day(cmp.this.from), day(cmp.this.to));
    match (cmp.since, cmp.to_date) {
        (Some(_), _) => format!("Both years {span}: the months you have bills for"),
        (None, true) => format!("Both years {span}, as {} isn't over", cmp.year),
        (None, false) => "Whole years".to_owned(),
    }
}

/// Why there's no comparison: nothing in the year before (to the same date).
fn nothing_before(cmp: &Comparison) -> String {
    if cmp.to_date {
        format!("Nothing logged in {} by {}", cmp.year - 1, day(cmp.last.to))
    } else {
        format!("Nothing logged in {} to compare", cmp.year - 1)
    }
}

/// The headline cards: total spent and utilities (or utilities alone), each against last year,
/// and the average per month.
pub fn figures(s: &App, k: &Kit, year: i32) -> El {
    let d = &s.data;
    let sym = s.symbol();
    let cmp = d.comparison(year, s.today);
    let card = |label: String, fig: Figure, scope: Scope, key: &str| {
        let mut c = StatCard::new(label, fig.total, sym);
        // An empty year isn't a 100% saving: no comparison until something is logged.
        let empty = !d.has_bills(Period::year(year), scope);
        c = match fig.change() {
            _ if empty => c.caption("Nothing logged yet"),
            Some((change, ratio)) => c.delta(DeltaBadge::new(change, ratio, sym).good_when_down()).caption(versus(&cmp)),
            None => c.caption(nothing_before(&cmp)),
        };
        c.build(k).grow(1.0).shrink().w(0.0).key(key.to_owned())
    };
    let (average, months) = d.monthly_average(year, s.today, s.expenses.scope);
    let per_month = |label: &str| {
        let over = if months == 1 { "Over 1 month".to_owned() } else { format!("Over {months} months") };
        StatCard::new(label, average, sym).caption(over).build(k).grow(1.0).shrink().w(0.0).key("expenses/average")
    };
    let mut cards = row().key("expenses/figures").w_full().gap(16.0);
    match s.expenses.scope {
        Scope::All => {
            cards = cards
                .child(card(format!("Spent in {year}"), d.figure(year, s.today, Scope::All), Scope::All, "expenses/total"))
                .child(card("Utilities".into(), d.figure(year, s.today, Scope::Utilities), Scope::Utilities, "expenses/utilities"))
                .child(per_month("Average per month"));
        }
        Scope::Utilities => {
            cards = cards
                .child(card(format!("Utilities in {year}"), d.figure(year, s.today, Scope::Utilities), Scope::Utilities, "expenses/utilities"))
                .child(per_month("Utilities per month"));
        }
    }
    cards
}

/// Bars for January to December.
pub fn monthly(s: &App, k: &Kit, year: i32) -> El {
    let months = s.data.monthly_totals(year, s.expenses.scope);
    let what = if s.expenses.scope == Scope::Utilities { "Utilities" } else { "Spending" };
    let chart = MoneyBarChart::new("expenses/monthly", s.symbol())
        .label(format!("{what} by month, {year}"))
        .bars((1..=12).map(|m| (month_short(m), months[m as usize - 1])))
        .height(180.0)
        .hovered(s.expenses.hover)
        .on_hover(|s: &mut App, i| s.expenses.hover = i)
        .build(k);
    let readout = s.expenses.hover.and_then(|i| months.get(i).map(|m| (i, *m))).map(|(i, m)| {
        row()
            .gap(6.0)
            .items_center()
            .child(text(format!("{} {year}", month_short(i as u32 + 1))).font(k.ty.ui).color(k.c.text_muted))
            .child(MoneyText::new(m, s.symbol()).style(k.ty.ui_medium).build(k))
    });
    section(k, "expenses/by-month", "By month", readout, chart)
}

/// Column widths of the year-over-year table.
const YOY_AMOUNT_W: f32 = 96.0;
const YOY_DIFF_W: f32 = 100.0;
const YOY_PCT_W: f32 = 64.0;

/// Per category: this year, last year, the difference and the percent.
pub fn year_over_year(s: &App, k: &Kit, year: i32) -> El {
    let d = &s.data;
    let yoy = d.year_over_year(year, s.today, s.expenses.scope);
    let cmp = yoy.cmp;
    let title = format!("{year} vs {}", year - 1);
    let trailing = text(compared_over(&cmp)).font(k.ty.small).color(k.c.text_muted).single_line().shrink().truncate();
    if !yoy.has_last {
        let what = if s.expenses.scope == Scope::Utilities { "utility bills" } else { "bills" };
        let when = if cmp.to_date { format!(" by {}", day(cmp.last.to)) } else { String::new() };
        let msg = format!("There are no {what} from {}{when} to compare {year} with.", year - 1);
        let body = text(msg).font(k.ty.ui).color(k.c.text_muted).wrap();
        return section(k, "expenses/yoy", &title, None, body);
    }
    let sym = s.symbol();
    let head = |t: String, w: Option<f32>| {
        let t = text(t).font(k.ty.small_medium).color(k.c.text_muted).single_line();
        match w {
            Some(w) => t.w(w).align(Align::End),
            None => t.grow(1.0).shrink().min_w(0.0),
        }
    };
    let header = row()
        .key("head")
        .w_full()
        .h(28.0)
        .gap(8.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(head("Category".into(), None))
        .child(head(year.to_string(), Some(YOY_AMOUNT_W)))
        .child(head((year - 1).to_string(), Some(YOY_AMOUNT_W)))
        .child(head("Difference".into(), Some(YOY_DIFF_W)))
        .child(head("Change".into(), Some(YOY_PCT_W)));
    let line = |r: &YoyRow, total: bool| {
        let (name, key, font) = match r.category {
            Some(id) => (category_label(d, id), format!("expenses/yoy-{id}"), k.ty.ui),
            None => ("Total".to_owned(), "expenses/yoy-total".to_owned(), k.ty.ui_medium),
        };
        let pct = match (r.ratio(), r.this.is_zero() && r.last.is_zero()) {
            (Some(ratio), _) => {
                let shown = percent(ratio);
                let sign = if ratio > 0.0 && shown != "0.0%" { "+" } else { "" };
                let color = if r.diff().is_zero() || shown == "0.0%" {
                    k.c.text_muted
                } else if r.diff().is_positive() {
                    crate::ui::loss(k)
                } else {
                    crate::ui::gain(k)
                };
                text(format!("{sign}{shown}")).font(crate::ui::theme::tabular(font)).color(color)
            }
            (None, true) => text("–").font(font).color(k.c.text_faint),
            (None, false) => text("new").font(k.ty.small).color(k.c.text_muted),
        };
        let mut line = row()
            .key(key)
            .w_full()
            .h(32.0)
            .gap(8.0)
            .items_center()
            .child(text(name).font(font).color(k.c.text_base).single_line().grow(1.0).shrink().min_w(0.0).truncate())
            .child(MoneyText::new(r.this, sym).style(font).whole().build(k).w(YOY_AMOUNT_W))
            .child(MoneyText::new(r.last, sym).style(font).whole().muted().build(k).w(YOY_AMOUNT_W))
            .child(MoneyText::new(r.diff(), sym).style(font).whole().change().good_when_down().build(k).w(YOY_DIFF_W))
            .child(pct.single_line().w(YOY_PCT_W).align(Align::End));
        line = if total {
            line.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base)
        } else {
            line.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        };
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
    section(k, "expenses/yoy", &title, Some(trailing), body)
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
            Cell::el(MoneyText::new(amount, "").whole().style(font).build(k).w_full())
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
    let what = if s.expenses.scope == Scope::Utilities { "Utilities by month" } else { "By category and month" };
    section(k, "expenses/grid", what, Some(note), col().w_full().clip_rounded(k.radius.md).child(table))
}
