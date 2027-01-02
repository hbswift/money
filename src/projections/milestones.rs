//! Milestones: each scenario's projected net worth at the milestone years (a column each),
//! with its assets and liabilities under it, and where it starts in the heading.
//!
//! Keys: `projections/milestones`; a year's column heading `projections/milestone-{years}`; a
//! scenario's rows `projections/milestone-scenario-{id}`.

use rune::{Align, El, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::projection::{Projection, milestone_years};
use crate::model::{Date, Money, Totals};
use crate::ui::theme::{SECTION_TITLE, tabular};
use crate::ui::{MoneyText, card, icons, series_color, theme};

const NAME_W: f32 = 150.0;
const PAD: f32 = crate::ui::SECTION_PAD;
const GAP: f32 = 8.0;
/// The least a column can be for compact figures (`$1.21M`) to stay apart.
const FIGURE_W: f32 = 46.0;

/// Whether `columns` milestone years fit in a card `width` wide without their figures
/// touching. When they don't (long horizons have up to six), the card takes the full width.
pub fn fits(columns: usize, width: f32, symbol: &str) -> bool {
    // `FIGURE_W` is for a one-character symbol; each further character adds about its width.
    let figure = FIGURE_W + 8.0 * symbol.chars().count().saturating_sub(1) as f32;
    width >= NAME_W + 2.0 * PAD + columns as f32 * (figure + GAP)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Crossing {
    pub amount: Money,
    pub month: usize,
}

/// The first month the projection reaches the quick question's target (B5's milestone chip
/// is B6's question: the amount typed in Goals, or the chip's, or a million). Look at actual
/// monthly balances. An annual interpolation can be wrong when contributions change at
/// payoff or the scenario later declines.
pub(super) fn crossing(s: &App, p: &Projection) -> Option<Crossing> {
    let amount = target(s)?;
    let month = p.points.iter().position(|t| t.net_worth >= amount)?;
    Some(Crossing { amount, month })
}

/// The quick question's target, the one the Goals view asks about.
pub(super) fn target(s: &App) -> Option<Money> {
    super::goals::quick_target(s)
}

pub fn summary(s: &App, k: &Kit, projections: &[Projection], start: Date) -> El {
    let Some(sc) = s.edited_scenario() else { return el() };
    let Some(selected) = projections.iter().find(|p| p.scenario == sc.id) else { return el() };
    let by_year = s.projections.by_year;
    let title = if by_year { "Year by year" } else { "Projected milestones" };
    let label = if by_year { "Projected milestones" } else { "Year by year" };
    let toggle = row().key("projections/by-year").items_center().gap(4.0)
        .role("button").label(label).focusable(true).press_on_return()
        .cursor(rune::Cursor::Pointer).radius(k.radius.sm).hover_fill(k.c.hover)
        .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.projections.by_year = !s.projections.by_year))
        .child(text(label).font(k.ty.ui_medium).color(k.c.text_accent))
        .child(icon(if by_year { &icons::CHEVRON_LEFT } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.text_accent));
    let head = row().w_full().h(32.0).items_center().child(text(title).font(SECTION_TITLE)
        .color(k.c.text_base).role("heading").grow(1.0)).child(k.focus_ring(toggle, 2.0, 2.0));
    let mut body = col().key("projections/milestone-overview").min_w(0.0).child(head);
    if by_year {
        return body.child(annual(s, k, selected, start, &sc.name));
    }
    let mut years = vec![1];
    if selected.years() > 1 { years.push(selected.years().min(5)); }
    let labels = years.iter().map(|y| {
        let year = start.add_months(12 * *y as i32).year();
        text(year.to_string()).font(k.ty.small_medium).color(k.c.text_muted).w(96.0).align(Align::End)
    });
    let line = || row().w_full().px(4.0).gap(8.0);
    body = body.child(line().h(32.0).pb(8.0).items_end()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("Scenario").font(k.ty.small_medium).color(k.c.text_muted).grow(1.0)).children(labels));
    for (i, (scenario, p)) in s.data.scenarios.iter().zip(projections).enumerate() {
        let id = scenario.id;
        let active = id == sc.id;
        let row = line().key(format!("projections/scenario-{id}")).h(super::ROW_HEIGHT).items_center()
            .role("button").label(format!("Edit {} assumptions", scenario.name)).focusable(true)
            .a11y_selected(active).press_on_return().hover(k.c.hover).cursor(rune::Cursor::Pointer)
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.select_scenario(id)))
            .child(el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i)))
            .child(text(scenario.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate()
                .help_when_truncated(scenario.name.clone()).grow(1.0).min_w(0.0).w(0.0))
            .children(years.iter().map(|y| {
                let m = p.at_year(*y).net_worth;
                let style = tabular(k.ty.ui_medium);
                let full = m.format_whole(s.money_fmt());
                let value = MoneyText::new(m, s.money_fmt()).whole().style(style);
                let value = if rune::text::measure(&full, &[], style, None).0 > 94.0 { value.compact() } else { value };
                value.build(k).w(96.0).help(m.format(s.money_fmt()))
            }));
        let row = if active { row.fill(theme::selected(k)) } else { row };
        let row = theme::row_rule(k, row, i + 1 == projections.len());
        body = body.child(k.focus_ring(crate::ui::describe_row(row), 2.0, 2.0));
    }
    if let Some(amount) = target(s) {
        let hit = selected.points.iter().position(|t| t.net_worth >= amount);
        let fmt = s.money_fmt();
        let target = if fmt.is_hidden() {
            crate::model::MASK.to_owned()
        } else if amount == Money::from_units(1_000_000) {
            format!("{}1 million", s.currency_symbol())
        } else {
            amount.format_whole(fmt)
        };
        // B5: "Future dollars" in a dollar book, "Future amounts" in any other.
        let units = if s.todays_money() { "Today\u{2019}s money" } else if s.currency_symbol().contains('$') { "Future dollars" } else { "Future amounts" };
        let time = format!("{}  \u{b7}  {units}", sc.name);
        let (label, named) = if fmt.is_hidden() {
            (format!("{target} target"), format!("{}, {target} target, {units}", sc.name))
        } else {
            let label = match hit {
                Some(0) => format!("{target} reached"),
                Some(m) => {
                    let at = start.add_months(m as i32);
                    format!("{target} in {} {}", at.month_long(), at.year())
                }
                None => format!("{target} not reached in {}", super::years_word(selected.years())),
            };
            let named = match hit {
                Some(_) => format!("{} first reaches {}, {units}", sc.name, label),
                None => format!("{}, {label}, {units}", sc.name),
            };
            (label, named)
        };
        let goal = amount;
        body = body.child(k.focus_ring(row().key("projections/crossing").w_full().mt(12.0).padding(12.0).min_h(64.0)
            .items_center().gap(12.0).radius(k.radius.lg).fill(theme::tint(k))
            .role("button").label(named).focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.open_quick_goal(goal)))
            .child(col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
                .child(text(label).font(k.ty.ui_medium).color(k.c.text_base).wrap())
                .child(text(time).font(k.ty.small).color(k.c.text_muted).wrap()))
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)), 2.0, 2.0));
    }
    body
}

fn annual(s: &App, k: &Kit, p: &Projection, start: Date, name: &str) -> El {
    let mut table = col().w_full().pt(8.0)
        .child(text(name.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).wrap());
    let line = || row().w_full().gap(4.0).min_h(32.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
    let title = |l| text(l).font(k.ty.small).color(k.c.text_muted);
    table = table.child(line().child(title("Year").w(40.0)).children(["Assets", "Liabilities", "Net worth"].map(|l|
        title(l).align(Align::End).w(0.0).grow(1.0)
    )));
    for y in 1..=p.years() {
        let t = p.at_year(y);
        let value = |m: Money, debt| {
            let v = MoneyText::new(m, s.money_fmt()).compact().style(k.ty.small_medium);
            if debt { v.owed() } else { v }.build(k).w(0.0).grow(1.0).truncate()
                .help(if debt { crate::ui::owed_words_whole(m, s.money_fmt()) } else { m.format(s.money_fmt()) })
        };
        let year = start.add_months(y as i32 * 12).year();
        table = table.child(line().key(format!("projections/annual-{y}"))
            .child(text(year.to_string()).font(k.ty.small_medium).color(k.c.text_muted).w(40.0))
            .child(value(t.assets, false)).child(value(t.liabilities, true)).child(value(t.net_worth, false)));
    }
    table
}

pub fn build(s: &App, k: &Kit, projections: &[Projection], snapshot: Date, width: f32) -> El {
    let Some(first) = projections.first() else { return el() };
    let sym = s.money_fmt();
    let years = milestone_years(s.projections.horizon);
    let current = snapshot.months_until(s.today) == 0;
    let name_width = if fits(years.len(), width, s.currency_symbol()) { NAME_W } else { 103.0 };
    let start = first.start().net_worth.format_whole(sym);
    let (shown, said) = if current { (format!("Now {start}"), format!("Now: net worth {start}")) }
        else { (format!("{} · {start}", snapshot.month_year()), format!("{}: net worth {start}", snapshot.short())) };
    let head = row()
        .w_full()
        .px(PAD)
        .pt(16.0)
        .pb(8.0)
        .items_center()
        .child(text("Assets and liabilities").font(SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(
            text(shown)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .key("projections/milestone-now")
                .label(said),
        );
    let columns = years.iter().map(|y| {
        let at = snapshot.add_months(*y as i32 * 12);
        let span = super::years_word(*y);
        let label = if current { format!("In {span} ({})", at.year()) }
            else { format!("{} ({span} from start)", at.month_year()) };
        let summary: Vec<String> = s
            .data
            .scenarios
            .iter()
            .zip(projections)
            .map(|(sc, p)| format!("{} {}", sc.name, p.at_year(*y).net_worth.format_whole(sym)))
            .collect();
        text(at.year().to_string())
            .key(format!("projections/milestone-{y}"))
            .label(format!("{label}: {}", summary.join(", ")))
            .font(k.ty.small)
            .color(k.c.text_muted)
            .grow(1.0)
            .w(0.0)
            .align(rune::Align::End)
    });
    let header = row()
        .w_full()
        .px(PAD)
        .pb(4.0)
        .gap(GAP)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("Scenario").font(k.ty.small_medium).color(k.c.text_muted).w(name_width))
        .children(columns);
    // `owed`: the liabilities' line, where a total below zero is a credit and not a loss.
    let figure = |m: Money, style: TextStyle, muted: bool, owed: bool| {
        let t = MoneyText::new(m, sym).compact().style(tabular(style));
        let t = if owed { t.owed() } else { t };
        if muted { t.muted() } else { t }.build(k).grow(1.0).w(0.0).truncate().help(m.format(sym))
    };
    let mut body = card(k).key("projections/milestones").min_w(0.0).child(head).child(header);
    let n = projections.len();
    for (i, (sc, p)) in s.data.scenarios.iter().zip(projections).enumerate() {
        let at: Vec<Totals> = years.iter().map(|y| p.at_year(*y)).collect();
        let name = row()
            .w(name_width)
            .gap(8.0)
            .items_center()
            .child(el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i)))
            .child(text(sc.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0));
        let top = row().w_full().h(32.0).gap(GAP).items_center().child(name).children(at.iter().map(|t| figure(t.net_worth, k.ty.ui_medium, false, false)));
        let sub = |label: &str, pick: fn(&Totals) -> Money, owed: bool| {
            row()
                .w_full()
                .h(24.0)
                .gap(GAP)
                .items_center()
                .child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted).w(name_width).pl(16.0))
                .children(at.iter().map(|t| figure(pick(t), k.ty.small, true, owed)))
        };
        let block = col()
            .key(format!("projections/milestone-scenario-{}", sc.id))
            .w_full()
            .px(PAD)
            .py(4.0)
            .child(top)
            .child(sub("Assets", |t| t.assets, false))
            .child(sub("Liabilities", |t| t.liabilities, true));
        body = body.child(theme::row_rule(k, block, i + 1 == n));
    }
    body
}
