//! Bar charts and their readouts keep every bar, segment, tick, value label, axis label,
//! overlay, and readout text stationary and fully opaque while the pointer or keyboard focus
//! enters, moves across, sweeps fast over, or leaves the chart.

use rune::{ElementInfo, Key, KeyEvent, Runtime};

use crate::app::{App, Route};
use crate::expenses::View as ExpensesView;
use crate::model::{Money, household, spending_trend::TrendCategory};
use crate::networth::{SavedView, Tab as NetWorthTab};
use crate::testutil::{DT, boxed_runtime, frames};

/// Covers one full Rune transition (0.3 s enter / 0.24 s exit / ~0.4 s spring) at 60 fps.
const FULL_FRAMES: usize = 26;
/// Covers the opening frames (0..5) where any animation or fade begins on subsequent steps.
const STEP_FRAMES: usize = 5;
/// Frames per bar during a fast pointer sweep across the chart.
const SWEEP_FRAMES: usize = 2;

#[derive(Clone, Debug)]
struct Part {
    kind: &'static str,
    text: Option<String>,
    rect: [f32; 4],
}

fn rect_close(a: [f32; 4], b: [f32; 4], eps: f32) -> bool {
    (0..4).all(|i| (a[i] - b[i]).abs() <= eps)
}

fn rel_rect(r: [f32; 4], origin: [f32; 4]) -> [f32; 4] {
    [r[0] - origin[0], r[1] - origin[1], r[2], r[3]]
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
    readout_path: Option<String>,
    readout_prefix: Option<String>,
}

impl ChartPaths {
    fn of(rt: &Runtime<App>, root_key: &str, plot_key: &str, readout_key: Option<&str>) -> Self {
        let elems = rt.elements();
        let find = |key: &str| {
            elems.iter().find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing key {key}")).path.clone()
        };
        let root_path = find(root_key);
        let plot_path = find(plot_key);
        let readout_path = readout_key.map(find);
        let readout_prefix = readout_path.as_ref().map(|p| format!("{p}/"));
        ChartPaths {
            root_prefix: format!("{root_path}/"),
            bars_prefix: format!("{plot_path}/bars/"),
            overlay_path: format!("{plot_path}/overlay"),
            plot_path,
            readout_path,
            readout_prefix,
        }
    }

    fn is_visual(&self, e: &ElementInfo) -> bool {
        e.path.starts_with(&self.bars_prefix)
            || e.path == self.overlay_path
            || (e.path.starts_with(&self.root_prefix) && e.path.split('/').any(|s| s == "x-axis"))
    }

    fn is_readout(&self, e: &ElementInfo) -> bool {
        self.readout_path.as_deref() == Some(e.path.as_str())
            || self.readout_prefix.as_deref().is_some_and(|p| e.path.starts_with(p))
    }

    fn plot_rects(&self, elems: &[ElementInfo]) -> ([f32; 4], [f32; 4]) {
        let p = elems.iter().find(|e| e.path == self.plot_path)
            .unwrap_or_else(|| panic!("missing plot element {}", self.plot_path));
        (p.rect, p.target)
    }

    fn snapshot(&self, rt: &Runtime<App>, x_labels: bool, value_labels: bool) -> (Vec<Part>, [f32; 4]) {
        let elems = rt.elements();
        let (plot_rect, _) = self.plot_rects(&elems);
        let mut parts: Vec<Part> = elems
            .into_iter()
            .filter(|e| self.is_visual(e))
            .filter_map(|e| {
                let kind = tracked_kind(&e, x_labels, value_labels)?;
                Some(Part { kind, text: e.text, rect: rel_rect(e.rect, plot_rect) })
            })
            .collect();
        sort_parts(&mut parts);
        (parts, plot_rect)
    }
}

/// Identifies painted bars, ticks, value/axis labels, and the overlay canvas (excluding the
/// translucent hover/selection highlight tint, whose fill alpha is at most 0.11).
fn tracked_kind(e: &ElementInfo, x_labels: bool, value_labels: bool) -> Option<&'static str> {
    if e.key.as_deref() == Some("overlay") { return Some("overlay"); }
    if e.text.is_some() {
        let is_x = e.path.split('/').any(|s| s == "x-axis");
        return match (is_x, x_labels, value_labels) {
            (true, true, _) => Some("x-label"),
            (false, _, true) => Some("value-label"),
            _ => None,
        };
    }
    (e.fill.a > 0.15).then_some("bar")
}

struct Steady<'a> {
    paths: &'a ChartPaths,
    baseline: &'a [Part],
    fixed_plot: Option<[f32; 4]>,
    x_labels: bool,
    value_labels: bool,
}

impl<'a> Steady<'a> {
    fn fixed(paths: &'a ChartPaths, baseline: &'a [Part], plot_rect: [f32; 4]) -> Self {
        Steady { paths, baseline, fixed_plot: Some(plot_rect), x_labels: true, value_labels: true }
    }

    fn bars_only(paths: &'a ChartPaths, baseline: &'a [Part]) -> Self {
        Steady { paths, baseline, fixed_plot: None, x_labels: false, value_labels: false }
    }

    fn step(&self, rt: &mut Runtime<App>, n: usize, what: &str) {
        for f in 0..n {
            rt.frame(DT);
            self.check(rt, what, f);
        }
    }

    fn check(&self, rt: &Runtime<App>, what: &str, frame: usize) {
        if let Some(warnings) = rt.key_warnings() {
            let shifts: Vec<&String> = warnings.iter().filter(|w| w.contains("unkeyed sibling shift")).collect();
            assert!(shifts.is_empty(), "{what} frame {frame}: unkeyed sibling shift warnings: {shifts:?}");
        }
        let elems = rt.elements();
        let (plot_rect, plot_target) = self.paths.plot_rects(&elems);
        if let Some(want_plot) = self.fixed_plot {
            assert!(
                rect_close(plot_rect, want_plot, 0.25),
                "{what} frame {frame}: plot moved (got {plot_rect:?}, want {want_plot:?})"
            );
        }
        assert_readout_steady(&elems, self.paths, plot_rect, plot_target, self.fixed_plot.is_some(), what, frame);

        let mut live: Vec<Part> = Vec::new();
        for e in elems {
            if !self.paths.is_visual(&e) { continue; }
            assert!(
                !e.exiting,
                "{what} frame {frame}: visual element exiting: path={} key={:?} rect={:?} opacity={:.3} text={:?}",
                e.path, e.key, e.rect, e.opacity, e.text
            );
            let Some(kind) = tracked_kind(&e, self.x_labels, self.value_labels) else { continue };
            assert!(
                (e.opacity - 1.0).abs() < 1e-3,
                "{what} frame {frame}: tracked {kind} not opaque (opacity={:.3}): path={} text={:?}",
                e.opacity, e.path, e.text
            );
            let (rel, rel_t) = (rel_rect(e.rect, plot_rect), rel_rect(e.target, plot_target));
            assert!(
                rect_close(rel, rel_t, 0.25),
                "{what} frame {frame}: tracked {kind} moving (rel={rel:?} target={rel_t:?}): path={} text={:?}",
                e.path, e.text
            );
            live.push(Part { kind, text: e.text, rect: rel });
        }
        sort_parts(&mut live);
        assert_eq!(
            live.len(),
            self.baseline.len(),
            "{what} frame {frame}: part count changed (got {}, expected {})\nlive: {live:?}\nbaseline: {:?}",
            live.len(), self.baseline.len(), self.baseline
        );
        for (got, want) in live.iter().zip(self.baseline) {
            assert!(
                got.kind == want.kind && got.text == want.text && rect_close(got.rect, want.rect, 0.25),
                "{what} frame {frame}: part mismatch:\n  got:  {got:?}\n  want: {want:?}"
            );
        }
    }
}

fn assert_readout_steady(
    elems: &[ElementInfo],
    paths: &ChartPaths,
    plot_rect: [f32; 4],
    plot_target: [f32; 4],
    fixed_page: bool,
    what: &str,
    frame: usize,
) {
    let Some(rpath) = paths.readout_path.as_deref() else { return };
    let root = elems.iter().find(|e| e.path == rpath)
        .unwrap_or_else(|| panic!("{what} frame {frame}: missing readout element {rpath}"));
    let (rrect, rtarget) = (root.rect, root.target);
    assert!(
        rect_close(rel_rect(rrect, plot_rect), rel_rect(rtarget, plot_target), 0.25),
        "{what} frame {frame}: readout moved relative to plot (rect={rrect:?} target={rtarget:?})"
    );
    let mut texts: Vec<([f32; 4], &str)> = Vec::new();
    for e in elems.iter().filter(|e| paths.is_readout(e)) {
        assert!(!e.exiting, "{what} frame {frame}: readout exiting: path={} text={:?} opacity={:.3}", e.path, e.text, e.opacity);
        assert!((e.opacity - 1.0).abs() < 1e-3, "{what} frame {frame}: readout not opaque ({:.3}): path={} text={:?}", e.opacity, e.path, e.text);
        let (rel, rel_t) = (rel_rect(e.rect, rrect), rel_rect(e.target, rtarget));
        assert!(rect_close(rel, rel_t, 0.25), "{what} frame {frame}: readout sliding (rel={rel:?} target={rel_t:?}): path={} text={:?}", e.path, e.text);
        if fixed_page {
            assert!(!e.moving, "{what} frame {frame}: readout animating: path={} text={:?}", e.path, e.text);
        }
        if let Some(t) = e.text.as_deref() { texts.push((rel, t)); }
    }
    for (i, (a, ta)) in texts.iter().enumerate() {
        for (b, tb) in &texts[i + 1..] {
            let y_ov = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
            let x_ov = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
            assert!(!(y_ov > 1.0 && x_ov > 0.5), "{what} frame {frame}: readout overlap: {ta:?} {a:?} vs {tb:?} {b:?}");
        }
    }
}

fn assert_readout_words(rt: &Runtime<App>, paths: &ChartPaths, has: &[&str], lacks: &[&str], what: &str) {
    let words: Vec<String> = rt.elements().into_iter()
        .filter(|e| paths.is_readout(e) && !e.exiting).filter_map(|e| e.text).collect();
    for want in has {
        assert!(words.iter().any(|w| w.contains(want)), "{what}: readout missing {want:?}; got {words:?}");
    }
    for bad in lacks {
        assert!(!words.iter().any(|w| w.contains(bad)), "{what}: readout should not contain {bad:?}; got {words:?}");
    }
}

/// Verifies Trends has one value label, inside `slot_idx`'s slot, with `want_text`, opaque on frame 0.
fn assert_selected_value_label(rt: &Runtime<App>, paths: &ChartPaths, slot_idx: usize, want_text: &str, what: &str) {
    let elems = rt.elements();
    let (plot_rect, plot_target) = paths.plot_rects(&elems);
    let slot_path = format!("{}slot-{slot_idx}", paths.bars_prefix);
    let slot = elems.iter().find(|e| e.path == slot_path && !e.exiting)
        .unwrap_or_else(|| panic!("{what}: missing selected slot {slot_path}"));
    let labels: Vec<&ElementInfo> = elems.iter()
        .filter(|e| e.path.starts_with(&paths.bars_prefix) && e.text.is_some()).collect();
    assert_eq!(labels.len(), 1, "{what}: expected 1 value label, got {labels:?}");
    let lbl = labels[0];
    let want_prefix = format!("{slot_path}/label/");
    assert!(lbl.path.starts_with(&want_prefix), "{what}: label in wrong slot ({}, want {want_prefix})", lbl.path);
    assert_eq!(lbl.text.as_deref(), Some(want_text), "{what}: wrong selected value label text");
    assert!(!lbl.exiting && (lbl.opacity - 1.0).abs() < 1e-3, "{what}: label exiting={} opacity={:.3}", lbl.exiting, lbl.opacity);
    assert!(
        rect_close(rel_rect(lbl.rect, plot_rect), rel_rect(lbl.target, plot_target), 0.25),
        "{what}: label moving ({:?} vs {:?})", lbl.rect, lbl.target
    );
    let cx = lbl.rect[0] + lbl.rect[2] * 0.5;
    assert!(cx >= slot.rect[0] - 0.5 && cx <= slot.rect[0] + slot.rect[2] + 0.5, "{what}: label centre {cx} outside slot-{slot_idx}");
}

fn center_of(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    rt.find(key).unwrap_or_else(|| panic!("{key} should be on screen"))
}

fn start_runtime(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime(app);
    rt.enable_key_warnings();
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

fn groceries_month_whole(rt: &Runtime<App>, month: u32) -> String {
    let groc = rt.state.data.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    let total: Money = rt.state.data.bills.iter()
        .filter(|b| b.category == groc && b.date.year() == 2026 && b.date.month() == month)
        .map(|b| b.amount).sum();
    total.format_whole(rt.state.money_fmt())
}

#[test]
fn spending_month_bars_stay_steady_across_hover_and_focus() {
    let mut rt = start_runtime(App::scene(household::household(), Route::Expenses));
    let paths = ChartPaths::of(&rt, "expenses/monthly", "expenses/monthly-plot", Some("expenses/monthly/readout"));
    let (baseline, plot_rect) = paths.snapshot(&rt, true, true);
    let steady = Steady::fixed(&paths, &baseline, plot_rect);
    assert!(baseline.iter().filter(|p| p.kind == "bar").count() >= 12);
    assert_eq!(baseline.iter().filter(|p| p.kind == "x-label").count(), 12);
    assert_readout_words(&rt, &paths, &["November 2026", "Largest bill"], &["No bills logged"], "spending rest");

    // Enter Mar, step across Apr -> Nov -> Dec (full transition) -> Nov.
    for (i, n) in [(2usize, STEP_FRAMES), (3, STEP_FRAMES), (10, STEP_FRAMES), (11, FULL_FRAMES), (10, STEP_FRAMES)] {
        let (x, y) = center_of(&rt, &format!("expenses/monthly-band-{i}"));
        rt.pointer_move(x, y);
        steady.step(&mut rt, n, &format!("spending hover band-{i}"));
        assert_eq!(rt.state.expenses.hover, Some(i));
        if i == 10 {
            assert_readout_words(&rt, &paths, &["November 2026", "Largest bill"], &["No bills logged"], "spending hover nov");
        } else if i == 11 {
            assert_readout_words(&rt, &paths, &["December 2026", "No bills logged"], &["Largest bill"], "spending hover dec");
        }
    }

    // Fast sweep across several bars including Nov <-> Dec, then settle and leave.
    for i in [6usize, 7, 10, 11, 10, 4, 1] {
        let (x, y) = center_of(&rt, &format!("expenses/monthly-band-{i}"));
        rt.pointer_move(x, y);
        steady.step(&mut rt, SWEEP_FRAMES, &format!("spending fast sweep band-{i}"));
    }
    steady.step(&mut rt, STEP_FRAMES, "spending fast sweep settle");
    rt.pointer_move(1.0, 1.0);
    steady.step(&mut rt, STEP_FRAMES, "spending leave chart");
    assert_eq!(rt.state.expenses.hover, None);
    assert_readout_words(&rt, &paths, &["November 2026", "Largest bill"], &["No bills logged"], "spending after leave");

    // Focus Oct once, then move with real keys across Nov -> Dec -> Nov and Tab away.
    rt.update(|_, tx| tx.focus("expenses/monthly-band-9", true));
    steady.step(&mut rt, STEP_FRAMES, "spending focus band-9");
    assert_eq!(rt.state.expenses.focused_month, Some(9));
    for (key, want, label) in [
        (Key::Right, Some(10), "spending key right to nov"),
        (Key::Right, Some(11), "spending key right to dec"),
        (Key::Left, Some(10), "spending key left to nov"),
        (Key::Tab, None, "spending key tab away"),
    ] {
        rt.key(KeyEvent::from(key));
        steady.step(&mut rt, STEP_FRAMES, label);
        assert_eq!(rt.state.expenses.focused_month, want, "{label}");
    }
}

#[test]
fn trends_month_bars_stay_steady_across_hover_focus_and_selection() {
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc = app.data.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    app.set_expenses_view(ExpensesView::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    let mut rt = start_runtime(app);

    let paths = ChartPaths::of(&rt, "expenses/trends/monthly", "expenses/trends/monthly-plot", Some("expenses/trends/readout"));
    let (baseline, plot_rect) = paths.snapshot(&rt, true, true);
    let steady = Steady::fixed(&paths, &baseline, plot_rect);
    assert!(baseline.iter().any(|p| p.kind == "overlay"));
    assert_eq!(baseline.iter().filter(|p| p.kind == "value-label").count(), 1);
    assert!(baseline.iter().filter(|p| p.kind == "bar").count() >= 12);
    assert_readout_words(&rt, &paths, &["Select a month to inspect its bills"], &["October 2026"], "trends rest");

    // Enter Oct, move Oct -> Nov (full transition), then Nov -> Oct -> Mar -> Jun.
    for (i, n) in [(9usize, STEP_FRAMES), (10, FULL_FRAMES), (9, STEP_FRAMES), (2, STEP_FRAMES), (5, STEP_FRAMES)] {
        let (x, y) = center_of(&rt, &format!("expenses/trends/monthly-band-{i}"));
        rt.pointer_move(x, y);
        steady.step(&mut rt, n, &format!("trends hover band-{i}"));
        assert_eq!(rt.state.expenses.trends.hover, Some(i));
        if i == 9 {
            assert_readout_words(&rt, &paths, &["October 2026"], &["Select a month"], "trends hover oct");
        } else if i == 10 {
            assert_readout_words(&rt, &paths, &["November 2026 (through Nov 20)"], &["Select a month"], "trends hover nov");
        }
    }

    // Fast sweep across several bars, then leave.
    for i in [0usize, 1, 4, 8, 9, 10, 9] {
        let (x, y) = center_of(&rt, &format!("expenses/trends/monthly-band-{i}"));
        rt.pointer_move(x, y);
        steady.step(&mut rt, SWEEP_FRAMES, &format!("trends fast sweep band-{i}"));
    }
    rt.pointer_move(1.0, 1.0);
    steady.step(&mut rt, STEP_FRAMES, "trends leave chart");
    assert_eq!(rt.state.expenses.trends.hover, None);
    assert_readout_words(&rt, &paths, &["Select a month to inspect its bills"], &["October 2026"], "trends after leave");

    // Keyboard arrow navigation across Oct -> Nov -> Oct -> Sep (index 8).
    rt.update(|_, tx| tx.focus("expenses/trends/monthly-band-8", true));
    steady.step(&mut rt, STEP_FRAMES, "trends focus band-8");
    for (key, want, label) in [
        (Key::Right, 9, "trends key right to oct"),
        (Key::Right, 10, "trends key right to nov"),
        (Key::Left, 9, "trends key left to oct"),
        (Key::Left, 8, "trends key left to sep"),
    ] {
        rt.key(KeyEvent::from(key));
        steady.step(&mut rt, STEP_FRAMES, label);
        assert_eq!(rt.state.expenses.trends.focused_month, Some(want), "{label}");
    }

    // Selecting September (index 8) via Space is instant by design; verify frame 0 places the
    // single value label in September's slot with September's value, fully opaque.
    let (want_sep, want_mar) = (groceries_month_whole(&rt, 9), groceries_month_whole(&rt, 3));
    assert_ne!(want_sep, want_mar);
    let (bars_base, _) = paths.snapshot(&rt, false, false);
    let bars_steady = Steady::bars_only(&paths, &bars_base);
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    rt.frame(DT);
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 9)));
    bars_steady.check(&rt, "trends select sep via space", 0);
    assert_selected_value_label(&rt, &paths, 8, &want_sep, "trends select sep via space");
    bars_steady.step(&mut rt, STEP_FRAMES - 1, "trends select sep settle");

    // After selection settles, hovering around the new selection keeps its value label steady too.
    rt.settle_all();
    rt.frame(DT);
    let (after_sel, plot_after) = paths.snapshot(&rt, true, true);
    let sel_steady = Steady::fixed(&paths, &after_sel, plot_after);
    assert_selected_value_label(&rt, &paths, 8, &want_sep, "trends sep settled");
    for i in [8usize, 9, 7] {
        let (x, y) = center_of(&rt, &format!("expenses/trends/monthly-band-{i}"));
        rt.pointer_move(x, y);
        sel_steady.step(&mut rt, STEP_FRAMES, &format!("trends hover after select band-{i}"));
    }

    // Click March (index 2) with the real pointer; verify frame 0 has March's label in March's slot.
    let (x, y) = center_of(&rt, "expenses/trends/monthly-band-2");
    rt.pointer_move(x, y);
    sel_steady.step(&mut rt, STEP_FRAMES, "trends move before click");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(DT);
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 3)));
    bars_steady.check(&rt, "trends click select mar", 0);
    assert_selected_value_label(&rt, &paths, 2, &want_mar, "trends click select mar");
    bars_steady.step(&mut rt, STEP_FRAMES - 1, "trends click select mar settle");
}

#[test]
fn networth_waterfall_bars_and_labels_stay_steady_across_hover() {
    let mut app = App::scene(household::with_paid_in(household::household()), Route::NetWorth);
    app.networth.tab = NetWorthTab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = start_runtime(app);

    let paths = ChartPaths::of(&rt, "networth/change/waterfall", "networth/change/plot", None);
    let (baseline, plot_rect) = paths.snapshot(&rt, true, true);
    let steady = Steady::fixed(&paths, &baseline, plot_rect);
    assert_eq!(baseline.iter().filter(|p| p.kind == "bar").count(), 5);
    assert_eq!(baseline.iter().filter(|p| p.kind == "value-label").count(), 5);
    assert_eq!(baseline.iter().filter(|p| p.kind == "x-label").count(), 5);

    // Enter Net deposits (full transition), then step across the rest of the waterfall.
    for (i, n) in [(1usize, FULL_FRAMES), (0, STEP_FRAMES), (2, STEP_FRAMES), (3, STEP_FRAMES), (4, STEP_FRAMES)] {
        let (x, y) = center_of(&rt, &format!("networth/change/bar-{i}"));
        rt.pointer_move(x, y);
        steady.step(&mut rt, n, &format!("waterfall hover bar-{i}"));
        assert_eq!(rt.state.networth.change_hover, Some(i));
    }

    // Fast sweep across all bars, then settle and leave.
    for i in [3usize, 2, 1, 0, 2, 4, 1] {
        let (x, y) = center_of(&rt, &format!("networth/change/bar-{i}"));
        rt.pointer_move(x, y);
        steady.step(&mut rt, SWEEP_FRAMES, &format!("waterfall fast sweep bar-{i}"));
    }
    steady.step(&mut rt, STEP_FRAMES, "waterfall fast sweep settle");
    rt.pointer_move(1.0, 1.0);
    steady.step(&mut rt, STEP_FRAMES, "waterfall leave chart");
    assert_eq!(rt.state.networth.change_hover, None);
}
