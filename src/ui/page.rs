//! A screen's frame: a scrolling page under the toolbar, and titled sections.

use rune::{El, ScrollSpec, Shadow, col, row, text};
use rune_kit::Kit;

use super::theme::{PAGE_MAX_W, PAGE_PAD, SECTION_GAP, SECTION_TITLE, card_fill};

/// Padding inside a [`section`] card.
pub const SECTION_PAD: f32 = 16.0;

/// About how wide a [`section`]'s body is in a window `window_w` wide with a sidebar
/// `sidebar_w` wide (0 when hidden): for a view that changes what it shows when space is short
/// (a wide table that will scroll sideways). Within a few points; don't lay out to it exactly.
pub fn section_body_width(window_w: f32, sidebar_w: f32) -> f32 {
    let main = window_w - sidebar_w;
    main.min(PAGE_MAX_W) - 2.0 * PAGE_PAD - 2.0 * (SECTION_PAD + 1.0)
}

/// How wide a page's content is in a window `window_w` wide with a sidebar `sidebar_w` wide.
pub fn page_width(window_w: f32, sidebar_w: f32) -> f32 {
    (window_w - sidebar_w).min(PAGE_MAX_W) - 2.0 * PAGE_PAD
}

/// The scrolling body every screen returns under its toolbar: `children`, padded, gapped and
/// capped at a readable width. `key` is the screen's prefix (`"networth"`), so scroll position
/// is kept per screen.
pub fn page(k: &Kit, key: &str, children: impl IntoIterator<Item = El>) -> El {
    page_gapped(k, key, SECTION_GAP, children)
}

/// [`page`] with another gap between its sections (the design's compact pages use 16).
pub fn page_gapped(k: &Kit, key: &str, gap: f32, children: impl IntoIterator<Item = El>) -> El {
    let content = col()
        .key("content")
        .w_full()
        .max_w(PAGE_MAX_W)
        .px(PAGE_PAD)
        .pt(14.0)
        .pb(PAGE_PAD)
        .gap(gap)
        .children(children);
    k.scroll_bar(
        col()
            .key(format!("{key}/page"))
            .w_full()
            .h_full()
            .min_h(0.0)
            .items_center()
            .scroll(ScrollSpec::default())
            .child(content),
    )
}

/// A titled block of content on a card: `title`, an optional element at the heading's end
/// (a filter, a button), then `body`.
pub fn section(k: &Kit, key: &str, title: &str, trailing: Option<El>, body: El) -> El {
    let mut head = row()
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .items_center()
        .child(text(title.to_owned()).font(SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0).shrink());
    if let Some(t) = trailing {
        head = head.child(t);
    }
    card(k)
        .key(key.to_owned())
        .gap(12.0)
        .padding(SECTION_PAD)
        .child(head)
        .child(body)
}

/// An empty card: rounded, filled and outlined like every block on a page.
pub fn card(k: &Kit) -> El {
    let ink = super::theme::pair(k, "#243654", "#030c1b");
    col().w_full().radius(k.radius.lg).fill(card_fill(k)).border(1.0, k.c.border_weak)
        .box_shadow(Shadow { y: 1.0, blur: 2.0, color: ink.alpha(0.055), ..Default::default() })
        .box_shadow(Shadow { y: 5.0, blur: 15.0, color: ink.alpha(0.045), ..Default::default() })
}
