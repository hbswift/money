//! First launch, nothing yet: what a book is, a name for the first one (Home suggested), a
//! colour, an icon, an optional password (as in New book: typed twice, and with one the
//! book's file is encrypted from the start), and the way in for someone arriving with a file
//! from another Mac. The screen scrolls when the window is too short for it.
//!
//! Keys: `first/name`, `first/color/{id}`, `first/icon/{id}`, `first/password`, `first/again`,
//! `first/password-warning`, `first/create`, `first/import`.

use rune::{Align, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, FieldMetrics, Kit};

use super::new_book::{labelled, optional_password};
use crate::app::App;
use crate::ui::{LabeledInput, book, icons, theme};

/// The smaller layout fits both actions at the minimum window size.
/// Confirmation and validation can grow the form, so it scrolls separately.
pub fn view(s: &App, k: &Kit, width: f32, room: f32) -> El {
    let first = &s.books.first;
    let small = room < 685.0 || width < 1000.0;
    let side = (width * 0.455).min(730.0);
    let size = (room * 0.50).min(side * 0.72).clamp(182.0, 405.0);
    let intro = col().w(side).h_full().items_center().justify_center().pt(32.0)
        .fill(k.c.bg_deep)
        .child(super::journal::illustration(k, first.color, first.icon, size))
        .child(text("Welcome to Money").font(theme::PAGE_TITLE).color(k.c.text_base).role("heading").mt(24.0))
        .child(text("Each book keeps a separate set of finances in one file on your Mac.")
            .font(k.ty.ui).color(k.c.text_muted).align(Align::Center).wrap().w(280.0).mt(8.0));

    let mut form = k.clone();
    form.ty.ui_medium = theme::CARD_LABEL;
    form.c.bg_base = theme::card_fill(k);
    form.metrics.field = Some(FieldMetrics {
        height: if small { 32.0 } else { 40.0 }, radius: k.radius.md, padding_x: 12.0,
        ..k.metrics.field.unwrap_or_else(|| FieldMetrics::kit(k))
    });
    let name = LabeledInput::new(&first.name, "Book name").key("first/name")
        .build(&form, |s: &mut App| &mut s.books.first.name);
    let colours = book::color_choice(k, "first/color", first.color, |s: &mut App, c| s.books.first.color = c).gap(24.0);
    let marks = book::icon_choice(k, "first/icon", first.icon, first.color, |s: &mut App, i| s.books.first.icon = i).gap(24.0);
    let fields = [name.gap(8.0), labelled(&form, "Colour", colours), labelled(&form, "Icon", marks)];
    let password = optional_password(&form, "first", false, &first.password, &first.again,
        |s: &mut App| &mut s.books.first.password, |s: &mut App| &mut s.books.first.again);
    let creating = matches!(s.books.busy, Some(super::Busy::Creating(_)));
    let create = Button::new(if creating { "Creating…" } else { "Create book" })
        .variant(ButtonVariant::Contrast)
        .disabled(creating)
        .on_press(|s: &mut App, _: &mut Tx| s.create_first_book())
        .build(&form).w_full().h(if small { 32.0 } else { 40.0 })
        .default_button().key("first/create");
    form.c.text_base = k.c.text_accent;
    form.c.icon_base = k.c.text_accent;
    let import = Button::new("Import a Money file")
        .variant(ButtonVariant::Ghost)
        .icon(&icons::IMPORT)
        .disabled(creating)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_import(tx))
        .build(&form).key("first/import");
    let expanded = !first.password.is_empty() || !first.again.is_empty();
    let content = col().key("first").w_full().max_w(400.0).gap(if small || expanded { 16.0 } else { 24.0 })
        .child(text("Create your first book").font(theme::WELCOME_TITLE).color(k.c.text_base).role("heading"))
        .children(fields)
        .child(password)
        .child(create)
        .child(recovery(s, &form, import, small));
    let page = k.scroll_bar(col().key("first/page").grow(1.0).w(0.0).h_full().min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(col().w_full().min_h(room.max(0.0)).px(32.0).py(24.0).items_center().justify_center().child(content)));
    row().w_full().h_full().window_drag().child(intro).child(page)
}

/// Import a Money file, and with deleted books' backups still on this Mac, Restore a
/// backup… beside it (a divider between) and until when they are there (window 10).
fn recovery(s: &App, form: &Kit, import: El, small: bool) -> El {
    let deleted: Vec<&crate::backups::state::History> = s.backups.state.deleted().collect();
    if deleted.is_empty() {
        return row().w_full().justify_center().child(import);
    }
    let restore = Button::new("Restore a backup")
        .variant(ButtonVariant::Ghost)
        .icon(&icons::FOLDER)
        .on_press(|s: &mut App, _: &mut Tx| s.backups.recovery = true)
        .build(form)
        .key("first/restore");
    let until = match deleted.as_slice() {
        [one] => one.deadline().map(|d| format!("{}\u{2019}s backups are available until {}.", one.name, d.short())).unwrap_or_default(),
        many => format!("Backups of {} deleted books are available.", many.len()),
    };
    let divider = rune::el().w(1.0).h(16.0).fill(form.c.border_base).a11y_hidden();
    col()
        .w_full()
        .items_center()
        .gap(4.0)
        .child(row().w_full().justify_center().items_center().gap(if small { 4.0 } else { 12.0 }).flex_wrap().child(import).child(divider).child(restore))
        .child(text(until).font(form.ty.small).color(form.c.text_muted).align(Align::Center).wrap().key("first/backups-until"))
}
