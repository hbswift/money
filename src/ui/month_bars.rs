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

use rune::{Color, El, LineCap, Shape, StrokeStyle, canvas, col, el, row, text};
use rune_kit::Kit;

use super::chart::nice_range;
use super::theme;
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
    focus: Option<Hover>,
    hover: Option<Hover>,
    /// Labels under the bars, one per bucket (blank to skip one); January-first month names
    /// when not given.
    axis: Option<Vec<String>>,
    /// Each bucket's whole accessible name, when the caller words it (B10's date ranges).
    spoken: Option<Vec<String>>,
    /// About how wide the plot is: past 35 points a bucket it scrolls sideways.
    room: Option<f32>,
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
            focus: None,
            hover: None,
            axis: None,
            spoken: None,
            room: None,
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

    /// Labels under the bars, one per bucket ("" leaves a bucket unlabelled).
    pub fn axis(mut self, labels: Vec<String>) -> Self {
        self.axis = Some(labels);
        self
    }

    /// Each bucket's accessible name, in full.
    pub fn spoken(mut self, names: Vec<String>) -> Self {
        self.spoken = Some(names);
        self
    }

    /// About how wide the plot area will be: with buckets narrower than 35 points it keeps
    /// 35 a bucket and scrolls sideways under a fixed value axis.
    pub fn room(mut self, width: f32) -> Self {
        self.room = Some(width);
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

    pub fn on_focus<S: 'static>(mut self, f: impl Fn(&mut S, Option<usize>) + 'static) -> Self {
        let f = Rc::new(f);
        self.focus = Some(Rc::new(move |e, at| {
            let f = f.clone();
            e.focusable(true).on_focus_change(move |s: &mut S, focused, tx| {
                f(s, at.filter(|_| focused && tx.focus_visible()));
            })
        }));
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
        if let Some(name) = self.spoken.as_ref().and_then(|s| s.get(i)) {
            return name.clone();
        }
        let sym = &self.symbol;
        let mut s = format!(
            "{}: total {}, {} {}, {} {}",
            month_short(i as u32 + 1),
            (m.low + m.high).format(sym),
            self.names[0],
            m.low.format(sym),
            self.names[1],
            m.high.format(sym)
        );
        if let Some(l) = m.last_year {
            s += &format!(", last year {}", l.format(sym));
        }
        s
    }

    pub fn build(self, k: &Kit) -> El {
        let c = &k.c;
        let n = self.months.len().max(1);
        let tops = self.months.iter().flat_map(|m| [m.low + m.high, m.last_year.unwrap_or_default()]).chain([Money::ZERO]);
        let (lo, hi) = nice_range(tops);
        let h = self.height;
        let y = |v: f32| (1.0 - (v - lo) / (hi - lo)).clamp(0.0, 1.0) * h;
        let step = {
            let raw = (hi - lo) / 4.0;
            let p = 10f32.powf(raw.log10().floor());
            p * [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|m| raw / p <= *m).unwrap_or(10.0)
        };
        let mut grid = Shape::new();
        let font = theme::body(11.8, 450.0, 16.0);
        let mut ticks = Vec::new();
        let mut axis_w = 26.0_f32;
        for i in (lo / step).ceil() as i32..=(hi / step).floor() as i32 {
            let t = i as f32 * step;
            let gy = y(t) * VIEW / h;
            let words = super::chart::tick_label(t, &self.symbol);
            axis_w = axis_w.max(rune::text::measure(&words, &[], font, None).0.ceil());
            ticks.push((y(t), words));
            grid = if i == 0 {
                grid.line([0.0, gy], [VIEW, gy], 1.0, LineCap::Butt, c.border_base)
            } else {
                grid.stroke_styled(vec![[0.0, gy], [VIEW, gy]], false, 1.0,
                    StrokeStyle::new().with_dash_array([3.0, 3.0]), c.border_weak)
            };
        }
        let mut axis = el().key("y-axis").w(axis_w).h(h).mr(10.0).a11y_hidden();
        for (at, words) in ticks {
            axis = axis.child(text(words).font(font).color(c.text_muted).single_line()
                .w(axis_w).align(rune::Align::End).absolute(0.0, at - 8.0));
        }
        let mut bars = row().key("bars").absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
        for (i, m) in self.months.iter().enumerate() {
            let selected = self.hovered == Some(i);
            let fade = |c: Color| if !selected && self.hovered.is_some() { c.alpha(c.a * 0.78) } else { c };
            let high_ink = if selected { theme::blue(k) } else { fade(self.colors.1) };
            // A refund can bring a component below zero. Draw the net
            // total (including wholly negative months), with the utility
            // share clipped to that total. The readout gives both figures.
            let total = (m.low + m.high).to_units_f64() as f32;
            let utilities = (m.low.to_units_f64() as f32).clamp(total.min(0.0), total.max(0.0));
            let (zero, split, end) = (y(0.0), y(utilities), y(total));
            let mut bar = col().w_frac(0.56).h_full();
            let outer = if total < 0.0 { [0.0, 0.0, 4.5, 4.5] } else { [4.5, 4.5, 0.0, 0.0] };
            if utilities != 0.0 {
                bar = bar.child(el().absolute(0.0, zero.min(split)).w_full().h((zero - split).abs())
                    .corners(if split == end { outer } else { [0.0; 4] }).fill(fade(self.colors.0)));
            }
            if split != end {
                let gap = if utilities != 0.0 { 1.0_f32.min((end - split).abs() / 2.0) } else { 0.0 };
                let top = if total < 0.0 { split + gap } else { end };
                bar = bar.child(el().absolute(0.0, top).w_full().h((end - split).abs() - gap).corners(outer).fill(high_ink));
            }
            if let Some(last) = m.last_year.filter(|l| !l.is_zero()) {
                let at = y(last.to_units_f64() as f32);
                bar = bar.child(el().absolute(0.0, at - 0.85).w_full().h(1.7).radius(1.0).fill(theme::secondary(k)));
            }
            let slot = row().w_frac(1.0 / n as f32).h_full().justify_center();
            let slot = if selected {
                slot.child(el().absolute(2.0, -8.0).w_frac(0.9).h(h + 8.0).radius(7.0).fill(theme::blue(k).alpha(0.09)))
            } else { slot };
            bars = bars.child(slot.child(bar));
        }
        let mut plot = el().key(format!("{}-plot", self.key)).w_full().h(h)
            .child(canvas(grid.view_box(VIEW, VIEW)).key("grid").absolute(0.0, 0.0).w_full().h_full().a11y_hidden())
            .child(bars);
        // A horizontal group also supports Left/Right. Rune treats lists as vertical.
        let mut hits = row().key("bands").focus_group().role("group").label("Months").absolute(0.0, 0.0).w_full().h_full();
        for (i, m) in self.months.iter().enumerate() {
            let band = el().key(format!("{}-band-{i}", self.key)).role("group").label(self.item(i, m)).position_in_set(i + 1, n).w_frac(1.0 / n as f32).h_full();
            let band = match &self.focus { Some(f) => f(band, Some(i)), None => band };
            hits = hits.child(match &self.hover {
                Some(hv) => hv(band, Some(i)),
                None => band,
            });
        }
        plot = plot.child(hits);
        if let Some(hv) = &self.hover {
            plot = hv(plot, None);
        }
        let mut xs = row().key("x-axis").w_full().pt(9.0).a11y_hidden();
        for i in 0..n {
            let ink = if self.hovered == Some(i) { theme::blue(k) } else { c.text_muted };
            let words = match &self.axis {
                Some(labels) => labels.get(i).cloned().unwrap_or_default(),
                None => month_short(i as u32 + 1).to_owned(),
            };
            // Labels may run past a narrow slot (`Nov ’25`): centred on it, never clipped.
            xs = xs.child(row().w_frac(1.0 / n as f32).justify_center()
                .child(text(words).font(font).color(ink).single_line().min_w(0.0).mx(-12.0)));
        }
        let body = col().grow(1.0).w(0.0).min_w(0.0).child(plot).child(xs);
        let wide = self.room.map(|room| n as f32 * 35.0 - (room - axis_w - 10.0)).is_some_and(|over| over > 0.0);
        let body = if wide {
            k.scroll_bar(col().key(format!("{}-scroll", self.key)).grow(1.0).w(0.0).min_w(0.0).h(h + 34.0).scroll_x()
                .child(body.grow(0.0).w(n as f32 * 35.0).min_w(n as f32 * 35.0)))
        } else {
            body
        };
        col().key(self.key.clone()).role("group").label(self.label).w_full().child(row().w_full().items_start().pt(8.0).child(axis).child(body))
    }
}

/// A legend entry: a swatch (or a tick when `tick`) and its words.
pub fn legend_item(k: &Kit, color: Color, words: &str, tick: bool) -> El {
    let mark = if tick { el().size(14.0, 2.0).fill(color) } else { el().size(8.0, 8.0).radius(4.0).fill(color) };
    row().gap(6.0).items_center().child(mark.a11y_hidden()).child(text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line())
}
