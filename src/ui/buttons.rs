//! Buttons, one way on every screen. Except for links and the danger builders, each
//! returns a kit `Button` to finish as usual (`.on_press(..).build(k).key(..)`).
//!
//! | Where | Use |
//! | --- | --- |
//! | The screen's main action, last in the page header ("Update balances", "Add bill") | [`primary`] |
//! | Other page-header actions, before the primary one ("Add account", "Categories") | [`secondary`] |
//! | An "add" action inside a section ("New scenario", "New category") | [`section_add`] |
//! | Actions in a section's heading or on a row ("Edit", "Rename", "Show archived") | [`section_action`] / [`row_edit`] |
//! | Destructive entry actions on rows, sections, or inside forms ("Delete", "Remove") | [`row_danger`] / [`section_danger`] / [`form_danger`] + [`build_danger`] |
//! | Acting destructive / overwriting buttons (confirms, "Replace snapshot", "Remove password") | [`build_danger_solid`] (or `ConfirmDialog` / `FormDialog::danger_submit`) |
//! | Toolbar back link to a parent view ("‹ Accounts", "‹ Settings") | [`back`] |
//!
//! **Icons go through the kit's `Button::icon(&icons::X)`** (what [`section_add`] and the
//! `.icon(..)` calls on [`primary`]/[`secondary`] use), which tints the glyph with the button's
//! own ink in every variant, state and theme. `.leading(rune::icon(..).color(..))` with a fixed
//! colour is how a primary button ended up with a near-invisible dark icon on its dark fill.
//!
//! Labels: no button or link in the window ends in an ellipsis, whether it opens a dialog
//! (`Edit`, `Delete`, `Rename`) or acts at once (`Duplicate`, `Reset`). An ellipsis is for menu
//! rows that ask for more ("Choose dates…"), words for work under way ("Importing…") and
//! placeholders ("Choose…"). Dialog buttons come from `FormDialog` / `ConfirmDialog`.

use rune::{Cursor, El, Shadow, Tx, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::{icons, theme};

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
    Button::new(label)
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .icon(&super::icons::PLUS)
        .disabled(super::edits::locked())
}

/// [`section_action`] for an action that changes the book (Edit, Rename, Archive): off
/// while the book can't be changed (`ui::edits`).
pub fn row_edit(label: impl Into<String>) -> Button {
    section_action(label).disabled(super::edits::locked())
}

/// A quiet small pill button in a section's heading or on a row.
pub fn section_action(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small)
}

/// At the start of a row the chevron lines up with the text below, with a full hit area.
pub const BACK_EDGE: f32 = -16.0;
/// The same for the label at the end of a row. The chevron's own drawing is inset, the label isn't.
pub const BACK_END: f32 = -14.0;

/// Always use the navigation accent, including in books with a different chart colour.
pub fn back<S: 'static>(k: &Kit, label: &str, go: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let mut link = k.clone();
    link.c.text_base = k.c.text_accent;
    link.c.icon_base = k.c.text_accent;
    Button::new(label.to_owned())
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .icon(&icons::CHEVRON_LEFT)
        .help(format!("Back to {label}"))
        .on_press(go)
        .build(&link)
}

/// A small destructive row/section action (`Delete`, `Remove`, `Remove password`), disabled
/// while the book is read-only (`ui::edits`). Finish with [`build_danger`].
pub fn row_danger(label: impl Into<String>) -> Button {
    section_danger(label).disabled(super::edits::locked())
}

/// A small destructive action whose disabled state is managed by the caller (e.g. All books'
/// `Delete` under `folder_read_only()`, Backups' `Stop`). Finish with [`build_danger`].
pub fn section_danger(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small)
}

/// A regular-sized destructive action inside an edit form (`Delete account`, `Remove holding`,
/// `Delete person`, `Remove line`, `Remove bonus`, `Remove income`). Finish with [`build_danger`].
pub fn form_danger(label: impl Into<String>) -> Button {
    Button::new(label)
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Regular)
        .disabled(super::edits::locked())
}

/// A kit tuned for a tinted red button: soft crimson fill, crisp red hairline border, and
/// accessible red ink in both light and dark themes.
pub fn danger_tinted_kit(k: &Kit) -> Kit {
    let mut red = k.clone();
    let ink = theme::pair(k, "#b82d2a", "#ffaaa4");
    let border = theme::pair(k, "#cb3a37", "#ff9993").alpha(if k.dark { 0.42 } else { 0.34 });
    let shade = theme::pair(k, "#991b1b", "#030c1b").alpha(if k.dark { 0.22 } else { 0.08 });
    red.c.bg_button_neutral = theme::pair(k, "#fdeceb", "#422b38");
    red.c.text_base = ink;
    red.c.icon_base = ink;
    red.c.danger.fg = ink;
    red.c.hover = k.c.danger.fg.alpha(if k.dark { 0.12 } else { 0.10 });
    red.c.pressed = k.c.danger.fg.alpha(if k.dark { 0.18 } else { 0.16 });
    red.elevation.button_neutral = vec![
        Shadow { spread: 0.75, color: border, ..Default::default() },
        Shadow { y: 1.0, blur: 3.0, color: shade, ..Default::default() },
    ];
    red
}

/// A kit tuned for a solid red acting button: rich crimson fill with white ink in both
/// themes, darkened enough to maintain >= 4.5:1 contrast even beneath Rune's top white sheen.
pub fn danger_solid_kit(k: &Kit) -> Kit {
    let mut red = k.clone();
    red.c.bg_contrast = theme::pair(k, "#ad2320", "#b32522");
    red.c.text_contrast = k.c.white;
    red.c.icon_contrast = k.c.white;
    red.c.contrast_hover = k.c.black.alpha(0.10);
    red.c.contrast_pressed = k.c.black.alpha(0.20);
    red.elevation.button_contrast = vec![
        Shadow { y: 2.0, blur: 7.0, color: theme::pair(k, "#991b1b", "#020714").alpha(0.20), ..Default::default() },
    ];
    red
}

/// Builds `button` as a visibly red tinted pill (for destructive row actions, section actions,
/// and delete/remove buttons inside forms).
pub fn build_danger(button: Button, k: &Kit) -> El {
    button.variant(ButtonVariant::Neutral).build(&danger_tinted_kit(k))
}

/// Builds `button` as a solid red pill with white ink (for the acting button that deletes,
/// removes, or overwrites data).
pub fn build_danger_solid(button: Button, k: &Kit) -> El {
    button.variant(ButtonVariant::Contrast).build(&danger_solid_kit(k))
}

/// A short text action with a trailing chevron, for inline use.
pub fn link<S: 'static>(k: &Kit, key: &str, words: String, action: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let link = row()
        .key(key.to_owned())
        .gap(4.0)
        .items_center()
        .max_w(201.0)
        .min_h(22.0)
        .role("link")
        .label(words.clone())
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .radius(6.0)
        .hover_fill(k.c.hover)
        .on_press(action)
        .child(
            text(words.clone())
                .font(k.ty.ui_medium)
                .color(k.c.text_accent)
                .min_w(0.0)
                .shrink()
                .truncate()
                .single_line()
                .help_when_truncated(words),
        )
        .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.text_accent));
    k.focus_ring(link, 2.0, 2.0)
}
