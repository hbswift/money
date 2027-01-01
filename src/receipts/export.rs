//! Export receipts: the files the Receipts tab shows and a CSV list of its bills, into a
//! folder the person chooses. The names and the list are `model::receipt_export`, the writing
//! is the store's.
//!
//! Keys: `receipts/export` with `…/submit`, `…/cancel`.

use std::path::{Path, PathBuf};

use rune::{El, FileDialogOptions, Tx, col, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::book::{name_from_file, plural};
use crate::model::receipt_export;
use crate::store::{Exported, Job};
use crate::ui::{FormDialog, icons};

/// The dialog while open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Export {
    pub writing: bool,
    pub error: Option<String>,
}

impl App {
    pub fn open_receipt_export(&mut self) {
        self.csv.done = None;
        self.receipts.export = Some(Export::default());
    }

    /// Choose folder: the system's dialog, then the files and the list.
    fn choose_export_folder(&mut self, tx: &mut Tx) {
        let mut options = FileDialogOptions::new().confirm_label("Export");
        options.title = "Choose a folder for the receipts".into();
        let epoch = self.books.epoch;
        tx.open_folder(options, move |s: &mut App, result, _: &mut Tx| {
            if s.books.epoch != epoch {
                return;
            }
            match result {
                Ok(Some(dest)) => s.export_receipts(dest),
                Ok(None) => {}
                Err(_) => s.export_failed("The folder dialog couldn\u{2019}t open. Try again.".into()),
            }
        });
    }

    pub fn export_receipts(&mut self, dest: PathBuf) {
        let rows = receipt_export::rows(&self.data, &self.receipt_list().all(&self.data));
        let book = self.book_name().to_owned();
        let list = format!("{} - Receipts", name_from_file(&book));
        let code = self.data.currency_code();
        let Some(store) = &self.store else {
            return self.export_failed("Changes aren\u{2019}t being saved in this session, so nothing can be exported.".into());
        };
        store.run(Job::ExportReceipts { book, dest, rows, list, code });
        self.receipts.export = Some(Export { writing: true, error: None });
    }

    fn export_failed(&mut self, why: String) {
        if let Some(e) = &mut self.receipts.export {
            *e = Export { writing: false, error: Some(why) };
        }
    }

    pub(super) fn receipts_exported(&mut self, dest: PathBuf, result: Result<Exported, String>) {
        if !self.receipts.export.as_ref().is_some_and(|e| e.writing) {
            return;
        }
        match result {
            Ok(x) => {
                self.receipts.export = None;
                let missing = if x.missing > 0 { format!(" {} couldn\u{2019}t be found or opened, and the list says so.", plural(x.missing, "file")) } else { String::new() };
                // (The strip under the toolbar that says so for a CSV, with Show in Finder.)
                self.csv.done = Some((format!("Exported {} and a list to {}.{missing}", plural(x.files, "file"), folder_name(&dest)), dest));
            }
            Err(why) => self.export_failed(why),
        }
    }
}

fn folder_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(e) = &s.receipts.export else { return };
    // It changes nothing in the book: usable in one that can't be changed.
    let _looking = crate::ui::edits::looking();
    let list = s.receipt_list();
    let line = |glyph, words: String| {
        row().w_full().gap(8.0).items_start().child(icon(glyph, 16.0).color(k.c.icon_muted).a11y_hidden()).child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
    };
    let (files, bills) = (list.files, list.bills());
    let mut what = col().w_full().gap(8.0)
        .child(line(&icons::FILE, format!("{} named by date, payee and amount.", plural(files, "file"))))
        .child(line(&icons::EXPENSES, format!("A CSV list of {}, with those that have no receipt marked.", plural(bills, "bill"))));
    if list.files_lost > 0 {
        what = what.child(line(&icons::WARNING, format!("{} can\u{2019}t be found or opened. The list says which bills.", plural(list.files_lost, "file"))));
    }
    let mut warning = "Exported files aren\u{2019}t encrypted. Anyone who can open the folder can read them.".to_owned();
    if s.hide_amounts {
        warning.push_str(" Amounts are hidden in Money, but the files\u{2019} names and the list hold them in full.");
    }
    let amber = s.hide_amounts || s.security().is_some();
    let note = if amber { crate::ui::Banner::Warning } else { crate::ui::Banner::Info }.row(k, true).key("receipts/export/note").items_start()
        .child(icon(if amber { &icons::WARNING } else { &icons::INFO }, 16.0).color(if amber { k.c.warning.fg } else { k.c.icon_muted }))
        .child(text(warning).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0));
    FormDialog::new("receipts/export", "Export receipts")
        .open(true)
        .width(440.0)
        .only_looks()
        .field(what)
        .field(note)
        .error(e.error.clone())
        .submit_enabled(!e.writing)
        .submit(if e.writing { "Exporting\u{2026}" } else { "Choose folder" }, App::choose_export_folder)
        .on_cancel(|s: &mut App, _: &mut Tx| {
            if !s.receipts.export.as_ref().is_some_and(|e| e.writing) {
                s.receipts.export = None;
            }
        })
        .build(k, layer);
}
