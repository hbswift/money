//! Atomic, all-or-nothing CSV import posting on [`Data`] (brief decision 15).

use std::collections::HashSet;
use std::fmt;

use super::preview::PostingPreview;
use super::preview::SkippedBreakdown;
use super::review::ImportReview;
use super::state::InvalidationReason;
use super::state::ReadyKind;
use super::state::RowBucket;
use super::state::RowState;
use super::state::SkipReason;
use super::types::HandledOutcome;
use super::types::HandledRow;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::RowIdentity;
use crate::model::BillId;
use crate::model::Data;
use crate::model::Date;
use crate::model::MAX_CENTS;
use crate::model::Money;
use crate::model::ReceiptId;
use crate::model::expenses::BillInput;
use crate::model::income::ReceiptInput;
use crate::model::saved_links;
use crate::model::tags;

/// Result of attempting to post the book's open CSV import draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostResult {
    /// Recheck passed and all entries, rules and handled rows were applied in one step.
    Posted(PostOutcome),
    /// Rechecking against the current book left rows in To review; nothing was applied.
    NeedsReview(PostRecheck),
}

/// Counts and created ids returned after a successful post.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostOutcome {
    pub bills: usize,
    pub bills_total: Money,
    pub refunds: usize,
    pub refunds_total: Money,
    pub spending_added: Money,
    pub receipts: usize,
    pub income_added: Money,
    pub entries: usize,
    pub skipped: SkippedBreakdown,
    pub rules_saved: usize,
    pub handled_recorded: usize,
    pub created_bills: Vec<BillId>,
    pub created_receipts: Vec<ReceiptId>,
    pub replaced_paid_in: usize,
}

/// Why posting stopped during the pre-post recheck (nothing in the book was modified).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostRecheck {
    pub to_review: usize,
    pub invalidated: Vec<(ImportRowId, InvalidationReason)>,
    pub newly_flagged: Vec<ImportRowId>,
    /// Privacy-safe plain sentences describing what changed (no transaction details).
    pub changes: Vec<String>,
}

/// Why posting could not proceed even apart from rows needing review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostError {
    NoDraft,
    NothingToPost,
    InvalidTag(String),
    FutureReceiptDate,
    InvalidRow,
}

impl fmt::Display for PostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PostError::NoDraft => f.write_str("There is no open import draft to post."),
            PostError::NothingToPost => f.write_str("There are no new transactions to post."),
            PostError::InvalidTag(msg) => f.write_str(msg),
            PostError::FutureReceiptDate => f.write_str("An income deposit is dated after today."),
            PostError::InvalidRow => {
                f.write_str("An import row is no longer valid and cannot be posted.")
            }
        }
    }
}

impl std::error::Error for PostError {}

impl Data {
    /// Re-checks the open draft against the book as it is now. If any row is To review, leaves
    /// the recomputed draft in place and returns `Err(PostRecheck)` without mutating the book.
    pub fn recheck_import_draft(&mut self, today: Date) -> Result<(), PostRecheck> {
        let Some(mut draft) = self.import.draft.take() else {
            return Ok(());
        };
        let was_not_review: HashSet<ImportRowId> = draft
            .rows
            .iter()
            .filter(|r| r.state.bucket() != RowBucket::ToReview)
            .map(|r| r.id)
            .collect();
        let ctx = self.import_context(today);
        draft.recompute(&ctx);
        let recheck = collect_recheck(&draft, &was_not_review);
        self.import.draft = Some(draft);
        match recheck {
            Some(r) => Err(r),
            None => Ok(()),
        }
    }

    /// Posts the open CSV import draft all or nothing (brief decision 15).
    ///
    /// 1. Re-checks every row against the book as it is now; if anything changed and returned
    ///    rows to To review, applies nothing and returns [`PostResult::NeedsReview`].
    /// 2. Validates every Ready bill, refund, and receipt using the manual forms' rules before
    ///    mutating the book.
    /// 3. Applies bills, refunds, debt-link adjustments, receipts, accepted rules, and handled
    ///    rows together and removes the draft. Net worth snapshots are never touched.
    pub fn post_import_draft(&mut self, today: Date) -> Result<PostResult, PostError> {
        if self.import.draft.is_none() {
            return Err(PostError::NoDraft);
        }
        if let Err(recheck) = self.recheck_import_draft(today) {
            return Ok(PostResult::NeedsReview(recheck));
        }

        let Some(draft) = self.import.draft.take() else {
            return Err(PostError::NoDraft);
        };
        let prepared = match prepare_post(self, &draft, today) {
            Ok(p) => p,
            Err(err) => {
                self.import.draft = Some(draft);
                return Err(err);
            }
        };

        let before_links =
            (prepared.has_debt_bills && !self.paid_in.is_empty()).then(|| self.clone());

        let mut created_bills = Vec::with_capacity(prepared.bills.len());
        let mut new_handled = Vec::with_capacity(
            prepared.bills.len() + prepared.receipts.len() + prepared.skipped_handled.len(),
        );
        for (identity, input) in prepared.bills {
            let id = self.add_bill(input);
            created_bills.push(id);
            new_handled.push(HandledRow::new(identity, HandledOutcome::Bill(id), today));
        }
        let replaced_paid_in = if let Some(before) = before_links {
            let links = saved_links::link_changes(&before, self);
            let count = links.len();
            self.resolve_link_changes(&links);
            count
        } else {
            0
        };

        let mut created_receipts = Vec::with_capacity(prepared.receipts.len());
        for (identity, input) in prepared.receipts {
            let id = self.add_receipt(input);
            created_receipts.push(id);
            new_handled.push(HandledRow::new(identity, HandledOutcome::Receipt(id), today));
        }
        for (identity, outcome) in prepared.skipped_handled {
            new_handled.push(HandledRow::new(identity, outcome, today));
        }

        let rules_saved = prepared.rules.len();
        for rule in prepared.rules {
            self.upsert_merchant_rule(&rule.key, &rule.payee, rule.category);
        }
        let handled_recorded = new_handled.len();
        self.import.handled.extend(new_handled);

        let p = prepared.preview;
        Ok(PostResult::Posted(PostOutcome {
            bills: p.bills,
            bills_total: p.bills_total,
            refunds: p.refunds,
            refunds_total: p.refunds_total,
            spending_added: p.spending_added,
            receipts: p.receipts,
            income_added: p.income_added,
            entries: p.entries,
            skipped: p.skipped,
            rules_saved,
            handled_recorded,
            created_bills,
            created_receipts,
            replaced_paid_in,
        }))
    }
}

struct PreparedPost {
    bills: Vec<(RowIdentity, BillInput)>,
    receipts: Vec<(RowIdentity, ReceiptInput)>,
    skipped_handled: Vec<(RowIdentity, HandledOutcome)>,
    rules: Vec<MerchantRule>,
    preview: PostingPreview,
    has_debt_bills: bool,
}

fn prepare_post(data: &Data, draft: &ImportReview, today: Date) -> Result<PreparedPost, PostError> {
    let ctx = data.import_context(today);
    let preview = draft.posting_preview(&ctx);
    if !preview.can_post() {
        return Err(PostError::NothingToPost);
    }

    let payable_debts: HashSet<_> = data.payable_debts().into_iter().map(|a| a.id).collect();
    let mut bills = Vec::new();
    let mut receipts = Vec::new();
    let mut skipped_handled = Vec::new();
    let mut has_debt_bills = false;

    for row in &draft.rows {
        let Some(parsed) = draft.parsed(row) else {
            return Err(PostError::InvalidRow);
        };
        let identity = RowIdentity::from_parsed(row.source_account, parsed);
        match &row.state {
            RowState::Ready(ReadyKind::Bill { category, .. }) => {
                if !data.category(*category).is_some_and(|c| !c.archived) {
                    return Err(PostError::InvalidRow);
                }
                if parsed.amount.is_zero() || parsed.amount.cents().abs() > MAX_CENTS {
                    return Err(PostError::InvalidRow);
                }
                let debt = match row.debt {
                    Some(link) => {
                        if !payable_debts.contains(&link.account) {
                            return Err(PostError::InvalidRow);
                        }
                        has_debt_bills = true;
                        Some(link.account)
                    }
                    None => None,
                };
                let mut clean_tags = Vec::new();
                let mut seen_tags = HashSet::new();
                for raw in &row.decision.tags {
                    if let Some(t) = tags::tidy_tag(raw).map_err(PostError::InvalidTag)?
                        && seen_tags.insert(tags::tag_key(&t))
                    {
                        clean_tags.push(t);
                    }
                }
                bills.push((
                    identity,
                    BillInput {
                        date: parsed.date,
                        category: *category,
                        amount: parsed.amount,
                        payee: draft.display_payee(row).trim().to_owned(),
                        note: String::new(),
                        tags: clean_tags,
                        debt,
                    },
                ));
            }
            RowState::Ready(ReadyKind::Income) => {
                let amount = -parsed.amount;
                if !amount.is_positive() || amount.cents() > MAX_CENTS {
                    return Err(PostError::InvalidRow);
                }
                if parsed.date > today {
                    return Err(PostError::FutureReceiptDate);
                }
                receipts.push((
                    identity,
                    ReceiptInput {
                        date: parsed.date,
                        amount,
                        source: draft.display_payee(row).trim().to_owned(),
                        note: String::new(),
                    },
                ));
            }
            RowState::Skipped(SkipReason::MatchedExistingBill(bid)) => {
                skipped_handled.push((identity, HandledOutcome::ExistingBill(*bid)));
            }
            RowState::Skipped(SkipReason::MatchedExistingReceipt(rid)) => {
                skipped_handled.push((identity, HandledOutcome::ExistingReceipt(*rid)));
            }
            RowState::Skipped(SkipReason::MatchedScheduledIncome { schedule, nominal }) => {
                skipped_handled.push((
                    identity,
                    HandledOutcome::ScheduledIncome { schedule: *schedule, nominal: *nominal },
                ));
            }
            RowState::Skipped(SkipReason::Transfer { .. } | SkipReason::UserSkipped) => {
                skipped_handled.push((identity, HandledOutcome::Skipped));
            }
            RowState::Skipped(SkipReason::AlreadyImported { .. } | SkipReason::ZeroAmount) => {}
            RowState::ToReview { .. } => return Err(PostError::InvalidRow),
        }
    }

    let rules = draft.effective_pending_rules(&ctx);
    Ok(PreparedPost { bills, receipts, skipped_handled, rules, preview, has_debt_bills })
}

fn collect_recheck(
    draft: &ImportReview,
    was_not_review: &HashSet<ImportRowId>,
) -> Option<PostRecheck> {
    let mut to_review = 0usize;
    let mut invalidated = Vec::new();
    let mut newly_flagged = Vec::new();

    for row in &draft.rows {
        if let RowState::ToReview { changed, .. } = &row.state {
            to_review += 1;
            if let Some(why) = *changed {
                invalidated.push((row.id, why));
            } else if was_not_review.contains(&row.id) {
                newly_flagged.push(row.id);
            }
        }
    }
    if to_review == 0 {
        return None;
    }

    let changes = summarize_recheck(&invalidated, newly_flagged.len(), to_review);
    Some(PostRecheck { to_review, invalidated, newly_flagged, changes })
}

fn summarize_recheck(
    invalidated: &[(ImportRowId, InvalidationReason)],
    newly_flagged: usize,
    to_review: usize,
) -> Vec<String> {
    let reasons = [
        (InvalidationReason::CategoryDeleted, "category was deleted"),
        (InvalidationReason::CategoryArchived, "category was archived"),
        (InvalidationReason::MatchedBillDeleted, "matched bill was deleted"),
        (InvalidationReason::MatchedBillChanged, "matched bill changed"),
        (InvalidationReason::MatchedBillClaimedByAnotherRow, "matched bill is used by another row"),
        (InvalidationReason::MatchedReceiptDeleted, "matched receipt was deleted"),
        (InvalidationReason::MatchedReceiptChanged, "matched receipt changed"),
        (
            InvalidationReason::MatchedIncomeClaimedByAnotherRow,
            "matched income entry is used by another row",
        ),
        (InvalidationReason::MatchedScheduleGone, "matched scheduled payment is no longer available"),
        (InvalidationReason::DebtDeleted, "linked debt was deleted"),
        (InvalidationReason::DebtIneligible, "linked debt can no longer be paid by a bill"),
        (InvalidationReason::RowNowAlreadyImported, "row was already imported"),
    ];
    let mut out = Vec::new();
    for (reason, phrase) in reasons {
        let n = invalidated.iter().filter(|(_, r)| *r == reason).count();
        if n > 0 {
            if matches!(reason, InvalidationReason::RowNowAlreadyImported) {
                let s = if n == 1 {
                    "1 row was already imported.".to_owned()
                } else {
                    format!("{n} rows were already imported.")
                };
                out.push(s);
            } else {
                let prefix =
                    if n == 1 { "1 row\u{2019}s".to_owned() } else { format!("{n} rows\u{2019}") };
                out.push(format!("{prefix} {phrase}."));
            }
        }
    }
    if newly_flagged > 0 {
        let s = if newly_flagged == 1 {
            "1 row now needs review after changes to the book.".to_owned()
        } else {
            format!("{newly_flagged} rows now need review after changes to the book.")
        };
        out.push(s);
    }
    if out.is_empty() {
        let s = if to_review == 1 {
            "1 row still needs review.".to_owned()
        } else {
            format!("{to_review} rows still need review.")
        };
        out.push(s);
    }
    out
}
