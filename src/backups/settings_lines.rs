//! The two lines in Settings that lead to the Backups page: This Mac's (window 01) and This
//! book's (window 07).

use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

use super::page::{folder_status, when_words};
use super::state::{Failure, Status, destination_name};
use crate::app::App;
use crate::ui::buttons;

/// Settings › This Mac › Backups (window 01).
pub fn mac_line(s: &App, k: &Kit) -> El {
    let st = &s.backups.state;
    let any = st.books.iter().any(|h| !h.copies.is_empty());
    let (first, second) = match &st.folder {
        Some(f) if f.failure == Some(Failure::Unavailable) => (format!("{} is unavailable", destination_name(&f.path)), folder_status(s)),
        Some(f) => (format!("On this Mac and in {}", destination_name(&f.path)), folder_status(s)),
        None if s.backups.checking => ("On this Mac".to_owned(), Some("Checking folder\u{2026}".to_owned())),
        None => ("On this Mac".to_owned(), (!any && st.status == Status::Ready).then(|| "No backups".to_owned())),
    };
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(text(first).font(k.ty.ui_medium).color(k.c.text_base).wrap())
        .children(second.map(|t| text(t).font(k.ty.small).color(k.c.text_muted).wrap()));
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(words)
        .child(buttons::link(k, "settings/backups/manage", "Manage backups".into(), |s: &mut App, tx: &mut Tx| s.open_backups(false, tx)))
}

/// Settings › This book › Backups (window 07).
pub fn book_line(s: &App, k: &Kit) -> El {
    let latest = st_latest(s);
    let words = match latest {
        Some(at) => format!("Most recent copy {}", when_words(at, s.today)),
        None => match s.backups.state.status {
            Status::Ready => "No backups",
            Status::Loading => "Reading backups…",
            Status::Failed(_) => "Backup history unavailable",
        }.to_owned(),
    };
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
        .children(s.backups.said.clone().map(|t| text(t).font(k.ty.small).color(k.c.text_muted).role("status").key("settings/book-backups/said")))
        .child(buttons::link(k, "settings/book-backups/view", "View backups".into(), |s: &mut App, tx: &mut Tx| s.open_backups(true, tx)))
}

fn st_latest(s: &App) -> Option<chrono::NaiveDateTime> {
    s.backups.state.live(s.book_name()).and_then(|h| h.copies.first()).map(|c| c.at)
}
