//! Waterfall chart for Net worth › Saved vs grew › Breakdown (issue #28): starts at the
//! earlier snapshot's net worth, steps through net deposits & withdrawals, debt payments,
//! growth & costs, and any missing inputs, and lands on the later snapshot's net worth.

use rune::{Align, Color, Cursor, El, LineCap, Shape, StrokeStyle, Tx, canvas, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::saved_change::{ChangeBreakdown, ChangePartKind};
use crate::model::{Date, Money};
use crate::ui::theme::{self, book_ink, tabular};

const VIEW: f32 = 100.0;
const TOP_PAD: f32 = 20.0;
const BAR_FRAC: f32 = 0.56;
const MIN_BAR_H: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BarKind {
    Total,
    Step(ChangePartKind),
}

struct Bar {
    kind: BarKind,
    x_label: String,
    value_whole: String,
    value_compact: String,
    spoken: String,
    low: f64,
    high: f64,
    connector: f64,
    fill: Color,
    label_ink: Color,
    /// Step bars sit on `low..high` (floating); Total bars anchor to the baseline.
    is_total: bool,
}

fn brief_date(d: Date, other: Date) -> String {
    if d.year() == other.year() {
        format!("{} {}", d.month_short(), d.day())
    } else {
        d.short()
    }
}

fn step_short_label(kind: ChangePartKind) -> &'static str {
    match kind {
        ChangePartKind::Deposits => "Net deposits",
        ChangePartKind::DebtPayments => "Debt payments",
        ChangePartKind::Growth => "Growth & costs",
        ChangePartKind::Unexplained => "Missing inputs",
    }
}

fn step_spoken_label(kind: ChangePartKind) -> &'static str {
    match kind {
        ChangePartKind::Deposits => "Net deposits and withdrawals",
        ChangePartKind::DebtPayments => "Debt payments",
        ChangePartKind::Growth => "Growth and costs",
        ChangePartKind::Unexplained => "Missing inputs",
    }
}

fn signed_whole(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let body = m.abs().format_whole(sym);
    if body == format!("{}0", sym.currency_symbol()) {
        body
    } else if m.is_positive() {
        format!("+{body}")
    } else {
        format!("\u{2212}{body}")
    }
}

fn signed_compact(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let body = m.format_compact(sym);
    if m.is_positive() && body != format!("{}0", sym.currency_symbol()) {
        format!("+{body}")
    } else {
        body
    }
}

fn tick_label(value: f64, symbol: crate::model::MoneyFmt<'_>) -> String {
    if symbol.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let mag = value.abs();
    let (divisor, suffix) = [(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")]
        .into_iter()
        .find(|(d, _)| mag >= *d * 0.999_999_5)
        .unwrap_or((1.0, ""));
    let v = mag / divisor;
    let digits = if divisor > 1.0 && v < 10.0 {
        format!("{v:.3}")
    } else {
        format!("{v:.2}")
    };
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    let sign = if value < 0.0 && digits != "0" { "\u{2212}" } else { "" };
    format!("{sign}{}{digits}{suffix}", symbol.currency_symbol())
}

fn axis_bounds(levels: &[f64]) -> (f64, f64, f64) {
    let (min_v, max_v) = levels
        .iter()
        .copied()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    if !min_v.is_finite() {
        return (0.0, 1.0, 0.25);
    }
    let crosses_zero = min_v < 0.0 && max_v > 0.0;
    let min_e = if crosses_zero { min_v.min(0.0) } else { min_v };
    let max_e = if crosses_zero { max_v.max(0.0) } else { max_v };
    let raw_span = max_e - min_e;
    let span = raw_span.max(max_e.abs().max(min_e.abs()) * 0.015).max(1.0);
    let raw_step = span / 4.0;
    let p = 10f64.powf(raw_step.log10().floor());
    let step = p * [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .find(|m| raw_step / p <= *m)
        .unwrap_or(10.0);
    // Keep visible height between the baseline and the nearest bar, plus small outer headroom.
    let (mut lo, mut hi) = if max_e <= 0.0 {
        (
            ((min_e - span * 0.08) / step).floor() * step,
            ((max_e + span * 0.22) / step).ceil() * step,
        )
    } else {
        (
            ((min_e - span * 0.22) / step).floor() * step,
            ((max_e + span * 0.08) / step).ceil() * step,
        )
    };
    if min_e >= 0.0 {
        lo = lo.max(0.0);
    }
    if max_e <= 0.0 {
        hi = hi.min(0.0);
    }
    if hi <= lo {
        hi = lo + step;
    }
    // Keep at most 6 gridlines so labels never crowd vertically.
    let mut step = step;
    while (hi - lo) / step > 6.0 {
        step *= 2.0;
        lo = (lo / step).floor() * step;
        hi = (hi / step).ceil() * step;
    }
    (lo, hi, step)
}

fn pick_bar_label(whole: &str, compact: &str, style: rune::TextStyle, max_w: f32) -> (String, rune::TextStyle) {
    let room = (max_w - 2.0).max(20.0);
    if rune::text::measure(whole, &[], style, None).0 <= room {
        return (whole.to_owned(), style);
    }
    let mut s = style;
    let chosen = compact.to_owned();
    for _ in 0..3 {
        let w = rune::text::measure(&chosen, &[], s, None).0;
        if w <= room {
            break;
        }
        let scale = (room / w).max(0.7);
        s.size *= scale;
        s.tracking *= scale;
    }
    (chosen, s)
}

fn huge(m: Money) -> bool {
    m.abs() >= Money::from_cents(1_000_000_000_000)
}

fn bar_whole(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if huge(m) { m.format_compact(sym) } else { m.format_whole(sym) }
}

fn bar_signed_whole(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if huge(m) { signed_compact(m, sym) } else { signed_whole(m, sym) }
}

/// Renders the net worth change waterfall chart.
pub fn waterfall(s: &App, k: &Kit, b: &ChangeBreakdown, width: f32, height: f32) -> El {
    if s.hide_amounts { return crate::ui::privacy::chart_hidden(k, "networth/change/waterfall", "Net worth change", height + TOP_PAD + 32.0); }
    let sym = s.money_fmt();
    let accent = book_ink(k, s.book_color());
    let parts = b.parts();

    let mut levels = Vec::with_capacity(parts.len() + 2);
    let mut running = b.start;
    levels.push(running.to_units_f64());
    for p in &parts {
        running += p.total;
        levels.push(running.to_units_f64());
    }
    let (lo, hi, step) = axis_bounds(&levels);
    let anchor = 0.0_f64.clamp(lo, hi);

    let mut bars = Vec::with_capacity(parts.len() + 2);
    let start_u = b.start.to_units_f64();
    bars.push(Bar {
        kind: BarKind::Total,
        x_label: brief_date(b.from_date, b.to_date),
        value_whole: bar_whole(b.start, sym),
        value_compact: b.start.format_compact(sym),
        spoken: format!("{}: {}", b.from_date.short(), b.start.format(sym)),
        low: anchor.min(start_u),
        high: anchor.max(start_u),
        connector: start_u,
        fill: accent,
        label_ink: k.c.text_base,
        is_total: true,
    });

    let mut cur = b.start;
    for p in &parts {
        let next = cur + p.total;
        let (a, z) = (cur.to_units_f64(), next.to_units_f64());
        let (fill, label_ink) = if p.kind == ChangePartKind::Unexplained {
            (k.c.warning.fg, k.c.warning.fg)
        } else if p.total.reads_zero_whole() {
            (k.c.border_strong, k.c.text_muted)
        } else if p.total.is_positive() {
            (theme::gain(k), theme::gain(k))
        } else {
            (theme::loss(k), theme::loss(k))
        };
        bars.push(Bar {
            kind: BarKind::Step(p.kind),
            x_label: step_short_label(p.kind).to_owned(),
            value_whole: bar_signed_whole(p.total, sym),
            value_compact: signed_compact(p.total, sym),
            spoken: format!("{}: {}", step_spoken_label(p.kind), p.total.format_signed(sym)),
            low: a.min(z),
            high: a.max(z),
            connector: z,
            fill,
            label_ink,
            is_total: false,
        });
        cur = next;
    }

    let end_u = b.end.to_units_f64();
    bars.push(Bar {
        kind: BarKind::Total,
        x_label: brief_date(b.to_date, b.from_date),
        value_whole: bar_whole(b.end, sym),
        value_compact: b.end.format_compact(sym),
        spoken: format!("{}: {}", b.to_date.short(), b.end.format(sym)),
        low: anchor.min(end_u),
        high: anchor.max(end_u),
        connector: end_u,
        fill: accent,
        label_ink: k.c.text_base,
        is_total: true,
    });

    let n = bars.len().max(1);
    let y_px = |v: f64| ((1.0 - (v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32) * height;
    let y_vb = |v: f64| ((1.0 - (v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32) * VIEW;

    let font = k.ty.small;
    let mut grid = Shape::new();
    let mut ticks = Vec::new();
    let mut axis_w = 34.0_f32;
    let first_tick = (lo / step - 1e-4).ceil() as i32;
    let last_tick = (hi / step + 1e-4).floor() as i32;
    for i in (first_tick..=last_tick).take(10) {
        let t = f64::from(i) * step;
        let at = y_px(t);
        if ticks.last().is_some_and(|(prev, _): &(f32, String)| prev - at < 18.0) {
            continue;
        }
        let words = tick_label(t, sym);
        axis_w = axis_w.max(rune::text::measure(&words, &[], font, None).0.ceil() + 2.0);
        ticks.push((at, words));
        let gy = y_vb(t);
        grid = if (t - anchor).abs() < step * 1e-4 {
            grid.line([0.0, gy], [VIEW, gy], 1.0, LineCap::Butt, k.c.border_base)
        } else {
            grid.stroke_styled(
                vec![[0.0, gy], [VIEW, gy]],
                false,
                1.0,
                StrokeStyle::new().with_dash_array([3.0, 3.0]),
                k.c.border_weak,
            )
        };
    }

    // Dashed connector lines between consecutive bars.
    let mut connectors = Shape::new();
    let slot_vb = VIEW / n as f32;
    let bar_half_vb = slot_vb * BAR_FRAC * 0.5;
    for (i, bar) in bars.iter().enumerate().take(n.saturating_sub(1)) {
        let x1 = (i as f32 + 0.5) * slot_vb + bar_half_vb;
        let x2 = ((i + 1) as f32 + 0.5) * slot_vb - bar_half_vb;
        let cy = y_vb(bar.connector);
        connectors = connectors.stroke_styled(
            vec![[x1, cy], [x2, cy]],
            false,
            1.0,
            StrokeStyle::new().with_dash_array([2.5, 2.5]),
            k.c.border_strong,
        );
    }

    let plot_w = (width - axis_w - 12.0).max(160.0);
    let slot_w = plot_w / n as f32;
    let val_style = tabular(k.ty.small_medium);
    let hovered = s.networth.change_hover.filter(|&i| i < n);

    let mut axis = el().key("y-axis").w(axis_w).h(height + TOP_PAD).mr(12.0).a11y_hidden();
    for (at, words) in ticks {
        axis = axis.child(
            text(words)
                .font(font)
                .color(k.c.text_muted)
                .single_line()
                .w(axis_w)
                .align(Align::End)
                .absolute(0.0, TOP_PAD + at - 8.0),
        );
    }

    let mut bar_row = row().key("bars").absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
    for (i, bar) in bars.iter().enumerate() {
        let selected = hovered == Some(i);
        let fill = if !selected && hovered.is_some() {
            bar.fill.alpha(bar.fill.a * 0.78)
        } else {
            bar.fill
        };
        let top_y = TOP_PAD + y_px(bar.high);
        let bot_y = TOP_PAD + y_px(bar.low);
        let raw_h = (bot_y - top_y).abs();
        let draw_h = raw_h.max(MIN_BAR_H);
        let draw_top = if raw_h < MIN_BAR_H {
            (top_y - (MIN_BAR_H - raw_h) * 0.5).clamp(TOP_PAD, TOP_PAD + height - MIN_BAR_H)
        } else {
            top_y
        };
        let corners = if bar.is_total {
            if bar.low < anchor && bar.high <= anchor {
                [0.0, 0.0, 4.0, 4.0]
            } else {
                [4.0, 4.0, 0.0, 0.0]
            }
        } else {
            [4.0; 4]
        };
        let (lbl, lbl_style) = pick_bar_label(&bar.value_whole, &bar.value_compact, val_style, slot_w - 4.0);
        let lbl_top = (draw_top - 18.0).max(0.0);

        let bar_rect = el()
            .absolute(0.0, draw_top)
            .w_full()
            .h(draw_h)
            .corners(corners)
            .fill(fill);

        let tint_fill = if selected { k.c.hover } else { k.c.hover.alpha(0.0) };
        let slot_col = el()
            .key(format!("slot-{i}"))
            .w_frac(1.0 / n as f32)
            .h_full()
            .child(el().key("tint").absolute(2.0, 0.0).w_frac(0.92).h_full().radius(k.radius.md).fill(tint_fill))
            .child(row().key("bar").absolute(0.0, 0.0).w_full().h_full().justify_center().child(el().w_frac(BAR_FRAC).h_full().child(bar_rect)))
            .child(
                text(lbl)
                    .key("label")
                    .font(lbl_style)
                    .color(bar.label_ink)
                    .single_line()
                    .align(Align::Center)
                    .w_full()
                    .absolute(0.0, lbl_top),
            );
        bar_row = bar_row.child(slot_col);
    }

    let mut hits = row()
        .key("bands")
        .role("group")
        .label("Net worth waterfall steps")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full();
    for (i, bar) in bars.iter().enumerate() {
        let mut band = el()
            .key(format!("networth/change/bar-{i}"))
            .w_frac(1.0 / n as f32)
            .h_full()
            .radius(k.radius.md)
            .label(bar.spoken.clone())
            .help(bar.spoken.clone())
            .on_hover(move |s: &mut App| s.networth.change_hover = Some(i));
        if let BarKind::Step(kind) = bar.kind {
            let open = s.networth.change_open.contains(&kind);
            band = k.focus_ring(
                band.role("button")
                    .expanded(open)
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        let opening = !s.networth.change_open.contains(&kind);
                        s.toggle_change_part(kind);
                        if opening {
                            let slug = super::change_rows::part_slug(kind);
                            let part_key = format!("networth/change/part-{slug}");
                            tx.scroll_into_view_in("networth/page", format!("networth/change/group-{slug}"));
                            tx.scroll_into_view_in("networth/page", part_key.clone());
                            tx.focus(part_key, tx.by_keys());
                        }
                    }),
                2.0,
                1.0,
            );
        }
        hits = hits.child(band);
    }

    let plot = el()
        .key("networth/change/plot")
        .w_full()
        .h(height + TOP_PAD)
        .child(
            canvas(grid.view_box(VIEW, VIEW))
                .key("grid")
                .absolute(0.0, TOP_PAD)
                .w_full()
                .h(height)
                .a11y_hidden(),
        )
        .child(
            canvas(connectors.view_box(VIEW, VIEW))
                .key("connectors")
                .absolute(0.0, TOP_PAD)
                .w_full()
                .h(height)
                .a11y_hidden(),
        )
        .child(bar_row)
        .child(hits)
        .on_hover_change(|s: &mut App, inside: bool, _| {
            if !inside {
                s.networth.change_hover = None;
            }
        });

    let mut xs = row().key("x-axis").w_full().pt(8.0).a11y_hidden();
    let x_pad = if slot_w < 105.0 { 8.0 } else { 4.0 };
    for (i, bar) in bars.iter().enumerate() {
        let ink = if hovered == Some(i) { k.c.text_base } else { k.c.text_muted };
        xs = xs.child(
            row()
                .w_frac(1.0 / n as f32)
                .px(x_pad)
                .justify_center()
                .child(
                    text(bar.x_label.clone())
                        .font(font)
                        .color(ink)
                        .align(Align::Center)
                        .w_full()
                        .min_w(0.0)
                        .wrap()
                        .max_lines(2),
                ),
        );
    }

    let body = col().grow(1.0).w(0.0).min_w(0.0).child(plot).child(xs);
    col()
        .key("networth/change/waterfall")
        .role("region")
        .label(format!(
            "Net worth change from {} to {}",
            b.from_date.short(),
            b.to_date.short()
        ))
        .w_full()
        .child(row().w_full().items_start().child(axis).child(body))
}
