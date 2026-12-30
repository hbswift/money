//! Small pictures of numbers: a bar split into parts, a sparkline, a row of mini bars.

use std::sync::OnceLock;

use rune::{Color, El, Pixels, Shape, canvas, el, row};

/// The same icon_128.png that packaging/icon/make_icon.py puts in Money.icns.
/// What it stands beside names the app, so the image is decorative.
pub fn app_icon(side: f32) -> El {
    static ICON: OnceLock<Pixels> = OnceLock::new();
    let pixels = ICON.get_or_init(|| {
        let (w, h, rgba) = rune::image::png_rgba_bytes(include_bytes!("../../assets/Money-128.png")).expect("embedded Money icon");
        Pixels::from_rgba(w, h, rgba)
    });
    el().size(side, side).pixels(pixels).a11y_hidden()
}

/// A bar `h` points tall split into parts by `ratios` (each 0–1), each its own colour, with a
/// small gap between. Parts too thin to see still show as a sliver.
pub fn split_bar(parts: &[(f64, Color)], h: f32) -> El {
    let mut r = row().w_full().h(h).gap(4.0).a11y_hidden();
    for (ratio, color) in parts {
        let grow = (*ratio as f32).max(0.004);
        r = r.child(el().grow(grow).w(0.0).min_w(2.0).h_full().radius(h / 2.0).fill(*color));
    }
    r
}

/// A circular breakdown. Gaps come out of the wedges, so the positions
/// on the dial reflect cumulative shares even with very small holdings.
pub fn ring(parts: &[(f64, Color)], size: f32, width: f32) -> El {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let mut shape = Shape::new();
    let c = size / 2.0;
    let radius = c - width / 2.0;
    let mut start = -FRAC_PI_2;
    let gaps = parts.iter().filter(|p| p.0 > 0.0).count() > 1;
    for &(ratio, color) in parts {
        if ratio <= 0.0 { continue; }
        let angle = ratio as f32 * TAU;
        let inset = if gaps { (2.2 / radius).min(angle / 4.0) } else { 0.0 };
        let steps = (radius * angle / 2.8).ceil().max(2.0) as usize;
        // A continuous mesh avoids drawing an antialiased seam at every
        // segment junction, especially on a wide ring at 1×.
        let pair = |i: usize| {
            let t = if !gaps && i == steps { 0.0 } else { i as f32 / steps as f32 };
            let angle = start + inset + (angle - 2.0 * inset) * t;
            let at = |r: f32| [c + angle.cos() * r, c + angle.sin() * r];
            [at(c), at(c - width)]
        };
        let mut points = Vec::with_capacity(6 * steps);
        let mut last = pair(0);
        for i in 1..=steps {
            let next = pair(i);
            points.extend([last[0], last[1], next[0], next[0], last[1], next[1]]);
            last = next;
        }
        shape = shape.triangles(points, [color]);
        start += angle;
    }
    canvas(shape.view_box(size, size)).size(size, size).a11y_hidden()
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
            let ink = if i + 1 == values.len() { color } else { color.alpha(0.36) };
            s = s.rounded_rect([i as f32 * slot, y, slot * 0.64, height], 2.0, ink);
        }
    }
    canvas(s).w(w).h(h).a11y_hidden()
}

/// Small preview of all scenario curves on a common scale.
pub fn fan(k: &rune_kit::Kit, annual: &[Vec<crate::model::Money>], scale: f32) -> El {
    let values = annual.iter().flatten().map(|m| m.to_units_f64());
    let (min, max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let mut shape = Shape::new();
    for (i, line) in annual.iter().enumerate() {
        let n = line.len().saturating_sub(1).max(1) as f32;
        let points: Vec<_> = line.iter().enumerate().map(|(j, m)| {
            let ratio = if max == min { 0.5 } else { (max - m.to_units_f64()) / (max - min) };
            [j as f32 / n * 72.0 * scale, (1.0 + ratio as f32 * 22.0) * scale]
        }).collect();
        shape = shape.stroke(points, 1.5, super::series_color(k, i).alpha(0.80));
    }
    canvas(shape).size(72.0 * scale, 24.0 * scale).a11y_hidden()
}
