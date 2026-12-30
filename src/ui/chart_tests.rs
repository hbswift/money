use super::nice_range;
use crate::model::Money;

fn units(v: &[f64]) -> Vec<Money> {
    v.iter().map(|x| Money::from_units_f64(*x)).collect()
}

#[test]
fn positive_values_never_get_a_negative_axis() {
    // A projection from $460K to $40M: the 5% headroom below would reach -$2M and round to -$10M.
    let (lo, hi) = nice_range(units(&[460_000.0, 2_000_000.0, 40_000_000.0]));
    assert_eq!(lo, 0.0);
    assert!(hi >= 40_000_000.0);
    // A small balance next to a big one.
    let (lo, _) = nice_range(units(&[10.0, 5_000.0]));
    assert_eq!(lo, 0.0);
}

#[test]
fn negative_values_never_get_a_positive_axis() {
    let (lo, hi) = nice_range(units(&[-40_000.0, -100.0]));
    assert!(lo <= -40_000.0);
    assert_eq!(hi, 0.0);
}

#[test]
fn a_narrow_band_is_fitted_not_drawn_from_zero() {
    let (lo, hi) = nice_range(units(&[400_000.0, 450_000.0]));
    assert!((350_000.0..=400_000.0).contains(&lo), "{lo}");
    assert!((450_000.0..=500_000.0).contains(&hi), "{hi}");
}

#[test]
fn values_on_both_sides_keep_their_headroom() {
    let (lo, hi) = nice_range(units(&[-5_000.0, 20_000.0]));
    assert!(lo < -5_000.0 && hi > 20_000.0);
}

#[test]
fn degenerate_inputs() {
    assert_eq!(nice_range(Vec::new()), (0.0, 1.0));
    let (lo, hi) = nice_range(units(&[0.0, 0.0]));
    assert!(lo == 0.0 && hi > 0.0);
    let (lo, hi) = nice_range(units(&[250.0]));
    assert!(lo <= 250.0 && hi >= 250.0 && lo < hi && lo >= 0.0);
}

#[test]
fn labels_distinguish_aggregate_trillions_and_fractional_ticks() {
    let label = |v| super::tick_label(v, "$");
    assert_eq!(label(1e12), "$1T");
    assert_eq!(label(2e12), "$2T");
    assert_eq!(label(1.25e6), "$1.25M");
    assert_eq!(label(1.005e12), "$1.005T");
    assert_eq!(label(1.005e6), "$1.005M");
    assert_eq!(label(-1_005.0), "−$1.005K");
    assert_eq!(label(-0.25), "−$0.25");
    assert_eq!(label(-0.0), "$0");
}

#[test]
fn plot_hover_canvases_do_not_fade_in_or_out() {
    use crate::app::{App, Route};
    use crate::model::demo;
    use crate::testutil::{DT, frames, runtime};

    const PLANES: &[&str] = &["grid", "under", "hover-line", "lines", "marks", "crossing"];

    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    frames(&mut rt, 30);
    rt.settle_all();
    rt.frame(DT);

    let check = |rt: &rune::Runtime<App>, stage: &str| {
        let all = rt.elements();
        let plot = all
            .iter()
            .position(|e| e.key.as_deref() == Some("networth/chart-plot"))
            .expect("networth/chart-plot is mounted");
        let planes: Vec<_> = all
            .iter()
            .filter(|e| {
                e.parent == Some(plot)
                    && e.key.as_deref().is_some_and(|k| PLANES.contains(&k))
            })
            .collect();
        for e in &planes {
            assert!(
                e.opacity >= 1.0 && !e.exiting,
                "{stage}: plot canvas {:?} has opacity={} exiting={}",
                e.key,
                e.opacity,
                e.exiting
            );
        }
        let keys: Vec<_> = planes.iter().filter_map(|e| e.key.as_deref()).collect();
        assert_eq!(keys, PLANES, "{stage}: all six plot planes stay mounted in order");
    };

    let [x, y, w, h] = rt.presented("networth/chart-band-6").expect("band 6").0;
    rt.pointer_move(x + w * 0.5, y + h * 0.5);
    rt.frame(DT);
    assert_eq!(rt.state.networth.hover, Some(6));
    check(&rt, "hover on");

    rt.pointer_move(1.0, 1.0);
    rt.frame(DT);
    assert_eq!(rt.state.networth.hover, None);
    check(&rt, "hover off");
}
