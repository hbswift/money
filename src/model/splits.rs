//! Split purchases across expense categories (issue #35).
//!
//! A bill is either ordinary (`Bill::splits` empty, one `(bill.category, bill.amount)` part) or
//! split (`Bill::splits` holding two or more lines with distinct categories, non-zero amounts of
//! the same sign as `bill.amount`, summing to `bill.amount` to the cent, with `bill.category`
//! equal to the first line's category).
//!
//! Every category calculation in `model/` reads a bill through [`Bill::parts`] (or the tiny
//! scope/category helpers built directly on it) so split logic is never duplicated.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::expenses::{Bill, Scope};
use super::{CategoryId, Data, MAX_CENTS, Money};

/// One category's share of a split bill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SplitLine {
    pub category: CategoryId,
    pub amount: Money,
}

/// Why a candidate list of split lines cannot be saved on a bill of `bill_amount`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitError {
    ZeroBill,
    TooFewLines,
    DuplicateCategory(CategoryId),
    ZeroLine,
    WrongSign,
    Overflow,
    /// `remaining = bill_amount - sum(lines)` (same sign as bill = left to split; opposite = over).
    Mismatch { remaining: Money },
}

/// Validates a candidate list of split lines for a bill of `bill_amount`.
///
/// An empty list is valid (an ordinary unsplit bill). Otherwise requires at least two lines,
/// distinct categories, non-zero amounts matching `bill_amount`'s sign, and an exact cent sum.
pub fn validate_splits(bill_amount: Money, lines: &[SplitLine]) -> Result<Vec<SplitLine>, SplitError> {
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    if bill_amount.is_zero() {
        return Err(SplitError::ZeroBill);
    }
    if lines.len() < 2 {
        return Err(SplitError::TooFewLines);
    }
    let want_neg = bill_amount.is_negative();
    let mut seen = HashSet::with_capacity(lines.len());
    let mut sum: i128 = 0;
    for line in lines {
        if !seen.insert(line.category) {
            return Err(SplitError::DuplicateCategory(line.category));
        }
        if line.amount.is_zero() {
            return Err(SplitError::ZeroLine);
        }
        if line.amount.is_negative() != want_neg {
            return Err(SplitError::WrongSign);
        }
        if line.amount.cents().abs() > MAX_CENTS {
            return Err(SplitError::Overflow);
        }
        sum += i128::from(line.amount.cents());
    }
    let diff = i128::from(bill_amount.cents()) - sum;
    if diff != 0 {
        let clamped = diff.clamp(-i128::from(MAX_CENTS), i128::from(MAX_CENTS)) as i64;
        return Err(SplitError::Mismatch { remaining: Money::from_cents(clamped) });
    }
    Ok(lines.to_vec())
}

/// Zero-allocation iterator over a bill's `(CategoryId, Money)` parts.
#[derive(Clone)]
pub struct BillParts<'a> {
    inner: PartsInner<'a>,
}

#[derive(Clone)]
enum PartsInner<'a> {
    Single(Option<(CategoryId, Money)>),
    Split(std::slice::Iter<'a, SplitLine>),
}

impl Iterator for BillParts<'_> {
    type Item = (CategoryId, Money);

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            PartsInner::Single(slot) => slot.take(),
            PartsInner::Split(it) => it.next().map(|l| (l.category, l.amount)),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.inner {
            PartsInner::Single(Some(_)) => (1, Some(1)),
            PartsInner::Single(None) => (0, Some(0)),
            PartsInner::Split(it) => it.size_hint(),
        }
    }
}

impl ExactSizeIterator for BillParts<'_> {}

impl Bill {
    /// Returns the valid split lines if this bill is a well-formed split, or `None` if it is
    /// an ordinary single-category bill (or if hand-edited lines are invalid).
    fn valid_splits(&self) -> Option<&[SplitLine]> {
        if self.splits.len() < 2 || self.amount.is_zero() {
            return None;
        }
        let want_neg = self.amount.is_negative();
        let mut sum: i128 = 0;
        for (i, line) in self.splits.iter().enumerate() {
            if line.amount.is_zero() || line.amount.is_negative() != want_neg {
                return None;
            }
            if self.splits[..i].iter().any(|prev| prev.category == line.category) {
                return None;
            }
            sum += i128::from(line.amount.cents());
        }
        (sum == i128::from(self.amount.cents())).then_some(self.splits.as_slice())
    }

    /// Whether this bill is split across two or more categories.
    pub fn is_split(&self) -> bool {
        self.valid_splits().is_some()
    }

    /// The one pure accessor for a bill's `(category, amount)` parts.
    ///
    /// Returns one part `(self.category, self.amount)` for an ordinary bill, or each split line
    /// for a split bill. Guaranteed to sum to `self.amount` to the cent even on unnormalized
    /// hand-edited records.
    pub fn parts(&self) -> BillParts<'_> {
        match self.valid_splits() {
            Some(slice) => BillParts { inner: PartsInner::Split(slice.iter()) },
            None => BillParts { inner: PartsInner::Single(Some((self.category, self.amount))) },
        }
    }

    /// Whether any part of this bill belongs to `id`.
    pub fn has_category(&self, id: CategoryId) -> bool {
        self.parts().any(|(c, _)| c == id)
    }

    /// The signed amount of this bill assigned to category `id` (`Money::ZERO` if absent).
    pub fn amount_for_category(&self, id: CategoryId) -> Money {
        self.parts().filter(|(c, _)| *c == id).map(|(_, a)| a).sum()
    }

    /// Sum of this bill's utility parts, or `None` when none of its parts is a utility.
    pub fn utility_amount_opt(&self, utilities: &HashSet<CategoryId>) -> Option<Money> {
        let mut sum = Money::ZERO;
        let mut found = false;
        for (c, a) in self.parts() {
            if utilities.contains(&c) {
                sum += a;
                found = true;
            }
        }
        found.then_some(sum)
    }

    /// Sum of this bill's utility parts (`Money::ZERO` when none of its parts is a utility).
    pub fn utility_amount(&self, utilities: &HashSet<CategoryId>) -> Money {
        self.utility_amount_opt(utilities).unwrap_or(Money::ZERO)
    }

    /// Whether any part of this bill is a utility.
    pub fn has_utility(&self, utilities: &HashSet<CategoryId>) -> bool {
        self.parts().any(|(c, _)| utilities.contains(&c))
    }

    /// Amount of this bill that counts under `scope`, or `None` when the bill is excluded by
    /// `scope`.
    pub fn scope_amount_opt(&self, scope: Scope, utilities: &HashSet<CategoryId>) -> Option<Money> {
        match scope {
            Scope::All => Some(self.amount),
            Scope::Utilities => self.utility_amount_opt(utilities),
        }
    }

    /// Amount of this bill that counts under `scope` (`Money::ZERO` if excluded).
    pub fn scope_amount(&self, scope: Scope, utilities: &HashSet<CategoryId>) -> Money {
        self.scope_amount_opt(scope, utilities).unwrap_or(Money::ZERO)
    }

    /// Amount of this bill that counts in a filtered view (`scope` and optional `category`), or
    /// `None` when excluded.
    pub fn visible_amount(
        &self,
        scope: Scope,
        category: Option<CategoryId>,
        utilities: &HashSet<CategoryId>,
    ) -> Option<Money> {
        if let Some(cat) = category {
            if scope == Scope::Utilities && !utilities.contains(&cat) {
                return None;
            }
            let mut sum = Money::ZERO;
            let mut found = false;
            for (c, a) in self.parts() {
                if c == cat {
                    sum += a;
                    found = true;
                }
            }
            return found.then_some(sum);
        }
        self.scope_amount_opt(scope, utilities)
    }

    /// Restores split invariants on a loaded or newly constructed bill without ever discarding
    /// the bill or changing `self.amount`.
    ///
    /// Rules for hand-edited files:
    /// - Drops zero-amount lines.
    /// - Combines duplicate categories (preserving order of first appearance).
    /// - If any line has the wrong sign (opposite `self.amount`), or the bill is zero, or the
    ///   remaining lines do not sum to `self.amount` to the cent, clears `self.splits` so the
    ///   bill falls back to an ordinary single-category bill `(self.category, self.amount)`.
    /// - If combining leaves a single line summing to `self.amount`, sets `self.category` to
    ///   that line's category and clears `self.splits`.
    /// - For a valid split (`>= 2` lines), keeps `self.category == self.splits[0].category`.
    pub fn normalize_splits(&mut self) {
        if self.splits.is_empty() {
            return;
        }
        if self.amount.is_zero() {
            self.splits.clear();
            return;
        }
        let want_neg = self.amount.is_negative();
        let mut combined: Vec<(CategoryId, i128)> = Vec::with_capacity(self.splits.len());
        for line in &self.splits {
            if line.amount.is_zero() {
                continue;
            }
            if line.amount.is_negative() != want_neg {
                self.splits.clear();
                return;
            }
            if let Some((_, sum)) = combined.iter_mut().find(|(c, _)| *c == line.category) {
                *sum += i128::from(line.amount.cents());
            } else {
                combined.push((line.category, i128::from(line.amount.cents())));
            }
        }
        let total: i128 = combined.iter().map(|(_, c)| *c).sum();
        if total != i128::from(self.amount.cents()) {
            self.splits.clear();
            return;
        }
        if combined.iter().any(|(_, c)| c.abs() > i128::from(MAX_CENTS)) {
            self.splits.clear();
            return;
        }
        match combined.as_slice() {
            [] => self.splits.clear(),
            [(cat, _)] => {
                self.category = *cat;
                self.splits.clear();
            }
            _ => {
                self.category = combined[0].0;
                self.splits = combined
                    .into_iter()
                    .map(|(category, c)| SplitLine { category, amount: Money::from_cents(c as i64) })
                    .collect();
            }
        }
    }

    /// Replaces category `from` with `into` on this bill and its split lines. Combines lines if
    /// both `from` and `into` were present, and turns a one-line result back into an ordinary
    /// bill.
    pub fn replace_category(&mut self, from: CategoryId, into: CategoryId) {
        if from == into {
            return;
        }
        if self.category == from {
            self.category = into;
        }
        if !self.splits.is_empty() {
            for line in &mut self.splits {
                if line.category == from {
                    line.category = into;
                }
            }
            self.normalize_splits();
        }
    }
}

impl Data {
    /// Merges category `from` into `into`: remaps all bills (including split lines, combining
    /// duplicates and turning single-line results back into ordinary bills), reminders, budget
    /// targets, CSV merchant rules and any open CSV import draft, then removes `from`.
    pub fn merge_category(&mut self, from: CategoryId, into: CategoryId) -> bool {
        if from == into || self.category(from).is_none() || self.category(into).is_none() {
            return false;
        }
        for bill in &mut self.bills {
            bill.replace_category(from, into);
        }
        for rem in &mut self.reminders {
            if rem.category == from {
                rem.category = into;
            }
        }
        // Keep `into`'s target for any year where both exist; move `from`'s otherwise.
        let into_years: HashSet<i32> = self
            .budgets
            .iter()
            .filter(|t| t.category == into)
            .map(|t| t.year)
            .collect();
        self.budgets.retain(|t| !(t.category == from && into_years.contains(&t.year)));
        for target in &mut self.budgets {
            if target.category == from {
                target.category = into;
            }
        }
        self.budgets.sort_by_key(|t| (t.year, t.category));
        for rule in &mut self.import.rules {
            if rule.category == from {
                rule.category = into;
            }
        }
        if let Some(draft) = &mut self.import.draft {
            draft.replace_category(from, into);
        }
        self.categories.retain(|c| c.id != from);
        true
    }
}

#[cfg(test)]
#[path = "splits_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "splits_reconcile_tests.rs"]
mod reconcile_tests;
