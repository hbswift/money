//! Snapshot comparison, account status, and history arithmetic.

use std::collections::HashMap;

use super::accounts::{AccountCategory, AccountKind, Totals};
use super::{AccountId, Data, Date, Money, SnapshotId};

/// One account's balance in two snapshots, `from` (older, usually) and `to`. A side is `None`
/// when that snapshot has no balance for the account (opened or closed in between).
#[derive(Clone, Debug, PartialEq)]
pub struct CompareRow {
    pub account: AccountId,
    pub name: String,
    pub category: AccountCategory,
    pub archived: bool,
    pub from: Option<Money>,
    pub to: Option<Money>,
}

impl CompareRow {
    /// `to − from`, a missing side counting as zero.
    pub fn change(&self) -> Money {
        self.to.unwrap_or(Money::ZERO) - self.from.unwrap_or(Money::ZERO)
    }

    /// The change as a fraction of `from`: `None` when a side is missing or `from` is zero.
    pub fn ratio(&self) -> Option<f64> {
        self.from?.change_ratio(self.to?)
    }

    pub fn is_liability(&self) -> bool {
        self.category.kind() == AccountKind::Liability
    }
}

/// Two snapshots side by side: every account either records, assets then liabilities, each in
/// the order the accounts were added.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub from: SnapshotId,
    pub from_date: Date,
    pub to: SnapshotId,
    pub to_date: Date,
    pub assets: Vec<CompareRow>,
    pub liabilities: Vec<CompareRow>,
}

impl Comparison {
    fn sums(&self, side: impl Fn(&CompareRow) -> Option<Money>) -> Totals {
        let sum = |rows: &[CompareRow]| rows.iter().filter_map(&side).sum::<Money>();
        let (assets, liabilities) = (sum(&self.assets), sum(&self.liabilities));
        Totals { assets, liabilities, net_worth: assets - liabilities }
    }

    /// The `from` snapshot's totals (equal to its [`super::Snapshot::totals`]).
    pub fn totals_from(&self) -> Totals {
        self.sums(|r| r.from)
    }

    /// The `to` snapshot's totals.
    pub fn totals_to(&self) -> Totals {
        self.sums(|r| r.to)
    }

    /// How each total changed from `from` to `to`.
    pub fn change(&self) -> Totals {
        self.totals_to().since(self.totals_from())
    }

    /// The account's row, if either snapshot records it.
    pub fn row(&self, id: AccountId) -> Option<&CompareRow> {
        self.assets.iter().chain(&self.liabilities).find(|r| r.account == id)
    }
}

/// An account's latest balance and how it moved since the snapshot before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AccountStatus {
    /// The newest balance recorded for it.
    pub balance: Option<Money>,
    /// The date of the snapshot `balance` comes from.
    pub as_of: Option<Date>,
    /// Change since the previous snapshot, when both it and the latest record the account.
    pub change: Option<Money>,
    /// `change` as a fraction of the previous balance (`None` from zero).
    pub ratio: Option<f64>,
    /// The latest snapshot records it and the one before doesn't: it's new since then.
    pub is_new: bool,
}

/// One snapshot in the history list and chart.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub id: SnapshotId,
    pub date: Date,
    pub note: String,
    pub totals: Totals,
    /// Change from the snapshot before (none for the first).
    pub change: Option<Totals>,
}

impl Data {
    /// The account's latest balance and its change since the previous snapshot.
    pub fn account_status(&self, id: AccountId) -> AccountStatus {
        let newest = self.snapshots.iter().rev().find_map(|s| s.balance(id).map(|b| (s.date, b)));
        let Some((as_of, balance)) = newest else { return AccountStatus::default() };
        let mut status = AccountStatus { balance: Some(balance), as_of: Some(as_of), ..AccountStatus::default() };
        let in_latest = self.latest_snapshot().is_some_and(|s| s.date == as_of);
        if let (true, Some(prev)) = (in_latest, self.previous_snapshot()) {
            match prev.balance(id) {
                Some(p) => {
                    status.change = Some(balance - p);
                    status.ratio = p.change_ratio(balance);
                }
                None => status.is_new = true,
            }
        }
        status
    }

    /// Compares two snapshots account by account. `None` if either doesn't exist. Balances of
    /// accounts that no longer exist are left out (as [`super::Snapshot::totals`] does).
    pub fn compare(&self, from: SnapshotId, to: SnapshotId) -> Option<Comparison> {
        let (a, b) = (self.snapshot(from)?, self.snapshot(to)?);
        let mut c = Comparison { from, from_date: a.date, to, to_date: b.date, assets: Vec::new(), liabilities: Vec::new() };
        for acc in &self.accounts {
            let (x, y) = (a.balance(acc.id), b.balance(acc.id));
            if x.is_none() && y.is_none() {
                continue;
            }
            let row = CompareRow { account: acc.id, name: acc.name.clone(), category: acc.category, archived: acc.archived, from: x, to: y };
            if row.is_liability() { c.liabilities.push(row) } else { c.assets.push(row) }
        }
        Some(c)
    }

    /// The default comparison: the latest snapshot against the one before it.
    pub fn latest_comparison(&self) -> Option<Comparison> {
        self.compare(self.previous_snapshot()?.id, self.latest_snapshot()?.id)
    }

    /// Every snapshot, oldest first, with its totals and change from the one before.
    pub fn history(&self) -> Vec<HistoryEntry> {
        let kinds: HashMap<AccountId, AccountKind> =
            self.accounts.iter().map(|a| (a.id, a.kind())).collect();
        let mut prev: Option<Totals> = None;
        self.snapshots.iter().map(|s| {
            let mut totals = Totals::default();
            for b in &s.balances {
                match kinds.get(&b.account) {
                    Some(AccountKind::Asset) => totals.assets += b.amount,
                    Some(AccountKind::Liability) => totals.liabilities += b.amount,
                    None => {}
                }
            }
            totals.net_worth = totals.assets - totals.liabilities;
            let change = prev.map(|p| totals.since(p));
            prev = Some(totals);
            HistoryEntry { id: s.id, date: s.date, note: s.note.clone(), totals, change }
        }).collect()
    }

    /// The `i`th snapshot (oldest first) as a history entry: what a list row shows without
    /// building the whole history.
    pub fn history_at(&self, i: usize) -> Option<HistoryEntry> {
        let s = self.snapshots.get(i)?;
        let totals = s.totals(&self.accounts);
        let change = i.checked_sub(1).and_then(|p| self.snapshots.get(p)).map(|p| totals.since(p.totals(&self.accounts)));
        Some(HistoryEntry { id: s.id, date: s.date, note: s.note.clone(), totals, change })
    }
}
