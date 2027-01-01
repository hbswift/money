//! Monthly spending chart, live readout, legend, and honest summary caption for
//! Expenses › Trends (issue #37). Reuses `ui::month_bars::MonthBars`.

use rune::{El, Tx, col, el, row, text};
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
fn bar_label(m: Money, sym: &str) -> String {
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
            let to = m.to.min(today);
            if m.from.day() == 1 {
                format!("{} {} (through {})", m.from.month_long(), m.year, day(to))
            } else {
                format!("{} (in progress)", range_words(Period { from: m.from, to }))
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
        MonthStatus::Incomplete(IncompleteKind::InProgress) => Some(format!("Incomplete · through {}", day(m.to.min(today)))),
        MonthStatus::Incomplete(IncompleteKind::PartialRange) => Some(format!("Incomplete · {}", range_words(Period { from: m.from, to: m.to }))),
        MonthStatus::Incomplete(IncompleteKind::Future) => Some("Incomplete · future month".to_owned()),
        MonthStatus::RecordGap => Some("Gap in records · no bills logged in book".to_owned()),
        MonthStatus::BeforeRecords => Some("Before records began".to_owned()),
    }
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

fn spoken_month(m: &TrendMonth, today: Date, sym: &str) -> String {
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
        parts.push(format!("{}-month rolling average {}", r.months, r.amount.format(sym)));
    }
    if let Some(p) = m.prior {
        parts.push(format!("prior year {}", p.format(sym)));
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
    let sym = s.symbol();
    let bar_ink = theme::pair(k, "#8ab8fa", "#4a6f9e");
    let avg_ink = theme::amber(k);
    let active_idx = s.expenses.trends.hover.or(s.expenses.trends.focused_month).filter(|&i| i < trend.months.len());
    let readout_idx = active_idx.or(selected_idx);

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

    if trend.rolling_window >= 2 {
        let overlay: Vec<Option<Money>> = trend.months.iter().map(|m| m.rolling_avg.map(|r| r.amount)).collect();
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
    if trend.rolling_window >= 2 {
        legend = legend.child(legend_line(k, avg_ink, &format!("{}-month avg", trend.rolling_window)));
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

    let caption = chart_caption(trend, s.today, sym);

    col()
        .key("expenses/trends/chart")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(head)
        .children(readout_idx.and_then(|i| trend.months.get(i)).map(|m| readout(s, k, m, trend.has_prior)))
        .child(chart.build(k))
        .child(
            text(caption)
                .key("expenses/trends/chart-caption")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        )
}

fn readout(s: &App, k: &Kit, m: &TrendMonth, has_prior: bool) -> El {
    let sym = s.symbol();
    let title = month_heading(m, s.today);
    let status = status_words(m, s.today);
    let mut head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).single_line())
        .child(el().grow(1.0));
    if let Some(st) = status {
        let ink = match m.status {
            MonthStatus::RecordGap => theme::amber(k),
            _ => k.c.text_muted,
        };
        head = head.child(text(st).font(k.ty.small_medium).color(ink).single_line());
    } else if m.bill_count == 0 {
        head = head.child(text("No bills").font(k.ty.small).color(k.c.text_muted).single_line());
    } else {
        let avg_part = m.average_bill.map(|a| format!(" \u{b7} {} avg", a.format(sym))).unwrap_or_default();
        head = head.child(
            text(format!("{}{avg_part}", plural(m.bill_count, "bill")))
                .font(theme::tabular(k.ty.small))
                .color(k.c.text_muted)
                .single_line(),
        );
    }

    let spent_val = match m.status {
        MonthStatus::BeforeRecords | MonthStatus::RecordGap => {
            text("\u{2014}").font(k.ty.ui_medium).color(k.c.text_muted)
        }
        _ => MoneyText::new(m.total, sym).compact_if_huge().align_start().style(k.ty.ui_medium).build(k),
    };
    let (avg_title, avg_val) = match m.rolling_avg {
        Some(r) => (
            format!("{}-month avg", r.months),
            MoneyText::new(r.amount, sym).compact_if_huge().align_start().style(k.ty.ui_medium).build(k),
        ),
        None => {
            let reason = match m.status {
                MonthStatus::Incomplete(_) => "Excluded (incomplete)",
                MonthStatus::RecordGap => "Excluded (gap)",
                MonthStatus::BeforeRecords => "Before records",
                MonthStatus::Complete => "\u{2014}",
            };
            (
                "Rolling avg".to_owned(),
                text(reason).font(k.ty.small).color(k.c.text_muted).single_line(),
            )
        }
    };

    let cell = |label: String, value: El| {
        col()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .items_start()
            .child(text(label).font(k.ty.small).color(k.c.text_muted).single_line())
            .child(value)
    };

    let mut values = row()
        .w_full()
        .gap(12.0)
        .child(cell("Total".into(), spent_val))
        .child(cell(avg_title, avg_val));

    if has_prior {
        let prior_val = match m.prior {
            Some(p) => {
                let diff_txt = if matches!(m.status, MonthStatus::BeforeRecords | MonthStatus::RecordGap) {
                    String::new()
                } else {
                    format!(" ({})", (m.total - p).format_signed(sym))
                };
                text(format!("{}{diff_txt}", p.format(sym)))
                    .font(theme::tabular(k.ty.ui_medium))
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .min_w(0.0)
            }
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_muted),
        };
        values = values.child(cell("Prior year".into(), prior_val));
    }

    col()
        .key("expenses/trends/readout")
        .w_full()
        .gap(4.0)
        .px(12.0)
        .py(8.0)
        .radius(8.0)
        .fill(theme::tint(k))
        .child(head)
        .child(values)
}

/// Factual summary below the chart stating rolling-average coverage, excluded incomplete/gap/
/// before-records months, and the highest complete month when established by the records.
pub(super) fn chart_caption(trend: &SpendingTrend, today: Date, sym: &str) -> String {
    let mut sentences: Vec<String> = Vec::new();

    if let Some(i) = trend.peak_complete_month {
        let peak = &trend.months[i];
        let name = format!("{} {}", peak.from.month_long(), peak.year);
        let vs = match peak.prior {
            Some(p) => {
                let d = peak.total - p;
                if d.is_zero() {
                    ", unchanged from prior year".to_owned()
                } else if d.is_positive() {
                    format!(", up {} vs. prior year", d.format(sym))
                } else {
                    format!(", down {} vs. prior year", d.abs().format(sym))
                }
            }
            None => String::new(),
        };
        sentences.push(format!("{name} was the highest complete month ({}{vs}).", peak.total.format(sym)));
    }

    if trend.rolling_window >= 2 {
        let avg_mo = trend
            .complete_monthly_avg
            .map(|a| format!(" ({} overall monthly avg)", a.format(sym)))
            .unwrap_or_default();
        let mut excluded: Vec<String> = Vec::new();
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
                        MonthStatus::Incomplete(IncompleteKind::InProgress) => {
                            format!("{mon} (through {})", day(m.to.min(today)))
                        }
                        MonthStatus::Incomplete(IncompleteKind::PartialRange) => {
                            format!("{mon} ({})", range_words(Period { from: m.from, to: m.to }))
                        }
                        _ => format!("{} {} (future)", m.from.month_short(), m.year),
                    }
                })
                .collect();
            excluded.push(format!("incomplete {}", inc_names.join(" and ")));
        }
        if trend.has_record_gaps {
            let n = trend.months.iter().filter(|m| m.status == MonthStatus::RecordGap).count();
            excluded.push(format!("{} with no bills recorded in book", plural(n, "month")));
        }
        if trend.has_before_records {
            if let Some(first) = trend.first_book_bill {
                excluded.push(format!("months before {}", first.month_year()));
            } else {
                excluded.push("months before records began".to_owned());
            }
        }
        let excl_clause = if excluded.is_empty() {
            String::new()
        } else {
            format!("; excludes {}", excluded.join(", "))
        };
        sentences.push(format!(
            "{}-month rolling average covers {}{avg_mo}{excl_clause}.",
            trend.rolling_window,
            plural(trend.complete_months, "complete month"),
        ));
    } else if trend.complete_months == 1 {
        sentences.push("Rolling average appears with 2 or more complete months with records.".to_owned());
    } else {
        sentences.push("No complete months with records in this period for a rolling average.".to_owned());
    }

    sentences.join(" ")
}
