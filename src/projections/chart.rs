//! The chart: every scenario's net worth over the horizon, the horizon control, what the
//! projection is (and isn't), and warnings about debts that never shrink.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Callout, ControlSize, Kit, SegmentedControl};

use super::{HORIZONS, years_word};
use crate::app::{App, Route};
use crate::model::projection::{MAX_HORIZON_YEARS, Projection};
use crate::model::{Date, Money};
use crate::ui::{MoneyLineChart, icons, section};

/// How the chart samples a horizon: months between points, and the most x labels to ask the
/// kit for so that the labels it shows land on round times. The kit labels every
/// `ceil(points / max)`-th point; `max` is picked so that stride is a quarter (1 year), half a
/// year (2–3 years), or 1, 2, 5 or 10 whole years.
pub fn chart_plan(years: u32) -> (u32, usize) {
    let (step, points_per_label): (u32, usize) = match years {
        0..=1 => (1, 3),
        2..=3 => (3, 2),
        _ => {
            let n = years as usize + 1;
            (12, [1, 2, 5, 10].into_iter().find(|s| n.div_ceil(*s) <= 11).unwrap_or(10))
        }
    };
    let points = (years * 12 / step) as usize + 1;
    (step, points.div_ceil(points_per_label))
}

/// An x label in time from now: `Now`, `3 mo`, `1 yr`, `2 yrs 6 mo`.
pub fn point_label(month: u32) -> String {
    let (y, m) = (month / 12, month % 12);
    match (y, m) {
        (0, 0) => "Now".to_owned(),
        (0, m) => format!("{m} mo"),
        (1, 0) => "1 yr".to_owned(),
        (y, 0) => format!("{y} yrs"),
        (1, m) => format!("1 yr {m} mo"),
        (y, m) => format!("{y} yrs {m} mo"),
    }
}

pub fn build(s: &App, k: &Kit, projections: &[Projection], snapshot: Date) -> El {
    let years = s.projections.horizon;
    let (step, max_labels) = chart_plan(years);
    let months: Vec<u32> = (0..=years * 12).step_by(step as usize).collect();
    let mut chart = MoneyLineChart::new("projections/chart", s.symbol())
        .label(format!("Projected net worth over the next {}", years_word(years)))
        .labels(months.iter().map(|m| point_label(*m)))
        .height(240.0)
        .keep_sign()
        .max_x_labels(max_labels)
        .hovered(s.projections.hover)
        .on_hover(|s: &mut App, i| s.projections.hover = i);
    for (scenario, p) in s.data.scenarios.iter().zip(projections) {
        let values: Vec<Money> = months.iter().map(|m| p.at_month(*m).net_worth).collect();
        chart = chart.series(scenario.name.clone(), values);
    }
    let mut body = col().w_full().gap(12.0).child(chart.build(k)).child(honesty(s, k, snapshot));
    if let Some(w) = growing_debts(s, k, projections) {
        body = body.child(w);
    }
    section(k, "projections/net-worth", "Net worth", Some(horizon(s, k)), body)
}

/// Common horizons one click away, and − / + for any other year from 1 to 40.
fn horizon(s: &App, k: &Kit) -> El {
    let years = s.projections.horizon;
    let labels: Vec<String> = HORIZONS.iter().map(|y| format!("{y}y")).collect();
    let picked = HORIZONS.iter().position(|y| *y == years);
    let mut presets = SegmentedControl::new(&labels, picked).label("Horizon").fit().on_pick(|s: &mut App, i: usize, _: &mut Tx| {
        if let Some(y) = HORIZONS.get(i) {
            s.set_projection_horizon(*y);
        }
    });
    for (i, y) in HORIZONS.iter().enumerate() {
        presets = presets.help(i, years_word(*y));
    }
    let nudge = |label: &str, help: &str, key: &str, delta: i32, enabled: bool| {
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .help(help)
            .disabled(!enabled)
            .on_press(move |s: &mut App, _: &mut Tx| {
                let y = s.projections.horizon.saturating_add_signed(delta);
                s.set_projection_horizon(y);
            })
            .build(k)
            .key(key.to_owned())
    };
    let readout = text(years_word(years)).font(k.ty.ui_medium).color(k.c.text_base).single_line().w(64.0).align(rune::Align::Center);
    row()
        .key("projections/horizon")
        .gap(8.0)
        .items_center()
        .child(presets.build(k).key("projections/horizon-presets"))
        .child(
            row()
                .items_center()
                .label(format!("Horizon: {}", years_word(years)))
                .child(nudge("\u{2212}", "One year less", "projections/horizon-less", -1, years > 1))
                .child(readout)
                .child(nudge("+", "One year more", "projections/horizon-more", 1, years < MAX_HORIZON_YEARS)),
        )
}

/// One line saying what the projection is, and a nudge if its starting point is stale.
fn honesty(s: &App, k: &Kit, snapshot: Date) -> El {
    let line = format!(
        "Based on your balances on {} and the assumptions below, compounded monthly. In today's \
         money, not adjusted for inflation: an illustration of those assumptions, not a forecast.",
        snapshot.short()
    );
    let mut c = col().w_full().gap(6.0).child(text(line).font(k.ty.caption()).color(k.c.text_muted).wrap());
    let age = snapshot.months_until(s.today);
    if age >= 3 {
        let stale = row()
            .key("projections/stale")
            .gap(6.0)
            .items_center()
            .child(icon(&icons::WARNING, 14.0).color(k.c.warning.fg))
            .child(
                text(format!("Those balances are {age} months old. Update them on Net worth for a truer starting point."))
                    .font(k.ty.caption())
                    .color(k.c.text_base)
                    .wrap()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            )
            .child(
                Button::new("Update")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut App, _: &mut Tx| s.navigate(Route::NetWorth))
                    .build(k)
                    .key("projections/stale-update"),
            );
        c = c.child(stale);
    }
    c
}

/// A warning listing every debt whose payment doesn't cover its interest, by scenario.
fn growing_debts(s: &App, k: &Kit, projections: &[Projection]) -> Option<El> {
    let mut lines = Vec::new();
    for account in s.data.active_accounts() {
        let names: Vec<&str> = s
            .data
            .scenarios
            .iter()
            .zip(projections)
            .filter(|(_, p)| p.growing_debts().any(|id| id == account.id))
            .map(|(sc, _)| sc.name.as_str())
            .collect();
        if names.is_empty() {
            continue;
        }
        let which = if names.len() == s.data.scenarios.len() && names.len() > 1 {
            "every scenario".to_owned()
        } else {
            join(&names)
        };
        lines.push(format!("{} in {which}", account.name));
    }
    if lines.is_empty() {
        return None;
    }
    let title = if lines.len() == 1 { "A debt that never shrinks" } else { "Debts that never shrink" };
    let callout = Callout::warning()
        .title(title)
        .description(format!(
            "The monthly payment doesn't cover the interest, so the balance grows every month: {}. \
             Raise the payment below to see it paid off.",
            lines.join("; ")
        ))
        .build(k)
        .key("projections/growing-debts");
    Some(callout)
}

/// `A`, `A and B`, `A, B and C`.
fn join(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
