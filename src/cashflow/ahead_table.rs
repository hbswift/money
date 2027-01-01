//! Next 12 months forecast table, horizontal Income/Spending bar, and Projections
//! comparison footer (windows 99, 100, 109–112, 118, 122).

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::{App, Route};
use crate::model::Money;
use crate::model::forecast::{ExpectedComparison, Forecast, ForecastMonth};
use crate::ui::{MoneyText, buttons, icons, theme};

/// 12-month forecast table with bar column (wide) or 6-month pager (compact).
pub(super) fn forecast_table(s: &App, k: &Kit, f: &Forecast, layout: crate::ui::Layout, compact: bool) -> El {
    let width = if layout.wide() { layout.width - super::months::totals_width(layout) - layout.gap() } else { layout.width };
    let sym = s.money_fmt();
    let title = format!("{} \u{2013} {}", f.range.from.month_year(), f.range.to.month_year());
    let page = s.cashflow.ahead_page.min(1);
    let shown: &[ForecastMonth] = if compact {
        if page == 0 { &f.months[..6.min(f.months.len())] } else { &f.months[6.min(f.months.len())..] }
    } else {
        &f.months
    };

    let mut head = row()
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .items_center()
        .child(text(title).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0));
    if compact && f.months.len() > 6 {
        let range_lbl = if page == 0 {
            format!("{} \u{2013} {}", f.months[0].month.month_short(), f.months[5].month.month_short())
        } else {
            format!("{} \u{2013} {}", f.months[6].month.month_short(), f.months[11].month.month_short())
        };
        head = head
            .child(crate::expenses::budgets::page_button(
                k,
                "cashflow/ahead/prev",
                "Previous months",
                &icons::CHEVRON_LEFT,
                page > 0,
                |s: &mut App, _: &mut Tx| s.cashflow.ahead_page = 0,
            ))
            .child(text(range_lbl).font(k.ty.ui).color(k.c.text_muted).single_line())
            .child(crate::expenses::budgets::page_button(
                k,
                "cashflow/ahead/next",
                "Next months",
                &icons::CHEVRON_RIGHT,
                page == 0,
                |s: &mut App, _: &mut Tx| s.cashflow.ahead_page = 1,
            ));
    }

    let pad = if compact { 8.0 } else { 16.0 };
    let gap = if compact { 8.0 } else { 12.0 };
    let tracks: &[f32] = if compact { &[1.0, 1.38, 1.09, 1.04, 1.0] } else { &[1.22, 1.24, 1.08, 1.40, 1.01, 1.01] };
    let chev_w = 12.0;
    // The amounts take what they need, first from the bars.
    let widths = layout.roomy().then(|| fitted(k, sym, f, width - 2.0 * pad - 6.0 * gap - chev_w, tracks));
    // Fit the bar track inside its actual flex column so intermediate widths (e.g. 960×760)
    // never spill into the adjacent Income digits.
    let bar_track_w = if compact {
        0.0
    } else {
        let track_sum: f32 = tracks.iter().sum();
        let usable = (width - 2.0 * pad - 6.0 * gap - chev_w).max(0.0);
        (widths.map_or(usable * (tracks[3] / track_sum), |w| w[3]) - 8.0).clamp(64.0, layout.size(182.0, 335.0))
    };
    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let cell = |i: usize, e: El, end: bool| {
        let r = match &widths {
            Some(w) => row().w(w[i]),
            None => row().grow(tracks[i]).w(0.0),
        }.min_w(0.0).items_center();
        (if end { r.justify_end() } else { r }).child(e)
    };
    let book_ink = theme::book_ink(k, s.book_color());
    let (spend_i, kept_i) = if compact { (3, 4) } else { (4, 5) };

    let mut header = row()
        .w_full()
        .h(28.0)
        .gap(gap)
        .px(pad)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(cell(0, small("Month"), false))
        .child(cell(1, small("Schedule"), false))
        .child(cell(2, small("Income"), true));
    if !compact {
        let mut legend = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .justify_center()
            .child(
                row()
                    .gap(4.0)
                    .items_center()
                    .child(el().size(8.0, 8.0).radius(4.0).fill(book_ink).a11y_hidden())
                    .child(small("Income")),
            );
        if f.spending.is_some() {
            legend = legend.child(
                row()
                    .gap(4.0)
                    .items_center()
                    .child(el().size(2.0, 12.0).fill(k.c.text_base).a11y_hidden())
                    .child(small("Spending")),
            );
        }
        header = header.child(cell(3, legend, false));
    }
    header = header
        .child(cell(spend_i, small("Spending"), true))
        .child(cell(kept_i, small("Kept"), true))
        .child(el().w(chev_w));

    // Shared bar denominator across all 12 months.
    let peak = f
        .months
        .iter()
        .map(|m| m.income)
        .chain(f.spending)
        .max()
        .unwrap_or(Money::ZERO);

    let row_h = layout.size(28.0, 60.0);
    let dash = || text("\u{2014}").font(k.ty.ui).color(k.c.text_muted);

    let mut body = col().key("cashflow/ahead/table").w_full().role("table").label("Next 12 months").child(header);
    for m in shown {
        let m_date = m.month;
        let m_label = if compact {
            m_date.month_year()
        } else {
            format!("{} {}", m_date.month_long(), m_date.year())
        };
        let sched_str = schedule_cell_text(m);
        let inc_el = MoneyText::new(m.income, sym).compact_if_huge().style(theme::tabular(k.ty.ui_medium)).build(k);
        let spend_el = match f.spending {
            Some(sp) => MoneyText::new(sp, sym).compact_if_huge().style(theme::tabular(k.ty.ui)).build(k),
            None => dash(),
        };
        let kept_el = match m.kept {
            Some(kp) => MoneyText::new(kp, sym).compact_if_huge().style(theme::tabular(k.ty.ui_medium)).build(k),
            None => dash(),
        };
        let detail = month_breakdown(m, sym, s.today);
        let spoken = match (f.spending, m.kept) {
            (Some(sp), Some(kp)) => {
                let verb = if sym.is_hidden() { "net" } else if kp.is_negative() { "short" } else { "kept" };
                format!(
                    "Open {} {}, {} scheduled, {} spending, {} {verb}",
                    m_date.month_long(),
                    m_date.year(),
                    m.income.format(sym),
                    sp.format(sym),
                    kp.abs().format(sym)
                )
            }
            _ => format!(
                "Open {} {}, {} scheduled, spending unknown",
                m_date.month_long(),
                m_date.year(),
                m.income.format(sym)
            ),
        };

        let mut line = row()
            .key(format!("cashflow/ahead/month-{}", m_date.iso()))
            .w_full()
            .h(row_h)
            .gap(gap)
            .px(pad)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .role("button")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(k.c.hover).press_fill(k.c.pressed)
            .label(spoken)
            .help(detail.clone())
            .append_control_description(detail)
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| s.drill_schedules_month(m_date, tx)))
            .child(cell(0, text(m_label).font(k.ty.ui_medium).color(k.c.text_base).single_line(), false))
            .child(cell(1, text(sched_str).font(k.ty.small).color(k.c.text_muted).single_line().truncate(), false))
            .child(cell(2, inc_el, true));

        if !compact {
            line = line.child(cell(3, month_bar(k, book_ink, m.income, f.spending, peak, bar_track_w, s.hide_amounts), false));
        }

        line = line
            .child(cell(spend_i, spend_el, true))
            .child(cell(kept_i, kept_el, true))
            .child(row().w(chev_w).justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        body = body.child(k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0));
    }

    // Annual total row (always all 12 months).
    let tot_spend = match f.total_spending {
        Some(ts) => MoneyText::new(ts, sym).compact_if_huge().style(theme::tabular(k.ty.ui_medium)).build(k),
        None => dash(),
    };
    let tot_kept = match f.total_kept {
        Some(tk) => MoneyText::new(tk, sym).compact_if_huge().style(theme::tabular(k.ty.ui_medium)).build(k),
        None => dash(),
    };
    let mut tot = row()
        .key("cashflow/ahead/total")
        .w_full()
        .h(layout.size(32.0, 60.0))
        .gap(gap)
        .px(pad)
        .items_center()
        .fill(theme::tint(k))
        .radius(8.0)
        .child(cell(0, text("12 months").font(k.ty.ui_medium).color(k.c.text_base).single_line(), false))
        .child(cell(1, el(), false))
        .child(cell(2, MoneyText::new(f.total_income, sym).compact_if_huge().style(theme::tabular(k.ty.ui_medium)).build(k), true));
    if !compact {
        tot = tot.child(cell(3, el(), false));
    }
    tot = tot
        .child(cell(spend_i, tot_spend, true))
        .child(cell(kept_i, tot_kept, true))
        .child(el().w(chev_w));

    col().key("cashflow/ahead/table-section").w_full().gap(4.0).child(head).child(body.child(tot))
}

/// The columns in `room` points: month, schedule, income, the bar, spending, kept.
fn fitted(k: &Kit, sym: crate::model::MoneyFmt<'_>, f: &Forecast, room: f32, shares: &[f32]) -> [f32; 6] {
    let widest = |all: &mut dyn Iterator<Item = Money>| crate::ui::layout::widest_figure(all.map(|m| MoneyText::new(m, sym).compact_if_huge().shown()), k.ty.ui_medium);
    let month = |m: &ForecastMonth| crate::ui::layout::text_width(&format!("{} {}", m.month.month_long(), m.month.year()), k.ty.ui_medium);
    let needs = [
        72.0,
        f.months.iter().map(month).fold(0.0, f32::max),
        72.0,
        widest(&mut f.months.iter().map(|m| m.income).chain([f.total_income])),
        widest(&mut f.spending.into_iter().chain(f.total_spending)),
        widest(&mut f.months.iter().filter_map(|m| m.kept).chain(f.total_kept)),
    ];
    let t = crate::ui::layout::tracks(room, &[shares[3], shares[0], shares[1], shares[2], shares[4], shares[5]], &needs);
    [t[1], t[2], t[3], t[0], t[4], t[5]]
}

fn schedule_cell_text(m: &ForecastMonth) -> String {
    let mut parts = Vec::new();
    if m.changed > 0 {
        parts.push(format!("{} changed", m.changed));
    }
    if m.skipped > 0 {
        parts.push(format!("{} skipped", m.skipped));
    }
    if m.endings.len() == 1 {
        let e = &m.endings[0];
        parts.push(format!("{} ends {} {}", e.source, e.end_date.month_short(), e.end_date.day()));
    } else if m.endings.len() > 1 {
        parts.push(format!("{} schedules end", m.endings.len()));
    }
    if !parts.is_empty() {
        return parts.join(" \u{b7} ");
    }
    if m.payments == 0 {
        "No payments".into()
    } else if m.payments == 1 {
        "1 payment".into()
    } else {
        format!("{} payments", m.payments)
    }
}

fn month_breakdown(m: &ForecastMonth, sym: crate::model::MoneyFmt<'_>, today: crate::model::Date) -> String {
    let mut parts = Vec::new();
    for o in &m.occurrences {
        let date = super::receipt_form::date_short(o.date, today);
        if o.skipped {
            parts.push(format!("{} {date} skipped ({})", o.source, o.amount.format(sym)));
        } else if o.changed {
            let mut tags = Vec::new();
            if o.date != o.nominal {
                tags.push(format!("was {}", super::receipt_form::date_short(o.nominal, today)));
            }
            if o.amount != o.base_amount {
                tags.push(format!("was {}", o.base_amount.format(sym)));
            }
            if !o.note.is_empty() {
                tags.push(o.note.clone());
            }
            if tags.is_empty() {
                parts.push(format!("{} {date} {}", o.source, o.amount.format(sym)));
            } else {
                parts.push(format!("{} {date} {} ({})", o.source, o.amount.format(sym), tags.join(", ")));
            }
        } else {
            parts.push(format!("{} {date} {}", o.source, o.amount.format(sym)));
        }
    }
    for mv in &m.moved_out {
        parts.push(format!(
            "{} {} moved to {}",
            mv.source,
            super::receipt_form::date_short(mv.nominal, today),
            super::receipt_form::date_short(mv.moved_to, today)
        ));
    }
    for e in &m.endings {
        parts.push(format!("{} ends {} {}", e.source, e.end_date.month_short(), e.end_date.day()));
    }
    if parts.is_empty() { "No scheduled payments".into() } else { parts.join("; ") }
}

/// Horizontal income fill against a neutral track, with a 2×16pt spending tick mark.
fn month_bar(k: &Kit, book_ink: rune::Color, income: Money, spending: Option<Money>, peak: Money, track_w: f32, hidden: bool) -> El {
    if hidden {
        return row().w_full().justify_center().child(
            row().w(track_w).h(16.0).items_center().a11y_hidden().child(el().w(track_w).h(8.0).radius(4.0).fill(k.c.border_weak)),
        );
    }
    let fill_w = if peak.is_positive() && income.is_positive() {
        ((income.cents() as f64 / peak.cents() as f64) as f32 * track_w).clamp(0.0, track_w)
    } else {
        0.0
    };
    let mut bar = row()
        .w(track_w)
        .h(16.0)
        .items_center()
        .a11y_hidden()
        .child(
            row()
                .w(track_w)
                .h(8.0)
                .radius(4.0)
                .fill(k.c.border_weak)
                .children((fill_w > 0.0).then(|| el().w(fill_w).h(8.0).radius(4.0).fill(book_ink))),
        );
    if let Some(sp) = spending {
        let frac = if peak.is_positive() {
            (sp.cents() as f64 / peak.cents() as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let x = (frac * track_w - 2.0).clamp(0.0, track_w - 4.0);
        bar = bar.child(
            row()
                .absolute(x, 0.0)
                .size(4.0, 16.0)
                .center()
                .fill(k.c.bg_base)
                .child(el().size(2.0, 16.0).fill(k.c.text_base)),
        );
    }
    row().w_full().justify_center().child(bar)
}

/// Single comparison line against Projections' Expected scenario + `Projections >` link.
pub(super) fn projections_line(s: &App, k: &Kit, f: &Forecast) -> El {
    let sym = s.money_fmt();
    let cmp = s.data.expected_comparison();
    let (words, target_scenario) = match (&f.spending, &cmp) {
        (None, ExpectedComparison::Ready { name, scenario, .. }) => {
            (format!("Enter monthly spending to compare with {name} in Projections."), Some(*scenario))
        }
        (None, _) => ("Enter monthly spending to compare with Projections.".to_owned(), None),
        (Some(_), ExpectedComparison::NoSnapshot) => ("Add a snapshot to compare with Projections.".to_owned(), None),
        (Some(_), ExpectedComparison::NoExpectedScenario) => ("No Expected scenario in Projections to compare with.".to_owned(), None),
        (Some(_), ExpectedComparison::Overflow) => ("This total is too large to show.".to_owned(), None),
        (Some(_), ExpectedComparison::Ready { scenario, name, monthly }) => {
            if sym.is_hidden() {
                (format!("You\u{2019}d average {} a month. {name} assumes {} a month.", crate::model::MASK, crate::model::MASK), Some(*scenario))
            } else {
                let avg = f.monthly_kept.unwrap_or(Money::ZERO);
                let left = if avg.is_positive() {
                    format!("You\u{2019}d keep {} a month on average.", avg.format(sym))
                } else if avg.is_negative() {
                    format!("You\u{2019}d be {} short a month on average.", avg.abs().format(sym))
                } else {
                    "You\u{2019}d break even over 12 months.".to_owned()
                };
                let right = if monthly.is_negative() {
                    format!("{name} assumes {} in monthly withdrawals.", monthly.abs().format(sym))
                } else {
                    format!("{name} assumes {} in monthly contributions.", monthly.format(sym))
                };
                (format!("{left} {right}"), Some(*scenario))
            }
        }
    };
    let info_note = "Contributions can include payroll deductions or employer money. This comparison doesn\u{2019}t change Projections.";
    let link = buttons::link(
        k,
        "cashflow/ahead/projections",
        "Projections".into(),
        crate::instant::switching(move |s: &mut App, _: &mut Tx| {
            s.navigate(Route::Projections);
            s.projections.view = crate::projections::View::Scenarios;
            if let Some(id) = target_scenario {
                s.projections.selected = Some(id);
            }
        }),
    );
    row()
        .key("cashflow/ahead/expect")
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .help(info_note)
        .append_control_description(info_note)
        .child(icon(&icons::PROJECTIONS, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(180.0))
        .child(link)
}
