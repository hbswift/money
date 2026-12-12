//! The one-time note on the Overview after updating: the old data file is now the first book.
//! Closing it dismisses it for good (`view_prefs` keeps it only until then).
//!
//! Keys: `books/note`, its buttons `books/note/rename`, `books/note/new`,
//! `books/note/dismiss`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use crate::app::App;
use crate::ui::book::book_tile;
use crate::ui::card;

pub fn view(s: &App, k: &Kit) -> Option<El> {
    let name = s.books.note.as_deref().filter(|n| s.book.as_deref() == Some(*n))?;
    let rename_target = name.to_owned();
    let rename = Button::new("Rename…")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut App, _: &mut Tx| s.open_rename_book(&rename_target))
        .build(k)
        .key("books/note/rename");
    let new = Button::new("New book…")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut App, _: &mut Tx| s.open_new_book())
        .build(k)
        .key("books/note/new");
    let close = IconButton::new(k.glyph.close)
        .variant(IconButtonVariant::GhostMuted)
        .label("Dismiss")
        .on_press(|s: &mut App, _: &mut Tx| s.dismiss_book_note())
        .build(k)
        .key("books/note/dismiss");
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(text(format!("Your money is now a book called \u{201c}{name}\u{201d}")).font(k.ty.ui_medium).color(k.c.text_base).wrap())
        .child(
            text("Everything you had is here, unchanged. Books keep other people's finances apart from yours, each in its own file.")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        );
    Some(
        card(k)
            .key("books/note")
            .role("status")
            .child(
                row()
                    .w_full()
                    .gap(14.0)
                    .px(16.0)
                    .py(12.0)
                    .items_center()
                    .child(book_tile(k, s.book_color(), s.book_icon(), 22.0))
                    .child(words)
                    .child(row().gap(8.0).items_center().child(rename).child(new))
                    .child(close),
            ),
    )
}
