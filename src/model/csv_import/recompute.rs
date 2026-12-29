//! Validation of existing user decisions and per-row state resolution for [`super::ImportReview::recompute`].

use std::collections::HashMap;
use std::collections::HashSet;

use super::bipartite::MATCH_WINDOW_DAYS;
use super::categories::CategoryIndex;
use super::categories::CategorySuggestion;
use super::classify::StatementKind;
use super::layout::SourceKind;
use super::matching::canonical_row_cmp;
use super::matching::collect_income_candidates;
use super::state::BillCandidate;
use super::state::IncomeCandidate;
use super::state::IncomeCandidateKey;
use super::state::InvalidationReason;
use super::state::ReadyKind;
use super::state::ReviewContext;
use super::state::ReviewFallback;
use super::state::ReviewReason;
use super::state::ReviewRow;
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::types::ImportFile;
use super::types::ImportRowId;
use crate::model::AccountId;
use crate::model::BillId;
use crate::model::Date;
use crate::model::IncomeScheduleId;
use crate::model::schedules::ScheduledOrigin;

/// Validates user `Skip` and `UseExisting*` decisions in canonical order, locking claimed bills
/// and income entries so no two rows can claim the same existing record.
pub(crate) fn validate_existing_decisions(
    files: &[ImportFile],
    rows: &[ReviewRow],
    ctx: &ReviewContext<'_>,
    locked_bills: &mut HashSet<BillId>,
    locked_income: &mut HashSet<IncomeCandidateKey>,
    settled: &mut HashMap<ImportRowId, RowState>,
    prior_invalidation: &mut HashMap<ImportRowId, InvalidationReason>,
) {
    let mut indices: Vec<usize> = (0..rows.len()).collect();
    indices.sort_by(|&a, &b| canonical_row_cmp(&rows[a], &rows[b]));

    for idx in indices {
        let row = &rows[idx];
        if settled.contains_key(&row.id) || prior_invalidation.contains_key(&row.id) {
            continue;
        }
        match &row.decision.action {
            Some(UserOutcome::Skip) => {
                settled.insert(row.id, RowState::Skipped(SkipReason::UserSkipped));
            }
            Some(UserOutcome::UseExistingBill(bid)) => match ctx.data.bill(*bid) {
                None => {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedBillDeleted);
                }
                Some(b)
                    if b.amount != row.parsed.amount
                        || b.date.days_until(row.parsed.date).abs() > MATCH_WINDOW_DAYS =>
                {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedBillChanged);
                }
                Some(_) if !locked_bills.insert(*bid) => {
                    prior_invalidation
                        .insert(row.id, InvalidationReason::MatchedBillClaimedByAnotherRow);
                }
                Some(_) => {
                    settled.insert(row.id, RowState::Skipped(SkipReason::MatchedExistingBill(*bid)));
                }
            },
            Some(UserOutcome::UseExistingReceipt(rid)) => match ctx.data.receipt(*rid) {
                None => {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedReceiptDeleted);
                }
                Some(r)
                    if r.amount != -row.parsed.amount
                        || r.date.days_until(row.parsed.date).abs() > MATCH_WINDOW_DAYS =>
                {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedReceiptChanged);
                }
                Some(_) if !locked_income.insert(IncomeCandidateKey::Receipt(*rid)) => {
                    prior_invalidation
                        .insert(row.id, InvalidationReason::MatchedIncomeClaimedByAnotherRow);
                }
                Some(_) => {
                    settled
                        .insert(row.id, RowState::Skipped(SkipReason::MatchedExistingReceipt(*rid)));
                }
            },
            Some(UserOutcome::UseScheduledIncome { schedule, nominal }) => {
                validate_scheduled_income(
                    files,
                    row,
                    *schedule,
                    *nominal,
                    ctx,
                    locked_income,
                    settled,
                    prior_invalidation,
                );
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_scheduled_income(
    files: &[ImportFile],
    row: &ReviewRow,
    schedule: IncomeScheduleId,
    nominal: Date,
    ctx: &ReviewContext<'_>,
    locked_income: &mut HashSet<IncomeCandidateKey>,
    settled: &mut HashMap<ImportRowId, RowState>,
    prior_invalidation: &mut HashMap<ImportRowId, InvalidationReason>,
) {
    let origin = ScheduledOrigin { schedule, nominal };
    let income_amt = -row.parsed.amount;
    if let Some(r) = ctx.data.receipts.iter().find(|r| r.scheduled_origin == Some(origin)) {
        let rkey = IncomeCandidateKey::Receipt(r.id);
        let skey = IncomeCandidateKey::Schedule { schedule, nominal };
        if r.amount != income_amt || r.date.days_until(row.parsed.date).abs() > MATCH_WINDOW_DAYS {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedReceiptChanged);
        } else if !locked_income.insert(rkey) {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedIncomeClaimedByAnotherRow);
        } else {
            locked_income.insert(skey);
            settled.insert(row.id, RowState::Skipped(SkipReason::MatchedExistingReceipt(r.id)));
        }
        return;
    }
    let skey = IncomeCandidateKey::Schedule { schedule, nominal };
    let cands = collect_income_candidates(
        files,
        ctx,
        row.parsed.date.add_days(-MATCH_WINDOW_DAYS),
        row.parsed.date.add_days(MATCH_WINDOW_DAYS),
        locked_income,
    );
    let matches_slot = cands.iter().any(|c| {
        matches!(
            c,
            IncomeCandidate::HeldScheduleMatch { schedule: s, nominal: n, amount, .. }
            | IncomeCandidate::UpcomingSchedule { schedule: s, nominal: n, amount, .. }
                if *s == schedule && *n == nominal && *amount == income_amt
        )
    });
    if matches_slot && locked_income.insert(skey) {
        settled.insert(
            row.id,
            RowState::Skipped(SkipReason::MatchedScheduledIncome { schedule, nominal }),
        );
    } else {
        prior_invalidation.insert(row.id, InvalidationReason::MatchedScheduleGone);
    }
}

pub(crate) fn resolve_deposit_state(
    row: &ReviewRow,
    invalid: Option<InvalidationReason>,
    matches: Vec<IncomeCandidate>,
) -> RowState {
    if let Some(why) = invalid {
        return RowState::ToReview(ReviewReason::Invalidated {
            why,
            fallback: Box::new(ReviewFallback::Deposit { matches }),
        });
    }
    if matches!(row.decision.action, Some(UserOutcome::Income)) && matches.is_empty() {
        return RowState::Ready(ReadyKind::Income);
    }
    RowState::ToReview(ReviewReason::Deposit { matches })
}

pub(crate) fn resolve_bill_state(
    row: &ReviewRow,
    invalid: Option<InvalidationReason>,
    dup_candidates: Vec<BillCandidate>,
    cat_index: &CategoryIndex<'_>,
    payable_debts: &HashSet<AccountId>,
    ctx: &ReviewContext<'_>,
) -> RowState {
    let is_refund = row.parsed.amount.is_negative();
    let suggestion = cat_index.suggest(
        &row.merchant_key(),
        row.parsed.bank_category.as_deref(),
        row.parsed.statement_kind,
    );
    let is_unclear_transfer =
        row.parsed.statement_kind == StatementKind::Transfer && !row.decision.allow_transfer_override;
    let debt_invalid = row.decision.debt.and_then(|aid| {
        if ctx.data.account(aid).is_none() {
            Some(InvalidationReason::DebtDeleted)
        } else if !payable_debts.contains(&aid) {
            Some(InvalidationReason::DebtIneligible)
        } else {
            None
        }
    });

    let fallback = if !dup_candidates.is_empty() {
        ReviewFallback::PossibleDuplicate { candidates: dup_candidates.clone() }
    } else if is_unclear_transfer {
        ReviewFallback::UnclearTransfer
    } else {
        match &suggestion {
            CategorySuggestion::Conflict(cats) => {
                ReviewFallback::ConflictingHistory { categories: cats.clone() }
            }
            CategorySuggestion::None { hint } => ReviewFallback::NeedsCategory { hint: *hint },
            CategorySuggestion::Suggested { category, .. } => {
                ReviewFallback::NeedsCategory { hint: Some(*category) }
            }
        }
    };

    if let Some(why) = invalid {
        return RowState::ToReview(ReviewReason::Invalidated {
            why,
            fallback: Box::new(fallback),
        });
    }
    if !dup_candidates.is_empty() {
        return RowState::ToReview(ReviewReason::PossibleDuplicate { candidates: dup_candidates });
    }

    match row.decision.action {
        Some(UserOutcome::Bill { category }) => match ctx.data.category(category) {
            None => RowState::ToReview(ReviewReason::Invalidated {
                why: InvalidationReason::CategoryDeleted,
                fallback: Box::new(fallback),
            }),
            Some(c) if c.archived => RowState::ToReview(ReviewReason::Invalidated {
                why: InvalidationReason::CategoryArchived,
                fallback: Box::new(fallback),
            }),
            Some(_) => match debt_invalid {
                Some(why) => RowState::ToReview(ReviewReason::Invalidated {
                    why,
                    fallback: Box::new(fallback),
                }),
                None => RowState::Ready(ReadyKind::Bill { category, suggestion: None, is_refund }),
            },
        },
        Some(UserOutcome::Income) => RowState::Ready(ReadyKind::Income),
        None if is_unclear_transfer => RowState::ToReview(ReviewReason::UnclearTransfer),
        None | Some(UserOutcome::AddSeparatelyAsBill) => match suggestion {
            CategorySuggestion::Suggested { category, source } => match debt_invalid {
                Some(why) => RowState::ToReview(ReviewReason::Invalidated {
                    why,
                    fallback: Box::new(fallback),
                }),
                None => RowState::Ready(ReadyKind::Bill {
                    category,
                    suggestion: Some(source),
                    is_refund,
                }),
            },
            CategorySuggestion::Conflict(categories) => {
                RowState::ToReview(ReviewReason::ConflictingHistory { categories })
            }
            CategorySuggestion::None { hint } => {
                RowState::ToReview(ReviewReason::NeedsCategory { hint })
            }
        },
        Some(_) => RowState::ToReview(ReviewReason::NeedsCategory { hint: None }),
    }
}

pub(crate) fn is_deposit_row(row: &ReviewRow, ctx: &ReviewContext<'_>) -> bool {
    matches!(ctx.source_kind(row.source_account), SourceKind::Checking | SourceKind::Savings)
        && row.parsed.amount.is_negative()
        && !matches!(
            row.decision.action,
            Some(UserOutcome::Bill { .. } | UserOutcome::AddSeparatelyAsBill)
        )
}
