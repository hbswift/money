//! `impl App` actions for opening, reading, dropping, and continuing from the CSV file picker.

use std::collections::HashMap;
use std::path::PathBuf;

use rune::Tx;

use super::files::{AccountStatus, PickerState, ReadFileOutcome, StagedAccountId, StagedFile};
use crate::app::{App, Route};
use crate::model::csv_import::{AccountLayout, DetectedLayout, FileInput, FileRowError, SourceAccountId};
use crate::store::Job;

impl App {
    /// Entry point from Spending's Import CSV button and File › Import Transactions….
    pub fn open_csv_import(&mut self, from_review: bool) {
        if self.book.is_none() || self.books.locked.is_some() || self.read_only() || self.changing_book() {
            return;
        }
        self.close_menus();
        self.flush_typed_import_tags();
        let mut picker = PickerState { from_review, ..PickerState::default() };
        if let Some(draft) = &self.data.import.draft {
            for f in &draft.files {
                let id = picker.alloc_id();
                let acct = self
                    .data
                    .source_account(f.source_account)
                    .map(|a| picker.ensure_existing_account(a));
                picker.files.push(StagedFile::from_draft_file(id, f, acct));
            }
            picker.selected = picker.files.first().map(|f| f.id);
        }
        self.import.picker = Some(picker);
        self.import.mapping = None;
    }

    /// Opens the system multi-file dialog for CSV files (`Tx::open_files`).
    pub fn choose_csv_files(&mut self, tx: &mut Tx) {
        if self.book.is_none() || self.books.locked.is_some() || self.read_only() || self.changing_book() {
            return;
        }
        let epoch = self.books.epoch;
        let options = rune::FileDialogOptions {
            title: "Choose CSV files".into(),
            ..rune::FileDialogOptions::new()
                .filter("CSV", &["csv"])
                .confirm_label("Choose")
                .message("Choose one or more bank or credit card CSV files.")
        };
        tx.open_files(options, move |s: &mut App, result, _: &mut Tx| {
            if s.books.epoch != epoch || s.books.locked.is_some() || s.read_only() {
                return;
            }
            match result {
                Ok(Some(paths)) if !paths.is_empty() => s.queue_csv_files(paths),
                Ok(_) => {}
                Err(_) => {
                    if let Some(p) = &mut s.import.picker {
                        p.error = Some("The file chooser couldn\u{2019}t open. Drop CSV files here or try again.".into());
                    }
                }
            }
        });
    }

    /// Drops files onto the picker or the import review screen.
    pub fn drop_csv_files(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() || self.book.is_none() || self.books.locked.is_some() || self.read_only() || self.changing_book() {
            return;
        }
        if self.import.picker.is_none() {
            self.open_csv_import(self.import.open && self.has_import_draft());
        }
        self.queue_csv_files(paths.to_vec());
    }

    /// Dispatches file reading to the store's background thread (`Job::ReadCsvFiles`).
    pub fn queue_csv_files(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if self.import.picker.is_none() {
            self.open_csv_import(self.import.open && self.has_import_draft());
        }
        if let Some(p) = &mut self.import.picker
            && p.is_reading()
        {
            p.error = Some("Still reading the first files. Wait a moment, then drop again.".into());
            return;
        }
        let epoch = self.books.epoch;
        match &self.store {
            Some(store) => {
                self.import.next_read_id = self.import.next_read_id.saturating_add(1).max(1);
                let request_id = self.import.next_read_id;
                if let Some(p) = &mut self.import.picker {
                    p.pending_read = Some((request_id, epoch));
                    p.error = None;
                }
                store.run(Job::ReadCsvFiles { request_id, epoch, paths });
            }
            None => {
                if let Some(p) = &mut self.import.picker {
                    p.pending_read = None;
                    p.error = Some("Files can\u{2019}t be read in a preview session without a data folder.".into());
                }
            }
        }
    }

    /// Handles [`crate::store::Reply::CsvFilesRead`] from the store's thread, ignoring replies
    /// for cancelled pickers, earlier read requests, or other books.
    pub fn csv_files_read(&mut self, request_id: u64, epoch: u64, results: Vec<ReadFileOutcome>) {
        if epoch != self.books.epoch {
            return;
        }
        let Some(picker) = self.import.picker.as_mut() else { return };
        if picker.pending_read != Some((request_id, epoch)) {
            return;
        }
        picker.pending_read = None;
        let mut first_new = None;
        for outcome in results {
            let id = picker.stage_read_outcome(outcome, &self.data, self.today);
            if first_new.is_none() {
                first_new = Some(id);
            }
        }
        if first_new.is_some() {
            picker.selected = first_new;
        }
    }

    /// Closes the picker without touching the book (Cancel or Escape).
    pub fn cancel_csv_picker(&mut self) {
        self.import.picker = None;
        self.import.mapping = None;
    }

    /// Continues from the picker: opens Match columns for the first confirmed unfamiliar file,
    /// stops if any file still needs account confirmation or a name, otherwise writes staged
    /// accounts to the book and enters Review.
    pub fn continue_csv_picker(&mut self, tx: &mut Tx) {
        let Some(picker) = &mut self.import.picker else { return };
        if picker.is_reading() {
            return;
        }
        picker.error = None;
        if picker.included_count() == 0 {
            picker.error = Some("Choose at least one readable CSV file to review.".into());
            return;
        }
        if let Some(unassigned) = picker
            .files
            .iter()
            .find(|f| f.included && f.needs_account_choice())
            .map(|f| f.id)
        {
            picker.selected = Some(unassigned);
            picker.error = Some("Choose which account the highlighted file belongs to.".into());
            return;
        }
        if let Some(file_id) = picker.first_confirmed_unfamiliar() {
            self.open_column_mapping(file_id, false);
            return;
        }
        if let Some(unconfirmed) = picker
            .files
            .iter()
            .find(|f| f.included && f.file_error.is_none() && f.account_status == AccountStatus::NeedsConfirmation)
            .map(|f| f.id)
        {
            picker.selected = Some(unconfirmed);
            picker.error = Some("Confirm which account the highlighted file belongs to.".into());
            return;
        }
        if let Some((fid, aid)) = picker.files.iter().find_map(|f| {
            let aid = (f.included && f.file_error.is_none()).then_some(f.account?)?;
            picker
                .account(aid)
                .is_some_and(|a| a.is_new() && a.name.edit.text.trim().is_empty())
                .then_some((f.id, aid))
        }) {
            if let Some(sa) = picker.account_mut(aid) {
                sa.name.error = Some("Enter an account name.".into());
            }
            picker.selected = Some(fid);
            picker.error = Some("Enter an account name for the highlighted file.".into());
            return;
        }

        let Some(mut picker) = self.import.picker.take() else { return };
        let removed_existing: Vec<_> = picker
            .files
            .iter()
            .filter_map(|f| (!f.included).then_some(f.existing_file_id?))
            .collect();

        // Record built-in layouts on any staged account used by an included new file.
        let builtins: Vec<_> = picker
            .files
            .iter()
            .filter_map(|f| {
                if !f.included || f.file_error.is_some() || f.existing_file_id.is_some() {
                    return None;
                }
                match (f.account, picker.effective_detected(f)) {
                    (Some(aid), Some(DetectedLayout::Builtin(b))) => Some((aid, b)),
                    _ => None,
                }
            })
            .collect();
        for (aid, b) in builtins {
            if let Some(sa) = picker.accounts.iter_mut().find(|a| a.id == aid) {
                sa.record_layout(AccountLayout::Builtin(b));
            }
        }

        // Write each referenced staged account to the book once.
        let staged_by_id: HashMap<StagedAccountId, _> =
            picker.accounts.into_iter().map(|a| (a.id, a)).collect();
        let mut resolved: HashMap<StagedAccountId, SourceAccountId> = HashMap::new();
        let mut new_inputs: Vec<FileInput> = Vec::new();

        for f in picker.files {
            if !f.included || f.file_error.is_some() || f.existing_file_id.is_some() {
                continue;
            }
            let Some(aid) = f.account else { continue };
            let acct_id = if let Some(&id) = resolved.get(&aid) {
                id
            } else if let Some(sa) = staged_by_id.get(&aid) {
                let id = match sa.existing {
                    Some(eid) => {
                        if let Err(e) = self.add_source_account_layouts(eid, sa.layouts.clone()) {
                            self.notice = Some(e.to_string());
                            return;
                        }
                        eid
                    }
                    None => {
                        let name = sa.name.edit.text.trim().to_owned();
                        match self.add_source_account(&name, sa.kind, sa.last_four.clone(), None) {
                            Ok(new_id) => {
                                if let Err(e) = self.add_source_account_layouts(new_id, sa.layouts.clone()) {
                                    self.notice = Some(e.to_string());
                                    return;
                                }
                                new_id
                            }
                            Err(e) => {
                                self.notice = Some(e.to_string());
                                return;
                            }
                        }
                    }
                };
                resolved.insert(aid, id);
                id
            } else {
                continue;
            };
            if let Some(parsed) = f.parse_result {
                let errors: Vec<FileRowError> = parsed.errors.into_iter().map(FileRowError::from).collect();
                new_inputs.push(FileInput {
                    name: f.file_name,
                    source_account: acct_id,
                    rows: parsed.rows,
                    errors,
                });
            }
        }

        if !removed_existing.is_empty() || !new_inputs.is_empty() {
            if let Err(e) = self.update_import_draft_files(removed_existing, new_inputs) {
                self.notice = Some(e.to_string());
                return;
            }
        } else if self.has_import_draft() {
            let _ = self.resume_import_draft();
        }

        self.route = Route::Expenses;
        self.import.open = true;
        self.import.last_post = None;
        self.sync_import_selection();
        self.land_switch(tx);
    }
}
