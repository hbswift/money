//! Small pictures of numbers: a bar split into parts, a sparkline, a row of mini bars.

use rune::{Color, El, LineCap, Shape, canvas, el, row};

/// A bar `h` points tall split into parts by `ratios` (each 0–1), each its own colour, with a
/// hairline gap between. Parts too thin to see still show as a sliver.
pub fn split_bar(parts: &[(f64, Color)], h: f32) -> El {
    let mut r = row().w_full().h(h).gap(2.0).a11y_hidden();
    for (ratio, color) in parts {
        let grow = (*ratio as f32).max(0.004);
        r = r.child(el().grow(grow).w(0.0).min_w(2.0).h_full().radius(h / 2.0).fill(*color));
    }
    r
}

/// A line through `values` in a `w`×`h` box, scaled to their own range.
pub fn sparkline(values: &[f64], color: Color, w: f32, h: f32) -> El {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let (lo, hi) = finite.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let mut s = Shape::new();
    if finite.len() > 1 && lo.is_finite() {
        let span = if hi - lo < 1e-9 { 1.0 } else { hi - lo };
        let n = (values.len() - 1).max(1) as f32;
        let pts: Vec<[f32; 2]> = values
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_finite())
            .map(|(i, v)| [i as f32 / n * 100.0, (90.0 - ((v - lo) / span) as f32 * 80.0)])
            .collect();
        s = s.stroke(pts, 1.25, color);
    }
    canvas(s.view_box(100.0, 100.0)).w(w).h(h).a11y_hidden()
}

/// Upright bars for `values` (all ≥ 0) in a `w`×`h` box, from zero.
pub fn mini_bars(values: &[f64], color: Color, w: f32, h: f32) -> El {
    let hi = values.iter().copied().fold(0.0f64, f64::max);
    let n = values.len().max(1) as f32;
    let slot = 100.0 / n;
    let mut s = Shape::new();
    if hi > 0.0 {
        for (i, v) in values.iter().enumerate() {
            let bh = (*v / hi) as f32 * 100.0;
            if bh <= 0.0 {
                continue;
            }
            let x = i as f32 * slot + slot * 0.15;
            s = s.rect([x, 100.0 - bh, slot * 0.7, bh], color);
        }
    }
    let _ = LineCap::Butt;
    canvas(s.view_box(100.0, 100.0)).w(w).h(h).a11y_hidden()
}
