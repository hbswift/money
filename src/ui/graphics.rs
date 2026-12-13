//! Small pictures of numbers: a bar split into parts, a sparkline, a row of mini bars.

use rune::{Color, El, Shape, canvas, el, row};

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

/// Monthly spending, including refunds below zero. Emphasise the most
/// recent month without drawing activity in future or empty months.
pub fn mini_bars(values: &[f64], color: Color, w: f32, h: f32) -> El {
    let low = values.iter().copied().fold(0.0f64, f64::min);
    let high = values.iter().copied().fold(0.0f64, f64::max);
    let mut s = Shape::new();
    if high > low {
        let slot = w / values.len() as f32;
        let scale = h / (high - low) as f32;
        for (i, &value) in values.iter().enumerate() {
            let y = (high - value.max(0.0)) as f32 * scale;
            let height = value.abs() as f32 * scale;
            let ink = if i + 1 == values.len() { color } else { color.alpha(0.51) };
            s = s.rounded_rect([i as f32 * slot, y, slot * 0.64, height], 2.0, ink);
        }
    }
    canvas(s).w(w).h(h).a11y_hidden()
}

/// Small preview of all scenario curves on a common scale.
pub fn fan(k: &rune_kit::Kit, annual: &[Vec<crate::model::Money>]) -> El {
    let values = annual.iter().flatten().map(|m| m.to_units_f64());
    let (min, max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let mut shape = Shape::new();
    for (i, line) in annual.iter().enumerate() {
        let n = line.len().saturating_sub(1).max(1) as f32;
        let points: Vec<_> = line.iter().enumerate().map(|(j, m)| {
            let ratio = if max == min { 0.5 } else { (max - m.to_units_f64()) / (max - min) };
            [j as f32 / n * 80.0, 1.0 + ratio as f32 * 35.0]
        }).collect();
        shape = shape.stroke(points, 1.6, super::series_color(k, i));
    }
    canvas(shape).size(80.0, 37.0).a11y_hidden()
}
