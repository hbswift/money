//! What the viewer's buttons do. Renaming and removing go to the bill form it was opened from,
//! or to the book.

use rune::{FileDialogOptions, TextEdit, Tx};

use super::draw::Key;
use super::form::file_key;
use super::viewer::{Doing, From, Shown, Typing, Viewer};
use crate::app::App;
use crate::model::attachments::tidy_name;
use crate::model::{AttachmentId, Money};
use crate::store::{Job, ReceiptSource};
use crate::ui::TextDraft;

/// The book's receipts folder, as it is said on screen.
pub fn folder_words(s: &App) -> String {
    let dir = s.book_path().map(|p| crate::books::receipts::dir_of(&p).display().to_string());
    dir.map_or_else(|| format!("the \u{201c}{} Receipts\u{201d} folder", s.book_name()), |d| crate::books::new_book::shorten_home(&d))
}

impl App {
    fn view_receipts(&mut self, from: From, files: Vec<u64>, at: u64, back: String, tx: &mut Tx) {
        let Some(at) = files.iter().position(|f| *f == at) else { return };
        self.receipts.viewer = Some(Viewer { from, files, at, page: 0, zoomed: false, doing: Doing::Looking, back, said: None, scratch: Default::default() });
        tx.focus_when_shown("receipts/viewer/done", false);
    }

    /// A file in the bill form: the viewer takes the form's place.
    pub fn view_form_receipt(&mut self, n: u64, tx: &mut Tx) {
        let Some(f) = &self.expenses.form else { return };
        let files = f.files.files.iter().map(|f| f.n).collect();
        self.view_receipts(From::Form, files, n, file_key(n), tx);
    }

    /// A file on the Receipts tab: it pages through every file the tab shows.
    pub fn view_tab_receipt(&mut self, id: AttachmentId, tx: &mut Tx) {
        let list = self.receipt_list();
        let files = list.with.iter().chain(&list.lost).filter_map(|r| self.data.bills.get(r.at)).flat_map(|b| b.files.iter().map(|f| f.id.0)).collect();
        self.view_receipts(From::Tab, files, id.0, crate::expenses::receipts_tab::file_key(id), tx);
    }

    /// The file on show. `None` when it has gone (and then nothing is mounted).
    pub fn shown_receipt(&self) -> Option<Shown> {
        let v = self.receipts.viewer.as_ref()?;
        let id = *v.files.get(v.at)?;
        let join = |date: Option<String>, category: &str| date.into_iter().chain((!category.is_empty()).then(|| category.to_owned())).collect::<Vec<_>>().join(" \u{b7} ");
        match v.from {
            From::Tab => {
                let (b, a) = self.data.attachment(AttachmentId(id))?;
                let category = crate::expenses::bill_category_summary(&self.data, b);
                Some(Shown {
                    name: a.name.clone(),
                    key: Key { file: a.stored_name().unwrap_or_default(), page: v.page, large: true },
                    source: super::draw::Source::Book(Box::new(a.clone())),
                    payee: b.payee.clone(),
                    facts: join(Some(b.date.short()), &category),
                    tags: b.tags.clone(),
                    category,
                    amount: Some(b.amount),
                })
            }
            From::Form => {
                let f = self.expenses.form.as_ref()?;
                let x = f.files.files.iter().find(|x| x.n == id)?;
                let (key, source) = x.picture(v.page, true);
                let split = f.splits.as_ref().map(|s| s.lines.iter().filter_map(|l| l.category).collect::<Vec<_>>());
                let category = crate::expenses::categories_summary(&self.data, &split.unwrap_or_else(|| f.category.into_iter().collect()));
                Some(Shown {
                    name: x.name.clone(),
                    key,
                    source,
                    payee: f.payee.value().to_owned(),
                    facts: join(f.date.date().map(|d| d.short()), &category),
                    tags: f.tags.chips.clone(),
                    category,
                    amount: Money::parse(f.amount.edit.text.trim(), self.currency_symbol()).ok(),
                })
            }
        }
    }

    fn viewer(&mut self, f: impl FnOnce(&mut Viewer)) {
        if let Some(v) = &mut self.receipts.viewer {
            f(v);
        }
    }

    /// Another file. Not while this one is being renamed or removed: what is asked is about it.
    pub fn step_receipt(&mut self, by: isize) {
        self.viewer(|v| {
            if v.doing != Doing::Looking {
                return;
            }
            let to = v.at.saturating_add_signed(by).min(v.files.len().saturating_sub(1));
            if to != v.at {
                (v.at, v.page, v.zoomed, v.said) = (to, 0, false, None);
            }
        });
    }

    pub fn turn_receipt_page(&mut self, by: isize) {
        let pages = self.shown_receipt().and_then(|x| match super::picture::picture(self, &x.key, &x.source) {
            Some(super::draw::Show::Ready(p)) => Some(p.pages),
            _ => None,
        });
        // While a page is being drawn its number stands: nothing says how many there are.
        let Some(pages) = pages else { return };
        self.viewer(|v| v.page = v.page.saturating_add_signed(by).min(pages - 1));
    }

    pub fn zoom_receipt(&mut self) {
        self.viewer(|v| v.zoomed = !v.zoomed);
    }

    /// Done: back to the form, or the tab, and what opened it.
    pub fn close_receipt(&mut self, tx: &mut Tx) {
        if let Some(v) = self.receipts.viewer.take() {
            tx.focus_when_shown(v.back, true);
        }
    }

    /// Escape: out of renaming or removing first.
    pub fn leave_receipt(&mut self, tx: &mut Tx) {
        match self.receipts.viewer.as_ref().map(|v| &v.doing) {
            Some(Doing::Looking) | None => self.close_receipt(tx),
            Some(_) => self.cancel_receipt_doing(tx),
        }
    }

    pub fn cancel_receipt_doing(&mut self, tx: &mut Tx) {
        let was = self.receipts.viewer.as_mut().map(|v| std::mem::take(&mut v.doing));
        tx.focus_when_shown(if matches!(was, Some(Doing::Renaming(_))) { "receipts/viewer/rename" } else { "receipts/viewer/remove" }, true);
    }

    // ---- Renaming ----

    pub fn rename_shown_receipt(&mut self, tx: &mut Tx) {
        let Some(name) = self.shown_receipt().map(|x| x.name) else { return };
        let stem = name.rsplit_once('.').map_or(name.len(), |(s, _)| s.len());
        let mut draft = TextDraft::new(&name);
        // The ending says what the file is, so what is typed first replaces the rest.
        draft.edit.set_selection(0, stem);
        self.viewer(|v| {
            v.doing = Doing::Renaming(Box::new(Typing(draft)));
            v.said = None;
        });
        tx.focus_when_shown("receipts/viewer/name", true);
    }

    pub fn receipt_name_edit(&mut self) -> &mut TextEdit {
        match self.receipts.viewer.as_mut() {
            Some(Viewer { doing: Doing::Renaming(t), .. }) => {
                t.0.error = None;
                &mut t.0.edit
            }
            // A last edit as the field closes goes nowhere.
            Some(v) => &mut v.scratch.edit,
            None => &mut self.expenses.search,
        }
    }

    pub fn save_receipt_name(&mut self, tx: &mut Tx) {
        let Some(v) = &self.receipts.viewer else { return };
        let Doing::Renaming(t) = &v.doing else { return };
        let (from, id, typed) = (v.from, v.files[v.at], t.0.edit.text.clone());
        let result = match from {
            From::Tab => self.rename_receipt(AttachmentId(id), &typed),
            From::Form => match self.expenses.form.as_mut().and_then(|f| f.files.files.iter_mut().find(|f| f.n == id)) {
                Some(f) => tidy_name(&typed, f.kind).map(|n| f.name = n).ok_or("Enter a name for the file."),
                None => Ok(()),
            },
        };
        match result {
            Ok(()) => self.cancel_receipt_doing(tx),
            Err(why) => self.viewer(|v| {
                if let Doing::Renaming(t) = &mut v.doing {
                    t.0.error = Some(why.into());
                }
            }),
        }
    }

    // ---- Removing ----

    /// Remove: at once in the form (its Cancel brings the file back), asked first on the tab.
    pub fn ask_remove_receipt(&mut self, tx: &mut Tx) {
        match self.receipts.viewer.as_ref().map(|v| v.from) {
            Some(From::Form) => self.remove_shown_receipt(tx),
            Some(From::Tab) => {
                self.viewer(|v| v.doing = Doing::Removing);
                tx.focus_when_shown("receipts/viewer/remove-cancel", true);
            }
            None => {}
        }
    }

    pub fn remove_shown_receipt(&mut self, tx: &mut Tx) {
        let Some(v) = &mut self.receipts.viewer else { return };
        let (from, id) = (v.from, v.files.remove(v.at));
        (v.doing, v.page, v.zoomed, v.said) = (Doing::Looking, 0, false, None);
        v.at = v.at.min(v.files.len().saturating_sub(1));
        v.back = if from == From::Form { super::form::ATTACH.to_owned() } else { "expenses/lower-tabs".to_owned() };
        let none_left = v.files.is_empty();
        match from {
            From::Tab => self.remove_receipt(AttachmentId(id)),
            From::Form => {
                if let Some(f) = &mut self.expenses.form
                    && let Some(at) = f.files.files.iter().position(|x| x.n == id)
                {
                    let gone = f.files.files.remove(at);
                    // Written by a Save that then failed: no bill lists it.
                    self.drop_receipts(gone.unlisted().into_iter().collect());
                }
            }
        }
        if none_left {
            self.close_receipt(tx);
        } else {
            tx.focus_when_shown("receipts/viewer/done", false);
        }
    }

    // ---- Saving a copy ----

    pub fn save_receipt_copy(&mut self, tx: &mut Tx) {
        let Some(x) = self.shown_receipt() else { return };
        // The dialog can outlast the book: it holds neither the file nor its key.
        let from = match &x.source {
            super::draw::Source::Book(a) => Ok((a.id, a.stored_name())),
            super::draw::Source::Form(_, bytes) => Err(std::sync::Arc::downgrade(bytes)),
        };
        let mut options = FileDialogOptions::new().confirm_label("Save");
        options.title = "Save a copy".into();
        options.file_name = Some(x.name);
        let epoch = self.books.epoch;
        tx.save_file(options, move |s: &mut App, result, _: &mut Tx| {
            if s.books.epoch != epoch {
                return;
            }
            let book = s.book_name().to_owned();
            let from = match &from {
                // (One written by a Save that then stopped is on no bill yet, only in the form.)
                Ok((id, file)) => s.data.attachment(*id).map(|(_, a)| a.clone())
                    .or_else(|| s.expenses.form.iter().flat_map(|f| f.files.entries()).find(|a| a.stored_name() == *file))
                    .map(|a| ReceiptSource::Book(Box::new(a))),
                Err(bytes) => bytes.upgrade().map(ReceiptSource::Form),
            };
            let said = match (result, &s.store, from) {
                (Ok(None), ..) => return,
                (Ok(Some(dest)), Some(store), Some(from)) => {
                    store.run(Job::SaveReceipt { book, from, dest });
                    return;
                }
                _ => "Money couldn\u{2019}t save the copy. Try again.".to_owned(),
            };
            s.viewer(|v| v.said = Some(Err(said)));
        });
    }

    pub(super) fn receipt_saved(&mut self, dest: std::path::PathBuf, result: Result<(), String>) {
        let words = crate::books::new_book::shorten_home(&dest.display().to_string());
        self.viewer(|v| v.said = Some(result.map(|()| words)));
    }
}
