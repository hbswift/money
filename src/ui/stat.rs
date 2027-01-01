//! Headline figures: a stat card and a delta badge.

use rune::{El, Tx, icon, row, text};
use rune_kit::Kit;

use super::icons;
use super::money::{MoneyText, percent};
use super::theme::{FIGURE, gain, loss, tabular};
use crate::model::{MASK, Money, MoneyFmt, MoneyFmtOwned};

/// A change and its percent in a tinted pill: `↑ $1,204.00 · 2.1%`. Green when the change
/// goes the good way: up by default, down with [`Self::good_when_down`] (debt, spending).
pub struct DeltaBadge {
    change: Money,
    ratio: Option<f64>,
    fmt: MoneyFmtOwned,
    good_when_down: bool,
}

impl DeltaBadge {
    /// `ratio` is the change as a fraction of the old value (`Money::change_ratio`); `None`
    /// hides the percent (no old value).
    pub fn new(change: Money, ratio: Option<f64>, fmt: MoneyFmt<'_>) -> DeltaBadge {
        DeltaBadge { change, ratio, fmt: fmt.to_owned(), good_when_down: false }
    }

    pub fn good_when_down(mut self) -> Self {
        self.good_when_down = true;
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let fmt = self.fmt.as_fmt();
        if fmt.is_hidden() {
            return row().h(22.0).px(8.0).gap(4.0).items_center().radius(11.0).fill(k.c.hover)
                .label(MASK)
                .child(text(MASK).font(tabular(k.ty.small_medium)).color(k.c.text_muted).single_line());
        }
        let up = self.change.is_positive();
        let flat = self.change.is_zero();
        let good = up != self.good_when_down;
        let (ink, fill) = match (flat, good) {
            (true, _) => (k.c.text_muted, k.c.hover),
            (false, true) => (gain(k), k.c.success.bg),
            (false, false) => (loss(k), k.c.danger.bg),
        };
        let mut words = self.change.abs().format(fmt);
        if let Some(r) = self.ratio {
            words = format!("{words} · {}", percent(r.abs(), fmt));
        }
        let direction = if flat { "No change" } else if up { "Up" } else { "Down" };
        let mut pill = row().h(22.0).px(8.0).gap(4.0).items_center().radius(11.0).fill(fill);
        if !flat {
            pill = pill.child(icon(if up { &icons::ARROW_UP } else { &icons::ARROW_DOWN }, 12.0).color(ink));
        }
        pill.label(format!("{direction} {words}"))
            .child(text(words).font(tabular(k.ty.small_medium)).color(ink).single_line())
    }
}

/// A headline number on a card: a label, the amount large, and an optional delta and caption.
/// With [`Self::on_press`] the whole card is a button (the Overview links each block to its
/// screen).
pub struct StatCard {
    label: String,
    amount: Money,
    fmt: MoneyFmtOwned,
    delta: Option<DeltaBadge>,
    caption: Option<String>,
    cents: bool,
    press: Option<Box<dyn FnOnce(El) -> El>>,
}

impl StatCard {
    pub fn new(label: impl Into<String>, amount: Money, fmt: MoneyFmt<'_>) -> StatCard {
        StatCard { label: label.into(), amount, fmt: fmt.to_owned(), delta: None, caption: None, cents: false, press: None }
    }

    pub fn delta(mut self, d: DeltaBadge) -> Self {
        self.delta = Some(d);
        self
    }

    /// Small text under the figure ("since Oct 1, 2026").
    pub fn caption(mut self, c: impl Into<String>) -> Self {
        self.caption = Some(c.into());
        self
    }

    /// Show cents in the figure (default: whole units, `$461,876`).
    pub fn cents(mut self) -> Self {
        self.cents = true;
        self
    }

    pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.press = Some(Box::new(move |e: El| e.role("button").focusable(true).on_press(f)));
        self
    }

    /// The card fills the width it is given; put several in a `row().gap(16.0)` with
    /// `.grow(1.0)` each (or `.w(..)`).
    pub fn build(self, k: &Kit) -> El {
        let mut foot = row().gap(8.0).items_center().flex_wrap().min_h(22.0);
        if let Some(d) = self.delta {
            foot = foot.child(d.build(k));
        }
        if let Some(c) = self.caption {
            // Wraps rather than running out of a narrow card (three cards at the minimum width).
            foot = foot.child(text(c).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0));
        }
        let fmt = self.fmt.as_fmt();
        let card = super::card(k)
            .gap(8.0)
            .padding(super::SECTION_PAD)
            .min_w(0.0)
            .label(format!("{}: {}", self.label, self.amount.format(fmt)))
            .child(text(self.label).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate())
            .child({
                let figure = MoneyText::new(self.amount, fmt).style(FIGURE).align_start();
                // Beyond ten billion the whole figure can't fit a card: $12.5B.
                let huge = self.amount.abs() >= Money::from_cents(1_000_000_000_000);
                if huge { figure.compact() } else if self.cents { figure } else { figure.whole() }.build(k).shrink().truncate()
            })
            .child(foot);
        match self.press {
            Some(press) => press(card).hover_border(k.c.border_strong).cursor(rune::Cursor::Pointer),
            None => card,
        }
    }
}

/// A change as plain coloured text in whole units: `↓ $3,517 · 0.8%`. Green when it goes the
/// good way (up by default, down with [`Self::good_when_down`]); muted when nothing changed.
/// The quieter form of [`DeltaBadge`] the Open Book screens use.
pub struct ChangeText {
    change: Money,
    ratio: Option<f64>,
    fmt: MoneyFmtOwned,
    good_when_down: bool,
    style: Option<rune::TextStyle>,
    cents: bool,
    percent_only: bool,
}

impl ChangeText {
    pub fn new(change: Money, ratio: Option<f64>, fmt: MoneyFmt<'_>) -> ChangeText {
        ChangeText { change, ratio, fmt: fmt.to_owned(), good_when_down: false, style: None, cents: false, percent_only: false }
    }

    pub fn good_when_down(mut self) -> Self {
        self.good_when_down = true;
        self
    }

    pub fn cents(mut self) -> Self {
        self.cents = true;
        self
    }

    pub fn percent_only(mut self) -> Self {
        self.percent_only = true;
        self
    }

    pub fn style(mut self, s: rune::TextStyle) -> Self {
        self.style = Some(s);
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let fmt = self.fmt.as_fmt();
        let style = self.style.unwrap_or(k.ty.ui_medium);
        if fmt.is_hidden() {
            return row().gap(4.0).items_center().label(MASK)
                .child(text(MASK).font(tabular(style)).color(k.c.text_muted).single_line().a11y_hidden());
        }
        let up = self.change.is_positive();
        // (A percent-only badge with no percent to show falls back to the amount, so it follows
        // the amount's rule: one that reads "$0" is no change.)
        let flat = self.change.is_zero() || (!self.cents && (!self.percent_only || self.ratio.is_none()) && self.change.reads_zero_whole());
        let ink = if flat {
            k.c.text_muted
        } else if up != self.good_when_down {
            gain(k)
        } else {
            loss(k)
        };
        let mut words = if self.cents { self.change.abs().format(fmt) } else { self.change.abs().format_whole(fmt) };
        if let Some(r) = self.ratio {
            let pct = percent(r.abs(), fmt);
            words = if self.percent_only { pct } else { format!("{words} ({pct})") };
        }
        let direction = if flat { "No change" } else if up { "Up" } else { "Down" };
        let mut r = row().gap(4.0).items_center().label(format!("{direction} {words}"));
        if !flat {
            r = r.child(icon(if up { &icons::RISE } else { &icons::FALL }, if style.size <= 12.0 { 12.0 } else { 16.0 }).color(ink));
        }
        r.child(text(words).font(tabular(style)).color(ink).single_line().a11y_hidden())
    }
}
