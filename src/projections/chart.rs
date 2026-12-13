//! The chart: every scenario's net worth over the horizon, each line named at its end with its
//! figure and the spread between them shaded; what the projection is (and isn't); warnings
//! about debts that never shrink; and the horizon control the toolbar shows.

use rune::{El, Tx, icon, row, text};
use rune_kit::{Callout, ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl};

use super::{HORIZONS, years_word};
use crate::app::App;
use crate::model::projection::{MAX_HORIZON_YEARS, Projection};
use crate::model::{Date, Money};
use crate::ui::plot::Plot;
use crate::ui::{buttons, card, icons, series_color};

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
    let n = months.len();
    // Shown under the axis: "Now", then calendar years (or months within a year or two).
    // Past three years, a label every 1, 2, 5 or 10 years, at most six.
    let stride_years = [1u32, 2, 5, 10].into_iter().find(|y| years / y < 6).unwrap_or(10);
    let picked: Vec<usize> = if years <= 3 {
        crate::ui::plot::every_nth(n, max_labels).collect()
    } else {
        (0..n).filter(|i| months[*i].is_multiple_of(stride_years * 12)).collect()
    };
    let shown: Vec<(usize, String)> = picked
        .into_iter()
        .map(|i| {
            let m = months[i];
            let words = match (m, years) {
                (0, _) => "Now".to_owned(),
                (m, 0..=3) => point_label(m),
                (m, _) => s.today.add_months(m as i32).year().to_string(),
            };
            (i, words)
        })
        .collect();
    let mut chart = Plot::new("projections/chart", s.symbol())
        .label(format!("Projected net worth over the next {}", years_word(years)))
        .labels(months.iter().map(|m| point_label(*m)))
        .x_labels(shown)
        .height(250.0)
        .end_labels()
        .hovered(s.projections.hover)
        .on_hover(|s: &mut App, i| s.projections.hover = i);
    let ends: Vec<Money> = projections.iter().map(|p| p.at_month(years * 12).net_worth).collect();
    for (i, (scenario, p)) in s.data.scenarios.iter().zip(projections).enumerate() {
        let values: Vec<Money> = months.iter().map(|m| p.at_month(*m).net_worth).collect();
        chart = chart.line(scenario.name.clone(), values, series_color(k, i));
    }
    // The spread between the most cautious and the most hopeful scenario, shaded.
    if ends.len() > 1 {
        let low = ends.iter().enumerate().min_by_key(|(_, m)| **m).map(|(i, _)| i).unwrap_or(0);
        let high = ends.iter().enumerate().max_by_key(|(_, m)| **m).map(|(i, _)| i).unwrap_or(0);
        if low != high {
            chart = chart.band(low, high);
        }
    }
    let caption = format!("From balances on {} \u{b7} compounded monthly \u{b7} today's money, not adjusted for inflation", snapshot.short());
    let (presets, stepper) = horizon(s, k);
    let head = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .flex_wrap()
        .child(text(format!("Net worth over {}", years_word(years))).font(crate::ui::theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(row().grow(1.0))
        .child(presets).child(stepper);
    let mut body = card(k).key("projections/net-worth").padding(20.0).gap(8.0).child(head).child(chart.build(k)).child(text(caption).font(k.ty.small).color(k.c.text_muted).wrap());
    if let Some(stale) = stale(s, k, snapshot) {
        body = body.child(stale);
    }
    if let Some(w) = growing_debts(s, k, projections) {
        body = body.child(w);
    }
    body
}

/// Common horizons one click away, and − / + for any other year from 1 to 40 (in the
/// chart header).
fn horizon(s: &App, k: &Kit) -> (El, El) {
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
    let nudge = |glyph: &'static rune::Icon, help: &str, key: &str, delta: i32, enabled: bool| {
        IconButton::new(glyph)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .label(help.to_owned())
            .help(help.to_owned())
            .disabled(!enabled)
            .on_press(move |s: &mut App, _: &mut Tx| {
                let y = s.projections.horizon.saturating_add_signed(delta);
                s.set_projection_horizon(y);
            })
            .build(k)
            .key(key.to_owned())
    };
    let readout = text(years_word(years)).font(k.ty.ui_medium).color(k.c.text_base).single_line().w(70.0).align(rune::Align::Center);
    let stepper = row()
        .key("projections/horizon")
        .items_center()
        .label(format!("Horizon: {}", years_word(years)))
        .child(nudge(&icons::MINUS, "One year less", "projections/horizon-less", -1, years > 1))
        .child(readout)
        .child(nudge(&icons::PLUS, "One year more", "projections/horizon-more", 1, years < MAX_HORIZON_YEARS));
    (presets.build(k).key("projections/horizon-presets"), stepper)
}

/// A nudge when the projection's starting balances are three months old or more.
fn stale(s: &App, k: &Kit, snapshot: Date) -> Option<El> {
    let age = snapshot.months_until(s.today);
    (age >= 3).then(|| {
        row()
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
            .child(buttons::section_action("Update balances").on_press(crate::menu::update_balances).build(k).key("projections/stale-update"))
    })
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
