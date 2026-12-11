//! A book's marks: its coloured tile with the book glyph, its dot, and the colour chooser.

use rune::{El, Tx, el, icon, row};
use rune_kit::Kit;

use super::icons;
use super::theme::{book_ink, on_book};
use crate::model::BookColor;

/// A book's tile: a rounded square in its colour with the book glyph. `side` is 16–52 points.
pub fn book_tile(k: &Kit, color: BookColor, side: f32) -> El {
    let glyph = (side * 0.54).round();
    row()
        .size(side, side)
        .radius((side * 0.27).round())
        .fill(book_ink(k, color))
        .center()
        .a11y_hidden()
        .child(icon(&icons::BOOK, glyph).color(on_book(k)))
}

/// A book's dot (the toolbar's "● Home").
pub fn book_dot(k: &Kit, color: BookColor) -> El {
    el().size(7.0, 7.0).radius(3.5).fill(book_ink(k, color)).a11y_hidden()
}

/// The six colours as round swatches, the chosen one ringed. `key` prefixes each swatch's key
/// (`{key}/{colour id}`); `pick` gets the colour pressed. One Tab stop per swatch, each named
/// by its colour and checked when chosen.
pub fn color_choice<S: 'static>(
    k: &Kit,
    key: &str,
    chosen: BookColor,
    pick: impl Fn(&mut S, BookColor) + Clone + 'static,
) -> El {
    let swatches = BookColor::ALL.into_iter().map(|c| {
        let on = c == chosen;
        let ink = book_ink(k, c);
        let dot = el().size(24.0, 24.0).radius(12.0).fill(ink);
        let pick = pick.clone();
        let mut s = row()
            .key(format!("{key}/{}", c.id()))
            .size(30.0, 30.0)
            .radius(15.0)
            .center()
            .role("radio")
            .label(c.name())
            .checked(on)
            .focusable(true)
            .on_press(move |s: &mut S, _: &mut Tx| pick(s, c))
            .child(dot);
        if on {
            s = s.border(2.0, ink);
        }
        k.focus_ring(s, 2.0, 1.0)
    });
    row().key(key.to_owned()).role("radiogroup").label("Colour").gap(4.0).items_center().children(swatches)
}
