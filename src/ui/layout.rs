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

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
