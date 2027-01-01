//! Atomic, all-or-nothing CSV import posting on [`Data`] (brief decision 15).

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;

use super::preview::PostingPreview;
use super::preview::SkippedBreakdown;
use super::review::ImportReview;
use super::state::InvalidationReason;
use super::state::ReadyKind;
use super::state::RowState;
use super::state::SkipReason;
use super::types::HandledOutcome;
use super::types::HandledRow;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use crate::model::AccountId;
use crate::model::BillId;
use crate::model::Data;
use crate::model::Date;
use crate::model::IncomeScheduleId;
use crate::model::MAX_CENTS;
use crate::model::Money;
use crate::model::ReceiptId;
use crate::model::SnapshotId;
use crate::model::expenses::BillInput;
use crate::model::income::ReceiptInput;
use crate::model::saved_links::{self, LinkChange, LinkKind};
use crate::model::schedules::ScheduledOrigin;
use crate::model::schedules_due::PendingResolution;
use crate::model::tags;

/// What the user saw and confirmed before posting the open CSV import draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostConfirmation {
    pub preview: PostingPreview,
    pub links: Vec<LinkChange>,
}

/// Result of attempting to post the book's open CSV import draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostResult {
    /// Recheck passed, any Saved vs grew link changes were agreed to, and everything was applied.
    Posted(PostOutcome),
    /// Rechecking against the current book left rows in To review; nothing was applied.
    NeedsReview(PostRecheck),
    /// Rechecking changed the posting preview since the user confirmed; nothing was applied.
    PreviewChanged(PostingPreview),
    /// Posting would replace Saved vs grew typed/saved amounts that have not been agreed to yet
    /// (or changed since the confirmation was shown); nothing was applied.
    NeedsLinkAgreement(Vec<LinkChange>),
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
    /// Builds the posting confirmation summary (preview + saved link changes) from the open draft.
    pub fn import_post_confirmation(&self, today: Date) -> Option<PostConfirmation> {
        let draft = self.import.draft.as_ref()?;
        Some(PostConfirmation {
            preview: draft.posting_preview(&self.import_context(today)),
            links: self.import_link_changes(),
        })
    }

    /// Merges typed (unsaved) Money in and out draft lines into the book's saved link changes so
    /// the app and model check one combined list.
    pub(crate) fn merge_open_saved_links(
        &self,
        data_links: &[LinkChange],
        open_draft: &[(AccountId, SnapshotId, SnapshotId, Money)],
    ) -> Vec<LinkChange> {
        let mut links = data_links.to_vec();
        if open_draft.is_empty() {
            return links;
        }
        let order = |a| self.accounts.iter().position(|x| x.id == a).unwrap_or(usize::MAX);
        for &(account, from, to, typed) in open_draft {
            let (Some(e), Some(l)) = (self.snapshot(from), self.snapshot(to)) else { continue };
            if saved_links::linked(self, account, from, to) != 0
                || !self.draft_has_debt_bill_in(account, e.date, l.date)
            {
                continue;
            }
            links.retain(|c| !(c.account == account && c.from == from && c.to == to));
            links.push(LinkChange {
                kind: LinkKind::Replaced,
                account,
                from,
                to,
                first: e.date,
                through: l.date.add_days(-1),
                amount: typed,
                draft: true,
            });
        }
        links.sort_by(|a, b| a.first.cmp(&b.first).then_with(|| order(a.account).cmp(&order(b.account))));
        links
    }

    /// Posts the open CSV import draft all or nothing (brief decision 15).
    ///
    /// 1. Re-checks every row against the book as it is now; if anything changed and returned
    ///    rows to To review, applies nothing and returns [`PostResult::NeedsReview`].
    /// 2. Verifies the freshly rechecked [`PostingPreview`] still matches `confirmed.preview`;
    ///    if not, applies nothing and returns [`PostResult::PreviewChanged`].
    /// 3. Compares the Saved vs grew [`LinkChange`]s against `confirmed.links`; if they differ,
    ///    applies nothing and returns [`PostResult::NeedsLinkAgreement`].
    /// 4. Validates every Ready bill, refund, receipt, and held schedule settlement before
    ///    mutating the book, then applies them all in one step and removes the draft.
    pub fn post_import_draft(
        &mut self,
        today: Date,
        confirmed: &PostConfirmation,
    ) -> Result<PostResult, PostError> {
        self.post_import_draft_with_open_saved(today, confirmed, &[])
    }

    /// Single posting path used by both [`Data::post_import_draft`] and `App::post_import_draft`,
    /// where `open_draft` supplies only the open Money in and out typed lines that `Data` cannot see.
    pub(crate) fn post_import_draft_with_open_saved(
        &mut self,
        today: Date,
        confirmed: &PostConfirmation,
        open_draft: &[(AccountId, SnapshotId, SnapshotId, Money)],
    ) -> Result<PostResult, PostError> {
        if self.import.draft.is_none() {
            return Err(PostError::NoDraft);
        }
        if let Err(recheck) = self.recheck_import_draft(today) {
            return Ok(PostResult::NeedsReview(recheck));
        }
        if let Some(draft) = &self.import.draft {
            let current = draft.posting_preview(&self.import_context(today));
            if current != confirmed.preview {
                return Ok(PostResult::PreviewChanged(current));
            }
        }
        let data_links = self.import_link_changes();
        let effective_links = self.merge_open_saved_links(&data_links, open_draft);
        if effective_links != confirmed.links {
            return Ok(PostResult::NeedsLinkAgreement(effective_links));
        }
        let mut outcome = self.apply_checked_import_draft(today, &data_links)?;
        outcome.replaced_paid_in = effective_links.len();
        Ok(PostResult::Posted(outcome))
    }

    fn apply_checked_import_draft(
        &mut self,
        today: Date,
        links: &[LinkChange],
    ) -> Result<PostOutcome, PostError> {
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

        let mut created_bills = Vec::with_capacity(prepared.bills.len());
        let mut handled_updates: Vec<(RowIdentity, usize, HandledOutcome)> = Vec::with_capacity(
            prepared.bills.len()
                + prepared.receipts.len()
                + prepared.held_schedules.len()
                + prepared.skipped_handled.len(),
        );

        for (identity, occurrence, input) in prepared.bills {
            let id = self.add_bill(input);
            created_bills.push(id);
            handled_updates.push((identity, occurrence, HandledOutcome::Bill(id)));
        }
        let replaced_paid_in = links.len();
        if !links.is_empty() {
            self.resolve_link_changes(links);
        }

        let mut created_receipts = Vec::with_capacity(prepared.receipts.len());
        for (identity, occurrence, input) in prepared.receipts {
            let id = self.add_receipt(input);
            created_receipts.push(id);
            handled_updates.push((identity, occurrence, HandledOutcome::Receipt(id)));
        }

        for (identity, occurrence, schedule, nominal, resolution, kept_receipt) in prepared.held_schedules {
            let created = self.resolve_pending_match(schedule, nominal, resolution, today).flatten();
            let outcome = match (created, kept_receipt) {
                (Some(rid), _) => {
                    created_receipts.push(rid);
                    HandledOutcome::Receipt(rid)
                }
                (None, Some(rid)) => HandledOutcome::ExistingReceipt(rid),
                (None, None) => HandledOutcome::ScheduledIncome { schedule, nominal },
            };
            handled_updates.push((identity, occurrence, outcome));
        }

        for (identity, occurrence, outcome) in prepared.skipped_handled {
            handled_updates.push((identity, occurrence, outcome));
        }

        let rules_saved = prepared.rules.len();
        for rule in prepared.rules {
            self.upsert_merchant_rule(&rule.key, &rule.payee, rule.category);
        }
        let handled_recorded = handled_updates.len();
        record_handled_updates(&mut self.import.handled, handled_updates, today);

        let p = prepared.preview;
        Ok(PostOutcome {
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
        })
    }
}

/// Replaces the `occurrence`-th pre-existing handled row for an identity when `occurrence < prior`,
/// or appends a new handled row otherwise, keeping the count per identity equal to the number of
/// distinct statement rows seen.
fn record_handled_updates(
    handled: &mut Vec<HandledRow>,
    updates: Vec<(RowIdentity, usize, HandledOutcome)>,
    today: Date,
) {
    let needed_slots: HashSet<(SourceAccountId, Date, Money)> =
        updates.iter().map(|(id, _, _)| (id.source_account, id.date, id.amount)).collect();
    let mut prior_by_id: HashMap<RowIdentity, Vec<usize>> = HashMap::new();
    for (idx, h) in handled.iter().enumerate() {
        if needed_slots.contains(&(h.source_account, h.date, h.amount)) {
            let key = RowIdentity {
                source_account: h.source_account,
                date: h.date,
                amount: h.amount,
                description: h.description.clone(),
            };
            prior_by_id.entry(key).or_default().push(idx);
        }
    }
    for list in prior_by_id.values_mut() {
        list.sort_by_key(|&idx| (handled[idx].handled_on, idx));
    }
    for (identity, occurrence, outcome) in updates {
        if let Some(&slot_idx) = prior_by_id.get(&identity).and_then(|v| v.get(occurrence)) {
            handled[slot_idx].outcome = outcome;
            handled[slot_idx].handled_on = today;
        } else {
            handled.push(HandledRow::new(identity, outcome, today));
        }
    }
}

struct PreparedPost {
    bills: Vec<(RowIdentity, usize, BillInput)>,
    receipts: Vec<(RowIdentity, usize, ReceiptInput)>,
    held_schedules: Vec<(RowIdentity, usize, IncomeScheduleId, Date, PendingResolution, Option<ReceiptId>)>,
    skipped_handled: Vec<(RowIdentity, usize, HandledOutcome)>,
    rules: Vec<MerchantRule>,
    preview: PostingPreview,
}

fn prepare_post(data: &Data, draft: &ImportReview, today: Date) -> Result<PreparedPost, PostError> {
    let ctx = data.import_context(today);
    let preview = draft.posting_preview(&ctx);
    if !preview.can_post() {
        return Err(PostError::NothingToPost);
    }

    let payable_debts: HashSet<_> = data.payable_debts().into_iter().map(|a| a.id).collect();
    let dup_schedules = data.duplicate_schedule_ids();
    let existing_origins: HashSet<ScheduledOrigin> =
        data.receipts.iter().filter_map(|r| r.scheduled_origin).collect();
    let mut bills = Vec::new();
    let mut receipts = Vec::new();
    let mut held_schedules = Vec::new();
    let mut skipped_handled = Vec::new();

    for row in &draft.rows {
        let Some(parsed) = draft.parsed(row) else { return Err(PostError::InvalidRow) };
        let identity = RowIdentity::from_parsed(row.source_account, parsed);
        let occ = row.occurrence;
        match &row.state {
            RowState::Ready(ReadyKind::Bill { category, splits, .. }) => {
                if !data.category(*category).is_some_and(|c| !c.archived)
                    || parsed.amount.is_zero()
                    || parsed.amount.cents().abs() > MAX_CENTS
                {
                    return Err(PostError::InvalidRow);
                }
                if !splits.is_empty()
                    && (crate::model::splits::validate_splits(parsed.amount, splits).is_err()
                        || splits.iter().any(|l| !data.category(l.category).is_some_and(|c| !c.archived)))
                {
                    return Err(PostError::InvalidRow);
                }
                let debt = match row.debt {
                    Some(link) if payable_debts.contains(&link.account) => Some(link.account),
                    Some(_) => return Err(PostError::InvalidRow),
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
                    occ,
                    BillInput {
                        date: parsed.date,
                        category: *category,
                        amount: parsed.amount,
                        payee: draft.display_payee(row).trim().to_owned(),
                        note: String::new(),
                        tags: clean_tags,
                        debt,
                        splits: splits.clone(),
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
                    occ,
                    ReceiptInput {
                        date: parsed.date,
                        amount,
                        source: draft.display_payee(row).trim().to_owned(),
                        note: String::new(),
                    },
                ));
            }
            RowState::Ready(ReadyKind::ScheduledIncome { schedule, nominal }) => {
                validate_held_slot(data, &dup_schedules, *schedule, *nominal, -parsed.amount, true, today, &existing_origins)?;
                held_schedules.push((identity, occ, *schedule, *nominal, PendingResolution::RecordBoth, None));
            }
            RowState::Skipped(SkipReason::SettleHeldSchedule { schedule, nominal, receipt }) => {
                validate_held_slot(data, &dup_schedules, *schedule, *nominal, -parsed.amount, false, today, &existing_origins)?;
                if data.receipt(*receipt).is_none() {
                    return Err(PostError::InvalidRow);
                }
                held_schedules.push((identity, occ, *schedule, *nominal, PendingResolution::KeepOne, Some(*receipt)));
            }
            RowState::Skipped(SkipReason::MatchedExistingBill(bid)) => {
                skipped_handled.push((identity, occ, HandledOutcome::ExistingBill(*bid)));
            }
            RowState::Skipped(SkipReason::MatchedExistingReceipt(rid)) => {
                skipped_handled.push((identity, occ, HandledOutcome::ExistingReceipt(*rid)));
            }
            RowState::Skipped(SkipReason::MatchedScheduledIncome { schedule, nominal }) => {
                skipped_handled.push((
                    identity,
                    occ,
                    HandledOutcome::ScheduledIncome { schedule: *schedule, nominal: *nominal },
                ));
            }
            RowState::Skipped(SkipReason::Transfer { .. } | SkipReason::UserSkipped) => {
                skipped_handled.push((identity, occ, HandledOutcome::Skipped));
            }
            RowState::Skipped(SkipReason::AlreadyImported { .. } | SkipReason::ZeroAmount) => {}
            RowState::ToReview { .. } => return Err(PostError::InvalidRow),
        }
    }

    let rules = draft.effective_pending_rules(&ctx);
    Ok(PreparedPost { bills, receipts, held_schedules, skipped_handled, rules, preview })
}

#[allow(clippy::too_many_arguments)]
fn validate_held_slot(
    data: &Data,
    dup_schedules: &HashSet<IncomeScheduleId>,
    schedule: IncomeScheduleId,
    nominal: Date,
    amount: Money,
    record: bool,
    today: Date,
    existing_origins: &HashSet<ScheduledOrigin>,
) -> Result<(), PostError> {
    if dup_schedules.contains(&schedule) {
        return Err(PostError::InvalidRow);
    }
    let Some(sc) = data.income_schedule(schedule).filter(|s| s.is_valid()) else {
        return Err(PostError::InvalidRow);
    };
    let Some(pm) = sc.pending_matches.iter().find(|m| m.nominal == nominal) else {
        return Err(PostError::InvalidRow);
    };
    if pm.amount != amount || !pm.amount.is_positive() || pm.source.trim().is_empty() {
        return Err(PostError::InvalidRow);
    }
    if record {
        if pm.date > today {
            return Err(PostError::FutureReceiptDate);
        }
        if existing_origins.contains(&ScheduledOrigin { schedule, nominal }) {
            return Err(PostError::InvalidRow);
        }
    }
    Ok(())
}
