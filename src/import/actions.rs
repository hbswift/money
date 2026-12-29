//! `impl App` operations for CSV import: source accounts, saved column mappings, merchant rules,
//! starting/adding to/changing/leaving/discarding a draft, and atomic posting.

use super::ImportError;
use crate::app::{App, Route};
use crate::model::{AccountId, CategoryId, Money, SnapshotId};
use crate::model::csv_import::{
    AccountLayout, FileInput, ImportFileId, ImportReview, PostConfirmation, PostError, PostResult,
    ReviewAction, RowBucket, SourceAccountId, SourceKind, StepOutcome,
};
use crate::model::payees;
use crate::model::saved_links::LinkChange;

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
        self.import.draft_synced_rev = Some(self.data_revision);
        self.import.draft_synced_today = Some(self.today);
    }

    /// Adds a CSV source account to the open book.
    pub fn add_source_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: Option<AccountLayout>,
    ) -> Result<SourceAccountId, ImportError> {
        self.import_writable()?;
        if name.trim().is_empty() {
            return Err(ImportError::EmptyName);
        }
        Ok(self.edit(|d| d.add_source_account(name, kind, last_four, layout)))
    }

    /// Adds or updates remembered CSV layouts on an existing source account in one edit.
    pub fn add_source_account_layouts(
        &mut self,
        id: SourceAccountId,
        layouts: Vec<AccountLayout>,
    ) -> Result<(), ImportError> {
        self.import_writable()?;
        if self.data.source_account(id).is_none() {
            return Err(ImportError::UnknownSourceAccount(id));
        }
        if layouts.is_empty() {
            return Ok(());
        }
        self.edit(|d| {
            for layout in layouts {
                d.add_source_account_layout(id, layout);
            }
        });
        Ok(())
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

    /// Replaces `remove` files and adds `inputs` to the draft (or starts one) in one atomic edit,
    /// keeping user decisions on rows shared between removed and added files.
    pub fn update_import_draft_files(
        &mut self,
        remove: Vec<ImportFileId>,
        inputs: Vec<FileInput>,
    ) -> Result<Vec<ImportFileId>, ImportError> {
        self.import_writable()?;
        if remove.is_empty() && inputs.is_empty() {
            return Err(ImportError::EmptyFiles);
        }
        for input in &inputs {
            if self.data.source_account(input.source_account).is_none() {
                return Err(ImportError::UnknownSourceAccount(input.source_account));
            }
        }
        let today = self.today;
        let added = self.edit(|d| d.update_import_draft_files(&remove, inputs, today));
        self.import.draft_synced_rev = Some(self.data_revision);
        self.import.draft_synced_today = Some(today);
        self.import.open = true;
        self.import.recheck = None;
        Ok(added)
    }

    /// Starts a new draft or adds files to the open draft (decision 14). Backing out with an
    /// empty selection creates nothing.
    pub fn start_or_add_import_draft(
        &mut self,
        inputs: Vec<FileInput>,
    ) -> Result<Vec<ImportFileId>, ImportError> {
        if inputs.is_empty() {
            self.import_writable()?;
            return Err(ImportError::EmptyFiles);
        }
        self.update_import_draft_files(Vec::new(), inputs)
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
        self.import.draft_synced_rev = Some(self.data_revision);
        self.import.draft_synced_today = Some(today);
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
                self.import.draft_synced_rev = Some(self.data_revision);
                self.import.draft_synced_today = Some(today);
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
        self.flush_typed_detail_tags();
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

    /// Saved vs grew entries (saved `paid_in` plus any open Money in and out typed amounts) that
    /// posting the open draft would replace, for confirmation before calling [`App::post_import_draft`].
    pub fn import_link_changes(&self) -> Vec<LinkChange> {
        let open_draft = self.open_saved_draft_lines();
        self.data.merge_open_saved_links(&self.data.import_link_changes(), &open_draft)
    }

    /// Builds the posting confirmation (preview + Saved vs grew link changes including any open
    /// Money in and out draft lines) shown to the user before calling [`App::post_import_draft`].
    pub fn import_post_confirmation(&self) -> Option<PostConfirmation> {
        let draft = self.data.import.draft.as_ref()?;
        Some(PostConfirmation {
            preview: draft.posting_preview(&self.data.import_context(self.today)),
            links: self.import_link_changes(),
        })
    }

    fn open_saved_draft_lines(&self) -> Vec<(AccountId, SnapshotId, SnapshotId, Money)> {
        let Some(f) = &self.networth.saved else { return Vec::new() };
        if self.data.snapshot(f.from).is_none()
            || self.data.snapshot(f.to).is_none()
            || !self.data.snapshot_after(f.from).is_some_and(|s| s.id == f.to)
        {
            return Vec::new();
        }
        let sym = self.symbol();
        f.lines
            .iter()
            .filter(|ln| !ln.draft.edit.text.trim().is_empty())
            .filter_map(|ln| ln.draft.parse(sym, true).ok().map(|m| (ln.account, f.from, f.to, m)))
            .collect()
    }

    /// Posts the open draft in one [`App::edit`] (decision 15) through the model's single
    /// recheck/preview/link-check path, supplying only the open Money in and out draft lines.
    pub fn post_import_draft(
        &mut self,
        confirmed: &PostConfirmation,
    ) -> Result<PostResult, ImportError> {
        self.import_writable()?;
        let today = self.today;
        let open_draft = self.open_saved_draft_lines();
        let was_dirty = self.is_dirty();
        let result = self.edit(|d| d.post_import_draft_with_open_saved(today, confirmed, &open_draft));
        self.import.draft_synced_rev = Some(self.data_revision);
        self.import.draft_synced_today = Some(today);
        match result {
            Ok(PostResult::Posted(outcome)) => {
                self.clear_replaced_drafts(&confirmed.links);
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
            Ok(other) => {
                if !was_dirty {
                    self.mark_clean();
                }
                Ok(other)
            }
            Err(PostError::NoDraft) => {
                if !was_dirty {
                    self.mark_clean();
                }
                Err(ImportError::NoDraft)
            }
            Err(err) => {
                if !was_dirty {
                    self.mark_clean();
                }
                Err(ImportError::Post(err))
            }
        }
    }

    /// Confirms posting from the Review and post dialog, passing the confirmed summary shown to
    /// the user so posting adds exactly what was confirmed.
    pub fn confirm_post_import(&mut self, confirmed: PostConfirmation, tx: &mut rune::Tx) {
        let unread = self.data.import.draft.as_ref().map_or(0, |d| d.row_error_count());
        match self.post_import_draft(&confirmed) {
            Ok(PostResult::Posted(_)) => {
                self.import.post_dialog = None;
                self.import.last_post_unread = unread;
                self.route = Route::Expenses;
                self.expenses.view = crate::expenses::View::Spending;
                self.land_switch(tx);
            }
            Ok(PostResult::NeedsReview(_)) => {
                self.import.post_dialog = None;
                self.import.filter.account = None;
                self.import.filter.bucket = Some(RowBucket::ToReview);
                self.sync_import_selection();
                self.land_switch(tx);
            }
            Ok(PostResult::PreviewChanged(_)) => {
                if let Some(d) = &mut self.import.post_dialog {
                    d.error = Some(
                        "The book changed since this summary opened. Check the updated totals above and confirm again."
                            .into(),
                    );
                }
            }
            Ok(PostResult::NeedsLinkAgreement(_)) => {
                if let Some(d) = &mut self.import.post_dialog {
                    d.error = Some(
                        "Saved vs grew entries changed. Review the updated note above and confirm again."
                            .into(),
                    );
                }
            }
            Err(e) => {
                if let Some(d) = &mut self.import.post_dialog {
                    d.error = Some(e.to_string());
                }
            }
        }
    }
}
