//! Core CSV import review state machine: file overlap collapse and full recomputation.
//!
//! # Precedence
//! When a row could be several things, [`ImportReview::recompute`] runs in this exact order:
//! 1. **Handled before** (`SkipReason::AlreadyImported`)
//! 2. **Zero amount** (`SkipReason::ZeroAmount`)
//! 3. **Transfer or card payment** (`SkipReason::Transfer`, paired or clear one-sided card payment)
//! 4. **Possible duplicate of an existing bill** (`ReviewReason::PossibleDuplicate`)
//! 5. **Deposit on checking or savings** (`ReviewReason::Deposit`, compared with receipts and schedules)
//! 6. **Category suggestion** (merchant rule, then consistent past payee, then mapped bank category)

use std::collections::HashMap;
use std::collections::HashSet;

use serde::Deserialize;
use serde::Serialize;

use super::categories::CategoryIndex;
use super::classify::StatementKind;
use super::layout::SourceKind;
use super::matching::match_bill_duplicates;
use super::matching::match_deposit_candidates;
use super::parse::ParsedRow;
use super::parse::RowError;
use super::payee::tidy_payee_for_kind;
use super::recompute::BookLookup;
use super::recompute::is_deposit_row;
use super::recompute::resolve_bill_state;
use super::recompute::resolve_deposit_state;
use super::recompute::validate_existing_decisions;
use super::state::IncomeCandidateKey;
use super::state::InvalidationReason;
use super::state::ReviewContext;
use super::state::ReviewRow;
use super::state::RowDecision;
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::transfers::match_transfers;
use super::types::FileRowError;
use super::types::HandledIndex;
use super::types::ImportFile;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use crate::model::BillId;
use crate::model::payees;

/// Input file passed to [`ImportReview::new`] or [`ImportReview::add_files`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInput {
    pub name: String,
    pub source_account: SourceAccountId,
    pub rows: Vec<ParsedRow>,
    pub errors: Vec<FileRowError>,
}

/// The plain serializable CSV import review (draft) value.
///
/// Each file's parsed rows are stored once in `files`; `rows` stores only stable row ids,
/// `(file, row_index)` pointers, and explicit user decisions. Computed row states, debt links
/// and overlap counts are rebuilt on opening via [`ImportReview::normalize`] and
/// [`ImportReview::recompute`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportReview {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ImportFile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<ReviewRow>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pending_rules: Vec<MerchantRule>,
    pub next_file_id: u64,
    pub next_row_id: u64,
    #[serde(skip)]
    pub overlapping_rows_collapsed: usize,
    /// Monotonic counter incremented whenever this draft is recomputed, so virtualized lists
    /// invalidate even when the row count stays the same.
    #[serde(skip)]
    pub revision: u64,
}

impl PartialEq for ImportReview {
    fn eq(&self, other: &Self) -> bool {
        self.files == other.files
            && self.rows == other.rows
            && self.pending_rules == other.pending_rules
            && self.next_file_id == other.next_file_id
            && self.next_row_id == other.next_row_id
    }
}

impl Eq for ImportReview {}

impl ImportReview {
    /// Builds a new review from parsed files and evaluates every row against `ctx`.
    pub fn new(inputs: Vec<FileInput>, ctx: &ReviewContext<'_>) -> ImportReview {
        let mut review = ImportReview {
            files: Vec::new(),
            rows: Vec::new(),
            pending_rules: Vec::new(),
            next_file_id: 1,
            next_row_id: 1,
            overlapping_rows_collapsed: 0,
            revision: 0,
        };
        review.add_files(inputs, ctx);
        review
    }

    /// The parsed CSV row for `row`, stored once in `self.files`.
    pub fn parsed(&self, row: &ReviewRow) -> Option<&ParsedRow> {
        self.files.get(row.file_idx).and_then(|f| f.rows.get(row.row_index))
    }

    /// The display payee for `row` (user edit if any, otherwise the parsed tidied payee).
    pub fn display_payee<'a>(&'a self, row: &'a ReviewRow) -> &'a str {
        if let Some(edited) = row.decision.edited_payee.as_deref() {
            return edited;
        }
        self.parsed(row).map_or("", |p| p.payee.as_str())
    }

    /// Normalized merchant key (`payees::key`) for `row`.
    pub fn merchant_key(&self, row: &ReviewRow) -> String {
        payees::key(self.display_payee(row))
    }

    /// Stable row identity for `row`, derived from its source account and parsed row.
    pub fn row_identity(&self, row: &ReviewRow) -> Option<RowIdentity> {
        self.parsed(row).map(|p| RowIdentity::from_parsed(row.source_account, p))
    }

    /// Total number of unreadable CSV rows (distinct lines per file) across this draft.
    pub fn row_error_count(&self) -> usize {
        self.files.iter().map(ImportFile::error_row_count).sum()
    }

    /// Every unreadable CSV row reason across the draft's files, paired with its file name.
    pub fn row_errors(&self) -> Vec<RowError> {
        let cap: usize = self.files.iter().map(|f| f.errors.len()).sum();
        let mut out = Vec::with_capacity(cap);
        for f in &self.files {
            for e in &f.errors {
                out.push(RowError {
                    file: f.name.clone(),
                    line: e.line,
                    field: e.field.clone(),
                    reason: e.reason.clone(),
                });
            }
        }
        out
    }

    /// Restores ids, file indices and overlap invariants after loading from disk without
    /// dropping the user's decisions over dangling book links.
    pub fn normalize(&mut self) {
        let max_file = self.files.iter().map(|f| f.id.0).max().unwrap_or(0);
        self.next_file_id = self.next_file_id.max(max_file.saturating_add(1)).max(1);
        let mut seen_files = HashSet::with_capacity(self.files.len());
        for f in &mut self.files {
            if !seen_files.insert(f.id) {
                let fresh = ImportFileId(self.next_file_id);
                self.next_file_id = self.next_file_id.saturating_add(1);
                f.id = fresh;
                seen_files.insert(fresh);
            }
        }
        let max_row = self.rows.iter().map(|r| r.id.0).max().unwrap_or(0);
        self.next_row_id = self.next_row_id.max(max_row.saturating_add(1)).max(1);
        let mut seen_rows = HashSet::with_capacity(self.rows.len());
        for r in &mut self.rows {
            if !seen_rows.insert(r.id) {
                let fresh = ImportRowId(self.next_row_id);
                self.next_row_id = self.next_row_id.saturating_add(1);
                r.id = fresh;
                seen_rows.insert(fresh);
            }
        }
        self.sync_rows_from_files();
    }

    /// Removes `remove` files and adds `inputs` in one step, preserving row ids and user
    /// decisions on rows shared between removed and added files, then recomputes.
    pub fn replace_files(
        &mut self,
        remove: &[ImportFileId],
        inputs: Vec<FileInput>,
        ctx: &ReviewContext<'_>,
    ) -> Vec<ImportFileId> {
        let existing = self.index_existing_rows();
        if !remove.is_empty() {
            self.files.retain(|f| !remove.contains(&f.id));
        }
        let mut added = Vec::with_capacity(inputs.len());
        for mut input in inputs {
            let is_card = ctx.source_kind(input.source_account) == SourceKind::CreditCard;
            if is_card {
                for row in &mut input.rows {
                    if row.amount.is_negative()
                        && row.statement_kind != StatementKind::CardPayment
                        && row.statement_kind != StatementKind::Refund
                    {
                        row.payee = tidy_payee_for_kind(&row.original_description, None, true);
                    }
                }
            }
            let id = ImportFileId(self.next_file_id.max(1));
            self.next_file_id = id.0.saturating_add(1);
            self.files.push(ImportFile {
                id,
                name: input.name,
                source_account: input.source_account,
                rows: input.rows,
                errors: input.errors,
            });
            added.push(id);
        }
        self.rebuild_rows_from_files(existing);
        self.recompute(ctx);
        added
    }

    /// Adds parsed files, collapsing same-account overlaps while keeping existing row ids and
    /// user decisions intact, then recomputes.
    pub fn add_files(
        &mut self,
        inputs: Vec<FileInput>,
        ctx: &ReviewContext<'_>,
    ) -> Vec<ImportFileId> {
        self.replace_files(&[], inputs, ctx)
    }

    /// Removes one file, keeping rows still covered by remaining files of the same account and
    /// their decisions, then recomputes.
    pub fn remove_file(&mut self, file_id: ImportFileId, ctx: &ReviewContext<'_>) -> bool {
        if !self.files.iter().any(|f| f.id == file_id) {
            return false;
        }
        self.replace_files(&[file_id], Vec::new(), ctx);
        true
    }

    fn index_existing_rows(&mut self) -> HashMap<(RowIdentity, usize), ReviewRow> {
        let mut key_by_slot: HashMap<(ImportFileId, usize), (RowIdentity, usize)> = HashMap::new();
        for file in &self.files {
            let mut per_file_counts: HashMap<RowIdentity, usize> = HashMap::new();
            for (row_index, parsed) in file.rows.iter().enumerate() {
                let identity = RowIdentity::from_parsed(file.source_account, parsed);
                let occ = per_file_counts.entry(identity.clone()).or_insert(0);
                key_by_slot.insert((file.id, row_index), (identity, *occ));
                *occ += 1;
            }
        }
        let mut by_key = HashMap::with_capacity(self.rows.len());
        for row in self.rows.drain(..) {
            if let Some(key) = key_by_slot.get(&(row.file, row.row_index)) {
                by_key.entry(key.clone()).or_insert(row);
            }
        }
        by_key
    }

    fn sync_rows_from_files(&mut self) {
        let existing = self.index_existing_rows();
        self.rebuild_rows_from_files(existing);
    }

    fn rebuild_rows_from_files(
        &mut self,
        mut existing_by_key: HashMap<(RowIdentity, usize), ReviewRow>,
    ) {
        let mut target: HashMap<(RowIdentity, usize), (ImportFileId, usize, usize, bool)> =
            HashMap::new();
        let mut order: Vec<(RowIdentity, usize)> = Vec::new();
        let mut total_file_rows = 0usize;

        for (file_idx, file) in self.files.iter().enumerate() {
            let mut per_file_counts: HashMap<RowIdentity, usize> = HashMap::new();
            for (row_index, parsed) in file.rows.iter().enumerate() {
                total_file_rows += 1;
                let identity = RowIdentity::from_parsed(file.source_account, parsed);
                let occ = per_file_counts.entry(identity.clone()).or_insert(0);
                let key = (identity, *occ);
                *occ += 1;
                let has_cat = parsed.bank_category.is_some();

                match target.get_mut(&key) {
                    Some(slot) => {
                        if !slot.3 && has_cat {
                            *slot = (file.id, file_idx, row_index, true);
                        }
                    }
                    None => {
                        order.push(key.clone());
                        target.insert(key, (file.id, file_idx, row_index, has_cat));
                    }
                }
            }
        }

        for key in order {
            let Some((file_id, file_idx, row_index, _)) = target.remove(&key) else { continue };
            let (identity, occurrence) = key;
            let source_account = identity.source_account;
            if let Some(mut old) = existing_by_key.remove(&(identity, occurrence)) {
                old.file = file_id;
                old.file_idx = file_idx;
                old.row_index = row_index;
                old.source_account = source_account;
                old.occurrence = occurrence;
                self.rows.push(old);
            } else {
                let id = ImportRowId(self.next_row_id.max(1));
                self.next_row_id = id.0.saturating_add(1);
                self.rows.push(ReviewRow {
                    id,
                    file: file_id,
                    row_index,
                    decision: RowDecision::default(),
                    file_idx,
                    source_account,
                    occurrence,
                    state: RowState::default(),
                    debt: None,
                });
            }
        }
        self.overlapping_rows_collapsed = total_file_rows.saturating_sub(self.rows.len());
    }

    fn ensure_hydrated(&mut self) {
        let stale = self.rows.iter().any(|r| {
            self.files
                .get(r.file_idx)
                .is_none_or(|f| f.id != r.file || r.row_index >= f.rows.len() || r.source_account != f.source_account)
        });
        let missing = self.rows.is_empty() && self.files.iter().any(|f| !f.rows.is_empty());
        if stale || missing {
            self.sync_rows_from_files();
        }
    }

    /// Re-evaluates every row against `ctx`, keeping valid user decisions and returning
    /// invalidated ones to `ToReview { reason, changed: Some(..) }`.
    pub fn recompute(&mut self, ctx: &ReviewContext<'_>) {
        self.revision = self.revision.wrapping_add(1);
        self.ensure_hydrated();
        let handled_index = HandledIndex::build(ctx.handled);

        let mut settled: HashMap<ImportRowId, RowState> = HashMap::new();
        let mut prior_invalidation: HashMap<ImportRowId, InvalidationReason> = HashMap::new();
        let mut transfer_eligible: HashSet<ImportRowId> = HashSet::new();

        // 1. Handled before, then 2. Zero amount.
        for row in &self.rows {
            let Some(parsed) = self.parsed(row) else { continue };
            let Some(identity) = self.row_identity(row) else { continue };
            if let Some(h) = handled_index.nth(&identity, row.occurrence)
                && !row.decision.allow_already_imported
            {
                match row.decision.action {
                    None | Some(UserOutcome::Skip) => {
                        settled.insert(
                            row.id,
                            RowState::Skipped(SkipReason::AlreadyImported {
                                handled_on: h.handled_on,
                                previous_outcome: h.outcome.clone(),
                            }),
                        );
                        continue;
                    }
                    Some(_) => {
                        prior_invalidation.insert(row.id, InvalidationReason::RowNowAlreadyImported);
                    }
                }
            }
            if parsed.amount.is_zero() {
                settled.insert(row.id, RowState::Skipped(SkipReason::ZeroAmount));
                continue;
            }
            if !row.decision.allow_transfer_override
                && row.decision.action.is_none()
                && !prior_invalidation.contains_key(&row.id)
            {
                transfer_eligible.insert(row.id);
            }
        }

        // 3. Transfers and card payments.
        let transfer_pairs = match_transfers(&self.files, &self.rows, &transfer_eligible, ctx);
        for row in &self.rows {
            if settled.contains_key(&row.id) {
                continue;
            }
            let Some(parsed) = self.parsed(row) else { continue };
            if let Some(&(peer_id, peer_acct)) = transfer_pairs.get(&row.id) {
                settled.insert(
                    row.id,
                    RowState::Skipped(SkipReason::Transfer {
                        counterpart: Some(peer_id),
                        other_account: Some(peer_acct),
                    }),
                );
            } else if transfer_eligible.contains(&row.id)
                && parsed.statement_kind == StatementKind::CardPayment
            {
                settled.insert(
                    row.id,
                    RowState::Skipped(SkipReason::Transfer {
                        counterpart: None,
                        other_account: None,
                    }),
                );
            }
        }

        let mut locked_bills: HashSet<BillId> = HashSet::new();
        let mut locked_income: HashSet<IncomeCandidateKey> = HashSet::new();
        validate_existing_decisions(
            &self.files,
            &self.rows,
            ctx,
            &mut locked_bills,
            &mut locked_income,
            &mut settled,
            &mut prior_invalidation,
        );

        let mut bill_dup_eligible = Vec::new();
        let mut deposit_eligible = Vec::new();
        for (idx, row) in self.rows.iter().enumerate() {
            if settled.contains_key(&row.id) {
                continue;
            }
            let Some(parsed) = self.parsed(row) else { continue };
            if is_deposit_row(row, parsed, ctx) {
                deposit_eligible.push(idx);
            } else {
                bill_dup_eligible.push(idx);
            }
        }

        // 4. Possible duplicates of bills, and 5. Deposit matches.
        let mut bill_dups = match_bill_duplicates(
            &self.files,
            &self.rows,
            &bill_dup_eligible,
            ctx,
            &locked_bills,
        );
        let mut deposit_matches = match_deposit_candidates(
            &self.files,
            &self.rows,
            &deposit_eligible,
            ctx,
            &locked_income,
        );

        // 6. Category & debt suggestions + final state assembly.
        // Pending rules apply to future imports only, never to other rows in this review.
        let cat_index = CategoryIndex::build(ctx.data, ctx.rules);
        let book = BookLookup::build(ctx);

        for row in &mut self.rows {
            if let Some(st) = settled.remove(&row.id) {
                row.state = st;
                row.debt = None;
                continue;
            }
            let Some(parsed) = self.files.get(row.file_idx).and_then(|f| f.rows.get(row.row_index)) else {
                continue;
            };
            let changed = prior_invalidation.remove(&row.id);
            if is_deposit_row(row, parsed, ctx) {
                let matches = deposit_matches.remove(&row.id).unwrap_or_default();
                row.state = resolve_deposit_state(row, changed, matches);
                row.debt = None;
            } else {
                let dup_candidates = bill_dups.remove(&row.id).unwrap_or_default();
                let (state, debt) =
                    resolve_bill_state(row, parsed, changed, dup_candidates, &cat_index, &book);
                row.state = state;
                row.debt = debt;
            }
        }
    }
}
