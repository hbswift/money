//! Buttons, one way on every screen. Each returns a kit `Button` to finish as usual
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

use rune_kit::{Button, ButtonVariant, ControlSize};

/// The screen's main action: the contrast fill, last in the header.
pub fn primary(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Contrast)
}

/// A page-header action that isn't the main one.
pub fn secondary(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Neutral)
}

/// "New …" inside a section: small, neutral, with a plus.
pub fn section_add(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).icon(&super::icons::PLUS)
}

/// A quiet small action in a section's heading or on a row.
pub fn section_action(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Ghost).control_size(ControlSize::Small)
}
