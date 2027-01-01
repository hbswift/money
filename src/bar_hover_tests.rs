//! Bar charts keep every bar, segment, tick, value label, axis label and overlay stationary and
//! fully opaque while the pointer or keyboard focus enters, moves across, sweeps fast over, or
//! leaves the chart.

use rune::{ElementInfo, Key, KeyEvent, Runtime};

use crate::app::{App, Route};
use crate::expenses::View as ExpensesView;
use crate::model::household;
use crate::model::spending_trend::TrendCategory;
use crate::networth::{SavedView, Tab as NetWorthTab};
use crate::testutil::{DT, boxed_runtime, frames};

#[derive(Clone, Debug)]
struct Part {
    kind: &'static str,
    text: Option<String>,
    rect: [f32; 4],
}

fn rect_close(a: [f32; 4], b: [f32; 4], eps: f32) -> bool {
    (0..4).all(|i| (a[i] - b[i]).abs() <= eps)
}

fn sort_parts(parts: &mut [Part]) {
    parts.sort_by(|a, b| {
        a.kind
            .cmp(b.kind)
            .then_with(|| a.text.cmp(&b.text))
            .then_with(|| a.rect[0].total_cmp(&b.rect[0]))
            .then_with(|| a.rect[1].total_cmp(&b.rect[1]))
            .then_with(|| a.rect[2].total_cmp(&b.rect[2]))
            .then_with(|| a.rect[3].total_cmp(&b.rect[3]))
    });
}

struct ChartPaths {
    root_prefix: String,
    plot_path: String,
    bars_prefix: String,
    overlay_path: String,
}

impl ChartPaths {
    fn of(rt: &Runtime<App>, root_key: &str, plot_key: &str) -> Self {
        let elems = rt.elements();
        let root_path = elems
            .iter()
            .find(|e| e.key.as_deref() == Some(root_key))
            .unwrap_or_else(|| panic!("missing root key {root_key}"))
            .path
            .clone();
        let plot_path = elems
            .iter()
            .find(|e| e.key.as_deref() == Some(plot_key))
            .unwrap_or_else(|| panic!("missing plot key {plot_key}"))
            .path
            .clone();
        ChartPaths {
            root_prefix: format!("{root_path}/"),
            bars_prefix: format!("{plot_path}/bars/"),
            overlay_path: format!("{plot_path}/overlay"),
            plot_path,
        }
    }

    fn is_visual(&self, e: &ElementInfo) -> bool {
        e.path.starts_with(&self.bars_prefix)
            || e.path == self.overlay_path
            || (e.path.starts_with(&self.root_prefix) && e.path.split('/').any(|seg| seg == "x-axis"))
    }
}

fn rel_rect(r: [f32; 4], origin: [f32; 4]) -> [f32; 4] {
    [r[0] - origin[0], r[1] - origin[1], r[2], r[3]]
}

fn plot_rects(elems: &[ElementInfo], paths: &ChartPaths) -> ([f32; 4], [f32; 4]) {
    let p = elems
        .iter()
        .find(|e| e.path == paths.plot_path)
        .unwrap_or_else(|| panic!("missing plot element {}", paths.plot_path));
    (p.rect, p.target)
}

/// Identifies painted bars, ticks, value/axis labels, and the overlay canvas (excluding the
/// translucent hover/selection highlight tint, whose fill alpha is at most 0.11).
fn is_tracked_part(e: &ElementInfo, include_x_labels: bool, include_value_labels: bool) -> Option<&'static str> {
    if e.key.as_deref() == Some("overlay") {
        return Some("overlay");
    }
    if e.text.is_some() {
        let is_x = e.path.split('/').any(|seg| seg == "x-axis");
        if is_x && !include_x_labels {
            return None;
        }
        if !is_x && !include_value_labels {
            return None;
        }
        return Some(if is_x { "x-label" } else { "value-label" });
    }
    if e.fill.a > 0.15 {
        return Some("bar");
    }
    None
}

/// Whether an exiting element is at most the translucent highlight tint.
fn is_highlight_tint(e: &ElementInfo) -> bool {
    e.text.is_none()
        && e.key.as_deref() != Some("overlay")
        && e.fill.a > 0.0
        && e.fill.a <= 0.12
}

fn snapshot_parts(
    rt: &Runtime<App>,
    paths: &ChartPaths,
    include_x_labels: bool,
    include_value_labels: bool,
) -> (Vec<Part>, [f32; 4]) {
    let elems = rt.elements();
    let (plot_rect, _) = plot_rects(&elems, paths);
    let mut parts: Vec<Part> = elems
        .into_iter()
        .filter(|e| paths.is_visual(e))
        .filter_map(|e| {
            let kind = is_tracked_part(&e, include_x_labels, include_value_labels)?;
            Some(Part { kind, text: e.text, rect: rel_rect(e.rect, plot_rect) })
        })
        .collect();
    sort_parts(&mut parts);
    (parts, plot_rect)
}

#[allow(clippy::too_many_arguments)]
fn assert_frame_steady(
    rt: &Runtime<App>,
    paths: &ChartPaths,
    baseline: &[Part],
    fixed_plot: Option<[f32; 4]>,
    include_x_labels: bool,
    include_value_labels: bool,
    what: &str,
    frame: usize,
) {
    if let Some(warnings) = rt.key_warnings() {
        let shifts: Vec<&String> = warnings.iter().filter(|w| w.contains("unkeyed sibling shift")).collect();
        assert!(shifts.is_empty(), "{what} frame {frame}: unkeyed sibling shift warnings: {shifts:?}");
    }

    let elems = rt.elements();
    let (plot_rect, plot_target) = plot_rects(&elems, paths);
    if let Some(want_plot) = fixed_plot {
        assert!(
            rect_close(plot_rect, want_plot, 0.25),
            "{what} frame {frame}: plot moved (got {plot_rect:?}, want {want_plot:?})"
        );
    }

    let mut live: Vec<Part> = Vec::new();
    for e in elems {
        if !paths.is_visual(&e) {
            continue;
        }
        if e.exiting && !is_highlight_tint(&e) {
            panic!(
                "{what} frame {frame}: non-highlight element exiting: path={} key={:?} rect={:?} target={:?} opacity={:.3} fill={:?} text={:?}",
                e.path, e.key, e.rect, e.target, e.opacity, e.fill, e.text
            );
        }
        let Some(kind) = is_tracked_part(&e, include_x_labels, include_value_labels) else {
            continue;
        };
        assert!(
            !e.exiting,
            "{what} frame {frame}: tracked {kind} is exiting: path={} text={:?} rect={:?} opacity={:.3}",
            e.path, e.text, e.rect, e.opacity
        );
        assert!(
            (e.opacity - 1.0).abs() < 1e-3,
            "{what} frame {frame}: tracked {kind} is not opaque (opacity={:.3}): path={} text={:?} rect={:?}",
            e.opacity, e.path, e.text, e.rect
        );
        let rel = rel_rect(e.rect, plot_rect);
        let rel_t = rel_rect(e.target, plot_target);
        assert!(
            rect_close(rel, rel_t, 0.25),
            "{what} frame {frame}: tracked {kind} moved/springing (rel={rel:?} target={rel_t:?}): path={} text={:?}",
            e.path, e.text
        );
        live.push(Part { kind, text: e.text, rect: rel });
    }
    sort_parts(&mut live);
    assert_eq!(
        live.len(),
        baseline.len(),
        "{what} frame {frame}: chart part count changed (got {}, expected {})\nlive: {live:?}\nbaseline: {baseline:?}",
        live.len(),
        baseline.len()
    );
    for (got, want) in live.iter().zip(baseline) {
        assert!(
            got.kind == want.kind && got.text == want.text && rect_close(got.rect, want.rect, 0.25),
            "{what} frame {frame}: chart part mismatch:\n  got:  {got:?}\n  want: {want:?}"
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn step_and_check(
    rt: &mut Runtime<App>,
    n: usize,
    paths: &ChartPaths,
    baseline: &[Part],
    fixed_plot: Option<[f32; 4]>,
    include_x_labels: bool,
    include_value_labels: bool,
    what: &str,
) {
    for f in 0..n {
        rt.frame(DT);
        assert_frame_steady(rt, paths, baseline, fixed_plot, include_x_labels, include_value_labels, what, f);
    }
}

fn center_of(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    rt.find(key).unwrap_or_else(|| panic!("{key} should be on screen"))
}

fn start_runtime(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime(app);
    rt.enable_key_warnings();
    rt.frame(0.0);
    frames(&mut rt, 30);
    rt
}

#[test]
fn spending_month_bars_stay_steady_across_hover_and_focus() {
    let mut rt = start_runtime(App::scene(household::household(), Route::Expenses));
    let paths = ChartPaths::of(&rt, "expenses/monthly", "expenses/monthly-plot");
    let (baseline, plot_rect) = snapshot_parts(&rt, &paths, true, true);
    assert!(baseline.iter().filter(|p| p.kind == "bar").count() >= 12, "expected spending bars");
    assert_eq!(baseline.iter().filter(|p| p.kind == "x-label").count(), 12, "expected 12 month labels");

    // Enter Mar, then move across Apr -> May -> Jun slowly through each full transition.
    for i in [2usize, 3, 4, 5] {
        let (x, y) = center_of(&rt, &format!("expenses/monthly-band-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, &format!("spending hover band-{i}"));
        assert_eq!(rt.state.expenses.hover, Some(i));
    }

    // Move quickly across several bars (1-2 frames each), then let settle.
    for i in [6usize, 7, 8, 9, 10, 4, 1] {
        let (x, y) = center_of(&rt, &format!("expenses/monthly-band-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 2, &paths, &baseline, Some(plot_rect), true, true, &format!("spending fast sweep band-{i}"));
    }
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "spending fast sweep settle");

    // Leave the chart completely.
    rt.pointer_move(1.0, 1.0);
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "spending leave chart");
    assert_eq!(rt.state.expenses.hover, None);

    // Move keyboard focus across bars and then clear focus.
    for i in [2usize, 3, 4] {
        let key = format!("expenses/monthly-band-{i}");
        rt.update(move |_, tx| tx.focus(key, true));
        step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, &format!("spending focus band-{i}"));
        assert_eq!(rt.state.expenses.focused_month, Some(i));
    }
    rt.update(|_, tx| tx.blur());
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "spending blur");
    assert_eq!(rt.state.expenses.focused_month, None);
}

#[test]
fn trends_month_bars_stay_steady_across_hover_focus_and_selection() {
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc = app.data.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    app.set_expenses_view(ExpensesView::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    let mut rt = start_runtime(app);

    let paths = ChartPaths::of(&rt, "expenses/trends/monthly", "expenses/trends/monthly-plot");
    let (baseline, plot_rect) = snapshot_parts(&rt, &paths, true, true);
    assert!(baseline.iter().any(|p| p.kind == "overlay"), "expected 3-month rolling-average overlay");
    assert_eq!(baseline.iter().filter(|p| p.kind == "value-label").count(), 1, "expected selected value label");
    assert!(baseline.iter().filter(|p| p.kind == "bar").count() >= 12, "expected trend bars");

    // Hover across unselected and selected bars (October is index 9, November is incomplete index 10).
    for i in [2usize, 3, 9, 10, 5] {
        let (x, y) = center_of(&rt, &format!("expenses/trends/monthly-band-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, &format!("trends hover band-{i}"));
        assert_eq!(rt.state.expenses.trends.hover, Some(i));
    }

    // Fast sweep across several bars, then leave.
    for i in [0usize, 1, 4, 6, 8, 9, 10] {
        let (x, y) = center_of(&rt, &format!("expenses/trends/monthly-band-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 2, &paths, &baseline, Some(plot_rect), true, true, &format!("trends fast sweep band-{i}"));
    }
    rt.pointer_move(1.0, 1.0);
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "trends leave chart");
    assert_eq!(rt.state.expenses.trends.hover, None);

    // Keyboard arrow navigation across months (focus highlight moves without shifting bars or label).
    rt.update(|_, tx| tx.focus("expenses/trends/monthly-band-2", true));
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "trends focus band-2");
    for step in 0..4 {
        rt.key(KeyEvent::from(Key::Right));
        step_and_check(&mut rt, 10, &paths, &baseline, Some(plot_rect), true, true, &format!("trends key right {step}"));
    }

    // Selecting a different month via Space scrolls the stacked detail card into view, so check
    // all bars, ticks and the rolling-average overlay relative to the plot frame.
    let (bar_and_overlay_baseline, _) = snapshot_parts(&rt, &paths, false, false);
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    step_and_check(&mut rt, 30, &paths, &bar_and_overlay_baseline, None, false, false, "trends select via space");
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 7)));

    // After selection settles, hovering around the new selection keeps its value label steady too.
    let (after_select, plot_after_space) = snapshot_parts(&rt, &paths, true, true);
    assert_eq!(after_select.iter().filter(|p| p.kind == "value-label").count(), 1);
    for i in [6usize, 7, 5] {
        let (x, y) = center_of(&rt, &format!("expenses/trends/monthly-band-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 30, &paths, &after_select, Some(plot_after_space), true, true, &format!("trends hover after select band-{i}"));
    }

    // Click another month (March, index 2) with the real pointer.
    let (x, y) = center_of(&rt, "expenses/trends/monthly-band-2");
    rt.pointer_move(x, y);
    step_and_check(&mut rt, 10, &paths, &after_select, Some(plot_after_space), true, true, "trends move before click");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    step_and_check(&mut rt, 30, &paths, &bar_and_overlay_baseline, None, false, false, "trends click select band-2");
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 3)));
    let (after_click, _) = snapshot_parts(&rt, &paths, true, true);
    assert_eq!(after_click.iter().filter(|p| p.kind == "value-label").count(), 1);
}

#[test]
fn networth_waterfall_bars_and_labels_stay_steady_across_hover() {
    let mut app = App::scene(household::with_paid_in(household::household()), Route::NetWorth);
    app.networth.tab = NetWorthTab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = start_runtime(app);

    let paths = ChartPaths::of(&rt, "networth/change/waterfall", "networth/change/plot");
    let (baseline, plot_rect) = snapshot_parts(&rt, &paths, true, true);
    assert_eq!(baseline.iter().filter(|p| p.kind == "bar").count(), 5, "expected 5 waterfall bars");
    assert_eq!(baseline.iter().filter(|p| p.kind == "value-label").count(), 5, "expected 5 value labels");
    assert_eq!(baseline.iter().filter(|p| p.kind == "x-label").count(), 5, "expected 5 axis labels");

    // Enter Net deposits (bar-1), move to Oct 1 (bar-0), then across the rest of the waterfall.
    for i in [1usize, 0, 2, 3, 4] {
        let (x, y) = center_of(&rt, &format!("networth/change/bar-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, &format!("waterfall hover bar-{i}"));
        assert_eq!(rt.state.networth.change_hover, Some(i));
    }

    // Fast sweep across all bars (1-2 frames each), then settle.
    for i in [3usize, 2, 1, 0, 2, 4, 1] {
        let (x, y) = center_of(&rt, &format!("networth/change/bar-{i}"));
        rt.pointer_move(x, y);
        step_and_check(&mut rt, 2, &paths, &baseline, Some(plot_rect), true, true, &format!("waterfall fast sweep bar-{i}"));
    }
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "waterfall fast sweep settle");

    // Leave the chart completely.
    rt.pointer_move(1.0, 1.0);
    step_and_check(&mut rt, 30, &paths, &baseline, Some(plot_rect), true, true, "waterfall leave chart");
    assert_eq!(rt.state.networth.change_hover, None);
}
