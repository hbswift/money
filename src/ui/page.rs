//! A screen's frame: a scrolling page with a header, and titled sections.

use rune::{El, ScrollSpec, col, row, text};
use rune_kit::Kit;

use super::theme::{PAGE_MAX_W, PAGE_PAD, PAGE_TITLE, SECTION_GAP, SECTION_TITLE, card_fill};

/// Padding inside a [`section`] card.
pub const SECTION_PAD: f32 = 16.0;

/// About how wide a [`section`]'s body is in a window `window_w` wide with a sidebar
/// `sidebar_w` wide (0 when hidden): for a view that changes what it shows when space is short
/// (a wide table that will scroll sideways). Within a few points; don't lay out to it exactly.
pub fn section_body_width(window_w: f32, sidebar_w: f32) -> f32 {
    // The split view's frame around the main pane (8 on each free side), the page padding, the
    // section's border and padding.
    let main = window_w - sidebar_w - 16.0;
    main.min(PAGE_MAX_W) - 2.0 * PAGE_PAD - 2.0 * (SECTION_PAD + 1.0)
}

/// The scrolling body every screen returns: `header` then `children`, padded, gapped and
/// capped at a readable width. `key` is the screen's prefix (`"networth"`), so scroll
/// position is kept per screen.
pub fn page(k: &Kit, key: &str, header: El, children: impl IntoIterator<Item = El>) -> El {
    let content = col()
        .key("content")
        .w_full()
        .max_w(PAGE_MAX_W)
        .padding(PAGE_PAD)
        .gap(SECTION_GAP)
        .child(header)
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

/// The top of a screen: a title, an optional line under it, and actions at the end.
///
/// ```ignore
/// PageHeader::new("Net worth")
///     .subtitle("As of Nov 1, 2026")
///     .action(Button::new("Add account").on_press(..).build(k).key("networth/add"))
///     .build(k)
/// ```
pub struct PageHeader {
    title: String,
    subtitle: Option<String>,
    actions: Vec<El>,
}

impl PageHeader {
    pub fn new(title: impl Into<String>) -> PageHeader {
        PageHeader { title: title.into(), subtitle: None, actions: Vec::new() }
    }

    pub fn subtitle(mut self, s: impl Into<String>) -> Self {
        self.subtitle = Some(s.into());
        self
    }

    /// A built button (or any element) at the header's end, in order.
    pub fn action(mut self, e: El) -> Self {
        self.actions.push(e);
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let mut titles = col()
            .gap(2.0)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .child(text(self.title).font(PAGE_TITLE).color(k.c.text_base).role("heading").single_line().truncate());
        if let Some(s) = self.subtitle {
            titles = titles.child(text(s).font(k.ty.ui).color(k.c.text_muted).single_line().truncate());
        }
        row()
            .key("page-header")
            .w_full()
            .gap(12.0)
            .items_center()
            .child(titles)
            .child(row().gap(8.0).items_center().children(self.actions))
    }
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
    col()
        .key(key.to_owned())
        .w_full()
        .gap(12.0)
        .padding(SECTION_PAD)
        .radius(k.radius.lg)
        .fill(card_fill(k))
        .border(1.0, k.c.border_weak)
        .child(head)
        .child(body)
}
