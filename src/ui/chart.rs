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

use rune::{Color, El};
use rune_kit::{BarChart, Kit, LineChart};

use crate::model::{Money, MoneyFmt, MoneyFmtOwned};

/// Colour of series `i`: blue, amber, violet, teal, rose and slate, repeating (the book
/// colours, so neighbouring lines differ strongly, even for colour-blind readers; none is the
/// gain green or loss red).
pub fn series_color(k: &Kit, i: usize) -> Color {
    let colors = crate::model::BookColor::ALL;
    super::theme::book_ink(k, colors[i % colors.len()])
}

/// A value range around `values` rounded out to round steps, with a little headroom: the
/// axis for a line chart of amounts. `(0, 1)` for no values.
///
/// The headroom never crosses zero: values that are all zero or above get an axis starting at
/// zero at the lowest, and values all zero or below one ending at zero at the highest, so a
/// series of positive amounts is never drawn above a band of negative ones it can't reach.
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
    let mut nlo = ((lo - span * 0.05) / step).floor() * step;
    let mut nhi = ((hi + span * 0.05) / step).ceil() * step;
    if lo >= 0.0 {
        nlo = nlo.max(0.0);
    }
    if hi <= 0.0 {
        nhi = nhi.min(0.0);
    }
    if nhi <= nlo {
        nhi = nlo + step;
    }
    (nlo as f32, nhi as f32)
}

fn units(values: &[Money]) -> Vec<f32> {
    values.iter().map(|m| m.to_units_f64() as f32).collect()
}

/// An axis can span the sum of many accounts or bills, well above
/// the maximum for a single entered amount. Keep cents on small ranges
/// and avoid a floating point wobble at the K, M, B and T boundaries.
pub(super) fn tick_label(value: f32, symbol: &str) -> String {
    let mag = f64::from(value.abs());
    let (divisor, suffix) = [(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")]
        .into_iter().find(|(d, _)| mag >= *d * 0.9999995).unwrap_or((1.0, ""));
    let v = mag / divisor;
    // A fitted history can move in half-percent ticks near a unit
    // boundary. In particular $1M and $1.005M must stay distinct.
    let digits = if divisor > 1.0 && v < 10.0 { format!("{v:.3}") } else { format!("{v:.2}") };
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    let sign = if value < 0.0 && digits != "0" { "−" } else { "" };
    format!("{sign}{symbol}{digits}{suffix}")
}

fn compact(symbol: &str) -> impl Fn(f32) -> String + 'static {
    let symbol = symbol.to_owned();
    move |v: f32| tick_label(v, &symbol)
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
    fmt: MoneyFmtOwned,
    label: Option<String>,
    labels: Vec<String>,
    series: Vec<(String, Vec<Money>)>,
    zero: bool,
    height: Option<f32>,
    max_x_labels: Option<usize>,
    hovered: Option<usize>,
    hover: Option<Box<dyn FnOnce(LineChart) -> LineChart>>,
    first: Option<Color>,
}

impl MoneyLineChart {
    pub fn new(key: impl Into<String>, fmt: MoneyFmt<'_>) -> MoneyLineChart {
        MoneyLineChart {
            key: key.into(),
            fmt: fmt.to_owned(),
            label: None,
            labels: Vec::new(),
            series: Vec::new(),
            zero: false,
            height: None,
            max_x_labels: None,
            hovered: None,
            hover: None,
            first: None,
        }
    }

    /// The first series' colour (a single-series chart takes the book's colour).
    pub fn color(mut self, c: Color) -> Self {
        self.first = Some(c);
        self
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

    /// No longer needed: [`nice_range`] never pads across zero. Kept so existing callers build.
    pub fn keep_sign(self) -> Self {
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
        if self.fmt.is_hidden() {
            return super::privacy::chart_hidden(k, self.key, self.label.unwrap_or_default(), self.height.unwrap_or(160.0));
        }
        let all = self.series.iter().flat_map(|(_, v)| v.iter().copied());
        let (lo, hi) = if self.zero { nice_range(all.chain([Money::ZERO])) } else { nice_range(all) };
        let mut chart = LineChart::new(self.key).labels(self.labels).range(lo, hi).format(compact(self.fmt.currency_symbol())).hovered(self.hovered);
        for (i, (name, values)) in self.series.iter().enumerate() {
            let ink = if i == 0 { self.first.unwrap_or_else(|| series_color(k, 0)) } else { series_color(k, i) };
            chart = chart.series_colored(name.clone(), units(values), ink);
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
    key: String,
    label: Option<String>,
    height: f32,
    chart: BarChart,
    fmt: MoneyFmtOwned,
    color: Option<Color>,
}

impl MoneyBarChart {
    pub fn new(key: impl Into<String>, fmt: MoneyFmt<'_>) -> MoneyBarChart {
        let key = key.into();
        MoneyBarChart { chart: BarChart::new(key.clone()), key, label: None, height: 160.0, fmt: fmt.to_owned(), color: None }
    }

    pub fn label(mut self, l: impl Into<String>) -> Self {
        let l = l.into();
        self.label = Some(l.clone());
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
        self.height = h;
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
        if self.fmt.is_hidden() {
            return super::privacy::chart_hidden(k, self.key, self.label.unwrap_or_default(), self.height);
        }
        let color = self.color.unwrap_or_else(|| series_color(k, 0));
        self.chart.color(color).format(compact(self.fmt.currency_symbol())).build(k)
    }
}

#[cfg(test)]
#[path = "chart_tests.rs"]
mod tests;
