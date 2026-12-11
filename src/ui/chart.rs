//! Charts of money, themed one way everywhere.
//!
//! - Values are `Money`; the wrappers convert to the kit's `f32` units and label ticks and the
//!   hover readout with compact amounts (`$450K`).
//! - Series colours come from [`series_color`]: the accent first, then calm hues that are not
//!   the gain/loss colours, so a line never reads as "good" or "bad" by colour alone.
//! - Line charts get a fitted value range ([`nice_range`]) instead of the kit's
//!   always-include-zero axis, so a net worth moving between $400K and $450K isn't flat. Bars
//!   keep zero (a bar's length is its value).
//! - Hover is app state like everything else: keep `Option<usize>` in your `Ui` and pass it to
//!   `.hovered(..)` / `.on_hover(..)`.

use rune::{Color, El, oklch};
use rune_kit::{BarChart, Kit, LineChart};

use crate::model::Money;

/// Colour of series `i`: the accent, then blue-violet, amber, teal, rose and slate, repeating.
pub fn series_color(k: &Kit, i: usize) -> Color {
    let (l, c) = if k.dark { (0.74, 0.12) } else { (0.56, 0.13) };
    match i % 6 {
        0 => k.c.text_accent,
        1 => oklch(l, c, 295.0),
        2 => oklch(l + 0.06, c, 75.0),
        3 => oklch(l, c * 0.85, 190.0),
        4 => oklch(l, c, 350.0),
        _ => oklch(l, 0.03, 255.0),
    }
}

/// A value range around `values` rounded out to round steps, with a little headroom: the
/// axis for a line chart of amounts. `(0, 1)` for no values.
pub fn nice_range(values: impl IntoIterator<Item = Money>) -> (f32, f32) {
    let (lo, hi) = values
        .into_iter()
        .map(Money::to_units_f64)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    if !lo.is_finite() {
        return (0.0, 1.0);
    }
    let span = (hi - lo).max(hi.abs().max(lo.abs()) * 0.02).max(1.0);
    let raw = span / 4.0;
    let p = 10f64.powf(raw.log10().floor());
    let step = p * [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|m| raw / p <= *m).unwrap_or(10.0);
    let lo = ((lo - span * 0.05) / step).floor() * step;
    let hi = ((hi + span * 0.05) / step).ceil() * step;
    (lo as f32, hi as f32)
}

fn units(values: &[Money]) -> Vec<f32> {
    values.iter().map(|m| m.to_units_f64() as f32).collect()
}

fn compact(symbol: &str) -> impl Fn(f32) -> String + 'static {
    let symbol = symbol.to_owned();
    move |v: f32| Money::from_units_f64(f64::from(v)).format_compact(&symbol)
}

/// One or more series of amounts over shared x labels (months, years). Two screens need
/// several series: projections (one per scenario) and comparisons.
///
/// ```ignore
/// MoneyLineChart::new("networth/history", s.data.symbol())
///     .label("Net worth over time")
///     .labels(months)                       // Vec<String>, one per point
///     .series("Net worth", values)          // Vec<Money>
///     .hovered(ui.hover)
///     .on_hover(|s: &mut App, i| s.networth.hover = i)
///     .build(k)
/// ```
pub struct MoneyLineChart {
    key: String,
    symbol: String,
    label: Option<String>,
    labels: Vec<String>,
    series: Vec<(String, Vec<Money>)>,
    zero: bool,
    keep_sign: bool,
    height: Option<f32>,
    max_x_labels: Option<usize>,
    hovered: Option<usize>,
    hover: Option<Box<dyn FnOnce(LineChart) -> LineChart>>,
}

impl MoneyLineChart {
    pub fn new(key: impl Into<String>, symbol: &str) -> MoneyLineChart {
        MoneyLineChart {
            key: key.into(),
            symbol: symbol.to_owned(),
            label: None,
            labels: Vec::new(),
            series: Vec::new(),
            zero: false,
            keep_sign: false,
            height: None,
            max_x_labels: None,
            hovered: None,
            hover: None,
        }
    }

    /// The accessible name.
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }

    /// One x label per point.
    pub fn labels<I: IntoIterator<Item = T>, T: Into<String>>(mut self, labels: I) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Adds a series, coloured [`series_color`] by its position.
    pub fn series(mut self, name: impl Into<String>, values: Vec<Money>) -> Self {
        self.series.push((name.into(), values));
        self
    }

    /// Keeps zero on the axis (for amounts that start at zero, like cumulative spending).
    pub fn include_zero(mut self) -> Self {
        self.zero = true;
        self
    }

    /// Keeps the axis's headroom from crossing zero when every value is on one side of it, so
    /// an all-positive series isn't drawn above a band of negative amounts.
    pub fn keep_sign(mut self) -> Self {
        self.keep_sign = true;
        self
    }

    /// The plot's height in points (default 160).
    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn max_x_labels(mut self, n: usize) -> Self {
        self.max_x_labels = Some(n);
        self
    }

    pub fn hovered(mut self, i: Option<usize>) -> Self {
        self.hovered = i;
        self
    }

    pub fn on_hover<S: 'static>(mut self, f: impl Fn(&mut S, Option<usize>) + 'static) -> Self {
        self.hover = Some(Box::new(move |c: LineChart| c.on_hover(f)));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let all = self.series.iter().flat_map(|(_, v)| v.iter().copied());
        let (min, max) = self
            .series
            .iter()
            .flat_map(|(_, v)| v.iter().copied())
            .fold((Money::ZERO, Money::ZERO), |(a, b), m| (a.min(m), b.max(m)));
        let (mut lo, mut hi) = if self.zero { nice_range(all.chain([Money::ZERO])) } else { nice_range(all) };
        if self.keep_sign {
            // Only when the values actually sit on one side (all zero: leave it alone).
            if !min.is_negative() && max.is_positive() {
                lo = lo.max(0.0);
            }
            if !max.is_positive() && min.is_negative() {
                hi = hi.min(0.0);
            }
        }
        let mut chart = LineChart::new(self.key).labels(self.labels).range(lo, hi).format(compact(&self.symbol)).hovered(self.hovered);
        for (i, (name, values)) in self.series.iter().enumerate() {
            chart = chart.series_colored(name.clone(), units(values), series_color(k, i));
        }
        if let Some(l) = self.label {
            chart = chart.label(l);
        }
        if let Some(h) = self.height {
            chart = chart.height(h);
        }
        if let Some(n) = self.max_x_labels {
            chart = chart.max_x_labels(n);
        }
        if let Some(hover) = self.hover {
            chart = hover(chart);
        }
        chart.build(k)
    }
}

/// Bars of amounts by category or month; zero-based.
///
/// ```ignore
/// MoneyBarChart::new("expenses/monthly", sym).label("Spending by month")
///     .bars(months.iter().map(|m| (m.label.clone(), m.total)))
///     .build(k)
/// ```
pub struct MoneyBarChart {
    chart: BarChart,
    symbol: String,
    color: Option<Color>,
}

impl MoneyBarChart {
    pub fn new(key: impl Into<String>, symbol: &str) -> MoneyBarChart {
        MoneyBarChart { chart: BarChart::new(key), symbol: symbol.to_owned(), color: None }
    }

    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.chart = self.chart.label(l);
        self
    }

    pub fn bars<I: IntoIterator<Item = (T, Money)>, T: Into<String>>(mut self, bars: I) -> Self {
        self.chart = self.chart.bars(bars.into_iter().map(|(t, m)| (t, m.to_units_f64() as f32)));
        self
    }

    /// Horizontal bars (long category names).
    pub fn horizontal(mut self) -> Self {
        self.chart = self.chart.horizontal();
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.chart = self.chart.height(h);
        self
    }

    /// The bars' colour (default: the accent).
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }

    pub fn hovered(mut self, i: Option<usize>) -> Self {
        self.chart = self.chart.hovered(i);
        self
    }

    pub fn on_hover<S: 'static>(mut self, f: impl Fn(&mut S, Option<usize>) + 'static) -> Self {
        self.chart = self.chart.on_hover(f);
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let color = self.color.unwrap_or_else(|| series_color(k, 0));
        self.chart.color(color).format(compact(&self.symbol)).build(k)
    }
}
