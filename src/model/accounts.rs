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
    pub const ALL: [AccountCategory; 10] = [
        AccountCategory::Cash,
        AccountCategory::Investment,
        AccountCategory::Retirement,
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
        self.accounts.push(Account { id, name: name.trim().to_owned(), category, archived: false });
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
                None => s.balances.push(Balance { account, amount }),
            }
            return s.id;
        }
        let mut balances: Vec<Balance> = self
            .active_accounts()
            .filter(|a| a.id != account)
            .filter_map(|a| {
                let before = self.snapshots.iter().rev().filter(|s| s.date < date).find_map(|s| s.balance(a.id));
                before.map(|amount| Balance { account: a.id, amount })
            })
            .collect();
        balances.push(Balance { account, amount });
        self.upsert_snapshot(date, "", balances)
    }
}

// Net worth arithmetic goes here (pure functions + tests in model/tests.rs or a sibling file):
// change since the previous snapshot per account and in total, comparing two snapshots, the
// net-worth-over-time series.
