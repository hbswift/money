//! Expenses › Trends (issue #37): explore monthly spending trends for a category or payee
//! with a rolling average over complete months, incomplete-month and record-gap marks, bill
//! count and typical bill amount, month selection with exact bills, and payee/category breakdown.

use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::{Kit, SegmentedControl, Select, SelectAppearance, SelectOption};

use super::summary::day;
use super::trend_actions::{
    TrendOrigin, parse_subject_option_id, resolve_subject, subject_option_id,
};
use super::trend_breakdown::breakdown_section;
use super::trend_chart::monthly_section;
use super::trend_detail::month_detail_card;
use crate::app::App;
use crate::instant::PickNow;
use crate::model::book::plural;
use crate::model::expenses::Scope;
use crate::model::periods::range_words;
use crate::model::spending::BillSelection;
use crate::model::spending_change::{PercentChange, format_unsigned_percent};
use crate::model::spending_trend::{SpendingTrend, TrendCatalog, TrendMode};
use crate::ui::{EmptyState, Screen, TopBar, buttons, headline_label, icons, page, page_gapped, theme};

pub use super::trend_actions::State;

/// Renders the Expenses › Trends screen.
pub fn view(
    s: &App,
    cx: &mut Cx<App>,
    k: &Kit,
    layer: &mut Vec<El>,
    add: El,
    view_row: impl FnOnce(Option<El>) -> El,
) -> Screen {
    let ui = &s.expenses;
    let choice = ui.choice(s.today);
    super::period::dates_dialog(s, k, layer);
    let layout = crate::ui::Layout::new(s, cx);

    let manage = buttons::secondary("Categories")
        .icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_categories())
        .build(k)
        .key("expenses/manage-categories");
    let mut header = TopBar::new("Expenses");
    let scope = (!s.data.bills.is_empty()).then(|| super::scope_switch(s, k));
    if !s.data.bills.is_empty() {
        header = header.context(super::period::picker(s, k, layer));
    }
    let header = header.action(manage).action(add).fixed_row(view_row(scope));

    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Enter a date, category and amount, or import bills from a CSV file.",
        )
        .icon(&icons::EXPENSES)
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| {
            s.open_csv_import(false);
        })
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| {
            s.open_add_bill_focused(tx);
        })
        .build(k);
        return header.over(page(k, layout, "expenses", vec![empty]));
    }

    let sel = BillSelection::new(ui.scope, ui.tags.clone());
    let catalog = ui.caches.trend_catalog.get_or_compute(
        (s.data_revision, s.today, choice, ui.scope, ui.tags.clone()),
        || s.data.trend_catalog(choice, s.today, &sel),
    );
    let w = &catalog.window;
    let page_w = layout.width;
    let compact = page_w < 682.0;

    let mut sections: Vec<El> = Vec::new();
    if let Some(ret) = ui.trends.return_to.as_ref() {
        let dest = match ret.origin {
            TrendOrigin::WhatChanged => "What changed?",
            TrendOrigin::Spending => "Spending",
        };
        let _looking = crate::ui::edits::looking();
        sections.push(
            row()
                .w_full()
                .child(
                    buttons::back(k, dest, crate::instant::switching(App::return_from_trend))
                        .ml(buttons::BACK_EDGE)
                        .key("expenses/trends/back"),
                ),
        );
    }
    if let Some(st) = s.expenses.status.as_ref().filter(|st| !st.skipped) {
        sections.push(super::recurring::status_line(k, st));
    }
    sections.extend(super::period::outside_line(s, k));

    let resolved = resolve_subject(&catalog, &ui.trends);
    let trend_opt = resolved.as_ref().map(|subject| {
        ui.caches.trend.get_or_compute(
            (s.data_revision, s.today, choice, ui.scope, ui.tags.clone(), subject.clone()),
            || s.data.spending_trend(choice, s.today, &sel, subject.clone()),
        )
    });

    if !w.choice.is_calendar()
        && let Some(trend) = trend_opt.as_ref()
    {
        sections.push(super::period::date_line_for(
            s,
            k,
            layer,
            w,
            compact,
            trend.has_prior,
            trend.full_total,
            trend.current_total,
            trend.prior_total,
            trend.first_tagged_bill,
        ));
    }
    if let Some(menu) = super::tags::menu(s, k, layer, w) {
        let noun = if ui.scope == Scope::Utilities { "utility bill" } else { "bill" };
        let within = w.in_words();
        let filter_note = if ui.tags.is_active() {
            format!("{} of {} {within}", catalog.full_count, super::plural(catalog.scope_full_count, noun))
        } else {
            String::new()
        };
        let mut bar = row().key("expenses/trends/filters").w_full().gap(8.0).items_center().child(menu);
        if !filter_note.is_empty() {
            bar = bar.child(text(filter_note).font(k.ty.ui).color(k.c.text_muted).shrink().wrap());
        }
        sections.push(bar);
    }

    let Some(trend) = trend_opt else {
        sections.push(empty_period_state(s, k, w));
        return header.over(page_gapped(k, layout, "expenses", 16.0, sections));
    };
    let selected_idx = trend.resolve_month(ui.trends.selected_month);

    sections.push(subject_bar(s, k, layer, &catalog, &trend));
    sections.push(headline_strip(s, k, &trend, layout));

    let reveal_detail = !layout.wide();
    if layout.wide() {
        let gap = layout.gap();
        let left_w = ((page_w - gap) * 0.60).round();
        let right_w = (page_w - gap - left_w).max(320.0);
        let chart = monthly_section(s, k, &trend, selected_idx, false, left_w, layout.size(200.0, 290.0));
        let left = col()
            .key("expenses/trends/left")
            .w_full()
            .min_w(0.0)
            .gap(gap)
            .child(chart)
            .children(breakdown_section(s, k, &trend, choice, left_w, layout));
        let right = selected_idx.map(|i| month_detail_card(s, k, &trend, i, choice, right_w));
        sections.push(layout.columns(left, left_w, right.unwrap_or_else(col)));
        return header.over(layout.page(k, "expenses", gap, sections));
    }

    let chart_h = if compact { 170.0 } else { 200.0 };
    sections.push(monthly_section(s, k, &trend, selected_idx, reveal_detail, page_w, chart_h));
    if let Some(i) = selected_idx {
        sections.push(month_detail_card(s, k, &trend, i, choice, page_w));
    }
    if let Some(bd) = breakdown_section(s, k, &trend, choice, page_w, layout) {
        sections.push(bd);
    }

    let page_gap = if compact || !w.choice.is_calendar() { 16.0 } else { theme::SECTION_GAP };
    header.over(page_gapped(k, layout, "expenses", page_gap, sections))
}

/// Mode switch (`By category | By payee`) paired cleanly beside the category/payee picker.
fn subject_bar(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    catalog: &TrendCatalog,
    trend: &SpendingTrend,
) -> El {
    let ui = &s.expenses.trends;
    let mode_labels = ["By category", "By payee"];
    let mode_idx = usize::from(ui.mode == TrendMode::Payee);
    let _looking = crate::ui::edits::looking();
    let mode_switch = SegmentedControl::new(&mode_labels, Some(mode_idx))
        .label("Trend grouping")
        .width(Some(theme::segments_width(k, &mode_labels)))
        .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| {
            s.set_trend_mode(if i == 1 { TrendMode::Payee } else { TrendMode::Category }, tx);
        })
        .build(&theme::segments(k))
        .key("expenses/trends/mode");

    let opts = catalog.options(ui.mode);
    let select_opts: Vec<SelectOption> = opts
        .iter()
        .map(|o| SelectOption::new(subject_option_id(&o.subject), o.label.clone()))
        .collect();
    let current_id = subject_option_id(&trend.subject);
    let reveal_id = current_id.clone();
    let picker_label = match ui.mode {
        TrendMode::Category => "Category",
        TrendMode::Payee => "Payee",
    };
    let picker = Select::options("expenses/trends/subject", &select_opts)
        .appearance(SelectAppearance::Field)
        .label(picker_label)
        .width(240.0)
        .current(Some(&current_id))
        .open_state(&ui.subject_menu, |s: &mut App| &mut s.expenses.trends.subject_menu)
        .on_toggle_tx(move |s: &mut App, tx: &mut Tx| {
            if s.expenses.trends.subject_menu.is_open() {
                tx.scroll_center_in_instant(
                    "expenses/trends/subject-content",
                    format!("expenses/trends/subject-option-{reveal_id}"),
                );
            }
        })
        .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
            if let Some(subj) = parse_subject_option_id(id) {
                s.select_trend_subject(subj, false, tx);
            }
        })
        .build(k, layer);

    row()
        .key("expenses/trends/controls")
        .w_full()
        .gap(12.0)
        .items_center()
        .flex_wrap()
        .child(picker)
        .child(el().grow(1.0))
        .child(mode_switch)
}

/// Three-column headline strip: Total spent (with matched comparison), Bills, and Average bill.
fn headline_strip(s: &App, k: &Kit, trend: &SpendingTrend, layout: crate::ui::Layout) -> El {
    let width = layout.width;
    let sym = s.money_fmt();
    let compact = width < 785.0;
    let padding = if compact { 12.0 } else { 24.0 };
    let weights = if compact { [1.0, 1.0, 1.0] } else { [1.28, 0.82, 1.0] };
    let col_unit = (width - 2.0 * (2.0 * padding + 1.0)) / weights.iter().sum::<f32>();
    let fig_size = if compact { 28.0 } else { layout.size(40.0, 52.0) };
    let fig_h = if compact { 36.0 } else { layout.size(48.0, 64.0) };

    let total_title = match trend.window.year() {
        Some(_) if trend.window.to_date && !trend.has_future_bills => format!("{} through {}", trend.label, day(s.today)),
        Some(y) => format!("{} in {y}", trend.label),
        None => format!("{} \u{b7} {}", trend.label, trend.window.choice.label()),
    };

    let total_fig = headline_label(
        k,
        Some(trend.full_total),
        &trend.full_total.format(sym),
        &trend.full_total.format_compact(sym),
        col_unit * weights[0],
        fig_size,
    );
    let total_fig = if !sym.is_hidden() && trend.full_total.is_negative() { total_fig.color(crate::ui::loss(k)) } else { total_fig };
    let total_under = delta_caption(k, trend, sym);

    let bills_str = crate::model::group_thousands(trend.full_bills as u64);
    let bills_fig = headline_label(k, None, &bills_str, &bills_str, col_unit * weights[1], fig_size);
    let bills_caption = bills_subline(trend, sym.is_hidden());

    let (avg_exact, avg_fig) = match trend.average_bill {
        Some(avg) => {
            let e = headline_label(k, Some(avg), &avg.format(sym), &avg.format_compact(sym), col_unit * weights[2], fig_size);
            (avg.format(sym), if !sym.is_hidden() && avg.is_negative() { e.color(crate::ui::loss(k)) } else { e })
        }
        None => (
            "No bills".to_owned(),
            text("\u{2014}").font(theme::display(fig_size)).color(k.c.text_muted),
        ),
    };
    let avg_caption = typical_subline(trend, sym);

    let stat = |key: &str, title: String, fig: El, under: El, spoken: String, weight: f32| {
        col()
            .key(key.to_owned())
            .label(spoken)
            .grow(weight)
            .w(0.0)
            .min_w(0.0)
            .gap(4.0)
            .child(text(title.clone()).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate().help_when_truncated(title))
            .child(row().w_full().h(fig_h).items_center().child(fig))
            .child(under)
    };
    let rule = || el().w(1.0).mx(padding).fill(k.c.border_weak).a11y_hidden();

    row()
        .key("expenses/trends/figures")
        .w_full()
        .items_stretch()
        .child(stat(
            "expenses/trends/total",
            total_title.clone(),
            total_fig,
            total_under,
            format!("{total_title}: {}", trend.full_total.format(sym)),
            weights[0],
        ))
        .child(rule())
        .child(stat(
            "expenses/trends/bills-count",
            "Bills".into(),
            bills_fig,
            text(bills_caption.clone()).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0),
            format!("Bills: {}, {bills_caption}", trend.full_bills),
            weights[1],
        ))
        .child(rule())
        .child(stat(
            "expenses/trends/typical",
            "Average bill".into(),
            avg_fig,
            text(avg_caption.clone()).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0),
            format!("Average bill: {avg_exact}, {avg_caption}"),
            weights[2],
        ))
}

fn delta_caption(k: &Kit, trend: &SpendingTrend, sym: crate::model::MoneyFmt<'_>) -> El {
    let muted = |s: String| text(s).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    if !trend.has_prior {
        return muted("No earlier period to compare".into());
    }
    let prior_span = trend.window.last.map(range_words).unwrap_or_default();
    if sym.is_hidden() {
        return row()
            .w_full()
            .gap(4.0)
            .items_center()
            .flex_wrap()
            .child(text(crate::model::MASK).font(theme::tabular(k.ty.small_medium)).color(k.c.text_muted).single_line())
            .child(muted(format!("vs. {prior_span}")));
    }
    let ink = if trend.diff.is_positive() {
        crate::ui::loss(k)
    } else if trend.diff.is_negative() {
        crate::ui::gain(k)
    } else {
        k.c.text_muted
    };
    let arrow = if trend.diff.is_positive() { "\u{2197} " } else if trend.diff.is_negative() { "\u{2198} " } else { "" };
    let delta_text = match trend.percent {
        PercentChange::Finite(_) if trend.diff.is_zero() => "No change".to_owned(),
        PercentChange::Unchanged => "No change".to_owned(),
        PercentChange::Finite(r) => format!("{arrow}{} ({})", trend.diff.abs().format(sym), format_unsigned_percent(r)),
        other => format!("{arrow}{} \u{b7} {}", trend.diff.abs().format(sym), other.short_label(trend.diff)),
    };
    row()
        .w_full()
        .gap(4.0)
        .items_center()
        .flex_wrap()
        .child(text(delta_text).font(theme::tabular(k.ty.small_medium)).color(ink).single_line())
        .child(muted(format!("vs. {prior_span}")))
}

fn bills_subline(trend: &SpendingTrend, hidden: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    let matched_same = trend.current_bills == trend.full_bills && trend.current_total == trend.full_total;
    if trend.has_prior {
        let prior_lbl = match trend.window.year() {
            Some(y) => (y - 1).to_string(),
            None => "prior period".to_owned(),
        };
        if matched_same {
            if trend.prior_bills == 0 {
                parts.push(format!("None in {prior_lbl}"));
            } else {
                let d = trend.current_bills as isize - trend.prior_bills as isize;
                if d == 0 {
                    parts.push(format!("Same as {prior_lbl} ({})", trend.prior_bills));
                } else if d > 0 {
                    parts.push(format!("{d} more than {prior_lbl} ({})", trend.prior_bills));
                } else {
                    parts.push(format!("{} fewer than {prior_lbl} ({})", -d, trend.prior_bills));
                }
            }
        } else {
            parts.push(format!("{} in matched dates vs. {} prior", trend.current_bills, trend.prior_bills));
        }
    } else {
        let active_months = trend.months.iter().filter(|m| m.bill_count > 0).count();
        parts.push(format!("Across {}", plural(active_months, "month")));
    }
    if !hidden && trend.full_refunds > 0 {
        parts.push(format!("includes {}", plural(trend.full_refunds, "refund")));
    }
    parts.join(" \u{b7} ")
}

fn typical_subline(trend: &SpendingTrend, sym: crate::model::MoneyFmt<'_>) -> String {
    if trend.full_bills == 0 {
        return "No bills in this period".to_owned();
    }
    let mut parts: Vec<String> = Vec::new();
    let matched_same = trend.current_bills == trend.full_bills && trend.current_total == trend.full_total;
    if trend.has_prior
        && let Some(p_avg) = trend.prior_average_bill
    {
        let prior_lbl = match trend.window.year() {
            Some(y) => format!("in {}", y - 1),
            None => "prior".to_owned(),
        };
        if matched_same {
            parts.push(format!("vs. {} {prior_lbl}", p_avg.format(sym)));
        } else if let Some(c_avg) = trend.current_average_bill {
            parts.push(format!("Matched {} vs. {}", c_avg.format(sym), p_avg.format(sym)));
        }
    }
    if trend.full_bills >= 3
        && let Some(med) = trend.median_bill
    {
        let word = if parts.is_empty() { "Median" } else { "median" };
        parts.push(format!("{word} {}", med.format(sym)));
    } else if parts.is_empty() {
        parts.push(if trend.full_bills == 1 { "Single bill".to_owned() } else { "2 bills".to_owned() });
    }
    parts.join(" \u{b7} ")
}

fn empty_period_state(s: &App, k: &Kit, w: &crate::model::spending::Window) -> El {
    let ui = &s.expenses;
    if ui.tags.is_active() {
        if ui.scope == Scope::Utilities {
            let within = w.in_words();
            let mut message = match w.year() {
                Some(year) => format!("No utility bill dated {year} is tagged {}.", ui.tags.words()),
                None => format!("No utility bill {within} is tagged {}.", ui.tags.words()),
            };
            if let Some(tag) = ui.tags.single() {
                let all = s.data.tag_total(tag, Scope::Utilities);
                if all.bills > 0 {
                    message = format!(
                        "{message} Across all years it has {} \u{b7} {}.",
                        super::plural(all.bills, "utility bill"),
                        all.total.format_whole(s.money_fmt()),
                    );
                }
            }
            let _looking = crate::ui::edits::looking();
            return EmptyState::new(format!("Nothing tagged {within}"), message)
                .icon(&icons::EXPENSES)
                .action(
                    "expenses/tags-empty-clear",
                    "Show all bills",
                    crate::instant::switching(|s: &mut App, _: &mut Tx| s.clear_tag_filter()),
                )
                .build(k)
                .key("expenses/tags-empty");
        }
        return super::tags::nothing_tagged(s, k, w);
    }
    if !w.choice.is_calendar() {
        if ui.scope == Scope::Utilities {
            let tail = if s.read_only() {
                "Switch to All spending or choose another period."
            } else {
                "Switch to All spending, choose another period, or log a bill."
            };
            return EmptyState::new(
                "No utility bills for these dates",
                format!("{} has no utility bills {}. {tail}", s.book_name(), w.in_words()),
            )
            .icon(&icons::CALENDAR)
            .before_action("expenses/period-empty-choose", "Choose dates", |s: &mut App, _: &mut Tx| {
                s.open_choose_dates();
            })
            .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| {
                s.open_csv_import(false);
            })
            .action_icon(&icons::PLUS)
            .action("expenses/period-empty-add", "Add bill", |s: &mut App, tx: &mut Tx| {
                s.open_add_bill_focused(tx);
            })
            .build(k)
            .key("expenses/period-empty");
        }
        return super::period::no_bills(s, k, w);
    }
    super::period::no_bills_in_year(s, k, w.year().unwrap_or(s.today.year()))
}

#[cfg(test)]
#[path = "trend_tests.rs"]
mod tests;
