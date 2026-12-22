//! The available measure, in Rune points *after* text zoom, sidebar and page padding.
//! Below 1280 keep the original layouts, including each screen's compact controls.
//! At 1280 there is room for two independent columns. At 1760 a third column
//! (or a second table beside a chart) can fit without squeezing either one.
//! At 2200 stop widening the work area, centring toolbar, tabs and page together.

use rune::{Cx, El, row};

use crate::app::App;
use super::theme::PAGE_PAD;

pub const CONTENT_MAX: f32 = 2200.0;
pub const FRAME_MAX: f32 = CONTENT_MAX + 2.0 * PAGE_PAD;
pub const LIST_MAX: f32 = 1440.0 - 2.0 * PAGE_PAD;

#[derive(Clone, Copy)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
}

impl Layout {
    pub fn new(s: &App, cx: &Cx<App>) -> Self {
        let (w, height) = cx.window_size();
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        Self { width: (w - sidebar - 2.0 * PAGE_PAD).min(CONTENT_MAX), height }
    }

    pub fn wide(self) -> bool { self.width >= 1280.0 }

    pub fn expansive(self) -> bool { self.width >= 1760.0 }

    /// Grow figures, charts and spacing continuously. A short, wide window
    /// keeps a compact plot height so its controls stay in reach.
    pub fn size(self, normal: f32, large: f32) -> f32 {
        if !self.wide() { return normal; }
        let width = ((self.width - 1180.0) / 840.0).clamp(0.0, 1.0);
        let height = ((self.height - 750.0) / 620.0).clamp(0.0, 1.0);
        (normal + (large - normal) * width.min(height)).round()
    }

    pub fn gap(self) -> f32 { self.size(20.0, 36.0) }

    /// A measured, leading column alongside the remaining space.
    pub fn columns(self, first: El, width: f32, second: El) -> El {
        row().w_full().items_start().gap(self.gap())
            .child(first.w(width).min_w(0.0))
            .child(second.w(0.0).grow(1.0).min_w(0.0))
    }
}

/// The widths of a table's columns in `room` points: each its share of it, and never less than
/// what its widest value needs (`needs`, by column). What that adds comes off the first
/// column, the flexible one (a name, which can end in an ellipsis), down to its own need, and
/// then off whatever the other columns have to spare.
pub fn tracks(room: f32, shares: &[f32], needs: &[f32]) -> Vec<f32> {
    let all: f32 = shares.iter().sum();
    let mut widths: Vec<f32> = shares.iter().zip(needs).map(|(s, need)| (room * s / all).max(*need)).collect();
    let others: f32 = widths.iter().skip(1).sum();
    let first = needs.first().copied().unwrap_or_default();
    let short = (others + first - room).max(0.0);
    let spare: f32 = widths.iter().zip(needs).skip(1).map(|(w, need)| w - need).sum();
    if short > 0.0 && spare > 0.0 {
        let give = (short / spare).min(1.0);
        widths.iter_mut().zip(needs).skip(1).for_each(|(w, need)| *w -= (*w - need) * give);
    }
    let others: f32 = widths.iter().skip(1).sum();
    if let Some(w) = widths.first_mut() {
        *w = (room - others).max(0.0);
    }
    widths
}

/// How wide the widest of `figures` is in tabular digits. Only the one with the most
/// characters is measured (the rest can't be wider but for a sign), so a column of hundreds
/// costs one measurement a frame.
pub fn widest_figure(figures: impl IntoIterator<Item = String>, style: rune::TextStyle) -> f32 {
    figures.into_iter().map(|w| (w.chars().count(), w)).max_by_key(|(n, _)| *n)
        .map_or(0.0, |(_, w)| text_width(&w, super::theme::tabular(style)) + 1.0)
}

/// A row's `name` with its `words` below it, in full: for a list whose column is too narrow
/// for both on one line.
pub fn words_under(k: &rune_kit::Kit, name: El, words: String) -> El {
    rune::col().w(0.0).grow(1.0).min_w(0.0).gap(1.0)
        .child(name.w_full())
        .child(rune::text(words).font(k.ty.ui).color(k.c.text_muted).wrap().w_full())
}

/// How wide `words` is drawn, rounded up to a whole point: for a heading's need in [`tracks`].
pub fn text_width(words: &str, style: rune::TextStyle) -> f32 {
    rune::text::measure(words, &[], style, None).0.ceil()
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
