//! Loans and the bills that pay them (B2, B3): which debts a bill may say it pays, and
//! whether a month's spending is known to be missing a loan payment.
//!
//! - **Eligible debts** for "Pays debt": active Mortgage, Loan and Other liability accounts,
//!   in account order. Never a credit card (paying a card is a transfer) or an asset.
//! - **Evidence of payment** for a debt in a month: a positive bill linked to it dated in
//!   that month. A linked refund counts in spending, never as a payment.
//! - **A known gap**: a reminder for the debt has an occurrence in the elapsed part of the
//!   month (not skipped, not answered by a bill in another month) and no such bill exists.
//!   With no reminder, each completed month after the first linked one without a linked bill
//!   is a gap. A debt paid off (its latest balance at or before the month's end zero or in
//!   credit) or archived raises none.
//! - **Unlinked loans**: an eligible Mortgage or Loan still owing with no bill or reminder
//!   linked to it at all; Money can't tell whether its payment is among the bills, so the
//!   rate is "logged bills only" (never a gap).

use super::expenses::Period;
use super::{Account, AccountCategory, AccountId, Data, Date, Money};

/// A debt with a month that is missing its payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub debt: AccountId,
    /// The first of the month.
    pub month: Date,
}

impl Data {
    /// The debts a bill or reminder may say it pays (active Mortgage, Loan, Other liability).
    pub fn payable_debts(&self) -> Vec<&Account> {
        self.accounts
            .iter()
            .filter(|a| !a.archived && matches!(a.category, AccountCategory::Mortgage | AccountCategory::Loan | AccountCategory::OtherLiability))
            .collect()
    }

    /// The latest recorded balance of `debt` dated on or before `on`.
    fn balance_at(&self, debt: AccountId, on: Date) -> Option<Money> {
        self.snapshots.iter().rev().filter(|s| s.date <= on).find_map(|s| s.balances.iter().find(|b| b.account == debt).map(|b| b.amount))
    }

    /// Whether `debt` is still owed at the end of the month starting `month` (no balance
    /// recorded: assumed owed).
    fn owing(&self, debt: AccountId, month: Date) -> bool {
        self.balance_at(debt, month.last_of_month()).is_none_or(|b| b > Money::ZERO)
    }

    /// Whether a positive bill linked to `debt` is dated in the month starting `month`, on or
    /// before `today` (the whole elapsed month, whatever dates are chosen: B2, Loan gaps).
    pub fn paid_in(&self, debt: AccountId, month: Date, today: Date) -> bool {
        self.bills.iter().any(|b| b.debt == Some(debt) && b.amount > Money::ZERO && b.date.first_of_month() == month && b.date <= today)
    }

    /// The months of `period` (elapsed through `today`) known to be missing a payment, newest
    /// month first, then account order.
    pub fn loan_gaps(&self, period: Period, today: Date) -> Vec<Gap> {
        let end = period.to.min(today);
        if end < period.from {
            return Vec::new();
        }
        let mut gaps: Vec<Gap> = Vec::new();
        for a in self.payable_debts() {
            let reminders: Vec<&super::reminders::Reminder> = self.reminders.iter().filter(|r| r.debt == Some(a.id)).collect();
            if !reminders.is_empty() {
                for r in reminders.iter().filter(|r| !r.paused) {
                    let mut i = 0u32;
                    loop {
                        let due = r.date_of(i);
                        if due > end || i > 10_000 {
                            break;
                        }
                        // A scheduled date inside the chosen dates (never one outside them, B2),
                        // checked for a payment anywhere in its elapsed month.
                        if due >= period.from && r.resolution(i).is_none() {
                            let month = due.first_of_month();
                            if !self.paid_in(a.id, month, today) && self.owing(a.id, month) && !gaps.iter().any(|g| g.debt == a.id && g.month == month) {
                                gaps.push(Gap { debt: a.id, month });
                            }
                        }
                        i += 1;
                    }
                }
            } else if let Some(first) = self.bills.iter().filter(|b| b.debt == Some(a.id) && b.amount > Money::ZERO).map(|b| b.date.first_of_month()).min() {
                // No schedule: each completed month after the first linked one.
                let mut m = first.add_months(1).max(period.from.first_of_month());
                while m.last_of_month() < today && m <= end {
                    if !self.paid_in(a.id, m, today) && self.owing(a.id, m) {
                        gaps.push(Gap { debt: a.id, month: m });
                    }
                    m = m.add_months(1);
                }
            }
        }
        let order: Vec<AccountId> = self.accounts.iter().map(|a| a.id).collect();
        gaps.sort_by(|x, y| y.month.cmp(&x.month).then_with(|| order.iter().position(|i| *i == x.debt).cmp(&order.iter().position(|i| *i == y.debt))));
        gaps
    }

    /// Mortgages and loans still owing with no bill or reminder linked to them at all.
    pub fn unlinked_loans(&self, today: Date) -> Vec<AccountId> {
        self.payable_debts()
            .into_iter()
            .filter(|a| matches!(a.category, AccountCategory::Mortgage | AccountCategory::Loan))
            .filter(|a| self.owing(a.id, today.first_of_month()))
            .filter(|a| !self.bills.iter().any(|b| b.debt == Some(a.id)) && !self.reminders.iter().any(|r| r.debt == Some(a.id)))
            .map(|a| a.id)
            .collect()
    }

    /// The bills of `period` that could be linked to a debt: no link yet, newest first;
    /// positive (a payment, Cash flow's month), or any but zero when `signed` (Saved vs grew's
    /// exact interval, where a refund corrects the payments).
    pub fn linkable_bills(&self, period: Period, signed: bool) -> Vec<&super::Bill> {
        let ok = |m: Money| if signed { m != Money::ZERO } else { m > Money::ZERO };
        let mut v: Vec<&super::Bill> = self.bills.iter().filter(|b| period.contains(b.date) && b.debt.is_none() && ok(b.amount)).collect();
        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
        v
    }

    /// The account's name as a "Pays debt" choice: `{name}`, `{name} at {place}` when another
    /// has the same name, `(archived)` for an archived one.
    pub fn debt_label(&self, id: AccountId) -> String {
        let Some(a) = self.account(id) else { return "Removed account".into() };
        let same = self.accounts.iter().filter(|o| o.name == a.name && o.id != a.id).count();
        let mut name = a.name.clone();
        if same > 0 && !a.place.is_empty() {
            name = format!("{name} at {}", a.place);
        }
        if a.archived {
            name.push_str(" (archived)");
        }
        name
    }
}
