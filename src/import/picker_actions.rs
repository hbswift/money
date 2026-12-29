//! `impl App` actions for opening, reading, dropping, and continuing from the CSV file picker.

use std::collections::HashMap;
use std::path::PathBuf;

use rune::Tx;

use super::files::{AccountStatus, FileAccount, PendingAccountId, PickerState, ReadFileOutcome, StagedFile};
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

    /// Continues from the picker: opens Match columns if any included file has an unfamiliar
    /// layout, otherwise validates source accounts, saves staged mappings/accounts, and enters Review.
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
            .find(|f| f.included && f.file_error.is_none() && matches!(f.account, FileAccount::Unassigned))
            .map(|f| f.id)
        {
            picker.selected = Some(unassigned);
            picker.error = Some("Choose which account the highlighted file belongs to.".into());
            return;
        }
        if let Some(file_id) = picker.first_unfamiliar(&self.data) {
            self.open_column_mapping(file_id, false);
            return;
        }
        let mut bad_pending: Option<(u64, PendingAccountId)> = None;
        let mut bad_unconfirmed: Option<(u64, bool)> = None;
        for f in &picker.files {
            if !f.included || f.file_error.is_some() {
                continue;
            }
            match f.account {
                FileAccount::Pending(pid) => {
                    if f.account_status == AccountStatus::NeedsConfirmation {
                        bad_unconfirmed = Some((f.id, true));
                        break;
                    }
                    if picker.pending_account(pid).is_none_or(|p| p.name.edit.text.trim().is_empty()) {
                        bad_pending = Some((f.id, pid));
                        break;
                    }
                }
                FileAccount::Existing(_) => {
                    if f.account_status == AccountStatus::NeedsConfirmation {
                        bad_unconfirmed = Some((f.id, true));
                        break;
                    }
                }
                FileAccount::Unassigned => {
                    bad_unconfirmed = Some((f.id, false));
                    break;
                }
            }
        }
        if let Some((fid, pid)) = bad_pending {
            if let Some(pa) = picker.pending_account_mut(pid) {
                pa.name.error = Some("Enter an account name.".into());
            }
            picker.selected = Some(fid);
            picker.error = Some("Enter an account name for the highlighted file.".into());
            return;
        }
        if let Some((fid, has_suggestion)) = bad_unconfirmed {
            picker.selected = Some(fid);
            picker.error = Some(if has_suggestion {
                "Confirm which account the highlighted file belongs to.".into()
            } else {
                "Choose which account the highlighted file belongs to.".into()
            });
            return;
        }

        let Some(picker) = self.import.picker.take() else { return };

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

        // Materialize each referenced pending account ONCE so files sharing one proposed new
        // account receive the same SourceAccountId and collapse overlaps cleanly.
        let pending_by_id: HashMap<PendingAccountId, _> =
            picker.pending_accounts.into_iter().map(|pa| (pa.id, pa)).collect();
        let mut created_accounts: HashMap<PendingAccountId, SourceAccountId> = HashMap::new();
        let mut new_inputs: Vec<FileInput> = Vec::new();
        for f in picker.files {
            if !f.included || f.file_error.is_some() || f.existing_file_id.is_some() {
                continue;
            }
            let acct_id = match f.account {
                FileAccount::Existing(id) => {
                    if let (Some(mapping), Some(DetectedLayout::Unfamiliar { signature })) =
                        (f.mapping, &f.detected)
                    {
                        let _ = self.set_source_account_layout(
                            id,
                            AccountLayout::Mapped { signature: signature.clone(), mapping },
                        );
                    } else if self.data.source_account(id).is_some_and(|a| a.layout.is_none())
                        && let Some(DetectedLayout::Builtin(b)) = f.detected
                    {
                        let _ = self.set_source_account_layout(id, AccountLayout::Builtin(b));
                    }
                    id
                }
                FileAccount::Pending(pid) => {
                    if let Some(&id) = created_accounts.get(&pid) {
                        id
                    } else if let Some(pa) = pending_by_id.get(&pid) {
                        let name = pa.name.edit.text.trim().to_owned();
                        let layout = pa.layout.to_account_layout().or_else(|| {
                            match (&f.detected, f.mapping) {
                                (Some(DetectedLayout::Builtin(b)), _) => Some(AccountLayout::Builtin(*b)),
                                (Some(DetectedLayout::Unfamiliar { signature }), Some(mapping)) => {
                                    Some(AccountLayout::Mapped { signature: signature.clone(), mapping })
                                }
                                _ => None,
                            }
                        });
                        match self.add_source_account(&name, pa.kind, pa.last_four.clone(), layout) {
                            Ok(id) => {
                                created_accounts.insert(pid, id);
                                id
                            }
                            Err(e) => {
                                self.notice = Some(e.to_string());
                                return;
                            }
                        }
                    } else {
                        continue;
                    }
                }
                FileAccount::Unassigned => continue,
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

        if !new_inputs.is_empty() {
            if let Err(e) = self.start_or_add_import_draft(new_inputs) {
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
