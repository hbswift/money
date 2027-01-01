//! Amounts on screen.

use rune::{Align, El, TextStyle, text};
use rune_kit::Kit;

use super::theme::{gain, loss, tabular};
use crate::model::{MASK, Money, MoneyFmt, MoneyFmtOwned};

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    /// Base text colour; negative amounts in the loss colour.
    Plain,
    /// Muted text colour; negative amounts in the loss colour.
    Muted,
    /// A change: `+`/`−` sign, gain or loss colour (inverted with `good_when_down`), zero muted.
    Change { good_when_down: bool },
}

/// An amount as text: tabular figures, aligned to the end of whatever width it is given (give it
/// `.w(..)`, `.w_full()` or a grown column), negatives always distinguishable.
///
/// ```ignore
/// MoneyText::new(balance, s.data.symbol()).build(k)                 // $1,234.50
/// MoneyText::new(change, sym).change().build(k)                     // +$120.00 in green
/// MoneyText::new(debt_change, sym).change().good_when_down().build(k) // −$500.00 in green
/// MoneyText::new(total, sym).style(theme::FIGURE).build(k)
/// ```
pub struct MoneyText {
    amount: Money,
    fmt: MoneyFmtOwned,
    style: Option<TextStyle>,
    tone: Tone,
    compact: bool,
    whole: bool,
    align: Align,
    owed: bool,
}

/// An amount owed, in words: `$1,344.99`, or for a negative one (the lender owes you: an
/// overpaid card) `$120.00 credit`. What [`MoneyText::owed`] draws, for labels and sentences.
pub fn owed_words(amount: Money, fmt: MoneyFmt<'_>) -> String {
    if fmt.is_hidden() {
        return MASK.to_owned();
    }
    if amount.is_negative() { format!("{} credit", amount.abs().format(fmt)) } else { amount.format(fmt) }
}

/// [`owed_words`] in whole units (`$120 credit`).
pub fn owed_words_whole(amount: Money, fmt: MoneyFmt<'_>) -> String {
    if fmt.is_hidden() {
        return MASK.to_owned();
    }
    // A credit under half a unit rounds to nothing: "$0", not "$0 credit".
    if amount.is_negative_whole() { format!("{} credit", amount.abs().format_whole(fmt)) } else { amount.abs().format_whole(fmt) }
}

fn huge(amount: Money) -> bool {
    amount.abs() >= Money::from_cents(1_000_000_000_000)
}

impl MoneyText {
    pub fn new(amount: Money, fmt: MoneyFmt<'_>) -> MoneyText {
        MoneyText { amount, fmt: fmt.to_owned(), style: None, tone: Tone::Plain, compact: false, whole: false, align: Align::End, owed: false }
    }

    /// The text style (default `k.ty.ui`); tabular figures are added for you.
    pub fn style(mut self, style: TextStyle) -> Self {
        self.style = Some(style);
        self
    }

    pub fn muted(mut self) -> Self {
        self.tone = Tone::Muted;
        self
    }

    /// Shows a change: always signed, coloured as a gain when positive.
    pub fn change(mut self) -> Self {
        self.tone = Tone::Change { good_when_down: false };
        self
    }

    /// With [`Self::change`]: a decrease is the good direction (debt, spending).
    pub fn good_when_down(mut self) -> Self {
        self.tone = Tone::Change { good_when_down: true };
        self
    }

    /// `$1.25M` instead of `$1,250,000.00`.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// [`Self::compact`] when the amount is ten billion or more, where the digits written out
    /// don't fit a column or a headline (`$1T` rather than `$1,000,000,925,505`). Otherwise
    /// as it was.
    pub fn compact_if_huge(mut self) -> Self {
        if huge(self.amount) {
            self.compact = true;
        }
        self
    }

    /// `$461,876` instead of `$461,876.00` (headline figures). With [`Self::change`]: `+$1,205`.
    pub fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    /// The amount is one that is owed (a debt's balance, the liabilities' total). Debts are
    /// kept as positive amounts owed and shown without a minus; a negative one means the
    /// lender owes you (a card paid over, a loan refunded), which is good news and no loss.
    /// It is written as the amount with "credit" after it, `$120.00 credit`, in the ink any
    /// amount has, never with a minus and never in the loss colour. Nothing changes for an
    /// amount that is zero or more, or for a [`Self::change`].
    pub fn owed(mut self) -> Self {
        self.owed = true;
        self
    }

    /// Start-aligned instead of end-aligned (a figure under a label, not in a column).
    pub fn align_start(mut self) -> Self {
        self.align = Align::Start;
        self
    }

    fn words(&self, compact: bool) -> String {
        if self.fmt.is_hidden() {
            return MASK.to_owned();
        }
        let fmt = self.fmt.as_fmt();
        let s = fmt.currency_symbol();
        // Owed and below zero: the lender's debt to you, written as a credit.
        let owed_below = self.owed && self.amount.is_negative() && !matches!(self.tone, Tone::Change { .. });
        let m = if owed_below { self.amount.abs() } else { self.amount };
        let label = match (self.tone, compact) {
            (Tone::Change { .. }, true) => {
                let body = m.format_compact(fmt);
                // Nothing as shown has no sign either way.
                let sign = if m.is_positive() && body != format!("{s}0") { "+" } else { "" };
                format!("{sign}{body}")
            }
            (Tone::Change { .. }, false) if self.whole => {
                let body = m.abs().format_whole(fmt);
                let sign = if body == format!("{s}0") { "" } else if m.is_positive() { "+" } else { "\u{2212}" };
                format!("{sign}{body}")
            }
            (Tone::Change { .. }, false) => m.format_signed(fmt),
            (_, true) => m.format_compact(fmt),
            _ if self.whole => m.format_whole(fmt),
            (_, false) => m.format(fmt),
        };
        // (One that rounds to nothing as shown, in whole units or compact, is "$0", not
        // "$0 credit".)
        if owed_below && label != format!("{s}0") { format!("{label} credit") } else { label }
    }

    fn ink(&self, k: &Kit) -> rune::Color {
        if self.fmt.is_hidden() {
            return match self.tone {
                Tone::Plain => k.c.text_base,
                Tone::Muted | Tone::Change { .. } => k.c.text_muted,
            };
        }
        let m = self.amount;
        // Zero as shown: under half a unit reads "$0" in whole units and compact alike
        // (compact writes whole units below a thousand), so it has no gain or loss colour.
        let reads_zero = m.is_zero() || ((self.whole || self.compact) && m.reads_zero_whole());
        match self.tone {
            _ if reads_zero && self.tone == Tone::Plain => k.c.text_base,
            _ if reads_zero => k.c.text_muted,
            Tone::Change { good_when_down } => {
                if m.is_positive() != good_when_down { gain(k) } else { loss(k) }
            }
            _ if m.is_negative() && !self.owed => loss(k),
            Tone::Muted => k.c.text_muted,
            Tone::Plain => k.c.text_base,
        }
    }

    pub fn build(self, k: &Kit) -> El {
        let el = text(self.words(self.compact)).font(tabular(self.style.unwrap_or(k.ty.ui)))
            .color(self.ink(k)).align(self.align).single_line();
        if !self.fmt.is_hidden() && self.compact && huge(self.amount) {
            el.label(self.words(false))
        } else {
            el
        }
    }

    /// The words [`Self::build`] draws, for a column's need (`ui::layout::widest_figure`).
    pub fn shown(&self) -> String {
        self.words(self.compact)
    }

    /// Keep the amount intact in a fixed column. When the number would
    /// get too small, abbreviate it and keep the full amount on hover.
    pub fn column(self, k: &Kit, width: f32) -> El {
        let base = tabular(self.style.unwrap_or(k.ty.ui));
        if self.fmt.is_hidden() {
            let style = fit_style(MASK, base, width);
            return text(MASK).font(style).w(width).color(self.ink(k)).align(self.align).single_line();
        }
        let full = self.words(false);
        let style = fit_style(&full, base, width);
        let number = if !self.compact && style.size >= base.size * 0.85 {
            text(full).font(style)
        } else {
            let short = self.words(true);
            let style = fit_style(&short, base, width);
            text(short).font(style).label(full.clone()).help(full)
        };
        number.w(width).color(self.ink(k)).align(self.align).single_line()
    }
}

/// A whole-unit headline. Keep the original figure for help and accessibility.
pub fn headline(k: &Kit, amount: Money, fmt: MoneyFmt<'_>, width: f32, size: f32) -> El {
    if fmt.is_hidden() {
        return headline_label(k, None, MASK, MASK, width, size);
    }
    headline_label(k, Some(amount), &amount.format_whole(fmt), &amount.format_compact(fmt), width, size)
}

/// Also handles cents, signed changes, credits, and retirement income
/// labels (which can be a source count instead of a monetary amount).
pub fn headline_label(k: &Kit, amount: Option<Money>, words: &str, compact: &str, width: f32, size: f32) -> El {
    let (shown, style) = fitted(amount, words, compact, width, size);
    let el = text(shown.to_owned()).label(words.to_owned())
        .font(style).color(k.c.text_base).single_line().min_w(0.0);
    if words == MASK { el } else { el.help(words.to_owned()) }
}

fn fitted<'a>(amount: Option<Money>, words: &'a str, compact: &'a str, width: f32, size: f32) -> (&'a str, TextStyle) {
    let base = super::theme::display(size);
    if !amount.is_some_and(huge) {
        let style = fit_style(words, base, width);
        if style.size >= size * 0.7 { return (words, style); }
    }
    (compact, fit_style(compact, base, width))
}

/// Reshape at the new optical size instead of assuming glyph advances
/// scale exactly. Preserve line height so neighbouring columns stay aligned.
fn fit_style(words: &str, mut style: TextStyle, width: f32) -> TextStyle {
    let room = (width - 2.0).max(1.0);
    for _ in 0..3 {
        let measured = rune::text::measure(words, &[], style, None).0;
        if measured <= room { break; }
        let scale = room / measured;
        style.size *= scale;
        style.tracking *= scale;
    }
    style
}

/// A ratio as a percent: `0.0213` → `2.1%`, `1.5` → `150%`, `-0.004` → `−0.4%`.
/// Returns [`MASK`] when `fmt.is_hidden()`.
pub fn percent(ratio: f64, fmt: MoneyFmt<'_>) -> String {
    if fmt.is_hidden() {
        return MASK.to_owned();
    }
    let pct = ratio * 100.0;
    let body = if pct.abs() >= 100.0 { format!("{:.0}%", pct.abs()) } else { format!("{:.1}%", pct.abs()) };
    if pct < 0.0 && body != "0.0%" { format!("\u{2212}{body}") } else { body }
}

#[cfg(test)]
#[path = "money_tests.rs"]
mod tests;
