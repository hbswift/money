//! Points that stand where their dates are: snapshots, which fall on any day, beside a forecast
//! that has a line of its own through its months.

use std::hash::{Hash, Hasher};

use rune::{El, LineCap, Shape, StrokeStyle, el, row, text};
use rune_kit::Kit;

use super::events::between;
use super::{Plot, VIEW, dot};
use crate::model::Money;

/// Where the points are along the axis, and what goes with them. Places are from 0 to 1.
pub struct Dated {
    /// Each point's, in order.
    pub at: Vec<f32>,
    /// What was forecast, when the chart has it: the second line is drawn dashed through these,
    /// whose values at the points are the line's own, and the space between the two is shaded.
    pub forecast: Vec<(f32, Money)>,
    /// The points with nothing recorded for long after them: what joins them to the next is faint.
    pub gaps: Vec<usize>,
    /// The point the page's figures are for.
    pub picked: usize,
    pub x_labels: Vec<(f32, String)>,
}

impl Plot {
    pub fn dated(mut self, dated: Dated) -> Self {
        self.dated = Some(dated);
        self
    }

    /// Pressing a point.
    pub fn on_pick<S: 'static>(mut self, f: impl Fn(&mut S, usize, &mut rune::Tx) + Clone + 'static) -> Self {
        self.pick = Some(std::rc::Rc::new(move |e: El, i: usize| {
            let f = f.clone();
            e.cursor(rune::Cursor::Pointer).on_press(move |s: &mut S, tx: &mut rune::Tx| f(s, i, tx))
        }));
        self
    }

    /// Where point `i` of `n` is, from 0 to 1.
    pub(super) fn place(&self, i: usize, n: usize) -> f32 {
        match &self.dated {
            Some(d) => d.at.get(i).copied().unwrap_or(1.0),
            None if n == 1 => 0.5,
            None => i as f32 / (n - 1) as f32,
        }
    }

    /// How much of the width answers for point `i`: halfway to the next on either side.
    pub(super) fn band_width(&self, i: usize, n: usize) -> f32 {
        if n == 1 { return 1.0 }
        let edge = |i: usize| (self.place(i, n) + self.place(i + 1, n)) / 2.0;
        let start = if i == 0 { 0.0 } else { edge(i - 1) };
        let end = if i + 1 == n { 1.0 } else { edge(i) };
        end - start
    }
}

/// Whether point `i` of `n` has a gap, or nothing, on both sides of it.
fn alone(gaps: &[usize], i: usize, n: usize) -> bool {
    !gaps.is_empty() && (i + 1 == n || gaps.contains(&i)) && (i == 0 || gaps.contains(&(i - 1)))
}

impl Dated {
    /// Draws the line with the index `line`, through `points`.
    pub(super) fn paint(&self, k: &Kit, (mut under, mut lines): (Shape, Shape), line: usize, points: &[[f32; 2]], ink: rune::Color, y: &dyn Fn(Money) -> f32) -> (Shape, Shape) {
        let forecast: Vec<[f32; 2]> = self.forecast.iter().map(|(x, v)| [x * VIEW, y(*v)]).collect();
        if line == 0 {
            for area in between(points, &forecast).into_iter().filter(|_| !forecast.is_empty()) {
                under = under.fill(area, ink.alpha(if k.dark { 0.16 } else { 0.11 }));
            }
            let mut from = 0;
            for &gap in self.gaps.iter().filter(|g| *g + 1 < points.len()) {
                if gap > from { lines = lines.stroke(points[from..=gap].to_vec(), 2.4, ink); }
                lines = lines.line(points[gap], points[gap + 1], 2.4, LineCap::Butt, ink.alpha(0.35));
                from = gap + 1;
            }
            if from + 1 < points.len() { lines = lines.stroke(points[from..].to_vec(), 2.4, ink); }
        } else {
            lines = lines.stroke_styled(forecast, false, 2.0, StrokeStyle::new().with_dash_array([6.0, 4.0]), ink);
        }
        // A snapshot between two gaps has no line of its own to be seen by.
        for (i, p) in points.iter().enumerate().filter(|(i, _)| line == 0 && alone(&self.gaps, *i, points.len())) {
            if i != self.picked { lines = dot(lines, *p, 4.0, ink); }
        }
        (under, lines)
    }

    /// Each line at the point picked, the first line's dot over the others'.
    pub(super) fn dots(&self, k: &Kit, mut shape: Shape, lines: &[super::Line], x: &dyn Fn(usize) -> f32, y: &dyn Fn(Money) -> f32) -> Shape {
        for l in lines.iter().rev() {
            let Some(v) = l.values.get(self.picked) else { continue };
            let at = [x(self.picked), y(*v)];
            shape = dot(dot(shape, at, 11.0, k.c.bg_base), at, 7.5, l.color);
        }
        shape
    }

    pub(super) fn axis(&self, k: &Kit) -> Vec<El> {
        self.x_labels.iter().map(|(at, words)| {
            let pin = row().w(0.0);
            let pin = if *at < 0.02 { pin } else if *at > 0.98 { pin.justify_end() } else { pin.justify_center() };
            row().absolute(0.0, 8.0).w_full().child(el().w_frac(*at))
                .child(pin.child(text(words.clone()).font(k.ty.small).color(k.c.text_muted).single_line().shrink_by(0.0)))
        }).collect()
    }

    pub(super) fn hash(&self, h: &mut impl Hasher) {
        let places = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        (places(&self.at), &self.gaps, self.picked).hash(h);
        for (x, v) in &self.forecast { (x.to_bits(), v).hash(h); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_with_gaps_around_it_gets_a_dot() {
        let dots = |gaps: &[usize], n: usize| (0..n).filter(|i| alone(gaps, *i, n)).collect::<Vec<_>>();
        assert_eq!(dots(&[1, 3], 5), [4], "the last, after a gap");
        assert_eq!(dots(&[0, 2, 3], 5), [0, 3, 4]);
        assert!(dots(&[], 1).is_empty() && dots(&[1], 4).is_empty());
    }
}
