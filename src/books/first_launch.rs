//! First launch, nothing yet: what a book is, a name for the first one (Home suggested), a
//! colour, an icon, an optional password (as in New book: typed twice, and with one the
//! book's file is encrypted from the start), and the way in for someone arriving with a file
//! from another Mac. The screen scrolls when the window is too short for it.
//!
//! Keys: `first/name`, `first/color/{id}`, `first/icon/{id}`, `first/password`, `first/again`,
//! `first/password-warning`, `first/create`, `first/import`.

use std::sync::OnceLock;

use rune::{Align, El, Pixels, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, FieldMetrics, Kit};

use super::new_book::{labelled, optional_password};
use crate::app::App;
use crate::model::{BookColor, BookIcon};
use crate::ui::{LabeledInput, book, icons, theme};

/// The same icon_128.png that packaging/icon/make_icon.py puts in Money.icns.
/// The heading already names the app, so the image is decorative.
fn app_icon(side: f32) -> El {
    static ICON: OnceLock<Pixels> = OnceLock::new();
    let pixels = ICON.get_or_init(|| {
        let (w, h, rgba) = rune::image::png_rgba_bytes(include_bytes!("../../assets/Money-128.png")).expect("embedded Money icon");
        Pixels::from_rgba(w, h, rgba)
    });
    el().size(side, side).pixels(pixels).a11y_hidden()
}

/// The smaller layout fits both actions at the minimum window size.
/// Confirmation and validation can grow the form, so it scrolls separately.
pub fn view(s: &App, k: &Kit, width: f32, room: f32) -> El {
    let first = &s.books.first;
    let small = room < 685.0 || width < 1000.0;
    let side = (width * 0.455).min(730.0);
    let size = (room * 0.50).min(side * 0.72).clamp(182.0, 405.0);
    let heading = if small { 30.0 } else { 42.0 };
    let title = theme::body(heading, 700.0, heading * 1.18).tracking(-0.018 * heading);
    let intro = col().w(side).h_full().items_center().justify_center().pt(34.0)
        .fill(theme::pair(k, "#d1e5ff", "#142035"))
        .radial_gradient([0.43, 0.46], [side * 0.85, room.max(1.0) * 0.74], [
            (0.0, theme::pair(k, "#ffffff", "#345782")),
            (0.5, theme::pair(k, "#ebf3ff", "#1b3454")),
            (1.0, theme::pair(k, "#cbdffd", "#121e30")),
        ])
        .child(super::journal::illustration(k, first.color, first.icon, size))
        .child(row().items_center().gap(if small { 6.0 } else { 8.0 }).mt(if small { 16.0 } else { 29.0 })
            .child(app_icon(title.line_height))
            .child(text("Welcome to Money").font(title).color(k.c.text_base).role("heading")))
        .child(text("Each book keeps a separate set of finances in one file on your Mac.")
            .font(if small { theme::body(16.0, 430.0, 22.0) } else { theme::body(20.0, 430.0, 27.0) })
            .color(theme::pair(k, "#39465b", "#c1d2e9")).align(Align::Center).wrap()
            .w(if small { 285.0 } else { 355.0 }).mt(12.0));

    let mut form = k.clone();
    let label = if small { 15.0 } else { 18.5 };
    form.ty.ui_medium = theme::body(label, 545.0, label + 5.0);
    form.ty.ui_compact = theme::body(label + 1.0, 435.0, label + 6.0);
    form.ty.ui = theme::body(label - 2.0, 445.0, label + 2.0);
    form.c.bg_base = theme::card_fill(k);
    form.metrics.field = Some(FieldMetrics {
        height: if small { 35.0 } else { 41.0 }, radius: 9.0, padding_x: 14.0, focus_width: 2.0,
        ..FieldMetrics::kit(k)
    });
    let name = LabeledInput::new(&first.name, "Book name").key("first/name")
        .build(&form, |s: &mut App| &mut s.books.first.name);
    let colours = labelled(&form, "Colour", colors(k, first.color, small));
    let marks = labelled(&form, "Icon", marks(k, first.color, first.icon, small));
    let password = optional_password(&form, "first", false, &first.password, &first.again,
        |s: &mut App| &mut s.books.first.password, |s: &mut App| &mut s.books.first.again);
    let creating = matches!(s.books.busy, Some(super::Busy::Creating(_)));
    let create = Button::new(if creating { "Creating…" } else { "Create book" })
        .variant(ButtonVariant::Contrast)
        .disabled(creating)
        .on_press(|s: &mut App, _: &mut Tx| s.create_first_book())
        .build(&form).w_full().h(if small { 39.0 } else { 48.0 }).radius(12.0)
        .default_button().key("first/create");
    form.c.text_base = k.c.text_accent;
    let import = Button::new("Import a Money file…")
        .variant(ButtonVariant::Ghost)
        .leading_with(move |ink| icon(&icons::IMPORT, if small { 19.0 } else { 23.0 }).color(ink))
        .disabled(creating)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_import(tx))
        .build(&form).key("first/import");
    let expanded = !first.password.is_empty() || !first.again.is_empty();
    let content = col().key("first").w_full().max_w(516.0).gap(if small || expanded { 16.0 } else { 31.0 })
        .child(text("Create your first book").font(title).color(k.c.text_base).role("heading"))
        .child(name.gap(if small { 8.0 } else { 14.0 }))
        .child(colours.gap(if small { 8.0 } else { 12.0 }))
        .child(marks.gap(if small { 8.0 } else { 13.0 })).child(password)
        .child(create.mt(if small { 2.0 } else { 9.0 }))
        .child(recovery(s, &form, import, small));
    let page = k.scroll_bar(col().key("first/page").grow(1.0).w(0.0).h_full().min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(col().w_full().min_h(room.max(0.0)).px(32.0).pt(if small || expanded { 24.0 } else { 55.0 }).pb(24.0).items_center().justify_center().child(content)));
    row().w_full().h_full().window_drag().child(intro).child(page)
}

/// Import a Money file…, and with deleted books' backups still on this Mac, Restore a
/// backup… beside it (a divider between) and until when they are there (window 10).
fn recovery(s: &App, form: &Kit, import: El, small: bool) -> El {
    let deleted: Vec<&crate::backups::state::History> = s.backups.state.deleted().collect();
    if deleted.is_empty() {
        return row().w_full().justify_center().child(import);
    }
    let restore = Button::new("Restore a backup\u{2026}")
        .variant(ButtonVariant::Ghost)
        .leading_with(move |ink| icon(&icons::FOLDER, if small { 18.0 } else { 21.0 }).color(ink))
        .on_press(|s: &mut App, _: &mut Tx| s.backups.recovery = true)
        .build(form)
        .key("first/restore");
    let until = match deleted.as_slice() {
        [one] => one.deadline().map(|d| format!("{}\u{2019}s backups are available until {}.", one.name, d.short())).unwrap_or_default(),
        many => format!("Backups of {} deleted books are available.", many.len()),
    };
    let line = theme::body(if small { 12.6 } else { 13.6 }, 450.0, 20.0);
    let divider = rune::el().w(1.0).h(18.0).fill(form.c.border_base).a11y_hidden();
    col()
        .w_full()
        .items_center()
        .gap(3.0)
        .child(row().w_full().justify_center().items_center().gap(if small { 4.0 } else { 12.0 }).flex_wrap().child(import).child(divider).child(restore))
        .child(text(until).font(line).color(form.c.text_muted).align(Align::Center).wrap().key("first/backups-until"))
}

/// Generous targets also let the preview grow on large screens without
/// changing the compact controls used inside New Book and Settings.
fn colors(k: &Kit, chosen: BookColor, small: bool) -> El {
    let size = if small { 40.0 } else { 53.0 };
    let swatches = BookColor::ALL.into_iter().map(|color| {
        let selected = color == chosen;
        let (top, base) = theme::cover(color);
        // Keep the deepest end of the cover gradient distinct from the slate page.
        let base = if k.dark { base.mix(theme::book_ink(k, color), 0.2) } else { base };
        let mut dot = row().size(size - 8.0, size - 8.0).radius(size * 0.5)
            .gradient(top.mix(base, 0.6), base).center().a11y_hidden();
        if selected {
            let ink = if k.dark && color == BookColor::Amber { k.c.bg_deep } else { k.c.white };
            dot = dot.child(icon(&icons::CHECK, size * 0.55).color(ink));
        }
        let mut choice = row().key(format!("first/color/{}", color.id()))
            .size(size, size).radius(size * 0.5).center()
            .role("radio").label(color.name()).checked(selected).focusable(true)
            .on_press(move |s: &mut App, _: &mut Tx| s.books.first.color = color).child(dot);
        if selected { choice = choice.border(2.0, theme::book_ink(k, color)); }
        k.focus_ring(choice, 2.0, 2.0)
    });
    row().key("first/color").label("Colour").role("radiogroup").gap(7.0).children(swatches)
}

fn marks(k: &Kit, color: BookColor, chosen: BookIcon, small: bool) -> El {
    let (w, h, gap) = if small { (46.0, 40.0, 9.0) } else { (58.0, 51.0, 15.0) };
    let (top, base) = theme::cover(color);
    let items = BookIcon::ALL.into_iter().map(|mark| {
        let selected = chosen == mark;
        let mut choice = row().key(format!("first/icon/{}", mark.id()))
            .size(w, h).radius(11.0).center()
            .role("radio").label(mark.name()).checked(selected).focusable(true)
            .on_press(move |s: &mut App, _: &mut Tx| s.books.first.icon = mark)
            .child(icon(book::glyph(mark), h * 0.62).color(if selected { k.c.white } else { k.c.icon_base }));
        choice = if selected {
            choice.test_id(format!("book-tile/{}/{}", color.id(), mark.id())).gradient(top.mix(base, 0.5), base)
        } else {
            k.interactive(choice.fill(theme::group(k)).border(1.0, k.c.border_weak))
        };
        k.focus_ring(choice, 2.0, 2.0)
    });
    row().key("first/icon").label("Icon").role("radiogroup").gap(gap).children(items)
}
