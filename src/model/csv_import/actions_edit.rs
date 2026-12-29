//! Row metadata actions for [`ImportReview`]: Pays debt, tags, payee editing, and pending rules.

use std::collections::HashSet;

use super::actions::ReviewError;
use super::actions::StepOutcome;
use super::actions::dismiss_current_candidates;
use super::actions::validate_active_category;
use super::preview::ReviewFilter;
use super::review::ImportReview;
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
        if self.rows[idx].parsed.amount.is_zero() {
            return Err(ReviewError::ZeroAmountRow);
        }
        let key = self.rows[idx].merchant_key();
        let payee = self.rows[idx].display_payee().to_owned();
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
        let mut affected = 0usize;
        for tid in targets {
            if let Ok(ti) = self.find_row(tid)
                && !self.rows[ti].parsed.amount.is_zero()
            {
                apply_category_to_row(&mut self.rows[ti], category);
                affected += 1;
            }
        }
        self.update_rule_choice(&key, &payee, category, remember_rule);
        self.recompute(ctx);
        Ok(StepOutcome { affected })
    }

    pub(crate) fn step_set_debt(
        &mut self,
        row: ImportRowId,
        debt: Option<AccountId>,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let idx = self.find_row(row)?;
        let kind = ctx.source_kind(self.rows[idx].source_account);
        if !self.rows[idx].allows_debt(kind) {
            return Err(ReviewError::DebtNotAllowedOnIncome);
        }
        if let Some(aid) = debt
            && !ctx.data.payable_debts().iter().any(|a| a.id == aid)
        {
            return Err(ReviewError::IneligibleDebt(aid));
        }
        self.rows[idx].decision.debt = debt;
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1 })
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
        Ok(StepOutcome { affected: indices.len() })
    }

    pub(crate) fn step_add_tag(
        &mut self,
        rows: &[ImportRowId],
        raw: &str,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let Some(clean) = tags::tidy_tag(raw).map_err(ReviewError::InvalidTag)? else {
            return Ok(StepOutcome { affected: 0 });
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
        Ok(StepOutcome { affected })
    }

    pub(crate) fn step_remove_tag(
        &mut self,
        rows: &[ImportRowId],
        raw: &str,
    ) -> Result<StepOutcome, ReviewError> {
        let key = tags::tag_key(raw);
        let mut indices = Vec::with_capacity(rows.len());
        for &id in rows {
            indices.push(self.find_row(id)?);
        }
        let mut affected = 0usize;
        for idx in indices {
            let before = self.rows[idx].decision.tags.len();
            self.rows[idx].decision.tags.retain(|t| tags::tag_key(t) != key);
            affected += usize::from(self.rows[idx].decision.tags.len() != before);
        }
        Ok(StepOutcome { affected })
    }

    pub(crate) fn step_edit_payee(
        &mut self,
        row: ImportRowId,
        payee: &str,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        let tidied = payees::tidy(payee);
        if tidied.is_empty() {
            return Err(ReviewError::EmptyPayee);
        }
        let idx = self.find_row(row)?;
        let r = &mut self.rows[idx];
        r.decision.edited_payee = (tidied != r.parsed.payee).then_some(tidied);
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1 })
    }

    pub(crate) fn step_set_pending_rule(
        &mut self,
        key: String,
        payee: String,
        category: CategoryId,
        ctx: &ReviewContext<'_>,
    ) -> Result<StepOutcome, ReviewError> {
        validate_active_category(ctx, category)?;
        let norm = payees::key(&key);
        if norm.is_empty() {
            return Err(ReviewError::EmptyPayee);
        }
        let display = payees::tidy(&payee);
        self.upsert_pending_rule(norm, if display.is_empty() { key } else { display }, category);
        self.recompute(ctx);
        Ok(StepOutcome { affected: 1 })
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
        Ok(StepOutcome { affected: usize::from(self.pending_rules.len() != before) })
    }

    fn validate_tag_targets(
        &self,
        ids: &[ImportRowId],
        ctx: &ReviewContext<'_>,
    ) -> Result<Vec<usize>, ReviewError> {
        let mut indices = Vec::with_capacity(ids.len());
        for &id in ids {
            let idx = self.find_row(id)?;
            let kind = ctx.source_kind(self.rows[idx].source_account);
            if !self.rows[idx].allows_tags(kind) {
                return Err(ReviewError::TagsNotAllowedOnIncome);
            }
            indices.push(idx);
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
        if key.is_empty() {
            return;
        }
        if remember {
            self.upsert_pending_rule(key.to_owned(), payee.to_owned(), category);
        } else {
            self.pending_rules.retain(|r| payees::key(&r.key) != key);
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
