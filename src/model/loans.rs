//! Loans and the bills that pay them (B2, B3): which debts a bill may say it pays, and
//! whether a month's spending is known to be missing a loan payment.
//!
//! - **Eligible debts** for "Pays debt": active Mortgage, Loan and Other liability accounts,
//!   in account order. Never a credit card (paying a card is a transfer) or an asset.
//! - **Evidence of payment** for a debt in a month: a positive bill linked to it dated in
//!   that month. A linked refund counts in spending, never as a payment.
//! - **A known gap**: a reminder for the debt has an occurrence in the elapsed part of the
//!   month (not skipped, not answered by an actual bill in another month) and no such bill
//!   exists. A bill dated after today is no evidence, whatever it answers: an occurrence it
//!   answers in its own month is still checked, and one it answers in another month is
//!   only excused once that day has come. A skipped occurrence, or one answered by another
//!   month's bill, is no gap: the month counts logged bills only and says no payment was
//!   recorded in it.
//!   An occurrence answered by a bill that pays another debt, or none, was answered before
//!   the reminder had this debt (it was changed or first set since): it raises nothing for
//!   the reminder's debt now.
//!   With no reminder, each completed month after the first linked one without a linked bill
//!   is a gap. A debt paid off (its latest balance at or before the month's end zero or in
//!   credit) or archived raises none.
//! - **Unlinked loans**: an eligible Mortgage or Loan with a balance owed recorded and no bill
//!   or reminder linked to it at all; Money can't tell whether its payment is among the
//!   bills, so the rate is "logged bills only" (never a gap).

use std::collections::HashMap;
use std::collections::HashSet;

use super::expenses::Period;
use super::{Account, AccountCategory, AccountId, BillId, Data, Date, Money};

/// Pre-indexed debt-linked bills built in a single pass over `Data::bills`.
struct LinkedBills {
    first_pos_month: HashMap<AccountId, Date>,
    paid_months: HashSet<(AccountId, Date)>,
    paid_in_period: HashSet<(AccountId, Date)>,
}

impl LinkedBills {
    fn build(bills: &[super::Bill], period: Period, today: Date) -> Self {
        let mut first_pos_month: HashMap<AccountId, Date> = HashMap::new();
        let mut paid_months: HashSet<(AccountId, Date)> = HashSet::new();
        let mut paid_in_period: HashSet<(AccountId, Date)> = HashSet::new();
        for b in bills {
            let Some(debt) = b.debt else { continue };
            if b.amount <= Money::ZERO {
                continue;
            }
            let m = b.date.first_of_month();
            first_pos_month
                .entry(debt)
                .and_modify(|e| {
                    if m < *e {
                        *e = m;
                    }
                })
                .or_insert(m);
            if b.date <= today {
                paid_months.insert((debt, m));
                if period.contains(b.date) {
                    paid_in_period.insert((debt, m));
                }
            }
        }
        Self { first_pos_month, paid_months, paid_in_period }
    }
}

/// A debt with a month that is missing its payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub debt: AccountId,
    /// The first of the month.
    pub month: Date,
}

/// Why a loan's month is neither covered nor a known gap (B2, Loan gaps): the rate then
/// counts logged bills only, and the month's detail says which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsure {
    /// Its occurrence was skipped and nothing linked was paid that month.
    Skipped,
    /// Its occurrence was answered by a payment in another month (on or before today), and
    /// nothing linked was paid this month.
    Elsewhere,
    /// Its schedule is paused and nothing linked was paid that month.
    Paused,
    /// No schedule, and the current month has no linked bill yet.
    NotYet,
    /// Its payment is in the month but outside the chosen dates (the detail says so; the
    /// month is covered).
    Outside,
}

/// A loan's month that needs saying in Cash flow, short of a known gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub debt: AccountId,
    pub month: Date,
    pub why: Unsure,
}

impl Note {
    /// Whether the month's rate counts logged bills only.
    pub fn qualifies(&self) -> bool {
        self.why != Unsure::Outside
    }
}

impl Data {
    /// What making `id` a `category` would take away, when it is a debt bills can pay and
    /// `category` isn't one: how many bills say they pay it, its reminders, and its
    /// adjustments between snapshots. `None` when nothing would go.
    pub fn unpayable_links(&self, id: AccountId, category: AccountCategory) -> Option<(usize, usize, usize)> {
        let payable = |c: AccountCategory| matches!(c, AccountCategory::Mortgage | AccountCategory::Loan | AccountCategory::OtherLiability);
        let a = self.account(id)?;
        if !payable(a.category) || payable(category) {
            return None;
        }
        let bills = self.bills.iter().filter(|b| b.debt == Some(id)).count();
        let reminders = self.reminders.iter().filter(|r| r.debt == Some(id)).count();
        let adjustments = self.paid_in.iter().filter(|p| p.account == id && p.adjustment.is_some()).count();
        (bills + reminders + adjustments > 0).then_some((bills, reminders, adjustments))
    }

    /// The debts a bill or reminder may say it pays (active Mortgage, Loan, Other liability).
    pub fn payable_debts(&self) -> Vec<&Account> {
        self.accounts
            .iter()
            .filter(|a| !a.archived && matches!(a.category, AccountCategory::Mortgage | AccountCategory::Loan | AccountCategory::OtherLiability))
            .collect()
    }

    /// The latest recorded balance of `debt` dated on or before `on`.
    fn balance_at(&self, debt: AccountId, on: Date) -> Option<Money> {
        let end = self.snapshots.partition_point(|s| s.date <= on);
        self.snapshots[..end]
            .iter()
            .rev()
            .find_map(|s| s.balances.iter().find(|b| b.account == debt).map(|b| b.amount))
    }

    /// Whether `debt` is still owed at the end of the month starting `month` (no balance
    /// recorded: assumed owed).
    fn owing(&self, debt: AccountId, month: Date) -> bool {
        self.balance_at(debt, month.last_of_month()).is_none_or(|b| b > Money::ZERO)
    }

    /// Bill `id` pays `debt` from now on.
    pub fn link_bill_to_debt(&mut self, id: BillId, debt: AccountId) {
        self.keep_subscription_bills(id, None);
        self.bills.iter_mut().filter(|b| b.id == id).for_each(|b| b.debt = Some(debt));
    }

    /// Whether a positive bill linked to `debt` is dated in the month starting `month`, on or
    /// before `today` (the whole elapsed month, whatever dates are chosen: B2, Loan gaps).
    pub fn paid_in(&self, debt: AccountId, month: Date, today: Date) -> bool {
        self.bills.iter().any(|b| b.debt == Some(debt) && b.amount > Money::ZERO && b.date.first_of_month() == month && b.date <= today)
    }

    /// Why the occurrence `i` of `r`, due in the month starting `month`, needs no bill that
    /// month: skipped, or answered by an actual (positive, on or before `today`) bill dated in
    /// another month. An answer by a bill in its own month, a future bill or a refund excuses
    /// nothing: the month's own bills are what count ([`Data::paid_in`]).
    fn excused(&self, r: &super::reminders::Reminder, i: u32, month: Date, today: Date) -> Option<Unsure> {
        let res = r.resolution(i)?;
        let Some(id) = res.bill else { return Some(Unsure::Skipped) };
        let b = self.bills.iter().find(|b| b.id == id)?;
        (b.amount > Money::ZERO && b.date <= today && b.date.first_of_month() != month).then_some(Unsure::Elsewhere)
    }

    /// Whether occurrence `i` of `r` was answered by a bill that doesn't pay `debt` (another
    /// debt, or none): an answer keeps what it was made for, so a reminder whose debt was
    /// changed or first set later raises nothing about it for the new one (that debt's own
    /// bills are what count). While a reminder has a debt its answers are always linked to
    /// it, so such a bill can only be from before the change.
    fn answered_for_another(&self, r: &super::reminders::Reminder, i: u32, debt: AccountId) -> bool {
        r.resolution(i).and_then(|x| x.bill).and_then(|id| self.bill(id)).is_some_and(|b| b.debt != Some(debt))
    }

    /// The loans' months in `period` (elapsed through `today`) that are neither paid nor a
    /// known gap, or paid outside the chosen dates, newest month first, then account order.
    pub fn loan_notes(&self, period: Period, today: Date) -> Vec<Note> {
        let end = period.to.min(today);
        if end < period.from {
            return Vec::new();
        }
        let linked = LinkedBills::build(&self.bills, period, today);
        let mut out = Vec::new();
        let months: Vec<Date> = {
            let mut v = Vec::new();
            let mut m = period.from.first_of_month();
            while m <= end {
                v.push(m);
                m = m.add_months(1);
            }
            v
        };
        for a in self.payable_debts() {
            let reminders: Vec<&super::reminders::Reminder> = self.reminders.iter().filter(|r| r.debt == Some(a.id)).collect();
            let first_bill_month = linked.first_pos_month.get(&a.id).copied();
            if reminders.is_empty() && first_bill_month.is_none() {
                continue;
            }
            // Nothing is said before the loan's first schedule or linked bill.
            let start = reminders.iter().map(|r| r.anchor.first_of_month())
                .chain(first_bill_month)
                .min()
                .unwrap_or(today);
            for &m in &months {
                if m < start || !self.owing(a.id, m) {
                    continue;
                }
                let paid = linked.paid_months.contains(&(a.id, m));
                let why = if paid {
                    // This month's payment (on or before today) inside the chosen dates; a
                    // payment in another month is no answer for this one.
                    let inside = linked.paid_in_period.contains(&(a.id, m));
                    let clipped = period.from > m || period.to < m.last_of_month();
                    (clipped && !inside).then_some(Unsure::Outside)
                } else if reminders.is_empty() {
                    (m == today.first_of_month()).then_some(Unsure::NotYet)
                } else if reminders.iter().all(|r| r.paused) {
                    Some(Unsure::Paused)
                } else {
                    reminders.iter().filter(|r| !r.paused).find_map(|r| {
                        let mut i = 0u32;
                        loop {
                            let d = r.date_of(i);
                            if d > end || i > 10_000 {
                                return None;
                            }
                            if d >= period.from && d.first_of_month() == m
                                && !self.answered_for_another(r, i, a.id)
                                && let Some(why) = self.excused(r, i, m, today)
                            {
                                return Some(why);
                            }
                            i += 1;
                        }
                    })
                };
                if let Some(why) = why {
                    out.push(Note { debt: a.id, month: m, why });
                }
            }
        }
        let order: Vec<AccountId> = self.accounts.iter().map(|a| a.id).collect();
        out.sort_by(|x, y| y.month.cmp(&x.month).then_with(|| order.iter().position(|i| *i == x.debt).cmp(&order.iter().position(|i| *i == y.debt))));
        out
    }

    /// The months of `period` (elapsed through `today`) known to be missing a payment, newest
    /// month first, then account order.
    pub fn loan_gaps(&self, period: Period, today: Date) -> Vec<Gap> {
        let end = period.to.min(today);
        if end < period.from {
            return Vec::new();
        }
        let linked = LinkedBills::build(&self.bills, period, today);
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
                        let month = due.first_of_month();
                        if due >= period.from
                            && !self.answered_for_another(r, i, a.id)
                            && self.excused(r, i, month, today).is_none()
                            && !linked.paid_months.contains(&(a.id, month))
                            && self.owing(a.id, month)
                            && !gaps.iter().any(|g| g.debt == a.id && g.month == month)
                        {
                            gaps.push(Gap { debt: a.id, month });
                        }
                        i += 1;
                    }
                }
            } else if let Some(first) = linked.first_pos_month.get(&a.id).copied() {
                // No schedule: each completed month after the first linked one.
                let mut m = first.add_months(1).max(period.from.first_of_month());
                while m.last_of_month() < today && m <= end {
                    if !linked.paid_months.contains(&(a.id, m)) && self.owing(a.id, m) {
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

    /// Mortgages and loans with no bill or reminder linked to them at all, and a balance owed
    /// recorded (B2: without linked history or a reminder, only a balance says it is owed).
    pub fn unlinked_loans(&self, today: Date) -> Vec<AccountId> {
        let mut has_link: HashSet<AccountId> = HashSet::new();
        for b in &self.bills {
            if let Some(id) = b.debt {
                has_link.insert(id);
            }
        }
        for r in &self.reminders {
            if let Some(id) = r.debt {
                has_link.insert(id);
            }
        }
        self.payable_debts()
            .into_iter()
            .filter(|a| matches!(a.category, AccountCategory::Mortgage | AccountCategory::Loan))
            .filter(|a| !has_link.contains(&a.id))
            .filter(|a| self.balance_at(a.id, today.last_of_month()).is_some_and(|b| b > Money::ZERO))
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
