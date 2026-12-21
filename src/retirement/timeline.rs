//! Savings at each birthday, including the end of the last tested year.

use rune::{El, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::retire::Plan;
use crate::ui::{plot::Plot, theme};

/// Give both ends and the retirement age priority over periodic ticks.
fn ages(first: u32, years: usize, transition: usize, width: f32) -> Vec<(usize, String)> {
    let dx = (width - 64.0).max(1.0) / years.max(1) as f32;
    let stride = [1, 2, 5, 10, 20, 25, 50].into_iter()
        .find(|n| *n as f32 * dx >= 56.0).unwrap_or(50);
    let clear = |i: usize| i as f32 * dx >= 56.0 && (years - i) as f32 * dx >= 29.0;
    let show_at = transition == 0 || transition == years || clear(transition);
    let mut labels = vec![];
    for i in 0..=years {
        let age = first + i as u32;
        if i == 0 {
            labels.push((i, format!("Age {age}")));
        } else if i == years || (i == transition && show_at)
            || (age.is_multiple_of(stride) && clear(i) && (!show_at || i.abs_diff(transition) as f32 * dx >= 32.0))
        {
            labels.push((i, age.to_string()));
        }
    }
    labels
}

pub(super) fn build(s: &App, k: &Kit, plan: &Plan, width: f32, height: f32) -> El {
    let n = plan.rows.len();
    let at = plan.years_to_retire as usize;
    let first = plan.rows.first().and_then(|r| r.ages.first()).copied().unwrap_or_default();
    let couple = s.retirement_preview().people.len() > 1;
    let title = if couple { format!("Both retired · {}", s.today.year() + at as i32) }
        else { format!("Retire at {}", first + at as u32) };
    let labels = (0..=n).map(|i| {
        let year = s.today.year() + i as i32;
        let ages = s.retirement_preview().people.iter().map(|p| (year - p.born).max(0).to_string()).collect::<Vec<_>>().join(" & ");
        format!("{year}, age {ages}")
    });
    let values = plan.rows.iter().map(|y| y.start).chain([plan.left()]).collect();
    let (blue, violet) = (theme::blue(k), theme::pair(k, "#9364f5", "#bd9aff"));
    let plot = Plot::new("retirement/chart", s.symbol())
        .label("Savings each year, in today’s money")
        .labels(labels).line("Savings", values, blue).phases(at, title, violet)
        .x_labels(ages(first, n, at, width)).height(height)
        .hovered(s.retirement.hover)
        .on_hover(|s: &mut App, i| s.retirement.hover = i)
        .build(k);
    let label = |t| text(t).font(k.ty.small).color(k.c.text_muted).single_line();
    let key = |t, ink| row().gap(6.0).items_center().child(el().size(8.0, 8.0).radius(4.0).fill(ink)).child(label(t));
    let units = if s.data.settings.currency_code == "USD" { "In today’s dollars" } else { "In today’s money" };
    let legend = row().w_full().items_center().gap(14.0)
        .children((at > 0).then(|| key("Saving", blue)))
        .children((at < n).then(|| key("Drawing down", violet)))
        .child(el().grow(1.0)).child(label(units));
    col().w_full().gap(5.0).child(col().w_full().pr(8.0).child(plot)).child(legend)
}
