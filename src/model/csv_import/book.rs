//! Saved CSV import data inside [`Data`]: source accounts, saved column mappings, merchant
//! rules, previously handled rows, and draft helpers on [`Data`].

use std::collections::HashSet;

use serde::Deserialize;
use serde::Serialize;

use super::actions::ReviewAction;
use super::actions::ReviewError;
use super::actions::StepOutcome;
use super::layout::SourceKind;
use super::post::PostRecheck;
use super::review::FileInput;
use super::review::ImportReview;
use super::state::InvalidationReason;
use super::state::ReadyKind;
use super::state::ReviewContext;
use super::state::RowBucket;
use super::state::RowState;
use super::types::AccountLayout;
use super::types::HandledRow;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::SourceAccount;
use super::types::SourceAccountId;
use super::types::upsert_account_layout;
use crate::model::AccountId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::Date;
use crate::model::payees;
use crate::model::saved_links;
use crate::model::saved_links::LinkChange;
use crate::model::saved_links::LinkKind;

/// Everything a book persists for CSV import: source accounts (with their layouts/mappings),
/// merchant rules, previously handled rows, and the one open draft if any.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportData {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub source_accounts: Vec<SourceAccount>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<MerchantRule>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handled: Vec<HandledRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<ImportReview>,
}

impl ImportData {
    pub fn is_empty(&self) -> bool {
        self.source_accounts.is_empty()
            && self.rules.is_empty()
            && self.handled.is_empty()
            && self.draft.is_none()
    }

    /// Restores internal draft invariants after loading without dropping user work over
    /// dangling links (categories, bills, debts, receipts or schedules deleted meanwhile).
    pub fn normalize(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.normalize();
        }
    }
}

impl Data {
    /// Builds a read-only [`ReviewContext`] over this book on `today`.
    pub fn import_context(&self, today: Date) -> ReviewContext<'_> {
        ReviewContext {
            data: self,
            source_accounts: &self.import.source_accounts,
            rules: &self.import.rules,
            handled: &self.import.handled,
            today,
        }
    }

    pub fn source_account(&self, id: SourceAccountId) -> Option<&SourceAccount> {
        self.import.source_accounts.iter().find(|a| a.id == id)
    }

    /// Adds a CSV source account using [`Data::new_id`] and returns its id.
    pub fn add_source_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: Option<AccountLayout>,
    ) -> SourceAccountId {
        let id = SourceAccountId(self.new_id());
        self.import.source_accounts.push(SourceAccount {
            id,
            name: name.trim().to_owned(),
            kind,
            last_four: last_four.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            layouts: layout.into_iter().collect(),
        });
        id
    }

    pub fn add_source_account_layout(&mut self, id: SourceAccountId, layout: AccountLayout) -> bool {
        let Some(a) = self.import.source_accounts.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        upsert_account_layout(&mut a.layouts, layout);
        true
    }

    pub fn rename_source_account(&mut self, id: SourceAccountId, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(a) = self.import.source_accounts.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        a.name = trimmed.to_owned();
        true
    }

    pub fn upsert_merchant_rule(&mut self, key: &str, payee: &str, category: CategoryId) {
        let norm = payees::key(key);
        if norm.is_empty() {
            return;
        }
        let display = payees::tidy(payee);
        let display = if display.is_empty() { norm.clone() } else { display };
        if let Some(existing) =
            self.import.rules.iter_mut().find(|r| payees::key(&r.key) == norm)
        {
            existing.key = norm;
            existing.payee = display;
            existing.category = category;
        } else {
            self.import.rules.push(MerchantRule { key: norm, payee: display, category });
        }
    }

    pub fn delete_merchant_rule(&mut self, key: &str) -> bool {
        let norm = payees::key(key);
        let before = self.import.rules.len();
        self.import.rules.retain(|r| payees::key(&r.key) != norm);
        self.import.rules.len() != before
    }

    /// Recomputes derived state and debt suggestions on the open draft without changing
    /// persisted user decisions.
    pub fn recompute_import_draft(&mut self, today: Date) {
        let Some(mut draft) = self.import.draft.take() else { return };
        let ctx = self.import_context(today);
        draft.recompute(&ctx);
        self.import.draft = Some(draft);
    }

    /// Removes `remove` files and adds `inputs` to the open draft (or starts one) in one step,
    /// preserving decisions on rows shared between removed and added files.
    pub fn update_import_draft_files(
        &mut self,
        remove: &[ImportFileId],
        inputs: Vec<FileInput>,
        today: Date,
    ) -> Vec<ImportFileId> {
        let mut draft = self.import.draft.take();
        let ctx = self.import_context(today);
        let added = match &mut draft {
            Some(existing) => existing.replace_files(remove, inputs, &ctx),
            None if !inputs.is_empty() => {
                let fresh = ImportReview::new(inputs, &ctx);
                let ids = fresh.files.iter().map(|f| f.id).collect();
                draft = Some(fresh);
                ids
            }
            None => Vec::new(),
        };
        self.import.draft = draft;
        added
    }

    /// Starts a new draft or adds files to the open draft, then recomputes.
    pub fn start_or_add_import_draft(
        &mut self,
        inputs: Vec<FileInput>,
        today: Date,
    ) -> Vec<ImportFileId> {
        self.update_import_draft_files(&[], inputs, today)
    }

    /// Removes one file from the open draft and recomputes.
    pub fn remove_import_file(&mut self, file_id: ImportFileId, today: Date) -> bool {
        let Some(mut draft) = self.import.draft.take() else { return false };
        let ctx = self.import_context(today);
        let removed = draft.remove_file(file_id, &ctx);
        self.import.draft = Some(draft);
        removed
    }

    /// Applies one [`ReviewAction`] to the open draft and recomputes.
    pub fn step_import_draft(
        &mut self,
        action: ReviewAction,
        today: Date,
    ) -> Result<StepOutcome, ReviewError> {
        let Some(mut draft) = self.import.draft.take() else {
            return Err(ReviewError::RowNotFound(ImportRowId(0)));
        };
        let ctx = self.import_context(today);
        let result = draft.step(action, &ctx);
        self.import.draft = Some(draft);
        result
    }

    /// Saved vs grew `paid_in` entries that posting the open draft's Ready debt-linked bills
    /// would replace (oldest first, then in book account order), without cloning the book.
    pub fn import_link_changes(&self) -> Vec<LinkChange> {
        let Some(draft) = &self.import.draft else { return Vec::new() };
        if self.paid_in.is_empty() {
            return Vec::new();
        }
        let debt_bills: Vec<(AccountId, Date)> = draft
            .rows
            .iter()
            .filter_map(|r| {
                if !matches!(r.state, RowState::Ready(ReadyKind::Bill { .. })) {
                    return None;
                }
                Some((r.debt?.account, draft.parsed(r)?.date))
            })
            .collect();
        if debt_bills.is_empty() {
            return Vec::new();
        }
        let order = |a: AccountId| self.accounts.iter().position(|x| x.id == a).unwrap_or(usize::MAX);
        let mut out = Vec::new();
        for p in &self.paid_in {
            let Some(amount) = p.amount else { continue };
            let (Some(e), Some(l)) = (self.snapshot(p.from), self.snapshot(p.to)) else { continue };
            if self.snapshot_after(p.from).is_none_or(|s| s.id != p.to)
                || saved_links::linked(self, p.account, p.from, p.to) != 0
            {
                continue;
            }
            if debt_bills.iter().any(|&(acc, date)| acc == p.account && e.date <= date && date < l.date) {
                out.push(LinkChange {
                    kind: LinkKind::Replaced,
                    account: p.account,
                    from: p.from,
                    to: p.to,
                    first: e.date,
                    through: l.date.add_days(-1),
                    amount,
                    draft: false,
                });
            }
        }
        out.sort_by(|a, b| a.first.cmp(&b.first).then_with(|| order(a.account).cmp(&order(b.account))));
        out
    }

    /// True when the open draft has a Ready bill linked to `account` dated in `[from, to)`.
    pub(crate) fn draft_has_debt_bill_in(&self, account: AccountId, from: Date, to: Date) -> bool {
        let Some(draft) = &self.import.draft else { return false };
        draft.rows.iter().any(|r| {
            matches!(r.state, RowState::Ready(ReadyKind::Bill { .. }))
                && r.debt.is_some_and(|d| d.account == account)
                && draft.parsed(r).is_some_and(|p| from <= p.date && p.date < to)
        })
    }

    /// Re-checks the open draft against the book as it is now. If any row is To review, leaves
    /// the recomputed draft in place and returns `Err(PostRecheck)` without mutating the book.
    pub fn recheck_import_draft(&mut self, today: Date) -> Result<(), PostRecheck> {
        let Some(mut draft) = self.import.draft.take() else { return Ok(()) };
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
    (to_review > 0).then(|| {
        let changes = summarize_recheck(&invalidated, newly_flagged.len(), to_review);
        PostRecheck { to_review, invalidated, newly_flagged, changes }
    })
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
        (InvalidationReason::MatchedIncomeClaimedByAnotherRow, "matched income entry is used by another row"),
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
                out.push(if n == 1 { "1 row was already imported.".into() } else { format!("{n} rows were already imported.") });
            } else {
                let prefix = if n == 1 { "1 row\u{2019}s".into() } else { format!("{n} rows\u{2019}") };
                out.push(format!("{prefix} {phrase}."));
            }
        }
    }
    if newly_flagged > 0 {
        out.push(if newly_flagged == 1 {
            "1 row now needs review after changes to the book.".into()
        } else {
            format!("{newly_flagged} rows now need review after changes to the book.")
        });
    }
    if out.is_empty() {
        out.push(if to_review == 1 { "1 row still needs review.".into() } else { format!("{to_review} rows still need review.") });
    }
    out
}
