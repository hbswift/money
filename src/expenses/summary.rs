//! The year's figures: headline cards, the monthly chart, year over year by category, and the
//! month-by-category grid. All numbers come from `model::expenses`.

use rune::{El, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::expenses::{Comparison, Scope};
use crate::model::spending::{Figure, SpendingBundle, Window};
use crate::model::tags::TagInfo;
use crate::model::{BillId, CategoryId, Data, Date, Money};
use crate::ui::month_bars::{Month, MonthBars, legend_item};
use crate::ui::theme;
use crate::ui::{ChangeText, MoneyText, headline_label};

/// Cached derived rollups for Expenses, keyed by `App::data_revision` and filter inputs.
#[derive(Default)]
pub(crate) struct Caches {
    pub bundle: rune::Selector<SpendingBundle>,
    pub changes: rune::Selector<crate::model::spending_change::SpendingChanges>,
    pub trend_catalog: rune::Selector<crate::model::spending_trend::TrendCatalog>,
    pub trend: rune::Selector<crate::model::spending_trend::SpendingTrend>,
    pub bill_rows: rune::Selector<Vec<(BillId, usize)>>,
    pub tags: rune::Selector<Vec<TagInfo>>,
    pub subscriptions: rune::Selector<crate::model::subscription_report::Report>,
    pub unusual: rune::Selector<crate::model::unusual::Review>,
    pub any_tags: rune::Selector<bool>,
}

/// A category's name, marked when archived or unknown.
pub fn category_label(d: &Data, id: CategoryId) -> String {
    match d.category(id) {
        Some(c) if c.archived => format!("{} (archived)", c.name),
        Some(c) => c.name.clone(),
        None => "Unknown category".to_owned(),
    }
}

/// How a bill's category (or split categories) reads on a single line.
///
/// Ordinary bill: `"Groceries"`. Split bill: `"Groceries, Household"` (or `"Groceries, Household +1"`
/// for three or more lines).
pub fn bill_category_summary(d: &Data, b: &crate::model::Bill) -> String {
    if !b.is_split() {
        return category_label(d, b.category);
    }
    categories_summary(d, &b.parts().map(|(c, _)| c).collect::<Vec<_>>())
}

/// The same for the categories of a bill being typed; empty with none.
pub fn categories_summary(d: &Data, categories: &[crate::model::CategoryId]) -> String {
    let names: Vec<String> = categories.iter().map(|c| category_label(d, *c)).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a}, {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} +{}", rest.len()),
    }
}

/// Detailed hover tooltip for a split bill's breakdown (`"Split: Groceries $85.00 · Household $35.00"`),
/// masked through `sym` in privacy mode. `None` for an ordinary bill.
pub fn bill_split_tooltip(d: &Data, b: &crate::model::Bill, sym: crate::model::MoneyFmt<'_>) -> Option<String> {
    if !b.is_split() {
        return None;
    }
    let parts: Vec<String> = b
        .parts()
        .map(|(c, a)| format!("{} {}", category_label(d, c), a.format(sym)))
        .collect();
    Some(format!("Split: {}", parts.join(" \u{b7} ")))
}

/// `Jan 4` / `Dec 31`.
pub fn day(d: Date) -> String {
    format!("{} {}", d.month_short(), d.day())
}

/// What a figure is compared with: "vs 2025", "vs 2025 to Nov 20", "vs Dec 1 – 31, 2024".
fn versus(cmp: &Comparison) -> String {
    let last = cmp.year - 1;
    match (cmp.since, cmp.to_date) {
        (Some(from), _) => format!("vs {} – {}, {last}", day(from), day(cmp.last.to)),
        (None, true) => format!("vs. {last} to date"),
        (None, false) => format!("vs. {last}"),
    }
}

/// The periods both years are compared over, said in a line.
pub fn compared_over(cmp: &Comparison) -> String {
    let span = format!("{} – {}", day(cmp.this.from), day(cmp.this.to));
    match (cmp.since, cmp.to_date) {
        (Some(_), _) => format!("Both years {span}: the months you have bills for"),
        (None, true) => format!("Both years to {}", day(cmp.this.to)),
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

/// The window's comparison as the year arithmetic words it (calendar years only).
fn calendar(w: &Window) -> Comparison {
    let year = w.year().unwrap_or(w.full.from.year());
    Comparison { year, this: w.this, last: w.last.unwrap_or(w.this), to_date: w.to_date, since: w.since }
}

/// What a change is "vs": the year arithmetic's words for a calendar year, else "on matched
/// dates" when tracking clipped the start and "vs. prior year" when both windows are whole.
pub fn versus_words(w: &Window) -> String {
    if w.choice.is_calendar() {
        return versus(&calendar(w));
    }
    if w.since.is_some() { "on matched dates".into() } else { "vs. prior year".into() }
}

/// Why there's no comparison.
fn nothing_words(w: &Window) -> String {
    if w.choice.is_calendar() { nothing_before(&calendar(w)) } else { "No earlier period to compare".into() }
}

/// Keep the compact summaries, except when rounding would turn a real amount into zero.
pub(super) fn small(value: Money) -> bool {
    !value.is_zero() && value.reads_zero_whole()
}

pub(super) fn rounded(value: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if small(value) { value.format(sym) } else { value.format_whole(sym) }
}

/// Shared by Spending and Budgets. Keyboard focus expands the value in place.
pub(super) fn figure(s: &App, k: &Kit, key: &str, value: Money, width: f32, size: f32) -> El {
    let key = format!("{key}/amount");
    let sym = s.money_fmt();
    let exact = value.format(sym);
    let amount = if s.expenses.focused_figure.as_ref() == Some(&key) {
        headline_label(k, Some(value), &exact, &exact, width, size)
    } else {
        headline_label(k, Some(value), &rounded(value, sym), &value.format_compact(sym), width, size)
    };
    amount
        .key(key.clone()).focusable(true).help(exact.clone()).label(exact)
        .on_focus_change(move |s: &mut App, focused, _| {
            s.expenses.focused_figure = focused.then(|| key.clone());
        })
}

/// The figures strip. The totals include every bill in the period; a future bill must not be
/// presented as spending "through today".
pub fn strip(s: &App, k: &Kit, b: &SpendingBundle, layout: crate::ui::Layout) -> El {
    let w = &b.window;
    let width = layout.width;
    let sym = s.money_fmt();
    let scope = s.expenses.scope;
    let compact = width < 785.0;
    let caption = |words: String| text(words).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    let compared = |fig: Figure, has: bool| -> El {
        if !has { return caption("Nothing logged yet".into()); }
        match fig.change() {
            Some((change, ratio)) => {
                let delta = ChangeText::new(change, ratio, sym).style(k.ty.small_medium).good_when_down();
                let delta = if small(change) { delta.cents() } else { delta };
                (if compact { col().items_start() } else { row().items_center().flex_wrap() }).w_full().gap(4.0)
                    .child(delta.build(k).help(change.format_signed(sym)))
                    .child(caption(versus_words(w)))
            }
            None => caption(nothing_words(w)),
        }
    };
    let padding = if compact { 12.0 } else { 24.0 };
    // Give the total the widest column. In a narrow window use equal widths.
    let weights = match (scope, compact) {
        (Scope::All, false) => [1.22, 0.95, 1.0],
        (Scope::All, true) => [1.0, 1.0, 1.0],
        (Scope::Utilities, false) => [1.16, 1.0, 0.0],
        (Scope::Utilities, true) => [1.0, 1.0, 0.0],
    };
    let rules = if scope == Scope::All { 2.0 } else { 1.0 };
    let column = (width - rules * (2.0 * padding + 1.0)) / weights.iter().sum::<f32>();
    let stat = |key: &str, title: &str, label: &str, value: Money, under: El, index: usize| {
        let major = index == 0;
        let size = match (major, compact) { (true, false) => layout.size(40.0, 56.0), (false, false) => layout.size(32.0, 48.0), (_, true) => 28.0 };
        let weight = weights[index];
        let amount = figure(s, k, key, value, column * weight, size);
        col().key(key.to_owned()).label(format!("{label}: {}", value.format(sym)))
            .grow(weight).w(0.0).min_w(0.0).gap(4.0)
            .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate())
            .child(row().w_full().h(if compact { 36.0 } else { layout.size(48.0, 68.0) }).items_center()
                .child(if !sym.is_hidden() && value.is_negative() { amount.color(crate::ui::loss(k)) } else { amount }))
            .child(under)
    };
    let rule = || rune::el().w(1.0).mx(padding).fill(k.c.border_weak).a11y_hidden();
    let (average, months) = b.avg_scope;
    let mut over = format!("Average over {}", crate::model::book::plural(months as usize, "month"));
    if !w.choice.is_calendar() && let Some(since) = b.tracked_since {
        over = format!("{over}. Since {}", since.month_year());
    }
    let year_words = w.year().map(|y| format!("in {y}"));
    let mut strip = row().key("expenses/figures").w_full().items_stretch();
    let util = b.figure_util;
    match scope {
        Scope::All => {
            let total = b.figure_all;
            let (title, label) = match w.year() {
                Some(year) if w.to_date && !b.has_future_bills => (format!("Spent through {}", day(s.today)), format!("Spent in {year}")),
                Some(year) => (format!("Spent in {year}"), format!("Spent in {year}")),
                None => (super::period::spent_title(w.choice).to_owned(), super::period::spent_title(w.choice).to_owned()),
            };
            strip = strip
                .child(stat("expenses/total", &title, &label, total.total, compared(total, b.has_all), 0))
                .child(rule())
                .child(stat("expenses/utilities", "Utilities", "Of which utilities", util.total, compared(util, b.has_util), 1))
                .child(rule());
            if let Some(tag) = s.expenses.tags.single() {
                let all = s.data.tag_total(tag, Scope::All);
                let under = caption(format!("{} tagged {tag}", crate::model::book::plural(all.bills, "bill")));
                strip.child(stat("expenses/tag-total", "All years", &format!("“{tag}” in all years"), all.total, under, 2))
            } else {
                let (util_avg, _) = b.avg_util;
                let under = caption(format!("Including {} for utilities", rounded(util_avg, sym))).help(format!("{} for utilities. {over}", util_avg.format(sym)));
                strip.child(stat("expenses/average", "Monthly average", "Average per month", average, under, 2).help(over))
            }
        }
        Scope::Utilities => {
            let title = format!("Utilities {}", year_words.unwrap_or_else(|| super::period::in_period(w.choice).to_owned()));
            let n = crate::model::book::plural(months as usize, "month");
            strip.child(stat("expenses/utilities", &title, &title, util.total, compared(util, b.has_util), 0)).child(rule())
                .child(stat("expenses/average", "Utilities per month", "Utilities per month", average, caption(format!("Over {n}")), 1).help(over))
        }
    }
}

/// The month bars with the same days a year earlier as ticks: twelve for a calendar year,
/// every month the period touches otherwise.
pub fn monthly(s: &App, d: &Data, k: &Kit, b: &SpendingBundle, room: f32, height: f32, side_by_side: bool) -> El {
    let w = &b.window;
    let scope = s.expenses.scope;
    let sym = s.money_fmt();
    let buckets = &b.months;
    let has_last = buckets.iter().any(|m| m.prior.is_some());
    let ink = theme::teal(k);
    let other = theme::pair(k, "#a6caff", "#5174a2");
    let months: Vec<Month> = buckets.iter().map(|m| Month { low: m.utilities, high: m.total - m.utilities, last_year: m.prior, ..Default::default() }).collect();
    let what = if scope == Scope::Utilities { "Utilities" } else { "Spending" };
    let selected = s.expenses.hover.or(s.expenses.focused_month);
    // Keep the readout clear of the axes and out of the scrolling plot. When no bar
    // is active use the most recent month with bills, so the plot never jumps.
    let shown_idx = selected.filter(|&i| i < buckets.len()).or_else(|| {
        let last = b.latest_bill_date?;
        buckets.iter().position(|m| last >= m.from && last <= m.to)
    });
    let range = match w.year() { Some(y) => y.to_string(), None => crate::model::periods::range_words(w.full) };
    let mut chart = MonthBars::new("expenses/monthly", sym)
        .label(format!("{what} by month, {range}"))
        .months(months).names("Utilities", "Other spending")
        .colors(ink, other)
        .height(height)
        .hovered(selected)
        .on_hover(|s: &mut App, i| s.expenses.hover = i)
        .on_focus(|s: &mut App, i| {
            s.expenses.focused_month = i;
            if i.is_some() { s.expenses.hover = None; }
        });
    if !w.choice.is_calendar() {
        let ends: Vec<(Date, Date)> = buckets.iter().map(|m| (m.from, m.to)).collect();
        chart = chart.axis(super::period::axis_labels(&ends, room - 36.0))
            .spoken(buckets.iter().map(|m| super::period::bucket_words(m.from, m.to, m.total, m.utilities, m.prior, sym)).collect())
            .room(room);
    }
    let chart = chart.build(k);
    let mut legend = row().gap(12.0).items_center().flex_wrap().child(legend_item(k, ink, "Utilities", false));
    if scope == Scope::All { legend = legend.child(legend_item(k, other, "Other spending", false)); }
    if has_last {
        let prior = match w.year() { Some(y) => (y - 1).to_string(), None => "Prior year".to_owned() };
        legend = legend.child(legend_item(k, theme::secondary(k), &prior, true));
    }
    let head = row().w_full().min_h(if side_by_side { 32.0 } else { 24.0 }).gap(8.0).flex_wrap().items_center()
        .child(text("By month").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(legend);
    col().key("expenses/by-month").min_w(0.0).gap(8.0).child(head)
        .children(shown_idx.map(|i| readout(s, d, k, &buckets[i], b.month_largest.get(i).copied().flatten(), room))).child(chart)
}

fn readout(s: &App, d: &Data, k: &Kit, m: &crate::model::spending::Month, largest_id: Option<BillId>, room: f32) -> El {
    let sym = s.money_fmt();
    let span = crate::model::expenses::Period { from: m.from, to: m.to };
    let whole = m.from.day() == 1 && m.to == m.to.last_of_month();
    let name = if whole { format!("{} {}", m.from.month_long(), m.from.year()) } else { crate::model::periods::range_words(span) };
    let largest = largest_id.and_then(|id| d.bill(id));
    let month_key = format!("{}-{}", m.from.iso(), m.to.iso());
    let trailing = if let Some(b) = largest {
        let payee = if b.payee.is_empty() { bill_category_summary(d, b) } else { b.payee.clone() };
        let shown = if s.expenses.scope == Scope::Utilities {
            b.utility_amount(&d.utility_id_set())
        } else {
            b.amount
        };
        let label = if !sym.is_hidden() && shown.is_negative() { "Refund" } else { "Largest bill" };
        row().key(format!("bill-{month_key}")).transition(rune::Transition::none()).mount_whole().ride_trailing()
            .shrink().min_w(0.0).gap(8.0).items_center()
            .child(text(label).font(k.ty.small).color(k.c.text_muted))
            .child(text(payee.clone()).font(k.ty.small_medium).color(k.c.text_base).shrink().min_w(0.0).truncate().single_line().help_when_truncated(payee))
            .child(MoneyText::new(shown, sym).style(k.ty.small_medium).column(k, 86.0))
    } else {
        text("No bills logged").key(format!("empty-{month_key}")).transition(rune::Transition::none()).ride_trailing()
            .font(k.ty.small).color(k.c.text_muted)
    };
    let head = row().key("head").w_full().gap(16.0).items_center().justify_between()
        .child(text(name).key(format!("m-{month_key}")).transition(rune::Transition::none()).font(k.ty.ui_medium).color(k.c.text_base).single_line())
        .child(trailing);
    let all = s.expenses.scope == Scope::All;
    let count = if all { 4.0 } else { 3.0 };
    let width = ((room - 24.0 - (count - 1.0) * 8.0) / count).floor();
    let cell = |key: &str, title: &str, amount: Option<Money>| {
        let value = match amount {
            Some(m) => MoneyText::new(m, sym).style(k.ty.ui_medium).column(k, width).w_fit(),
            None => text("—").font(k.ty.ui).color(k.c.text_muted).label("No prior record"),
        };
        col().key(key.to_owned()).grow(1.0).w(0.0).items_end()
            .child(text(title.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line())
            .child(value.key(month_key.clone()).transition(rune::Transition::none()).ride_trailing())
    };
    let mut values = row().key("values").w_full().gap(8.0).child(cell("utilities", "Utilities", Some(m.utilities)));
    if all { values = values.child(cell("other", "Other spending", Some(m.total - m.utilities))); }
    values = values.child(cell("total", "Total", Some(m.total))).child(cell("prior", "Last year", m.prior));
    col().key("expenses/monthly/readout").w_full().gap(4.0).px(12.0).py(8.0)
        .radius(8.0).fill(theme::tint(k)).child(head).child(values)
}
