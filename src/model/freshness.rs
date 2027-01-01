//! Balance freshness: what the book's existing snapshot dates and `Balance::by` establish
//! about when each account's balance was last meaningfully set and how it was obtained.
//!
//! No new saved fields are used or needed. Every rule is derived purely from `Data::snapshots`
//! (sorted oldest-first) and each `Balance`'s `amount` and `by`:
//!
//! - `By::Typed`: entered or re-entered by hand in that snapshot. Its meaningful date and
//!   `last_typed` date are that snapshot's date. When the immediately preceding recorded
//!   balance for the account had the exact same amount, `confirmed_unchanged` is true.
//! - `By::Priced`: recalculated by a price refresh in that snapshot. Its meaningful date is
//!   that snapshot's date (`MeaningfulBy::Priced`), while `last_typed` remains the latest
//!   earlier snapshot where the account was `By::Typed`.
//! - `By::Carried`: copied forward unchanged by a price refresh. Its meaningful date walks
//!   backward through earlier snapshots that recorded the account while the amount still
//!   matches, stopping at the latest `By::Typed` or `By::Priced` entry (or `None` if an
//!   earlier snapshot was removed and no matching origin exists).
//! - `By::Kept`: left at the prefilled amount in "Update balances". Because the records
//!   cannot establish whether it was independently checked, it never claims confirmation and
//!   walks backward to its meaningful origin just like `By::Carried`.
//! - Missing: the account has no entry in the snapshot (`balance: None`). Kept strictly apart
//!   from a recorded zero (`balance: Some(Money::ZERO)`).

use super::accounts::{Account, AccountCategory, AccountKind};
use super::prices::By;
use super::{AccountId, Data, Date, Money, Snapshot, SnapshotId};

/// Balances whose `Balance as of` date is more than this many days before today need review.
/// Fixed by design (no setting).
pub const REVIEW_AFTER_DAYS: i64 = 30;

/// How an account's balance stands in a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalanceOrigin {
    /// Entered (or re-entered) by hand in this snapshot.
    Typed,
    /// Recalculated from market prices in this snapshot.
    Priced,
    /// Left at the prefilled amount in "Update balances" (not independently confirmed).
    Kept,
    /// Carried forward unchanged by a price refresh.
    Carried,
    /// No balance recorded in this snapshot.
    Missing,
}

impl BalanceOrigin {
    pub fn label(self) -> &'static str {
        match self {
            BalanceOrigin::Typed => "Typed",
            BalanceOrigin::Priced => "Prices refreshed",
            BalanceOrigin::Kept => "Kept unchanged",
            BalanceOrigin::Carried => "Carried forward",
            BalanceOrigin::Missing => "Not recorded",
        }
    }
}

/// Why an active account's balance needs review today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewReason {
    /// Its `Balance as of` date is more than [`REVIEW_AFTER_DAYS`] before today.
    OlderThanLimit,
    /// No balance is recorded for this account in the latest snapshot.
    Missing,
    /// Carried forward or kept unchanged, and its earlier origin date is unknown.
    UnknownDate,
}

/// How the current balance's last meaningful value was obtained (never `Kept` or `Carried`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeaningfulBy {
    Typed,
    Priced,
}

/// What the book's snapshots establish about one account's balance at a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountFreshness {
    pub account: AccountId,
    pub name: String,
    pub category: AccountCategory,
    pub archived: bool,
    /// The snapshot's date that this row describes.
    pub snapshot_date: Date,
    /// The balance recorded in this snapshot (`Some(Money::ZERO)` is a recorded zero;
    /// `None` is a missing balance).
    pub balance: Option<Money>,
    /// How the balance came to be in this snapshot.
    pub status: BalanceOrigin,
    /// When the balance in this snapshot was last meaningfully established (`Typed` or
    /// `Priced`). `None` when missing from this snapshot or when an earlier carried/kept
    /// origin no longer exists in the book.
    pub meaningful_date: Option<Date>,
    /// How that meaningful balance was obtained.
    pub meaningful_by: Option<MeaningfulBy>,
    /// The newest date on or before `snapshot_date` when this account was `By::Typed`.
    pub last_typed: Option<Date>,
    /// Whether any earlier snapshot before `snapshot_date` recorded a balance for this account
    /// (by any origin, including `Priced` with no prior `Typed` entry).
    pub has_earlier_balance: bool,
    /// True only when `status == Typed` and the immediately preceding recorded balance for
    /// this account had the exact same amount (checked and re-entered unchanged).
    pub confirmed_unchanged: bool,
}

impl AccountFreshness {
    pub fn is_liability(&self) -> bool {
        self.category.kind() == AccountKind::Liability
    }

    /// Why this account needs review on `today`, if at all.
    ///
    /// Single decision rule used by Balance dates' headline, filter, Review button, and the
    /// filtered Update balances form:
    /// - Archived accounts never need review.
    /// - Missing balances (`BalanceOrigin::Missing`) need review.
    /// - Carried/kept balances whose earlier origin date is unknown (`meaningful_date == None`)
    ///   need review.
    /// - Any other active account — whatever its origin (typed, priced, carried, or kept) —
    ///   needs review strictly when `meaningful_date` is more than [`REVIEW_AFTER_DAYS`] before
    ///   `today`. Exactly 30 days is fine, and dates on or after `today` are never old.
    pub fn review_reason(&self, today: Date) -> Option<ReviewReason> {
        if self.archived {
            return None;
        }
        if self.status == BalanceOrigin::Missing {
            return Some(ReviewReason::Missing);
        }
        match self.meaningful_date {
            None => Some(ReviewReason::UnknownDate),
            Some(d) if d.days_until(today) > REVIEW_AFTER_DAYS => Some(ReviewReason::OlderThanLimit),
            Some(_) => None,
        }
    }

    /// Whether this account needs review on `today`.
    pub fn needs_review(&self, today: Date) -> bool {
        self.review_reason(today).is_some()
    }
}

/// How many listed accounts fall into each origin in a snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FreshnessCounts {
    pub typed: usize,
    pub priced: usize,
    pub carried: usize,
    pub kept: usize,
    pub missing: usize,
}

impl FreshnessCounts {
    pub fn total(&self) -> usize {
        self.typed + self.priced + self.carried + self.kept + self.missing
    }

    fn record(&mut self, status: BalanceOrigin) {
        match status {
            BalanceOrigin::Typed => self.typed += 1,
            BalanceOrigin::Priced => self.priced += 1,
            BalanceOrigin::Carried => self.carried += 1,
            BalanceOrigin::Kept => self.kept += 1,
            BalanceOrigin::Missing => self.missing += 1,
        }
    }
}

/// Active accounts needing review on the latest snapshot, broken down by reason.
/// Always zero for earlier snapshots (review applies to the latest snapshot only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReviewCounts {
    pub old: usize,
    pub missing: usize,
    pub unknown_date: usize,
}

impl ReviewCounts {
    pub fn total(&self) -> usize {
        self.old + self.missing + self.unknown_date
    }

    fn record(&mut self, reason: ReviewReason) {
        match reason {
            ReviewReason::OlderThanLimit => self.old += 1,
            ReviewReason::Missing => self.missing += 1,
            ReviewReason::UnknownDate => self.unknown_date += 1,
        }
    }
}

/// Freshness of every account for one snapshot, ordered so accounts needing review come
/// first on the latest snapshot (missing, unknown date, then oldest first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotFreshness {
    pub snapshot: SnapshotId,
    pub date: Date,
    pub is_latest: bool,
    pub today: Date,
    pub rows: Vec<AccountFreshness>,
    pub counts: FreshnessCounts,
    pub review: ReviewCounts,
}

impl SnapshotFreshness {
    /// Whether `row` needs review in this snapshot report (latest snapshot only).
    pub fn row_needs_review(&self, row: &AccountFreshness) -> bool {
        self.is_latest && row.needs_review(self.today)
    }

    /// Whether Balance dates should offer the review filter (`All` vs review subset).
    /// Hidden on earlier snapshots, when nothing needs review, or when every listed row
    /// already needs review (where filtering would be a no-op).
    pub fn has_review_filter(&self) -> bool {
        let rev = self.review.total();
        self.is_latest && rev > 0 && rev < self.counts.total()
    }

    /// Ids of the active accounts needing review in this snapshot, in display order.
    /// Always empty for earlier snapshots.
    pub fn review_ids(&self) -> Vec<AccountId> {
        if !self.is_latest {
            return Vec::new();
        }
        self.rows.iter().filter(|r| r.needs_review(self.today)).map(|r| r.account).collect()
    }
}

/// Evaluates `account` at `snapshots[index]` (snapshots must be sorted oldest-first).
fn evaluate_at(snapshots: &[Snapshot], index: usize, account: &Account) -> AccountFreshness {
    let snap = &snapshots[index];
    let entry = snap.balances.iter().find(|b| b.account == account.id);
    let last_typed = snapshots[..=index]
        .iter()
        .rev()
        .find(|s| s.balances.iter().any(|b| b.account == account.id && b.by == By::Typed))
        .map(|s| s.date);
    let prev_amount = snapshots[..index]
        .iter()
        .rev()
        .find_map(|s| s.balance(account.id));

    let (balance, status, meaningful_date, meaningful_by, confirmed_unchanged) = match entry {
        None => (None, BalanceOrigin::Missing, None, None, false),
        Some(b) => match b.by {
            By::Typed => (
                Some(b.amount),
                BalanceOrigin::Typed,
                Some(snap.date),
                Some(MeaningfulBy::Typed),
                prev_amount == Some(b.amount),
            ),
            By::Priced => (
                Some(b.amount),
                BalanceOrigin::Priced,
                Some(snap.date),
                Some(MeaningfulBy::Priced),
                false,
            ),
            By::Carried | By::Kept => {
                let status = if b.by == By::Carried { BalanceOrigin::Carried } else { BalanceOrigin::Kept };
                let (m_date, m_by) = trace_origin(&snapshots[..index], account.id, b.amount);
                (Some(b.amount), status, m_date, m_by, false)
            }
        },
    };

    AccountFreshness {
        account: account.id,
        name: account.name.clone(),
        category: account.category,
        archived: account.archived,
        snapshot_date: snap.date,
        balance,
        status,
        meaningful_date,
        meaningful_by,
        last_typed,
        has_earlier_balance: prev_amount.is_some(),
        confirmed_unchanged,
    }
}

/// Walks backward through `earlier` snapshots (skipping snapshots that omit `account`) while
/// the recorded balance still equals `amount`, returning the newest `Typed` or `Priced` entry
/// that produced it. Stops if an earlier snapshot recorded a different amount, so a deleted
/// intermediate snapshot never attributes a balance to the wrong date.
fn trace_origin(earlier: &[Snapshot], account: AccountId, amount: Money) -> (Option<Date>, Option<MeaningfulBy>) {
    for s in earlier.iter().rev() {
        let Some(b) = s.balances.iter().find(|b| b.account == account) else { continue };
        if b.amount != amount {
            return (None, None);
        }
        match b.by {
            By::Typed => return (Some(s.date), Some(MeaningfulBy::Typed)),
            By::Priced => return (Some(s.date), Some(MeaningfulBy::Priced)),
            By::Carried | By::Kept => continue,
        }
    }
    (None, None)
}

/// Sort key for a snapshot's rows.
///
/// On the latest snapshot, active accounts needing review come first (Missing, then Unknown
/// date, then OlderThanLimit oldest first), followed by up-to-date active accounts (Carried/Kept
/// oldest first, then Priced oldest `last_typed` first, then Typed in creation order), and
/// archived accounts last. On an earlier snapshot (where review does not apply), active accounts
/// sort by origin and date (Missing, Carried/Kept, Priced, Typed) and archived accounts last.
fn sort_key(
    r: &AccountFreshness,
    order: usize,
    is_latest: bool,
    today: Date,
) -> (u8, u8, Option<Date>, Option<Date>, usize) {
    if r.archived {
        return (2, 0, r.meaningful_date, r.last_typed, order);
    }
    if is_latest
        && let Some(reason) = r.review_reason(today)
    {
        return match reason {
            ReviewReason::Missing => (0, 0, r.last_typed, None, order),
            ReviewReason::UnknownDate => (0, 1, r.last_typed, None, order),
            ReviewReason::OlderThanLimit => (0, 2, r.meaningful_date, r.last_typed, order),
        };
    }
    match r.status {
        BalanceOrigin::Missing => (1, 0, r.last_typed, None, order),
        BalanceOrigin::Carried | BalanceOrigin::Kept => (1, 1, r.meaningful_date, r.last_typed, order),
        BalanceOrigin::Priced => (1, 2, r.last_typed, r.meaningful_date, order),
        BalanceOrigin::Typed => (1, 3, None, None, order),
    }
}

impl Data {
    /// Freshness of accounts for `snapshot` as of `today`.
    ///
    /// On the latest snapshot every active account is included (plus any archived account
    /// recorded in it), review counts are computed via [`AccountFreshness::review_reason`], and
    /// accounts needing review sort first. On an earlier snapshot, active accounts first
    /// recorded only later (or never yet) are omitted and `review` is empty (review applies to
    /// the latest snapshot only).
    pub fn snapshot_freshness(&self, snapshot: SnapshotId, today: Date) -> Option<SnapshotFreshness> {
        let index = self.snapshots.iter().position(|s| s.id == snapshot)?;
        let snap = &self.snapshots[index];
        let is_latest = index + 1 == self.snapshots.len();
        let mut counts = FreshnessCounts::default();
        let mut review = ReviewCounts::default();
        let mut keyed: Vec<(usize, AccountFreshness)> = self
            .accounts
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                if snap.balance(a.id).is_some() {
                    return true;
                }
                !a.archived && (is_latest || self.snapshots[..index].iter().any(|s| s.balance(a.id).is_some()))
            })
            .map(|(order, a)| {
                let row = evaluate_at(&self.snapshots, index, a);
                counts.record(row.status);
                if is_latest
                    && let Some(reason) = row.review_reason(today)
                {
                    review.record(reason);
                }
                (order, row)
            })
            .collect();
        keyed.sort_by_key(|(order, r)| sort_key(r, *order, is_latest, today));
        let rows = keyed.into_iter().map(|(_, r)| r).collect();
        Some(SnapshotFreshness { snapshot, date: snap.date, is_latest, today, rows, counts, review })
    }

    /// Most recent recorded balance for `account` strictly before `date` (ignoring `exclude`,
    /// such as a snapshot being moved to `date`). Matches `evaluate_at`'s `prev_amount` check
    /// for `confirmed_unchanged`.
    pub fn previous_balance_before(&self, date: Date, account: AccountId, exclude: Option<SnapshotId>) -> Option<Money> {
        self.snapshots
            .iter()
            .rev()
            .filter(|s| s.date < date && Some(s.id) != exclude)
            .find_map(|s| s.balance(account))
    }

    /// Freshness of one account in `snapshot`.
    pub fn account_freshness_at(&self, snapshot: SnapshotId, account: AccountId) -> Option<AccountFreshness> {
        let index = self.snapshots.iter().position(|s| s.id == snapshot)?;
        let acc = self.account(account)?;
        Some(evaluate_at(&self.snapshots, index, acc))
    }

    /// Freshness of `account` in the newest snapshot that recorded a balance for it.
    /// Returns `None` if the account doesn't exist or has never been recorded in any snapshot.
    pub fn latest_account_freshness(&self, account: AccountId) -> Option<AccountFreshness> {
        let acc = self.account(account)?;
        let index = self.snapshots.iter().rposition(|s| s.balance(account).is_some())?;
        Some(evaluate_at(&self.snapshots, index, acc))
    }
}

#[cfg(test)]
#[path = "freshness_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "freshness_review_tests.rs"]
mod review_tests;
