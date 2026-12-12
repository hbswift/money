//! First launch, nothing yet: what a book is, a name for the first one (Home suggested), a
//! colour, an icon, and the way in for someone arriving with a file from another Mac.
//!
//! Keys: `first/name`, `first/color/{id}`, `first/icon/{id}`, `first/create`, `first/import`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use super::new_book::labelled;
use crate::app::App;
use crate::ui::book::{book_tile, color_choice, icon_choice};
use crate::ui::{LabeledInput, icons};

pub fn view(s: &App, k: &Kit, _layer: &mut Vec<El>) -> El {
    let first = &s.books.first;
    let intro = col()
        .w(480.0)
        .child(
            text(
                "What you own and owe, what you spend, and where it's heading. Money keeps each person's or \
                 household's finances in a book: one file on this Mac. Start with one; add more whenever you like.",
            )
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .wrap()
            .align(rune::Align::Center)
            .w_full(),
        );
    let name = LabeledInput::new(&first.name, "Name your first book").key("first/name").build(k, |s: &mut App| &mut s.books.first.name);
    let colours = labelled(k, "Colour", color_choice(k, "first/color", first.color, |s: &mut App, c| s.books.first.color = c));
    let marks = labelled(k, "Icon", icon_choice(k, "first/icon", first.icon, first.color, |s: &mut App, i| s.books.first.icon = i));
    let import = Button::new("Import a Money file…")
        .variant(ButtonVariant::Neutral)
        .icon(&icons::IMPORT)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_import(tx))
        .build(k)
        .key("first/import");
    let create = Button::new("Create book")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut App, _: &mut Tx| s.create_first_book())
        .build(k)
        .default_button()
        .key("first/create");
    let form = col().w(312.0).gap(16.0).child(name).child(colours).child(marks);
    col()
        .key("first")
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .gap(16.0)
        .px(24.0)
        .window_drag()
        .child(book_tile(k, first.color, first.icon, 52.0))
        .child(text("Welcome to Money").font(crate::ui::theme::WELCOME_TITLE).color(k.c.text_base).role("heading"))
        .child(intro)
        .child(form.mt(8.0))
        .child(row().gap(8.0).mt(10.0).child(import).child(create))
        .child(text("No sign-in, no bank connections. Nothing leaves this Mac.").font(k.ty.small).color(k.c.text_faint).mt(12.0))
}
