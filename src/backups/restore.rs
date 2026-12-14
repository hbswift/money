//! Restoring a backup (windows 11 and 12): the import preview on the copy chosen, in a
//! backup's words. Restoring is importing: the copy becomes a new book under the next free
//! name ("Home 2" while Home exists), keeps the password it had that day (asked for first,
//! even when the book itself is open with Touch ID), and nothing else changes: not the book,
//! not the copy.
//!
//! Keys: those of the import preview (`books/import…`); the password is
//! `books/import/file-password` there too.

use std::path::Path;
use std::time::SystemTime;

use chrono::NaiveDateTime;
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::state::{size_words, time_words};
use crate::app::App;
use crate::books::folder::{Preview, ReadError, file_name};
use crate::books::{Busy, ImportBook};
use crate::model::book::{name_from_file, plural};
use crate::model::Date;
use crate::ui::book::book_tile;
use crate::ui::{FormDialog, PasswordInput, icons, theme};

/// Which backup is being restored.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    /// The book it is a backup of.
    pub book: String,
    /// When it was made.
    pub at: NaiveDateTime,
}

/// The copy as its preview read it: an import goes ahead only if it is still so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// What the store answers when the copy has gone since the preview.
pub const GONE: &str = "This backup is no longer available. Choose another copy.";
/// What it answers when the copy changed since the preview (the preview is read again).
pub const CHANGED: &str = "This backup changed. Review it again before importing.";
/// An import that couldn't write the new book.
pub const FAILED: &str = "Money couldn\u{2019}t import this backup. Check free space and try again.";

/// Whether the copy at `source` is no longer what the preview read (on the store's thread):
/// the words to say, or `None` when it is as it was.
pub fn changed(source: &Path, seen: Seen) -> Option<&'static str> {
    match std::fs::metadata(source) {
        Err(_) => Some(GONE),
        Ok(m) if m.len() != seen.size || m.modified().ok() != seen.modified => Some(CHANGED),
        Ok(_) => None,
    }
}

impl App {
    /// A Restore… button: the import preview on that copy, read at once.
    pub fn restore_backup(&mut self, source: std::path::PathBuf, book: String, at: NaiveDateTime) {
        // From the first-launch screen's list: the list steps aside for the preview, and comes
        // back if the preview is cancelled.
        self.backups.recovery_back = std::mem::take(&mut self.backups.recovery);
        self.inspect_import(source);
        if let Some(f) = &mut self.books.import {
            f.backup = Some(Origin { book, at });
        }
    }

    /// The store couldn't import the backup: why, in a backup's words. A copy that changed is
    /// read again, and must be looked at again before it can be imported.
    pub(crate) fn backup_import_failed(&mut self, why: String) {
        let Some(f) = &mut self.books.import else { return };
        if why == CHANGED {
            let (source, origin) = (f.source.clone(), f.backup.clone());
            self.inspect_import(source);
            if let Some(f) = &mut self.books.import {
                f.backup = origin;
                f.error = Some(CHANGED.into());
            }
            return;
        }
        f.error = Some(if why == GONE { GONE.into() } else { FAILED.into() });
        if why == GONE {
            f.preview = Some(Err(ReadError::Io("gone".into())));
        }
    }
}

/// The copy chosen: its file, when it was made and how big, and the way to choose another.
fn chosen(k: &Kit, f: &ImportBook, o: &Origin, busy: bool) -> El {
    let choose = Button::new("Choose another\u{2026}")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .disabled(busy)
        .on_press(|s: &mut App, tx: &mut Tx| s.choose_import_file(tx))
        .build(k)
        .key("books/import/choose");
    let mut detail = format!("{} at {}", Date::from_naive(o.at.date()).short(), time_words(o.at));
    if let Some(Ok(p)) = &f.preview {
        detail = format!("{detail} \u{b7} {}", size_words(p.size));
    }
    row()
        .key("books/import/file")
        .w_full()
        .gap(10.0)
        .px(12.0)
        .py(11.0)
        .items_center()
        .radius(10.0)
        .fill(theme::tint(k))
        .child(icon(&icons::FILE, 16.0).color(k.c.icon_muted))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(f.file()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(detail).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
        )
        .child(choose)
}

/// The book the copy becomes: its tile, the name it gets, and why that name.
fn becomes(s: &App, k: &Kit, f: &ImportBook) -> El {
    let (color, mark) = f.marks().unwrap_or_default();
    let stem = f.source.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let own = name_from_file(&stem);
    let mut words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(text("Will be imported as").font(k.ty.small).color(k.c.text_muted))
        .child(text(f.name.clone()).font(theme::SECTION_TITLE).color(k.c.text_base).single_line().truncate().key("books/import/name"));
    if f.name != own {
        let taken = s.taken_names().into_iter().find(|n| n.to_lowercase() == own.to_lowercase()).unwrap_or(own);
        words = words.child(text(format!("There\u{2019}s already a book called {taken}.")).font(k.ty.small).color(k.c.text_muted).wrap());
    }
    row().key("books/import/book").w_full().gap(12.0).items_center().child(book_tile(k, color, mark, 40.0)).child(words)
}

/// What the copy holds: `12 accounts · 18 snapshots, Jun 2025 – Nov 2026 · 433 bills · net
/// worth $461,876` (the span and the net worth only with balances recorded).
pub fn summary_words(p: &Preview) -> String {
    let sum = &p.summary;
    let mut parts = vec![plural(sum.accounts, "account")];
    let snaps = plural(sum.snapshots, "snapshot");
    parts.push(match (sum.first_snapshot, sum.last_snapshot) {
        (Some(a), Some(b)) if a != b => format!("{snaps}, {} \u{2013} {}", a.month_year(), b.month_year()),
        (Some(a), Some(_)) => format!("{snaps}, {}", a.month_year()),
        _ => snaps,
    });
    parts.push(plural(sum.bills, "bill"));
    if sum.last_snapshot.is_some() {
        parts.push(format!("net worth {}", sum.net_worth.format_whole(&sum.symbol)));
    }
    parts.join(" \u{b7} ")
}

/// A sentence naming a file, the name in monospace, wrapping as one paragraph.
fn file_sentence(k: &Kit, before: &str, file: &str, after: &str) -> El {
    let words = format!("{before}{file}{after}");
    let span = rune::Span::new(before.len(), before.len() + file.len()).mono().color(k.c.text_base);
    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(icon(&icons::FILE, 14.0).color(k.c.icon_muted).mt(2.0))
        .child(rune::rich(words, vec![span]).font(k.ty.small).color(k.c.text_muted).grow(1.0).shrink().min_w(0.0))
}

fn note(k: &Kit, good: bool, heading: String, lines: Option<String>) -> El {
    let role = if good { &k.c.success } else { &k.c.danger };
    row()
        .key("books/import/preview")
        .w_full()
        .gap(9.0)
        .px(13.0)
        .py(11.0)
        .items_start()
        .radius(10.0)
        .fill(role.bg)
        .role(if good { "status" } else { "alert" })
        .child(icon(if good { &icons::OK_CIRCLE } else { &icons::X_CIRCLE }, 16.0).color(role.fg).mt(2.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(heading).font(k.ty.ui_medium).color(k.c.text_base).wrap())
                .children(lines.map(|l| text(l).font(k.ty.small).color(k.c.text_muted).wrap())),
        )
}

fn password(k: &Kit, f: &ImportBook, o: &Origin) -> El {
    let day = Date::from_naive(o.at.date()).short();
    PasswordInput::new(&f.file_password, "Backup password")
        .help(format!("Use the password {} had on {day}. The imported book keeps that password.", o.book))
        .key("books/import/file-password")
        .autofocus()
        .build(k, |s: &mut App| match &mut s.books.import {
            Some(f) => &mut f.file_password,
            None => &mut s.books.scratch,
        })
}

/// The preview of a backup being restored.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &ImportBook, o: &Origin) {
    let importing = matches!(s.books.busy, Some(Busy::Creating(_)));
    let reading = s.books.busy == Some(Busy::Inspecting);
    let day = Date::from_naive(o.at.date()).short();
    let mut d = FormDialog::new("books/import", "Import a Money file").open(true).width(475.0).field(chosen(k, f, o, importing || reading));
    match &f.preview {
        None => d = d.field(text("Reading backup\u{2026}").font(k.ty.ui).color(k.c.text_muted).role("status")),
        Some(Ok(p)) => {
            let kind = if p.encrypted { "Encrypted" } else { "Readable" };
            let new_file = file_name(&f.name);
            let after = if p.encrypted {
                format!(" with the same password. {} and this backup stay unchanged.", o.book)
            } else {
                format!(" without a password. {} and this backup stay unchanged.", o.book)
            };
            d = d
                .field(becomes(s, k, f))
                .field(note(k, true, format!("{kind} Money file \u{b7} {day}"), Some(summary_words(p))))
                .field(file_sentence(k, "Money creates ", &new_file, &after));
        }
        Some(Err(ReadError::Locked { .. })) => d = d.field(becomes(s, k, f)).field(password(k, f, o)),
        Some(Err(e)) => {
            let words = match e {
                ReadError::Io(_) => GONE,
                ReadError::Newer(_) => "This backup needs a newer version of Money. Update Money to import it.",
                _ => "Money couldn\u{2019}t read this backup. Try another copy.",
            };
            d = d.field(note(k, false, words.to_owned(), None));
        }
    }
    let label = match (importing, f.file_locked(), reading) {
        (true, ..) => "Importing\u{2026}",
        (false, true, true) => "Unlocking\u{2026}",
        (false, true, false) => "Unlock",
        _ => "Import",
    };
    d.error(f.error.clone())
        .submit_enabled(!importing && !reading && (f.importable() || f.file_locked()))
        .submit(label, |s: &mut App, _: &mut Tx| s.submit_import())
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_import())
        .build(k, layer);
}
