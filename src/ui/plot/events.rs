//! Numbered events along a line, and a line that is a change: its plus signs, and the area
//! between it and zero. Events close together share one label, and each keeps its own line and
//! dot.

use rune::{Color, El, LineCap, Shape, StrokeStyle, el, row, text};
use rune_kit::Kit;

use super::{Plot, VIEW, dot};
use crate::ui::theme::tabular;

/// An event at a point of the last line.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: usize,
    pub number: usize,
    pub name: String,
    pub color: Color,
}

/// Room between two labels, in points.
const APART: f32 = 8.0;
/// Past this many characters a label says only its first and last number.
const LONG: usize = 9;

impl Plot {
    /// Marks events, in order of their points. `width` is the whole chart's, in points: what
    /// decides which labels are too close to stand apart. With no events the room over the plot
    /// for their numbers stays, so switching the last one off moves nothing.
    pub fn events(mut self, events: Vec<Event>, width: f32) -> Self {
        self.events = events;
        self.events_width = width;
        self
    }

    /// The line just added is a change: it is written with its sign and shaded to zero.
    pub fn change(mut self) -> Self {
        if let Some(l) = self.lines.last_mut() {
            l.change = true;
        }
        self.zero = true;
        self
    }
}

/// The area between a change and zero, and zero itself. Each stretch on one side of zero is a
/// shape of its own: the canvas can't fill one that crosses itself.
pub(super) fn to_zero(k: &Kit, mut under: Shape, points: &[[f32; 2]], zero: f32, ink: Color) -> Shape {
    for area in one_sided(points, zero) {
        under = under.fill(area, ink.alpha(if k.dark { 0.16 } else { 0.11 }));
    }
    under.line([0.0, zero], [VIEW, zero], 1.0, LineCap::Butt, k.c.border_strong)
}

/// How high the line through `points` is at `x`.
fn height(points: &[[f32; 2]], x: f32) -> f32 {
    let i = points.partition_point(|p| p[0] <= x);
    match (i.checked_sub(1).and_then(|j| points.get(j)), points.get(i)) {
        (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]),
        (Some(p), None) | (None, Some(p)) => p[1],
        (None, None) => 0.0,
    }
}

/// Closed shapes between two lines, for as long as the first one goes on, parted where they meet.
pub(super) fn between(line: &[[f32; 2]], base: &[[f32; 2]]) -> Vec<Vec<[f32; 2]>> {
    let (Some(start), Some(end)) = (line.first(), line.last()) else { return Vec::new() };
    let mut xs: Vec<f32> = line.iter().chain(base).map(|p| p[0]).filter(|x| (start[0]..=end[0]).contains(x)).collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    let apart: Vec<[f32; 2]> = xs.iter().map(|&x| [x, height(line, x) - height(base, x)]).collect();
    one_sided(&apart, 0.0).into_iter().map(|area| {
        let (from, to) = area.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
        let mut shape: Vec<[f32; 2]> = area.iter().map(|p| [p[0], height(base, p[0]) + p[1]]).collect();
        shape.extend(base.iter().rev().filter(|p| p[0] > from && p[0] < to));
        shape
    }).collect()
}

/// Closed shapes between `points` and `zero`, parted where the line touches or crosses it.
fn one_sided(points: &[[f32; 2]], zero: f32) -> Vec<Vec<[f32; 2]>> {
    let mut areas = Vec::new();
    let mut area: Vec<[f32; 2]> = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        let side = p[1] - zero;
        if let Some(&last) = i.checked_sub(1).and_then(|j| points.get(j)) {
            let was = last[1] - zero;
            if was * side < 0.0 {
                let cross = [last[0] + (p[0] - last[0]) * was / (was - side), zero];
                area.push(cross);
                areas.push(std::mem::replace(&mut area, vec![cross]));
            }
        }
        if area.is_empty() && side != 0.0 { area.push([p[0], zero]); }
        if side != 0.0 || !area.is_empty() { area.push(p); }
        if side == 0.0 {
            areas.push(std::mem::replace(&mut area, vec![p]));
        }
    }
    if let Some(end) = points.last() { area.push([end[0], zero]); }
    areas.push(area);
    areas.retain(|a| a.iter().any(|p| p[1] != zero));
    areas
}

impl Plot {
    /// The dashed lines and the dots, over the chart's lines.
    pub(super) fn event_marks(&self, k: &Kit, mut shape: Shape, x: &dyn Fn(usize) -> f32, y: &dyn Fn(crate::model::Money) -> f32) -> Shape {
        let Some(line) = self.lines.last() else { return shape };
        for (i, e) in self.events.iter().enumerate() {
            // The first event of a month stands for the month.
            if i > 0 && self.events[i - 1].at == e.at { continue; }
            let Some(v) = line.values.get(e.at) else { continue };
            let at = [x(e.at), y(*v)];
            shape = shape.stroke_styled(vec![[at[0], 0.0], [at[0], VIEW]], false, 1.0,
                StrokeStyle::new().with_dash_array([3.0, 3.0]), e.color.alpha(0.65));
            shape = dot(dot(shape, at, 12.0, k.c.bg_base), at, 8.0, e.color);
        }
        shape
    }

    /// The numbers over the plot, those too close to stand apart sharing a label.
    pub(super) fn event_labels(&self, k: &Kit, plot_w: f32, points: usize) -> Option<El> {
        if self.events.is_empty() { return None; }
        let style = tabular(k.ty.ui_medium);
        let at = |i: usize| if points < 2 { plot_w / 2.0 } else { i as f32 / (points - 1) as f32 * plot_w };
        let mut labels = el().key("event-labels").absolute(0.0, -24.0).w_full().h(20.0).a11y_hidden();
        for group in grouped(&self.events, &at, &|words| rune::text::measure(words, &[], style, None).0) {
            let (first, last) = (&self.events[group.start], &self.events[group.end - 1]);
            let ink = if group.len() == 1 { first.color } else { k.c.text_base };
            let middle = (at(first.at) + at(last.at)) / 2.0 / plot_w.max(1.0);
            labels = labels.child(row().key(format!("event-{}", first.number)).absolute(0.0, 0.0).w_full()
                .child(el().w_frac(middle))
                .child(row().w(0.0).justify_center().child(text(numbers(&self.events[group])).font(style).color(ink).single_line().shrink_by(0.0))));
        }
        Some(labels)
    }
}

/// Runs of events whose labels, each centred over its run, don't touch.
fn grouped(events: &[Event], at: &dyn Fn(usize) -> f32, measure: &dyn Fn(&str) -> f32) -> Vec<std::ops::Range<usize>> {
    let reach = |g: &std::ops::Range<usize>| {
        let middle = (at(events[g.start].at) + at(events[g.end - 1].at)) / 2.0;
        let half = measure(&numbers(&events[g.clone()])) / 2.0;
        (middle - half, middle + half)
    };
    let mut groups: Vec<std::ops::Range<usize>> = Vec::new();
    for i in 0..events.len() {
        let mut group = i..i + 1;
        // A wider label can reach the one before it too.
        while let Some(before) = groups.last() {
            if reach(before).1 + APART <= reach(&group).0 { break; }
            group = before.start..group.end;
            groups.pop();
        }
        groups.push(group);
    }
    groups
}

/// `1`, `1, 2`, `1–3`, `1–3, 5`: an event switched off leaves its number out.
fn numbers(events: &[Event]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for e in events {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == e.number => *last = e.number,
            _ => runs.push((e.number, e.number)),
        }
    }
    let words: Vec<String> = runs.iter().map(|&(a, b)| match b - a {
        0 => a.to_string(),
        1 => format!("{a}, {b}"),
        _ => format!("{a}\u{2013}{b}"),
    }).collect();
    let words = words.join(", ");
    match (events.first(), events.last()) {
        (Some(a), Some(b)) if words.chars().count() > LONG => format!("{}\u{2013}{}", a.number, b.number),
        _ => words,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(points: &[(usize, usize)]) -> Vec<Event> {
        points.iter().map(|&(number, at)| Event { at, number, name: String::new(), color: Color::default() }).collect()
    }

    fn labels(points: &[(usize, usize)]) -> Vec<String> {
        let events = at(points);
        // Each character is 8 points wide, and a month is 4.
        grouped(&events, &|i| i as f32 * 4.0, &|w| w.chars().count() as f32 * 8.0).into_iter().map(|g| numbers(&events[g])).collect()
    }

    #[test]
    fn labels_that_would_touch_are_joined() {
        assert_eq!(labels(&[(1, 18), (2, 26), (3, 56)]), ["1", "2", "3"]);
        assert_eq!(labels(&[(1, 18), (2, 18)]), ["1, 2"], "the same month");
        assert_eq!(labels(&[(1, 18), (2, 20), (3, 21), (4, 60)]), ["1\u{2013}3", "4"]);
        assert_eq!(labels(&[(1, 10), (3, 11), (4, 12), (6, 90)]), ["1, 3, 4", "6"], "2 and 5 are off");
        // Joining 3 and 4 makes a label wide enough to reach 2.
        assert_eq!(labels(&[(2, 50), (3, 55), (4, 57)]), ["2\u{2013}4"]);
        assert!(labels(&[]).is_empty());
    }

    #[test]
    fn a_change_is_shaded_on_each_side_of_zero_apart() {
        // Zero at 50: down to 70, back through zero halfway, up to 30, touching it at the end.
        let points = [[0.0, 50.0], [10.0, 50.0], [20.0, 70.0], [30.0, 30.0], [40.0, 50.0]];
        assert_eq!(one_sided(&points, 50.0), [
            vec![[10.0, 50.0], [20.0, 70.0], [25.0, 50.0]],
            vec![[25.0, 50.0], [30.0, 30.0], [40.0, 50.0]],
        ]);
        let ends_above = [[0.0, 20.0], [10.0, 30.0]];
        assert_eq!(one_sided(&ends_above, 50.0), [vec![[0.0, 50.0], [0.0, 20.0], [10.0, 30.0], [10.0, 50.0]]]);
        assert!(one_sided(&[[0.0, 50.0], [10.0, 50.0]], 50.0).is_empty());
    }

    #[test]
    fn two_lines_are_shaded_between_and_parted_where_they_cross() {
        // The line has points at 0, 20 and 40; the one under it bends at 10 and goes on past it.
        let line = [[0.0, 50.0], [20.0, 30.0], [40.0, 50.0]];
        let base = [[0.0, 50.0], [10.0, 50.0], [50.0, 30.0]];
        let areas = between(&line, &base);
        assert_eq!(areas.len(), 2, "above it, then below: {areas:?}");
        let cross = areas[0].iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        assert!((cross - 30.0).abs() < 1e-3 && (height(&line, cross) - height(&base, cross)).abs() < 1e-3, "{cross}");
        assert!(areas[0].contains(&[10.0, 50.0]) && areas[0].contains(&[20.0, 30.0]), "through both lines' points");
        assert_eq!(areas[1].iter().map(|p| p[0]).fold(f32::MIN, f32::max), 40.0, "no further than the line");
        assert!(between(&line, &line).is_empty() && between(&[], &base).is_empty());
    }

    #[test]
    fn a_crowd_says_its_first_and_last_number() {
        let odd: Vec<(usize, usize)> = (0..40).map(|i| (2 * i + 1, 20)).collect();
        assert_eq!(labels(&odd), ["1\u{2013}79"]);
        let spread: Vec<(usize, usize)> = (0..60).map(|i| (i + 1, i * 2)).collect();
        let drawn: usize = labels(&spread).iter().map(|l| l.chars().count() * 8 + 8).sum();
        assert!(drawn <= 59 * 8 + 48, "never more labels than there is room for: {:?}", labels(&spread));
    }
}
