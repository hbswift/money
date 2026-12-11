//! The milestone table: each scenario's projected net worth at milestone years, with the
//! starting figures above for reference, and assets and liabilities on request.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, SegmentedControl};

use crate::app::App;
use crate::model::projection::{Projection, milestone_years};
use crate::model::{Money, Totals};
use crate::ui::{MoneyText, section, series_color};

const YEAR_W: f32 = 120.0;

pub fn build(s: &App, k: &Kit, projections: &[Projection]) -> El {
    let ui = &s.projections;
    let toggle = SegmentedControl::new(&["Net worth", "Breakdown"], Some(usize::from(ui.breakdown)))
        .label("Milestone detail")
        .fit()
        .help(1, "Show assets and liabilities too")
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.projections.breakdown = i == 1)
        .build(k)
        .key("projections/breakdown");
    let Some(first) = projections.first() else { return el() };
    // Many scenarios share the width: switch to short amounts ($1.2M) past four.
    let compact = projections.len() > 4;
    let names = s.data.scenarios.iter().enumerate().map(|(i, sc)| {
        row()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(6.0)
            .items_center()
            .justify_end()
            .child(el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i)))
            .child(text(sc.name.clone()).font(k.ty.small_medium).color(k.c.text_muted).single_line().shrink().truncate())
    });
    let head = row()
        .w_full()
        .gap(12.0)
        .pb(6.0)
        .pr(8.0)
        .child(text("Year").font(k.ty.small_medium).color(k.c.text_muted).w(YEAR_W))
        .children(names);
    let today = s.today;
    let start = first.start();
    let now = row()
        .key("projections/milestone-now")
        .w_full()
        .gap(12.0)
        .py(8.0)
        .pr(8.0)
        .fill(k.c.hover)
        .radius(k.radius.md)
        .label(format!("Now: net worth {}", start.net_worth.format_whole(s.symbol())))
        .child(year_label(k, "Now", &format!("{} {}", today.month_short(), today.year()), ui.breakdown))
        .children(projections.iter().map(|_| cell(s, k, start, ui.breakdown, compact, true)));
    let rows = milestone_years(ui.horizon).into_iter().map(|y| {
        let when = today.add_months(y as i32 * 12).year().to_string();
        let label = if y == 1 { "1 year".to_owned() } else { format!("{y} years") };
        let summary: Vec<String> = s
            .data
            .scenarios
            .iter()
            .zip(projections)
            .map(|(sc, p)| format!("{} {}", sc.name, p.at_year(y).net_worth.format_whole(s.symbol())))
            .collect();
        row()
            .key(format!("projections/milestone-{y}"))
            .w_full()
            .gap(12.0)
            .py(8.0)
            .pr(8.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .label(format!("In {label} ({when}): {}", summary.join(", ")))
            .child(year_label(k, &label, &when, ui.breakdown))
            .children(projections.iter().map(|p| cell(s, k, p.at_year(y), ui.breakdown, compact, false)))
    });
    let body = col().w_full().child(head).child(now).children(rows);
    section(k, "projections/milestones", "Milestones", Some(toggle), body)
}

/// The row's heading: when, and with the breakdown, what its second and third lines are (once
/// here rather than in every cell).
fn year_label(k: &Kit, label: &str, when: &str, breakdown: bool) -> El {
    let caption = |t: &str, c| text(t.to_owned()).font(k.ty.caption()).color(c).single_line();
    let mut c = col().w(YEAR_W).px(8.0);
    if breakdown {
        c = c
            .child(
                row()
                    .gap(6.0)
                    .items_baseline()
                    .child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line())
                    .child(caption(when, k.c.text_muted)),
            )
            .child(caption("Assets", k.c.text_faint))
            .child(caption("Liabilities", k.c.text_faint));
    } else {
        c = c
            .child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line())
            .child(caption(when, k.c.text_muted));
    }
    c
}

/// A scenario's figures at one milestone; the starting row is muted.
fn cell(s: &App, k: &Kit, t: Totals, breakdown: bool, compact: bool, start: bool) -> El {
    let sym = s.symbol();
    let amount = |m: Money, small: bool| {
        let mut x = MoneyText::new(m, sym);
        x = if compact { x.compact() } else { x.whole() };
        x = if small { x.style(k.ty.caption()).muted() } else { x.style(k.ty.ui_medium) };
        if start {
            x = x.muted();
        }
        x.build(k)
    };
    let mut c = col().grow(1.0).w(0.0).min_w(0.0).items_end().child(amount(t.net_worth, false));
    if breakdown {
        c = c.child(amount(t.assets, true)).child(amount(t.liabilities, true));
    }
    c
}
