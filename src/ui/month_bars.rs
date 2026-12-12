//! Twelve months of spending as bars: each month's utilities stacked under everything else,
//! and last year's month as a tick across the bar. Drawn on a canvas like [`super::plot`].
//!
//! ```ignore
//! MonthBars::new("expenses/monthly", sym)
//!     .label("Spending by month, 2026")
//!     .months(months)                 // [(utilities, everything else, last year); 12]
//!     .colors(dark, light)
//!     .hovered(ui.hover).on_hover(|s: &mut App, i| s.expenses.hover = i)
//!     .build(k)
//! ```

use std::rc::Rc;

use rune::{Color, El, LineCap, Shape, canvas, col, el, row, text};
use rune_kit::Kit;

use super::chart::nice_range;
use super::theme::tabular;
use crate::model::{Money, month_short};

const VIEW: f32 = 100.0;

type Hover = Rc<dyn Fn(El, Option<usize>) -> El>;

/// One month: the stacked parts (bottom first) and last year's total, if shown.
#[derive(Clone, Copy, Default)]
pub struct Month {
    pub low: Money,
    pub high: Money,
    pub last_year: Option<Money>,
}

pub struct MonthBars {
    key: String,
    symbol: String,
    label: String,
    names: [String; 2],
    months: Vec<Month>,
    colors: (Color, Color),
    height: f32,
    hovered: Option<usize>,
    hover: Option<Hover>,
}

impl MonthBars {
    pub fn new(key: impl Into<String>, symbol: &str) -> MonthBars {
        MonthBars {
            key: key.into(),
            symbol: symbol.to_owned(),
            label: String::new(),
            names: ["Utilities".into(), "Everything else".into()],
            months: Vec::new(),
            colors: (Color::BLACK, Color::BLACK),
            height: 200.0,
            hovered: None,
            hover: None,
        }
    }

    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = l.into();
        self
    }

    /// What the two parts are called (for the readout and assistive technology).
    pub fn names(mut self, low: &str, high: &str) -> Self {
        self.names = [low.to_owned(), high.to_owned()];
        self
    }

    pub fn months(mut self, m: Vec<Month>) -> Self {
        self.months = m;
        self
    }

    /// The lower part's colour and the upper part's.
    pub fn colors(mut self, low: Color, high: Color) -> Self {
        self.colors = (low, high);
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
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

    fn item(&self, i: usize, m: &Month) -> String {
        let sym = &self.symbol;
        let mut s = format!(
            "{}: {} {}, {} {}",
            month_short(i as u32 + 1),
            self.names[0],
            m.low.format_whole(sym),
            self.names[1],
            m.high.format_whole(sym)
        );
        if let Some(l) = m.last_year {
            s += &format!(", last year {}", l.format_whole(sym));
        }
        s
    }

    pub fn build(self, k: &Kit) -> El {
        let c = &k.c;
        let n = self.months.len().max(1);
        let tops = self.months.iter().flat_map(|m| [m.low + m.high, m.last_year.unwrap_or_default()]).chain([Money::ZERO]);
        // (A month's two parts sum to its total even when a refund makes one negative.)
        let (_, hi) = nice_range(tops);
        let hi = hi.max(1.0);
        let y = |v: f32| (1.0 - (v / hi).clamp(0.0, 1.0)) * VIEW;
        let step = {
            let raw = hi / 3.0;
            let p = 10f32.powf(raw.log10().floor());
            p * [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|m| raw / p <= *m).unwrap_or(10.0)
        };
        let ticks: Vec<f32> = (0..12).map(|i| i as f32 * step).take_while(|t| *t <= hi + step * 1e-3).collect();
        let mut grid = Shape::new();
        for &t in &ticks {
            grid = grid.line([0.0, y(t)], [VIEW, y(t)], 1.0, LineCap::Butt, c.border_weak);
        }
        let slot = VIEW / n as f32;
        let mut bars = Shape::new();
        let mut marks = Shape::new();
        for (i, m) in self.months.iter().enumerate() {
            let x = i as f32 * slot + slot * 0.18;
            let w = slot * 0.64;
            let (low, high) = (m.low.to_units_f64() as f32, m.high.to_units_f64() as f32);
            let dim = self.hovered.is_some_and(|h| h != i);
            let fade = |c: Color| if dim { Color { a: c.a * 0.55, ..c } } else { c };
            // A refund can make one part negative. The bar is as tall as the month's total (what
            // the readout says), with the lower part drawn up to at most that.
            let total = (low + high).max(0.0);
            let low = low.clamp(0.0, total);
            let high = total - low;
            if low > 0.0 {
                bars = bars.rect([x, y(low), w, VIEW - y(low)], fade(self.colors.0));
            }
            if high > 0.0 {
                let top = y(low + high);
                bars = bars.rect([x, top, w, y(low) - top], fade(self.colors.1));
            }
            if let Some(l) = m.last_year.filter(|l| l.is_positive()) {
                let ly = y(l.to_units_f64() as f32);
                marks = marks.line([x - slot * 0.06, ly], [x + w + slot * 0.06, ly], 2.0, LineCap::Butt, c.text_base);
            }
        }
        let h = self.height;
        let font = k.ty.small.lh(16.0);
        let mut axis = el().key("y-axis").w(48.0).h(h).mr(8.0).a11y_hidden();
        for &t in &ticks {
            let at = y(t) / VIEW * h;
            let words = Money::from_units_f64(f64::from(t)).format_compact(&self.symbol);
            axis = axis.child(text(words).font(tabular(font)).color(c.text_muted).single_line().w(48.0).align(rune::Align::End).absolute(0.0, at - 8.0));
        }
        let mut plot = el()
            .key(format!("{}-plot", self.key))
            .w_full()
            .h(h)
            .child(canvas(grid.view_box(VIEW, VIEW)).key("grid").absolute(0.0, 0.0).w_full().h_full().a11y_hidden())
            .child(canvas(bars.view_box(VIEW, VIEW)).key("bars").absolute(0.0, 0.0).w_full().h_full().a11y_hidden())
            .child(canvas(marks.view_box(VIEW, VIEW)).key("ticks").absolute(0.0, 0.0).w_full().h_full().a11y_hidden());
        let mut hits = row().key("bands").role("list").absolute(0.0, 0.0).w_full().h_full();
        for (i, m) in self.months.iter().enumerate() {
            let band = el().key(format!("{}-band-{i}", self.key)).role("listitem").label(self.item(i, m)).position_in_set(i + 1, n).w_frac(1.0 / n as f32).h_full();
            hits = hits.child(match &self.hover {
                Some(hv) => hv(band, Some(i)),
                None => band,
            });
        }
        plot = plot.child(hits);
        if let Some(hv) = &self.hover {
            plot = hv(plot, None);
        }
        let mut xs = row().key("x-axis").w_full().pt(6.0).a11y_hidden();
        for i in 0..n {
            let ink = if self.hovered == Some(i) { c.text_base } else { c.text_muted };
            xs = xs.child(row().w_frac(1.0 / n as f32).justify_center().child(text(month_short(i as u32 + 1)).font(font).color(ink).single_line()));
        }
        let body = col().grow(1.0).min_w(0.0).child(plot).child(xs);
        col().key(self.key.clone()).role("group").label(self.label).w_full().child(row().w_full().items_start().pt(8.0).child(axis).child(body))
    }
}

/// A legend entry: a swatch (or a tick when `tick`) and its words.
pub fn legend_item(k: &Kit, color: Color, words: &str, tick: bool) -> El {
    let mark = if tick { el().size(14.0, 2.0).fill(color) } else { el().size(11.0, 11.0).radius(2.5).fill(color) };
    row().gap(6.0).items_center().child(mark.a11y_hidden()).child(text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line())
}
