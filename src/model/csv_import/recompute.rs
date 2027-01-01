//! Validation of existing user decisions and per-row state resolution for [`super::ImportReview::recompute`].

use std::collections::HashMap;
use std::collections::HashSet;

use super::categories::CategoryIndex;
use super::categories::CategorySuggestion;
use super::classify::StatementKind;
use super::layout::SourceKind;
use super::matching::MATCH_WINDOW_DAYS;
use super::matching::canonical_row_cmp;
use super::matching::collect_income_candidates;
use super::matching::row_parsed;
use super::parse::ParsedRow;
use super::state::BillCandidate;
use super::state::DebtDecision;
use super::state::DebtLink;
use super::state::IncomeCandidate;
use super::state::IncomeCandidateKey;
use super::state::InvalidationReason;
use super::state::ReadyKind;
use super::state::ReviewContext;
use super::state::ReviewReason;
use super::state::ReviewRow;
use super::state::RowState;
use super::state::SkipReason;
use super::state::UserOutcome;
use super::types::ImportFile;
use super::types::ImportRowId;
use crate::model::AccountId;
use crate::model::BillId;
use crate::model::CategoryId;
use crate::model::Date;
use crate::model::IncomeScheduleId;
use crate::model::income::Receipt;
use crate::model::payees;
use crate::model::schedules::ScheduledOrigin;

/// Validates user `Skip` and `UseExisting*` decisions in canonical order, locking claimed bills
/// and income entries so no two rows can claim the same existing record.
#[allow(clippy::too_many_arguments)]
pub(crate) fn validate_existing_decisions(
    files: &[ImportFile],
    rows: &[ReviewRow],
    ctx: &ReviewContext<'_>,
    excluded_bills: &HashSet<BillId>,
    excluded_receipts: &HashSet<crate::model::ReceiptId>,
    excluded_schedules: &HashSet<ScheduledOrigin>,
    locked_bills: &mut HashSet<BillId>,
    locked_income: &mut HashSet<IncomeCandidateKey>,
    settled: &mut HashMap<ImportRowId, RowState>,
    prior_invalidation: &mut HashMap<ImportRowId, InvalidationReason>,
) {
    let mut indices: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            matches!(
                r.decision.action,
                Some(
                    UserOutcome::Skip
                        | UserOutcome::UseExistingBill(_)
                        | UserOutcome::UseExistingReceipt(_)
                        | UserOutcome::UseScheduledIncome { .. }
                )
            )
            .then_some(i)
        })
        .collect();
    if indices.is_empty() {
        return;
    }
    if indices.len() > 1 {
        indices.sort_by(|&a, &b| canonical_row_cmp(files, &rows[a], &rows[b]));
    }

    let receipt_by_origin: HashMap<ScheduledOrigin, &Receipt> = ctx
        .data
        .receipts
        .iter()
        .filter_map(|r| r.scheduled_origin.map(|o| (o, r)))
        .collect();

    // Pass 1: Skip, UseExistingBill, and explicit UseExistingReceipt choices lock first so
    // held schedule settlements cannot rely on a receipt another deposit explicitly claimed.
    for &idx in &indices {
        let row = &rows[idx];
        if settled.contains_key(&row.id) || prior_invalidation.contains_key(&row.id) {
            continue;
        }
        let Some(parsed) = row_parsed(files, row) else { continue };
        match &row.decision.action {
            Some(UserOutcome::Skip) => {
                settled.insert(row.id, RowState::Skipped(SkipReason::UserSkipped));
            }
            Some(UserOutcome::UseExistingBill(bid)) => match ctx.data.bill(*bid) {
                None => {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedBillDeleted);
                }
                Some(b)
                    if b.amount != parsed.amount
                        || b.date.days_until(parsed.date).abs() > MATCH_WINDOW_DAYS =>
                {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedBillChanged);
                }
                Some(_) if excluded_bills.contains(bid) || !locked_bills.insert(*bid) => {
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
                    if r.amount != -parsed.amount
                        || r.date.days_until(parsed.date).abs() > MATCH_WINDOW_DAYS =>
                {
                    prior_invalidation.insert(row.id, InvalidationReason::MatchedReceiptChanged);
                }
                Some(_)
                    if excluded_receipts.contains(rid)
                        || !locked_income.insert(IncomeCandidateKey::Receipt(*rid)) =>
                {
                    prior_invalidation
                        .insert(row.id, InvalidationReason::MatchedIncomeClaimedByAnotherRow);
                }
                Some(_) => {
                    settled
                        .insert(row.id, RowState::Skipped(SkipReason::MatchedExistingReceipt(*rid)));
                }
            },
            _ => {}
        }
    }

    // Pass 2: scheduled income choices (held matches and upcoming/recorded schedule slots).
    for idx in indices {
        let row = &rows[idx];
        if settled.contains_key(&row.id) || prior_invalidation.contains_key(&row.id) {
            continue;
        }
        let Some(parsed) = row_parsed(files, row) else { continue };
        if let Some(UserOutcome::UseScheduledIncome { schedule, nominal, held }) =
            &row.decision.action
        {
            validate_scheduled_income(
                row,
                parsed,
                *schedule,
                *nominal,
                *held,
                &receipt_by_origin,
                excluded_receipts,
                excluded_schedules,
                ctx,
                locked_income,
                settled,
                prior_invalidation,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_scheduled_income(
    row: &ReviewRow,
    parsed: &ParsedRow,
    schedule: IncomeScheduleId,
    nominal: Date,
    held: bool,
    receipt_by_origin: &HashMap<ScheduledOrigin, &Receipt>,
    excluded_receipts: &HashSet<crate::model::ReceiptId>,
    excluded_schedules: &HashSet<ScheduledOrigin>,
    ctx: &ReviewContext<'_>,
    locked_income: &mut HashSet<IncomeCandidateKey>,
    settled: &mut HashMap<ImportRowId, RowState>,
    prior_invalidation: &mut HashMap<ImportRowId, InvalidationReason>,
) {
    let origin = ScheduledOrigin { schedule, nominal };
    let income_amt = -parsed.amount;
    let skey = IncomeCandidateKey::Schedule { schedule, nominal };
    if excluded_schedules.contains(&origin) {
        prior_invalidation.insert(row.id, InvalidationReason::MatchedIncomeClaimedByAnotherRow);
        return;
    }
    if held {
        // Held match must STILL be waiting in Cash flow; if Cash flow answered it meanwhile
        // (KeepOne, SkipOnce, or RecordBoth), return the row to To review.
        let cands = collect_income_candidates(
            ctx,
            parsed.date.add_days(-MATCH_WINDOW_DAYS),
            parsed.date.add_days(MATCH_WINDOW_DAYS),
            locked_income,
            excluded_receipts,
            excluded_schedules,
        );
        let held_cand = cands.into_iter().find_map(|c| match c {
            IncomeCandidate::HeldScheduleMatch { schedule: s, nominal: n, date, source, amount }
                if s == schedule && n == nominal && amount == income_amt =>
            {
                Some((date, source, amount))
            }
            _ => None,
        });
        let Some((pm_date, pm_source, pm_amount)) = held_cand else {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedScheduleGone);
            return;
        };
        let key = crate::model::payees::key(&pm_source);
        let existing_same = (!key.is_empty()).then(|| {
            ctx.data
                .receipts
                .iter()
                .find(|r| {
                    r.date == pm_date
                        && r.amount == pm_amount
                        && crate::model::payees::key(&r.source) == key
                        && !excluded_receipts.contains(&r.id)
                        && !locked_income.contains(&IncomeCandidateKey::Receipt(r.id))
                })
                .map(|r| r.id)
        }).flatten();
        if existing_same.is_none() && (pm_date > ctx.today || receipt_by_origin.contains_key(&origin)) {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedScheduleGone);
            return;
        }
        if locked_income.insert(skey) {
            let state = if let Some(rid) = existing_same {
                locked_income.insert(IncomeCandidateKey::Receipt(rid));
                RowState::Skipped(SkipReason::SettleHeldSchedule { schedule, nominal, receipt: rid })
            } else {
                RowState::Ready(ReadyKind::ScheduledIncome { schedule, nominal })
            };
            settled.insert(row.id, state);
        } else {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedIncomeClaimedByAnotherRow);
        }
        return;
    }

    if let Some(&r) = receipt_by_origin.get(&origin) {
        let rkey = IncomeCandidateKey::Receipt(r.id);
        if r.amount != income_amt || r.date.days_until(parsed.date).abs() > MATCH_WINDOW_DAYS {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedReceiptChanged);
        } else if excluded_receipts.contains(&r.id) || !locked_income.insert(rkey) {
            prior_invalidation.insert(row.id, InvalidationReason::MatchedIncomeClaimedByAnotherRow);
        } else {
            locked_income.insert(skey);
            settled.insert(row.id, RowState::Skipped(SkipReason::MatchedExistingReceipt(r.id)));
        }
        return;
    }
    let cands = collect_income_candidates(
        ctx,
        parsed.date.add_days(-MATCH_WINDOW_DAYS),
        parsed.date.add_days(MATCH_WINDOW_DAYS),
        locked_income,
        excluded_receipts,
        excluded_schedules,
    );
    let matches_slot = cands.iter().any(|c| {
        matches!(
            c,
            IncomeCandidate::UpcomingSchedule { schedule: s, nominal: n, amount, .. }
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
    changed: Option<InvalidationReason>,
    matches: Vec<IncomeCandidate>,
) -> RowState {
    if changed.is_some() {
        return RowState::ToReview { reason: ReviewReason::Deposit { matches }, changed };
    }
    if matches!(row.decision.action, Some(UserOutcome::Income)) && matches.is_empty() {
        return RowState::Ready(ReadyKind::Income);
    }
    RowState::ToReview { reason: ReviewReason::Deposit { matches }, changed: None }
}

pub(crate) struct BookLookup {
    pub category_archived: HashMap<CategoryId, bool>,
    pub all_accounts: HashSet<AccountId>,
    pub payable_debts: HashSet<AccountId>,
}

impl BookLookup {
    pub fn build(ctx: &ReviewContext<'_>) -> Self {
        BookLookup {
            category_archived: ctx.data.categories.iter().map(|c| (c.id, c.archived)).collect(),
            all_accounts: ctx.data.accounts.iter().map(|a| a.id).collect(),
            payable_debts: ctx.data.payable_debts().into_iter().map(|a| a.id).collect(),
        }
    }
}

#[derive(Default)]
pub(crate) struct BillResolveCache<'a> {
    pub merchant_keys: HashMap<&'a str, String>,
    pub bank_cats: HashMap<&'a str, CategorySuggestion>,
}

pub(crate) fn resolve_bill_state<'a>(
    row: &ReviewRow,
    parsed: &'a ParsedRow,
    changed: Option<InvalidationReason>,
    dup_candidates: Vec<BillCandidate>,
    cat_index: &CategoryIndex<'_>,
    book: &BookLookup,
    cache: &mut BillResolveCache<'a>,
) -> (RowState, Option<DebtLink>) {
    let is_refund = parsed.amount.is_negative();
    let merchant_key = cache
        .merchant_keys
        .entry(parsed.payee.as_str())
        .or_insert_with(|| payees::key(parsed.payee.as_str()))
        .as_str();
    let suggestion = match parsed.bank_category.as_deref() {
        Some(raw) => {
            let direct = cat_index.suggest(merchant_key, None, parsed.statement_kind);
            if matches!(direct, CategorySuggestion::None { hint: None })
                && parsed.statement_kind != StatementKind::Check
                && !super::categories::is_payment_service(merchant_key)
            {
                cache
                    .bank_cats
                    .entry(raw)
                    .or_insert_with(|| cat_index.map_bank_category_cached(raw))
                    .clone()
            } else {
                direct
            }
        }
        None => cat_index.suggest(merchant_key, None, parsed.statement_kind),
    };
    let is_unclear_transfer =
        parsed.statement_kind == StatementKind::Transfer && !row.decision.allow_transfer_override;

    let (debt_link, debt_invalid) = match row.decision.debt {
        Some(DebtDecision::Set(aid)) => {
            if !book.all_accounts.contains(&aid) {
                (None, Some(InvalidationReason::DebtDeleted))
            } else if !book.payable_debts.contains(&aid) {
                (None, Some(InvalidationReason::DebtIneligible))
            } else {
                (Some(DebtLink { account: aid, suggested: false }), None)
            }
        }
        Some(DebtDecision::Cleared) => (None, None),
        None => (
            cat_index
                .suggest_debt(merchant_key, parsed.statement_kind, is_refund)
                .map(|account| DebtLink { account, suggested: true }),
            None,
        ),
    };

    let base_reason = if !dup_candidates.is_empty() {
        ReviewReason::PossibleDuplicate { candidates: dup_candidates.clone() }
    } else if is_unclear_transfer {
        ReviewReason::UnclearTransfer
    } else {
        match &suggestion {
            CategorySuggestion::Conflict(cats) => {
                ReviewReason::ConflictingHistory { categories: cats.clone() }
            }
            CategorySuggestion::None { hint } => ReviewReason::NeedsCategory { hint: *hint },
            CategorySuggestion::Suggested { category, .. } => {
                ReviewReason::NeedsCategory { hint: Some(*category) }
            }
        }
    };

    if let Some(why) = changed {
        return (RowState::ToReview { reason: base_reason, changed: Some(why) }, debt_link);
    }
    if !dup_candidates.is_empty() {
        return (
            RowState::ToReview {
                reason: ReviewReason::PossibleDuplicate { candidates: dup_candidates },
                changed: None,
            },
            debt_link,
        );
    }

    match &row.decision.action {
        Some(UserOutcome::Bill { category }) => match book.category_archived.get(category) {
            None => (
                RowState::ToReview { reason: base_reason, changed: Some(InvalidationReason::CategoryDeleted) },
                debt_link,
            ),
            Some(true) => (
                RowState::ToReview { reason: base_reason, changed: Some(InvalidationReason::CategoryArchived) },
                debt_link,
            ),
            Some(false) => match debt_invalid {
                Some(why) => (RowState::ToReview { reason: base_reason, changed: Some(why) }, debt_link),
                None => (
                    RowState::Ready(ReadyKind::Bill { category: *category, splits: Vec::new(), suggestion: None, is_refund }),
                    debt_link,
                ),
            },
        },
        Some(UserOutcome::Split { lines }) => {
            match super::split::evaluate_draft_split(parsed.amount, lines, &book.category_archived) {
                Ok(splits) => match debt_invalid {
                    Some(why) => (RowState::ToReview { reason: base_reason, changed: Some(why) }, debt_link),
                    None => (
                        RowState::Ready(ReadyKind::Bill { category: splits[0].category, splits, suggestion: None, is_refund }),
                        debt_link,
                    ),
                },
                Err((issue, inv)) => (
                    RowState::ToReview { reason: ReviewReason::IncompleteSplit { issue }, changed: inv.or(debt_invalid) },
                    debt_link,
                ),
            }
        }
        Some(UserOutcome::Income) => (RowState::Ready(ReadyKind::Income), None),
        None if is_unclear_transfer => (
            RowState::ToReview { reason: ReviewReason::UnclearTransfer, changed: None },
            debt_link,
        ),
        None | Some(UserOutcome::AddSeparatelyAsBill) => match suggestion {
            CategorySuggestion::Suggested { category, source } => match debt_invalid {
                Some(why) => (RowState::ToReview { reason: base_reason, changed: Some(why) }, debt_link),
                None => (
                    RowState::Ready(ReadyKind::Bill { category, splits: Vec::new(), suggestion: Some(source), is_refund }),
                    debt_link,
                ),
            },
            CategorySuggestion::Conflict(categories) => (
                RowState::ToReview { reason: ReviewReason::ConflictingHistory { categories }, changed: None },
                debt_link,
            ),
            CategorySuggestion::None { hint } => (
                RowState::ToReview { reason: ReviewReason::NeedsCategory { hint }, changed: None },
                debt_link,
            ),
        },
        Some(_) => (
            RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: None }, changed: None },
            debt_link,
        ),
    }
}

pub(crate) fn is_deposit_row(row: &ReviewRow, parsed: &ParsedRow, ctx: &ReviewContext<'_>) -> bool {
    matches!(ctx.source_kind(row.source_account), SourceKind::Checking | SourceKind::Savings)
        && parsed.amount.is_negative()
        && !matches!(
            row.decision.action,
            Some(UserOutcome::Bill { .. } | UserOutcome::Split { .. } | UserOutcome::AddSeparatelyAsBill)
        )
}
