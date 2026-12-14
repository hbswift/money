//! Buttons, one way on every screen. Except for inline links, each returns a kit `Button` to finish as usual
//! (`.on_press(..).build(k).key(..)`).
//!
//! | Where | Use |
//! | --- | --- |
//! | The screen's main action, last in the page header ("Update balances", "Add bill") | [`primary`] |
//! | Other page-header actions, before the primary one ("Add account", "Categories") | [`secondary`] |
//! | An "add" action inside a section ("New scenario", "New category") | [`section_add`] |
//! | Actions in a section's heading or on a row ("Edit…", "Rename…", "Show archived") | [`section_action`] |
//!
//! **Icons go through the kit's `Button::icon(&icons::X)`** (what [`section_add`] and the
//! `.icon(..)` calls on [`primary`]/[`secondary`] use), which tints the glyph with the button's
//! own ink in every variant, state and theme. `.leading(rune::icon(..).color(..))` with a fixed
//! colour is how a primary button ended up with a near-invisible dark icon on its dark fill.
//!
//! Labels: an action that opens a dialog asking for more ends in an ellipsis (`Edit…`,
//! `Delete…`, `Rename…`), as on the Mac; one that acts at once doesn't (`Duplicate`, `Reset`).
//! Dialog buttons come from `FormDialog` / `ConfirmDialog`.

use rune::{Cursor, El, Tx, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use super::icons;

/// The screen's main action: the contrast fill, last in the header.
pub fn primary(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Contrast).disabled(super::edits::locked())
}

/// A page-header action that isn't the main one.
pub fn secondary(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Neutral).disabled(super::edits::locked())
}

/// "New …" inside a section: small, neutral, with a plus.
pub fn section_add(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).icon(&super::icons::PLUS).disabled(super::edits::locked())
}

/// [`section_action`] for an action that changes the book (Edit…, Delete…, Remove): off
/// while the book can't be changed (`ui::edits`).
pub fn row_edit(label: impl Into<String>) -> Button {
    section_action(label).disabled(super::edits::locked())
}

/// A quiet small action in a section's heading or on a row.
pub fn section_action(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Ghost).control_size(ControlSize::Small)
}

/// A short text action with a trailing chevron, for inline use.
pub fn link<S: 'static>(k: &Kit, key: &str, words: String, action: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let link = row().key(key.to_owned()).gap(4.0).items_center().max_w(201.0).min_h(22.0)
        .role("link").label(words.clone()).cursor(Cursor::Pointer).focusable(true).press_on_return()
        .radius(6.0).hover_fill(k.c.hover).on_press(action)
        .child(text(words.clone()).font(k.ty.ui_medium).color(k.c.text_accent).min_w(0.0)
            .shrink().truncate().single_line().help_when_truncated(words))
        .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.text_accent));
    k.focus_ring(link, 2.0, 2.0)
}
