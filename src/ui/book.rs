//! A book's marks: its coloured tile with its icon, its dot, and the colour and icon choosers.

use rune::{Color, El, Icon, Tx, el, icon, row};
use rune_kit::Kit;

use super::icons;
use super::theme::{book_ink, cover};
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

/// A book is identifiable by both its mark and its binding even when locked.
/// The page block, headband and the hinge scale with the book's height.
pub fn book_tile(k: &Kit, color: BookColor, mark: BookIcon, side: f32) -> El {
    let (top, base) = cover(color);
    let w = side * 0.80;
    let r = side * 0.105;
    let white = k.c.white;
    let shade = k.c.black;
    let front = row().absolute(0.0, 0.0).size(w, side * 0.90).radius(r)
        .gradient(top, base)
        .border_gradient(0.65, white.alpha(0.25), shade.alpha(0.08))
        .center()
        .child(icon(glyph(mark), side * 0.56).color(white))
        .child(el().absolute(0.0, 0.0).size(w * 0.22, side * 0.90).radius(r)
            .linear_gradient(90f32.to_radians(), [
                (0.0, shade.alpha(0.16)), (0.30, white.alpha(0.25)), (0.67, shade.alpha(0.13)),
                (0.78, white.alpha(0.30)), (1.0, white.alpha(0.0)),
            ]));
    el()
        .test_id(format!("book-tile/{}/{}", color.id(), mark.id()))
        .size(w, side).radius(r).fill(base).a11y_hidden()
        .shadow(side * 0.055, side * 0.12, shade.alpha(0.18))
        .child(el().absolute(w * 0.07, side * 0.82).size(w * 0.93, side * 0.14)
            .radius(side * 0.04).gradient(shade.alpha(0.13), white).fill(white))
        .child(el().absolute(w * 0.24, side * 0.87).size(w * 0.10, side * 0.17).fill(base))
        .child(front)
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
        let off = super::edits::locked();
        let mut s = row()
            .key(format!("{key}/{}", c.id()))
            .size(30.0, 30.0)
            .radius(15.0)
            .center()
            .role("radio")
            .label(c.name())
            .checked(on)
            .focusable(!off)
            .disabled(off)
            .child(dot);
        if !off {
            s = s.on_press(move |s: &mut S, _: &mut Tx| pick(s, c));
        }
        if on {
            s = s.border(2.0, ink);
        }
        k.disabled_dim(k.focus_ring(s, 2.0, 1.0), off)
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
            row().size(24.0, 24.0).radius(k.radius.sm).fill(Color { a: ink.a * 0.14, ..ink }).center().child(icon(glyph(i), 16.0).color(ink))
        };
        let pick = pick.clone();
        let off = super::edits::locked();
        let mut s = row()
            .key(format!("{key}/{}", i.id()))
            .size(30.0, 30.0)
            .radius(k.radius.md)
            .center()
            .role("radio")
            .label(i.name())
            .checked(on)
            .focusable(!off)
            .disabled(off)
            .child(tile);
        if !off {
            s = s.on_press(move |s: &mut S, _: &mut Tx| pick(s, i));
        }
        if on {
            s = s.border(2.0, ink);
        }
        k.disabled_dim(k.focus_ring(s, 2.0, 1.0), off)
    });
    row().key(key.to_owned()).role("radiogroup").label("Icon").gap(4.0).items_center().children(choices)
}
