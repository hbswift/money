//! A book's marks: its coloured tile with its icon, its dot, and the colour and icon choosers.

use rune::{Color, El, Icon, Tx, el, icon, row};
use rune_kit::Kit;

use super::icons;
use super::theme::{book_ink, on_book};
use crate::model::{BookColor, BookIcon};

/// The drawing of a book's icon.
pub fn glyph(icon: BookIcon) -> &'static Icon {
    match icon {
        BookIcon::Book => &icons::BOOK,
        BookIcon::House => &icons::BOOK_HOUSE,
        BookIcon::Briefcase => &icons::BOOK_BRIEFCASE,
        BookIcon::PiggyBank => &icons::BOOK_PIGGY_BANK,
        BookIcon::Sprout => &icons::BOOK_SPROUT,
        BookIcon::Star => &icons::BOOK_STAR,
    }
}

/// A book's tile: a rounded square in its colour with its icon. `side` is 16–52 points. It is
/// hidden from screen readers (the book's name is beside it); its test id, `book-tile/
/// {colour id}/{icon id}`, is how a headless test sees which tile is drawn.
pub fn book_tile(k: &Kit, color: BookColor, mark: BookIcon, side: f32) -> El {
    row()
        .test_id(format!("book-tile/{}/{}", color.id(), mark.id()))
        .size(side, side)
        .radius((side * 0.27).round())
        .fill(book_ink(k, color))
        .center()
        .a11y_hidden()
        .child(icon(glyph(mark), (side * 0.54).round()).color(on_book(k)))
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

/// The six icons in a row the size of [`color_choice`]'s, drawn in `color` (the book's, or
/// the one being chosen) so the row previews the tile: the chosen one is the tile itself,
/// ringed; the others are the icon in that colour on a tint of it. `key` prefixes each
/// choice's key (`{key}/{icon id}`); `pick` gets the icon pressed. One Tab stop each, named by
/// its icon and checked when chosen.
pub fn icon_choice<S: 'static>(
    k: &Kit,
    key: &str,
    chosen: BookIcon,
    color: BookColor,
    pick: impl Fn(&mut S, BookIcon) + Clone + 'static,
) -> El {
    let ink = book_ink(k, color);
    let choices = BookIcon::ALL.into_iter().map(|i| {
        let on = i == chosen;
        let tile = if on {
            book_tile(k, color, i, 24.0)
        } else {
            row().size(24.0, 24.0).radius(6.0).fill(Color { a: ink.a * 0.14, ..ink }).center().child(icon(glyph(i), 14.0).color(ink))
        };
        let pick = pick.clone();
        let mut s = row()
            .key(format!("{key}/{}", i.id()))
            .size(30.0, 30.0)
            .radius(9.0)
            .center()
            .role("radio")
            .label(i.name())
            .checked(on)
            .focusable(true)
            .on_press(move |s: &mut S, _: &mut Tx| pick(s, i))
            .child(tile);
        if on {
            s = s.border(2.0, ink);
        }
        k.focus_ring(s, 2.0, 1.0)
    });
    row().key(key.to_owned()).role("radiogroup").label("Icon").gap(4.0).items_center().children(choices)
}
