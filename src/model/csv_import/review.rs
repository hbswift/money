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
use super::categories::CategorySuggestion;
use super::classify::StatementKind;
use super::index::HandledIndex;
use super::index::collapse_whitespace_cow;
use super::index::excluded_imported_bills;
use super::index::excluded_imported_income;
use super::index::file_coverage;
use super::index::index_existing_rows;
use super::index::rebuild_rows_from_files;
use super::index::sync_rows_from_files as sync_rows_indexed;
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
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::transfers::match_transfers;
use super::types::FileRowError;
use super::types::ImportFile;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use crate::model::BillId;
use crate::model::Date;
use crate::model::Money;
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

    /// The display payee for `row`.
    pub fn display_payee<'a>(&'a self, row: &'a ReviewRow) -> &'a str {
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
        let existing = index_existing_rows(&self.files, &mut self.rows);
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
        self.overlapping_rows_collapsed =
            rebuild_rows_from_files(&self.files, &mut self.rows, &mut self.next_row_id, existing);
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

    fn sync_rows_from_files(&mut self) {
        self.overlapping_rows_collapsed =
            sync_rows_indexed(&self.files, &mut self.rows, &mut self.next_row_id);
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
        let handled_index = (!ctx.handled.is_empty()).then(|| {
            let wanted: HashSet<(SourceAccountId, Date, Money)> = self
                .rows
                .iter()
                .filter_map(|r| self.parsed(r).map(|p| (r.source_account, p.date, p.amount)))
                .collect();
            HandledIndex::build_for(ctx.handled, &wanted)
        });

        let mut settled: HashMap<ImportRowId, RowState> = HashMap::new();
        let mut prior_invalidation: HashMap<ImportRowId, InvalidationReason> = HashMap::new();
        let mut transfer_eligible: HashSet<ImportRowId> = HashSet::new();
        let mut has_existing_decision = false;

        // 1. Handled before, then 2. Zero amount.
        for row in &self.rows {
            let Some(parsed) = self.parsed(row) else { continue };
            if let Some(ref hi) = handled_index
                && !row.decision.allow_already_imported
            {
                let desc = collapse_whitespace_cow(&parsed.original_description);
                if let Some(h) = hi.nth_ref(row.source_account, parsed.date, parsed.amount, &desc, row.occurrence) {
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
            }
            if parsed.amount.is_zero() {
                settled.insert(row.id, RowState::Skipped(SkipReason::ZeroAmount));
                continue;
            }
            if matches!(
                row.decision.action,
                Some(
                    UserOutcome::Skip
                        | UserOutcome::UseExistingBill(_)
                        | UserOutcome::UseExistingReceipt(_)
                        | UserOutcome::UseScheduledIncome { .. }
                )
            ) {
                has_existing_decision = true;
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

        let coverage = (!ctx.handled.is_empty()).then(|| file_coverage(&self.files));
        let cov_slice = coverage.as_deref().unwrap_or(&[]);
        let mut excluded_bills_cache: Option<HashSet<BillId>> = None;
        let mut excluded_income_cache: Option<(HashSet<crate::model::ReceiptId>, HashSet<crate::model::schedules::ScheduledOrigin>)> = None;

        let mut locked_bills: HashSet<BillId> = HashSet::new();
        let mut locked_income: HashSet<IncomeCandidateKey> = HashSet::new();
        if has_existing_decision {
            let eb = excluded_bills_cache.get_or_insert_with(|| excluded_imported_bills(cov_slice, ctx));
            let (er, es) = excluded_income_cache.get_or_insert_with(|| excluded_imported_income(cov_slice, ctx));
            validate_existing_decisions(
                &self.files,
                &self.rows,
                ctx,
                eb,
                er,
                es,
                &mut locked_bills,
                &mut locked_income,
                &mut settled,
                &mut prior_invalidation,
            );
        }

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
        let mut bill_dups = if bill_dup_eligible.is_empty() || ctx.data.bills.is_empty() {
            HashMap::new()
        } else {
            let eb = excluded_bills_cache.get_or_insert_with(|| excluded_imported_bills(cov_slice, ctx));
            match_bill_duplicates(&self.files, &self.rows, &bill_dup_eligible, ctx, &locked_bills, eb)
        };
        let mut deposit_matches = if deposit_eligible.is_empty() {
            HashMap::new()
        } else {
            let (er, es) = excluded_income_cache.get_or_insert_with(|| excluded_imported_income(cov_slice, ctx));
            match_deposit_candidates(&self.files, &self.rows, &deposit_eligible, ctx, &locked_income, er, es)
        };

        // 6. Category & debt suggestions + final state assembly.
        // Pending rules apply to future imports only, never to other rows in this review.
        let cat_index = CategoryIndex::build(ctx.data, ctx.rules);
        let book = BookLookup::build(ctx);
        let mut merchant_keys: HashMap<&str, String> = HashMap::new();
        let mut bank_cats: HashMap<&str, CategorySuggestion> = HashMap::new();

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
                let (state, debt) = resolve_bill_state(
                    row, parsed, changed, dup_candidates, &cat_index, &book, &mut merchant_keys, &mut bank_cats,
                );
                row.state = state;
                row.debt = debt;
            }
        }
    }
}
