//! What a change to bills, links or snapshots does to Saved vs grew's entries (B4, "Linked
//! debts", points 3 and 4). A pair's linked bills are its net paid in, so:
//!
//! - when a change brings the first linked bill into a pair that holds an amount the owner
//!   entered, that amount would stop counting: the owner is asked, and "Use bills" clears it
//!   in the same edit (it is never turned into an adjustment);
//! - when a change takes the last linked bill out of a pair that holds an adjustment, the
//!   adjustment would apply to nothing: the owner is asked, and it goes in the same edit (it is
//!   never turned into a stand-alone amount).
//!
//! [`link_changes`] compares the book before and after the change; nothing is changed until
//! [`Data::resolve_link_changes`] runs inside the confirmed edit.

use super::{AccountId, Data, Date, Money, SnapshotId};

/// Which of the two things a change does to an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// Linked bills would replace an amount entered by hand.
    Replaced,
    /// The last linked bill would go, leaving an adjustment to nothing.
    Orphaned,
}

/// One affected pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkChange {
    pub kind: LinkKind,
    pub account: AccountId,
    pub from: SnapshotId,
    pub to: SnapshotId,
    /// The pair's first day and its last (the day before the later snapshot), as after the
    /// change.
    pub first: Date,
    pub through: Date,
    /// The entered amount, or the adjustment.
    pub amount: Money,
    /// The amount is only typed in Money in and out, not saved yet.
    pub draft: bool,
}

/// How many bills linked to `account` fall in the pair `from`–`to` of `d` (0 when the pair
/// isn't there).
pub fn linked(d: &Data, account: AccountId, from: SnapshotId, to: SnapshotId) -> usize {
    match (d.snapshot(from), d.snapshot(to)) {
        (Some(e), Some(l)) => d.linked_between(account, e.date, l.date).len(),
        _ => 0,
    }
}

/// The pairs whose entry the change from `before` to `after` would replace or orphan, oldest
/// first, then in the book's account order.
pub fn link_changes(before: &Data, after: &Data) -> Vec<LinkChange> {
    let order = |a: AccountId| after.accounts.iter().position(|x| x.id == a).unwrap_or(usize::MAX);
    let mut out: Vec<LinkChange> = Vec::new();
    for p in &after.paid_in {
        let (Some(e), Some(l)) = (after.snapshot(p.from), after.snapshot(p.to)) else { continue };
        if after.snapshot_after(p.from).is_none_or(|s| s.id != p.to) {
            continue;
        }
        let (was, now) = (linked(before, p.account, p.from, p.to), linked(after, p.account, p.from, p.to));
        let change = |kind, amount| LinkChange { kind, account: p.account, from: p.from, to: p.to, first: e.date, through: l.date.add_days(-1), amount, draft: false };
        match (p.amount, p.adjustment) {
            (Some(a), _) if was == 0 && now > 0 => out.push(change(LinkKind::Replaced, a)),
            (_, Some(adj)) if was > 0 && now == 0 => out.push(change(LinkKind::Orphaned, adj)),
            _ => {}
        }
    }
    out.sort_by(|a, b| a.first.cmp(&b.first).then_with(|| order(a.account).cmp(&order(b.account))));
    out
}

/// Whether linking bills to `account` in `from`–`to` would replace an amount: the pair has no
/// linked bill in `before` and one in `after`.
pub fn gains_bills(before: &Data, after: &Data, account: AccountId, from: SnapshotId, to: SnapshotId) -> bool {
    linked(before, account, from, to) == 0 && linked(after, account, from, to) > 0
}

impl Data {
    /// Applies the owner's "Use bills" / "Continue": each replaced amount and each orphaned
    /// adjustment goes; an entry left with neither goes too.
    pub fn resolve_link_changes(&mut self, changes: &[LinkChange]) {
        // A typed amount the bills replace takes the saved one for its pair with it: the owner
        // agreed to the bills for that pair, whichever of the two was shown.
        for c in changes {
            if let Some(p) = self.paid_in.iter_mut().find(|p| p.account == c.account && p.from == c.from && p.to == c.to) {
                match c.kind {
                    LinkKind::Replaced => p.amount = None,
                    LinkKind::Orphaned => p.adjustment = None,
                }
            }
        }
        self.paid_in.retain(|p| p.amount.is_some() || p.adjustment.is_some());
    }
}

#[cfg(test)]
#[path = "saved_links_tests.rs"]
mod tests;
