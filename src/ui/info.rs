//! A small "i" beside a setting: the explanation it carries, kept off the page until asked
//! for. Pressed (the mouse, or Space or Return with the keyboard's focus on it) it opens a
//! note beside itself; Escape or a press elsewhere closes it and focus returns to the button.
//! The button is in the accessibility tree by its name ("About prices"), with the note's
//! whole text as its description, so a screen reader has it without opening anything.
//!
//! Keys: the button is `{key}`, the open note `{key}/note-content`.

use rune::{El, Tx, col, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Placement, Popover};

use super::icons;

/// The "i" button keyed `key`, named `about` ("About prices"), and its note saying `words`
/// (a line break starts a new paragraph) while `open`. `set` opens or closes it in the
/// caller's state.
pub fn info_tip<S: 'static>(k: &Kit, layer: &mut Vec<El>, key: &str, about: &str, words: &str, open: bool, set: impl Fn(&mut S, bool) + Clone + 'static) -> El {
    let (toggle, close) = (set.clone(), set);
    let button = IconButton::new(&icons::INFO)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label(about.to_owned())
        .on_press(move |s: &mut S, _: &mut Tx| toggle(s, !open))
        .build(k)
        .append_control_description(words.replace('\n', " "))
        .key(key.to_owned());
    Popover::new(format!("{key}/note"))
        .trigger(button)
        .label(about.to_owned())
        .open(open)
        .placement(Placement::BottomStart)
        .max_width(380.0)
        // A line break in `words` starts a new paragraph.
        .child(col().w(340.0).gap(8.0).children(words.split('\n').filter(|p| !p.trim().is_empty()).map(|p| text(p.trim().to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().w_full())))
        .on_close(move |s: &mut S| close(s, false))
        .build(k, layer)
}
