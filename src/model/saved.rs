//! Saved versus grew (B4): how much of a balance's change between two snapshots the owner paid
//! in, and how much is growth and costs.
//!
//! - **C**, the change to net worth: for an asset the later balance less the earlier; for a debt
//!   the earlier amount owed less the later (a falling debt raises net worth). Both endpoints
//!   must be recorded.
//! - **P**, net paid in, belongs to an **adjacent** pair of snapshots. A snapshot is the opening
//!   of its date, so a pair [E, L) holds the bills dated E up to the day before L. When a bill
//!   that says it pays the debt falls in the pair, P is the signed sum of those bills plus an
//!   optional adjustment (never typed again); otherwise P is the amount the owner entered, or
//!   unknown. Over a longer span P is the sum of its adjacent pairs, known only when every one
//!   is (and every intervening balance is recorded).
//! - **G**, growth and costs, is C − P, so P + G = C to the cent. Unknown P leaves G unknown.
//!
//! Worked example (the household, Oct 1 to Nov 1, 2026): the mortgage owed $395,409.49 then
//! $394,828.92, so C = +$580.57; the Oct 5 bill of $2,640.00 pays it, so P = +$2,640.00 and G
//! = −$2,059.43. An adjustment of −$100 makes P $2,540.00 and G −$1,959.43.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::expenses::Bill;
use super::{AccountId, Data, Date, Money, SnapshotId};

/// What the owner entered for an account over an adjacent pair of snapshots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaidIn {
    pub account: AccountId,
    pub from: SnapshotId,
    pub to: SnapshotId,
    /// Net paid in, entered (used when no linked bill falls in the pair).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Money>,
    /// A signed change to the linked bills' sum (new borrowing as a negative amount).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjustment: Option<Money>,
}

/// An adjacent pair's net paid in, and where it came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paid {
    /// `None`: unknown.
    pub amount: Option<Money>,
    /// Linked bills in the pair (0: the amount is the one entered).
    pub bills: usize,
    pub adjustment: Option<Money>,
}

/// One account's line over two snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitRow {
    pub account: AccountId,
    pub liability: bool,
    pub earlier: Option<Money>,
    pub later: Option<Money>,
    /// Change to net worth; `None` without both endpoints.
    pub change: Option<Money>,
    pub paid: Option<Money>,
    pub growth: Option<Money>,
    /// Linked bills over the span.
    pub bills: usize,
}

/// The table: each account's line and the totals over the accounts known on all three.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    pub rows: Vec<SplitRow>,
    pub paid: Money,
    pub growth: Money,
    pub change: Money,
    /// Rows with P (and so G) known.
    pub known: usize,
    /// Rows with both balances but no P.
    pub unknown: usize,
    /// Rows missing an endpoint.
    pub unrecorded: usize,
}

/// Pre-indexed linked bills and `paid_in` entries over a sorted snapshot slice `span`, so
/// [`Data::split`] and [`Data::change_breakdown`] scan bills and `paid_in` entries once per span
/// (and sort only the matched bill buckets) instead of repeating those scans for every account and
/// interval.
pub(super) struct SpanIndex<'a> {
    bills: HashMap<(AccountId, usize), Vec<&'a Bill>>,
    entries: HashMap<(AccountId, usize), &'a PaidIn>,
}

impl<'a> SpanIndex<'a> {
    pub(super) fn new(data: &'a Data, span: &[super::Snapshot]) -> Self {
        let mut bills: HashMap<(AccountId, usize), Vec<&'a Bill>> = HashMap::new();
        let mut entries: HashMap<(AccountId, usize), &'a PaidIn> = HashMap::new();
        if span.len() < 2 {
            return Self { bills, entries };
        }
        let first = span[0].date;
        let last = span[span.len() - 1].date;
        for bill in &data.bills {
            let Some(acc) = bill.debt else { continue };
            if bill.date < first || bill.date >= last {
                continue;
            }
            let idx = span.partition_point(|s| s.date <= bill.date).saturating_sub(1);
            if idx + 1 < span.len() {
                bills.entry((acc, idx)).or_default().push(bill);
            }
        }
        for list in bills.values_mut() {
            list.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
        }
        let pair_idx: HashMap<(SnapshotId, SnapshotId), usize> = span
            .windows(2)
            .enumerate()
            .map(|(k, w)| ((w[0].id, w[1].id), k))
            .collect();
        for p in &data.paid_in {
            if let Some(&k) = pair_idx.get(&(p.from, p.to)) {
                entries.entry((p.account, k)).or_insert(p);
            }
        }
        Self { bills, entries }
    }

    pub(super) fn linked(&self, account: AccountId, pair: usize) -> &[&'a Bill] {
        self.bills.get(&(account, pair)).map_or(&[], Vec::as_slice)
    }

    pub(super) fn paid_pair(&self, account: AccountId, pair: usize) -> Paid {
        let bills = self.linked(account, pair);
        let entry = self.entries.get(&(account, pair)).copied();
        if !bills.is_empty() {
            let adjustment = entry.and_then(|p| p.adjustment);
            let sum: Money = bills.iter().map(|b| b.amount).sum::<Money>() + adjustment.unwrap_or_default();
            return Paid { amount: Some(sum), bills: bills.len(), adjustment };
        }
        Paid { amount: entry.and_then(|p| p.amount), bills: 0, adjustment: None }
    }

    pub(super) fn paid_span(&self, span: &[super::Snapshot], account: AccountId) -> (Option<Money>, usize) {
        if span.len() < 2 {
            return (None, 0);
        }
        let mut total = Some(Money::ZERO);
        let mut bills = 0;
        for (k, w) in span.windows(2).enumerate() {
            let both = w[0].balance(account).is_some() && w[1].balance(account).is_some();
            let p = self.paid_pair(account, k);
            bills += p.bills;
            total = match (total, p.amount, both) {
                (Some(t), Some(a), true) => Some(t + a),
                _ => None,
            };
        }
        (total, bills)
    }
}

impl Data {
    /// The snapshot right after `id`, if any.
    pub fn snapshot_after(&self, id: SnapshotId) -> Option<&super::Snapshot> {
        let i = self.snapshots.iter().position(|s| s.id == id)?;
        self.snapshots.get(i + 1)
    }

    /// Bills dated in [from, to) that say they pay `account`, oldest first.
    pub fn linked_between(&self, account: AccountId, from: Date, to: Date) -> Vec<&Bill> {
        let mut v: Vec<&Bill> = self.bills.iter().filter(|b| b.debt == Some(account) && from <= b.date && b.date < to).collect();
        v.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
        v
    }

    fn entry(&self, account: AccountId, from: SnapshotId, to: SnapshotId) -> Option<&PaidIn> {
        self.paid_in.iter().find(|p| p.account == account && p.from == from && p.to == to)
    }

    /// Net paid in over an adjacent pair.
    pub fn paid_pair(&self, account: AccountId, from: SnapshotId, to: SnapshotId) -> Paid {
        let (Some(e), Some(l)) = (self.snapshot(from), self.snapshot(to)) else { return Paid::default() };
        let entry = self.entry(account, from, to);
        let bills = self.linked_between(account, e.date, l.date);
        if !bills.is_empty() {
            let adjustment = entry.and_then(|p| p.adjustment);
            let sum: Money = bills.iter().map(|b| b.amount).sum::<Money>() + adjustment.unwrap_or_default();
            return Paid { amount: Some(sum), bills: bills.len(), adjustment };
        }
        Paid { amount: entry.and_then(|p| p.amount), bills: 0, adjustment: None }
    }

    /// Net paid in from snapshot `e` to `l` (adjacent pairs summed), and the linked bills.
    pub fn paid_span(&self, account: AccountId, e: SnapshotId, l: SnapshotId) -> (Option<Money>, usize) {
        let (Some(i), Some(j)) = (self.snapshots.iter().position(|s| s.id == e), self.snapshots.iter().position(|s| s.id == l)) else { return (None, 0) };
        if j <= i {
            return (None, 0);
        }
        let mut total = Some(Money::ZERO);
        let mut bills = 0;
        for w in self.snapshots[i..=j].windows(2) {
            let both = w[0].balance(account).is_some() && w[1].balance(account).is_some();
            let p = self.paid_pair(account, w[0].id, w[1].id);
            bills += p.bills;
            total = match (total, p.amount, both) {
                (Some(t), Some(a), true) => Some(t + a),
                _ => None,
            };
        }
        (total, bills)
    }

    /// The table from snapshot `e` to `l` (in either order): every account recorded in either.
    pub fn split(&self, e: SnapshotId, l: SnapshotId) -> Option<Split> {
        let (mut a, mut b) = (self.snapshot(e)?, self.snapshot(l)?);
        if a.date > b.date {
            std::mem::swap(&mut a, &mut b);
        }
        if a.id == b.id {
            return Some(self.split_with_index(a, b, &[], None));
        }
        let i = self.snapshots.iter().position(|s| s.id == a.id)?;
        let j = self.snapshots.iter().position(|s| s.id == b.id)?;
        let span = &self.snapshots[i..=j];
        let index = SpanIndex::new(self, span);
        Some(self.split_with_index(a, b, span, Some(&index)))
    }

    pub(super) fn split_with_index(
        &self,
        a: &super::Snapshot,
        b: &super::Snapshot,
        span: &[super::Snapshot],
        index: Option<&SpanIndex<'_>>,
    ) -> Split {
        let mut rows = Vec::new();
        for acc in &self.accounts {
            let (earlier, later) = (a.balance(acc.id), b.balance(acc.id));
            if earlier.is_none() && later.is_none() {
                continue;
            }
            let liability = acc.is_liability();
            let change = match (earlier, later) {
                (Some(x), Some(y)) => Some(if liability { x - y } else { y - x }),
                _ => None,
            };
            let (paid, bills) = match (change, index) {
                (Some(_), Some(idx)) => idx.paid_span(span, acc.id),
                _ => (None, 0),
            };
            let growth = change.zip(paid).map(|(c, p)| c - p);
            rows.push(SplitRow { account: acc.id, liability, earlier, later, change, paid, growth, bills });
        }
        let known: Vec<&SplitRow> = rows.iter().filter(|r| r.growth.is_some()).collect();
        Split {
            paid: known.iter().filter_map(|r| r.paid).sum(),
            growth: known.iter().filter_map(|r| r.growth).sum(),
            change: known.iter().filter_map(|r| r.change).sum(),
            known: known.len(),
            unknown: rows.iter().filter(|r| r.change.is_some() && r.paid.is_none()).count(),
            unrecorded: rows.iter().filter(|r| r.change.is_none()).count(),
            rows,
        }
    }

    /// Records what was entered for an adjacent pair (both `None`: the entry goes).
    pub fn set_paid_in(&mut self, account: AccountId, from: SnapshotId, to: SnapshotId, amount: Option<Money>, adjustment: Option<Money>) {
        self.paid_in.retain(|p| !(p.account == account && p.from == from && p.to == to));
        if amount.is_some() || adjustment.is_some() {
            self.paid_in.push(PaidIn { account, from, to, amount, adjustment });
        }
    }

    /// Entries whose pair is no longer adjacent (a snapshot came between, or went), or whose
    /// account no longer has a balance recorded at both ends (one was cleared).
    pub fn broken_paid_in(&self) -> usize {
        self.paid_in.iter().filter(|p| !self.holds(p)).count()
    }

    /// Removes the entries [`Data::broken_paid_in`] counts.
    pub fn prune_paid_in(&mut self) {
        let keep: Vec<bool> = self.paid_in.iter().map(|p| self.holds(p)).collect();
        let mut it = keep.into_iter();
        self.paid_in.retain(|_| it.next().unwrap_or(false));
    }

    /// Whether `p` still stands: its pair adjacent, its account recorded at both ends.
    fn holds(&self, p: &PaidIn) -> bool {
        let recorded = |id: SnapshotId| self.snapshot(id).is_some_and(|s| s.balance(p.account).is_some());
        self.adjacent(p.from, p.to) && recorded(p.from) && recorded(p.to)
    }

    fn adjacent(&self, from: SnapshotId, to: SnapshotId) -> bool {
        self.snapshot_after(from).is_some_and(|s| s.id == to)
    }

    /// How many entries saving `balances` as the snapshot dated `date` (new, or `moving` to
    /// that date) would break. Worked out on the save itself (`Data::save_snapshot` on a
    /// copy, with the balances proposed), so what is counted is what saving would remove.
    pub fn paid_in_broken_by(&self, date: Date, moving: Option<SnapshotId>, balances: &[super::Balance]) -> usize {
        let mut d = self.clone();
        d.save_snapshot(moving, date, "", balances.to_vec());
        d.broken_paid_in()
    }
}

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;
