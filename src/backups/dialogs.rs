//! The backups' dialogs: the folder just chosen, reviewed before anything is written there
//! (window 04); stopping (06); the readable copies left after a password is set (07); and the
//! deleted books' backups, from the first-launch screen (10's Restore a backup).
//!
//! Keys: `backups/review` (`backups/review/choose`, `…/submit`, `…/cancel`);
//! `backups/stop-dialog` (`…/confirm`, `…/cancel`); `backups/readable` (`…/confirm` removes,
//! `…/cancel` keeps, `backups/readable/reveal-{n}`); `backups/recovery` (`…/cancel` closes).

use std::path::Path;

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::page::{Fit, book_menu, shown, table, warning};
use super::state::destination_name;
use crate::app::App;
use crate::ui::book::book_tile;
use crate::ui::{ConfirmDialog, FormDialog, buttons, icons, theme};

/// Mounts whichever backups dialog is open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    review(s, k, layer);
    stop(s, k, layer);
    readable(s, k, layer);
    recovery(s, k, layer);
}

fn protection(k: &Kit, glyph: &'static rune::Icon, title: &str, words: &str) -> El {
    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(row().h(k.ty.ui.line_height).items_center().child(icon(glyph, 16.0).color(k.c.icon_muted)))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base))
                .child(text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap()),
        )
}

/// An info note: a 16-point "i", then the words.
fn info_note(k: &Kit, key: &str, words: &str) -> El {
    crate::ui::Banner::Info.row(k, true)
        .key(key.to_owned())
        .items_start()
        .child(row().h(k.ty.ui.line_height).items_center().child(icon(&icons::INFO, 16.0).color(k.c.icon_muted)).a11y_hidden())
        .child(text(words.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
}

/// "Copy backups to this folder?" (window 04).
fn review(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(r) = &s.backups.review else { return };
    let name = r.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| r.path.display().to_string());
    let parent = r.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let choose = buttons::section_action("Choose another")
        .on_press(|s: &mut App, tx: &mut Tx| s.choose_backup_folder(tx))
        .build(k)
        .key("backups/review/choose");
    let well = row()
        .key("backups/review/folder")
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .items_center()
        .radius(k.radius.md)
        .fill(theme::tint(k))
        .child(icon(&icons::FOLDER, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(name).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(parent).font(k.ty.mono).color(k.c.text_muted).single_line().truncate()),
        )
        .child(choose);
    let kinds = col()
        .w_full()
        .child(protection(k, &icons::FILE, "Without a password", "Anyone with access to the folder can read these backups.").pb(12.0))
        .child(protection(k, &icons::LOCK, "With a password", "Each backup stays encrypted with the password the book had that day.").pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak));
    let cloud = info_note(k, "backups/review/cloud", "Money only writes files. If you choose a Google Drive or iCloud Drive folder, its software may upload them.");
    let checking = r.checking.then(|| text("Checking folder\u{2026}").font(k.ty.small).color(k.c.text_muted).role("status"));
    FormDialog::new("backups/review", "Copy backups to this folder?")
        .open(true)
        .width(496.0)
        .description("Save an extra copy of each new backup for every book on this Mac. Older backups stay where they are.")
        .field(col().w_full().gap(16.0).child(well).child(kinds).child(cloud).children(checking))
        .error(r.problem.map(|p| p.words()))
        .submit_enabled(!r.checking && r.problem.is_none())
        .submit("Start copying", |s: &mut App, _: &mut Tx| s.start_copying())
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_review())
        .build(k, layer);
}

fn path_well(k: &Kit, path: &Path) -> El {
    row()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .items_center()
        .radius(k.radius.md)
        .fill(theme::tint(k))
        .child(icon(&icons::FOLDER, 16.0).color(k.c.icon_muted))
        .child(text(path.display().to_string()).font(k.ty.mono).color(k.c.text_base).selectable(true).wrap().grow(1.0).shrink().min_w(0.0))
}

/// "Stop copying backups to …?" (window 06).
fn stop(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = s.backups.state.folder.as_ref().filter(|_| s.backups.stopping) else { return };
    let name = destination_name(&f.path);
    let body = col()
        .w_full()
        .gap(16.0)
        .child(path_well(k, &f.path))
        .child(text(format!("The history on this Mac stays on. Money will leave the files already in {name} where they are.")).font(k.ty.ui).color(k.c.text_base).wrap());
    ConfirmDialog::new("backups/stop-dialog", format!("Stop copying backups to {name}?"), "")
        .open(true)
        .width(454.0)
        .body(body)
        .confirm("Stop copying", |s: &mut App, _: &mut Tx| s.stop_copying())
        .on_cancel(|s: &mut App, _: &mut Tx| s.backups.stopping = false)
        .build(k, layer);
}

/// `4 readable backups`, `4 readable backups and 6 receipts`, `1 readable receipt`.
pub fn readable_words(copies: usize, receipts: usize) -> String {
    use crate::model::book::plural;
    match (copies, receipts) {
        (c, 0) => plural(c, "readable backup"),
        (0, r) => plural(r, "readable receipt"),
        (c, r) => format!("{} and {}", plural(c, "readable backup"), plural(r, "receipt")),
    }
}

/// "Remove {n} readable backups?" (window 07), after a password was set.
fn readable(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(r) = &s.backups.readable else { return };
    let Some(n) = r.count else {
        let title = if r.busy { "Checking earlier backups…" } else { "Money couldn’t check earlier backups" };
        let message = format!("{} now has a password. Earlier backups on this Mac may still be readable. Check access to the Backups folder and try again. Copies saved elsewhere stay as they are.", r.book);
        ConfirmDialog::new("backups/readable", title, message)
            .open(true)
            .width(488.0)
            .plain()
            .cancel_label("Keep backups")
            .confirm_enabled(!r.busy)
            .confirm("Check again", |s: &mut App, _: &mut Tx| s.check_or_remove_readable(false))
            .on_cancel(|s: &mut App, _: &mut Tx| s.keep_readable_backups())
            .build(k, layer);
        return;
    };
    let one = n + r.receipts == 1;
    let title = format!("Remove {}?", readable_words(n, r.receipts));
    let earlier = match (n, r.receipts) {
        (1, 0) => "the earlier backup".to_owned(),
        (0, 1) => "the earlier receipt".to_owned(),
        (n, 0) => format!("the {n} earlier backups"),
        (n, files) => format!("the {}", readable_words(n, files).replace("readable ", "earlier ")),
    };
    let action = match (n, r.receipts) {
        (n, 0) => format!("Remove {}", crate::model::book::plural(n, "backup")),
        (0, files) => format!("Remove {}", crate::model::book::plural(files, "receipt")),
        _ => "Remove them".to_owned(),
    };
    let these = match (one, r.receipts) {
        (true, 0) => "this backup".to_owned(),
        (true, _) => "this receipt".to_owned(),
        (false, 0) => format!("these {n} backups"),
        (false, _) => "them".to_owned(),
    };
    let undo = format!("Removing {these} from this Mac can\u{2019}t be undone.");
    let message = format!("{} now has a password. Anyone with access to this Mac can still read {earlier} in Money\u{2019}s history.", r.book);
    let mut body = col().w_full().gap(16.0);
    // The folders copies may have gone to: never touched from here.
    let used = &s.backups.state.used;
    {
        let mut lines = col().w_full().gap(8.0);
        // With no folder known, the handoff's fallback: copies saved elsewhere (an export, a
        // file copied in Finder) are out of Money's reach too.
        if used.is_empty() {
            lines = lines.child(text("Money can\u{2019}t remove copies you saved elsewhere.").font(k.ty.ui).color(k.c.text_base).wrap());
        }
        for u in used {
            let (path, there) = (&u.path, u.there);
            let name = destination_name(path);
            lines = lines.child(text(format!("Money won\u{2019}t remove files in {name}. You can review those copies in Finder.")).font(k.ty.ui).color(k.c.text_base).wrap());
            let mut link = k.clone();
            link.c.text_base = k.c.text_accent;
            link.c.icon_base = k.c.text_accent;
            let to = path.clone();
            let reveal = Button::new(if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" })
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .icon(&icons::FOLDER)
                .disabled(!there)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Err(e) = tx.reveal_path(&to) {
                        s.log.line("app", format!("{} couldn't be shown in Finder ({e})", to.display()));
                    }
                })
                .build(&link)
                .label(format!("Show {name} in Finder"))
                .key(format!("backups/readable/reveal-{}", path.display()));
            lines = lines.child(row().child(reveal));
            if !there {
                lines = lines.child(text(format!("Reconnect {name} to show this folder.")).font(k.ty.small).color(k.c.text_muted).wrap());
            }
        }
        body = body.child(
            crate::ui::Banner::Warning.row(k, true).key("backups/readable/elsewhere").items_start()
                .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
                .child(col().grow(1.0).shrink().min_w(0.0).gap(4.0).child(text("Other copies stay readable").font(k.ty.ui_medium).color(k.c.text_base)).child(lines)),
        );
    }
    body = body.child(text(undo).font(k.ty.small).color(k.c.text_muted).wrap());
    if r.failed > 0 {
        let words = format!("{} couldn\u{2019}t be removed.", readable_words(n, r.receipts));
        body = body.child(text(words).font(k.ty.ui).color(k.c.danger.fg).wrap().role("alert").key("backups/readable/failed"));
    }
    let badge = row()
        .gap(8.0)
        .items_center()
        .child(book_tile(k, s.book_color(), s.book_icon(), 20.0))
        .child(text(r.book.clone()).font(k.ty.ui).color(k.c.text_muted).single_line());
    let label = if r.busy { "Removing\u{2026}".to_owned() } else if r.failed > 0 { "Try again".to_owned() } else { action };
    ConfirmDialog::new("backups/readable", title, message)
        .open(true)
        .width(488.0)
        .apart()
        .badge(badge)
        .body(body)
        .cancel_label("Keep backups")
        .confirm_enabled(!r.busy)
        .confirm(label, |s: &mut App, _: &mut Tx| s.check_or_remove_readable(true))
        .on_cancel(|s: &mut App, _: &mut Tx| s.keep_readable_backups())
        .build(k, layer);
}

/// The deleted books' backups, from the first-launch screen: a book, its deadline, its
/// copies and Restore (nothing of Settings).
fn recovery(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.backups.recovery {
        return;
    }
    let (list, at) = shown(s);
    let width = 640.0;
    let metrics = k.metrics.dialog.unwrap_or_else(|| rune_kit::DialogMetrics::kit(k));
    let fit = Fit { compact: true, width: width - 2.0 * metrics.padding, rows: 4 };
    let mut body = col().w_full().gap(12.0);
    if let Some(i) = at {
        body = body.child(row().child(book_menu(s, k, layer, &list, i)));
        if let Some(h) = list.get(i).and_then(|p| p.history) {
            if let (Some(on), Some(until)) = (h.deleted, h.deadline()) {
                body = body.child(warning(k, "backups/recovery/deadline", format!("{} was deleted on {}", h.name, on.short()), format!("Money keeps these backups for 60 days, until {}.", until.short()), None, true));
            }
            body = body.child(table(k, fit, h));
        }
    }
    ConfirmDialog::new("backups/recovery", "Restore a backup", "")
        .open(true)
        .width(width)
        .close_only()
        .cancel_label("Close")
        .body(body)
        .on_cancel(|s: &mut App, _: &mut Tx| s.backups.recovery = false)
        .build(k, layer);
}
