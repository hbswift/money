//! Importing a Money file: the system's Open dialog, then one preview with one button.
//!
//! The file is read as soon as it is chosen, and nothing is asked about the book: it takes
//! its name from the file's name (numbered on, "Home 2", when a book already has it; brought
//! as near as can be when the file's name can't be a book's) and its colour and icon from
//! inside the file. The preview shows the book's tile, the name it will get and what the
//! file holds; an encrypted file asks for its password first (its colour and icon are
//! readable before that, its contents are not). The source file is never changed.
//!
//! Keys: `books/import` (submit `books/import/submit`, cancel `books/import/cancel`), the
//! chosen file `books/import/file` with `books/import/choose`, the book's tile and name
//! `books/import/book` (`books/import/name`), the summary or the problem
//! `books/import/preview`, an encrypted file's password `books/import/file-password`.

use std::path::PathBuf;

use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::crypt::Secret;
use super::folder::{Preview, ReadError, file_name, import_name};
use super::new_book::{file_line, shorten_home, size_words};
use super::{Busy, ImportBook};
use crate::app::App;
use crate::model::book::{name_from_file, plural};
use crate::store::Job;
use crate::ui::book::book_tile;
use crate::ui::{FormDialog, PasswordInput, buttons, icons, theme};

impl App {
    /// File › Import a Money File…, the switcher's and the first-launch screen's command:
    /// the system's Open dialog. The file chosen is read at once.
    pub fn open_import(&mut self, tx: &mut Tx) {
        if self.folder_read_only() { return; }
        self.books.switcher_open = false;
        self.choose_import_file(tx);
    }

    /// Asks for a file to import (the system's Open dialog).
    pub fn choose_import_file(&mut self, tx: &mut Tx) {
        // Asked for from a lock screen (the switcher is there), the import goes ahead as from
        // anywhere: it shows nothing of the locked book.
        let was_locked = self.is_locked();
        super::chooser::open_money_file(tx, move |s: &mut App, picked: Option<PathBuf>| {
            // A file picked after the book locked meanwhile (the Open dialog was up when its
            // time ran out) opens nothing: no preview appears over a lock screen unasked.
            if let Some(path) = picked.filter(|_| was_locked || !s.is_locked()) {
                s.inspect_import(path);
            }
        });
    }

    /// Opens the preview on a file just chosen and has it read (on the store's thread),
    /// creating nothing. A file chosen again starts again: nothing typed for an earlier
    /// reading of it is kept (the file at that path may be another by now).
    pub fn inspect_import(&mut self, source: PathBuf) {
        let name = import_name(&source, &self.taken_names());
        self.read_for_import(ImportBook::new(source, name));
    }

    /// The preview's Unlock: the same file, read again with the password typed for it. The
    /// question stays on screen until the answer comes.
    fn unlock_import(&mut self) {
        let Some(before) = self.books.import.take() else { return };
        let name = import_name(&before.source, &self.taken_names());
        let mut form = ImportBook::new(before.source, name);
        form.file_password = before.file_password;
        form.preview = before.preview.filter(|p| matches!(p, Err(ReadError::Locked { .. })));
        // A backup being restored stays one: its own words, its changed-since check, its notice.
        form.backup = before.backup;
        self.read_for_import(form);
    }

    fn read_for_import(&mut self, mut form: ImportBook) {
        let password = (!form.file_password.is_empty()).then(|| Secret::new(form.file_password.text()));
        form.opened_with = password.clone();
        match &self.store {
            Some(store) => {
                store.run(Job::Inspect { source: form.source.clone(), password });
                // Reading a file is nothing to wait for if something weightier is under way.
                if self.books.busy.is_none() {
                    self.books.busy = Some(Busy::Inspecting);
                }
            }
            None => form.preview = Some(Err(ReadError::Io("changes aren't being saved in this session, so there is nowhere to import it to".into()))),
        }
        self.books.import = Some(form);
    }

    /// The store has read the file offered for import.
    pub fn import_inspected(&mut self, source: PathBuf, result: Result<Preview, ReadError>) {
        // An answer about a file that isn't the one in the preview (it was cancelled and
        // another chosen) is late: the one being read is still being read.
        let ours = self.books.import.as_ref().is_none_or(|f| f.source == source);
        if ours && self.books.busy == Some(Busy::Inspecting) {
            self.books.busy = None;
        }
        let names = self.taken_names();
        let Some(f) = self.books.import.as_mut().filter(|f| f.source == source) else { return };
        // Worked out again: a book may have been made or renamed while the file was read.
        f.name = import_name(&f.source, &names);
        // A wrong password for an encrypted file is said under its field.
        if let Err(ReadError::Locked { wrong: true, .. }) = &result {
            f.file_password.error = Some("That isn't this file's password.".into());
        }
        // The password is asked for: its field has the focus, though the preview was already
        // up (saying the file was being read) when the field came into it.
        if matches!(&result, Err(ReadError::Locked { .. })) {
            f.file_password.edit.focused = true;
        }
        // Only a password that opened an encrypted file goes on to the import: a file that
        // turned out readable has none, whatever was typed for it.
        if !matches!(&result, Ok(p) if p.encrypted) {
            f.opened_with = None;
        }
        if matches!(&result, Ok(p) if !p.encrypted) {
            f.file_password = Default::default();
        }
        f.preview = Some(result);
        // A backup read again because it changed keeps saying so until it is imported.
        if f.error.as_deref() != Some(crate::backups::restore::CHANGED) {
            f.error = None;
        }
    }

    /// The preview's button: reads an encrypted file with the password typed, or imports the
    /// file that was read. The dialog stays open until the book is made.
    pub fn submit_import(&mut self) {
        if self.books_busy() {
            return;
        }
        let names = self.taken_names();
        let Some(f) = &mut self.books.import else { return };
        if f.file_locked() {
            if f.file_password.is_empty() {
                f.file_password.error = Some("Enter the file's password.".into());
                return;
            }
            self.unlock_import();
            return;
        }
        if !f.importable() {
            return;
        }
        f.name = import_name(&f.source, &names);
        // The password its preview was opened with, not what the field holds now.
        let password = f.opened_with.clone();
        // A backup is imported only as its preview showed it (the store looks again).
        let seen = match &f.preview {
            Some(Ok(p)) => Some(crate::backups::restore::Seen { size: p.size, modified: p.modified }),
            _ => None,
        };
        let expect = seen.filter(|_| f.backup.is_some());
        let job = Job::Import { name: f.name.clone(), source: f.source.clone(), password, expect };
        let busy = Busy::Creating(f.name.clone());
        if !self.send_job(job, busy)
            && let Some(f) = &mut self.books.import
        {
            f.error = Some("Changes aren't being saved in this session, so the file can't be imported.".into());
        }
    }

    /// Closes the preview, unless the import is under way.
    pub fn cancel_import(&mut self) {
        if !matches!(self.books.busy, Some(Busy::Creating(_))) {
            self.books.import = None;
            if self.books.busy == Some(Busy::Inspecting) {
                self.books.busy = None;
            }
            // A backup's preview opened from the first-launch screen's list goes back to it.
            if std::mem::take(&mut self.backups.recovery_back) {
                self.backups.recovery = true;
            }
        }
    }
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.books.import else { return };
    // A backup from the history: the same preview, in a backup's words (windows 11 and 12).
    if let Some(origin) = &f.backup {
        return crate::backups::restore::dialog(s, k, layer, f, origin);
    }
    let importing = matches!(s.books.busy, Some(Busy::Creating(_)));
    let reading = s.books.busy == Some(Busy::Inspecting);
    let location = f.source.parent().map(|p| shorten_home(&p.display().to_string())).unwrap_or_default();
    let mut d = FormDialog::new("books/import", "Import a Money file").open(true).width(480.0)
        .privacy(matches!(f.preview, Some(Ok(_))).then(|| crate::ui::privacy::dialog_notice(s, k, "books/import")).flatten())
        .field(chosen_file(k, f, importing || reading, location));
    match &f.preview {
        None => d = d.field(text("Reading the file\u{2026}").font(k.ty.ui).color(k.c.text_muted).role("status")),
        Some(Ok(p)) => {
            let from = f.source.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            let left = match from {
                Some(dir) => format!(" and leaves the file in {dir} as it is."),
                None => " and leaves the original as it is.".to_owned(),
            };
            d = d.field(book(s, k, f)).field(summary(s, k, p)).field(file_line(k, "Money copies it to ", &file_name(&f.name), &left));
        }
        // An encrypted file: its password is asked for before anything in it is shown.
        Some(Err(ReadError::Locked { .. })) => d = d.field(book(s, k, f)).field(file_password(k, f)),
        Some(Err(e)) => d = d.field(problem(k, f, e)),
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

/// Import identifies a file by its folder and Restore by its backup date.
pub(crate) fn chosen_file(k: &Kit, f: &ImportBook, busy: bool, mut detail: String) -> El {
    let choose = buttons::section_action("Choose another")
        .disabled(busy)
        .on_press(|s: &mut App, tx: &mut Tx| s.choose_import_file(tx))
        .build(k)
        .key("books/import/choose");
    if let Some(Ok(p)) = &f.preview {
        detail = format!("{detail} \u{b7} {}", size_words(p.size));
    }
    row()
        .key("books/import/file")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(8.0)
        .items_center()
        .radius(k.radius.md)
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

/// The book the file will become: its tile in the file's own colour and icon, the name it
/// gets, and why that name when it isn't simply the file's.
pub(crate) fn book(s: &App, k: &Kit, f: &ImportBook) -> El {
    let (color, mark) = f.marks().unwrap_or_default();
    let stem = f.source.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let own = name_from_file(&stem);
    let mut why = Vec::new();
    if own != stem.trim() {
        why.push("The file's name can't be a book's name, so it is called this.".to_owned());
    }
    if f.name != own {
        let taken = s.taken_names().into_iter().find(|n| n.to_lowercase() == own.to_lowercase()).unwrap_or(own);
        why.push(if f.backup.is_some() {
            format!("There\u{2019}s already a book called {taken}.")
        } else {
            format!("There is already a book called \u{201c}{taken}\u{201d}, so this one is numbered.")
        });
    }
    let mut words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(4.0)
        .child(text("Will be imported as").font(k.ty.small).color(k.c.text_muted))
        .child(text(f.name.clone()).font(theme::SECTION_TITLE).color(k.c.text_base).single_line().truncate().key("books/import/name"));
    if !why.is_empty() {
        words = words.child(text(why.join(" ")).font(k.ty.small).color(k.c.text_muted).wrap());
    }
    row().key("books/import/book").w_full().gap(12.0).items_center().child(book_tile(k, color, mark, 40.0)).child(words)
}

/// What the file holds: the summary the app makes of any book.
fn summary(s: &App, k: &Kit, p: &Preview) -> El {
    let sum = &p.summary;
    let saved = p.modified.map(|t| format!(", last saved {}", super::manage::date_of(t).short())).unwrap_or_default();
    let mut parts = vec![plural(sum.accounts, "account")];
    let snaps = plural(sum.snapshots, "snapshot");
    parts.push(match (sum.first_snapshot, sum.last_snapshot) {
        (Some(a), Some(b)) if a != b => format!("{snaps}, {} to {}", a.month_year(), b.month_year()),
        _ => snaps,
    });
    parts.push(plural(sum.bills, "bill"));
    parts.extend(p.receipt_words());
    parts.push(format!("net worth {}", sum.net_worth.format_whole(s.money_fmt_for(&sum.symbol))));
    let kind = if p.encrypted { "An encrypted Money file" } else { "A Money file" };
    if p.encrypted {
        parts.push("it keeps its password".to_owned());
    }
    preview(k, true, format!("{kind}{saved}"), Some(parts.join(" \u{b7} ")))
}

/// Why the file can't be imported.
fn problem(k: &Kit, f: &ImportBook, e: &ReadError) -> El {
    let file = f.file();
    let detail = match e {
        ReadError::NotMoney => format!("{file} opened, but it holds none of what Money saves: no version, accounts or bills."),
        ReadError::Damaged(_) => format!("{file} is damaged or cut short, so Money can't tell what's in it."),
        ReadError::Newer(_) => "Update Money to open it.".to_owned(),
        ReadError::Io(why) => format!("{file} couldn't be opened ({why})."),
        ReadError::Locked { .. } => format!("{file} is encrypted."),
    };
    preview(k, false, e.to_string(), Some(format!("{detail} No book was created and your other books are untouched.")))
}

pub(crate) fn preview(k: &Kit, good: bool, heading: String, lines: Option<String>) -> El {
    let role = if good { &k.c.success } else { &k.c.danger };
    row()
        .key("books/import/preview")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(8.0)
        .items_start()
        .radius(k.radius.md)
        .fill(role.bg)
        .border(1.0, role.border)
        .role(if good { "status" } else { "alert" })
        .child(row().h(k.ty.ui.line_height).items_center().child(icon(if good { &icons::OK_CIRCLE } else { &icons::X_CIRCLE }, 16.0).color(role.fg)))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(heading).font(k.ty.ui_medium).color(k.c.text_base).wrap())
                .children(lines.map(|line| text(line).font(k.ty.small).color(k.c.text_muted).wrap())),
        )
}

/// The password of an encrypted file chosen for import. Return (the dialog's button) reads
/// the file with it.
fn file_password(k: &Kit, f: &ImportBook) -> El {
    PasswordInput::new(&f.file_password, "The file's password")
        .help("This file is an encrypted book. Its password is needed to read it; the book you import keeps that password.")
        .key("books/import/file-password")
        .autofocus()
        // A late event after the preview closed lands in a draft nobody reads, rather than
        // opening the preview again.
        .build(k, |s: &mut App| match &mut s.books.import {
            Some(f) => &mut f.file_password,
            None => &mut s.books.scratch,
        })
}
