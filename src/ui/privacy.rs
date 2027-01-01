//! Privacy-mode controls and placeholders shared across screens and dialogs.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use super::{icons, theme};

/// The toolbar's hide / reveal button. Uses one stable key (`privacy/toggle`) across both
/// states so keyboard activation never loses or jumps focus and pointer clicks never leave a
/// focus ring.
pub fn toolbar_toggle<S: 'static>(k: &Kit, hidden: bool, on_press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    if hidden {
        Button::new("Show amounts")
            .variant(ButtonVariant::Neutral)
            .help("Show amounts (\u{21e7}\u{2318}H)")
            .on_press(on_press)
            .build(k)
            .key("privacy/toggle")
    } else {
        IconButton::new(&icons::EYE)
            .variant(IconButtonVariant::Neutral)
            .label("Hide amounts")
            .help("Hide amounts (\u{21e7}\u{2318}H)")
            .on_press(on_press)
            .build(k)
            .key("privacy/toggle")
    }
}

/// The calm blue status banner shown under the toolbar whenever privacy mode is on.
pub fn banner(k: &Kit, width: f32) -> El {
    let border = theme::pair(k, "#c7ddf8", "#2d5580");
    let strip = row()
        .key("privacy/banner")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .items_center()
        .radius(k.radius.md)
        .fill(theme::selected(k))
        .border(1.0, border)
        .role("status")
        .child(icon(&icons::EYE_OFF, 16.0).color(k.c.text_accent).a11y_hidden())
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .flex_wrap()
                .gaps(4.0, 8.0)
                .items_center()
                .child(text("Privacy mode is on").font(k.ty.ui_medium).color(k.c.text_accent).single_line())
                .child(
                    text("Amounts and charts are hidden. Names and dates remain visible.")
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .wrap()
                        .shrink()
                        .min_w(0.0),
                ),
        );
    super::strip(width, [strip])
}

/// Placeholder panel shown in place of any chart, ring or diagram while privacy mode is on.
pub fn chart_hidden(k: &Kit, key: impl Into<String>, accessible_label: impl Into<String>, height: f32) -> El {
    let label = accessible_label.into();
    let spoken = if label.is_empty() { "Chart hidden".to_owned() } else { format!("{label}: chart hidden") };
    row()
        .key(key.into())
        .w_full()
        .h(height)
        .center()
        .gap(8.0)
        .radius(k.radius.lg)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .role("group")
        .label(spoken)
        .child(icon(&icons::EYE_OFF, 16.0).color(k.c.text_muted).a11y_hidden())
        .child(text("Chart hidden").font(k.ty.ui).color(k.c.text_muted).single_line().a11y_hidden())
}

/// Placeholder panel with a fixed width and height (for square rings and side-by-side diagrams).
pub fn chart_hidden_sized(k: &Kit, key: impl Into<String>, accessible_label: impl Into<String>, width: f32, height: f32) -> El {
    chart_hidden(k, key, accessible_label, height).w(width)
}

/// An even neutral bar for small proportional visuals (sparklines, inline bars, meters) where
/// a full "Chart hidden" panel does not fit.
pub fn neutral_bar(k: &Kit, height: f32) -> El {
    el().w_full().h(height).radius(height / 2.0).fill(k.c.layer_03).a11y_hidden()
}

/// Compact banner inside a dialog that contains or edits amounts, giving a direct way to
/// reveal them without leaving the dialog.
pub fn dialog_bar<S: 'static>(k: &Kit, key_prefix: &str, on_show: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let border = theme::pair(k, "#c7ddf8", "#2d5580");
    let show = Button::new("Show amounts")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .help("Show amounts (\u{21e7}\u{2318}H)")
        .on_press(on_show)
        .build(k)
        .key(format!("{key_prefix}/show-amounts"));
    row()
        .key(format!("{key_prefix}/privacy"))
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .items_center()
        .radius(k.radius.md)
        .fill(theme::selected(k))
        .border(1.0, border)
        .role("status")
        .child(icon(&icons::EYE_OFF, 16.0).color(k.c.text_accent).a11y_hidden())
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .child(text("Amounts are hidden").font(k.ty.ui_medium).color(k.c.text_accent).wrap()),
        )
        .child(show)
}

/// Returns the in-dialog "Amounts are hidden / Show amounts" bar while privacy mode is on.
pub fn dialog_notice(s: &crate::app::App, k: &Kit, key_prefix: &str) -> Option<El> {
    s.hide_amounts.then(|| dialog_bar(k, key_prefix, |s: &mut crate::app::App, tx: &mut Tx| s.set_hide_amounts(false, tx)))
}

/// Banner with an inline "Show amounts" button for screens without a toolbar (first launch).
pub fn banner_with_toggle<S: 'static>(k: &Kit, width: f32, on_show: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let border = theme::pair(k, "#c7ddf8", "#2d5580");
    let show = Button::new("Show amounts")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .help("Show amounts (\u{21e7}\u{2318}H)")
        .on_press(on_show)
        .build(k)
        .key("privacy/toggle");
    let strip = row()
        .key("privacy/banner")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .items_center()
        .radius(k.radius.md)
        .fill(theme::selected(k))
        .border(1.0, border)
        .role("status")
        .child(icon(&icons::EYE_OFF, 16.0).color(k.c.text_accent).a11y_hidden())
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .flex_wrap()
                .gaps(4.0, 8.0)
                .items_center()
                .child(text("Privacy mode is on").font(k.ty.ui_medium).color(k.c.text_accent).single_line())
                .child(
                    text("Amounts and charts are hidden. Names and dates remain visible.")
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .wrap()
                        .shrink()
                        .min_w(0.0),
                ),
        )
        .child(show);
    super::strip(width, [strip])
}

/// Prepends the compact in-dialog reveal bar to an optional `ConfirmDialog` body while privacy
/// mode is on.
pub fn confirm_body(s: &crate::app::App, k: &Kit, key_prefix: &str, body: Option<El>) -> Option<El> {
    match (dialog_notice(s, k, key_prefix), body) {
        (Some(bar), Some(inner)) => Some(col().w_full().gap(12.0).child(bar).child(inner)),
        (Some(bar), None) => Some(bar),
        (None, inner) => inner,
    }
}
