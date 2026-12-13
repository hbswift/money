//! The New book dialog: a name, a colour, an icon and an optional password for a new, empty
//! book. (A Money file comes in through "Import a Money file…": `import_dialog.rs`.) Also the
//! small pieces the other book screens share: a labelled control, the optional password
//! typed twice, a file's name on a chip.
//!
//! Keys: `books/new` (submit `books/new/submit`, cancel `books/new/cancel`), the name field
//! `books/new/name`, the colours `books/new/color/{id}`, the icons `books/new/icon/{id}`, the
//! password `books/new/password` and `books/new/again`.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::folder::file_name;
use super::{Busy, NewBook};
use crate::app::App;
use crate::ui::book::{color_choice, icon_choice};
use crate::ui::{FormDialog, LabeledInput, PasswordDraft, PasswordInput, icons, theme};

fn form(s: &mut App) -> &mut NewBook {
    s.books.new_book.get_or_insert_with(|| NewBook::new("", Default::default()))
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.books.new_book else { return };
    let name = f.name.value();
    let shown = if name.is_empty() { "The new book" } else { name };
    let busy = matches!(s.books.busy, Some(Busy::Creating(_)));
    FormDialog::new("books/new", "New book")
        .open(true)
        .width(456.0)
        .description("A book is a separate set of accounts, bills and projections: one person or household, one file.")
        .field(LabeledInput::new(&f.name, "Name").key("books/new/name").build(k, |s: &mut App| &mut form(s).name))
        .field(labelled(k, "Colour", color_choice(k, "books/new/color", f.color, |s: &mut App, c| {
            if let Some(f) = &mut s.books.new_book {
                f.color = c;
            }
        })))
        .field(labelled(k, "Icon", icon_choice(k, "books/new/icon", f.icon, f.color, |s: &mut App, i| {
            if let Some(f) = &mut s.books.new_book {
                f.icon = i;
            }
        })))
        .field(optional_password(k, "books/new", true, &f.password, &f.again, |s: &mut App| &mut form(s).password, |s: &mut App| &mut form(s).again))
        .field(file_line(k, "Starts empty, in its own file, ", &file_name(shown), ". Nothing is copied from your other books."))
        .error(f.error.clone())
        .submit_enabled(!busy)
        .submit(if busy { "Creating…" } else { "Create book" }, |s: &mut App, _: &mut Tx| s.submit_new_book())
        .on_cancel(|s: &mut App, _: &mut Tx| {
            if !matches!(s.books.busy, Some(Busy::Creating(_))) {
                s.books.new_book = None;
            }
        })
        .build(k, layer);
}

/// An optional password for a new book, typed twice: the second field and the "cannot be
/// recovered" statement appear once something is typed. Keys `{key}/password`,
/// `{key}/again`, `{key}/password-warning`. `roomy`: a line under the field says what a
/// password does (where there isn't the room, the field's placeholder does).
pub fn optional_password(
    k: &Kit,
    key: &str,
    roomy: bool,
    password: &PasswordDraft,
    again: &PasswordDraft,
    password_lens: impl for<'s> Fn(&'s mut App) -> &'s mut PasswordDraft + Clone + 'static,
    again_lens: impl for<'s> Fn(&'s mut App) -> &'s mut PasswordDraft + Clone + 'static,
) -> El {
    let mut first = PasswordInput::new(password, "Password").new_password().key(format!("{key}/password"));
    first = if roomy {
        first.placeholder("Optional").help("With a password the book's file is encrypted.")
    } else {
        first.lock_icon().placeholder("Encrypt this book")
    };
    let mut first = first.build(k, password_lens);
    if !roomy {
        first = first.gap(12.0).child(text("Optional").font(k.ty.ui).color(k.c.text_muted).pin(None, Some(0.0), Some(0.0), None));
    }
    let mut c = col().w_full().gap(14.0).child(first);
    if !password.is_empty() || !again.is_empty() {
        c = c
            .child(PasswordInput::new(again, "The same again").new_password().key(format!("{key}/again")).build(k, again_lens))
            .child(text(super::lock::NO_RECOVERY).font(k.ty.ui).color(k.c.warning.fg).wrap().key(format!("{key}/password-warning")));
    }
    c
}

/// A field's label over its control.
pub fn labelled(k: &Kit, label: &str, control: El) -> El {
    col().w_full().gap(8.0).child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base)).child(control)
}

/// `{before}<code>{file}</code>{after}` with a file glyph: where a book's file goes.
pub fn file_line(k: &Kit, before: &str, file: &str, after: &str) -> El {
    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(icon(&icons::FILE, 14.0).color(k.c.icon_muted).mt(2.0))
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .flex_wrap()
                .items_center()
                .child(text(before.to_owned()).font(k.ty.small).color(k.c.text_muted))
                .children((!file.is_empty()).then(|| code(k, file)))
                .child(text(after.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap()),
        )
}

/// A file name in monospace on a faint chip.
pub fn code(k: &Kit, s: &str) -> El {
    row().px(4.0).radius(4.0).fill(k.c.hover).child(text(s.to_owned()).font(rune::TextStyle { size: 12.0, ..theme::tabular(k.ty.mono) }).color(k.c.text_base))
}

/// `/Users/you/Downloads` → `~/Downloads`.
pub fn shorten_home(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// `148 KB`, `6 KB`, `1.2 MB`.
pub fn size_words(bytes: u64) -> String {
    if bytes < 1_000 {
        return format!("{bytes} bytes");
    }
    if bytes < 1_000_000 {
        return format!("{} KB", bytes.div_ceil(1_000));
    }
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}
