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

fn button<S: 'static>(k: &Kit, about: &str, open: bool, toggle: impl Fn(&mut S, bool) + 'static) -> El {
    let mut look = k.clone();
    look.c.icon_muted = k.c.icon_accent;
    look.c.icon_base = k.c.icon_accent;
    IconButton::new(&icons::INFO)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .press_on_return(true)
        .label(about.to_owned())
        .on_press(move |s: &mut S, _: &mut Tx| toggle(s, !open))
        .build(&look)
}

/// The "i" button keyed `key`, named `about` ("About prices"), and its note saying `words`
/// (a line break starts a new paragraph) while `open`. `set` opens or closes it in the
/// caller's state.
pub fn info_tip<S: 'static>(k: &Kit, layer: &mut Vec<El>, key: &str, about: &str, words: &str, open: bool, set: impl Fn(&mut S, bool) + Clone + 'static) -> El {
    let (toggle, close) = (set.clone(), set);
    let button = button(k, about, open, toggle)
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

/// [`info_tip`] whose note has two-column rows between its paragraphs (a range and its
/// amount; the last row emphasised), separated by rules: B10's "Which dates are compared?".
#[allow(clippy::too_many_arguments)]
pub fn info_tip_rows<S: 'static>(
    k: &Kit,
    layer: &mut Vec<El>,
    key: &str,
    about: &str,
    before: &[String],
    rows: &[(String, String)],
    after: &[String],
    open: bool,
    set: impl Fn(&mut S, bool) + Clone + 'static,
) -> El {
    let words: Vec<String> = before.iter().cloned()
        .chain(rows.iter().map(|(a, b)| format!("{a} {b}")))
        .chain(after.iter().cloned())
        .collect();
    let (toggle, close) = (set.clone(), set);
    let button = button(k, about, open, toggle)
        .append_control_description(words.join(" "))
        .key(key.to_owned());
    let para = |p: &String| text(p.clone()).font(k.ty.ui).color(k.c.text_base).wrap().w_full();
    let small = |p: &String| text(p.clone()).font(k.ty.small).color(k.c.text_muted).wrap().w_full();
    let mut body = col().w(346.0).gap(11.0)
        .child(text(about.to_owned()).font(super::theme::SECTION_TITLE).color(k.c.text_base).role("heading").wrap().w_full())
        .children(before.iter().map(para));
    if !rows.is_empty() {
        body = body.child(super::theme::divider(k));
        let n = rows.len();
        for (i, (a, b)) in rows.iter().enumerate() {
            let strong = i + 1 == n;
            let font = if strong { k.ty.ui_medium } else { k.ty.ui };
            // The last row is the change: more spending reads as a loss, less as a gain.
            let ink = if !strong { k.c.text_base } else if b.starts_with('+') { super::loss(k) } else if b.starts_with('\u{2212}') { super::gain(k) } else { k.c.text_base };
            body = body.child(rune::row().w_full().gap(12.0)
                .child(text(a.clone()).font(font).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(text(b.clone()).font(super::theme::tabular(font)).color(ink).single_line()));
        }
        if !after.is_empty() { body = body.child(super::theme::divider(k)); }
    }
    body = body.children(after.iter().map(small));
    Popover::new(format!("{key}/note"))
        .trigger(button)
        .label(about.to_owned())
        .open(open)
        .placement(Placement::BottomEnd)
        .max_width(378.0)
        .child(body)
        .on_close(move |s: &mut S| close(s, false))
        .build(k, layer)
}

#[cfg(test)]
#[path = "info_tests.rs"]
mod tests;
