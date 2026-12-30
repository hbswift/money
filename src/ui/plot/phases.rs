//! A savings line with a named transition. The two halves meet at
//! exactly the same sample, with no interpolated or duplicated years.

use rune::{Color, El, Shape, ShapeGradient, StrokeStyle, el, row, text};
use rune_kit::Kit;

use super::{Plot, VIEW, dot};
use crate::model::Money;
use crate::ui::theme;

pub(super) struct Phases {
    pub index: usize,
    pub after: Color,
    pub title: String,
}

impl Plot {
    /// Draw a single nonnegative series with separate colours before
    /// and after the marked point. Reserve headroom for its label.
    pub fn phases(mut self, index: usize, title: String, after: Color) -> Self {
        self.phases = Some(Phases { index, title, after });
        self
    }
}

pub(super) fn range(values: impl Iterator<Item = Money>) -> (f32, f32, f32) {
    let max = values.max().unwrap_or_default().to_units_f64().max(1.0) as f32;
    let step = super::tick_step(max * 1.25);
    (0.0, (max * 1.16 / step).ceil() * step, step)
}

impl Phases {
    pub fn paint(&self, k: &Kit, mut under: Shape, mut marks: Shape, points: &[[f32; 2]], before: Color) -> (Shape, Shape) {
        let i = self.index;
        for (part, ink) in [(&points[..=i], before), (&points[i..], self.after)] {
            if part.len() < 2 { continue; }
            if part.iter().any(|p| p[1] < VIEW) {
                let mut area = part.to_vec();
                area.extend([[part[part.len() - 1][0], VIEW], [part[0][0], VIEW]]);
                under = under.fill_gradient(area, ShapeGradient::vertical(
                    ink.alpha(if k.dark { 0.25 } else { 0.17 }), ink.alpha(0.006),
                ));
            }
            marks = marks.stroke(part.to_vec(), 2.5, ink);
        }
        if i + 1 < points.len() {
            let end = points[points.len() - 1];
            marks = dot(marks, end, 10.0, k.c.bg_base);
            marks = dot(marks, end, 6.7, self.after);
        }
        let at = points[i];
        under = under.stroke_styled(vec![at, [at[0], VIEW]], false, 1.0,
            StrokeStyle::new().with_dash_array([3.0, 3.0]), before.alpha(0.65));
        marks = dot(marks, at, 22.0, before.alpha(0.15));
        marks = dot(marks, at, 12.5, k.c.bg_base);
        marks = dot(marks, at, 8.5, before);
        (under, marks)
    }

    pub fn label(&self, k: &Kit, fraction: f32) -> El {
        let chip = row().h(24.0).px(16.0).radius(12.0).items_center().shrink_by(0.0)
            .fill(theme::selected(k)).child(text(self.title.clone()).font(k.ty.small_medium)
                .color(k.c.text_accent).single_line());
        let pin = row().w(0.0);
        let pin = if fraction < 0.15 { pin } else if fraction > 0.85 { pin.justify_end() } else { pin.justify_center() };
        row().key("phase-label").absolute(0.0, -6.0).w_full().a11y_hidden()
            .child(el().w_frac(fraction)).child(pin.child(chip))
    }
}
