//! `impl App` actions for opening, reading, dropping, and continuing from the CSV file picker.

use std::collections::HashSet;
use std::path::PathBuf;

use rune::Tx;

use super::files::{PickerState, ReadFileOutcome, StagedFile};
use crate::app::{App, Route};
use crate::model::csv_import::{FileInput, RowError};
use crate::store::Job;

impl App {
    /// Entry point from Spending's Import CSV button and File › Import Transactions….
    pub fn open_csv_import(&mut self, from_review: bool) {
        if self.book.is_none() || self.books.locked.is_some() || self.read_only() || self.changing_book() {
            return;
        }
        self.close_menus();
        let mut picker = PickerState { from_review, ..PickerState::default() };
        if let Some(draft) = &self.data.import.draft {
            for f in &draft.files {
                let id = picker.alloc_id();
                picker.files.push(StagedFile::from_draft_file(id, f));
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
        let epoch = self.books.epoch;
        match &self.store {
            Some(store) => {
                if let Some(p) = &mut self.import.picker {
                    p.reading = true;
                    p.reading_epoch = epoch;
                    p.error = None;
                }
                store.run(Job::ReadCsvFiles { paths });
            }
            None => {
                if let Some(p) = &mut self.import.picker {
                    p.reading = false;
                    p.error = Some("Files can\u{2019}t be read in a preview session without a data folder.".into());
                }
            }
        }
    }

    /// Handles [`crate::store::Reply::CsvFilesRead`] from the store's thread.
    pub fn csv_files_read(&mut self, results: Vec<ReadFileOutcome>) {
        let Some(mut picker) = self.import.picker.take() else { return };
        if picker.reading_epoch != self.books.epoch {
            return;
        }
        picker.reading = false;
        let mut first_new = None;
        for outcome in results {
            let id = picker.alloc_id();
            let staged = StagedFile::from_read(id, outcome, &self.data, &picker.pending_mappings, self.today);
            if first_new.is_none() {
                first_new = Some(id);
            }
            picker.files.push(staged);
        }
        if first_new.is_some() {
            picker.selected = first_new;
        }
        self.import.picker = Some(picker);
    }

    /// Closes the picker without touching the book (Cancel or Escape).
    pub fn cancel_csv_picker(&mut self) {
        self.import.picker = None;
        self.import.mapping = None;
    }

    /// Continues from the picker: opens Match columns if any included file has an unfamiliar
    /// layout, otherwise validates source accounts, saves staged mappings/accounts, and enters Review.
    pub fn continue_csv_picker(&mut self, tx: &mut Tx) {
        let Some(picker) = &mut self.import.picker else { return };
        if picker.reading {
            return;
        }
        picker.error = None;
        if picker.included_count() == 0 {
            picker.error = Some("Choose at least one readable CSV file to review.".into());
            return;
        }
        if let Some(file_id) = picker.first_unfamiliar(&self.data) {
            self.open_column_mapping(file_id);
            return;
        }
        for f in &mut picker.files {
            if !f.included || f.file_error.is_some() {
                continue;
            }
            if f.creating_account {
                if f.new_account_name.edit.text.trim().is_empty() {
                    f.new_account_name.error = Some("Enter an account name.".into());
                    picker.selected = Some(f.id);
                    picker.error = Some("Enter an account name for the highlighted file.".into());
                    return;
                }
            } else if f.source_account.is_none() {
                picker.selected = Some(f.id);
                picker.error = Some("Choose which account the highlighted file belongs to.".into());
                return;
            }
        }

        let Some(picker) = self.import.picker.take() else { return };
        for (sig, mapping) in picker.pending_mappings {
            let _ = self.save_column_mapping(sig, mapping);
        }

        let mut removed_existing = Vec::new();
        for f in &picker.files {
            if let Some(fid) = f.existing_file_id
                && !f.included
            {
                removed_existing.push(fid);
            }
        }
        for fid in removed_existing {
            let _ = self.remove_import_file(fid);
        }

        let mut new_inputs: Vec<FileInput> = Vec::new();
        let mut new_errors: Vec<RowError> = Vec::new();
        for f in picker.files {
            if !f.included || f.file_error.is_some() || f.existing_file_id.is_some() {
                continue;
            }
            let acct_id = if let Some(id) = f.source_account {
                id
            } else {
                let name = f.new_account_name.edit.text.trim().to_owned();
                let layout = f.builtin_layout();
                match self.add_source_account(&name, f.new_account_kind, f.new_account_last_four, layout) {
                    Ok(id) => id,
                    Err(e) => {
                        self.notice = Some(e.to_string());
                        return;
                    }
                }
            };
            if let Some(parsed) = f.parse_result {
                new_errors.extend(parsed.errors);
                new_inputs.push(FileInput { name: f.file_name, source_account: acct_id, rows: parsed.rows });
            }
        }

        if !new_inputs.is_empty() {
            if let Err(e) = self.start_or_add_import_draft(new_inputs) {
                self.notice = Some(e.to_string());
                return;
            }
            self.import.row_errors.extend(new_errors);
        } else if self.has_import_draft() {
            let _ = self.resume_import_draft();
        }
        if let Some(draft) = &self.data.import.draft {
            let names: HashSet<&str> = draft.files.iter().map(|f| f.name.as_str()).collect();
            self.import.row_errors.retain(|e| names.contains(e.file.as_str()));
        }

        self.route = Route::Expenses;
        self.import.open = true;
        self.import.last_post = None;
        self.sync_import_selection();
        self.land_switch(tx);
    }
}
