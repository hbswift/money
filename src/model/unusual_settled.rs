//! What a book remembers of the review of unusual purchases (issue #38): the bills that look
//! right and the payees not to list. Nothing else: what is unusual, and why, is worked out from
//! the bills each time ([`super::unusual`]).
//!
//! - **Looks right** is about the bill as it was. Another amount or date is looked at again;
//!   another payee, category or note is the same purchase. A pair is settled together: one of
//!   the two settled alone, for its size, says nothing of the other.
//! - **A hidden payee** is a name. Renaming one of its bills only moves that bill. Once its last
//!   bill has another name that no other payee had, the payee itself was renamed and stays
//!   hidden. Merged into a payee that was there already, its bills are checked like that payee's.

use serde::{Deserialize, Serialize};

use super::expenses::{Bill, BillInput};
use super::{BillId, Data, payees};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settled {
    /// The bills of each suggestion marked Looks right: one, or all of a possible duplicate.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<Vec<BillId>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<HiddenPayee>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HiddenPayee {
    pub payee: String,
    /// Its bills given another name since, for when the last one is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub renamed: Vec<BillId>,
}

impl Settled {
    pub fn is_empty(&self) -> bool {
        self.right.is_empty() && self.hidden.is_empty()
    }

    /// Whether `bills` were marked Looks right together.
    pub fn looks_right(&self, bills: &[BillId]) -> bool {
        self.right.iter().any(|r| bills.iter().all(|b| r.contains(b)))
    }

    pub fn hides(&self, key: &str) -> bool {
        self.hidden.iter().any(|h| payees::key(&h.payee) == key)
    }
}

impl Data {
    pub fn mark_right(&mut self, bills: &[BillId]) {
        if !self.unusual.looks_right(bills) {
            self.unusual.right.push(bills.to_vec());
        }
    }

    /// Takes Looks right back: `bills` are listed again.
    pub fn unmark_right(&mut self, bills: &[BillId]) {
        self.unusual.right.retain(|r| !bills.iter().all(|b| r.contains(b)));
    }

    pub fn hide_unusual_payee(&mut self, payee: &str) {
        let key = payees::key(payee);
        if !key.is_empty() && !self.unusual.hides(&key) {
            self.unusual.hidden.push(HiddenPayee { payee: payees::tidy(payee), renamed: Vec::new() });
        }
    }

    pub fn show_unusual_payee(&mut self, payee: &str) {
        let key = payees::key(payee);
        self.unusual.hidden.retain(|h| payees::key(&h.payee) != key);
    }

    /// Before bill `id` is changed to `to`, or deleted (`None`): keeps what was settled true.
    pub(super) fn unusual_bill_changing(&mut self, id: BillId, to: Option<&BillInput>) {
        if self.unusual.is_empty() {
            return;
        }
        let Some((from, amount, date)) = self.bill(id).map(|b| (payees::key(&b.payee), b.amount, b.date)) else { return };
        let name = to.map(|to| payees::key(&to.payee));
        if to.is_none_or(|to| to.amount != amount || to.date != date) {
            self.unusual.right.iter_mut().for_each(|r| r.retain(|b| *b != id));
            self.unusual.right.retain(|r| !r.is_empty());
        }
        for h in &mut self.unusual.hidden {
            if to.is_none() || name.as_ref() == Some(&payees::key(&h.payee)) {
                h.renamed.retain(|b| *b != id);
            }
        }
        if name.as_ref() == Some(&from) {
            return;
        }
        let Some(i) = self.unusual.hidden.iter().position(|h| payees::key(&h.payee) == from) else { return };
        if to.is_some() {
            self.unusual.hidden[i].renamed.push(id);
        }
        let others = || self.bills.iter().filter(|b| b.id != id);
        if others().any(|b| payees::key(&b.payee) == from) {
            return;
        }
        let renamed = &self.unusual.hidden[i].renamed;
        let now = |b: &Bill| to.filter(|_| b.id == id).map_or_else(|| b.payee.clone(), |to| to.payee.clone());
        let mut names = renamed.iter().filter_map(|b| self.bill(*b)).map(now);
        let Some(new) = names.next() else { return };
        let key = payees::key(&new);
        let renamed_to_it = names.all(|n| payees::key(&n) == key) && others().filter(|b| payees::key(&b.payee) == key).all(|b| renamed.contains(&b.id));
        if key.is_empty() || !renamed_to_it {
            return;
        }
        self.unusual.hidden.remove(i);
        self.hide_unusual_payee(&new);
    }

    /// Restores what a hand-edited file may have broken.
    pub(super) fn normalize_unusual(&mut self) {
        if self.unusual.is_empty() {
            return;
        }
        let known: std::collections::HashSet<BillId> = self.bills.iter().map(|b| b.id).collect();
        self.unusual.right.iter_mut().for_each(|r| r.retain(|b| known.contains(b)));
        self.unusual.right.retain(|r| !r.is_empty());
        let mut seen = std::collections::HashSet::new();
        self.unusual.hidden.retain_mut(|h| {
            h.renamed.retain(|b| known.contains(b));
            let key = payees::key(&h.payee);
            !key.is_empty() && seen.insert(key)
        });
    }
}

#[cfg(test)]
#[path = "unusual_settled_tests.rs"]
mod tests;
