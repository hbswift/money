//! `impl App` operations for CSV import: source accounts, saved column mappings, merchant rules,
//! starting/adding to/changing/leaving/discarding a draft, and atomic posting.

use super::ImportError;
use crate::app::App;
use crate::model::CategoryId;
use crate::model::csv_import::{
    BuiltinLayout, ColumnMapping, FileInput, ImportFileId, ImportReview, LayoutSignature,
    PostResult, ReviewAction, SourceAccountId, SourceKind, StepOutcome,
};
use crate::model::payees;

impl App {
    /// Refuses any CSV import mutation while there is no open, unlocked, writable, idle book.
    fn import_writable(&self) -> Result<(), ImportError> {
        if self.book.is_none() {
            return Err(ImportError::NoOpenBook);
        }
        if self.books.locked.is_some() {
            return Err(ImportError::BookLocked);
        }
        if self.read_only() {
            return Err(ImportError::BookReadOnly);
        }
        if self.changing_book() {
            return Err(ImportError::BookBusy);
        }
        Ok(())
    }

    pub fn has_import_draft(&self) -> bool {
        self.data.import.draft.is_some()
    }

    pub fn import_draft(&self) -> Option<&ImportReview> {
        self.data.import.draft.as_ref()
    }

    /// Recomputes derived state and debt links on the open draft without dirtying the book.
    pub fn recompute_import_draft(&mut self) {
        self.data.recompute_import_draft(self.today);
    }

    /// Adds a CSV source account to the open book.
    pub fn add_source_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: Option<BuiltinLayout>,
    ) -> Result<SourceAccountId, ImportError> {
        self.import_writable()?;
        if name.trim().is_empty() {
            return Err(ImportError::EmptyName);
        }
        Ok(self.edit(|d| d.add_source_account(name, kind, last_four, layout)))
    }

    /// Renames a saved CSV source account.
    pub fn rename_source_account(
        &mut self,
        id: SourceAccountId,
        name: &str,
    ) -> Result<(), ImportError> {
        self.import_writable()?;
        if name.trim().is_empty() {
            return Err(ImportError::EmptyName);
        }
        if self.data.source_account(id).is_none() {
            return Err(ImportError::UnknownSourceAccount(id));
        }
        self.edit(|d| {
            d.rename_source_account(id, name);
        });
        Ok(())
    }

    /// Saves a column mapping for an unfamiliar CSV layout signature in the open book.
    pub fn save_column_mapping(
        &mut self,
        signature: LayoutSignature,
        mapping: ColumnMapping,
    ) -> Result<(), ImportError> {
        self.import_writable()?;
        self.edit(|d| d.save_column_mapping(signature, mapping));
        Ok(())
    }

    pub fn saved_column_mapping(&self, signature: &LayoutSignature) -> Option<&ColumnMapping> {
        self.data.column_mapping(signature)
    }

    /// Saves or updates a merchant rule in the open book and refreshes any open draft.
    pub fn upsert_merchant_rule(
        &mut self,
        payee: &str,
        category: CategoryId,
    ) -> Result<(), ImportError> {
        self.import_writable()?;
        if payees::key(payee).is_empty() {
            return Err(ImportError::EmptyName);
        }
        match self.data.category(category) {
            None => return Err(ImportError::CategoryNotFound(category)),
            Some(c) if c.archived => return Err(ImportError::CategoryArchived(category)),
            Some(_) => {}
        }
        let today = self.today;
        self.edit(|d| {
            d.upsert_merchant_rule(payee, payee, category);
            d.recompute_import_draft(today);
        });
        Ok(())
    }

    /// Removes a merchant rule by key from the open book and refreshes any open draft.
    pub fn delete_merchant_rule(&mut self, key: &str) -> Result<bool, ImportError> {
        self.import_writable()?;
        let norm = payees::key(key);
        if !self.data.import.rules.iter().any(|r| payees::key(&r.key) == norm) {
            return Ok(false);
        }
        let today = self.today;
        let removed = self.edit(|d| {
            let removed = d.delete_merchant_rule(key);
            d.recompute_import_draft(today);
            removed
        });
        Ok(removed)
    }

    /// Starts a new draft or adds files to the open draft (decision 14). Backing out with an
    /// empty selection creates nothing.
    pub fn start_or_add_import_draft(
        &mut self,
        inputs: Vec<FileInput>,
    ) -> Result<Vec<ImportFileId>, ImportError> {
        self.import_writable()?;
        if inputs.is_empty() {
            return Err(ImportError::EmptyFiles);
        }
        for input in &inputs {
            if self.data.source_account(input.source_account).is_none() {
                return Err(ImportError::UnknownSourceAccount(input.source_account));
            }
        }
        let today = self.today;
        let added = self.edit(|d| d.start_or_add_import_draft(inputs, today));
        self.import.open = true;
        self.import.recheck = None;
        Ok(added)
    }

    /// Removes one file from the open draft, keeping rows still covered by other files.
    pub fn remove_import_file(&mut self, file_id: ImportFileId) -> Result<bool, ImportError> {
        self.import_writable()?;
        let Some(draft) = &self.data.import.draft else {
            return Err(ImportError::NoDraft);
        };
        if !draft.files.iter().any(|f| f.id == file_id) {
            return Ok(false);
        }
        let today = self.today;
        let removed = self.edit(|d| d.remove_import_file(file_id, today));
        self.import.recheck = None;
        Ok(removed)
    }

    /// Applies one review action to the open draft through [`App::edit`].
    pub fn step_import_draft(&mut self, action: ReviewAction) -> Result<StepOutcome, ImportError> {
        self.import_writable()?;
        if self.data.import.draft.is_none() {
            return Err(ImportError::NoDraft);
        }
        let today = self.today;
        let was_dirty = self.is_dirty();
        let result = self.edit(|d| d.step_import_draft(action, today));
        match result {
            Ok(outcome) => {
                self.import.recheck = None;
                Ok(outcome)
            }
            Err(err) => {
                if !was_dirty {
                    self.mark_clean();
                }
                Err(ImportError::Review(err))
            }
        }
    }

    /// Reopens the book's saved draft, re-evaluating it against the book as it is now.
    pub fn resume_import_draft(&mut self) -> Result<(), ImportError> {
        self.import_writable()?;
        if self.data.import.draft.is_none() {
            return Err(ImportError::NoDraft);
        }
        self.recompute_import_draft();
        self.import.open = true;
        Ok(())
    }

    /// "Save draft": leaves the review screen while keeping the draft saved in the book.
    pub fn leave_import_draft(&mut self) {
        self.import.open = false;
    }

    /// "Discard draft": removes the open draft from the book through [`App::edit`].
    pub fn discard_import_draft(&mut self) -> Result<bool, ImportError> {
        self.import_writable()?;
        if self.data.import.draft.is_none() {
            return Ok(false);
        }
        self.edit(|d| d.import.draft = None);
        self.import.open = false;
        self.import.recheck = None;
        Ok(true)
    }

    /// Posts the open draft in one [`App::edit`] (decision 15): rechecks against the current
    /// book first; if anything changed, applies nothing and returns [`PostResult::NeedsReview`].
    pub fn post_import_draft(&mut self) -> Result<PostResult, ImportError> {
        self.import_writable()?;
        if self.data.import.draft.is_none() {
            return Err(ImportError::NoDraft);
        }
        let today = self.today;
        let was_dirty = self.is_dirty();
        let result = self.edit(|d| d.post_import_draft(today));
        match result {
            Ok(PostResult::Posted(outcome)) => {
                self.import.open = false;
                self.import.recheck = None;
                self.import.last_post = Some(outcome.clone());
                self.settle_loan_reviews();
                Ok(PostResult::Posted(outcome))
            }
            Ok(PostResult::NeedsReview(recheck)) => {
                if !was_dirty {
                    self.mark_clean();
                }
                self.import.recheck = Some(recheck.clone());
                Ok(PostResult::NeedsReview(recheck))
            }
            Err(err) => {
                if !was_dirty {
                    self.mark_clean();
                }
                Err(ImportError::Post(err))
            }
        }
    }
}
