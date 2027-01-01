//! Category, Pays-debt, tag, payee-edit, and pending-rule actions on [`ImportReview`].

use std::collections::HashSet;

use super::actions::ReviewError;
use super::actions::StepOutcome;
use super::actions::can_be_income;
use super::actions::clear_bill_extras;
use super::actions::dismiss_current_candidates;
use super::actions::validate_active_category;
use super::preview::ReviewFilter;
use super::preview::is_category_review;
use super::review::ImportReview;
use super::split::DraftSplitLine;
use super::state::DebtDecision;
use super::state::InvalidationReason;
use super::state::ReadyKind;
use super::state::ReviewContext;
use super::state::ReviewRow;
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::types::ImportRowId;
use super::types::MerchantRule;
use crate::model::AccountId;
use crate::model::CategoryId;
use crate::model::payees;
use crate::model::tags;

impl ImportReview {
    pub(crate) fn step_set_category(
        &mut self,
        row: ImportRowId,
        category: CategoryId,
        merchant_filter: Option<ReviewFilter>,
        remember_rule: bool,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        validate_active_category(ctx, category)?;
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if parsed.amount.is_zero() {
            return Err(ReviewError::ZeroAmountRow);
        }
        let key = self.rows[idx].merchant_key(parsed);
        let payee = self.rows[idx].display_payee(parsed).to_owned();
        let targets = match merchant_filter {
            Some(filter) => {
                let mut list = self.matching_merchant_rows(row, &filter);
                if list.is_empty() {
                    list.push(row);
                }
                list
            }
            None => vec![row],
        };
        let indices = self.find_rows(&targets)?;
        let mut affected = 0usize;
        for ti in indices {
            let zero = self.parsed(&self.rows[ti]).is_none_or(|p| p.amount.is_zero());
            if !zero {
                apply_category_to_row(&mut self.rows[ti], category);
                affected += 1;
            }
        }
        self.update_rule_choice(&key, &payee, category, remember_rule);
        self.recompute(ctx);
        Ok(StepOutcome { affected, skipped: 0 })
    }

    /// Sets or updates a split on a single purchase or refund row (unfinished splits are kept
    /// in the draft as `ToReview`; never saves a merchant rule).
    pub(crate) fn step_set_split(
        &mut self,
        row: ImportRowId,
        lines: Vec<DraftSplitLine>,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        if parsed.amount.is_zero() {
            return Err(ReviewError::ZeroAmountRow);
        }
        let amt = parsed.amount;
        let r = &mut self.rows[idx];
        dismiss_current_candidates(r);
        match &r.state {
            RowState::Skipped(SkipReason::AlreadyImported { .. })
            | RowState::ToReview { changed: Some(InvalidationReason::RowNowAlreadyImported), .. } => {
                r.decision.allow_already_imported = true;
            }
            RowState::Skipped(SkipReason::Transfer { .. }) => {
                r.decision.allow_transfer_override = true;
            }
            _ => {}
        }
        r.decision.before_skip = None;
        r.decision.action = if lines.is_empty() {
            None
        } else if lines.len() == 1
            && let Some(cat) = lines[0].category
            && lines[0].amount == Some(amt)
            && ctx.data.category(cat).is_some_and(|c| !c.archived)
        {
            Some(UserOutcome::Bill { category: cat })
        } else {
            Some(UserOutcome::Split { lines })
        };
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    /// Removes a split on a single row so it returns to ordinary single-category review.
    /// A checking/savings inflow previously added as a refund stays a refund waiting for a
    /// category rather than bouncing back to `Income?`.
    pub(crate) fn step_clear_split(
        &mut self,
        row: ImportRowId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let is_inflow = self.parsed(&self.rows[idx]).is_some_and(|p| can_be_income(&self.rows[idx], p, ctx));
        if matches!(self.rows[idx].decision.action, Some(UserOutcome::Split { .. })) {
            self.rows[idx].decision.action = is_inflow.then_some(UserOutcome::AddSeparatelyAsBill);
            self.recompute(ctx);
            return Ok(StepOutcome { affected: 1, skipped: 0 });
        }
        Ok(StepOutcome::default())
    }

    /// Bulk category assignment over selected rows: only rows waiting for a category or already
    /// Ready as a bill/refund are changed; Compare, Income?, and skipped rows are left alone.
    pub(crate) fn step_set_category_rows(
        &mut self,
        rows: &[ImportRowId],
        category: CategoryId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        validate_active_category(ctx, category)?;
        let indices = self.find_rows(rows)?;
        let mut affected = 0usize;
        let mut skipped = 0usize;
        for idx in indices {
            let zero = self.parsed(&self.rows[idx]).is_none_or(|p| p.amount.is_zero());
            let r = &mut self.rows[idx];
            let eligible = !zero
                && !matches!(r.decision.action, Some(UserOutcome::Split { .. }))
                && (is_category_review(&r.state)
                    || matches!(r.state, RowState::Ready(ReadyKind::Bill { .. })));
            if eligible {
                r.decision.before_skip = None;
                r.decision.action = Some(UserOutcome::Bill { category });
                affected += 1;
            } else {
                skipped += 1;
            }
        }
        if affected > 0 {
            self.recompute(ctx);
        }
        Ok(StepOutcome { affected, skipped })
    }

    pub(crate) fn step_set_debt(
        &mut self,
        row: ImportRowId,
        debt: Option<AccountId>,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let parsed = self.parsed(&self.rows[idx]).ok_or(ReviewError::RowNotFound(row))?;
        let kind = ctx.source_kind(self.rows[idx].source_account);
        if !self.rows[idx].allows_debt(parsed, kind) {
            return Err(ReviewError::DebtNotAllowedOnIncome);
        }
        if let Some(aid) = debt
            && !ctx.data.payable_debts().iter().any(|a| a.id == aid)
        {
            return Err(ReviewError::IneligibleDebt(aid));
        }
        self.rows[idx].decision.debt = match debt {
            Some(aid) => Some(DebtDecision::Set(aid)),
            None => Some(DebtDecision::Cleared),
        };
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    pub(crate) fn step_set_tags(
        &mut self,
        rows: &[ImportRowId],
        raw: &[String],
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let tidied = tidy_and_spell_tags(ctx, raw)?;
        let indices = self.validate_tag_targets(rows, ctx)?;
        for &idx in &indices {
            self.rows[idx].decision.tags = tidied.clone();
        }
        Ok(StepOutcome { affected: indices.len(), skipped: 0 })
    }

    pub(crate) fn step_add_tag(
        &mut self,
        rows: &[ImportRowId],
        raw: &str,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let Some(clean) = tags::tidy_tag(raw).map_err(ReviewError::InvalidTag)? else {
            return Ok(StepOutcome::default());
        };
        let spelled = ctx.data.tag_spellings(vec![clean]).into_iter().next().unwrap_or_default();
        let key = tags::tag_key(&spelled);
        let indices = self.validate_tag_targets(rows, ctx)?;
        let mut affected = 0usize;
        for idx in indices {
            let list = &mut self.rows[idx].decision.tags;
            if !list.iter().any(|t| tags::tag_key(t) == key) {
                list.push(spelled.clone());
                affected += 1;
            }
        }
        Ok(StepOutcome { affected, skipped: 0 })
    }

    pub(crate) fn step_remove_tag(
        &mut self,
        rows: &[ImportRowId],
        raw: &str,
    ) -> Result<StepOutcome, ReviewError> {
        let key = tags::tag_key(raw);
        let indices = self.find_rows(rows)?;
        let mut affected = 0usize;
        for idx in indices {
            let before = self.rows[idx].decision.tags.len();
            self.rows[idx].decision.tags.retain(|t| tags::tag_key(t) != key);
            affected += usize::from(self.rows[idx].decision.tags.len() != before);
        }
        Ok(StepOutcome { affected, skipped: 0 })
    }

    pub(crate) fn step_remove_pending_rule(
        &mut self,
        key: &str,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let norm = payees::key(key);
        let before = self.pending_rules.len();
        self.pending_rules.retain(|r| payees::key(&r.key) != norm);
        self.recompute(ctx);
        Ok(StepOutcome {
            affected: usize::from(self.pending_rules.len() != before),
            skipped: 0,
        })
    }

    pub(crate) fn step_add_skipped_bill(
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
        r.decision.before_skip = None;
        r.decision.action = Some(match category {
            Some(cat) => UserOutcome::Bill { category: cat },
            None => UserOutcome::AddSeparatelyAsBill,
        });
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    pub(crate) fn step_add_skipped_income(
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
        r.decision.before_skip = None;
        r.decision.action = Some(UserOutcome::Income);
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    pub(crate) fn step_confirm_income(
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
        r.decision.before_skip = None;
        r.decision.action = Some(UserOutcome::Income);
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1, skipped: 0 })
    }

    fn validate_tag_targets(
        &self,
        ids: &[ImportRowId],
        ctx: &ReviewContext<'_>,
    ) -> Result<Vec<usize>, ReviewError> {
        let indices = self.find_rows(ids)?;
        for &idx in &indices {
            let parsed = self
                .parsed(&self.rows[idx])
                .ok_or(ReviewError::RowNotFound(self.rows[idx].id))?;
            let kind = ctx.source_kind(self.rows[idx].source_account);
            if !self.rows[idx].allows_tags(parsed, kind) {
                return Err(ReviewError::TagsNotAllowedOnIncome);
            }
        }
        Ok(indices)
    }

    pub(crate) fn update_rule_choice(
        &mut self,
        key: &str,
        payee: &str,
        category: CategoryId,
        remember: bool,
    ) {
        if remember && !key.is_empty() {
            self.upsert_pending_rule(key.to_owned(), payee.to_owned(), category);
        }
    }

    pub(crate) fn upsert_pending_rule(&mut self, key: String, payee: String, category: CategoryId) {
        if let Some(rule) = self.pending_rules.iter_mut().find(|r| payees::key(&r.key) == key) {
            rule.payee = payee;
            rule.category = category;
        } else {
            self.pending_rules.push(MerchantRule { key, payee, category });
        }
    }
}

fn apply_category_to_row(row: &mut ReviewRow, category: CategoryId) {
    dismiss_current_candidates(row);
    match &row.state {
        RowState::Skipped(SkipReason::AlreadyImported { .. }) => {
            row.decision.allow_already_imported = true;
        }
        RowState::Skipped(SkipReason::Transfer { .. }) => {
            row.decision.allow_transfer_override = true;
        }
        _ => {}
    }
    row.decision.before_skip = None;
    row.decision.action = Some(UserOutcome::Bill { category });
}

fn tidy_and_spell_tags(ctx: &ReviewContext<'_>, raw: &[String]) -> Result<Vec<String>, ReviewError> {
    let mut cleaned = Vec::new();
    let mut seen = HashSet::new();
    for s in raw {
        if let Some(t) = tags::tidy_tag(s).map_err(ReviewError::InvalidTag)?
            && seen.insert(tags::tag_key(&t))
        {
            cleaned.push(t);
        }
    }
    Ok(ctx.data.tag_spellings(cleaned))
}
