//! Spending by payee (B9): the Payees tab under Expenses' charts, ranking the period's bills
//! by who was paid, and the drill into one payee's bills (a chip on the Bills tab).
//!
//! The arithmetic is `model::payees::rank`; this module chooses the bills (the period, scope,
//! tags, category and the payee search) and lays the ranking out.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::{Cell, Kit, Table, TableColumn, TableStyle, TextInput};

use super::summary::category_label;
use crate::app::App;
use crate::model::expenses::Bill;
use crate::model::payees::{self, Payees};
use crate::model::spending::Window;
use crate::model::{BillId, Data};
use crate::ui::{EmptyState, MoneyText, badges, icons, theme};

/// The bills a ranking is made from: the period, scope, tags (already in `d`), the category
/// filter and the payee search.
fn chosen<'a>(
    s: &App,
    d: &'a Data,
    p: crate::model::expenses::Period,
    utilities: &std::collections::HashSet<crate::model::CategoryId>,
) -> Vec<&'a Bill> {
    let ui = &s.expenses;
    if ui.scope == crate::model::expenses::Scope::Utilities
        && ui.category.is_some_and(|c| !utilities.contains(&c))
    {
        return Vec::new();
    }
    let query = payees::key(&ui.payee_search.text);
    d.bills_in(p, ui.scope)
        .filter(|b| b.visible_amount(ui.scope, ui.category, utilities).is_some())
        .filter(|b| query.is_empty() || label_key(b).contains(&query))
        .collect()
}

/// What a payee search compares with: the payee's key, or "no payee" for a blank one.
fn label_key(b: &Bill) -> String {
    let k = payees::key(&b.payee);
    if k.is_empty() { "no payee".to_owned() } else { k }
}

/// The ranking for the page as it stands.
pub fn ranking(s: &App, d: &Data, w: &Window) -> Payees {
    let ui = &s.expenses;
    let utilities = d.utility_id_set();
    let current = chosen(s, d, w.full, &utilities);
    let prior: Option<Vec<&Bill>> = w.last.map(|p| chosen(s, d, p, &utilities)).filter(|b| !b.is_empty());
    let mut r = payees::rank(
        current.iter().copied(),
        prior.as_ref().map(|p| (w.this, p.as_slice())),
        |b| b.visible_amount(ui.scope, ui.category, &utilities).unwrap_or(crate::model::Money::ZERO),
    );
    if s.expenses.payees.sort() == Some(("spent", rune_kit::SortDir::Ascending)) {
        r.rows.reverse();
    }
    r
}

/// The payee search ("Find a payee").
pub fn search(s: &App, k: &Kit) -> El {
    let search = TextInput::new(&s.expenses.payee_search).width(Some(super::bills::SEARCH_WIDTH)).height(32.0).label("Find a payee")
        .placeholder("Find a payee").leading_icon(&icons::SEARCH).leading_icon_size(16.0)
        .on_edit(|s: &mut App| &mut s.expenses.payee_search);
    let search = if s.expenses.payee_search.text.is_empty() { search } else {
        search.clear_button().on_action(|s: &mut App, tx: &mut Tx| s.clear_payee_search(tx))
    };
    search.build(k).key("expenses/payees/search")
}

/// `{n} payees` for the controls row.
pub fn count_words(r: &Payees) -> String {
    crate::model::book::plural(r.rows.len(), "payee")
}

/// The table's columns in points: payee, bills, last bill, the bar, share, spent, change.
type Columns = [f32; 7];
/// The width a sort arrow takes in a heading.
const SORT_W: f32 = 18.0;
const BAR_MIN_W: f32 = 40.0;

/// Column `i` at its measured width where there is one, else by weight.
fn track(c: TableColumn, columns: Option<Columns>, i: usize, weight: f32, min: f32) -> TableColumn {
    match columns {
        Some(widths) => c.width(widths[i]).min(widths[i].min(min)),
        None => c.flex(weight).min(min),
    }
}

fn last_words(p: &payees::PayeeRow, multi_year: bool) -> String {
    if multi_year { p.last.short() } else { format!("{} {}", p.last.month_short(), p.last.day()) }
}

/// A payee's share of the period's spending ("—" when that comes to nothing or less).
fn share_words(r: &Payees, spent: crate::model::Money) -> String {
    r.share_tenths(spent).map_or_else(|| "\u{2014}".to_owned(), crate::model::income::rate_words)
}

/// The columns where there is room to fit them (`Layout::roomy`): every figure (the total's
/// too) has the room it needs, which comes off the bars first and then the names.
fn fitted(k: &Kit, sym: crate::model::MoneyFmt<'_>, r: &Payees, versus: &str, multi_year: bool, width: f32) -> Columns {
    use crate::ui::layout::{text_width, tracks, widest_figure};
    // Between a figure and the column before it.
    const GAP: f32 = 12.0;
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let head = |t: &str| text_width(t, k.ty.small_medium);
    let figure = |t: &str| text_width(t, theme::tabular(k.ty.ui_medium));
    let spent = |m| MoneyText::new(m, sym).compact_if_huge().shown();
    let change = |m| MoneyText::new(m, sym).change().compact_if_huge().shown();
    let last = MONTHS.iter().map(|m| text_width(&format!("{m} 30{}", if multi_year { ", 2026" } else { "" }), theme::tabular(k.ty.ui))).fold(0.0, f32::max);
    // A refund can make a share far below zero, or put the others far over 100%.
    let share = widest_figure(r.rows.iter().map(|p| sym.mask_text(share_words(r, p.spent))).chain([sym.mask_text("100%")]), k.ty.ui);
    let changes = match r.change {
        Some(c) => GAP + widest_figure(r.rows.iter().filter_map(|p| p.change).chain([c]).map(change), k.ty.ui_medium).max(head(versus)),
        None => 0.0,
    };
    // The bars give way first, then the names.
    let needs = [
        BAR_MIN_W,
        110.0,
        GAP + figure(&r.bills.to_string()).max(head("Bills")),
        GAP + last.max(head("Last bill")),
        GAP + share.max(head("Share")),
        GAP + widest_figure(r.rows.iter().map(|p| spent(p.spent)).chain([spent(r.total)]), k.ty.ui_medium).max(head("Spent") + SORT_W),
        changes,
    ];
    let shares = [1.55, 1.92, 0.46, 0.83, 0.58, 0.96, if r.change.is_some() { 1.04 } else { 0.0 }];
    let t = tracks(width - 16.0, &shares, &needs);
    [t[1], t[2], t[3], t[0], t[4], t[5], t[6]]
}

/// The ranking table, its pinned total and the note under it; or the empty states.
pub fn list(s: &App, d: &Data, k: &Kit, w: &Window, r: Payees, width: f32, layout: crate::ui::Layout) -> El {
    let ui = &s.expenses;
    let sym = s.money_fmt().to_owned();
    let within = match w.year() { Some(y) => format!("in {y}"), None => "in this period".to_owned() };
    if r.rows.is_empty() {
        let query = ui.payee_search.text.trim().to_owned();
        if !query.is_empty() {
            let all = all_payees(s, d, w);
            let message = if all == 1 {
                format!("Clear the search to see 1 payee {within}. You can enter or change a payee when you edit a bill.")
            } else {
                format!("Clear the search to see all {all} payees {within}. You can enter or change a payee when you edit a bill.")
            };
            return EmptyState::new(format!("No payees match \u{201c}{query}\u{201d}"), message)
                .icon(&icons::SEARCH).short()
                .before_action("expenses/payees/clear", "Clear search", |s: &mut App, tx: &mut Tx| s.clear_payee_search(tx))
                .build(k).key("expenses/payees/none");
        }
        let category = ui.category.map(|c| category_label(d, c)).unwrap_or_default();
        return EmptyState::new(format!("No payees in {category} {within}"), "")
            .icon(&icons::EXPENSES).short()
            .before_action("expenses/payees/all-categories", "Show all categories", |s: &mut App, _: &mut Tx| s.clear_bill_category())
            .build(k).key("expenses/payees/none");
    }
    let compact = width < 682.0;
    let has_change = r.change.is_some();
    let versus = match w.year() {
        Some(y) if compact => format!("vs. {}", y - 1),
        Some(y) if w.to_date && w.since.is_none() => format!("vs. {} to date", y - 1),
        Some(y) => format!("vs. {}", y - 1),
        None if w.since.is_some() => "vs. matched dates".to_owned(),
        None => "vs. prior year".to_owned(),
    };
    let max = r.max_spent();
    let rows = Rc::new(r);
    let count = rows.rows.len();
    let row_h = if compact { 38.0 } else { 40.0 };
    let style = TableStyle {
        row_height: row_h, header_height: 32.0, cell_pad: 0.0, font: k.ty.ui,
        header_font: k.ty.small_medium, text: k.c.text_muted, selected: theme::selected(k),
        rule: k.c.border_weak, ..theme::table_style(k)
    };
    let visible = if compact { 7 } else { 12 };
    let height = style.header_height + row_h * count.min(visible) as f32 + 2.0;
    let kit = k.clone();
    let chosen = theme::selected_inks(k);
    let picked = ui.payees.selected().next().and_then(|id| id.strip_prefix("payee-")).map(str::to_owned);
    let (cells, ids) = (rows.clone(), rows.clone());
    let ink = theme::book_ink(k, s.book_color()).alpha(0.86);
    let multi_year = rows.rows.iter().any(|p| p.last.year() != w.full.to.year()) || w.full.from.year() != w.full.to.year();
    let columns = layout.roomy().then(|| fitted(k, s.money_fmt(), &rows, &versus, multi_year, width));
    let mut table = Table::new(
        |s: &App| &s.expenses.payees,
        |s: &mut App| &mut s.expenses.payees,
        move |_: &App| count,
        move |_: &App, i| Cow::Owned(ids.rows.get(i).map(|p| format!("payee-{}", p.key)).unwrap_or_default()),
    )
    .name("Payees").style(style)
    .column(track(TableColumn::new("payee", "Payee"), columns, 0, if compact { 1.63 } else { 1.92 }, 110.0).resizable(false))
    .column(track(TableColumn::new("bills", "Bills"), columns, 1, if compact { 0.38 } else { 0.46 }, 36.0).align(Align::End).resizable(false));
    if !compact {
        table = table.column(track(TableColumn::new("last", "Last bill"), columns, 2, 0.83, 64.0).align(Align::End).resizable(false))
            .column(track(TableColumn::new("bar", "").label("Share of spending"), columns, 3, 1.55, BAR_MIN_W).resizable(false))
            .column(track(TableColumn::new("share", "Share"), columns, 4, 0.58, 50.0).align(Align::End).resizable(false));
    }
    table = table.column(track(TableColumn::new("spent", "Spent"), columns, 5, if compact { 0.82 } else { 0.96 }, 80.0).align(Align::End).sortable().resizable(false));
    if has_change {
        table = table.column(track(TableColumn::new("change", versus), columns, 6, if compact { 0.86 } else { 1.04 }, 80.0).align(Align::End).resizable(false));
    }
    let table = table
        .column(TableColumn::new("open", "").label("Show bills").width(16.0).min(12.0).resizable(false))
        .cell(move |s: &App, i, column| {
            let Some(p) = cells.rows.get(i) else { return Cell::text("") };
            let k = if picked.as_deref() == Some(&p.key) { &chosen } else { &kit };
            match column {
                "payee" => {
                    let badge_cat = s.expenses.category.or_else(|| {
                        if s.expenses.scope == crate::model::expenses::Scope::Utilities
                            && !s.data.category(p.category).is_some_and(|c| c.utility)
                        {
                            let utils = s.data.utility_id_set();
                            s.data.bills.iter().filter(|b| payees::key(&b.payee) == p.key).max_by_key(|b| (b.date, b.id))
                                .and_then(|b| b.parts().find(|(c, _)| utils.contains(c)).map(|(c, _)| c))
                        } else {
                            None
                        }
                    }).unwrap_or(p.category);
                    let category = category_label(&s.data, badge_cat);
                    Cell::el(row().w_full().gap(8.0).items_center().pl(8.0)
                        .child(badges::bill(k, &category, &p.label).disc(24.0))
                        .child(text(p.label.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(p.label.clone()).shrink().min_w(0.0)))
                }
                "bills" => Cell::el(text(p.bills.to_string()).font(theme::tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).w_full()),
                "last" => {
                    let words = last_words(p, multi_year);
                    Cell::el(text(words).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w_full())
                }
                "bar" => {
                    if sym.is_hidden() {
                        Cell::el(row().w_full().items_center().pl(12.0).a11y_hidden().child(crate::ui::privacy::neutral_bar(k, 6.0)))
                    } else {
                        let ratio = if max.is_positive() && p.spent.is_positive() { (p.spent.to_units_f64() / max.to_units_f64()) as f32 } else { 0.0 };
                        Cell::el(row().w_full().items_center().pl(12.0).a11y_hidden().child(rune::el().w_frac(ratio).h(6.0).radius(3.0).fill(ink)))
                    }
                }
                "share" => {
                    Cell::el(text(sym.as_fmt().mask_text(share_words(&cells, p.spent))).font(theme::tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).w_full())
                }
                "spent" => Cell::el(MoneyText::new(p.spent, sym.as_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k).w_full()),
                "change" => match p.change {
                    Some(c) => Cell::el(MoneyText::new(c, sym.as_fmt()).change().good_when_down().compact_if_huge().build(k).w_full()),
                    None => Cell::el(text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w_full().help(format!("No earlier bills for {}", p.label))),
                },
                _ => Cell::el(row().w_full().justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted))),
            }
        })
        .on_open(|s: &mut App, id: &str, tx: &mut Tx| {
            if let Some(key) = id.strip_prefix("payee-") {
                s.show_payee(key.to_owned(), tx);
            }
        })
        .row({
            let rule = k.c.border_weak;
            move |_, _, r| r.border_sides([0.0, 0.0, 1.0, 0.0], rule)
        })
        .scroll_bar(true)
        .build(s, k)
        .h(height);
    let total_words = if count == 1 { "1 payee".to_owned() } else { format!("All {count} payees") };
    // The total keeps the table's tracks, so its figures sit under their columns.
    let sized = |i: usize, weight: f32| match columns {
        Some(c) => row().w(c[i]),
        None => row().grow(weight).w(0.0),
    };
    let cell = |i: usize, weight: f32, child: El| sized(i, weight).min_w(0.0).justify_end().child(child);
    let strong = |words: String| text(words).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).single_line();
    let mut total = row().key("expenses/payees/total").w_full().h(row_h).items_center()
        .fill(theme::tint(k)).radius(8.0)
        .label(format!("{total_words}, {} bills, {}", rows.bills, rows.total.format(s.money_fmt())))
        .child(sized(0, if compact { 1.63 } else { 1.92 }).min_w(0.0).pl(8.0).child(text(total_words).font(k.ty.ui_medium).color(k.c.text_base).single_line()))
        .child(cell(1, if compact { 0.38 } else { 0.46 }, strong(rows.bills.to_string())));
    if !compact {
        let share = if s.hide_amounts || rows.total.is_positive() { s.money_fmt().mask_text("100%") } else { String::new() };
        total = total.child(match columns {
            Some(c) => rune::el().w(c[2] + c[3]),
            None => rune::el().grow(0.83 + 1.55).w(0.0),
        }).child(cell(4, 0.58, strong(share)));
    }
    total = total.child(cell(5, if compact { 0.82 } else { 0.96 }, MoneyText::new(rows.total, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k)));
    if let Some(c) = rows.change {
        total = total.child(cell(6, if compact { 0.86 } else { 1.04 }, MoneyText::new(c, s.money_fmt()).change().good_when_down().compact_if_huge().style(k.ty.ui_medium).build(k)));
    }
    total = total.child(rune::el().w(16.0));
    let only_blank = rows.rows.len() == 1 && rows.rows[0].key.is_empty();
    let note = if only_blank {
        "Add a payee when you edit a bill to see separate totals.".to_owned()
    } else if compact {
        format!("Select a payee for its bills. Changes compare {} in both years.", crate::model::periods::range_no_year(w.this))
    } else {
        "Select a payee for its bills. Case and extra spaces are ignored. Unnamed bills appear under \u{201c}No payee\u{201d}.".to_owned()
    };
    col().key("expenses/payees").w_full().gap(0.0)
        .child(table)
        .child(total)
        .child(row().w_full().gap(8.0).items_center().pt(12.0)
            .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(text(note).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)))
}

/// How many payees the period has without the search.
fn all_payees(s: &App, d: &Data, w: &Window) -> usize {
    let ui = &s.expenses;
    let utilities = d.utility_id_set();
    if ui.scope == crate::model::expenses::Scope::Utilities
        && ui.category.is_some_and(|c| !utilities.contains(&c))
    {
        return 0;
    }
    let mut keys: Vec<String> = d.bills_in(w.full, ui.scope)
        .filter(|b| b.visible_amount(ui.scope, ui.category, &utilities).is_some())
        .map(|b| payees::key(&b.payee)).collect();
    keys.sort_unstable();
    keys.dedup();
    keys.len()
}

/// The drill's line under the controls: the removable payee chip, its bills and sum, and
/// All payees.
pub fn drill_line(s: &App, d: &Data, k: &Kit, key: &str, ids: &[BillId]) -> El {
    let label = d.bills.iter().filter(|b| payees::key(&b.payee) == key).max_by_key(|b| (b.date, b.id))
        .map_or_else(|| "No payee".to_owned(), |b| payees::label(&payees::tidy(&b.payee), key, d.bills.iter().any(|b| b.payee.trim().is_empty())));
    let utilities = d.utility_id_set();
    let sum: crate::model::Money = ids
        .iter()
        .filter_map(|id| d.bill(*id))
        .filter_map(|b| b.visible_amount(s.expenses.scope, s.expenses.category, &utilities))
        .sum();
    let chip = crate::ui::chip::Chip::new(label.clone()).max_width(220.0)
        .on_remove("expenses/payee-chip/remove", crate::instant::switching(|s: &mut App, _: &mut Tx| s.clear_payee()))
        .build(k)
        .key("expenses/payee-chip");
    let summary = format!("{}  \u{b7}  {}", crate::model::book::plural(ids.len(), "bill"), sum.format(s.money_fmt()));
    let has_trend = !ids.is_empty() || {
        let sel = crate::model::spending::BillSelection::new(s.expenses.scope, s.expenses.tags.clone());
        let w = s.data.window_for(s.expenses.choice(s.today), s.today, &sel.tags);
        s.data.selected_bills(w.full, &sel).any(|b| payees::key(&b.payee) == key)
            || w.last.is_some_and(|p| s.data.selected_bills(p, &sel).any(|b| payees::key(&b.payee) == key))
    };
    let trend_btn = has_trend.then(|| {
        let key_for_trend = key.to_owned();
        let _looking = crate::ui::edits::looking();
        crate::ui::buttons::section_action("See trend")
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                s.open_trend_from_spending(crate::model::spending_trend::TrendSubject::Payee(key_for_trend.clone()), tx);
            }))
            .build(k)
            .label(format!("See spending trend for {label}"))
            .key("expenses/payees/trend")
    });
    let all = crate::ui::buttons::back(k, "All payees", crate::instant::switching(|s: &mut App, _: &mut Tx| {
        s.expenses.payee = None;
        s.set_lower_tab(2);
    })).key("expenses/payees/back").mr(crate::ui::buttons::BACK_END);
    row().key("expenses/payee-line").w_full().gap(12.0).items_center().flex_wrap()
        .label(format!("Payee {label}, {summary}"))
        .child(text("Payee").font(k.ty.small).color(k.c.text_muted))
        .child(chip)
        .child(text(summary).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line())
        .child(rune::el().grow(1.0))
        .children(trend_btn)
        .child(all)
}

impl App {
    /// Bills (0), the grid (1) or Payees (2) under Spending's charts. The linked loan bills
    /// a Cash flow month opened are a subset of the bill list only: leaving the list ends it
    /// (the month's dates stay), so a ranking and the bills behind it always agree.
    pub fn set_lower_tab(&mut self, i: usize) {
        self.expenses.lower = super::Lower::ALL.get(i).copied().unwrap_or_default();
        self.receipts_tab_shown();
        if i != 0 {
            self.expenses.linked_only = false;
        }
    }

    /// A payee's bills: the Bills tab with that payee's exact key as a chip.
    pub fn show_payee(&mut self, key: String, tx: &mut Tx) {
        self.expenses.payee = Some(key);
        self.expenses.lower = super::Lower::Bills;
        self.expenses.search = rune::TextEdit::default();
        self.expenses.bills.clear_selection();
        self.land_switch(tx);
    }

    /// Clear search: the payee list again, focus back in the search.
    pub fn clear_payee_search(&mut self, tx: &mut Tx) {
        self.reset_payee_search();
        tx.focus("expenses/payees/search", false);
    }

    pub fn reset_payee_search(&mut self) {
        self.expenses.payee_search = rune::TextEdit::default();
    }

    /// Every payee's bills in the list again.
    pub fn clear_payee(&mut self) {
        self.expenses.payee = None;
    }
}
