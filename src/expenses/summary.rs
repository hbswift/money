//! The year's figures: headline cards, the monthly chart, year over year by category, and the
//! month-by-category grid. All numbers come from `model::expenses`.

use rune::{El, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::expenses::{Comparison, Figure, Period, Scope};
use crate::model::{CategoryId, Data, Date, month_short};
use crate::model::Money;
use crate::ui::month_bars::{Month, MonthBars, legend_item};
use crate::ui::theme::{CARD_LABEL, TILE_FIGURE, book_ink};
use crate::ui::{ChangeText, MoneyText, card, section};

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
        (None, true) => format!("vs {last} to {}", day(cmp.last.to)),
        (None, false) => format!("vs {last}"),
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

/// One column of the stat strip: a label, the figure, and a line under it.
fn stat(k: &Kit, key: &str, (label, said): (String, String), figure: El, under: El) -> El {
    col()
        .key(key.to_owned())
        .label(said)
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(2.0)
        .px(24.0)
        .child(text(label).font(CARD_LABEL).color(k.c.text_muted).single_line().truncate())
        .child(figure)
        .child(under)
}

/// The stat strip: total spent and utilities (or utilities alone), each against last year,
/// and the average per month.
pub fn strip(s: &App, d: &Data, k: &Kit, year: i32) -> El {
    let sym = s.symbol();
    let cmp = d.comparison(year, s.today);
    let caption = |words: String| text(words).font(k.ty.ui).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    let compared = |fig: Figure, scope: Scope| -> El {
        // An empty year isn't a 100% saving: no comparison until something is logged.
        if !d.has_bills(Period::year(year), scope) {
            return caption("Nothing logged yet".into());
        }
        match fig.change() {
            Some((change, ratio)) => row()
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .min_w(0.0)
                .child(ChangeText::new(change, ratio, sym).good_when_down().build(k))
                .child(caption(versus(&cmp))),
            None => caption(nothing_before(&cmp)),
        }
    };
    let figure = |m| MoneyText::new(m, sym).whole().compact_if_huge().style(TILE_FIGURE).align_start().build(k).shrink().truncate();
    let named = |label: String, m: Money| {
        let said = format!("{label}: {}", m.format(sym));
        (label, said)
    };
    let rule = || rune::el().w(1.0).h(64.0).fill(k.c.border_weak).a11y_hidden();
    let (average, months) = d.monthly_average(year, s.today, s.expenses.scope);
    let over = if months == 1 { "Over 1 month".to_owned() } else { format!("Over {months} months") };
    let mut strip = row().key("expenses/figures").w_full().py(16.0).items_center();
    match s.expenses.scope {
        Scope::All => {
            let total = d.figure(year, s.today, Scope::All);
            let util = d.figure(year, s.today, Scope::Utilities);
            let (util_avg, _) = d.monthly_average(year, s.today, Scope::Utilities);
            strip = strip
                .child(stat(k, "expenses/total", named(format!("Spent in {year}"), total.total), figure(total.total), compared(total, Scope::All)))
                .child(rule())
                .child(stat(k, "expenses/utilities", named("Of which utilities".into(), util.total), figure(util.total), compared(util, Scope::Utilities)))
                .child(rule());
            // One tag chosen: what it comes to across every year, the figure for a trip or a
            // project. Otherwise the average per month.
            strip = match s.expenses.tags.single() {
                Some(tag) => {
                    let all = s.data.tag_total(tag, Scope::All);
                    let under = caption(format!("{} tagged {tag}", crate::model::book::plural(all.bills, "bill")));
                    let said = format!("\u{201c}{tag}\u{201d} in all years: {}", all.total.format(sym));
                    strip.child(stat(k, "expenses/tag-total", ("All years".to_owned(), said), figure(all.total), under))
                }
                None => {
                    let under = caption(format!("{over} \u{b7} utilities {}", util_avg.format_whole(sym)));
                    strip.child(stat(k, "expenses/average", named("Average per month".into(), average), figure(average), under))
                }
            };
        }
        Scope::Utilities => {
            let util = d.figure(year, s.today, Scope::Utilities);
            strip = strip
                .child(stat(k, "expenses/utilities", named(format!("Utilities in {year}"), util.total), figure(util.total), compared(util, Scope::Utilities)))
                .child(rule())
                .child(stat(k, "expenses/average", named("Utilities per month".into(), average), figure(average), caption(over)));
        }
    }
    card(k).child(strip)
}

/// Bars for January to December: utilities inside each month, last year's month as a tick.
pub fn monthly(s: &App, d: &Data, k: &Kit, year: i32) -> El {
    let scope = s.expenses.scope;
    let util = d.monthly_totals(year, Scope::Utilities);
    let all = d.monthly_totals(year, scope);
    let last = d.monthly_totals(year - 1, scope);
    let has_last = d.has_bills(Period::year(year - 1), scope);
    let ink = book_ink(k, s.book_color());
    let months: Vec<Month> = (0..12)
        .map(|i| {
            let low = util[i];
            let high = if scope == Scope::Utilities { Money::ZERO } else { all[i] - util[i] };
            Month { low, high, last_year: has_last.then_some(last[i]) }
        })
        .collect();
    let what = if scope == Scope::Utilities { "Utilities" } else { "Spending" };
    let chart = MonthBars::new("expenses/monthly", s.symbol())
        .label(format!("{what} by month, {year}"))
        .months(months)
        .colors(ink, ink.alpha(0.38))
        .height(222.0)
        .hovered(s.expenses.hover)
        .on_hover(|s: &mut App, i| s.expenses.hover = i)
        .build(k);
    let mut legend = row().gap(16.0).items_center().flex_wrap().child(legend_item(k, ink, "Utilities", false));
    if scope == Scope::All {
        legend = legend.child(legend_item(k, ink.alpha(0.38), "Everything else", false));
    }
    if has_last {
        legend = legend.child(legend_item(k, k.c.text_base, &(year - 1).to_string(), true));
    }
    let trailing = match s.expenses.hover.and_then(|i| all.get(i).map(|m| (i, *m))) {
        Some((i, m)) => row()
            .gap(6.0)
            .items_center()
            .child(text(format!("{} {year}", month_short(i as u32 + 1))).font(k.ty.ui).color(k.c.text_muted))
            .child(MoneyText::new(m, s.symbol()).style(k.ty.ui_medium).build(k)),
        None => legend,
    };
    section(k, "expenses/by-month", "By month", Some(trailing), chart)
}
