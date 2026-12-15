//! The "Update balances" form's data: what it lists, what saving it would replace, and saving
//! it. Part of net worth (`accounts.rs` has the accounts and snapshots themselves).

use super::{AccountId, AccountKind, Balance, Data, Date, Money, Snapshot, SnapshotId};

impl Data {
    /// What the "Update balances" form lists, assets first, each prefilled. A new snapshot
    /// (`source` = `None`) lists every active account with its latest balance. Editing or replacing a
    /// snapshot lists the accounts it records (archived ones included) with those balances,
    /// plus active accounts it lacks, empty.
    pub fn balance_form(&self, source: Option<SnapshotId>) -> Vec<(AccountId, Option<Money>)> {
        let snap = source.and_then(|id| self.snapshot(id));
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
    /// that date. When `editing` names a snapshot whose date was changed, it is moved rather
    /// than copied: to a free date it keeps its id (so what Saved vs grew holds for its pairs
    /// stays while it keeps its neighbours); onto another snapshot's date it goes, and that
    /// one is replaced. Returns the saved snapshot's id.
    pub fn save_snapshot(&mut self, editing: Option<SnapshotId>, date: Date, note: &str, mut balances: Vec<Balance>) -> SnapshotId {
        // The form groups assets before debts, but a price refresh records accounts in
        // creation order. A replacement with no edits must leave Undo available.
        if let Some(from) = editing.and_then(|id| self.snapshot(id)).or_else(|| self.snapshot_on(date)) {
            balances.sort_by_cached_key(|b| from.balances.iter().position(|old| old.account == b.account).unwrap_or(usize::MAX));
        }
        if let Some(id) = editing
            && self.snapshot(id).is_some_and(|s| s.date != date)
        {
            if self.snapshot_on(date).is_some() {
                self.delete_snapshot(id);
            } else if let Some(s) = self.snapshots.iter_mut().find(|s| s.id == id) {
                s.date = date;
                self.snapshots.sort_by_key(|s| s.date);
            }
        }
        self.upsert_snapshot(date, note, balances)
    }
}
