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
use super::payee::tidy_payee_for_kind;
use super::recompute::BookLookup;
use super::recompute::is_deposit_row;
use super::recompute::resolve_bill_state;
use super::recompute::resolve_deposit_state;
use super::recompute::validate_existing_decisions;
use super::state::IncomeCandidateKey;
use super::state::InvalidationReason;
use super::state::ReviewContext;
use super::state::ReviewReason;
use super::state::ReviewRow;
use super::state::RowDecision;
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::transfers::match_transfers;
use super::types::HandledRow;
use super::types::ImportFile;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use crate::model::BillId;

/// Input file passed to [`ImportReview::new`] or [`ImportReview::add_files`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInput {
    pub name: String,
    pub source_account: SourceAccountId,
    pub rows: Vec<ParsedRow>,
}

/// The plain serializable CSV import review (draft) value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReview {
    pub files: Vec<ImportFile>,
    pub rows: Vec<ReviewRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_rules: Vec<MerchantRule>,
    #[serde(default)]
    pub overlapping_rows_collapsed: usize,
    pub next_file_id: u64,
    pub next_row_id: u64,
}

impl ImportReview {
    /// Builds a new review from parsed files and evaluates every row against `ctx`.
    pub fn new(inputs: Vec<FileInput>, ctx: &ReviewContext<'_>) -> ImportReview {
        let mut review = ImportReview {
            files: Vec::new(),
            rows: Vec::new(),
            pending_rules: Vec::new(),
            overlapping_rows_collapsed: 0,
            next_file_id: 1,
            next_row_id: 1,
        };
        review.add_files(inputs, ctx);
        review
    }

    /// Adds parsed files, collapsing same-account overlaps while keeping existing row ids and
    /// user decisions intact, then recomputes.
    pub fn add_files(
        &mut self,
        inputs: Vec<FileInput>,
        ctx: &ReviewContext<'_>,
    ) -> Vec<ImportFileId> {
        let mut added = Vec::with_capacity(inputs.len());
        for input in inputs {
            let id = ImportFileId(self.next_file_id.max(1));
            self.next_file_id = id.0 + 1;
            self.files.push(ImportFile {
                id,
                name: input.name,
                source_account: input.source_account,
                rows: input.rows,
            });
            added.push(id);
        }
        self.sync_rows_from_files(ctx);
        self.recompute(ctx);
        added
    }

    /// Removes one file, keeping rows still covered by remaining files of the same account and
    /// their decisions, then recomputes.
    pub fn remove_file(&mut self, file_id: ImportFileId, ctx: &ReviewContext<'_>) -> bool {
        let before = self.files.len();
        self.files.retain(|f| f.id != file_id);
        if self.files.len() == before {
            return false;
        }
        self.sync_rows_from_files(ctx);
        self.recompute(ctx);
        true
    }

    fn sync_rows_from_files(&mut self, ctx: &ReviewContext<'_>) {
        let mut target: HashMap<(RowIdentity, usize), (ImportFileId, ParsedRow)> = HashMap::new();
        let mut order: Vec<(RowIdentity, usize)> = Vec::new();
        let mut total_file_rows = 0usize;

        for file in &self.files {
            let mut per_file_counts: HashMap<RowIdentity, usize> = HashMap::new();
            let is_card = ctx.source_kind(file.source_account) == SourceKind::CreditCard;
            for parsed in &file.rows {
                total_file_rows += 1;
                let identity = RowIdentity::from_parsed(file.source_account, parsed);
                let occ = per_file_counts.entry(identity.clone()).or_insert(0);
                let key = (identity, *occ);
                *occ += 1;

                let mut row_copy = parsed.clone();
                if is_card
                    && row_copy.amount.is_negative()
                    && row_copy.statement_kind != StatementKind::CardPayment
                    && row_copy.statement_kind != StatementKind::Refund
                {
                    row_copy.payee = tidy_payee_for_kind(&row_copy.original_description, None, true);
                }

                match target.get_mut(&key) {
                    Some((_, existing)) => {
                        if existing.bank_category.is_none() && row_copy.bank_category.is_some() {
                            existing.bank_category = row_copy.bank_category;
                        }
                    }
                    None => {
                        order.push(key.clone());
                        target.insert(key, (file.id, row_copy));
                    }
                }
            }
        }

        let mut existing_by_key: HashMap<(RowIdentity, usize), ReviewRow> = self
            .rows
            .drain(..)
            .map(|r| ((r.identity.clone(), r.occurrence), r))
            .collect();

        for key in order {
            let Some((file_id, parsed)) = target.remove(&key) else { continue };
            if let Some(mut old) = existing_by_key.remove(&key) {
                old.file = file_id;
                old.parsed = parsed;
                self.rows.push(old);
            } else {
                let id = ImportRowId(self.next_row_id.max(1));
                self.next_row_id = id.0 + 1;
                let (identity, occurrence) = key;
                let source_account = identity.source_account;
                self.rows.push(ReviewRow {
                    id,
                    file: file_id,
                    source_account,
                    identity,
                    occurrence,
                    parsed,
                    state: RowState::ToReview {
                        reason: ReviewReason::NeedsCategory { hint: None },
                        changed: None,
                    },
                    debt: None,
                    decision: RowDecision::default(),
                });
            }
        }
        self.overlapping_rows_collapsed = total_file_rows.saturating_sub(self.rows.len());
    }

    /// Re-evaluates every row against `ctx`, keeping valid user decisions and returning
    /// invalidated ones to `ToReview { reason, changed: Some(..) }`.
    pub fn recompute(&mut self, ctx: &ReviewContext<'_>) {
        let mut handled_by_id: HashMap<&RowIdentity, Vec<&HandledRow>> = HashMap::new();
        for h in ctx.handled {
            handled_by_id.entry(&h.identity).or_default().push(h);
        }
        for list in handled_by_id.values_mut() {
            list.sort_by_key(|h| h.handled_on);
        }

        let mut settled: HashMap<ImportRowId, RowState> = HashMap::new();
        let mut prior_invalidation: HashMap<ImportRowId, InvalidationReason> = HashMap::new();
        let mut transfer_eligible: HashSet<ImportRowId> = HashSet::new();

        // 1. Handled before, then 2. Zero amount.
        for row in &self.rows {
            if let Some(list) = handled_by_id.get(&row.identity)
                && row.occurrence < list.len()
                && !row.decision.allow_already_imported
            {
                let h = list[row.occurrence];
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
            if row.parsed.amount.is_zero() {
                settled.insert(row.id, RowState::Skipped(SkipReason::ZeroAmount));
                continue;
            }
            if !row.decision.allow_transfer_override
                && !matches!(row.decision.action, Some(UserOutcome::Skip))
                && !prior_invalidation.contains_key(&row.id)
            {
                transfer_eligible.insert(row.id);
            }
        }

        // 3. Transfers and card payments.
        let transfer_pairs = match_transfers(&self.rows, &transfer_eligible);
        for row in &self.rows {
            if settled.contains_key(&row.id) {
                continue;
            }
            if let Some(&(peer_id, peer_acct)) = transfer_pairs.get(&row.id) {
                settled.insert(
                    row.id,
                    RowState::Skipped(SkipReason::Transfer {
                        counterpart: Some(peer_id),
                        other_account: Some(peer_acct),
                    }),
                );
            } else if transfer_eligible.contains(&row.id)
                && row.parsed.statement_kind == StatementKind::CardPayment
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
            if is_deposit_row(row, ctx) {
                deposit_eligible.push(idx);
            } else {
                bill_dup_eligible.push(idx);
            }
        }

        // 4. Possible duplicates of bills, and 5. Deposit matches.
        let mut bill_dups =
            match_bill_duplicates(&self.rows, &bill_dup_eligible, &self.files, ctx, &locked_bills);
        let mut deposit_matches = match_deposit_candidates(
            &self.rows,
            &deposit_eligible,
            &self.files,
            ctx,
            &locked_income,
        );

        // 6. Category & debt suggestions + final state assembly.
        let cat_index = CategoryIndex::build(ctx.data, ctx.rules, &self.pending_rules);
        let book = BookLookup::build(ctx);

        for row in &mut self.rows {
            if let Some(st) = settled.remove(&row.id) {
                row.state = st;
                row.debt = None;
                continue;
            }
            let changed = prior_invalidation.remove(&row.id);
            if is_deposit_row(row, ctx) {
                let matches = deposit_matches.remove(&row.id).unwrap_or_default();
                row.state = resolve_deposit_state(row, changed, matches);
                row.debt = None;
            } else {
                let dup_candidates = bill_dups.remove(&row.id).unwrap_or_default();
                let (state, debt) =
                    resolve_bill_state(row, changed, dup_candidates, &cat_index, &book);
                row.state = state;
                row.debt = debt;
            }
        }
    }
}
