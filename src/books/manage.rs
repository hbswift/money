//! Rename and delete, from the switcher's Manage books (Settings) or the migration note.
//!
//! Keys: `books/rename` (field `books/rename/name`, buttons `books/rename/submit`,
//! `books/rename/cancel`); `books/delete` (buttons `books/delete/confirm`,
//! `books/delete/cancel`; Cancel is the default button).

use std::time::SystemTime;

use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::Busy;
use super::folder::file_name;
use super::new_book::{code, file_line};
use crate::app::App;
use crate::model::{BookSummary, Date};
use crate::ui::book::book_tile;
use crate::ui::{ConfirmDialog, FormDialog, LabeledInput, icons};

/// The local calendar date of a file time.
pub fn date_of(t: SystemTime) -> Date {
    let local: chrono::DateTime<chrono::Local> = t.into();
    let d = local.date_naive();
    Date::new(chrono::Datelike::year(&d), chrono::Datelike::month(&d), chrono::Datelike::day(&d)).unwrap_or_else(Date::today)
}

/// "Today, 9:41 AM" when `t` is on `today`, else "Nov 15, 2026".
pub fn when(t: SystemTime, today: Date) -> String {
    if date_of(t) == today {
        let local: chrono::DateTime<chrono::Local> = t.into();
        format!("Today, {}", local.format("%-I:%M %p"))
    } else {
        date_of(t).short()
    }
}

pub fn rename_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(r) = &s.books.rename else { return };
    let busy = matches!(s.books.busy, Some(Busy::Renaming { .. }));
    let typed = r.name.value();
    let to = if typed.is_empty() { r.book.as_str() } else { typed };
    let files = row()
        .gap(8.0)
        .items_center()
        .pl(24.0)
        .flex_wrap()
        .child(code(k, &file_name(&r.book)))
        .child(text("\u{2192}").font(k.ty.small).color(k.c.text_muted))
        .child(code(k, &file_name(to)));
    let note = col().w_full().gap(8.0).child(file_line(k, "Its file is renamed to match. Nothing inside the book changes.", "", "")).child(files);
    FormDialog::new("books/rename", format!("Rename \u{201c}{}\u{201d}", r.book))
        .open(true)
        .width(440.0)
        .field(LabeledInput::new(&r.name, "Name").key("books/rename/name").build(k, |s: &mut App| {
            &mut s.books.rename.get_or_insert_with(|| super::RenameBook::new("")).name
        }))
        .field(note)
        .submit_enabled(!busy)
        .submit(if busy { "Renaming…" } else { "Rename" }, |s: &mut App, _: &mut Tx| s.submit_rename_book())
        .on_cancel(|s: &mut App, _: &mut Tx| {
            if !matches!(s.books.busy, Some(Busy::Renaming { .. })) {
                s.books.rename = None;
            }
        })
        .build(k, layer);
}

/// What a book holds, for the delete dialog: from memory when it's open, else as listed.
fn summary_of(s: &App, name: &str) -> Option<BookSummary> {
    if s.book.as_deref() == Some(name) {
        return (!s.is_locked() && s.books.newer.is_none()).then(|| BookSummary::of(&s.data));
    }
    s.books.list.iter().find(|b| b.name == name).and_then(|b| b.summary.clone().ok())
}

pub fn delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(name) = &s.books.delete else { return };
    let busy = matches!(s.books.busy, Some(Busy::Trashing(_)));
    let file = file_name(name);
    let everything = match summary_of(s, name) {
        Some(sum) => format!("Everything in {name}: {}", sum.counts()),
        None => format!("Everything in {name}"),
    };
    // A locked book can't say whether it has any.
    let folder = format!("{name} Receipts");
    let receipts = match summary_of(s, name).map(|sum| sum.receipts) {
        Some(0) => None,
        Some(1) => Some(inline(k, "Its receipt, in the folder ", &folder, ", which moves there too")),
        Some(n) => Some(inline(k, &format!("Its {n} receipts, in the folder "), &folder, ", which moves there too")),
        None => Some(inline(k, "Any receipts it has, in the folder ", &folder, ", which moves there too")),
    };
    let put_back = if receipts.is_some() { format!("You can put {file} and {folder} back from the Trash.") } else { format!("You can put {file} back from the Trash.") };
    let goes = block(
        k,
        "books/delete/goes",
        true,
        "Goes",
        [text(everything).font(k.ty.ui).color(k.c.text_base).wrap(), inline(k, "Its file, ", &file, ", which moves to the Trash")].into_iter().chain(receipts).map(|l| bullet(k, l)).collect(),
    );
    let others: Vec<String> = s.books.list.iter().map(|b| b.name.clone()).filter(|n| n != name).collect();
    let stays_lines = if others.is_empty() {
        vec![bullet(k, text("No other books. Money starts again with its welcome screen.").font(k.ty.ui).color(k.c.text_base).wrap())]
    } else {
        let tiles = row().items_center().flex_wrap().children(others.iter().enumerate().flat_map(|(i, n)| {
            // The open book's marks are the ones on screen (its listing may be a save behind).
            let listed = s.books.list.iter().find(|b| &b.name == n);
            let (color, mark) = if s.book.as_deref() == Some(n.as_str()) {
                (s.book_color(), s.book_icon())
            } else {
                (listed.and_then(|b| b.color()).unwrap_or_default(), listed.map(|b| b.icon()).unwrap_or_default())
            };
            let sep = match (i, others.len()) {
                (0, _) => None,
                (i, n) if i + 1 == n => Some(" and "),
                _ => Some(", "),
            };
            sep.map(|w| text(w).font(k.ty.ui).color(k.c.text_base))
                .into_iter()
                .chain([book_tile(k, color, mark, 16.0).mr(4.0), text(n.clone()).font(k.ty.ui_medium).color(k.c.text_base)])
        }));
        let with = tiles.child(text(", with everything in them").font(k.ty.ui).color(k.c.text_base));
        let files: Vec<String> = others.iter().map(|n| file_name(n)).collect();
        let mut file_row = row().items_center().flex_wrap().child(text(if others.len() == 1 { "Its file, " } else { "Their files, " }).font(k.ty.ui).color(k.c.text_base));
        for (i, f) in files.iter().enumerate() {
            if i > 0 {
                file_row = file_row.child(text(if i + 1 == files.len() { " and " } else { ", " }).font(k.ty.ui).color(k.c.text_base));
            }
            file_row = file_row.child(code(k, f));
        }
        vec![bullet(k, with), bullet(k, file_row)]
    };
    let mut stays_lines = stays_lines;
    stays_lines.extend(backup_lines(s, k, name));
    let stays = block(k, "books/delete/stays", false, "Stays", stays_lines);
    let mut after = if s.book.as_deref() == Some(name.as_str()) {
        match s.next_book_after(name) {
            Some(next) => format!("Money will open {next}. "),
            None => "Money will return to the welcome screen. ".to_owned(),
        }
    } else {
        String::new()
    };
    after.push_str(&put_back);
    if s.backups.state.live(name).is_some_and(|h| !h.copies.is_empty()) {
        after.push_str(" You can also restore a backup as a new book.");
    }
    let body = col()
        .w_full()
        .gap(12.0)
        .child(goes)
        .child(stays)
        .child(text(after).font(k.ty.small).color(k.c.text_muted).wrap().mt(4.0));
    ConfirmDialog::new("books/delete", format!("Delete the book \u{201c}{name}\u{201d}?"), "")
        .open(true)
        .width(465.0)
        .body(body)
        .cancel_is_default()
        .confirm_enabled(!busy)
        .confirm(if busy { "Moving to the Trash…".to_owned() } else { format!("Move {name} to Trash") }, |s: &mut App, _: &mut Tx| {
            s.confirm_delete_book()
        })
        .on_cancel(|s: &mut App, _: &mut Tx| {
            if !matches!(s.books.busy, Some(Busy::Trashing(_))) {
                s.books.delete = None;
            }
        })
        .build(k, layer);
}

/// What stays of the book's backups (`crate::backups`): its copies on this Mac, for 60
/// days, and those in the extra folder, for good.
fn backup_lines(s: &App, k: &Kit, name: &str) -> Vec<El> {
    let line = |t: String| bullet(k, text(t).font(k.ty.ui).color(k.c.text_base).wrap());
    let until = s.today.add_days(crate::model::retention::DELETED_DAYS).short();
    let count = s.backups.state.live(name).map_or(0, |h| h.copies.len());
    let mut lines = vec![line(match count {
        0 if s.backups.state.status != crate::backups::state::Status::Ready => "Money hasn’t confirmed whether there are backups on this Mac.".to_owned(),
        0 => format!("There are no backups of {name} on this Mac."),
        1 => format!("The backup of {name} on this Mac stays for 60 days, until {until}."),
        n => format!("The {n} backups of {name} on this Mac stay for 60 days, until {until}."),
    })];
    if let Some(f) = &s.backups.state.folder {
        lines.push(line(format!("Any copies in {} stay there until you remove them.", crate::backups::state::destination_name(&f.path))));
    }
    lines
}

fn inline(k: &Kit, before: &str, file: &str, after: &str) -> El {
    row()
        .flex_wrap()
        .items_center()
        .child(text(before.to_owned()).font(k.ty.ui).color(k.c.text_base))
        .child(code(k, file))
        .child(text(after.to_owned()).font(k.ty.ui).color(k.c.text_base))
}

fn bullet(k: &Kit, content: El) -> El {
    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(text("\u{2022}").font(k.ty.ui).color(k.c.text_base))
        .child(content.grow(1.0).shrink().min_w(0.0))
}

fn block(k: &Kit, key: &str, goes: bool, title: &str, lines: Vec<El>) -> El {
    let (fill, ink, glyph) = if goes {
        (k.c.danger.bg, k.c.danger.fg, &icons::TRASH)
    } else {
        (k.c.hover, k.c.success.fg, &icons::OK_CIRCLE)
    };
    let mut b = col()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(12.0)
        .radius(k.radius.md)
        .fill(fill)
        .child(row().gap(8.0).items_center().child(icon(glyph, 16.0).color(ink)).child(text(title.to_owned()).font(k.ty.ui_medium).color(ink)))
        .children(lines);
    if !goes {
        b = b.border(1.0, k.c.border_weak);
    }
    b
}
