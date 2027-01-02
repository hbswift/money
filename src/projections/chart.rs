//! The chart: every scenario's net worth over the horizon, each line named at its end with its
//! figure and the spread between them shaded; what the projection is (and isn't); warnings
//! about debts that never shrink; and the shared horizon picker used in Projections' fixed row.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Callout, ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Select, SelectOption};

use super::{HORIZONS, years_word};
use crate::instant::PickNow;
use crate::app::App;
use crate::model::projection::{MAX_HORIZON_YEARS, Projection};
use crate::model::Date;
use crate::ui::plot::Plot;
use crate::ui::{buttons, headline, icons, series_color, theme};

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

pub fn build(s: &App, k: &Kit, layer: &mut Vec<El>, (projections, nominal): (&[Projection], &[Projection]), snapshot: Date, width: f32, layout: crate::ui::Layout) -> El {
    let units = if s.todays_money() { "Today\u{2019}s money" } else { "Future amounts" };
    let years = s.projections.horizon;
    let sym = s.money_fmt();
    let selected = s.edited_scenario();
    let primary = projections.iter().position(|p| Some(p.scenario) == selected.map(|sc| sc.id)).unwrap_or(0);
    let Some(p) = projections.get(primary) else { return rune::el() };
    let milestone = super::milestones::crossing(s, p);
    let current = snapshot.months_until(s.today) == 0;
    let description = if current { format!("Projected net worth over the next {}", years_word(years)) }
        else { format!("Projected net worth over {} from {}", years_word(years), snapshot.short()) };
    let mut chart = Plot::new("projections/chart", sym)
        .label(format!("{description}, {units}"))
        .shared_labels(point_labels(s, snapshot))
        .x_labels(time_labels(snapshot, years, width, current))
        .height(layout.size(216.0, 398.0))
        .forecast(primary, milestone.map(|m| m.month))
        .hovered(s.projections.hover)
        .on_hover(|s: &mut App, i| s.projections.hover = i);
    for (i, (scenario, projection)) in s.data.scenarios.iter().zip(projections).enumerate() {
        chart = chart.line(scenario.name.clone(), projection.points.iter().map(|t| t.net_worth).collect(), series_color(k, i));
    }
    let scenario = selected.map_or("Projected", |sc| sc.name.as_str());
    let end_year = snapshot.add_months(years as i32 * 12).year();
    let title = if s.todays_money() { format!("{scenario} net worth in {end_year}  \u{b7}  Today\u{2019}s money") } else { format!("{scenario} net worth in {end_year}") };
    let end = p.end().net_worth;
    let start = format!("Starting from {} on {}", p.start().net_worth.format_whole(sym), snapshot.short());
    let stat_width = if width >= 645.0 { width - 330.0 - 16.0 } else { width };
    let stat = col().min_w(0.0).gap(4.0)
        .child(text(title.clone()).font(theme::CARD_LABEL).color(k.c.text_muted)
            .role("heading").single_line().truncate().help_when_truncated(title))
        .child(headline(k, end, sym, stat_width, layout.size(theme::HEADLINE.size, 56.0)));
    let start_el = text(start).font(k.ty.small).color(k.c.text_muted).wrap().max_w(330.0);
    let head = if width >= 645.0 {
        row().w_full().gap(16.0).items_end().child(stat.w(0.0).grow(1.0)).child(start_el.pb(4.0))
    } else {
        col().w_full().gap(4.0).items_start().child(stat.w_full()).child(start_el)
    };
    let nominal_end = nominal.get(primary).map_or(end, |n| n.end().net_worth);
    let compact = width < 645.0;
    let words = super::inflation::sentence(s, nominal_end, end, compact);
    let switch = super::inflation::control(s, k, layer, "projections/todays-money");
    let note = if compact {
        col().w_full().gap(4.0).child(switch).child(text(words).font(k.ty.small).color(k.c.text_muted).wrap())
    } else {
        row().w_full().gap(16.0).items_center().child(switch)
            .child(text(words).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0).align(rune::Align::End))
    };
    let mut body = col().key("projections/net-worth").w_full().gap(12.0)
        .child(head).child(chart.build(k)).child(note);
    if let Some(stale) = stale(s, k, snapshot) { body = body.child(stale); }
    if let Some(w) = growing_debts(s, k, projections) { body = body.child(w); }
    body
}

/// What each month of a chart is called, for its readout and for assistive technology.
pub(super) fn point_labels(s: &App, snapshot: Date) -> std::rc::Rc<Vec<String>> {
    let (years, current) = (s.projections.horizon, snapshot.months_until(s.today) == 0);
    s.projections.labels_cache.get_or_compute((snapshot, years, current), || {
        (0..=years * 12).map(|m| {
            if m == 0 && current { "Now".into() }
            else if m == 0 { snapshot.short() }
            else { format!("{} · {}", snapshot.add_months(m as i32).month_year(), point_label(m)) }
        }).collect()
    })
}

/// Use the snapshot as the date of month zero everywhere, including
/// when the last recorded balances belong to a previous year.
pub(super) fn time_labels(snapshot: Date, years: u32, width: f32, current: bool) -> Vec<(usize, String)> {
    let (step, max_labels) = chart_plan(years);
    let mut months: Vec<u32> = if years <= 3 {
        let n = (years * 12 / step) as usize + 1;
        let limit = if width < 680.0 { max_labels.min(4) } else { max_labels };
        crate::ui::plot::every_nth(n, limit).map(|i| i as u32 * step).collect()
    } else {
        let count = if width < 690.0 { 4 } else { 6 };
        let stride = [1u32, 2, 5, 10].into_iter().find(|y| years / y < count).unwrap_or(10);
        (0..=years).step_by(stride as usize).map(|y| y * 12).collect()
    };
    // Custom lengths need a final label too. Drop a neighbour too
    // close to it, e.g. 10Y on an 11Y projection.
    if months.last() != Some(&(years * 12)) {
        let gap = 12 * years - months.last().copied().unwrap_or_default();
        if gap * (if width < 690.0 { 5 } else { 9 }) < 12 * years { months.pop(); }
        months.push(years * 12);
    }
    months.into_iter().map(|m| {
        let label = if m == 0 && !current { "Start".to_owned() }
            else if m == 0 || years <= 3 { point_label(m) }
            else { snapshot.add_months(m as i32).year().to_string() };
        (m as usize, label)
    }).collect()
}

pub(super) fn horizon_labels() -> Vec<String> {
    HORIZONS.iter().map(|y| format!("{y}Y")).chain(["Custom".to_owned()]).collect()
}

/// The horizon, at the end of the view row in `room` points: [`horizon_presets`], or a list of the
/// same where they don't fit. Under either, a bounded stepper for a custom one. Keep it open
/// while stepping through preset values on the way to another year.
pub(super) fn horizon(s: &App, k: &Kit, layer: &mut Vec<El>, room: f32) -> El {
    let years = s.projections.horizon;
    let least = theme::segments_width(k, &horizon_labels().iter().map(String::as_str).collect::<Vec<_>>());
    let presets = if least <= room { horizon_presets(s, k, room.min(320.0)) } else { horizon_list(s, k, layer) };
    let scope = col().key("projections/horizon-scope").items_end().gap(4.0).child(presets);
    if !horizon_is_custom(s) { return scope; }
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
    scope.child(stepper)
}

fn horizon_is_custom(s: &App) -> bool {
    s.projections.custom_horizon || !HORIZONS.contains(&s.projections.horizon)
}

/// Takes a preset by its place, or past the last one opens the stepper.
fn pick_horizon(s: &mut App, i: usize, tx: &mut Tx) {
    s.projections.custom_horizon = i == HORIZONS.len();
    if let Some(y) = HORIZONS.get(i) {
        s.set_projection_horizon(*y);
        return;
    }
    let focus = if s.projections.horizon > 1 { "projections/horizon-less" } else { "projections/horizon-more" };
    tx.focus_when_shown(focus, true);
}

fn horizon_presets(s: &App, k: &Kit, width: f32) -> El {
    let preset = HORIZONS.iter().position(|y| *y == s.projections.horizon);
    let picked = if horizon_is_custom(s) { Some(HORIZONS.len()) } else { preset };
    let mut presets = SegmentedControl::new(&horizon_labels(), picked).label("Horizon").width(Some(width)).scrolls(false).on_pick_now(pick_horizon);
    for (i, y) in HORIZONS.iter().enumerate() { presets = presets.help(i, years_word(*y)); }
    presets.build(&theme::segments(k)).key("projections/horizon-presets")
}

/// The room the list of horizons needs, with the stepper under it.
pub(super) const HORIZON_ROOM: f32 = 124.0;

fn horizon_list(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let options: Vec<SelectOption> = HORIZONS.iter().map(|y| SelectOption::new(y.to_string(), years_word(*y))).chain([SelectOption::new("custom", "Custom")]).collect();
    let current = if horizon_is_custom(s) { "custom".to_owned() } else { s.projections.horizon.to_string() };
    Select::options("projections/horizon-list", &options).label("Horizon").current(Some(&current)).current_label(Some(years_word(s.projections.horizon)))
        .open_state(&s.projections.horizon_menu, |s: &mut App| &mut s.projections.horizon_menu)
        .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
            let at = HORIZONS.iter().position(|y| y.to_string() == id).unwrap_or(HORIZONS.len());
            pick_horizon(s, at, tx);
            tx.instant();
        })
        .build(k, layer).h(32.0).w(k.text_size(96.0)).px(8.0).justify_end()
}

/// A nudge when the projection's starting balances are three months old or more.
pub(super) fn stale(s: &App, k: &Kit, snapshot: Date) -> Option<El> {
    let age = snapshot.months_until(s.today);
    (age >= 3).then(|| {
        row()
            .key("projections/stale")
            .gap(4.0)
            .items_center()
            .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(
                text(format!("Those balances are {age} months old. Update them on Net worth for a truer starting point."))
                    .font(k.ty.caption())
                    .color(k.c.text_base)
                    .wrap()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            )
            .child(buttons::row_edit("Update balances").on_press(crate::menu::update_balances).build(k).key("projections/stale-update"))
    })
}

/// A warning listing every debt whose payment doesn't cover its interest, by scenario.
fn growing_debts(s: &App, k: &Kit, projections: &[Projection]) -> Option<El> {
    if s.hide_amounts {
        return None;
    }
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
             Raise the payment in Assumptions to see it paid off.",
            lines.join("; ")
        ))
        .build(k)
        .key("projections/growing-debts");
    Some(callout)
}

/// `A`, `A and B`, `A, B and C`.
pub(super) fn join(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
