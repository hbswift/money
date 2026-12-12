//! The New book dialog: a name, a colour, an icon, and what to start from (an empty book, or a
//! Money file read and summarised before anything is created).
//!
//! Keys: `books/new` (submit `books/new/submit`, cancel `books/new/cancel`), the name field
//! `books/new/name`, the colours `books/new/color/{id}`, the icons `books/new/icon/{id}`, the
//! start-with switch `books/new/start`, the file chooser button `books/new/choose`, the
//! summary `books/new/preview`.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, SegmentedControl};

use super::folder::{Preview, ReadError, file_name};
use super::{Busy, NewBook};
use crate::app::App;
use crate::model::book::plural;
use crate::ui::book::{color_choice, icon_choice};
use crate::ui::{FormDialog, LabeledInput, PasswordInput, icons, theme};

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.books.new_book else { return };
    let name = f.name.value();
    let shown = if name.is_empty() { "The new book" } else { name };
    let busy = matches!(s.books.busy, Some(Busy::Creating(_)));
    let mut d = FormDialog::new("books/new", "New book").open(true).width(456.0);
    if !f.from_file {
        d = d.description("A book is a separate set of accounts, bills and projections: one person or household, one file.");
    }
    d = d
        .field(LabeledInput::new(&f.name, "Name").key("books/new/name").build(k, |s: &mut App| {
            &mut s.books.new_book.get_or_insert_with(|| NewBook::new("", Default::default())).name
        }))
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
        .field(labelled(k, "Start with", start_with(k, f.from_file)));
    if f.from_file {
        d = d.field(chosen_file(s, k, f));
        match &f.preview {
            // An encrypted file: its password is asked for before anything about it is shown.
            Some(Err(ReadError::Locked { .. })) => d = d.field(file_password(k, f)),
            Some(p) => d = d.field(preview(s, k, f, p)),
            None => {}
        }
        if f.importable() {
            let from = f.source.as_ref().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            let left = match from {
                Some(dir) => format!(". The file in {dir} is left as it is."),
                None => ". The original is left as it is.".to_owned(),
            };
            d = d.field(file_line(k, "Money copies it to ", &file_name(shown), &left));
        }
    } else {
        d = d.field(
            text(format!("{shown} starts with the standard categories and the three scenarios. Nothing is copied from your other books."))
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        );
        d = d.field(file_line(k, "Will be kept in its own file, ", &file_name(shown), ", beside your other books."));
        d = d.field(new_password(k, f));
    }
    let label = if busy {
        "Creating…"
    } else if f.from_file {
        "Import book"
    } else {
        "Create book"
    };
    d.error(f.error.clone())
        .submit_enabled(!busy && (!f.from_file || f.importable()))
        .submit(label, |s: &mut App, _: &mut Tx| s.submit_new_book())
        .on_cancel(|s: &mut App, _: &mut Tx| {
            if !matches!(s.books.busy, Some(Busy::Creating(_))) {
                s.books.new_book = None;
            }
        })
        .build(k, layer);
}

/// An optional password for a new empty book, typed twice.
fn new_password(k: &Kit, f: &NewBook) -> El {
    fn form(s: &mut App) -> &mut NewBook {
        s.books.new_book.get_or_insert_with(|| NewBook::new("", Default::default()))
    }
    let password = PasswordInput::new(&f.password, "Password")
        .new_password()
        .placeholder("Optional")
        .help("With a password the book's file is encrypted. Without one it is a plain file.")
        .key("books/new/password")
        .build(k, |s: &mut App| &mut form(s).password);
    let mut c = col().w_full().gap(14.0).child(password);
    if !f.password.is_empty() || !f.again.is_empty() {
        c = c
            .child(PasswordInput::new(&f.again, "The same again").new_password().key("books/new/again").build(k, |s: &mut App| &mut form(s).again))
            .child(text(super::lock::NO_RECOVERY).font(k.ty.ui).color(k.c.warning.fg).wrap().key("books/new/password-warning"));
    }
    c
}

/// The password of an encrypted file chosen for import, and the button that reads it.
fn file_password(k: &Kit, f: &NewBook) -> El {
    let field = PasswordInput::new(&f.file_password, "The file's password")
        .help("This file is an encrypted book. Its password is needed to read it; the book you import keeps that password.")
        .key("books/new/file-password")
        .build(k, |s: &mut App| &mut s.books.new_book.get_or_insert_with(|| NewBook::new("", Default::default())).file_password);
    let read = Button::new("Read the file")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut App, _: &mut Tx| s.read_locked_import())
        .build(k)
        .key("books/new/read-file");
    col().w_full().gap(10.0).child(field).child(row().child(read))
}

/// A field's label over its control.
pub fn labelled(k: &Kit, label: &str, control: El) -> El {
    col().w_full().gap(8.0).child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base)).child(control)
}

fn start_with(k: &Kit, from_file: bool) -> El {
    SegmentedControl::new(&["An empty book", "A Money file"], Some(usize::from(from_file)))
        .label("Start with")
        .width(None)
        .on_pick(|s: &mut App, i: usize, tx: &mut Tx| {
            let Some(f) = &mut s.books.new_book else { return };
            f.from_file = i == 1;
            if f.from_file && f.source.is_none() {
                s.choose_import_file(tx);
            }
        })
        .build(k)
        .key("books/new/start")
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

fn chosen_file(s: &App, k: &Kit, f: &NewBook) -> El {
    let choose = |label: &str| {
        Button::new(label)
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut App, tx: &mut Tx| s.choose_import_file(tx))
            .build(k)
            .key("books/new/choose")
    };
    let Some(path) = &f.source else {
        return row()
            .w_full()
            .gap(10.0)
            .items_center()
            .child(text("No file chosen yet.").font(k.ty.ui).color(k.c.text_muted).grow(1.0))
            .child(choose("Choose…"));
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut detail = path.parent().map(|p| shorten_home(&p.display().to_string())).unwrap_or_default();
    if let Some(Ok(p)) = &f.preview {
        detail = format!("{detail} \u{b7} {}", size_words(p.size));
    }
    let _ = s;
    row()
        .key("books/new/file")
        .w_full()
        .gap(10.0)
        .px(12.0)
        .py(10.0)
        .items_center()
        .radius(k.radius.md)
        .fill(k.c.hover)
        .border(1.0, k.c.border_weak)
        .child(icon(&icons::FILE, 16.0).color(k.c.icon_muted))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(name).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(detail).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
        )
        .child(choose(if f.preview.is_some() { "Choose another…" } else { "Choose…" }))
}

fn preview(s: &App, k: &Kit, f: &NewBook, p: &Result<Preview, ReadError>) -> El {
    let file = f.source.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (good, heading, lines) = match p {
        Ok(p) => {
            let sum = &p.summary;
            let saved = p.modified.map(|t| format!(", last saved {}", super::manage::date_of(t).short())).unwrap_or_default();
            let mut parts = vec![plural(sum.accounts, "account")];
            let snaps = plural(sum.snapshots, "snapshot");
            parts.push(match (sum.first_snapshot, sum.last_snapshot) {
                (Some(a), Some(b)) if a != b => format!("{snaps}, {} to {}", a.month_year(), b.month_year()),
                _ => snaps,
            });
            parts.push(plural(sum.bills, "bill"));
            parts.push(format!("net worth {}", sum.net_worth.format_whole(&sum.symbol)));
            let kind = if p.encrypted { "An encrypted Money file" } else { "A Money file" };
            if p.encrypted {
                parts.push("it keeps its password".to_owned());
            }
            (true, format!("{kind}{saved}"), parts.join(" \u{b7} "))
        }
        Err(e) => {
            let detail = match e {
                ReadError::NotMoney => format!("{file} opened, but it holds none of what Money saves: no version, accounts or bills."),
                ReadError::Damaged(_) => format!("{file} is damaged or cut short, so Money can't tell what's in it."),
                ReadError::Newer(_) => "Update Money to open it.".to_owned(),
                ReadError::Io(why) => format!("{file} couldn't be opened ({why})."),
                ReadError::Locked { .. } => format!("{file} is encrypted."),
            };
            (false, e.to_string(), format!("{detail} No book was created and your other books are untouched."))
        }
    };
    let role = if good { &k.c.success } else { &k.c.danger };
    let _ = s;
    row()
        .key("books/new/preview")
        .w_full()
        .gap(10.0)
        .px(12.0)
        .py(10.0)
        .items_start()
        .radius(k.radius.md)
        .fill(role.bg)
        .role(if good { "status" } else { "alert" })
        .child(icon(if good { &icons::OK_CIRCLE } else { &icons::X_CIRCLE }, 16.0).color(role.fg).mt(1.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(heading).font(k.ty.ui_medium).color(k.c.text_base).wrap())
                .child(text(lines).font(k.ty.small).color(k.c.text_muted).wrap()),
        )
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
