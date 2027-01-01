//! Chart readouts follow outside layout transitions (the sidebar) and land new text and ink
//! on the first frame when the hovered month changes.

use rune::{Color, Runtime};

use crate::app::{App, Route};
use crate::expenses::View as ExpensesView;
use crate::model::expenses::BillInput;
use crate::model::spending_trend::TrendCategory;
use crate::model::{Data, Date, Money, currency::Currency, household};
use crate::testutil::{DT, boxed_runtime, boxed_runtime_at, frames};

/// Covers the full sidebar animation (~24 frames at 60 fps) with margin.
const SIDEBAR_FRAMES: usize = 26;

fn start_runtime(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime(app);
    rt.enable_key_warnings();
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

fn trends_app() -> App {
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc = app.data.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    app.set_expenses_view(ExpensesView::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    app
}

fn color_close(a: Color, b: Color, eps: f32) -> bool {
    (a.r - b.r).abs() <= eps
        && (a.g - b.g).abs() <= eps
        && (a.b - b.b).abs() <= eps
        && (a.a - b.a).abs() <= eps
}

fn readout_path(rt: &Runtime<App>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing readout key {key}"))
        .path
}

fn readout_texts_and_colors(rt: &Runtime<App>, rpath: &str) -> Vec<(String, Color)> {
    let prefix = format!("{rpath}/");
    let mut out: Vec<(String, Color)> = rt
        .elements()
        .into_iter()
        .filter(|e| (e.path == rpath || e.path.starts_with(&prefix)) && !e.exiting)
        .filter_map(|e| Some((e.text?, e.text_color?)))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn check_readout_follows_chart(
    rt: &Runtime<App>,
    chart_key: &str,
    readout_key: &str,
    what: &str,
    frame: usize,
) {
    if let Some(warnings) = rt.key_warnings() {
        let shifts: Vec<&String> = warnings.iter().filter(|w| w.contains("unkeyed sibling shift")).collect();
        assert!(shifts.is_empty(), "{what} frame {frame}: unkeyed sibling shift warnings: {shifts:?}");
    }
    let elems = rt.elements();
    let chart = elems
        .iter()
        .find(|e| e.key.as_deref() == Some(chart_key) && !e.exiting)
        .unwrap_or_else(|| panic!("{what} frame {frame}: missing chart {chart_key}"));
    let readout = elems
        .iter()
        .find(|e| e.key.as_deref() == Some(readout_key) && !e.exiting)
        .unwrap_or_else(|| panic!("{what} frame {frame}: missing readout {readout_key}"));
    let cr = chart.rect;
    let rr = readout.rect;
    let left_err = (rr[0] - cr[0]).abs();
    let right_err = ((rr[0] + rr[2]) - (cr[0] + cr[2])).abs();
    assert!(
        left_err <= 0.5 && right_err <= 0.5,
        "{what} frame {frame}: readout edges drifted from chart (left_err={left_err:.2}, right_err={right_err:.2}, readout={rr:?}, chart={cr:?})"
    );
    let prefix = format!("{}/", readout.path);
    let mut texts: Vec<([f32; 4], &str)> = Vec::new();
    for e in elems.iter().filter(|e| e.path == readout.path || e.path.starts_with(&prefix)) {
        assert!(!e.exiting, "{what} frame {frame}: readout element exiting: path={} text={:?}", e.path, e.text);
        assert!(
            (e.opacity - 1.0).abs() < 1e-3,
            "{what} frame {frame}: readout element not opaque ({:.3}): path={} text={:?}",
            e.opacity, e.path, e.text
        );
        if let Some(t) = e.text.as_deref() {
            let er = e.rect;
            assert!(
                er[0] >= rr[0] - 0.5
                    && er[0] + er[2] <= rr[0] + rr[2] + 0.5
                    && er[1] >= rr[1] - 0.5
                    && er[1] + er[3] <= rr[1] + rr[3] + 0.5,
                "{what} frame {frame}: text {t:?} outside readout box (text={er:?}, readout={rr:?})"
            );
            texts.push((er, t));
        }
    }
    for (i, (a, ta)) in texts.iter().enumerate() {
        for (b, tb) in &texts[i + 1..] {
            let y_ov = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
            let x_ov = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
            assert!(!(y_ov > 1.0 && x_ov > 0.5), "{what} frame {frame}: text overlap: {ta:?} {a:?} vs {tb:?} {b:?}");
        }
    }
}

fn toggle_sidebar_and_check(
    rt: &mut Runtime<App>,
    chart_key: &str,
    readout_key: &str,
    mid_hover_band: Option<&str>,
    what: &str,
) -> Option<usize> {
    let was_open = rt.state.sidebar.is_open();
    let chart_w_before = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(chart_key))
        .expect("chart before toggle")
        .rect[2];
    rt.click("sidebar-toggle-button");
    let mut saw_mid_easing = false;
    let mut mid_hovered = None;
    for f in 0..SIDEBAR_FRAMES {
        if f == 5
            && let Some(band) = mid_hover_band
        {
            let (x, y) = rt.find(band).unwrap_or_else(|| panic!("{what}: missing mid-hover {band}"));
            rt.pointer_move(x, y);
        }
        rt.frame(DT);
        if f == 0 {
            assert_ne!(rt.state.sidebar.is_open(), was_open, "{what}: sidebar did not toggle");
        }
        if f == 5 && mid_hover_band.is_some() {
            mid_hovered = rt.state.expenses.hover.or(rt.state.expenses.trends.hover);
        }
        check_readout_follows_chart(rt, chart_key, readout_key, what, f);
        let cw = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(chart_key))
            .expect("chart during toggle");
        if (cw.rect[2] - cw.target[2]).abs() > 1.0 {
            saw_mid_easing = true;
        }
    }
    rt.settle_all();
    rt.frame(DT);
    let chart_w_after = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(chart_key))
        .expect("chart after toggle")
        .rect[2];
    assert!((chart_w_after - chart_w_before).abs() > 20.0, "{what}: chart width did not change");
    assert!(saw_mid_easing, "{what}: chart did not ease across the sidebar toggle");
    mid_hovered
}

#[test]
fn spending_readout_follows_sidebar_toggle_at_rest() {
    let mut rt = start_runtime(App::scene(household::household(), Route::Expenses));
    toggle_sidebar_and_check(&mut rt, "expenses/monthly", "expenses/monthly/readout", None, "spending rest hide");
    toggle_sidebar_and_check(&mut rt, "expenses/monthly", "expenses/monthly/readout", None, "spending rest show");
}

#[test]
fn spending_readout_follows_sidebar_toggle_when_hovered() {
    let mut rt = start_runtime(App::scene(household::household(), Route::Expenses));
    let (x, y) = rt.find("expenses/monthly-band-9").expect("oct band");
    rt.pointer_move(x, y);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.hover, Some(9));
    // Toggling while hovered moves the pointer off Oct (back to default Nov) on frame 0, then
    // hovers Sep mid-transition while the sidebar is still easing.
    let mid = toggle_sidebar_and_check(
        &mut rt,
        "expenses/monthly",
        "expenses/monthly/readout",
        Some("expenses/monthly-band-8"),
        "spending hovered hide",
    );
    assert_eq!(mid, Some(8));

    let mid = toggle_sidebar_and_check(
        &mut rt,
        "expenses/monthly",
        "expenses/monthly/readout",
        Some("expenses/monthly-band-11"),
        "spending hovered show",
    );
    assert_eq!(mid, Some(11));
}

#[test]
fn trends_readout_follows_sidebar_toggle_at_rest() {
    let mut rt = start_runtime(trends_app());
    toggle_sidebar_and_check(&mut rt, "expenses/trends/monthly", "expenses/trends/readout", None, "trends rest hide");
    toggle_sidebar_and_check(&mut rt, "expenses/trends/monthly", "expenses/trends/readout", None, "trends rest show");
}

#[test]
fn trends_readout_follows_sidebar_toggle_when_hovered() {
    let mut rt = start_runtime(trends_app());
    let (x, y) = rt.find("expenses/trends/monthly-band-9").expect("trends oct band");
    rt.pointer_move(x, y);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.hover, Some(9));
    let mid = toggle_sidebar_and_check(
        &mut rt,
        "expenses/trends/monthly",
        "expenses/trends/readout",
        Some("expenses/trends/monthly-band-10"),
        "trends hovered hide",
    );
    assert_eq!(mid, Some(10));

    let mid = toggle_sidebar_and_check(
        &mut rt,
        "expenses/trends/monthly",
        "expenses/trends/readout",
        Some("expenses/trends/monthly-band-9"),
        "trends hovered show",
    );
    assert_eq!(mid, Some(9));
}

fn assert_first_frame_colors_match_settled(
    rt: &mut Runtime<App>,
    band_key: &str,
    rpath: &str,
    what: &str,
) -> Vec<(String, Color)> {
    let (x, y) = rt.find(band_key).unwrap_or_else(|| panic!("{what}: missing {band_key}"));
    rt.pointer_move(x, y);
    rt.frame(DT);
    let frame0 = readout_texts_and_colors(rt, rpath);
    assert!(!frame0.is_empty(), "{what}: no readout texts on frame 0");

    let prefix = format!("{rpath}/");
    for e in rt.elements().iter().filter(|e| e.path == rpath || e.path.starts_with(&prefix)) {
        assert!(!e.exiting, "{what}: exiting on frame 0: {:?}", e.text);
        assert!((e.opacity - 1.0).abs() < 1e-3, "{what}: opacity {:.3} on frame 0: {:?}", e.opacity, e.text);
    }

    rt.settle_all();
    rt.frame(DT);
    let settled = readout_texts_and_colors(rt, rpath);
    assert_eq!(frame0.len(), settled.len(), "{what}: text count changed between frame 0 and settled");
    for ((t0, c0), (ts, cs)) in frame0.iter().zip(&settled) {
        assert_eq!(t0, ts, "{what}: text changed between frame 0 and settled");
        assert!(
            color_close(*c0, *cs, 1e-3),
            "{what}: text {t0:?} ink eased on frame 0 (got {c0:?}, settled {cs:?})"
        );
    }
    settled
}

#[test]
fn spending_readout_text_colors_land_on_first_frame_across_refund_month() {
    let mut d = Data::new_file();
    let groc = d.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    let elec = d.categories.iter().find(|c| c.name == "Electricity").expect("Electricity").id;
    let add = |d: &mut Data, m: u32, day: u32, cat, cents: i64, payee: &str| {
        d.add_bill(BillInput {
            date: Date::new(2026, m, day).unwrap(),
            category: cat,
            amount: Money::from_cents(cents),
            payee: payee.into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    };
    add(&mut d, 1, 10, elec, 8_000, "City Power");
    add(&mut d, 1, 15, groc, 22_000, "Fresh Market");
    add(&mut d, 2, 12, groc, -25_000, "Outdoor Co-op");

    let mut rt = start_runtime(App::scene(d, Route::Expenses));
    let rpath = readout_path(&rt, "expenses/monthly/readout");

    let jan = assert_first_frame_colors_match_settled(&mut rt, "expenses/monthly-band-0", &rpath, "spending to jan");
    let feb = assert_first_frame_colors_match_settled(&mut rt, "expenses/monthly-band-1", &rpath, "spending jan -> feb refund");
    let jan_amt = jan.iter().find(|(t, _)| t == "$220.00").expect("jan largest amount").1;
    let feb_amt = feb.iter().find(|(t, _)| t == "−$250.00").expect("feb refund amount").1;
    assert!(!color_close(jan_amt, feb_amt, 0.05), "expected refund ink to differ from normal ink ({jan_amt:?} vs {feb_amt:?})");

    assert_first_frame_colors_match_settled(&mut rt, "expenses/monthly-band-0", &rpath, "spending feb refund -> jan");
}

#[test]
fn trends_readout_text_colors_land_on_first_frame_across_record_gap() {
    let mut d = Data::new_file();
    let groc = d.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    for (m, cents) in [(3, 40_000), (4, 52_000), (6, 48_000), (7, 51_000), (8, 49_000)] {
        d.add_bill(BillInput {
            date: Date::new(2026, m, 10).unwrap(),
            category: groc,
            amount: Money::from_cents(cents),
            payee: "Costco".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    }
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(ExpensesView::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    let mut rt = start_runtime(app);
    let rpath = readout_path(&rt, "expenses/trends/readout");

    let apr = assert_first_frame_colors_match_settled(&mut rt, "expenses/trends/monthly-band-3", &rpath, "trends to apr");
    let may = assert_first_frame_colors_match_settled(&mut rt, "expenses/trends/monthly-band-4", &rpath, "trends apr -> may gap");
    let apr_det = apr.iter().find(|(t, _)| t.contains("$520.00")).expect("apr details").1;
    let may_det = may.iter().find(|(t, _)| t.contains("Gap in records")).expect("may gap details").1;
    assert!(!color_close(apr_det, may_det, 0.05), "expected gap amber ink to differ from muted ink ({apr_det:?} vs {may_det:?})");

    assert_first_frame_colors_match_settled(&mut rt, "expenses/trends/monthly-band-3", &rpath, "trends may gap -> apr");
}

#[test]
fn spending_long_payee_keeps_16pt_gap_after_month_name() {
    let mut d = Data::new_file();
    let groc = d.categories.iter().find(|c| c.name == "Groceries").expect("Groceries").id;
    let payee = "International Consolidated Regional Market & Provisioners Supply Company Incorporated";
    d.add_bill(BillInput {
        date: Date::new(2026, 11, 10).unwrap(),
        category: groc,
        amount: Money::from_cents(24_500),
        payee: payee.into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let mut rt = boxed_runtime_at(App::scene(d, Route::Expenses), (860.0, 560.0));
    rt.enable_key_warnings();
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(DT);

    let rpath = readout_path(&rt, "expenses/monthly/readout");
    let prefix = format!("{rpath}/");
    let elems = rt.elements();
    let in_readout = |needle: &str| {
        elems
            .iter()
            .find(|e| e.path.starts_with(&prefix) && !e.exiting && e.text.as_deref() == Some(needle))
            .unwrap_or_else(|| panic!("missing readout text {needle:?}"))
    };
    let month = in_readout("November 2026");
    let label = in_readout("Largest bill");
    let payee_el = in_readout(payee);
    assert!(payee_el.text_cut, "expected long payee to truncate at 860x560");
    let gap = label.rect[0] - (month.rect[0] + month.rect[2]);
    assert!(gap >= 15.5, "expected >= 16pt gap between month name and Largest bill, got {gap:.2}pt");
}

#[test]
fn trends_long_details_clipped_during_sidebar_hide_with_early_month_change() {
    let mut app = trends_app();
    if let Some(c) = Currency::by_code("CHF") {
        app.data.set_currency(c);
    }
    for b in &mut app.data.bills {
        b.amount = Money::from_cents(b.amount.cents() * 1_237 + 42);
    }
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    rt.enable_key_warnings();
    rt.frame(0.0);
    frames(&mut rt, 2);

    let (x, y) = rt.find("expenses/trends/monthly-band-9").expect("oct band");
    rt.pointer_move(x, y);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.hover, Some(9));

    rt.click("sidebar-toggle-button");
    let mut saw_wide_details = false;
    for f in 0..SIDEBAR_FRAMES {
        if f == 2 {
            let (bx, by) = rt.find("expenses/trends/monthly-band-10").expect("nov band");
            rt.pointer_move(bx, by);
        }
        rt.frame(DT);
        let elems = rt.elements();
        let strip = elems
            .iter()
            .find(|e| e.key.as_deref() == Some("expenses/trends/readout") && !e.exiting)
            .expect("trends readout");
        let sr = strip.rect;
        let prefix = format!("{}/", strip.path);
        for e in elems.iter().filter(|e| e.path.starts_with(&prefix) && !e.exiting && e.text.is_some()) {
            if e.rect[0] + e.rect[2] > sr[0] + sr[2] + 1.0 {
                saw_wide_details = true;
            }
            assert!(
                e.visible[0] >= sr[0] - 0.5 && e.visible[0] + e.visible[2] <= sr[0] + sr[2] + 0.5,
                "frame {f}: trends text {:?} visible {:?} overruns strip {:?} (rect {:?}, clips={})",
                e.text, e.visible, sr, e.rect, strip.clips
            );
        }
    }
    assert!(saw_wide_details, "expected newly mounted long details to overrun growing strip before clipping");
}
