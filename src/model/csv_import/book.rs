//! Saved CSV import data inside [`Data`]: source accounts, saved column mappings, merchant
//! rules, previously handled rows, and draft helpers on [`Data`].

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::Serialize;

use super::actions::ReviewAction;
use super::actions::ReviewError;
use super::actions::StepOutcome;
use super::layout::BuiltinLayout;
use super::layout::ColumnMapping;
use super::layout::LayoutSignature;
use super::layout::SourceKind;
use super::review::FileInput;
use super::review::ImportReview;
use super::state::ReviewContext;
use super::types::HandledRow;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::SourceAccount;
use super::types::SourceAccountId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::Date;
use crate::model::payees;

/// Everything a book persists for CSV import: source accounts, saved column mappings, merchant
/// rules, previously handled rows, and the one open draft if any.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportData {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub source_accounts: Vec<SourceAccount>,
    /// Saved column mappings keyed by deterministic normalized heading signature.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mappings: BTreeMap<LayoutSignature, ColumnMapping>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<MerchantRule>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handled: Vec<HandledRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<ImportReview>,
}

impl ImportData {
    pub fn is_empty(&self) -> bool {
        self.source_accounts.is_empty()
            && self.mappings.is_empty()
            && self.rules.is_empty()
            && self.handled.is_empty()
            && self.draft.is_none()
    }

    /// Restores internal draft invariants after loading without dropping user work over
    /// dangling links (categories, bills, debts, receipts or schedules deleted meanwhile).
    pub fn normalize(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.normalize();
        }
    }
}

impl Data {
    /// Builds a read-only [`ReviewContext`] over this book on `today`.
    pub fn import_context(&self, today: Date) -> ReviewContext<'_> {
        ReviewContext {
            data: self,
            source_accounts: &self.import.source_accounts,
            rules: &self.import.rules,
            handled: &self.import.handled,
            today,
        }
    }

    pub fn source_account(&self, id: SourceAccountId) -> Option<&SourceAccount> {
        self.import.source_accounts.iter().find(|a| a.id == id)
    }

    /// Adds a CSV source account using [`Data::new_id`] and returns its id.
    pub fn add_source_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: Option<BuiltinLayout>,
    ) -> SourceAccountId {
        let id = SourceAccountId(self.new_id());
        self.import.source_accounts.push(SourceAccount {
            id,
            name: name.trim().to_owned(),
            kind,
            last_four: last_four.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            layout,
        });
        id
    }

    pub fn rename_source_account(&mut self, id: SourceAccountId, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(a) = self.import.source_accounts.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        a.name = trimmed.to_owned();
        true
    }

    pub fn save_column_mapping(&mut self, signature: LayoutSignature, mapping: ColumnMapping) {
        self.import.mappings.insert(signature, mapping);
    }

    pub fn column_mapping(&self, signature: &LayoutSignature) -> Option<&ColumnMapping> {
        self.import.mappings.get(signature)
    }

    pub fn upsert_merchant_rule(&mut self, key: &str, payee: &str, category: CategoryId) {
        let norm = payees::key(key);
        if norm.is_empty() {
            return;
        }
        let display = payees::tidy(payee);
        let display = if display.is_empty() { norm.clone() } else { display };
        if let Some(existing) =
            self.import.rules.iter_mut().find(|r| payees::key(&r.key) == norm)
        {
            existing.key = norm;
            existing.payee = display;
            existing.category = category;
        } else {
            self.import.rules.push(MerchantRule { key: norm, payee: display, category });
        }
    }

    pub fn delete_merchant_rule(&mut self, key: &str) -> bool {
        let norm = payees::key(key);
        let before = self.import.rules.len();
        self.import.rules.retain(|r| payees::key(&r.key) != norm);
        self.import.rules.len() != before
    }

    /// Recomputes derived state and debt suggestions on the open draft without changing
    /// persisted user decisions.
    pub fn recompute_import_draft(&mut self, today: Date) {
        let Some(mut draft) = self.import.draft.take() else { return };
        let ctx = self.import_context(today);
        draft.recompute(&ctx);
        self.import.draft = Some(draft);
    }

    /// Starts a new draft or adds files to the open draft, then recomputes.
    pub fn start_or_add_import_draft(
        &mut self,
        inputs: Vec<FileInput>,
        today: Date,
    ) -> Vec<ImportFileId> {
        let mut draft = self.import.draft.take();
        let ctx = self.import_context(today);
        let added = match &mut draft {
            Some(existing) => existing.add_files(inputs, &ctx),
            None => {
                let fresh = ImportReview::new(inputs, &ctx);
                let ids = fresh.files.iter().map(|f| f.id).collect();
                draft = Some(fresh);
                ids
            }
        };
        self.import.draft = draft;
        added
    }

    /// Removes one file from the open draft and recomputes.
    pub fn remove_import_file(&mut self, file_id: ImportFileId, today: Date) -> bool {
        let Some(mut draft) = self.import.draft.take() else { return false };
        let ctx = self.import_context(today);
        let removed = draft.remove_file(file_id, &ctx);
        self.import.draft = Some(draft);
        removed
    }

    /// Applies one [`ReviewAction`] to the open draft and recomputes.
    pub fn step_import_draft(
        &mut self,
        action: ReviewAction,
        today: Date,
    ) -> Result<StepOutcome, ReviewError> {
        let Some(mut draft) = self.import.draft.take() else {
            return Err(ReviewError::RowNotFound(ImportRowId(0)));
        };
        let ctx = self.import_context(today);
        let result = draft.step(action, &ctx);
        self.import.draft = Some(draft);
        result
    }
}
