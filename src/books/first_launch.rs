//! First launch, nothing yet: what a book is, a name for the first one (Home suggested), a
//! colour, an icon, an optional password (as in New book: typed twice, and with one the
//! book's file is encrypted from the start), and the way in for someone arriving with a file
//! from another Mac. The screen scrolls when the window is too short for it.
//!
//! Keys: `first/name`, `first/color/{id}`, `first/icon/{id}`, `first/password`, `first/again`,
//! `first/password-warning`, `first/create`, `first/import`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use super::new_book::{labelled, optional_password};
use crate::app::App;
use crate::ui::book::{book_tile, color_choice, icon_choice};
use crate::ui::{LabeledInput, icons};

/// `room`: the height there is for the screen (the window's, less any notice above it).
pub fn view(s: &App, k: &Kit, _layer: &mut Vec<El>, room: f32) -> El {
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
    // With a password the key takes a moment to make: the button says so, and both wait.
    let creating = matches!(s.books.busy, Some(super::Busy::Creating(_)));
    let import = Button::new("Import a Money file…")
        .variant(ButtonVariant::Neutral)
        .icon(&icons::IMPORT)
        .disabled(creating)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_import(tx))
        .build(k)
        .key("first/import");
    let create = Button::new(if creating { "Creating\u{2026}" } else { "Create book" })
        .variant(ButtonVariant::Contrast)
        .disabled(creating)
        .on_press(|s: &mut App, _: &mut Tx| s.create_first_book())
        .build(k)
        .default_button()
        .key("first/create");
    let password = optional_password(k, "first", false, &first.password, &first.again, |s: &mut App| &mut s.books.first.password, |s: &mut App| &mut s.books.first.again);
    let form = col().w(312.0).gap(12.0).child(name).child(colours).child(marks).child(password);
    // Sized so that, with no password typed, all of it fits the smallest window.
    let content = col()
        .key("first")
        .w_full()
        .items_center()
        .gap(12.0)
        .px(24.0)
        .py(16.0)
        .child(book_tile(k, first.color, first.icon, 44.0))
        .child(text("Welcome to Money").font(crate::ui::theme::WELCOME_TITLE).color(k.c.text_base).role("heading"))
        .child(intro)
        .child(form.mt(4.0))
        .child(row().gap(8.0).mt(6.0).child(import).child(create))
        .child(text("No sign-in, no bank connections. Nothing leaves this Mac unless you turn on price refresh.").font(k.ty.small).color(k.c.text_faint).mt(4.0));
    // Centred while there is room; with a password being typed in a short window it is
    // taller than the window, and scrolls.
    k.scroll_bar(
        col()
            .key("first/page")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .window_drag()
            .child(col().w_full().min_h(room.max(0.0)).justify_center().child(content)),
    )
}
