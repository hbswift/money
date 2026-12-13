//! Money's own line chart, drawn on a canvas, for what the kit's `LineChart` can't show: a
//! line named at its end with its figure, the spread between two lines shaded, a dot on the
//! latest point, and two points marked (the snapshots a comparison shows) with the stretch
//! between them shaded.
//!
//! ```ignore
//! Plot::new("projections/chart", sym)
//!     .label("Net worth over 10 years")
//!     .labels(years)                                   // one per point
//!     .line("Optimistic", values, color)               // repeat per line
//!     .band(0, 2)                                      // shade between lines 0 and 2
//!     .end_labels()                                    // "$2.02M Optimistic" at each end
//!     .x_labels([(0, "Now"), (24, "2028")])            // which points get an x label
//!     .hovered(ui.hover).on_hover(|s: &mut App, i| s.projections.hover = i)
//!     .build(k)
//! ```
//!
//! The first and last points sit on the plot edges. Hover targets extend
//! halfway to the adjacent point in either direction. Every band is a list item named with its values,
//! so the chart reads the same to assistive technology as the kit's.

use std::rc::Rc;

use rune::{Align, Color, El, LineCap, Shape, ShapeGradient, StrokeStyle, canvas, col, el, row, text};
use rune_kit::Kit;

use super::chart::nice_range;
use super::theme::{self, tabular};
use crate::model::{Date, Money};

const VIEW: f32 = 100.0;

type Hover = Rc<dyn Fn(El, Option<usize>) -> El>;

struct Line {
    name: String,
    values: Vec<Money>,
    color: Color,
    /// The values are amounts owed: one below zero is read out as a credit, not a minus.
    owed: bool,
}

impl Line {
    /// The value at point `i` in words, for the readout and for assistive technology.
    fn words(&self, i: usize, symbol: &str) -> String {
        match self.values.get(i) {
            None => "–".to_owned(),
            // (A credit that rounds to nothing as shown is "$0", not "$0 credit".)
            Some(v) if self.owed && v.is_negative() => {
                let shown = v.abs().format_compact(symbol);
                if shown == format!("{symbol}0") { shown } else { format!("{shown} credit") }
            }
            Some(v) => v.format_compact(symbol),
        }
    }
}

pub struct Plot {
    key: String,
    symbol: String,
    label: Option<String>,
    labels: Vec<String>,
    lines: Vec<Line>,
    band: Option<(usize, usize)>,
    end_labels: bool,
    end_dot: bool,
    area: bool,
    marks: Vec<usize>,
    x_labels: Vec<(usize, String)>,
    height: f32,
    zero: bool,
    hovered: Option<usize>,
    hover: Option<Hover>,
}

impl Plot {
    pub fn new(key: impl Into<String>, symbol: &str) -> Plot {
        Plot {
            key: key.into(),
            symbol: symbol.to_owned(),
            label: None,
            labels: Vec::new(),
            lines: Vec::new(),
            band: None,
            end_labels: false,
            end_dot: false,
            area: false,
            marks: Vec::new(),
            x_labels: Vec::new(),
            height: 160.0,
            zero: false,
            hovered: None,
            hover: None,
        }
    }

    /// The accessible name.
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }

    /// One label per point (read by assistive technology and the hover readout).
    pub fn labels<I: IntoIterator<Item = T>, T: Into<String>>(mut self, labels: I) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    pub fn line(mut self, name: impl Into<String>, values: Vec<Money>, color: Color) -> Self {
        self.lines.push(Line { name: name.into(), values, color, owed: false });
        self
    }

    /// The line just added is of amounts owed (a debt's balance, the liabilities' total): a
    /// value below zero reads `$120 credit` in the readout, as it does on the rest of the page.
    pub fn owed(mut self) -> Self {
        if let Some(l) = self.lines.last_mut() {
            l.owed = true;
        }
        self
    }

    /// Shades the area between lines `a` and `b`.
    pub fn band(mut self, a: usize, b: usize) -> Self {
        self.band = Some((a, b));
        self
    }

    /// Names each line at its end, with its last figure (compact).
    pub fn end_labels(mut self) -> Self {
        self.end_labels = true;
        self
    }

    /// A dot on each line's last point.
    pub fn end_dot(mut self) -> Self {
        self.end_dot = true;
        self
    }

    /// Fill beneath a single history line, and put amounts on its right.
    pub fn history(mut self) -> Self {
        self.area = true;
        self.end_dot = true;
        self
    }

    /// Points to mark with a ring; with two, the stretch between them is shaded.
    pub fn marks(mut self, marks: impl IntoIterator<Item = usize>) -> Self {
        self.marks = marks.into_iter().collect();
        self
    }

    /// Which points get an x label, and what it says.
    pub fn x_labels<I: IntoIterator<Item = (usize, T)>, T: Into<String>>(mut self, labels: I) -> Self {
        self.x_labels = labels.into_iter().map(|(i, t)| (i, t.into())).collect();
        self
    }

    /// The plot's height in points (default 160).
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    /// Keeps zero on the value axis.
    pub fn include_zero(mut self) -> Self {
        self.zero = true;
        self
    }

    pub fn hovered(mut self, i: Option<usize>) -> Self {
        self.hovered = i;
        self
    }

    pub fn on_hover<S: 'static>(mut self, f: impl Fn(&mut S, Option<usize>) + 'static) -> Self {
        let f = Rc::new(f);
        self.hover = Some(Rc::new(move |e: El, at: Option<usize>| {
            let f = f.clone();
            match at {
                Some(i) => e.on_hover(move |s: &mut S| f(s, Some(i))),
                None => e.on_hover_change(move |s: &mut S, inside: bool, _| {
                    if !inside {
                        f(s, None)
                    }
                }),
            }
        }));
        self
    }

    fn points(&self) -> usize {
        self.lines.iter().map(|l| l.values.len()).max().unwrap_or(0).max(self.labels.len())
    }

    pub fn build(self, k: &Kit) -> El {
        let n = self.points().max(1);
        let all = self.lines.iter().flat_map(|l| l.values.iter().copied());
        let (lo, hi, step) = if self.area {
            history_range(all)
        } else {
            let (lo, hi) = if self.zero { nice_range(all.chain([Money::ZERO])) } else { nice_range(all) };
            (lo, hi, tick_step(hi - lo))
        };
        let frac = |m: Money| ((m.to_units_f64() as f32 - lo) / (hi - lo)).clamp(0.0, 1.0);
        let y = |m: Money| (1.0 - frac(m)) * VIEW;
        let x = |i: usize| if n == 1 { VIEW / 2.0 } else { i as f32 / (n - 1) as f32 * VIEW };
        let band_width = |i: usize| {
            if n == 1 { 1.0 } else if i == 0 || i + 1 == n { 0.5 / (n - 1) as f32 } else { 1.0 / (n - 1) as f32 }
        };
        let c = &k.c;
        let font = theme::body(11.7, 445.0, 16.0);
        let mut ticks = Vec::new();
        let mut t = (lo / step).ceil() * step;
        let mut grid = Shape::new();
        let mut axis_w = 40.0_f32;
        let h = self.height;
        while t <= hi + step * 1e-3 && ticks.len() < 12 {
            let at = (1.0 - (t - lo) / (hi - lo)) * h;
            let words = Money::from_units_f64(f64::from(t)).format_compact(&self.symbol);
            axis_w = axis_w.max(rune::text::measure(&words, &[], font, None).0.ceil() + 2.0);
            // A short plot may not have space for every tick label.
            if ticks.last().is_none_or(|(prev, _): &(f32, String)| prev - at > 16.0) {
                ticks.push((at, words));
                let gy = at / h * VIEW;
                grid = if gy > VIEW - 0.1 {
                    grid.line([0.0, gy], [VIEW, gy], 1.0, LineCap::Butt, c.border_weak)
                } else {
                    grid.stroke_styled(vec![[0.0, gy], [VIEW, gy]], false, 1.0,
                        StrokeStyle::new().with_dash_array([3.0, 3.0]), c.border_weak)
                };
            }
            t += step;
        }
        let mut under = Shape::new();
        if let [a, b] = self.marks[..] {
            let (l, r) = (x(a.min(b)), x(a.max(b)));
            let ink = self.lines.first().map_or(c.hover, |line| line.color);
            under = under.rect([l, 0.0, r - l, VIEW], ink.alpha(0.09));
            for at in [l, r] {
                under = under.line([at, 0.0], [at, VIEW], 1.0, LineCap::Butt, ink.alpha(0.42));
            }
        }
        if let Some((a, b)) = self.band
            && let (Some(la), Some(lb)) = (self.lines.get(a), self.lines.get(b))
        {
            let m = la.values.len().min(lb.values.len());
            if m > 1 {
                let mut poly: Vec<[f32; 2]> = (0..m).map(|i| [x(i), y(la.values[i])]).collect();
                poly.extend((0..m).rev().map(|i| [x(i), y(lb.values[i])]));
                under = under.fill_gradient(poly, ShapeGradient::vertical(lb.color.alpha(0.16), la.color.alpha(0.035)));
            }
        }
        let mut marks = Shape::new();
        if let Some(i) = self.hovered.filter(|&i| i < n) {
            marks = marks.line([x(i), 0.0], [x(i), VIEW], 1.0, LineCap::Butt, c.border_base);
        }
        for l in &self.lines {
            let pts: Vec<[f32; 2]> = l.values.iter().enumerate().map(|(i, v)| [x(i), y(*v)]).collect();
            if pts.len() > 1 {
                let path = if self.area && pts.len() < 100 { rounded(&pts) } else { pts.clone() };
                if self.area && self.lines.len() == 1 {
                    let mut area = path.clone();
                    area.extend([[VIEW, VIEW], [0.0, VIEW]]);
                    under = under.fill_gradient(area, ShapeGradient::vertical(
                        l.color.alpha(if k.dark { 0.28 } else { 0.22 }), l.color.alpha(0.005),
                    ));
                }
                marks = marks.stroke(path, 2.4, l.color);
            }
            if (self.end_dot || self.end_labels || pts.len() == 1) && let Some(p) = pts.last() {
                if self.area && self.marks.is_empty() {
                    marks = dot(marks, *p, 20.0, l.color.alpha(0.15));
                }
                marks = dot(marks, *p, 11.0, c.bg_base);
                marks = dot(marks, *p, 7.5, l.color);
            }
            for &m in &self.marks {
                if let Some(p) = pts.get(m) {
                    if m + 1 == pts.len() && self.end_dot { continue; }
                    marks = dot(marks, *p, 10.0, l.color);
                    marks = dot(marks, *p, 6.5, c.bg_base);
                }
            }
            if let Some(p) = self.hovered.and_then(|i| pts.get(i)) {
                marks = dot(marks, *p, 11.0, c.bg_base);
                marks = dot(marks, *p, 8.0, l.color);
            }
        }
        let mut axis = el().key("y-axis").w(axis_w).h(h).a11y_hidden();
        for (at, words) in ticks {
            axis = axis.child(text(words).font(font).color(c.text_muted).single_line().w(axis_w).align(Align::End).absolute(0.0, at - 8.0));
        }
        let plane = |key, shape: Shape| canvas(shape.view_box(VIEW, VIEW))
            .key(key).absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
        let mut plot = el().key(format!("{}-plot", self.key)).w_full().h(h)
            .child(plane("grid", grid)).child(plane("under", under)).child(plane("marks", marks));
        let mut hits = row().key("bands").role("list").absolute(0.0, 0.0).w_full().h_full();
        for i in 0..n {
            let band = el().key(format!("{}-band-{i}", self.key)).role("listitem").label(self.item(i)).position_in_set(i + 1, n).w_frac(band_width(i)).h_full();
            hits = hits.child(match &self.hover {
                Some(hv) => hv(band, Some(i)),
                None => band,
            });
        }
        plot = plot.child(hits);
        if let Some(hv) = &self.hover {
            plot = hv(plot, None);
        }

        let mut xs = row().key("x-axis").w_full().pt(10.0).h(26.0).a11y_hidden();
        for i in 0..n {
            let slot = row().w_frac(band_width(i)).min_w(0.0);
            let mut slot = if i == 0 { slot } else if i == n - 1 { slot.justify_end() } else { slot.justify_center() };
            if let Some((_, words)) = self.x_labels.iter().find(|(j, _)| *j == i) {
                slot = slot.child(text(words.clone()).font(font).color(c.text_muted).single_line().shrink_by(0.0));
            }
            xs = xs.child(slot);
        }
        let body = col().grow(1.0).w(0.0).min_w(0.0).child(plot).child(xs);
        let mut frame = row().key("frame").w_full().items_start().pt(8.0);
        frame = if self.area {
            frame.child(body).child(axis.ml(13.0))
        } else {
            frame.child(axis.mr(12.0)).child(body)
        };
        if self.end_labels {
            frame = frame.child(self.gutter(k, h, &y));
        }
        let mut root = col().key(self.key.clone()).role("group").w_full().child(frame);
        if let Some(l) = &self.label {
            root = root.label(l.clone());
        }
        // Keep targets stationary as the pointer moves through them.
        if let Some(i) = self.hovered.filter(|&i| i < n) {
            root = root.child(self.readout(k, i).absolute(0.0, 0.0).radius(10.0)
                .px(10.0).py(6.0).fill(theme::card_fill(k)).border(1.0, k.c.border_weak)
                .shadow(3.0, 12.0, k.c.black.alpha(0.09)));
        }
        root
    }

    /// The end labels, nudged apart so they never overlap.
    fn gutter(&self, k: &Kit, h: f32, y: &dyn Fn(Money) -> f32) -> El {
        const LINE: f32 = 20.0;
        let mut ends: Vec<(f32, &Line, Money)> =
            self.lines.iter().filter_map(|l| l.values.last().map(|v| (y(*v) / VIEW * h, l, *v))).collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut placed: Vec<f32> = Vec::new();
        for (at, ..) in &ends {
            let lowest = placed.last().map_or(f32::MIN, |p| p + LINE);
            placed.push(at.max(lowest));
        }
        // Pushed past the bottom: shift the stack up.
        if let Some(over) = placed.last().map(|p| p + LINE / 2.0 - h).filter(|o| *o > 0.0) {
            for p in &mut placed {
                *p -= over;
            }
        }
        let mut g = el().key("end-labels").w(150.0).h(h).ml(10.0).a11y_hidden();
        for ((_, l, v), at) in ends.iter().zip(placed) {
            let words = row()
                .gap(6.0)
                .items_center()
                .absolute(0.0, at - LINE / 2.0)
                .w(150.0)
                .h(LINE)
                .child(text(v.format_compact(&self.symbol)).font(tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
                .child(text(l.name.clone()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0));
            g = g.child(words);
        }
        g
    }

    /// The hovered point's label and each line's value there.
    fn readout(&self, k: &Kit, i: usize) -> El {
        // Several lines' values don't fit one row in a narrow card: they wrap under each other.
        let mut r = row().key("readout").w_full().min_h(18.0).gap(12.0).items_center().min_w(0.0).flex_wrap();
        if let Some(l) = self.labels.get(i) {
            r = r.child(text(l.clone()).font(k.ty.small).color(k.c.text_muted).single_line());
        }
        for l in &self.lines {
            let v = l.words(i, &self.symbol);
            r = r.child(
                row()
                    .gap(5.0)
                    .items_center()
                    .child(el().size(7.0, 7.0).radius(3.5).fill(l.color))
                    .child(text(format!("{} {v}", l.name)).font(tabular(k.ty.small)).color(k.c.text_base).single_line()),
            );
        }
        r
    }

    /// What assistive technology reads for point `i`: `Jun 2025: Net worth $412K`.
    fn item(&self, i: usize) -> String {
        let head = self.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
        let values: Vec<String> = self
            .lines
            .iter()
            .map(|l| format!("{} {}", l.name, l.words(i, &self.symbol)))
            .collect();
        format!("{head}: {}", values.join(", "))
    }
}

/// Ease the final tenth of each segment into its neighbour. Both halves
/// pass through the original sample and stay within their endpoints,
/// including at a local minimum or maximum.
fn rounded(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut path = vec![points[0]];
    for slice in points.windows(3) {
        let [a, b, c] = [slice[0], slice[1], slice[2]];
        let (before, after) = (b[1] - a[1], c[1] - b[1]);
        let slope = if before * after > 0.0 { before.signum() * before.abs().min(after.abs()) } else { 0.0 };
        for j in -4..=4 {
            let t = j as f32 / 4.0;
            let dy = if j < 0 { before } else { after };
            let rise = slope + (dy - slope) * t.abs() * (2.0 - t.abs());
            path.push([b[0] + 0.13 * t * (c[0] - b[0]), b[1] + 0.13 * t * rise]);
        }
    }
    path.push(points[points.len() - 1]);
    path
}

/// A round dot `d` points across at `at`.
fn dot(s: Shape, at: [f32; 2], d: f32, ink: Color) -> Shape {
    s.line(at, [at[0] + 1e-3, at[1]], d, LineCap::Round, ink)
}

/// Keep useful resolution when a history varies only a little. The top
/// need not round up a whole tick when the high point is just past one.
fn history_range(values: impl Iterator<Item = Money>) -> (f32, f32, f32) {
    let (min, max) = values.map(Money::to_units_f64)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    if !min.is_finite() { return (0.0, 1.0, 0.25); }
    let span = (max - min).max(max.abs().max(min.abs()) * 0.02).max(1.0);
    let unit = 10f64.powf((span / 4.0).log10().floor());
    let step = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].into_iter()
        .map(|multiple| multiple * unit)
        .min_by(|a, b| (a - span / 4.0).abs().total_cmp(&(b - span / 4.0).abs()))
        .unwrap_or(unit);
    let pad = (span - (max - min)) * 0.5 + 0.048 * span;
    let mut lo = ((min - pad) / step).floor() * step;
    let mut hi = max + pad;
    if min >= 0.0 { lo = lo.max(0.0); }
    if max <= 0.0 && min < 0.0 { hi = hi.min(0.0); }
    (lo as f32, hi as f32, step as f32)
}

/// Calendar intervals ending on the latest recorded date. Shared by the
/// overview and account pages, each with its own selection and hover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    SixMonths,
    Year,
    #[default]
    All,
}

impl Range {
    pub fn slice<T>(self, history: &[T], date: impl Fn(&T) -> Date) -> &[T] {
        let months = match self { Self::SixMonths => 6, Self::Year => 12, Self::All => return history };
        let Some(end) = history.last() else { return history; };
        let start = date(end).add_months(-months);
        &history[history.partition_point(|entry| date(entry) < start)..]
    }

    pub fn picker<S: 'static>(self, k: &Kit, key: &str, choose: impl Fn(&mut S, Self) + Clone + 'static) -> El {
        let options = [Self::SixMonths, Self::Year, Self::All];
        let selected = options.iter().position(|r| *r == self);
        rune_kit::SegmentedControl::new(&["6M", "1Y", "All"], selected).label("History range")
            .help(0, "Last six months").help(1, "Last year").help(2, "All snapshots")
            .segment_size(39.5, 27.0)
            .on_pick(move |s: &mut S, i: usize, _: &mut rune::Tx| {
                if let Some(range) = options.get(i) { choose(s, *range); }
            })
            .build(&theme::segments(k)).key(key.to_owned())
    }
}

pub fn period(first: Date, last: Date) -> String {
    if first == last { last.short() }
    else if first.month_year() == last.month_year() { format!("{} – {}", first.short(), last.short()) }
    else { format!("{} – {}", first.month_year(), last.month_year()) }
}

/// Include both ends, writing the year at the first tick and when it changes.
pub fn dates(dates: &[Date], narrow: bool) -> Vec<(usize, String)> {
    let n = dates.len();
    if n < 2 { return Vec::new(); }
    let steps = (n - 1).min(if narrow { 1 } else { 4 });
    let daily = dates.windows(2).any(|p| p[0].month_year() == p[1].month_year());
    let mut year = None;
    (0..=steps).map(|j| {
        let i = (n - 1) * j / steps;
        let d = dates[i];
        let words = if daily {
            format!("{} {}", d.month_short(), d.day())
        } else if year == Some(d.year()) {
            d.month_short().to_owned()
        } else {
            d.month_year()
        };
        year = Some(d.year());
        (i, words)
    }).collect()
}

/// A round gridline step for a span: 1, 2, 2.5 or 5 times a power of ten, about four steps.
fn tick_step(span: f32) -> f32 {
    let raw = (span / 5.0).max(1e-6);
    let p = 10f32.powf(raw.log10().floor());
    p * [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|m| raw / p <= *m).unwrap_or(10.0)
}

/// Which of `n` points get an x label so that at most `max` do, always including the first and
/// the step landing on round positions: every ⌈n / max⌉th point.
pub fn every_nth(n: usize, max: usize) -> impl Iterator<Item = usize> {
    let stride = n.div_ceil(max.max(1)).max(1);
    (0..n).step_by(stride)
}
