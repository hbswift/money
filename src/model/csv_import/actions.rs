//! Pure step function and disposition actions on [`ImportReview`].

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;

use super::layout::SourceKind;
use super::matching::MATCH_WINDOW_DAYS;
use super::matching::collect_income_candidates;
use super::parse::ParsedRow;
use super::preview::ReviewFilter;
use super::review::ImportReview;
use super::state::IncomeCandidate;
use super::state::IncomeCandidateKey;
use super::state::ReviewContext;
use super::state::ReviewReason;
use super::state::ReviewRow;
use super::state::RowBucket;
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::types::ImportRowId;
use crate::model::AccountId;
use crate::model::BillId;
use crate::model::CategoryId;
use crate::model::Date;
use crate::model::IncomeScheduleId;
use crate::model::ReceiptId;
use crate::model::schedules::ScheduledOrigin;

/// Every user edit on an [`ImportReview`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewAction {
    SetCategory { row: ImportRowId, category: CategoryId, remember_rule: bool },
    /// Apply a category to several selected rows; only rows waiting for a category or already
    /// Ready as a bill/refund change (Compare, Income?, and skipped rows are left alone).
    SetCategoryRows { rows: Vec<ImportRowId>, category: CategoryId },
    ApplyCategoryToMerchant {
        row: ImportRowId,
        category: CategoryId,
        filter: ReviewFilter,
        remember_rule: bool,
    },
    UseExistingBill { row: ImportRowId, bill: BillId },
    UseExistingReceipt { row: ImportRowId, receipt: ReceiptId },
    UseScheduledIncome { row: ImportRowId, schedule: IncomeScheduleId, nominal: Date },
    AddSeparately { row: ImportRowId },
    AddSkippedAsBill { row: ImportRowId, category: Option<CategoryId> },
    AddSkippedAsIncome { row: ImportRowId },
    ConfirmIncome { row: ImportRowId },
    RefuseIncome { row: ImportRowId },
    /// Skip one or several selected rows (already-skipped rows are left alone).
    Skip { rows: Vec<ImportRowId> },
    Restore { row: ImportRowId },
    SetDebt { row: ImportRowId, debt: Option<AccountId> },
    SetTags { rows: Vec<ImportRowId>, tags: Vec<String> },
    AddTag { rows: Vec<ImportRowId>, tag: String },
    RemoveTag { rows: Vec<ImportRowId>, tag: String },
    EditPayee { row: ImportRowId, payee: String },
    SetPendingRule { key: String, payee: String, category: CategoryId },
    RemovePendingRule { key: String },
}

/// Summary of how many rows an action changed and how many selected rows were left alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepOutcome {
    pub affected: usize,
    pub skipped: usize,
}

/// Why a [`ReviewAction`] was refused without mutating the review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewError {
    RowNotFound(ImportRowId),
    ZeroAmountRow,
    CategoryNotFound(CategoryId),
    CategoryArchived(CategoryId),
    BillNotMatching(BillId),
    BillAlreadyClaimed(BillId),
    ReceiptNotMatching(ReceiptId),
    IncomeAlreadyClaimed,
    ScheduleNotMatching,
    NotAnIncomeRow,
    TagsNotAllowedOnIncome,
    InvalidTag(String),
    DebtNotAllowedOnIncome,
    IneligibleDebt(AccountId),
    EmptyPayee,
}

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReviewError::RowNotFound(_) => f.write_str("Transaction row not found."),
            ReviewError::ZeroAmountRow => f.write_str("Zero-amount rows cannot be added."),
            ReviewError::CategoryNotFound(_) => f.write_str("Category no longer exists."),
            ReviewError::CategoryArchived(_) => f.write_str("Archived categories cannot be used."),
            ReviewError::BillNotMatching(_) => f.write_str("That bill no longer matches this row."),
            ReviewError::BillAlreadyClaimed(_) => f.write_str("Another row already uses that bill."),
            ReviewError::ReceiptNotMatching(_) => {
                f.write_str("That receipt no longer matches this deposit.")
            }
            ReviewError::IncomeAlreadyClaimed => {
                f.write_str("Another row already uses that income entry.")
            }
            ReviewError::ScheduleNotMatching => {
                f.write_str("That scheduled payment no longer matches this deposit.")
            }
            ReviewError::NotAnIncomeRow => {
                f.write_str("Only checking and savings deposits can be recorded as income.")
            }
            ReviewError::TagsNotAllowedOnIncome => {
                f.write_str("Tags are only available on purchases and refunds.")
            }
            ReviewError::InvalidTag(msg) => f.write_str(msg),
            ReviewError::DebtNotAllowedOnIncome => {
                f.write_str("Pays debt is only available on bills.")
            }
            ReviewError::IneligibleDebt(_) => {
                f.write_str("Choose an active mortgage, loan or other liability.")
            }
            ReviewError::EmptyPayee => f.write_str("Enter a payee name."),
        }
    }
}

impl std::error::Error for ReviewError {}

impl ImportReview {
    /// Applies one [`ReviewAction`] to the review, validates against `ctx`, and recomputes.
    pub fn step(
        &mut self,
        action: ReviewAction,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        match action {
            ReviewAction::SetCategory { row, category, remember_rule } => {
                self.step_set_category(row, category, None, remember_rule, ctx)
            }
            ReviewAction::SetCategoryRows { rows, category } => {
                self.step_set_category_rows(&rows, category, ctx)
            }
            ReviewAction::ApplyCategoryToMerchant { row, category, filter, remember_rule } => {
                self.step_set_category(row, category, Some(filter), remember_rule, ctx)
            }
            ReviewAction::UseExistingBill { row, bill } => {
                self.step_use_existing_bill(row, bill, ctx)
            }
            ReviewAction::UseExistingReceipt { row, receipt } => {
                self.step_use_existing_receipt(row, receipt, ctx)
            }
            ReviewAction::UseScheduledIncome { row, schedule, nominal } => {
                self.step_use_scheduled_income(row, schedule, nominal, ctx)
            }
            ReviewAction::AddSeparately { row } => self.step_add_separately(row, ctx),
            ReviewAction::AddSkippedAsBill { row, category } => {
                self.step_add_skipped_bill(row, category, ctx)
            }
            ReviewAction::AddSkippedAsIncome { row } => self.step_add_skipped_income(row, ctx),
            ReviewAction::ConfirmIncome { row } => self.step_confirm_income(row, ctx),
            ReviewAction::RefuseIncome { row } => self.step_skip_rows(&[row], ctx),
            ReviewAction::Skip { rows } => self.step_skip_rows(&rows, ctx),
            ReviewAction::Restore { row } => {
                let idx = self.find_row(row)?;
                let d = &mut self.rows[idx].decision;
                d.action = None;
                d.dismissed_bills.clear();
                d.dismissed_income.clear();
                d.allow_already_imported = false;
                d.allow_transfer_override = false;
                self.recompute(ctx);
                Ok(StepOutcome { affected: 1, skipped: 0 })
            }
            ReviewAction::SetDebt { row, debt } => self.step_set_debt(row, debt, ctx),
            ReviewAction::SetTags { rows, tags } => self.step_set_tags(&rows, &tags, ctx),
            ReviewAction::AddTag { rows, tag } => self.step_add_tag(&rows, &tag, ctx),
            ReviewAction::RemoveTag { rows, tag } => self.step_remove_tag(&rows, &tag),
            ReviewAction::EditPayee { row, payee } => self.step_edit_payee(row, &payee, ctx),
            ReviewAction::SetPendingRule { key, payee, category } => {
                self.step_set_pending_rule(key, payee, category, ctx)
            }
            ReviewAction::RemovePendingRule { key } => self.step_remove_pending_rule(&key, ctx),
        }
    }

    pub(crate) fn find_row(&self, id: ImportRowId) -> Result<usize, ReviewError> {
        self.rows.iter().position(|r| r.id == id).ok_or(ReviewError::RowNotFound(id))
    }

    /// Resolves a slice of row ids to unique indices in O(N + M), preserving input order.
    pub(crate) fn find_rows(&self, ids: &[ImportRowId]) -> Result<Vec<usize>, ReviewError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        if ids.len() == 1 {
            return Ok(vec![self.find_row(ids[0])?]);
        }
        let by_id: HashMap<ImportRowId, usize> =
            self.rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
        let mut seen = HashSet::with_capacity(ids.len());
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(&idx) = by_id.get(&id) else {
                return Err(ReviewError::RowNotFound(id));
            };
            if seen.insert(id) {
                out.push(idx);
            }
        }
        Ok(out)
    }

    fn step_skip_rows(
        &mut self,
        ids: &[ImportRowId],
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let indices = self.find_rows(ids)?;
        let mut affected = 0usize;
        let mut skipped = 0usize;
        for idx in indices {
            if self.rows[idx].state.bucket() == RowBucket::Skipped {
                skipped += 1;
            } else {
                self.rows[idx].decision.action = Some(UserOutcome::Skip);
                affected += 1;
            }
        }
        if affected > 0 {
            self.recompute(ctx);
        }
        Ok(StepOutcome { affected, skipped })
    }

    fn step_use_existing_bill(
        &mut self,
        row: ImportRowId,
        bill: BillId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        let Some(b) = ctx.data.bill(bill) else {
            return Err(ReviewError::BillNotMatching(bill));
        };
        if b.amount != parsed.amount || b.date.days_until(parsed.date).abs() > MATCH_WINDOW_DAYS {
            return Err(ReviewError::BillNotMatching(bill));
        }
        if self.rows.iter().any(|o| {
            o.id != row
                && matches!(o.decision.action, Some(UserOutcome::UseExistingBill(id)) if id == bill)
        }) {
            return Err(ReviewError::BillAlreadyClaimed(bill));
        }
        let r = &mut self.rows[idx];
        r.decision.dismissed_bills.retain(|&id| id != bill);
        r.decision.action = Some(UserOutcome::UseExistingBill(bill));
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn step_use_existing_receipt(
        &mut self,
        row: ImportRowId,
        receipt: ReceiptId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if !can_be_income(&self.rows[idx], parsed, ctx) {
            return Err(ReviewError::NotAnIncomeRow);
        }
        let Some(rec) = ctx.data.receipt(receipt) else {
            return Err(ReviewError::ReceiptNotMatching(receipt));
        };
        if rec.amount != -parsed.amount
            || rec.date.days_until(parsed.date).abs() > MATCH_WINDOW_DAYS
        {
            return Err(ReviewError::ReceiptNotMatching(receipt));
        }
        if self.rows.iter().any(|o| {
            o.id != row
                && matches!(
                    o.decision.action,
                    Some(UserOutcome::UseExistingReceipt(id)) if id == receipt
                )
        }) {
            return Err(ReviewError::IncomeAlreadyClaimed);
        }
        let r = &mut self.rows[idx];
        r.decision.dismissed_income.retain(|k| *k != IncomeCandidateKey::Receipt(receipt));
        clear_bill_extras(r);
        r.decision.action = Some(UserOutcome::UseExistingReceipt(receipt));
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn step_use_scheduled_income(
        &mut self,
        row: ImportRowId,
        schedule: IncomeScheduleId,
        nominal: Date,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if !can_be_income(&self.rows[idx], parsed, ctx) {
            return Err(ReviewError::NotAnIncomeRow);
        }
        let skey = IncomeCandidateKey::Schedule { schedule, nominal };
        if self.rows.iter().any(|o| {
            o.id != row
                && matches!(
                    o.decision.action,
                    Some(UserOutcome::UseScheduledIncome { schedule: s, nominal: n, .. })
                        if s == schedule && n == nominal
                )
        }) {
            return Err(ReviewError::IncomeAlreadyClaimed);
        }
        let income_amt = -parsed.amount;
        let row_date = parsed.date;
        let origin = ScheduledOrigin { schedule, nominal };
        let recorded = ctx.data.receipts.iter().any(|rec| {
            rec.scheduled_origin == Some(origin)
                && rec.amount == income_amt
                && rec.date.days_until(row_date).abs() <= MATCH_WINDOW_DAYS
        });
        let cands = collect_income_candidates(
            &self.files,
            ctx,
            row_date.add_days(-MATCH_WINDOW_DAYS),
            row_date.add_days(MATCH_WINDOW_DAYS),
            &HashSet::new(),
        );
        let is_held = cands.iter().any(|c| {
            matches!(c, IncomeCandidate::HeldScheduleMatch { schedule: s, nominal: n, amount, .. } if *s == schedule && *n == nominal && *amount == income_amt)
        });
        let is_upcoming = cands.iter().any(|c| {
            matches!(c, IncomeCandidate::UpcomingSchedule { schedule: s, nominal: n, amount, .. } if *s == schedule && *n == nominal && *amount == income_amt)
        });
        if !recorded && !is_held && !is_upcoming {
            return Err(ReviewError::ScheduleNotMatching);
        }
        let r = &mut self.rows[idx];
        r.decision.dismissed_income.retain(|k| *k != skey);
        clear_bill_extras(r);
        r.decision.action = Some(UserOutcome::UseScheduledIncome { schedule, nominal, held: is_held });
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn step_add_separately(
        &mut self,
        row: ImportRowId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if parsed.amount.is_zero() {
            return Err(ReviewError::ZeroAmountRow);
        }
        let is_inflow = can_be_income(&self.rows[idx], parsed, ctx);
        let r = &mut self.rows[idx];
        dismiss_current_candidates(r);
        match &r.state {
            RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. } => {
                clear_bill_extras(r);
                r.decision.action = Some(UserOutcome::Income);
            }
            RowState::Skipped(SkipReason::AlreadyImported { .. }) => {
                r.decision.allow_already_imported = true;
                r.decision.action = (!is_inflow).then_some(UserOutcome::AddSeparatelyAsBill);
            }
            RowState::Skipped(SkipReason::Transfer { .. }) => {
                r.decision.allow_transfer_override = true;
                r.decision.action = (!is_inflow).then_some(UserOutcome::AddSeparatelyAsBill);
            }
            _ => r.decision.action = Some(UserOutcome::AddSeparatelyAsBill),
        }
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn step_add_skipped_bill(
        &mut self,
        row: ImportRowId,
        category: Option<CategoryId>,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        if let Some(cat) = category {
            validate_active_category(ctx, cat)?;
        }
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if parsed.amount.is_zero() {
            return Err(ReviewError::ZeroAmountRow);
        }
        let r = &mut self.rows[idx];
        r.decision.allow_already_imported = true;
        r.decision.allow_transfer_override = true;
        r.decision.action = Some(match category {
            Some(cat) => UserOutcome::Bill { category: cat },
            None => UserOutcome::AddSeparatelyAsBill,
        });
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn step_add_skipped_income(
        &mut self,
        row: ImportRowId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if !can_be_income(&self.rows[idx], parsed, ctx) {
            return Err(ReviewError::NotAnIncomeRow);
        }
        let r = &mut self.rows[idx];
        r.decision.allow_already_imported = true;
        r.decision.allow_transfer_override = true;
        clear_bill_extras(r);
        r.decision.action = Some(UserOutcome::Income);
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn step_confirm_income(
        &mut self,
        row: ImportRowId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if !can_be_income(&self.rows[idx], parsed, ctx) {
            return Err(ReviewError::NotAnIncomeRow);
        }
        let r = &mut self.rows[idx];
        dismiss_current_candidates(r);
        clear_bill_extras(r);
        r.decision.action = Some(UserOutcome::Income);
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }
}

pub(crate) fn validate_active_category(
    ctx: &ReviewContext<'_>,
    id: CategoryId,
) -> Result<(), ReviewError> {
    let Some(cat) = ctx.data.category(id) else {
        return Err(ReviewError::CategoryNotFound(id));
    };
    if cat.archived {
        return Err(ReviewError::CategoryArchived(id));
    }
    Ok(())
}

fn can_be_income(row: &ReviewRow, parsed: &ParsedRow, ctx: &ReviewContext<'_>) -> bool {
    parsed.amount.is_negative()
        && matches!(
            ctx.source_kind(row.source_account),
            SourceKind::Checking | SourceKind::Savings
        )
}

fn clear_bill_extras(row: &mut ReviewRow) {
    row.decision.tags.clear();
    row.decision.debt = None;
}

pub(crate) fn dismiss_current_candidates(row: &mut ReviewRow) {
    match &row.state {
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            for c in candidates {
                if !row.decision.dismissed_bills.contains(&c.bill) {
                    row.decision.dismissed_bills.push(c.bill);
                }
            }
        }
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } => {
            for m in matches {
                let k = m.key();
                if !row.decision.dismissed_income.contains(&k) {
                    row.decision.dismissed_income.push(k);
                }
            }
        }
        _ => {}
    }
}
