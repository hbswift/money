//! Privacy-mode controls, masked numeric inputs, and placeholders shared across screens
//! and dialogs.

use std::ops::Range;

use rune::{ClipboardContent, El, Key, KeyEvent, PopupItem, PopupMenu, TextEdit, TextSubstitutions, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextInput};

use super::{grouping, icons, theme};
use crate::model::MASK;

/// Body text for the privacy-mode status banner (kept short so it fits one line at 860×560).
pub const BANNER_BODY: &str = "Amounts and charts are hidden. Names, dates and notes show.";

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

fn banner_strip(k: &Kit, width: f32, trailing: Option<El>) -> El {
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
                    text(BANNER_BODY)
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .wrap()
                        .shrink()
                        .min_w(0.0),
                ),
        )
        .children(trailing);
    super::strip(width, [strip])
}

/// The calm blue status banner shown under the toolbar whenever privacy mode is on.
pub fn banner(k: &Kit, width: f32) -> El {
    banner_strip(k, width, None)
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
    let show = Button::new("Show amounts")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .help("Show amounts (\u{21e7}\u{2318}H)")
        .on_press(on_show)
        .build(k)
        .key("privacy/toggle");
    banner_strip(k, width, Some(show))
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

/// Drawn replacement for a masked numeric input: empty shows the placeholder, any non-empty
/// text draws the exact same six dots (`MASK`) regardless of character count.
pub fn mask_ranges(text: &str) -> Vec<(Range<usize>, String)> {
    if text.is_empty() { Vec::new() } else { vec![(0..text.len(), MASK.to_owned())] }
}

fn is_privacy_masked(edit: &TextEdit) -> bool {
    edit.replacements().iter().any(|(_, rep)| rep == MASK)
}

/// Returns `edit` with replacements matching `hidden` (fixed six dots when hidden and non-empty,
/// grouped commas when visible and `grouped`), cloning into `scratch` only when they differ.
/// Never switches `TextEdit` to single-line `.secure()`, which would leak character count as N
/// dots and wipe undo history.
pub fn masked_edit<'a>(edit: &'a TextEdit, hidden: bool, grouped: bool, scratch: &'a mut Option<TextEdit>) -> &'a TextEdit {
    if hidden {
        let want = mask_ranges(&edit.text);
        if !edit.is_secure() && edit.replacements() == want.as_slice() {
            return edit;
        }
        let mut copy = edit.clone();
        copy.set_secure(false);
        copy.set_replacements(want);
        return scratch.insert(copy);
    }
    if !edit.is_secure() && !is_privacy_masked(edit) {
        return edit;
    }
    let mut copy = edit.clone();
    copy.set_secure(false);
    if grouped {
        copy.set_replacements(grouping::commas(&copy.text));
    } else {
        copy.set_replacements(std::iter::empty::<(Range<usize>, &str)>());
    }
    scratch.insert(copy)
}

/// Syncs `edit`'s replacements inside an `on_edit` lens so focus sync (`sync_input_focus`)
/// always carries the fixed six-dot mask while hidden and immediately restores drawn thousands
/// grouping when privacy mode is turned off.
pub fn sync_mask(edit: &mut TextEdit, hidden: bool, grouped: bool) -> &mut TextEdit {
    if edit.is_secure() {
        edit.set_secure(false);
    }
    if hidden {
        let want = mask_ranges(&edit.text);
        if edit.replacements() != want.as_slice() {
            edit.set_replacements(want);
        }
    } else if is_privacy_masked(edit) {
        if grouped {
            edit.set_replacements(grouping::commas(&edit.text));
        } else {
            edit.set_replacements(std::iter::empty::<(Range<usize>, &str)>());
        }
    }
    edit
}

/// Updates grouping/paste normalization (`grouping::draw`) and keeps the fixed six-dot mask
/// active when `hidden` is true.
pub fn draw_masked(edit: &mut TextEdit, prior: &mut grouping::Prior, hidden: bool, grouped: bool) {
    if grouped {
        grouping::draw(edit, prior);
    }
    if hidden {
        edit.set_replacements(mask_ranges(&edit.text));
    }
}

/// Applies fixed six-dot masking (or drawn thousands grouping when visible) to a numeric
/// `TextInput`. While hidden:
/// - Any non-empty value draws `MASK` (six dots), never revealing length at rest, focused,
///   selected, or while typing.
/// - Copy, Cut, Ctrl+K kill-buffer, drag-out, spellcheck, and context-menu Copy/Cut are blocked.
/// - Typing or pasting into an untouched prefilled field with a collapsed caret replaces the
///   unseen value instead of appending to it; Backspace on a prefilled/selected value clears it
///   to the placeholder, while Backspace while typing deletes one character at a time with full
///   undo support.
pub fn apply_numeric_mask<S: 'static>(
    input: TextInput,
    text: &str,
    hidden: bool,
    grouped: bool,
    edit_lens: impl for<'s> Fn(&'s mut S) -> &'s mut TextEdit + Clone + 'static,
    after_edit: impl Fn(&mut S, &mut Tx) + 'static,
) -> TextInput {
    if !hidden {
        return if grouped { input.replace_ranges(grouping::commas(text)) } else { input };
    }
    let paste_lens = edit_lens.clone();
    input
        .replace_ranges(mask_ranges(text))
        .drag_selection(false)
        .spellcheck(false)
        .autocorrect(false)
        .text_substitutions(TextSubstitutions::NONE)
        .on_input_copy(|_: &mut S, _, _| Some(ClipboardContent::new("")))
        .on_input_paste(move |s: &mut S, _, _| {
            // Covers keyboard Cmd+V, context-menu Paste, and macOS native Edit › Paste:
            // an untouched prefilled field with a collapsed caret selects all so Paste replaces
            // the unseen value instead of silently appending to it.
            let edit = paste_lens(s);
            let (a, b) = edit.range();
            if edit.is_pristine() && a == b && !edit.text.is_empty() {
                edit.set_selection(0, edit.text.len());
            }
            false
        })
        .field_menu(
            |_: &mut S, _, _| {
                let mut m = PopupMenu::new().item(PopupItem::new("paste", "Paste"));
                if !cfg!(target_os = "macos") {
                    m = m.item(PopupItem::new("select-all", "Select All"));
                }
                m
            },
            |_: &mut S, _, _, _| {},
        )
        .on_key_preview(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let cmd_mod = ev.mods.cmd || ev.mods.ctrl;
            let is_copy_or_cut = cmd_mod && !ev.mods.alt && match &ev.key {
                Key::Command('c' | 'C' | 'x' | 'X') => true,
                Key::Text(t) => matches!(t.as_str(), "c" | "C" | "x" | "X"),
                _ => false,
            };
            // Block Ctrl+K / Ctrl+W kill-ring commands so masked digits never enter Rune's kill buffer.
            let is_kill = ev.mods.ctrl && !ev.mods.cmd && !ev.mods.alt
                && matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("k") || t.eq_ignore_ascii_case("w"));
            if is_copy_or_cut || is_kill {
                return true;
            }
            let is_paste = cmd_mod && !ev.mods.alt && match &ev.key {
                Key::Command('v' | 'V') => true,
                Key::Text(t) => matches!(t.as_str(), "v" | "V"),
                _ => false,
            };
            let is_plain_text = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt
                && matches!(&ev.key, Key::Text(t) if t.chars().any(|c| !c.is_control()));
            if is_plain_text || is_paste {
                let edit = edit_lens(s);
                let (a, b) = edit.range();
                if edit.is_pristine() && a == b && !edit.text.is_empty() {
                    edit.set_selection(0, edit.text.len());
                }
                return false;
            }
            // Intercept every Backspace, Delete, and Ctrl+H / Ctrl+D directly on TextEdit::key
            // (which has no kill buffer) so Option+Backspace / Cmd+Backspace / Option+Delete can
            // never copy masked digits into Rune's macOS kill buffer, and plain Backspace/Delete
            // while typing remove one character at a time with full undo support.
            let ctrl_del = ev.mods.ctrl && !ev.mods.cmd && !ev.mods.alt
                && matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("h") || t.eq_ignore_ascii_case("d"));
            if matches!(ev.key, Key::Backspace | Key::Delete) || ctrl_del {
                let edit = edit_lens(s);
                let (a, b) = edit.range();
                let word_or_line = ev.mods.cmd || ev.mods.alt;
                edit.set_replacements(std::iter::empty::<(Range<usize>, &str)>());
                if word_or_line || a != b || edit.is_pristine() {
                    if !edit.text.is_empty() {
                        if a == b {
                            edit.set_selection(0, edit.text.len());
                        }
                        edit.insert("");
                    }
                } else {
                    let key = if ctrl_del {
                        if matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("d")) { Key::Delete } else { Key::Backspace }
                    } else {
                        ev.key.clone()
                    };
                    edit.key(&KeyEvent { key, mods: rune::Mods::default() }, None);
                }
                edit.set_replacements(mask_ranges(&edit.text));
                after_edit(s, tx);
                return true;
            }
            false
        })
}

/// What a numeric field visually draws for width measurement (`MASK` when hidden and non-empty,
/// else grouped). Never varies with character count while hidden.
pub fn numeric_drawn(typed: &str, hidden: bool) -> String {
    if hidden {
        if typed.is_empty() { String::new() } else { MASK.to_owned() }
    } else {
        crate::model::grouping::drawn(typed)
    }
}
