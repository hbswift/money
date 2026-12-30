//! The available measure, in Rune points *after* text zoom.
//! A window under 1850 keeps the original layouts, including each screen's compact controls,
//! and stops widening them at 1378, centring toolbar, tabs and page together. It is the
//! window that counts, not the page: showing or hiding the sidebar never changes which of the
//! two layouts it is. From 1850 there is room for two independent columns whatever the
//! sidebar takes. Where they have 1760 (after sidebar and page padding) a third column (or a
//! second table beside a chart) can fit without squeezing either one. At 2200 the work area
//! stops widening, centred in the same way.

use rune::{Cx, El, row};

use crate::app::App;
use super::theme::PAGE_PAD;

/// The narrowest window with the large layout.
const WIDE_WINDOW: f32 = 1850.0;
const CONTENT_MAX: f32 = 2200.0;
pub const LIST_MAX: f32 = 1378.0;

#[derive(Clone, Copy)]
pub struct Layout {
    pub window: f32,
    /// The work area's.
    pub width: f32,
    pub height: f32,
}

impl Layout {
    pub fn new(s: &App, cx: &Cx<App>) -> Self {
        let (window, height) = cx.window_size();
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        let layout = Self { window, width: window - sidebar - 2.0 * PAGE_PAD, height };
        Self { width: layout.width.min(layout.content_max()), ..layout }
    }

    pub fn wide(self) -> bool { self.window >= WIDE_WINDOW }

    pub fn expansive(self) -> bool { self.wide() && self.width >= 1760.0 }

    /// A page wider than the original layout was first drawn for, in either layout. A list's
    /// columns fit long names and amounts here. Count the gutters so changing page
    /// padding keeps the same 1342-point pane threshold.
    pub fn roomy(self) -> bool { self.width + 2.0 * PAGE_PAD >= 1342.0 }

    /// Where the work area stops widening: the toolbar's, the tabs' and the strips' limit too.
    pub fn content_max(self) -> f32 { if self.wide() { CONTENT_MAX } else { LIST_MAX } }

    /// The work area at its widest, with its padding.
    pub fn frame_max(self) -> f32 { self.content_max() + 2.0 * PAGE_PAD }

    /// Grow figures and charts continuously. A short, wide window
    /// keeps a compact plot height so its controls stay in reach.
    pub fn size(self, normal: f32, large: f32) -> f32 {
        if !self.wide() { return normal; }
        let width = ((self.width - 1180.0) / 840.0).clamp(0.0, 1.0);
        let height = ((self.height - 750.0) / 620.0).clamp(0.0, 1.0);
        (normal + (large - normal) * width.min(height)).round()
    }

    pub fn gap(self) -> f32 {
        if self.expansive() { 32.0 } else { super::theme::SECTION_GAP }
    }

    /// How many whole rows a scrolling list shows: `least`, and in a window taller than the
    /// default one as many as leave what is under the list on the page too. Reading the layout
    /// rather than adding heights up counts whatever notices and banners are there; Rune
    /// settles such a read before it draws. `keys` are the page's, the list's and that of the
    /// last thing under it (or around it); `head` is what of the list isn't rows.
    pub fn rows(self, cx: &Cx<App>, keys: [&str; 3], head: f32, row_h: f32, least: usize) -> usize {
        if self.height <= crate::shell::WINDOW_SIZE.1 { return least; }
        let [Some(page), Some(list), Some(last)] = keys.map(|key| cx.layout(key)) else { return least };
        let end = |r: [f32; 4]| r[1] + r[3];
        let under = end(last) - end(list) + PAGE_PAD;
        least.max(((end(page) - under - list[1] - head) / row_h) as usize)
    }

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
    rune::col().w(0.0).grow(1.0).min_w(0.0)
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
