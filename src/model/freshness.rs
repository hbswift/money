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
    /// Whether this balance has not been typed or repriced in this snapshot.
    pub fn needs_attention(self) -> bool {
        matches!(self, BalanceOrigin::Carried | BalanceOrigin::Kept | BalanceOrigin::Missing)
    }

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

    /// Active accounts whose balance in this snapshot was carried, kept, or not recorded.
    /// Archived accounts are closed and never flagged for review.
    pub fn needs_attention(&self) -> bool {
        !self.archived && self.status.needs_attention()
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

    /// Accounts whose balance in this snapshot is carried forward, kept unchanged, or missing.
    pub fn attention(&self) -> usize {
        self.carried + self.kept + self.missing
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

/// Freshness of every account for one snapshot, ordered so accounts needing attention come
/// first (oldest first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotFreshness {
    pub snapshot: SnapshotId,
    pub date: Date,
    pub rows: Vec<AccountFreshness>,
    pub counts: FreshnessCounts,
}

impl SnapshotFreshness {
    /// Ids of the active accounts needing attention, in display order.
    pub fn attention_ids(&self) -> Vec<AccountId> {
        self.rows.iter().filter(|r| r.needs_attention()).map(|r| r.account).collect()
    }

    /// Origin counts for active accounts only (drives the actionable headline, filter count
    /// and Review button so archived accounts never inflate review counts).
    pub fn attention_counts(&self) -> FreshnessCounts {
        let mut c = FreshnessCounts::default();
        for r in self.rows.iter().filter(|r| !r.archived) {
            c.record(r.status);
        }
        c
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

/// Sort key placing active attention-needed accounts first (Missing, then Carried/Kept oldest
/// first), then Prices refreshed (oldest `last_typed` first), then Typed in creation order,
/// and archived accounts last.
fn sort_key(r: &AccountFreshness, order: usize) -> (u8, Option<Date>, Option<Date>, usize) {
    if r.archived {
        return (4, r.meaningful_date, r.last_typed, order);
    }
    match r.status {
        BalanceOrigin::Missing => (0, r.last_typed, None, order),
        BalanceOrigin::Carried | BalanceOrigin::Kept => (1, r.meaningful_date, r.last_typed, order),
        BalanceOrigin::Priced => (2, r.last_typed, r.meaningful_date, order),
        BalanceOrigin::Typed => (3, None, None, order),
    }
}

impl Data {
    /// Freshness of accounts for `snapshot`, sorted with active accounts needing attention
    /// first. For the latest snapshot every active account is included (plus any archived
    /// account recorded in it). For an earlier snapshot, active accounts first recorded only
    /// in later snapshots (or never yet) are omitted so they don't show as missing in history.
    pub fn snapshot_freshness(&self, snapshot: SnapshotId) -> Option<SnapshotFreshness> {
        let index = self.snapshots.iter().position(|s| s.id == snapshot)?;
        let snap = &self.snapshots[index];
        let is_latest = index + 1 == self.snapshots.len();
        let mut counts = FreshnessCounts::default();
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
                (order, row)
            })
            .collect();
        keyed.sort_by_key(|(order, r)| sort_key(r, *order));
        let rows = keyed.into_iter().map(|(_, r)| r).collect();
        Some(SnapshotFreshness { snapshot, date: snap.date, rows, counts })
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
