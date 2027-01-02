//! Monthly spending chart, live readout, legend, and honest summary caption for
//! Expenses › Trends (issue #37). Reuses `ui::month_bars::MonthBars`.

use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

use super::summary::{day, small};
use crate::app::App;
use crate::model::book::plural;
use crate::model::expenses::Period;
use crate::model::periods::range_words;
use crate::model::spending_trend::{IncompleteKind, MonthStatus, SpendingTrend, TrendMonth};
use crate::model::{Date, Money};
use crate::ui::month_bars::{BarKind, Month, MonthBars, legend_gap, legend_incomplete, legend_item, legend_line};
use crate::ui::{MoneyText, theme};

fn bar_kind(status: MonthStatus) -> BarKind {
    match status {
        MonthStatus::Complete => BarKind::Normal,
        MonthStatus::Incomplete(_) => BarKind::Incomplete,
        MonthStatus::RecordGap => BarKind::RecordGap,
        MonthStatus::BeforeRecords => BarKind::BeforeRecords,
    }
}

/// Compact bar value label above the selected bar (e.g. `$936`, `$0.25`, `−$120`, `CHF771K`).
pub(super) fn bar_label(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if m.abs() >= Money::from_units(100_000) {
        return m.format_compact(sym);
    }
    let t = MoneyText::new(m, sym).compact_if_huge();
    if small(m) { t.shown() } else { t.whole().shown() }
}

/// Short human label for one month bucket: `October 2026` or `Nov 1 – 20, 2026`.
pub(super) fn month_heading(m: &TrendMonth, today: Date) -> String {
    match m.status {
        MonthStatus::Incomplete(IncompleteKind::InProgress) => {
            if m.has_future_bills {
                format!("{} {} (in progress)", m.from.month_long(), m.year)
            } else {
                let to = m.to.min(today);
                if m.from.day() == 1 {
                    format!("{} {} (through {})", m.from.month_long(), m.year, day(to))
                } else {
                    format!("{} (in progress)", range_words(Period { from: m.from, to }))
                }
            }
        }
        MonthStatus::Incomplete(IncompleteKind::PartialRange) => {
            format!("{} (partial month)", range_words(Period { from: m.from, to: m.to }))
        }
        MonthStatus::Incomplete(IncompleteKind::Future) => {
            format!("{} {} (future)", m.from.month_long(), m.year)
        }
        MonthStatus::Complete | MonthStatus::RecordGap | MonthStatus::BeforeRecords => {
            format!("{} {}", m.from.month_long(), m.year)
        }
    }
}

/// Short status phrase for readouts and badges.
pub(super) fn status_words(m: &TrendMonth, today: Date) -> Option<String> {
    match m.status {
        MonthStatus::Complete => None,
        MonthStatus::Incomplete(IncompleteKind::InProgress) => {
            if m.has_future_bills {
                Some("Incomplete \u{b7} includes future-dated bills".to_owned())
            } else {
                Some(format!("Incomplete \u{b7} through {}", day(m.to.min(today))))
            }
        }
        MonthStatus::Incomplete(IncompleteKind::PartialRange) => Some(format!("Incomplete \u{b7} {}", range_words(Period { from: m.from, to: m.to }))),
        MonthStatus::Incomplete(IncompleteKind::Future) => Some("Incomplete \u{b7} future month".to_owned()),
        MonthStatus::RecordGap => Some("Gap in records \u{b7} no bills logged in book".to_owned()),
        MonthStatus::BeforeRecords => Some("Before records began".to_owned()),
    }
}

/// True when an in-progress month (without future bills) is shown against a longer prior-year span
/// (e.g., Month › November 2026 comparing Nov 1–20 against all of Nov 1–30, 2025).
pub(super) fn prior_covers_more(m: &TrendMonth, today: Date) -> bool {
    m.status == MonthStatus::Incomplete(IncompleteKind::InProgress)
        && !m.has_future_bills
        && m.prior_span.is_some_and(|p| p.to.day() > today.day())
}

/// True when showing a signed `(m.total - prior)` delta would be misleading (missing records,
/// future month, future-dated bills in an in-progress month, or unequal to-date vs. full-month span).
pub(super) fn suppress_prior_diff(m: &TrendMonth, today: Date) -> bool {
    matches!(
        m.status,
        MonthStatus::BeforeRecords | MonthStatus::RecordGap | MonthStatus::Incomplete(IncompleteKind::Future)
    ) || m.has_future_bills
        || prior_covers_more(m, today)
}

/// Names the prior-year comparison, stating exact dates when clipped or differing from the current span.
pub(super) fn prior_label(m: &TrendMonth, today: Date) -> String {
    if let Some(p) = m.prior_span
        && (p.from > p.from.first_of_month() || p.to < p.from.last_of_month() || prior_covers_more(m, today))
    {
        return format!("prior year ({})", range_words(p));
    }
    "prior year".to_owned()
}

fn axis_label(m: &TrendMonth, base: &str) -> String {
    if base.is_empty() {
        return String::new();
    }
    match m.status {
        MonthStatus::Incomplete(_) => format!("{base}*"),
        _ => base.to_owned(),
    }
}

fn spoken_month(m: &TrendMonth, today: Date, sym: crate::model::MoneyFmt<'_>) -> String {
    let mut parts = vec![month_heading(m, today)];
    match m.status {
        MonthStatus::BeforeRecords => parts.push("before records began".to_owned()),
        MonthStatus::RecordGap => parts.push("gap in records, no bills recorded in book".to_owned()),
        _ => {
            parts.push(format!("total {}", m.total.format(sym)));
            parts.push(plural(m.bill_count, "bill"));
            if let Some(avg) = m.average_bill {
                parts.push(format!("average bill {}", avg.format(sym)));
            }
        }
    }
    if let Some(r) = m.rolling_avg {
        parts.push(format!("3-month rolling average {}", r.format(sym)));
    }
    if let Some(p) = m.prior {
        parts.push(format!("{} {}", prior_label(m, today), p.format(sym)));
    }
    parts.join(", ")
}

/// Renders the Monthly spending section: heading, legend, hover/selected readout, chart, and caption.
#[allow(clippy::too_many_arguments)]
pub(super) fn monthly_section(
    s: &App,
    k: &Kit,
    trend: &SpendingTrend,
    selected_idx: Option<usize>,
    reveal_detail: bool,
    room: f32,
    height: f32,
) -> El {
    let sym = s.money_fmt();
    let bar_ink = theme::pair(k, "#8ab8fa", "#4a6f9e");
    let avg_ink = theme::amber(k);
    let active_idx = s.expenses.trends.hover.or(s.expenses.trends.focused_month).filter(|&i| i < trend.months.len());

    let months: Vec<Month> = trend
        .months
        .iter()
        .map(|m| Month {
            low: Money::ZERO,
            high: m.total,
            last_year: m.prior,
            kind: bar_kind(m.status),
        })
        .collect();

    let ends: Vec<(Date, Date)> = trend.months.iter().map(|m| (m.from, m.to)).collect();
    let base_axis = if trend.window.choice.is_calendar() {
        trend.months.iter().map(|m| m.from.month_short().to_owned()).collect::<Vec<_>>()
    } else {
        super::period::axis_labels(&ends, (room - 48.0).max(120.0))
    };
    let axis: Vec<String> = trend
        .months
        .iter()
        .zip(&base_axis)
        .map(|(m, b)| axis_label(m, b))
        .collect();
    let spoken: Vec<String> = trend.months.iter().map(|m| spoken_month(m, s.today, sym)).collect();

    let sel_label = selected_idx.and_then(|i| {
        let m = trend.months.get(i)?;
        match m.status {
            MonthStatus::BeforeRecords | MonthStatus::RecordGap => None,
            _ => Some(bar_label(m.total, sym)),
        }
    });

    let subject_for_select = trend.subject.clone();
    let yms: Vec<(i32, u32)> = trend.months.iter().map(TrendMonth::ym).collect();

    let mut chart = MonthBars::new("expenses/trends/monthly", sym)
        .label(format!("{} monthly spending", trend.label))
        .months(months)
        .colors(bar_ink, bar_ink)
        .height(height)
        .axis(axis)
        .spoken(spoken)
        .room(room)
        .hovered(active_idx)
        .selected(selected_idx, sel_label)
        .on_hover(|s: &mut App, i| s.expenses.trends.hover = i)
        .on_focus(|s: &mut App, i| {
            s.expenses.trends.focused_month = i;
            if i.is_some() {
                s.expenses.trends.hover = None;
            }
        })
        .on_select(move |s: &mut App, i: usize, tx: &mut Tx| {
            if let Some(&ym) = yms.get(i) {
                s.select_trend_month(subject_for_select.clone(), ym, reveal_detail, tx);
            }
        });

    if trend.rolling_points > 0 {
        let overlay: Vec<Option<Money>> = trend.months.iter().map(|m| m.rolling_avg).collect();
        chart = chart.overlay_line(overlay, avg_ink);
    }

    let current_lbl = match trend.window.year() {
        Some(y) => y.to_string(),
        None => "This period".to_owned(),
    };
    let mut legend = row()
        .key("expenses/trends/legend")
        .gap(12.0)
        .items_center()
        .flex_wrap()
        .child(legend_item(k, theme::blue(k), &current_lbl, false));
    if trend.rolling_points > 0 {
        legend = legend.child(legend_line(k, avg_ink, "3-month avg"));
    }
    if trend.has_prior {
        let prior_lbl = match trend.window.year() {
            Some(y) => (y - 1).to_string(),
            None => "Prior year".to_owned(),
        };
        legend = legend.child(legend_item(k, theme::secondary(k), &prior_lbl, true));
    }
    if trend.has_incomplete {
        legend = legend.child(legend_incomplete(k, theme::blue(k), "Incomplete*"));
    }
    if trend.has_record_gaps {
        legend = legend.child(legend_gap(k, avg_ink, "Gap in records"));
    }

    let head = row()
        .w_full()
        .min_h(24.0)
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(text("Monthly spending").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(legend);

    let caption = chart_caption(trend, s.today);

    col()
        .key("expenses/trends/chart")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(head)
        .child(hover_strip(s, k, active_idx.and_then(|i| trend.months.get(i))))
        .child(chart.build(k))
        .child(
            text(caption)
                .key("expenses/trends/chart-caption")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        )
}

/// Fixed-height single-line hover/focus preview above the chart so the bars never jump when
/// scrubbing across months, and resting views never repeat the selected month card's figures.
fn hover_strip(s: &App, k: &Kit, hovered: Option<&TrendMonth>) -> El {
    let strip = row()
        .key("expenses/trends/readout")
        .w_full()
        .h(20.0)
        .items_center()
        .clip_x();
    let Some(m) = hovered else {
        return strip.child(
            text("Select a month to inspect its bills")
                .key("hint")
                .transition(rune::Transition::none())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .truncate()
                .min_w(0.0)
                .shrink(),
        );
    };

    let sym = s.money_fmt();
    let title = month_heading(m, s.today);
    let mut parts: Vec<String> = Vec::new();
    let detail_ink = match m.status {
        MonthStatus::RecordGap => {
            parts.push("Gap in records \u{b7} no bills logged in book".to_owned());
            theme::amber(k)
        }
        MonthStatus::BeforeRecords => {
            parts.push("Before records began".to_owned());
            k.c.text_muted
        }
        _ => {
            parts.push(m.total.format(sym));
            parts.push(plural(m.bill_count, "bill"));
            if let Some(r) = m.rolling_avg {
                parts.push(format!("3-month avg {}", r.format(sym)));
            }
            if let Some(p) = m.prior {
                let lbl = prior_label(m, s.today);
                if suppress_prior_diff(m, s.today) {
                    parts.push(format!("{lbl} {}", p.format(sym)));
                } else {
                    parts.push(format!("{lbl} {} ({})", p.format(sym), (m.total - p).format_signed(sym)));
                }
            }
            k.c.text_muted
        }
    };
    let details = parts.join("  \u{b7}  ");
    strip.child(
        row()
            .key(format!("{}-{}", m.from.iso(), m.to.iso()))
            .transition(rune::Transition::none())
            .mount_whole()
            .max_w_full()
            .h_full()
            .gap(8.0)
            .items_center()
            .child(text(title).font(k.ty.small_medium).color(k.c.text_base).single_line())
            .child(
                text(details)
                    .font(theme::tabular(k.ty.small))
                    .color(detail_ink)
                    .single_line()
                    .truncate()
                    .min_w(0.0)
                    .shrink(),
            ),
    )
}

fn join_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        many => format!("{}, and {}", many[..many.len() - 1].join(", "), many[many.len() - 1]),
    }
}

/// Short, honest summary below the chart explaining the 3-month average and any months without a point.
pub(super) fn chart_caption(trend: &SpendingTrend, today: Date) -> String {
    if trend.rolling_points == 0 {
        return if trend.complete_months == 0 {
            "No complete months in this period for a 3-month avg.".to_owned()
        } else {
            "3-month avg needs 3 consecutive complete months with records.".to_owned()
        };
    }

    let mut no_point: Vec<String> = Vec::new();
    if trend.has_incomplete {
        let multi_year = trend.window.full.from.year() != trend.window.full.to.year();
        let inc_names: Vec<String> = trend
            .months
            .iter()
            .filter(|m| m.status.is_incomplete())
            .map(|m| {
                let mon = if multi_year {
                    format!("{} {}", m.from.month_short(), m.year)
                } else {
                    m.from.month_short().to_owned()
                };
                match m.status {
                    MonthStatus::Incomplete(IncompleteKind::InProgress) if m.has_future_bills => {
                        format!("{mon} (in progress)")
                    }
                    MonthStatus::Incomplete(IncompleteKind::InProgress) => {
                        format!("{mon} (through {})", day(m.to.min(today)))
                    }
                    MonthStatus::Incomplete(IncompleteKind::PartialRange) => {
                        range_words(Period { from: m.from, to: m.to })
                    }
                    _ => format!("{} {} (future)", m.from.month_short(), m.year),
                }
            })
            .collect();
        no_point.push(format!("incomplete {}", join_list(&inc_names)));
    }
    if trend.has_record_gaps {
        let n = trend.months.iter().filter(|m| m.status == MonthStatus::RecordGap).count();
        no_point.push(plural(n, "gap month"));
    }
    if trend.has_before_records {
        if let Some(first) = trend.first_book_bill {
            no_point.push(format!("months before {}", first.month_year()));
        } else {
            no_point.push("months before records began".to_owned());
        }
    }

    let base = if trend.rolling_uses_earlier {
        "3-month avg uses 3 consecutive whole calendar months (including earlier records)"
    } else {
        "3-month avg uses 3 consecutive whole calendar months"
    };
    if no_point.is_empty() {
        format!("{base}.")
    } else {
        format!("{base}; no point on {}.", no_point.join(", "))
    }
}
