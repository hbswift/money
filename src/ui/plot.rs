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

mod dated;
mod events;
mod history;
mod labels;
mod phases;

use phases::Phases;

pub use dated::Dated;
pub use events::{Event, event_ink};
pub use history::{Range, dates, period};
pub use labels::{clear_cache, every_nth};
#[cfg(test)]
pub use labels::caches_populated;
use labels::{CachedBands, CachedPlanes, cached_bands, cached_planes, history_range, rounded, tick_step};
use std::rc::Rc;

use rune::{Align, Color, El, LineCap, Shape, ShapeGradient, StrokeStyle, canvas, col, el, row, text};
use rune_kit::Kit;

use super::chart::nice_range;
use super::theme;
use crate::model::{Money, MoneyFmt, MoneyFmtOwned};

const VIEW: f32 = 100.0;

type Hover = Rc<dyn Fn(El, Option<usize>) -> El>;
type Pick = Rc<dyn Fn(El, usize) -> El>;
type EventPress = (&'static str, Rc<dyn Fn(El, Vec<usize>) -> El>);

struct Line {
    name: String,
    values: Vec<Money>,
    color: Color,
    /// The values are amounts owed: one below zero is read out as a credit, not a minus.
    owed: bool,
    /// The values are changes: written with their sign.
    change: bool,
}

/// Emphasise the scenario being edited and the first month it
/// reaches its next milestone, if one falls inside the horizon.
struct Forecast {
    series: usize,
    crossing: Option<usize>,
}

pub struct Plot {
    key: String,
    fmt: MoneyFmtOwned,
    label: Option<String>,
    labels: Rc<Vec<String>>,
    lines: Vec<Line>,
    band: Option<(usize, usize)>,
    forecast: Option<Forecast>,
    phases: Option<Phases>,
    end_labels: bool,
    end_dot: bool,
    area: bool,
    marks: Vec<usize>,
    events: Vec<Event>,
    events_width: f32,
    event_press: Option<EventPress>,
    x_labels: Vec<(usize, String)>,
    height: f32,
    zero: bool,
    readout_below: Option<usize>,
    hovered: Option<usize>,
    hover: Option<Hover>,
    pick: Option<Pick>,
    dated: Option<Dated>,
}

impl Plot {
    pub fn forecast(mut self, series: usize, crossing: Option<usize>) -> Self {
        self.forecast = Some(Forecast { series, crossing });
        self.end_labels = true;
        self.zero = true;
        self
    }

    pub fn new(key: impl Into<String>, fmt: MoneyFmt<'_>) -> Plot {
        Plot {
            key: key.into(),
            fmt: fmt.to_owned(),
            label: None,
            labels: Rc::new(Vec::new()),
            lines: Vec::new(),
            band: None,
            forecast: None,
            phases: None,
            end_labels: false,
            end_dot: false,
            area: false,
            marks: Vec::new(),
            events: Vec::new(),
            events_width: 0.0,
            event_press: None,
            x_labels: Vec::new(),
            height: 160.0,
            zero: false,
            readout_below: None,
            hovered: None,
            hover: None,
            pick: None,
            dated: None,
        }
    }

    /// The accessible name.
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }

    /// One label per point (read by assistive technology and the hover readout).
    pub fn labels<I: IntoIterator<Item = T>, T: Into<String>>(mut self, labels: I) -> Self {
        self.labels = Rc::new(labels.into_iter().map(Into::into).collect());
        self
    }

    /// Reuses a cached label slice without cloning each label string.
    pub fn shared_labels(mut self, labels: Rc<Vec<String>>) -> Self {
        self.labels = labels;
        self
    }

    pub fn line(mut self, name: impl Into<String>, values: Vec<Money>, color: Color) -> Self {
        self.lines.push(Line { name: name.into(), values, color, owed: false, change: false });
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
        self.end_dot()
    }

    /// Reserve a row below the axes for the readout. It doubles as the legend for
    /// the selected snapshot while the pointer is outside the chart.
    pub fn readout_below(mut self, selected: Option<usize>) -> Self {
        self.readout_below = selected;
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
        if self.fmt.is_hidden() {
            return super::privacy::chart_hidden(k, self.key, self.label.unwrap_or_default(), self.height + 32.0);
        }
        let n = self.points().max(1);
        let all = self.lines.iter().flat_map(|l| l.values.iter().copied()).chain(self.dated.iter().flat_map(|d| d.forecast.iter().map(|f| f.1)));
        let (lo, hi, step) = if self.phases.is_some() {
            phases::range(all)
        } else if self.forecast.is_some() {
            history_range(all.chain([Money::ZERO]))
        } else if self.area {
            history_range(all)
        } else if self.lines.first().is_some_and(|l| l.change) && all.clone().all(|v| v.is_zero()) {
            // Nothing but zero: a flat line halfway up, and only its own tick.
            (-1.0, 1.0, 2.0)
        } else {
            let (lo, hi) = if self.zero { nice_range(all.chain([Money::ZERO])) } else { nice_range(all) };
            (lo, hi, tick_step(hi - lo))
        };
        let frac = |m: Money| ((m.to_units_f64() as f32 - lo) / (hi - lo)).clamp(0.0, 1.0);
        let y = |m: Money| (1.0 - frac(m)) * VIEW;
        let x = |i: usize| self.place(i, n) * VIEW;
        let c = &k.c;
        let font = k.ty.small;
        let h = self.height;
        let first = (lo / step - 1e-4).ceil() as i32;
        let last = (hi / step + 1e-4).floor() as i32;
        let static_ver = self.static_version(k);
        let plane = |key, shape: Shape| canvas(shape.view_box(VIEW, VIEW))
            .key(key).absolute(0.0, 0.0).w_full().h_full().a11y_hidden();

        let cached = cached_planes(static_ver, || {
            let mut ticks = Vec::new();
            let mut grid = Shape::new();
            let mut axis_w = if self.phases.is_some() { 34.0_f32 } else { 40.0 };
            for i in (first..=last).take(12) {
                let t = i as f32 * step;
                let at = (1.0 - (t - lo) / (hi - lo)) * h;
                let mut words = super::chart::tick_label(t, self.fmt.currency_symbol());
                if t > 0.0 && self.lines.first().is_some_and(|l| l.change) { words.insert(0, '+'); }
                axis_w = axis_w.max(rune::text::measure(&words, &[], font, None).0.ceil() + 2.0);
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
            if self.forecast.is_some() && self.lines.len() >= 2 {
                let mut envelope = Vec::with_capacity(n * 2);
                for i in 0..n {
                    if let Some(v) = self.lines.iter().filter_map(|l| l.values.get(i)).max() {
                        envelope.push([x(i), y(*v)]);
                    }
                }
                for i in (0..n).rev() {
                    if let Some(v) = self.lines.iter().filter_map(|l| l.values.get(i)).min() {
                        envelope.push([x(i), y(*v)]);
                    }
                }
                if let Some(top) = self.lines.iter().max_by_key(|l| l.values.last()) {
                    under = under.fill_gradient(envelope, ShapeGradient::vertical(
                        top.color.alpha(if k.dark { 0.19 } else { 0.14 }), theme::blue(k).alpha(0.035),
                    ));
                }
            } else if let Some((a, b)) = self.band
                && let (Some(la), Some(lb)) = (self.lines.get(a), self.lines.get(b))
            {
                let m = la.values.len().min(lb.values.len());
                if m > 1 {
                    let mut poly: Vec<[f32; 2]> = (0..m).map(|i| [x(i), y(la.values[i])]).collect();
                    poly.extend((0..m).rev().map(|i| [x(i), y(lb.values[i])]));
                    under = under.fill_gradient(poly, ShapeGradient::vertical(lb.color.alpha(0.16), la.color.alpha(0.035)));
                }
            }
            let mut lines = Shape::new();
            for (index, l) in self.lines.iter().enumerate() {
                let pts: Vec<[f32; 2]> = l.values.iter().enumerate().map(|(i, v)| [x(i), y(*v)]).collect();
                if let Some(split) = &self.phases && pts.get(split.index).is_some() {
                    (under, lines) = split.paint(k, under, lines, &pts, l.color);
                    continue;
                }
                if l.change { under = events::to_zero(k, under, &pts, y(Money::ZERO), l.color); }
                if let Some(d) = &self.dated {
                    (under, lines) = d.paint(k, (under, lines), index, &pts, l.color, &y);
                    continue;
                }
                if pts.len() > 1 {
                    let path = if self.area && pts.len() < 100 { rounded(&pts) } else { pts.clone() };
                    if self.area && self.lines.len() == 1 {
                        let mut area = path.clone();
                        area.extend([[VIEW, VIEW], [0.0, VIEW]]);
                        under = under.fill_gradient(area, ShapeGradient::vertical(
                            l.color.alpha(if k.dark { 0.20 } else { 0.14 }), l.color.alpha(0.005),
                        ));
                    }
                    let weight = match &self.forecast {
                        Some(f) if f.series == index => 3.0,
                        Some(_) => 2.1,
                        None => 2.4,
                    };
                    lines = lines.stroke(path, weight, l.color);
                }
                if (self.end_dot || self.end_labels || pts.len() == 1) && let Some(p) = pts.last() {
                    if self.area && self.marks.is_empty() {
                        lines = dot(lines, *p, 20.0, l.color.alpha(0.15));
                    }
                    lines = dot(lines, *p, 11.0, c.bg_base);
                    lines = dot(lines, *p, 7.5, l.color);
                }
                for &m in &self.marks {
                    if let Some(p) = pts.get(m) {
                        if m + 1 == pts.len() && self.end_dot { continue; }
                        lines = dot(lines, *p, 10.0, l.color);
                        lines = dot(lines, *p, 6.5, c.bg_base);
                    }
                }
            }
            let mut crossing = Shape::new();
            if let Some(f) = &self.forecast
                && let Some(line) = self.lines.get(f.series)
                && let Some(i) = f.crossing
                && let Some(v) = line.values.get(i)
            {
                let point = [x(i), y(*v)];
                let ink = line.color;
                under = under.stroke_styled(vec![point, [point[0], VIEW]], false, 1.0,
                    StrokeStyle::new().with_dash_array([3.0, 3.0]), ink.alpha(0.48));
                crossing = dot(crossing, point, 20.0, ink.alpha(0.15));
                crossing = dot(crossing, point, 12.0, c.bg_base);
                crossing = dot(crossing, point, 8.0, ink);
            }
            crossing = self.event_marks(k, crossing, &x, &y);
            if let Some(d) = &self.dated { crossing = d.dots(k, crossing, &self.lines, &x, &y); }
            CachedPlanes { ticks, axis_w, grid, under, lines, crossing }
        });

        let mut axis = el().key("y-axis").w(cached.axis_w).h(h).a11y_hidden();
        for (at, words) in &cached.ticks {
            axis = axis.child(text(words.clone()).font(font).color(c.text_muted).single_line().w(cached.axis_w).align(Align::End).absolute(0.0, *at - 8.0));
        }
        let hovered = self.hovered.filter(|&i| i < n);
        let hover_line = match hovered {
            Some(i) => Shape::new().line([x(i), 0.0], [x(i), VIEW], 1.0, LineCap::Butt, c.border_base),
            None => Shape::new(),
        };
        let mut marks = Shape::new();
        if let Some(i) = hovered {
            for l in &self.lines {
                let Some(v) = l.values.get(i) else { continue };
                let point = [x(i), y(*v)];
                if let Some(split) = &self.phases {
                    if l.values.get(split.index).is_some_and(|&sv| [x(split.index), y(sv)] == point) { continue; }
                    marks = dot(marks, point, 11.0, c.bg_base);
                    marks = dot(marks, point, 8.0, if i < split.index { l.color } else { split.after });
                } else {
                    marks = dot(marks, point, 11.0, c.bg_base);
                    marks = dot(marks, point, 8.0, l.color);
                }
            }
        }
        // Keep every plane mounted (empty when unused) so Rune never fades them in or out.
        let mut plot = el().key(format!("{}-plot", self.key)).w_full().h(h)
            .child(plane("grid", cached.grid.clone()))
            .child(plane("under", cached.under.clone()))
            .child(plane("hover-line", hover_line))
            .child(plane("lines", cached.lines.clone()))
            .child(plane("marks", marks))
            .child(plane("crossing", cached.crossing.clone()));
        if let Some(split) = &self.phases {
            plot = plot.child(split.label(k, x(split.index) / VIEW));
        }
        let gutter = if self.end_labels && !self.stacked_legend() { labels::GUTTER } else { 0.0 };
        plot = plot.children(self.event_labels(k, self.events_width - cached.axis_w - 12.0 - gutter, n));
        let bands_data = cached_bands(self.bands_version(static_ver), || CachedBands {
            keys: (0..n).map(|i| format!("{}-band-{i}", self.key)).collect(),
            items: (0..n).map(|i| self.item(i)).collect(),
        });
        let mut hits = row().key("bands").role("list").absolute(0.0, 0.0).w_full().h_full();
        for i in 0..n {
            let band = el().key(bands_data.keys[i].clone()).role("listitem").label(bands_data.items[i].clone()).position_in_set(i + 1, n).w_frac(self.band_width(i, n)).h_full();
            let band = match &self.pick { Some(pick) => pick(band, i), None => band };
            hits = hits.child(match &self.hover {
                Some(hv) => hv(band, Some(i)),
                None => band,
            });
        }
        let forecast_tip = (self.forecast.is_some() || self.phases.is_some() || self.events_width > 0.0 || self.dated.is_some()) && self.lines.len() <= 6 && !self.area;
        if forecast_tip && let Some(i) = self.hovered.filter(|&i| i < n) {
            plot = plot.child(self.forecast_readout(k, i));
        }
        // Only the points: an event's number is in the plot, and is over none of them.
        if let Some(hv) = &self.hover {
            hits = hv(hits, None);
        }
        plot = plot.child(hits);

        let mut xs = el().key("x-axis").w_full().h(24.0).a11y_hidden();
        xs = xs.children(self.dated.iter().flat_map(|d| d.axis(k)));
        for &(i, ref words) in &self.x_labels {
            if i >= n { continue; }
            let pin = row().w(0.0);
            let pin = if i == 0 { pin } else if i == n - 1 { pin.justify_end() } else { pin.justify_center() };
            let emphasis = self.phases.as_ref().is_some_and(|p| p.index == i);
            let ink = if emphasis { c.text_accent } else { c.text_muted };
            let style = if emphasis { k.ty.small_medium } else { font };
            let label = text(words.clone()).font(style).color(ink).single_line().shrink_by(0.0);
            xs = xs.child(row().absolute(0.0, 8.0).w_full().child(el().w_frac(x(i) / VIEW)).child(pin.child(label)));
        }
        let body = col().grow(1.0).w(0.0).min_w(0.0).child(plot).child(xs);
        let mut frame = row().key("frame").w_full().items_start().pt(if self.events_width > 0.0 { 24.0 } else { 8.0 });
        frame = if self.area {
            frame.child(body).child(axis.ml(12.0))
        } else {
            frame.child(axis.mr(if self.phases.is_some() { 8.0 } else { 12.0 })).child(body)
        };
        if self.end_labels && !self.stacked_legend() {
            frame = frame.child(self.gutter(k, h, &y));
        }
        let mut root = col().key(self.key.clone()).role("group").w_full().child(frame);
        if self.stacked_legend() {
            root = root.child(self.legend(k));
        }
        if let Some(l) = &self.label {
            root = root.label(l.clone());
        }
        // Keep targets stationary as the pointer moves through them.
        if let Some(selected) = self.readout_below.filter(|&i| i < n) {
            let i = self.hovered.filter(|&i| i < n).unwrap_or(selected);
            root = root.child(self.readout(k, i).mt(4.0).gap(8.0));
        } else if let Some(i) = self.hovered.filter(|&i| i < n && !forecast_tip) {
            let tip = self.readout(k, i).absolute(0.0, 0.0).px(12.0).py(8.0);
            root = root.child(labels::tooltip(k, tip));
        }
        root
    }

}

/// A round dot `d` points across at `at`.
fn dot(s: Shape, at: [f32; 2], d: f32, ink: Color) -> Shape {
    s.line(at, [at[0] + 1e-3, at[1]], d, LineCap::Round, ink)
}
