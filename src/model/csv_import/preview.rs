//! Queries on [`ImportReview`]: filters, stat-bar counts, merchant groups, and posting preview.

use std::collections::HashMap;
use std::collections::HashSet;

use super::review::ImportReview;
use super::state::ReadyKind;
use super::state::ReviewContext;
use super::state::ReviewReason;
use super::state::ReviewRow;
use super::state::RowBucket;
use super::state::RowState;
use super::state::SkipReason;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::SourceAccountId;
use crate::model::Money;
use crate::model::payees;

/// Shared Transactions/Merchants filter state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReviewFilter {
    pub account: Option<SourceAccountId>,
    pub bucket: Option<RowBucket>,
}

/// Counts for the stat bar (scoped by account filter, across all buckets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusCounts {
    pub all: usize,
    pub ready: usize,
    pub to_review: usize,
    pub skipped: usize,
}

/// One merchant group for the Merchants view (grouped by `payees::key` across accounts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerchantGroup {
    pub key: String,
    pub payee: String,
    pub rows: Vec<ImportRowId>,
    pub total: Money,
    pub ready: usize,
    pub to_review: usize,
    pub skipped: usize,
    pub refunds: usize,
    pub is_other_activity: bool,
}

/// Skipped rows broken down by reason for the posting preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedBreakdown {
    pub duplicate: usize,
    pub transfer: usize,
    pub in_book: usize,
    pub user_skipped: usize,
    pub zero_amount: usize,
}

impl SkippedBreakdown {
    pub fn total(&self) -> usize {
        self.duplicate + self.transfer + self.in_book + self.user_skipped + self.zero_amount
    }
}

/// Exact posting preview across the whole import, in cents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostingPreview {
    pub bills: usize,
    pub bills_total: Money,
    pub refunds: usize,
    pub refunds_total: Money,
    pub spending_added: Money,
    pub receipts: usize,
    pub income_added: Money,
    pub entries: usize,
    pub skipped: SkippedBreakdown,
    pub to_review: usize,
    pub rules: Vec<MerchantRule>,
}

impl PostingPreview {
    /// True when nothing is left To review and at least one row is new (not already imported or
    /// zero-amount), so decisions such as Use existing or Skip can be saved and remembered.
    pub fn can_post(&self) -> bool {
        self.to_review == 0
            && (self.entries > 0
                || self.skipped.in_book > 0
                || self.skipped.user_skipped > 0
                || self.skipped.transfer > 0)
    }
}

impl ImportReview {
    pub fn row(&self, id: ImportRowId) -> Option<&ReviewRow> {
        self.rows.iter().find(|r| r.id == id)
    }

    pub fn counts(&self, account: Option<SourceAccountId>) -> StatusCounts {
        let mut counts = StatusCounts::default();
        for r in &self.rows {
            if account.is_some_and(|a| r.source_account != a) {
                continue;
            }
            counts.all += 1;
            match r.state.bucket() {
                RowBucket::Ready => counts.ready += 1,
                RowBucket::ToReview => counts.to_review += 1,
                RowBucket::Skipped => counts.skipped += 1,
            }
        }
        counts
    }

    pub fn filtered_rows(&self, filter: &ReviewFilter) -> Vec<&ReviewRow> {
        let mut out: Vec<&ReviewRow> = self
            .rows
            .iter()
            .filter(|r| filter.account.is_none_or(|a| r.source_account == a))
            .filter(|r| filter.bucket.is_none_or(|b| r.state.bucket() == b))
            .collect();
        out.sort_by(|a, b| {
            let pa = self.parsed(a);
            let pb = self.parsed(b);
            pb.map(|p| p.date)
                .cmp(&pa.map(|p| p.date))
                .then_with(|| a.source_account.cmp(&b.source_account))
                .then_with(|| pa.map(|p| p.line).cmp(&pb.map(|p| p.line)))
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    /// Matching merchant rows in `filter` waiting for a category alongside `row_id`.
    /// Split rows are never included in bulk or merchant-wide category application.
    pub fn matching_merchant_rows(
        &self,
        row_id: ImportRowId,
        filter: &ReviewFilter,
    ) -> Vec<ImportRowId> {
        let Some(target) = self.row(row_id) else {
            return Vec::new();
        };
        if !is_category_review(&target.state)
            || matches!(target.decision.action, Some(super::state::UserOutcome::Split { .. }))
        {
            return Vec::new();
        }
        let target_key = self.merchant_key(target);
        if target_key.is_empty() {
            return vec![row_id];
        }
        let mut ids: Vec<ImportRowId> = self
            .filtered_rows(filter)
            .into_iter()
            .filter(|r| {
                self.merchant_key(r) == target_key
                    && is_category_review(&r.state)
                    && !matches!(r.decision.action, Some(super::state::UserOutcome::Split { .. }))
            })
            .map(|r| r.id)
            .collect();
        if !ids.contains(&row_id) {
            ids.insert(0, row_id);
        }
        ids
    }

    /// Groups visible rows by `payees::key` across accounts for the Merchants view in O(N log N).
    pub fn merchant_groups(&self, filter: &ReviewFilter) -> Vec<MerchantGroup> {
        struct Accum {
            group: MerchantGroup,
            active_sum: Money,
            all_sum: Money,
            all_transfers: bool,
            transfer_sum: Money,
            seen_transfers: HashSet<ImportRowId>,
        }

        let mut by_key: HashMap<(bool, String), Accum> = HashMap::new();
        let mut order: Vec<(bool, String)> = Vec::new();
        for row in self.filtered_rows(filter) {
            let Some(parsed) = self.parsed(row) else { continue };
            let other = is_other_activity(&row.state);
            let k = row.merchant_key(parsed);
            let gkey = (other, k.clone());
            let acc = by_key.entry(gkey.clone()).or_insert_with(|| {
                order.push(gkey);
                Accum {
                    group: MerchantGroup {
                        key: k,
                        payee: row.display_payee(parsed).to_owned(),
                        rows: Vec::new(),
                        total: Money::ZERO,
                        ready: 0,
                        to_review: 0,
                        skipped: 0,
                        refunds: 0,
                        is_other_activity: other,
                    },
                    active_sum: Money::ZERO,
                    all_sum: Money::ZERO,
                    all_transfers: true,
                    transfer_sum: Money::ZERO,
                    seen_transfers: HashSet::new(),
                }
            });
            acc.group.rows.push(row.id);
            let signed = if row.is_income_row() { -parsed.amount } else { parsed.amount };
            acc.all_sum += signed;
            if let RowState::Skipped(SkipReason::Transfer { counterpart, .. }) = row.state {
                if acc.seen_transfers.insert(row.id) {
                    acc.transfer_sum += parsed.amount.abs();
                    if let Some(peer) = counterpart {
                        acc.seen_transfers.insert(peer);
                    }
                }
            } else {
                acc.all_transfers = false;
            }
            match row.state.bucket() {
                RowBucket::Ready => {
                    acc.group.ready += 1;
                    acc.active_sum += signed;
                }
                RowBucket::ToReview => {
                    acc.group.to_review += 1;
                    acc.active_sum += signed;
                }
                RowBucket::Skipped => {
                    acc.group.skipped += 1;
                }
            }
            if matches!(row.state, RowState::Ready(ReadyKind::Bill { is_refund: true, .. }))
                || (parsed.amount.is_negative() && !row.is_income_row() && !other)
            {
                acc.group.refunds += 1;
            }
        }
        let mut groups: Vec<MerchantGroup> = order
            .into_iter()
            .filter_map(|k| {
                let mut acc = by_key.remove(&k)?;
                acc.group.total = if acc.all_transfers && !acc.group.rows.is_empty() {
                    acc.transfer_sum
                } else if acc.group.skipped == acc.group.rows.len() {
                    acc.all_sum
                } else {
                    acc.active_sum
                };
                Some(acc.group)
            })
            .collect();
        groups.sort_by_key(|a| a.is_other_activity);
        groups
    }

    /// Pending rules from this review whose category is active and differs from saved rules.
    pub fn effective_pending_rules(&self, ctx: &ReviewContext<'_>) -> Vec<MerchantRule> {
        let mut out: Vec<MerchantRule> = Vec::new();
        for r in &self.pending_rules {
            let k = payees::key(&r.key);
            if k.is_empty() || !ctx.data.category(r.category).is_some_and(|c| !c.archived) {
                continue;
            }
            if ctx.rules.iter().any(|s| payees::key(&s.key) == k && s.category == r.category) {
                continue;
            }
            if let Some(prev) = out.iter_mut().find(|o| payees::key(&o.key) == k) {
                *prev = r.clone();
            } else {
                out.push(r.clone());
            }
        }
        out
    }

    /// Exact posting preview across all files and accounts in cents.
    pub fn posting_preview(&self, ctx: &ReviewContext<'_>) -> PostingPreview {
        let mut p = PostingPreview::default();
        for row in &self.rows {
            let Some(parsed) = self.parsed(row) else { continue };
            match &row.state {
                RowState::Ready(ReadyKind::Bill { .. }) => {
                    p.entries += 1;
                    if parsed.amount.is_negative() {
                        p.refunds += 1;
                        p.refunds_total += parsed.amount;
                    } else {
                        p.bills += 1;
                        p.bills_total += parsed.amount;
                    }
                    p.spending_added += parsed.amount;
                }
                RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. }) => {
                    p.entries += 1;
                    p.receipts += 1;
                    p.income_added += -parsed.amount;
                }
                RowState::ToReview { .. } => p.to_review += 1,
                RowState::Skipped(reason) => match reason {
                    SkipReason::AlreadyImported { .. } => p.skipped.duplicate += 1,
                    SkipReason::Transfer { .. } => p.skipped.transfer += 1,
                    SkipReason::MatchedExistingBill(_)
                    | SkipReason::MatchedExistingReceipt(_)
                    | SkipReason::MatchedScheduledIncome { .. }
                    | SkipReason::SettleHeldSchedule { .. } => p.skipped.in_book += 1,
                    SkipReason::UserSkipped => p.skipped.user_skipped += 1,
                    SkipReason::ZeroAmount => p.skipped.zero_amount += 1,
                },
            }
        }
        p.rules = self.effective_pending_rules(ctx);
        p
    }
}

pub(crate) fn is_category_review(state: &RowState) -> bool {
    matches!(
        state,
        RowState::ToReview {
            reason: ReviewReason::NeedsCategory { .. }
                | ReviewReason::ConflictingHistory { .. }
                | ReviewReason::UnclearTransfer,
            ..
        }
    )
}

fn is_other_activity(state: &RowState) -> bool {
    matches!(
        state,
        RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. })
            | RowState::ToReview {
                reason: ReviewReason::PossibleDuplicate { .. } | ReviewReason::Deposit { .. },
                ..
            }
            | RowState::Skipped(
                SkipReason::AlreadyImported { .. }
                    | SkipReason::Transfer { .. }
                    | SkipReason::MatchedExistingBill(_)
                    | SkipReason::MatchedExistingReceipt(_)
                    | SkipReason::MatchedScheduledIncome { .. }
                    | SkipReason::SettleHeldSchedule { .. }
            )
    )
}
