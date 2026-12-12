//! Net worth data: accounts and dated snapshots of their balances.

use serde::{Deserialize, Serialize};

use super::{AccountId, Data, Date, Money, SnapshotId};

/// Whether an account adds to net worth or subtracts from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccountKind {
    Asset,
    Liability,
}

/// What an account is. Its [`AccountKind`] follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountCategory {
    Cash,
    Investment,
    Retirement,
    /// Coins on an exchange or in a wallet (the place says which).
    Crypto,
    Property,
    Vehicle,
    OtherAsset,
    Mortgage,
    Loan,
    CreditCard,
    OtherLiability,
}

impl AccountCategory {
    /// Every category, assets first, in the order pickers list them.
    pub const ALL: [AccountCategory; 11] = [
        AccountCategory::Cash,
        AccountCategory::Investment,
        AccountCategory::Retirement,
        AccountCategory::Crypto,
        AccountCategory::Property,
        AccountCategory::Vehicle,
        AccountCategory::OtherAsset,
        AccountCategory::Mortgage,
        AccountCategory::Loan,
        AccountCategory::CreditCard,
        AccountCategory::OtherLiability,
    ];

    pub fn kind(self) -> AccountKind {
        match self {
            AccountCategory::Mortgage
            | AccountCategory::Loan
            | AccountCategory::CreditCard
            | AccountCategory::OtherLiability => AccountKind::Liability,
            _ => AccountKind::Asset,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AccountCategory::Cash => "Cash",
            AccountCategory::Investment => "Investment",
            AccountCategory::Retirement => "Retirement",
            AccountCategory::Crypto => "Crypto",
            AccountCategory::Property => "Property",
            AccountCategory::Vehicle => "Vehicle",
            AccountCategory::OtherAsset => "Other asset",
            AccountCategory::Mortgage => "Mortgage",
            AccountCategory::Loan => "Loan",
            AccountCategory::CreditCard => "Credit card",
            AccountCategory::OtherLiability => "Other liability",
        }
    }
}

/// An account. Deleting one that has history archives it instead ([`Data::delete_account`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub name: String,
    pub category: AccountCategory,
    /// Hidden from "Update balances" and new snapshots; still shown in history.
    #[serde(default)]
    pub archived: bool,
    /// Where it is held ("Fidelity"); empty for nowhere. Accounts are grouped by it
    /// (`model::places`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    /// How withdrawals are taxed, once set on the Retirement page (`None`: a guess from its
    /// kind and name, `model::retire`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<super::retire::TaxTreatment>,
}

impl Account {
    pub fn kind(&self) -> AccountKind {
        self.category.kind()
    }

    pub fn is_liability(&self) -> bool {
        self.kind() == AccountKind::Liability
    }
}

/// One account's balance in a snapshot. Liabilities are positive amounts owed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub account: AccountId,
    pub amount: Money,
    /// How it came to be recorded (typed, or by a price refresh: `model::prices`).
    #[serde(default, skip_serializing_if = "super::prices::By::is_typed")]
    pub by: super::prices::By,
}

/// Every account's balance on one date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: SnapshotId,
    pub date: Date,
    #[serde(default)]
    pub note: String,
    pub balances: Vec<Balance>,
}

/// A snapshot's sums. `net_worth = assets - liabilities`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub assets: Money,
    pub liabilities: Money,
    pub net_worth: Money,
}

impl Snapshot {
    /// This snapshot's balance for `account`, if it recorded one.
    pub fn balance(&self, account: AccountId) -> Option<Money> {
        self.balances.iter().find(|b| b.account == account).map(|b| b.amount)
    }

    /// Assets, liabilities and net worth, classifying each balance by its account in
    /// `accounts` (archived ones included). Balances of unknown accounts are ignored.
    pub fn totals(&self, accounts: &[Account]) -> Totals {
        let mut t = Totals::default();
        for b in &self.balances {
            match accounts.iter().find(|a| a.id == b.account).map(Account::kind) {
                Some(AccountKind::Asset) => t.assets += b.amount,
                Some(AccountKind::Liability) => t.liabilities += b.amount,
                None => {}
            }
        }
        t.net_worth = t.assets - t.liabilities;
        t
    }
}

impl Data {
    pub fn account(&self, id: AccountId) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// Accounts that are not archived, in the order they were added.
    pub fn active_accounts(&self) -> impl Iterator<Item = &Account> {
        self.accounts.iter().filter(|a| !a.archived)
    }

    /// The newest snapshot.
    pub fn latest_snapshot(&self) -> Option<&Snapshot> {
        self.snapshots.last()
    }

    /// The snapshot before the newest one.
    pub fn previous_snapshot(&self) -> Option<&Snapshot> {
        self.snapshots.len().checked_sub(2).and_then(|i| self.snapshots.get(i))
    }

    /// The account's balance in the newest snapshot that recorded it.
    pub fn latest_balance(&self, id: AccountId) -> Option<Money> {
        self.snapshots.iter().rev().find_map(|s| s.balance(id))
    }

    /// Totals of the newest snapshot (zeros with none).
    pub fn current_totals(&self) -> Totals {
        self.latest_snapshot().map(|s| s.totals(&self.accounts)).unwrap_or_default()
    }

    /// Adds an account and returns its id. `name` is trimmed; validation (non-empty, unique)
    /// is the caller's.
    pub fn add_account(&mut self, name: &str, category: AccountCategory) -> AccountId {
        let id = AccountId(self.new_id());
        self.accounts.push(Account { id, name: name.trim().to_owned(), category, archived: false, place: String::new(), tax: None });
        id
    }

    /// Whether any snapshot records a balance for the account.
    pub fn account_has_history(&self, id: AccountId) -> bool {
        self.snapshots.iter().any(|s| s.balance(id).is_some())
    }

    /// Deletes the account, or archives it when snapshots record it, so history stays intact.
    /// Returns true if it was archived rather than removed.
    pub fn delete_account(&mut self, id: AccountId) -> bool {
        if self.account_has_history(id) {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
                a.archived = true;
            }
            true
        } else {
            self.accounts.retain(|a| a.id != id);
            self.holdings.retain(|h| h.account != id);
            for s in &mut self.scenarios {
                s.assumptions.retain(|x| x.account != id);
            }
            false
        }
    }

    /// Records a snapshot on `date`, replacing any snapshot already on that date (keeping its
    /// id), and keeps snapshots sorted. Returns the snapshot's id.
    pub fn upsert_snapshot(&mut self, date: Date, note: &str, balances: Vec<Balance>) -> SnapshotId {
        if let Some(s) = self.snapshots.iter_mut().find(|s| s.date == date) {
            s.note = note.trim().to_owned();
            s.balances = balances;
            return s.id;
        }
        let id = SnapshotId(self.new_id());
        let at = self.snapshots.partition_point(|s| s.date < date);
        self.snapshots.insert(at, Snapshot { id, date, note: note.trim().to_owned(), balances });
        id
    }

    /// Records one account's balance on `date`: into that date's snapshot if there is one,
    /// else into a new snapshot that carries every other active account's latest balance
    /// forward (so totals don't drop to just this account).
    pub fn record_balance(&mut self, date: Date, account: AccountId, amount: Money) -> SnapshotId {
        if let Some(s) = self.snapshots.iter_mut().find(|s| s.date == date) {
            match s.balances.iter_mut().find(|b| b.account == account) {
                Some(b) => b.amount = amount,
                None => s.balances.push(Balance { account, amount, by: Default::default() }),
            }
            return s.id;
        }
        let mut balances: Vec<Balance> = self
            .active_accounts()
            .filter(|a| a.id != account)
            .filter_map(|a| {
                let before = self.snapshots.iter().rev().filter(|s| s.date < date).find_map(|s| s.balance(a.id));
                // Brought along, not typed: a price refresh that day may still update it.
                before.map(|amount| Balance { account: a.id, amount, by: super::prices::By::Kept })
            })
            .collect();
        balances.push(Balance { account, amount, by: Default::default() });
        self.upsert_snapshot(date, "", balances)
    }
}

// ---------------------------------------------------------------------------------------------
// Net worth arithmetic: changes between snapshots, comparison, history. Pure; tested in
// `accounts_tests.rs`. Views only format what these return.

impl Totals {
    /// Each figure's change from `before` to `self`.
    pub fn since(self, before: Totals) -> Totals {
        Totals {
            assets: self.assets - before.assets,
            liabilities: self.liabilities - before.liabilities,
            net_worth: self.net_worth - before.net_worth,
        }
    }
}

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

    /// The `from` snapshot's totals (equal to its [`Snapshot::totals`]).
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
    pub fn snapshot(&self, id: SnapshotId) -> Option<&Snapshot> {
        self.snapshots.iter().find(|s| s.id == id)
    }

    /// The snapshot on `date`, if there is one.
    pub fn snapshot_on(&self, date: Date) -> Option<&Snapshot> {
        self.snapshots.iter().find(|s| s.date == date)
    }

    /// The snapshot just before `id` in date order.
    pub fn snapshot_before(&self, id: SnapshotId) -> Option<&Snapshot> {
        let i = self.snapshots.iter().position(|s| s.id == id)?;
        i.checked_sub(1).and_then(|j| self.snapshots.get(j))
    }

    /// Whether an active account other than `except` is already called `name` (ignoring case
    /// and surrounding space).
    pub fn name_taken(&self, name: &str, except: Option<AccountId>) -> bool {
        let name = name.trim().to_lowercase();
        self.active_accounts().any(|a| Some(a.id) != except && a.name.to_lowercase() == name)
    }

    /// Renames an account and changes its category. Returns false if there's no such account.
    pub fn update_account(&mut self, id: AccountId, name: &str, category: AccountCategory) -> bool {
        let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) else { return false };
        a.name = name.trim().to_owned();
        a.category = category;
        true
    }

    /// Archives (hides from new snapshots) or restores an account.
    pub fn set_archived(&mut self, id: AccountId, archived: bool) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
            a.archived = archived;
        }
    }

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
    /// accounts that no longer exist are left out (as [`Snapshot::totals`] does).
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
        (0..self.snapshots.len()).filter_map(|i| self.history_at(i)).collect()
    }

    /// The `i`th snapshot (oldest first) as a history entry: what a list row shows without
    /// building the whole history.
    pub fn history_at(&self, i: usize) -> Option<HistoryEntry> {
        let s = self.snapshots.get(i)?;
        let totals = s.totals(&self.accounts);
        let change = i.checked_sub(1).and_then(|p| self.snapshots.get(p)).map(|p| totals.since(p.totals(&self.accounts)));
        Some(HistoryEntry { id: s.id, date: s.date, note: s.note.clone(), totals, change })
    }

    /// What the "Update balances" form lists, assets first, each prefilled. A new snapshot
    /// (`editing` = `None`) lists every active account with its latest balance. Editing a
    /// snapshot lists the accounts it records (archived ones included) with those balances,
    /// plus active accounts it lacks, empty.
    pub fn balance_form(&self, editing: Option<SnapshotId>) -> Vec<(AccountId, Option<Money>)> {
        let snap = editing.and_then(|id| self.snapshot(id));
        let mut rows: Vec<(AccountKind, AccountId, Option<Money>)> = self
            .accounts
            .iter()
            .filter_map(|a| match snap {
                Some(s) => {
                    let b = s.balance(a.id);
                    (b.is_some() || !a.archived).then_some((a.kind(), a.id, b))
                }
                None => (!a.archived).then(|| (a.kind(), a.id, self.latest_balance(a.id))),
            })
            .collect();
        rows.sort_by_key(|(kind, ..)| *kind == AccountKind::Liability);
        rows.into_iter().map(|(_, id, b)| (id, b)).collect()
    }

    /// The snapshot that saving the form on `date` would replace: the one already on that date,
    /// unless it's the snapshot being edited.
    pub fn snapshot_replaced(&self, editing: Option<SnapshotId>, date: Date) -> Option<&Snapshot> {
        self.snapshot_on(date).filter(|s| Some(s.id) != editing)
    }

    /// Saves the "Update balances" form: records `balances` on `date`, replacing any snapshot on
    /// that date. When `editing` names a snapshot whose date was changed, it is moved (removed
    /// from its old date) rather than copied. Returns the saved snapshot's id.
    pub fn save_snapshot(&mut self, editing: Option<SnapshotId>, date: Date, note: &str, balances: Vec<Balance>) -> SnapshotId {
        if let Some(id) = editing
            && self.snapshot(id).is_some_and(|s| s.date != date)
        {
            self.delete_snapshot(id);
        }
        self.upsert_snapshot(date, note, balances)
    }

    /// Removes a snapshot. Returns whether it existed.
    pub fn delete_snapshot(&mut self, id: SnapshotId) -> bool {
        let before = self.snapshots.len();
        self.snapshots.retain(|s| s.id != id);
        self.snapshots.len() != before
    }
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
