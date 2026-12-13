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
