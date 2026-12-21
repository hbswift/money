//! A book saved by a newer Money (TODO item 13's format guard), as the app shows it.
//!
//! - **Newer, readable** (its format level is above this build's, `Data::is_newer`): it opens
//!   to look at. A line under the toolbar, above every screen, says so and offers "Export a
//!   copy…" of the file as it is; no change can be made ([`App::edit`] changes nothing) and
//!   nothing is written, by a save or by quitting.
//! - **Newer, unreadable** (a higher file version, or something new this build can't read):
//!   a page of its own in place of its screens says to open it in a newer Money, with the
//!   same copy. The file is never set aside for being newer.
//!
//! The copy is the file's own bytes ([`Job::ExportRaw`]), never this build's reading of it:
//! writing that would drop exactly what the guard keeps.
//!
//! Keys: `books/newer` (the line) with `books/newer/export`; `books/unreadable` (the page)
//! with `books/unreadable/export`.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::Busy;
use crate::app::App;
use crate::model::{BookColor, BookIcon, Data};
use crate::store::Job;
use crate::ui::book::book_tile;
use crate::ui::{Screen, TopBar, icons, theme};

/// The book on screen was saved by a newer Money in a form this build can't read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub name: String,
    pub color: BookColor,
    pub icon: BookIcon,
}

/// The line over a newer book's screens.
pub const READ_ONLY: &str = "This book was saved by a newer Money. You can look at it, but you can\u{2019}t make changes.";
/// The page in place of a newer book this build can't read.
pub const UNREADABLE: &str = "Open this book in a newer Money to see all its data.";

impl App {
    /// A failed folder lock also prevents managing files and maintaining backups.
    pub fn folder_read_only(&self) -> bool {
        self.books.no_folder || self.store.as_ref().is_some_and(|store| !store.owns_folder)
    }

    /// A newer book may still be renamed or copied if the folder is ours.
    pub fn read_only(&self) -> bool {
        self.folder_read_only() || self.data.is_newer() || self.books.newer.is_some()
    }

    /// Shows `name` as a newer book this build can't read: nothing of it is in memory.
    pub fn show_newer(&mut self, name: String, color: BookColor, icon: BookIcon) {
        let mut empty = Data::default();
        empty.settings.color = color;
        empty.settings.icon = icon;
        self.open_book(name.clone(), empty);
        self.books.newer = Some(Newer { name, color, icon });
    }

    /// "Export a copy…" of a newer book: the system's Save dialog, then the file's own bytes
    /// copied there.
    pub fn export_raw(&mut self, tx: &mut Tx) {
        let book = self.book_name().to_owned();
        let epoch = self.books.epoch;
        let suggested = super::folder::file_name(&book);
        super::chooser::save_money_file(tx, &suggested, move |s: &mut App, picked: Option<std::path::PathBuf>| {
            let Some(dest) = picked else { return };
            if s.books.epoch != epoch || s.book.is_none() || s.books_busy() {
                s.books.exported = Some(Err("The open book changed while the Save dialog was up, so no copy was made. Export again.".into()));
                return;
            }
            if !s.send_job(Job::ExportRaw { book: book.clone(), dest }, Busy::Exporting) {
                s.books.exported = Some(Err("Changes aren't being saved in this session, so there's no file to copy.".into()));
            }
        });
    }
}

fn export_button(k: &Kit, key: &str) -> El {
    Button::new("Export a copy\u{2026}")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut App, tx: &mut Tx| s.export_raw(tx))
        .build(k)
        .key(key.to_owned())
}

fn exported(s: &App, k: &Kit) -> Option<El> {
    match &s.books.exported {
        Some(Ok(dest)) => Some(text(format!("Exported a copy to {}.", super::new_book::shorten_home(dest))).font(k.ty.small).color(k.c.text_muted).wrap().role("status")),
        Some(Err(e)) => Some(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert")),
        None => None,
    }
}

/// The full-width line directly under the toolbar while a newer book is open.
pub fn banner(s: &App, k: &Kit) -> Option<El> {
    if s.folder_read_only() || !s.data.is_newer() || s.books.newer.is_some() || s.book.is_none() {
        return None;
    }
    let overdue = s.data.overdue_schedule_count(s.today);
    let message = if overdue == 0 {
        READ_ONLY.to_owned()
    } else if overdue == 1 {
        format!("{READ_ONLY} 1 payment hasn\u{2019}t been recorded. Open this book in a newer Money.")
    } else {
        format!("{READ_ONLY} {overdue} payments haven\u{2019}t been recorded. Open this book in a newer Money.")
    };
    let line = row()
        .key("books/newer")
        .w_full()
        .gap(9.0)
        .px(13.0)
        .py(11.0)
        .items_center()
        .radius(10.0)
        .fill(k.c.warning.bg)
        .border(1.0, k.c.warning.border)
        .role("alert")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(message).font(k.ty.ui).color(k.c.text_base).wrap())
                .children(exported(s, k)),
        )
        .child(export_button(k, "books/newer/export"));
    let width = theme::PAGE_MAX_W - 2.0 * theme::PAGE_PAD;
    Some(col().w_full().items_center().px(theme::PAGE_PAD).pt(4.0).pb(10.0).child(line.max_w(width)))
}

/// In place of a newer book's screens when this build can't read it.
pub fn screen(s: &App, k: &Kit, n: &Newer) -> Screen {
    let head = row()
        .gap(12.0)
        .items_center()
        .child(book_tile(k, n.color, n.icon, 40.0))
        .child(text(n.name.clone()).font(theme::WELCOME_TITLE).color(k.c.text_base).role("heading").single_line().truncate());
    let panel = col()
        .key("books/unreadable")
        .w_full()
        .max_w(420.0)
        .gap(16.0)
        .child(head)
        .child(text(UNREADABLE).font(k.ty.ui).color(k.c.text_base).wrap().role("status"))
        .child(text("Money hasn\u{2019}t changed its file. A copy keeps everything in it.").font(k.ty.ui).color(k.c.text_muted).wrap())
        .children((!s.folder_read_only()).then(|| row().child(export_button(k, "books/unreadable/export"))))
        .children(exported(s, k));
    let body = col().w_full().h_full().items_center().px(theme::PAGE_PAD).pt(56.0).child(panel);
    TopBar::new(n.name.clone()).subtitle("Saved by a newer Money").over(body)
}
