//! A screen's frame: a scrolling page under the toolbar, and titled sections.

use rune::{El, ScrollSpec, Shadow, col, row, text};
use rune_kit::Kit;

use super::layout::{LIST_MAX, Layout};
use super::theme::{self, PAGE_PAD, SECTION_GAP, SECTION_TITLE, card_fill};

/// Padding inside a [`section`] card.
pub const SECTION_PAD: f32 = 16.0;

/// The fixed row and scrollable page share one section gap under the tabs.
pub const VIEW_ROW_BOTTOM: f32 = 6.0;
pub const PAGE_TOP: f32 = SECTION_GAP - VIEW_ROW_BOTTOM;

/// Rune paints the card outline inside its bounds without taking space from the body.
pub fn section_body_width(width: f32) -> f32 {
    width - 2.0 * SECTION_PAD
}

/// How wide a single-column page's content is in a window `window_w` wide with a sidebar `sidebar_w` wide.
pub fn page_width(window_w: f32, sidebar_w: f32) -> f32 {
    (window_w - sidebar_w - 2.0 * PAGE_PAD).min(LIST_MAX)
}

/// The scrolling body every screen returns under its toolbar: `children`, padded, gapped and
/// capped at a readable width. `key` is the screen's prefix (`"networth"`), so scroll position
/// is kept per screen.
pub fn page(k: &Kit, layout: Layout, key: &str, children: impl IntoIterator<Item = El>) -> El {
    page_gapped(k, layout, key, SECTION_GAP, children)
}

/// [`page`] with another gap between its sections (the design's compact pages use 16).
pub fn page_gapped(k: &Kit, layout: Layout, key: &str, gap: f32, children: impl IntoIterator<Item = El>) -> El {
    frame(k, layout, key, gap, LIST_MAX, children)
}

impl Layout {
    /// Multiple columns may use the full work area. Ordinary lists and
    /// detail pages keep the narrower measure with the same leading edge.
    pub fn page(self, k: &Kit, key: &str, gap: f32, children: impl IntoIterator<Item = El>) -> El {
        frame(k, self, key, gap, self.content_max(), children)
    }
}

fn frame(k: &Kit, layout: Layout, key: &str, gap: f32, limit: f32, children: impl IntoIterator<Item = El>) -> El {
    let content = col()
        .key("content")
        .w_full()
        .max_w(layout.frame_max())
        .px(PAGE_PAD)
        .pb(PAGE_PAD)
        .child(rune::el().key(format!("{key}/page-top")).h(PAGE_TOP).a11y_hidden())
        .child(col().w_full().max_w(limit).gap(gap).children(children));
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

/// A flat group inside a dialog. Only the enclosing dialog casts a shadow.
pub fn form_group(k: &Kit) -> El {
    col().w_full().px(SECTION_PAD).radius(14.0).fill(card_fill(k)).border(1.0, k.c.border_weak)
}

pub fn form_row(k: &Kit, label: &str, value: El, error: Option<&str>, last: bool) -> El {
    let line = row().w_full().gap(8.0).min_h(49.0).items_center()
        .child(text(label.to_owned()).font(theme::body(14.0, 450.0, 19.0)).color(k.c.text_muted))
        .child(col().grow(1.0).w(0.0).min_w(0.0).items_end().child(value));
    // Changing an input's ancestor path when an error appears costs it keyboard focus.
    let group = col().w_full().child(line).children(error.map(|message| {
        row().w_full().justify_end().pb(6.0)
            .child(text(message.to_owned()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert"))
    }));
    theme::row_rule(k, group, last)
}

/// Banner colour communicates severity. The caller decides whether to interrupt with an alert.
pub enum Banner {
    Info,
    Warning,
    Error,
}

impl Banner {
    pub fn row(self, k: &Kit, compact: bool) -> El {
        self.surface(k, row().items_center(), compact)
    }

    /// A compact error notice with a warning icon and `role="alert"`. Callers key the root.
    pub fn error_alert(k: &Kit, words: &str) -> El {
        Self::Error.row(k, true).items_start().role("alert").label(words.to_owned())
            .child(rune::icon(&super::icons::WARNING, 16.0).color(k.c.danger.fg).mt(1.5))
            .child(text(words.to_owned()).font(theme::body(13.0, 450.0, 19.0)).color(k.c.text_base).wrap().grow(1.0).w(0.0))
    }

    pub fn surface(self, k: &Kit, container: El, compact: bool) -> El {
        let (fill, edge) = match self {
            Self::Info => (theme::tint(k), k.c.border_weak),
            Self::Warning => (k.c.warning.bg, k.c.warning.border),
            Self::Error => (k.c.danger.bg, k.c.danger.border),
        };
        let (x, y, gap) = if compact { (12.0, 8.0, 8.0) } else { (SECTION_PAD, 10.0, 10.0) };
        container.w_full().px(x).py(y).gap(gap).radius(k.radius.md)
            .fill(fill).border(1.0, edge).role("status")
    }
}

/// Keep fixed notices inside the same gutters and width cap as the tabs and page.
pub fn strip(width: f32, lines: impl IntoIterator<Item = El>) -> El {
    col().w_full().items_center().px(PAGE_PAD).pt(4.0).pb(10.0).gap(8.0)
        .children(lines.into_iter().map(|line| line.max_w(width)))
}

/// Focuses `field` and brings `row` (and any inner scroll `list` around it) into view inside
/// `FormDialog` `dialog`.
pub fn reveal_invalid_in_dialog(tx: &mut rune::Tx, dialog: &str, list: Option<&str>, row: impl Into<String>, field: impl Into<String>) {
    tx.focus(field.into(), true);
    let scope = format!("{dialog}-dialog");
    let row = row.into();
    if let Some(list) = list {
        tx.scroll_center_in_instant(list, row);
        tx.scroll_center_in_instant(scope, list);
    } else {
        tx.scroll_center_in_instant(scope, row);
    }
}
