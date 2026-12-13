//! Overview's month section (B3, B2, B6: windows 28, 29, 76): at most one block of the
//! current month's signals, in a fixed order, each present only when it applies.
//!
//! 1. The earliest outstanding reminder (ties by payee). A loan reminder whose month is
//!    already the cash row's gap is left out; several left say how many.
//! 2. The monthly budget furthest over its target this month (ties in category order).
//! 3. This month's cash flow when receipts were recorded: the savings rate and what was kept
//!    or short; a loan known to be missing a payment this month replaces it with that (one
//!    debt, or how many), and a loan nothing is linked to qualifies the rate.
//! 4. The nearest unfinished goal with a target month and recorded balances.
//!
//! Worked example (the household on Nov 20, 2026): Municipal Water usually logged by now;
//! Gas $93.16 spent of $80, $13.16 over; receipts $2,842.81 less $4,733.20 in bills, $1,890.39
//! short, −66.5%; Emergency fund $35,053.49 of $40,000, 87.6%.

use super::budgets::Cadence;
use super::expenses::Period;
use super::income::Flow;
use super::{AccountId, CategoryId, Data, Date, GoalId, Money, ReminderId};

/// One row of the month section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    /// One reminder to deal with; `matches` bills may already be it.
    Reminder { id: ReminderId, occurrence: u32, date: Date, matches: usize },
    /// Several reminders.
    Reminders(usize),
    Budget { category: CategoryId, spent: Money, limit: Money },
    Cash { flow: Flow, logged_only: bool },
    /// A loan missing its payment this month.
    Gap { debt: AccountId, month: Date },
    /// Several loans missing theirs.
    Gaps { count: usize, month: Date },
    Goal { id: GoalId, balance: Money, target: Money, tenths: i64, as_of: Date },
}

impl Data {
    /// The month section's rows, in order (empty: no section). `years` is the projection
    /// horizon goals are judged over.
    pub fn month_signals(&self, today: Date, years: u32) -> Vec<Signal> {
        let month = today.first_of_month();
        let period = Period { from: month, to: today };
        // The cash row (or a missing loan in its place) shows only with income recorded this
        // month; without it a loan's reminder surfaces on its own (B3, Shared Overview).
        let flow = self.flow(period);
        let cash = flow.kept().is_some();
        let gaps: Vec<AccountId> = if cash { self.loan_gaps(period, today).into_iter().filter(|g| g.month == month).map(|g| g.debt).collect() } else { Vec::new() };
        let mut out = Vec::new();
        let pending: Vec<_> = self.pending_reminders(today).into_iter()
            .filter(|(id, _, date)| !self.reminder(*id).and_then(|r| r.debt).is_some_and(|d| gaps.contains(&d) && date.first_of_month() == month))
            .collect();
        match pending.as_slice() {
            [] => {}
            [(id, i, date)] => {
                let matches = self.reminder(*id).map_or(0, |r| self.reminder_matches(r, *i).len());
                out.push(Signal::Reminder { id: *id, occurrence: *i, date: *date, matches });
            }
            many => out.push(Signal::Reminders(many.len())),
        }
        let order = |c: CategoryId| self.categories.iter().position(|x| x.id == c).unwrap_or(usize::MAX);
        let over = self.budget_month(today.year(), today.month(), today).into_iter()
            .filter(|l| l.cadence == Cadence::Monthly && l.spent > l.target)
            .max_by(|a, b| (a.spent - a.target).cmp(&(b.spent - b.target)).then_with(|| order(b.category).cmp(&order(a.category))));
        if let Some(l) = over {
            out.push(Signal::Budget { category: l.category, spent: l.spent, limit: l.limit });
        }
        match gaps.as_slice() {
            [] => {
                if cash {
                    let unsure = self.loan_notes(period, today).iter().any(super::loans::Note::qualifies);
                    out.push(Signal::Cash { flow, logged_only: unsure || !self.unlinked_loans(today).is_empty() });
                }
            }
            [debt] => out.push(Signal::Gap { debt: *debt, month }),
            many => out.push(Signal::Gaps { count: many.len(), month }),
        }
        if let Some((g, st)) = self.nearest_goal(years) {
            out.push(Signal::Goal { id: g.id, balance: st.balance, target: g.target, tenths: st.percent_tenths(g.target), as_of: st.as_of });
        }
        out
    }
}

#[cfg(test)]
#[path = "month_tests.rs"]
mod tests;
