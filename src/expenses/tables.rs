//! The year's tables: year over year by category (beside the monthly chart), and the
//! month-by-category grid (a tab under them, beside the bill list).

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::{Cell, Kit, Select, SelectOption, Table, TableColumn};

use super::summary::{category_label, compared_over, day};
use crate::app::App;
use crate::model::expenses::{MonthGrid, Scope, YoyRow};
use crate::model::{Data, Money, month_short};
use crate::ui::theme::{self, book_ink, card_fill};
use crate::ui::{MoneyText, icons, percent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    #[default]
    Difference,
    Percent,
    Previous,
}

fn picker(s: &App, k: &Kit, layer: &mut Vec<El>, year: i32, to_date: bool) -> El {
    let last = year - 1;
    let suffix = if to_date { " to date" } else { "" };
    let options = [
        SelectOption::new("difference", format!("vs. {last}{suffix}")),
        SelectOption::new("percent", "% change"),
        SelectOption::new("previous", format!("{last}{suffix}")),
    ];
    let current = match s.expenses.comparison {
        Column::Difference => "difference", Column::Percent => "percent", Column::Previous => "previous",
    };
    let mut look = k.clone();
    look.c.text_base = k.c.text_muted;
    look.ty.ui_medium = theme::body(12.7, 500.0, 18.0);
    Select::options("expenses/comparison", &options).label("Compare category spending")
        .current(Some(current))
        .open_state(&s.expenses.comparison_menu, |s: &mut App| &mut s.expenses.comparison_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.expenses.comparison = match id {
                "percent" => Column::Percent, "previous" => Column::Previous, _ => Column::Difference,
            };
        })
        .build(&look, layer).mr(-5.0)
}

/// Rank comparable totals, grouping utility bills for the all-spending
/// view. Expanding the group leaves the other categories in place.
pub fn year_over_year(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, year: i32) -> El {
    let scope = s.expenses.scope;
    let yoy = d.year_over_year(year, s.today, scope);
    let cmp = yoy.cmp;
    let sym = s.symbol();
    let last = year - 1;
    let full = compared_over(&cmp);
    let summary = format!("Total {} in {year}, {} in {last}. {full}", yoy.total.this.format(sym), yoy.total.last.format(sym));
    let mut head = row().key("expenses/yoy-total").w_full().min_h(25.0).items_center().gap(8.0).label(summary)
        .child(text("By category").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0));
    if yoy.has_last {
        head = head.child(picker(s, k, layer, year, cmp.to_date && cmp.since.is_none()).help(full));
    }
    let utility = |r: &YoyRow| r.category.and_then(|id| d.category(id)).is_some_and(|c| c.utility);
    let (mut group, mut rows): (Vec<_>, Vec<_>) = yoy.rows.into_iter().partition(|r| scope == Scope::All && utility(r));
    if !group.is_empty() {
        rows.push(YoyRow { category: None, this: group.iter().map(|r| r.this).sum(), last: group.iter().map(|r| r.last).sum() });
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.this));
    group.sort_by_key(|r| std::cmp::Reverse(r.this));
    let peak = rows.iter().chain(&group).map(|r| r.this.abs()).max().unwrap_or_default().max(Money::from_units(1));
    let expanded = s.expenses.utilities_expanded;
    // Leave more room for the amounts when the book uses a wider symbol such as CHF.
    let symbol_width = |sym: &str| rune::text::measure(sym, &[], theme::tabular(k.ty.ui_medium), None).0;
    let extra = (symbol_width(sym) - symbol_width("$")).max(0.0).ceil();
    let line = |r: &YoyRow, child: bool| {
        let (name, key) = match r.category {
            Some(id) => (category_label(d, id), format!("expenses/yoy-{id}")),
            None => ("Utilities".to_owned(), "expenses/utilities-group".to_owned()),
        };
        let ratio = (r.this.abs().to_units_f64() / peak.to_units_f64()) as f32;
        let mut color = if utility(r) || r.category.is_none() { theme::teal(k) } else { book_ink(k, s.book_color()).alpha(0.8) };
        if r.this.is_negative() { color = crate::ui::gain(k); }
        let bar = row().grow(0.75).w(0.0).min_w(0.0).items_center().a11y_hidden()
            .child(el().w_frac(ratio).h(6.0).radius(3.0).fill(color));
        let pct = r.ratio().map(|ratio| format!(" ({})", percent(ratio))).unwrap_or_default();
        let mut words = format!("{name}: {} in {year}", r.this.format(sym));
        if yoy.has_last { words += &format!(", {} in {last}, change {}{pct}", r.last.format(sym), r.diff().format_signed(sym)); }
        let mut lead = row().grow(1.0).w(0.0).min_w(0.0).gap(5.0).items_center()
            .pl(if child { 14.0 } else { 0.0 })
            .child(text(name).font(if child { k.ty.small } else { k.ty.ui }).color(if child { k.c.text_muted } else { k.c.text_base })
                .single_line().truncate().shrink().min_w(0.0));
        let mut line = row().key(key).w_full().h(if child { 25.0 } else { 29.0 }).gap(10.0).items_center()
            .label(words.clone()).help(words);
        if r.category.is_none() {
            lead = lead.child(icon(if expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 13.0).color(k.c.text_muted));
            line = line.role("button").focusable(true).expanded(expanded).cursor(rune::Cursor::Pointer)
                .hover_fill(k.c.hover).radius(7.0)
                .on_press(|s: &mut App, _: &mut Tx| s.expenses.utilities_expanded = !s.expenses.utilities_expanded);
        }
        line = line.child(lead).child(bar)
            .child(MoneyText::new(r.this, sym).whole().style(k.ty.ui_medium).compact_if_huge().column(k, 63.0 + extra));
        if yoy.has_last {
            let col = match s.expenses.comparison {
                Column::Difference => MoneyText::new(r.diff(), sym).whole().change().good_when_down().compact_if_huge().column(k, 51.0 + extra),
                Column::Previous => MoneyText::new(r.last, sym).whole().muted().compact_if_huge().column(k, 65.0 + extra),
                Column::Percent => {
                    let words = r.ratio().map_or_else(|| "—".to_owned(), percent);
                    let ink = if r.last.is_zero() || r.diff().is_zero() { k.c.text_muted }
                        else if r.diff().is_negative() { crate::ui::gain(k) } else { crate::ui::loss(k) };
                    text(words.clone()).align(Align::End).font(theme::tabular(k.ty.ui)).color(ink)
                        .w(65.0).single_line().truncate().help_when_truncated(words)
                }
            };
            line = line.child(col);
        }
        line
    };
    let mut body = col().key("expenses/yoy/rows").w_full();
    for r in &rows {
        body = body.child(line(r, false));
        if r.category.is_none() && expanded { body = body.children(group.iter().map(|r| line(r, true))); }
    }
    if !yoy.has_last {
        let what = if scope == Scope::Utilities { "utility bills" } else { "bills" };
        let when = if cmp.to_date { format!(" by {}", day(cmp.last.to)) } else { String::new() };
        let msg = format!("There are no {what} from {last}{when} to compare {year} with.");
        body = body.child(text(msg).font(k.ty.small).color(k.c.text_muted).wrap().pt(10.0));
    } else if let (Some(_), Some(first)) = (cmp.since, d.first_bill_date()) {
        let msg = format!("Your bills start on {}, so both years are compared from {} on.", first.short(), cmp.this.from.month_long());
        body = body.child(text(msg).font(k.ty.small).color(k.c.text_muted).wrap().pt(10.0));
    }
    col().key("expenses/yoy").min_w(0.0).gap(12.0).child(head).child(body)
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
pub fn grid(s: &App, d: &Data, k: &Kit, year: i32, width: f32) -> El {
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
