//! The year's tables: year over year by category (beside the monthly chart), and the
//! month-by-category grid (a tab under them, beside the bill list).

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::{Cell, Kit, Select, SelectOption, Table, TableColumn};

use super::summary::{category_label, day, small};
use crate::app::App;
use crate::model::expenses::{Comparison, Scope};
use crate::model::spending::{CategoryRow, Grid, SpendingBundle, Window};
use crate::model::{Data, Money};
use crate::ui::theme::{self, book_ink, card_fill};
use crate::ui::{MoneyText, icons, percent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    #[default]
    Difference,
    Percent,
    Previous,
}

fn picker(s: &App, k: &Kit, layer: &mut Vec<El>, w: &Window) -> El {
    let (versus, previous) = match w.year() {
        Some(year) => {
            let suffix = if w.to_date && w.since.is_none() { " to date" } else { "" };
            (format!("vs. {}{suffix}", year - 1), format!("{}{suffix}", year - 1))
        }
        None if w.since.is_some() => ("vs. matched dates".to_owned(), "Matched dates earlier".to_owned()),
        None => ("vs. prior year".to_owned(), "Prior year".to_owned()),
    };
    let options = [
        SelectOption::new("difference", versus),
        SelectOption::new("percent", "% change"),
        SelectOption::new("previous", previous),
    ];
    let current = match s.expenses.comparison {
        Column::Difference => "difference", Column::Percent => "percent", Column::Previous => "previous",
    };
    let mut look = k.clone();
    look.c.text_base = k.c.text_muted;
    Select::options("expenses/comparison", &options).label("Compare category spending")
        .current(Some(current))
        .open_state(&s.expenses.comparison_menu, |s: &mut App| &mut s.expenses.comparison_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.expenses.comparison = match id {
                "percent" => Column::Percent, "previous" => Column::Previous, _ => Column::Difference,
            };
        })
        .build(&look, layer)
}

/// The periods compared, said in a line.
fn compared_over(w: &Window) -> String {
    match w.year() {
        Some(year) => super::summary::compared_over(&Comparison { year, this: w.this, last: w.last.unwrap_or(w.this), to_date: w.to_date, since: w.since }),
        None => format!("Changes compare {} with {}", crate::model::periods::range_words(w.this),
            w.last.map_or_else(|| "nothing".to_owned(), crate::model::periods::range_words)),
    }
}

/// A row of the list: a category, or the utilities group (no category).
#[derive(Clone, Copy)]
struct Line {
    category: Option<crate::model::CategoryId>,
    full: Money,
    this: Money,
    last: Money,
}

impl Line {
    fn of(r: &CategoryRow) -> Line {
        Line { category: Some(r.category), full: r.full, this: r.this, last: r.last }
    }
    fn diff(&self) -> Money {
        self.this - self.last
    }
    fn ratio(&self) -> Option<f64> {
        self.last.change_ratio(self.this)
    }
}

/// Rank comparable totals, grouping utility bills for the all-spending
/// view. Expanding the group leaves the other categories in place.
pub fn year_over_year(s: &App, d: &Data, k: &Kit, layer: &mut Vec<El>, b: &SpendingBundle, layout: crate::ui::Layout) -> El {
    let w = &b.window;
    let scope = s.expenses.scope;
    let (cats, has_last) = (&b.categories, b.categories_has_last);
    let sym = s.money_fmt();
    let full = compared_over(w);
    let (now_words, then_words) = match w.year() {
        Some(year) => (format!("in {year}"), format!("in {}", year - 1)),
        None => ("in this period".to_owned(), "a year earlier".to_owned()),
    };
    let total_this: Money = cats.iter().map(|r| r.full).sum();
    let total_last: Money = cats.iter().map(|r| r.last).sum();
    let summary = format!("Total {} {now_words}, {} {then_words}. {full}", total_this.format(sym), total_last.format(sym));
    let mut head = row().key("expenses/yoy-total").w_full().min_h(32.0).items_center().gap(8.0).label(summary)
        .child(text("By category").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line().grow(1.0));
    if has_last {
        head = head.child(picker(s, k, layer, w).help(full).shrink().min_w(0.0));
    }
    head = head.child(super::flow::mode_switch(s, k));
    let utility = |r: &Line| r.category.and_then(|id| d.category(id)).is_some_and(|c| c.utility);
    let (mut group, mut rows): (Vec<Line>, Vec<Line>) = cats.iter().map(Line::of).partition(|r| scope == Scope::All && utility(r));
    if !group.is_empty() {
        rows.push(Line { category: None, full: group.iter().map(|r| r.full).sum(), this: group.iter().map(|r| r.this).sum(), last: group.iter().map(|r| r.last).sum() });
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.full));
    group.sort_by_key(|r| std::cmp::Reverse(r.full));
    let peak = rows.iter().chain(&group).map(|r| r.full.abs()).max().unwrap_or_default().max(Money::from_units(1));
    let expanded = s.expenses.utilities_expanded;
    // Leave more room for the amounts when the book uses a wider symbol such as CHF.
    let symbol_width = |sym: &str| rune::text::measure(sym, &[], theme::tabular(k.ty.ui_medium), None).0;
    let extra = (symbol_width(sym.currency_symbol()) - symbol_width("$")).max(0.0).ceil();
    let rounded = |m| {
        let figure = MoneyText::new(m, sym).compact_if_huge();
        if small(m) { figure } else { figure.whole() }
    };
    let line = |r: &Line, child: bool| {
        let (name, key) = match r.category {
            Some(id) => (category_label(d, id), format!("expenses/yoy-{id}")),
            None => ("Utilities".to_owned(), "expenses/utilities-group".to_owned()),
        };
        let bar = if sym.is_hidden() {
            row().grow(0.75).w(0.0).min_w(0.0).items_center().a11y_hidden()
                .child(crate::ui::privacy::neutral_bar(k, layout.size(6.0, 10.0)))
        } else {
            let ratio = (r.full.abs().to_units_f64() / peak.to_units_f64()) as f32;
            let mut color = if utility(r) || r.category.is_none() { theme::teal(k) } else { book_ink(k, s.book_color()).alpha(0.8) };
            if r.full.is_negative() { color = crate::ui::gain(k); }
            row().grow(0.75).w(0.0).min_w(0.0).items_center().a11y_hidden()
                .child(el().w_frac(ratio).h(layout.size(6.0, 10.0)).radius(layout.size(3.0, 5.0)).fill(color))
        };
        let pct = if sym.is_hidden() { format!(" ({})", crate::model::MASK) } else { r.ratio().map(|ratio| format!(" ({})", percent(ratio, sym))).unwrap_or_default() };
        let mut words = format!("{name}: {} {now_words}", r.full.format(sym));
        if has_last { words += &format!(", {} {then_words}, change {}{pct}", r.last.format(sym), r.diff().format_signed(sym)); }
        let mut lead = row().grow(1.0).w(0.0).min_w(0.0).gap(4.0).items_center()
            .pl(if child { 16.0 } else { 0.0 })
            .child(text(name).font(if child { k.ty.small } else { k.ty.ui }).color(if child { k.c.text_muted } else { k.c.text_base })
                .single_line().truncate().shrink().min_w(0.0));
        let mut line = row().key(key).w_full().h(if child { layout.size(25.0, 39.0) } else { layout.size(29.0, 46.0) }).gap(8.0).items_center()
            .label(words.clone()).help(words);
        if r.category.is_none() {
            lead = lead.child(icon(if expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.text_muted));
            line = line.role("button").focusable(true).press_on_return().expanded(expanded).cursor(rune::Cursor::Pointer)
                .hover_fill(k.c.hover).press_fill(k.c.pressed).radius(8.0)
                .on_press(|s: &mut App, _: &mut Tx| s.expenses.utilities_expanded = !s.expenses.utilities_expanded);
        }
        line = line.child(lead).child(bar)
            .child(rounded(r.full).style(k.ty.ui_medium).column(k, 63.0 + extra).help(r.full.format(sym)));
        if has_last {
            let col = match s.expenses.comparison {
                Column::Difference => rounded(r.diff()).change().good_when_down().column(k, 55.0 + extra).help(r.diff().format_signed(sym)),
                Column::Previous => rounded(r.last).muted().column(k, 65.0 + extra).help(r.last.format(sym)),
                Column::Percent => {
                    let words = if sym.is_hidden() { crate::model::MASK.to_owned() } else { r.ratio().map_or_else(|| "—".to_owned(), |ratio| percent(ratio, sym)) };
                    let ink = if sym.is_hidden() || r.last.is_zero() || r.diff().is_zero() { k.c.text_muted }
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
    let what = if scope == Scope::Utilities { "utility bills" } else { "bills" };
    match (w.year(), has_last) {
        (Some(year), false) => {
            let when = match w.last { Some(last) if w.to_date => format!(" by {}", day(last.to)), _ => String::new() };
            let msg = format!("There are no {what} from {}{when} to compare {year} with.", year - 1);
            body = body.child(text(msg).font(k.ty.small).color(k.c.text_muted).wrap().pt(8.0));
        }
        (Some(_), true) => {
            if let (Some(_), Some(first)) = (w.since, b.first_bill) {
                let msg = format!("Your bills start on {}, so both years are compared from {} on.", first.short(), w.this.from.month_long());
                body = body.child(text(msg).font(k.ty.small).color(k.c.text_muted).wrap().pt(8.0));
            }
        }
        (None, false) => {
            body = body.child(text(format!("There are no earlier {what} for these dates.")).font(k.ty.small).color(k.c.text_muted).wrap().pt(8.0));
        }
        (None, true) => {}
    }
    col().key("expenses/yoy").min_w(0.0).gap(12.0).child(head).child(body)
}

/// The narrowest the grid's columns get: category, twelve months, total.
const GRID_CATEGORY_MIN: f32 = 116.0;
const GRID_MONTH_MIN: f32 = 56.0;
const GRID_TOTAL_MIN: f32 = 60.0;

/// The least each column takes: category, each month, the total; and the room inside a cell.
struct GridFit {
    category: f32,
    months: Vec<f32>,
    total: f32,
    pad: f32,
}

impl GridFit {
    /// Each column takes what its figures and headings (`titles`) need. Beside the charts, where
    /// the list is narrower than the page, the months close up to that, so a year shows whole; ones too wide
    /// for that (off the calendar a heading carries its year) keep their room and the grid
    /// scrolls, rather than run into each other or be cut.
    fn new(k: &Kit, sym: crate::model::MoneyFmt<'_>, grid: &Grid, titles: &[String], calendar: bool, style: &rune_kit::TableStyle, layout: crate::ui::Layout) -> GridFit {
        // [category, a month, total]
        let least = if layout.wide() {
            [96.0, 42.0, 50.0]
        } else if !calendar && !layout.roomy() {
            [96.0, GRID_MONTH_MIN, GRID_TOTAL_MIN]
        } else {
            [GRID_CATEGORY_MIN, GRID_MONTH_MIN, GRID_TOTAL_MIN]
        };
        let pad = if layout.wide() || (!calendar && !layout.roomy()) { 4.0 } else { style.cell_pad };
        if calendar && !layout.roomy() {
            return GridFit { category: least[0], months: vec![least[1]; grid.buckets.len()], total: least[2], pad };
        }
        let bare = sym.without_symbol();
        let figure = |m: &Money| match small(*m) {
            true => MoneyText::new(*m, bare).compact_if_huge(),
            false => MoneyText::new(*m, bare).compact_if_huge().whole(),
        }.shown();
        let widest = |all: &mut dyn Iterator<Item = &Money>, font| crate::ui::layout::widest_figure(all.map(figure), font);
        let head = |t: &str| crate::ui::layout::text_width(t, style.header_font) + 1.0;
        let month = |i: usize| widest(&mut grid.rows.iter().filter_map(|r| r.months.get(i)), k.ty.text_small)
            .max(widest(&mut grid.months.get(i).into_iter(), k.ty.text_small_medium))
            .max(titles.get(i).map_or(0.0, |t| head(t)));
        let months = (0..grid.buckets.len()).map(|i| (month(i) + 2.0 * pad).max(least[1])).collect();
        let total = widest(&mut grid.rows.iter().map(|r| &r.total).chain([&grid.total]), k.ty.text_small_medium).max(head("Total"));
        GridFit { category: least[0], months, total: (total + 2.0 * pad).max(least[2]), pad }
    }

    /// Whether the columns don't fit in `width` points, so the grid scrolls sideways.
    fn scrolls(&self, width: f32) -> bool {
        width < self.category + self.months.iter().sum::<f32>() + self.total
    }
}

/// Spending by category (rows) and month (columns), with totals: the kit table, so it scrolls
/// sideways under a pinned category column when the window is narrow. `width` is about how wide
/// the section's body is; when the months don't fit, the heading says the table scrolls.
pub fn grid(s: &App, d: &Data, k: &Kit, w: &Window, width: f32, layout: crate::ui::Layout) -> El {
    let grid: Rc<Grid> = Rc::new(d.grid_in(w, s.expenses.scope));
    let n_months = grid.buckets.len();
    // The pinned column and sticky header paint the kit's base fill; make it the card's.
    let mut on_card = k.clone();
    on_card.c.bg_base = card_fill(k);
    let mut style = theme::table_style(&on_card);
    let calendar = w.choice.is_calendar();
    // Off the calendar a heading carries its year: Nov ’25 and Nov ’26 are both there.
    let titles: Vec<String> = grid.buckets.iter()
        .map(|b| if calendar { b.from.month_short().to_owned() } else { format!("{} \u{2019}{:02}", b.from.month_short(), b.from.year().rem_euclid(100)) })
        .collect();
    let fit = GridFit::new(k, s.money_fmt(), &grid, &titles, calendar, &style, layout);
    style.cell_pad = fit.pad;
    let names: Rc<Vec<String>> = Rc::new(grid.rows.iter().map(|r| category_label(d, r.category)).collect());
    let ids: Rc<Vec<String>> =
        Rc::new(grid.rows.iter().map(|r| format!("cat-{}", r.category)).chain(["total".to_owned()]).collect());
    let count = ids.len();
    let selected = s.expenses.grid.cursor().and_then(|id| ids.iter().position(|row| row == id));
    let row_h = k.text_size(28.0);
    let height = k.text_size(30.0) + row_h * count as f32 + 2.0;
    let kit = k.clone();
    let chosen = theme::selected_inks(k);
    let picked = ids.iter().position(|id| s.expenses.grid.is_selected(id));
    let (g, n) = (grid.clone(), names.clone());
    let mut table = Table::new(
        |s: &App| &s.expenses.grid,
        |s: &mut App| &mut s.expenses.grid,
        move |_: &App| count,
        move |_: &App, i| Cow::Owned(ids.get(i).cloned().unwrap_or_default()),
    )
    .name(format!("Spending by category and month, {}", match w.year() { Some(y) => y.to_string(), None => crate::model::periods::range_words(w.full) }))
    .scroll_wide(true)
    .scroll_bar(true)
    .frozen_columns(1)
    .column(TableColumn::new("category", "Category").flex(1.4).min(fit.category).resizable(false));
    for (m, title) in titles.into_iter().enumerate() {
        table = table.column(TableColumn::new(format!("m{m}"), title).flex(1.0).min(fit.months.get(m).copied().unwrap_or(GRID_MONTH_MIN)).align(Align::End).resizable(false));
    }
    table = table
        .column(TableColumn::new("total", "Total").flex(1.15).min(fit.total).align(Align::End).resizable(false))
        .cell(move |s: &App, i, col| {
            let k = if picked == Some(i) { &chosen } else { &kit };
            let total_row = i >= g.rows.len();
            let font = if total_row { k.ty.text_small_medium } else { k.ty.text_small };
            if col == "category" {
                let name = if total_row { "Total".to_owned() } else { n.get(i).cloned().unwrap_or_default() };
                return Cell::el(text(name).font(font).color(k.c.text_base).single_line().truncate().w_full());
            }
            let (amount, has_bills) = match (col, g.rows.get(i)) {
                ("total", Some(r)) => (r.total, r.has_bills.iter().any(|&h| h)),
                ("total", None) => (g.total, g.months_has_bills.iter().any(|&h| h)),
                (m, r) => {
                    let idx = m.trim_start_matches('m').parse::<usize>().unwrap_or(0).min(n_months.saturating_sub(1));
                    match r {
                        Some(r) => (r.months.get(idx).copied().unwrap_or_default(), r.has_bills.get(idx).copied().unwrap_or(false)),
                        None => (g.months.get(idx).copied().unwrap_or_default(), g.months_has_bills.get(idx).copied().unwrap_or(false)),
                    }
                }
            };
            let font = if col == "total" { k.ty.text_small_medium } else { font };
            let dash = if s.hide_amounts { !has_bills } else { amount.is_zero() };
            let value = if dash {
                text("–").font(font).color(k.c.text_faint).align(Align::End)
            } else {
                let figure = MoneyText::new(amount, s.money_fmt().without_symbol()).compact_if_huge().style(font);
                if small(amount) { figure } else { figure.whole() }.build(k)
            };
            let exact = amount.format(s.money_fmt());
            Cell::el(value.w_full().help(exact.clone()).label(exact))
        });
    let table = table.style(style).build(s, &on_card).h(height);
    let mut rounded = format!("Rounded to whole {}", s.currency_symbol());
    if selected != Some(grid.rows.len()) {
        rounded.push_str(&format!(" · Total {}", grid.total.format(s.money_fmt())));
    }
    let note = if fit.scrolls(width) {
        row()
            .key("expenses/grid/scrolls")
            .gap(4.0)
            .items_center()
            .child(text(format!("{rounded} · Scroll sideways for every month")).font(k.ty.small).color(k.c.text_muted).single_line())
            .child(rune::icon(&crate::ui::icons::ARROW_RIGHT, 12.0).color(k.c.icon_muted))
    } else {
        text(rounded).font(k.ty.small).color(k.c.text_muted).single_line()
    };
    // The kit table has one Tab stop and an arrow-key row cursor. Give the selected
    // row's exact figures in reading order without adding a Tab stop for every cell.
    let detail = selected.map(|i| {
        let (name, amounts, has, total) = match grid.rows.get(i) {
            Some(r) => (names.get(i).map_or("", String::as_str), &r.months, &r.has_bills, r.total),
            None => ("Total", &grid.months, &grid.months_has_bills, grid.total),
        };
        let mut values = vec![format!("{name} {}", total.format(s.money_fmt()))];
        for ((bucket, m), &has_b) in grid.buckets.iter().zip(amounts).zip(has) {
            if if s.hide_amounts { has_b } else { !m.is_zero() } {
                let when = if calendar { bucket.from.month_short().to_owned() } else { bucket.from.month_year() };
                values.push(format!("{when} {}", m.format(s.money_fmt())));
            }
        }
        text(values.join(" · ")).font(k.ty.small).color(k.c.text_base).wrap().w_full()
            .key("expenses/grid/detail").role("status")
    });
    col().key("expenses/grid").w_full().gap(8.0).child(col().w_full().clip_rounded(k.radius.md).child(table))
        .child(note).children(detail)
}
