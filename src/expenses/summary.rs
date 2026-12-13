//! The year's figures: headline cards, the monthly chart, year over year by category, and the
//! month-by-category grid. All numbers come from `model::expenses`.

use rune::{El, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::expenses::{Comparison, Figure, Period, Scope};
use crate::model::{CategoryId, Data, Date, month_short};
use crate::model::Money;
use crate::ui::month_bars::{Month, MonthBars, legend_item};
use crate::ui::theme;
use crate::ui::{ChangeText, MoneyText, headline};

/// A category's name, marked when archived or unknown.
pub fn category_label(d: &Data, id: CategoryId) -> String {
    match d.category(id) {
        Some(c) if c.archived => format!("{} (archived)", c.name),
        Some(c) => c.name.clone(),
        None => "Unknown category".to_owned(),
    }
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

/// The totals include every bill in the selected year. A future bill
/// must not be presented as spending "through today".
pub fn strip(s: &App, d: &Data, k: &Kit, year: i32, width: f32) -> El {
    let sym = s.symbol();
    let scope = s.expenses.scope;
    let cmp = d.comparison(year, s.today);
    let compact = width < 785.0;
    let caption = |words: String| text(words).font(theme::body(12.5, 450.0, 18.0)).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    let compared = |fig: Figure, scope: Scope| -> El {
        if !d.has_bills(Period::year(year), scope) { return caption("Nothing logged yet".into()); }
        match fig.change() {
            Some((change, ratio)) => row().w_full().gap(if compact { 2.0 } else { 6.0 }).items_center().flex_wrap()
                .child(ChangeText::new(change, ratio, sym).style(theme::body(12.5, 535.0, 18.0)).good_when_down().build(k))
                .child(caption(versus(&cmp))),
            None => caption(nothing_before(&cmp)),
        }
    };
    let padding = if compact { 14.0 } else { 34.0 };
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
        let size = match (major, compact) { (true, false) => 38.0, (false, false) => 32.0, (_, true) => 28.0 };
        let weight = weights[index];
        let amount = headline(k, value, sym, column * weight - 3.0, size);
        col().key(key.to_owned()).label(format!("{label}: {}", value.format(sym)))
            .grow(weight).w(0.0).min_w(0.0).gap(3.0)
            .child(text(title.to_owned()).font(theme::body(13.5, 500.0, 19.0)).color(k.c.text_muted).single_line().truncate())
            .child(row().w_full().h(if compact { 36.0 } else { 44.0 }).items_center()
                .child(if value.is_negative() { amount.color(crate::ui::loss(k)) } else { amount }))
            .child(under)
    };
    let rule = || rune::el().w(1.0).h(85.0).mx(padding).fill(k.c.border_weak).a11y_hidden();
    let (average, months) = d.monthly_average(year, s.today, scope);
    let over = crate::model::book::plural(months as usize, "month");
    let mut strip = row().key("expenses/figures").w_full().items_start().mb(10.0);
    let util = d.figure(year, s.today, Scope::Utilities);
    match scope {
        Scope::All => {
            let total = d.figure(year, s.today, Scope::All);
            let title = if cmp.to_date && !d.bills_in(Period::year(year), scope).any(|b| b.date > s.today) {
                format!("Spent through {}", day(s.today))
            } else {
                format!("Spent in {year}")
            };
            strip = strip
                .child(stat("expenses/total", &title, &format!("Spent in {year}"), total.total, compared(total, Scope::All), 0))
                .child(rule())
                .child(stat("expenses/utilities", "Utilities", "Of which utilities", util.total, compared(util, Scope::Utilities), 1))
                .child(rule());
            if let Some(tag) = s.expenses.tags.single() {
                let all = s.data.tag_total(tag, Scope::All);
                let under = caption(format!("{} tagged {tag}", crate::model::book::plural(all.bills, "bill")));
                strip.child(stat("expenses/tag-total", "All years", &format!("“{tag}” in all years"), all.total, under, 2))
            } else {
                let (util_avg, _) = d.monthly_average(year, s.today, Scope::Utilities);
                let under = caption(format!("Including {} for utilities", util_avg.format_whole(sym))).help(format!("Average over {over}"));
                strip.child(stat("expenses/average", "Monthly average", "Average per month", average, under, 2))
            }
        }
        Scope::Utilities => {
            let title = format!("Utilities in {year}");
            strip.child(stat("expenses/utilities", &title, &title, util.total, compared(util, scope), 0)).child(rule())
                .child(stat("expenses/average", "Utilities per month", "Utilities per month", average, caption(format!("Over {over}")), 1))
        }
    }
}

/// Bars for January to December with last year's monthly totals as ticks.
pub fn monthly(s: &App, d: &Data, k: &Kit, year: i32) -> El {
    let scope = s.expenses.scope;
    let util = d.monthly_totals(year, Scope::Utilities);
    let all = d.monthly_totals(year, scope);
    let last = d.prior_months(year, scope);
    let has_last = last.iter().any(Option::is_some);
    let ink = theme::pair(k, "#0b9999", "#4ac7c8");
    let other = theme::pair(k, "#a6caff", "#435f85");
    let months: Vec<Month> = (0..12).map(|i| {
        Month { low: util[i], high: all[i] - util[i], last_year: last[i] }
    }).collect();
    let what = if scope == Scope::Utilities { "Utilities" } else { "Spending" };
    let tip = s.expenses.hover.and_then(|i| months.get(i).map(|m| readout(s, d, k, year, i, m)));
    let chart = MonthBars::new("expenses/monthly", s.symbol())
        .label(format!("{what} by month, {year}"))
        .months(months).names("Utilities", "Other spending")
        .colors(ink, other)
        .height(191.0)
        .hovered(s.expenses.hover)
        .readout(tip)
        .on_hover(|s: &mut App, i| s.expenses.hover = i)
        .build(k);
    let mut legend = row().gap(13.0).items_center().flex_wrap().child(legend_item(k, ink, "Utilities", false));
    if scope == Scope::All { legend = legend.child(legend_item(k, other, "Other spending", false)); }
    if has_last { legend = legend.child(legend_item(k, theme::secondary(k), &(year - 1).to_string(), true)); }
    let head = row().w_full().min_h(25.0).gap(8.0).flex_wrap().items_center()
        .child(text("By month").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(legend);
    col().key("expenses/by-month").min_w(0.0).gap(15.0).child(head).child(chart)
}

fn readout(s: &App, d: &Data, k: &Kit, year: i32, i: usize, month: &Month) -> El {
    let sym = s.symbol();
    let m = i as u32 + 1;
    let name = Date::new(year, m, 1).map_or_else(|| month_short(m), |date| date.month_long());
    let largest = d.bills_in(Period::year(year), s.expenses.scope).filter(|b| b.date.month() == m).max_by_key(|b| b.amount);
    let total = month.low + month.high;
    let extra = (rune::text::measure(sym, &[], k.ty.ui_medium, None).0 - 10.0).max(0.0).ceil();
    let mut tip = col().key("expenses/monthly/readout").w(188.0 + extra).padding(13.0).gap(6.0)
        .fill(theme::card_fill(k)).radius(14.0).border(1.0, k.c.border_base)
        .shadow(4.0, 17.0, k.c.black.alpha(0.12))
        .child(row().w_full().items_center().gap(6.0)
            .child(text(format!("{name} {year}")).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().truncate().single_line())
            .child(MoneyText::new(total, sym).whole().compact_if_huge().style(k.ty.ui_medium).build(k)));
    if let Some(last) = month.last_year && largest.is_some() {
        let diff = total - last;
        let (way, ink) = if diff.is_positive() { ("more", crate::ui::loss(k)) } else { ("less", crate::ui::gain(k)) };
        let change = if diff.is_zero() {
            text(format!("Same as {name} {}", year - 1)).font(k.ty.small).color(k.c.text_muted)
        } else {
            let amount = if diff.abs().cents() < 50 { diff.abs().format(sym) } else { diff.abs().format_whole(sym) };
            row().w_full().items_center().gap(3.0).flex_wrap()
                .child(text(format!("{amount} {way}")).font(k.ty.small_medium).color(ink))
                .child(text(format!("than {name} {}", year - 1)).font(k.ty.small).color(k.c.text_muted))
        };
        tip = tip.child(change);
    }
    if let Some(b) = largest {
        let payee = if b.payee.is_empty() { category_label(d, b.category) } else { b.payee.clone() };
        tip = tip.child(rune::el().w_full().h(1.0).my(2.0).fill(k.c.border_weak))
            .child(text("Largest bill").font(k.ty.small).color(k.c.text_muted))
            .child(row().w_full().gap(6.0)
                .child(text(payee).font(k.ty.small_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0).grow(1.0))
                .child(MoneyText::new(b.amount, sym).whole().compact_if_huge().style(k.ty.small_medium).build(k)));
    } else {
        tip = tip.child(text("No bills logged").font(k.ty.small).color(k.c.text_muted));
    }
    tip
}
