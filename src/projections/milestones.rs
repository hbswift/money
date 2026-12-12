//! Milestones: each scenario's projected net worth at the milestone years (a column each),
//! with its assets and liabilities under it, and where it starts in the heading.
//!
//! Keys: `projections/milestones`; a year's column heading `projections/milestone-{years}`; a
//! scenario's rows `projections/milestone-scenario-{id}`.

use rune::{El, TextStyle, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::projection::{Projection, milestone_years};
use crate::model::{Money, Totals};
use crate::ui::theme::{SECTION_TITLE, tabular};
use crate::ui::{MoneyText, card, series_color};

const NAME_W: f32 = 150.0;
const PAD: f32 = 20.0;
const GAP: f32 = 10.0;
/// The least a column can be for compact figures (`$1.21M`) to stay apart.
const FIGURE_W: f32 = 46.0;

/// Whether `columns` milestone years fit in a card `width` wide without their figures
/// touching. When they don't (long horizons have up to six), the card takes the full width.
pub fn fits(columns: usize, width: f32, symbol: &str) -> bool {
    // `FIGURE_W` is for a one-character symbol; each further character adds about its width.
    let figure = FIGURE_W + 8.0 * symbol.chars().count().saturating_sub(1) as f32;
    width >= NAME_W + 2.0 * PAD + columns as f32 * (figure + GAP)
}

pub fn build(s: &App, k: &Kit, projections: &[Projection]) -> El {
    let Some(first) = projections.first() else { return el() };
    let sym = s.symbol();
    let years = milestone_years(s.projections.horizon);
    let today = s.today;
    let start = first.start();
    let head = row()
        .w_full()
        .px(PAD)
        .pt(16.0)
        .pb(8.0)
        .items_center()
        .child(text("Milestones").font(SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(
            text(format!("Now {}", start.net_worth.format_whole(sym)))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .key("projections/milestone-now")
                .label(format!("Now: net worth {}", start.net_worth.format_whole(sym))),
        );
    let columns = years.iter().map(|y| {
        let when = today.add_months(*y as i32 * 12).year();
        let label = if *y == 1 { "1 year".to_owned() } else { format!("{y} years") };
        let summary: Vec<String> = s
            .data
            .scenarios
            .iter()
            .zip(projections)
            .map(|(sc, p)| format!("{} {}", sc.name, p.at_year(*y).net_worth.format_whole(sym)))
            .collect();
        text(when.to_string())
            .key(format!("projections/milestone-{y}"))
            .label(format!("In {label} ({when}): {}", summary.join(", ")))
            .font(k.ty.small)
            .color(k.c.text_muted)
            .grow(1.0)
            .w(0.0)
            .align(rune::Align::End)
    });
    let header = row()
        .w_full()
        .px(PAD)
        .pb(6.0)
        .gap(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("Scenario").font(k.ty.small).color(k.c.text_muted).w(NAME_W))
        .children(columns);
    // `owed`: the liabilities' line, where a total below zero is a credit and not a loss.
    let figure = |m: Money, style: TextStyle, muted: bool, owed: bool| {
        let t = MoneyText::new(m, sym).compact().style(tabular(style));
        let t = if owed { t.owed() } else { t };
        if muted { t.muted() } else { t }.build(k).grow(1.0).w(0.0)
    };
    let mut body = card(k).key("projections/milestones").min_w(0.0).child(head).child(header);
    let n = projections.len();
    for (i, (sc, p)) in s.data.scenarios.iter().zip(projections).enumerate() {
        let at: Vec<Totals> = years.iter().map(|y| p.at_year(*y)).collect();
        let name = row()
            .w(NAME_W)
            .gap(8.0)
            .items_center()
            .child(el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i)))
            .child(text(sc.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0));
        let top = row().w_full().h(30.0).gap(10.0).items_center().child(name).children(at.iter().map(|t| figure(t.net_worth, k.ty.ui_medium, false, false)));
        let sub = |label: &str, pick: fn(&Totals) -> Money, owed: bool| {
            row()
                .w_full()
                .h(22.0)
                .gap(10.0)
                .items_center()
                .child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted).w(NAME_W).pl(16.0))
                .children(at.iter().map(|t| figure(pick(t), k.ty.small, true, owed)))
        };
        let mut block = col()
            .key(format!("projections/milestone-scenario-{}", sc.id))
            .w_full()
            .px(PAD)
            .py(6.0)
            .child(top)
            .child(sub("Assets", |t| t.assets, false))
            .child(sub("Liabilities", |t| t.liabilities, true));
        if i + 1 < n {
            block = block.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
        }
        body = body.child(block);
    }
    body
}
