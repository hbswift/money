//! Visible end labels and point descriptions shared by Money's line charts.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::fmt::Write;
use std::hash::Hash;
use std::hash::Hasher;
use std::rc::Rc;

use rune::{Color, El, Shape, col, el, row, text};
use rune_kit::Kit;

use super::{Line, Plot, VIEW};
use crate::model::{MASK, Money, MoneyFmt};
use crate::ui::theme::{self, tabular};

/// What named line ends take beside a plot, with the gap before them (as many as four get a
/// little more when there is a forecast).
pub(super) const GUTTER: f32 = 163.0;

/// The most lines the readout gives to the events of one month.
const EVENTS_NAMED: usize = 5;

pub(super) struct CachedPlanes {
    pub ticks: Vec<(f32, String)>,
    pub axis_w: f32,
    pub grid: Shape,
    pub under: Shape,
    pub lines: Shape,
    pub crossing: Shape,
}

pub(super) struct CachedBands {
    pub keys: Vec<String>,
    pub items: Vec<String>,
}

thread_local! {
    static PLANES_CACHE: RefCell<Option<(u64, Rc<CachedPlanes>)>> = const { RefCell::new(None) };
    static BANDS_CACHE: RefCell<Option<(u64, Rc<CachedBands>)>> = const { RefCell::new(None) };
}

pub(super) fn cached_planes(ver: u64, build: impl FnOnce() -> CachedPlanes) -> Rc<CachedPlanes> {
    PLANES_CACHE.with(|c| {
        let mut slot = c.borrow_mut();
        if let Some((v, ref cached)) = *slot && v == ver {
            return Rc::clone(cached);
        }
        let built = Rc::new(build());
        *slot = Some((ver, Rc::clone(&built)));
        built
    })
}

pub(super) fn cached_bands(ver: u64, build: impl FnOnce() -> CachedBands) -> Rc<CachedBands> {
    BANDS_CACHE.with(|c| {
        let mut slot = c.borrow_mut();
        if let Some((v, ref cached)) = *slot && v == ver {
            return Rc::clone(cached);
        }
        let built = Rc::new(build());
        *slot = Some((ver, Rc::clone(&built)));
        built
    })
}

/// Drops cached chart planes and hover-band labels so a locked or closed book's figures do not
/// stay in memory.
pub fn clear_cache() {
    PLANES_CACHE.with(|c| *c.borrow_mut() = None);
    BANDS_CACHE.with(|c| *c.borrow_mut() = None);
}

#[cfg(test)]
pub fn caches_populated() -> (bool, bool) {
    (
        PLANES_CACHE.with(|c| c.borrow().is_some()),
        BANDS_CACHE.with(|c| c.borrow().is_some()),
    )
}

impl Line {
    /// The value at point `i` in words, for the readout and for assistive technology.
    pub(super) fn words(&self, i: usize, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() {
            return MASK.to_owned();
        }
        let symbol = fmt.currency_symbol();
        match self.values.get(i) {
            None => "–".to_owned(),
            // (A credit that rounds to nothing as shown is "$0", not "$0 credit".)
            Some(v) if self.owed && v.is_negative() => {
                let shown = v.abs().format_compact(fmt);
                if shown == format!("{symbol}0") { shown } else { format!("{shown} credit") }
            }
            Some(v) => {
                let shown = v.format_compact(fmt);
                if self.change && v.is_positive() && shown != format!("{symbol}0") { format!("+{shown}") } else { shown }
            }
        }
    }
}

fn color_bits(c: Color) -> [u32; 4] {
    [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()]
}

impl Plot {
    /// Hash of all static inputs that govern memoized subtrees (everything except `hovered`).
    pub(super) fn static_version(&self, k: &Kit) -> u64 {
        let mut h = DefaultHasher::new();
        k.dark.hash(&mut h);
        k.text_scale().to_bits().hash(&mut h);
        color_bits(k.c.bg_base).hash(&mut h);
        color_bits(k.c.text_base).hash(&mut h);
        color_bits(k.c.text_muted).hash(&mut h);
        color_bits(k.c.text_accent).hash(&mut h);
        color_bits(k.c.border_weak).hash(&mut h);
        color_bits(k.c.border_base).hash(&mut h);
        color_bits(k.c.hover).hash(&mut h);
        color_bits(theme::selected(k)).hash(&mut h);
        self.key.hash(&mut h);
        self.fmt.hash(&mut h);
        self.height.to_bits().hash(&mut h);
        self.zero.hash(&mut h);
        self.area.hash(&mut h);
        self.end_labels.hash(&mut h);
        self.end_dot.hash(&mut h);
        self.marks.hash(&mut h);
        self.events_width.to_bits().hash(&mut h);
        for e in &self.events {
            (e.at, e.past.to_bits(), e.number, &e.name, color_bits(e.color)).hash(&mut h);
        }
        self.band.hash(&mut h);
        self.forecast.as_ref().map(|f| (f.series, f.crossing)).hash(&mut h);
        self.phases.as_ref().map(|p| (p.index, color_bits(p.after), p.title.as_str())).hash(&mut h);
        self.hover.is_some().hash(&mut h);
        self.lines.len().hash(&mut h);
        for l in &self.lines {
            l.name.hash(&mut h);
            (l.owed, l.change).hash(&mut h);
            color_bits(l.color).hash(&mut h);
            l.values.hash(&mut h);
        }
        self.x_labels.hash(&mut h);
        if let Some(d) = &self.dated { d.hash(&mut h); }
        h.finish()
    }

    pub(super) fn bands_version(&self, static_ver: u64) -> u64 {
        let mut h = DefaultHasher::new();
        static_ver.hash(&mut h);
        self.labels.as_slice().hash(&mut h);
        h.finish()
    }

    /// Place labels in order, with a single compact line per series on
    /// crowded plots. With many scenarios a legend flows below the plot.
    pub(super) fn stacked_legend(&self) -> bool {
        self.end_labels && self.lines.len() as f32 * 21.0 > self.height
    }

    pub(super) fn legend(&self, k: &Kit) -> El {
        let fmt = self.fmt.as_fmt();
        row().key("end-legend").w_full().items_center().flex_wrap().gap(16.0).pt(8.0)
            .children(self.lines.iter().map(|l| {
                let value = l.words(l.values.len().saturating_sub(1), fmt);
                row().gap(4.0).items_center().max_w(280.0)
                    .child(el().size(8.0, 8.0).radius(4.0).fill(l.color))
                    .child(text(l.name.clone()).font(k.ty.ui).color(k.c.text_muted).shrink().min_w(0.0).single_line().truncate().help_when_truncated(l.name.clone()))
                    .child(text(value).font(tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
            }))
    }

    pub(super) fn gutter(&self, k: &Kit, h: f32, y: &dyn Fn(Money) -> f32) -> El {
        let expanded = self.forecast.is_some() && self.lines.len() <= 4;
        let line = if expanded { 50.0 } else { 21.0 };
        let mut ends: Vec<(f32, &Line, Money)> =
            self.lines.iter().filter_map(|l| l.values.last().map(|v| (y(*v) / VIEW * h, l, *v))).collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut placed = Vec::with_capacity(ends.len());
        let mut min_y = if expanded { -12.0 } else { 0.0 };
        for (i, (at, ..)) in ends.iter().enumerate() {
            // Reserve enough space below for every following scenario.
            let max_y = h - (ends.len() - i) as f32 * line;
            let top = (*at - line / 2.0).min(max_y).max(min_y);
            placed.push(top);
            min_y = top + line;
        }
        let width = if expanded { 148.0 } else { 151.0 };
        let gap = if expanded { 16.0 } else { 12.0 };
        let mut g = el().key("end-labels").w(width).h(h).ml(gap).a11y_hidden();
        for ((_, l, v), top) in ends.iter().zip(placed) {
            let name = text(l.name.clone()).font(if expanded { k.ty.ui } else { k.ty.small }).color(k.c.text_muted)
                .single_line().truncate().help_when_truncated(l.name.clone()).shrink().min_w(0.0);
            let dot = el().size(8.0, 8.0).radius(4.0).mt(if expanded { 4.0 } else { 0.0 }).fill(l.color);
            let content = if expanded {
                let amount = crate::ui::headline(k, *v, self.fmt.as_fmt(), width - 16.0, 18.0);
                row().gap(8.0).items_start().pt(4.0).child(dot)
                    .child(col().w(0.0).grow(1.0).min_w(0.0).child(name).child(amount))
            } else {
                row().gap(4.0).items_center().child(dot).child(name).child(el().grow(1.0))
                    .child(text(v.format_compact(self.fmt.as_fmt())).font(tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
            };
            g = g.child(content.absolute(0.0, top).w(width).h(line));
        }
        g
    }

    /// Put the values on the side opposite the pointer.
    pub(super) fn forecast_readout(&self, k: &Kit, i: usize) -> El {
        let tip = col().key("readout").w(216.0).padding(12.0).gap(4.0);
        let mut rows = tooltip(k, tip);
        if let Some(label) = self.labels.get(i) {
            rows = rows.child(text(label.clone()).font(k.ty.ui_medium).color(k.c.text_base));
        }
        for l in &self.lines {
            let Some(v) = l.values.get(i) else { continue };
            let dot = self.phases.as_ref().filter(|p| i > p.index).map_or(l.color, |p| p.after);
            let value = crate::ui::MoneyText::new(*v, self.fmt.as_fmt()).whole().compact_if_huge().style(k.ty.small_medium);
            let value = if l.change { value.change() } else { value };
            rows = rows.child(row().w_full().gap(8.0).items_center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(dot))
                .child(text(l.name.clone()).font(k.ty.small).color(k.c.text_muted)
                    .single_line().min_w(0.0).grow(1.0).w(0.0).truncate())
                .child(value.build(k)));
        }
        let here: Vec<&super::Event> = self.events.iter().filter(|e| e.at == i).collect();
        let named = if here.len() > EVENTS_NAMED { EVENTS_NAMED - 1 } else { here.len() };
        for e in &here[..named] {
            rows = rows.child(text(format!("{}  {}", e.number, e.name)).font(k.ty.small_medium).color(e.color).single_line().truncate());
        }
        if here.len() > named {
            rows = rows.child(text(format!("{} more events", here.len() - named)).font(k.ty.small).color(k.c.text_muted).single_line());
        }
        let slot = row().absolute(0.0, 0.0).w_full().px(4.0).items_start();
        let early = self.dated.as_ref().map_or(2 * i < self.points(), |d| d.at.get(i).is_some_and(|x| *x < 0.5));
        if early { slot.justify_end() } else { slot }.child(rows)
    }

    /// The hovered point's label and each line's value there.
    pub(super) fn readout(&self, k: &Kit, i: usize) -> El {
        // Several lines' values don't fit one row in a narrow card: they wrap under each other.
        let mut r = row().key("readout").w_full().min_h(18.0).gap(12.0).items_center().min_w(0.0).flex_wrap();
        if let Some(l) = self.labels.get(i) {
            r = r.child(text(l.clone()).font(k.ty.small).color(k.c.text_muted).single_line());
        }
        for l in &self.lines {
            let v = l.words(i, self.fmt.as_fmt());
            r = r.child(
                row().max_w(300.0)
                    .gap(4.0)
                    .items_center()
                    .child(el().size(8.0, 8.0).radius(4.0).fill(l.color))
                    .child(text(format!("{} {v}", l.name)).font(tabular(k.ty.small)).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0)),
            );
        }
        r
    }

    /// What assistive technology reads for point `i`: `Jun 2025: Net worth $412K`.
    pub(super) fn item(&self, i: usize) -> String {
        let mut out = String::with_capacity(24 + self.lines.len() * 24);
        match self.labels.get(i) {
            Some(head) => out.push_str(head),
            None => { let _ = write!(out, "{}", i + 1); }
        }
        out.push_str(": ");
        for (idx, l) in self.lines.iter().enumerate() {
            if idx > 0 {
                out.push_str(", ");
            }
            out.push_str(&l.name);
            out.push(' ');
            out.push_str(&l.words(i, self.fmt.as_fmt()));
        }
        let what = self.event_press.as_ref().map_or_else(|| "event".to_owned(), |(what, _)| what.to_lowercase());
        for e in self.events.iter().filter(|e| e.at == i && e.past == 0.0) {
            let _ = write!(out, ", {what} {} {}", e.number, e.name);
        }
        out
    }
}

pub(super) fn tooltip(k: &Kit, tip: El) -> El {
    let tip = tip.radius(k.radius.md).fill(theme::card_fill(k)).border(1.0, k.c.border_weak);
    k.elevate(tip, &k.elevation.floating)
}

/// Ease the final tenth of each segment into its neighbour. Both halves
/// pass through the original sample and stay within their endpoints,
/// including at a local minimum or maximum.
pub(super) fn rounded(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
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

/// Keep useful resolution when a history varies only a little. The top
/// need not round up a whole tick when the high point is just past one.
pub(super) fn history_range(values: impl Iterator<Item = Money>) -> (f32, f32, f32) {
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

/// A round gridline step for a span: 1, 2, 2.5 or 5 times a power of ten, about four steps.
pub(super) fn tick_step(span: f32) -> f32 {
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
