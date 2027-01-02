//! Overview's monthly review (issue #26): what a calendar month came to, what is still open in
//! it, and the two things a person can leave there, a note and the day they finished.
//!
//! - **Everything but those two is worked out** when it is asked for, by the functions the other
//!   screens use: Cash flow's [`Data::flow`], [`Data::loan_gaps`] and [`Data::loan_notes`], the
//!   Calendar's entries, What changed?'s [`Data::spending_changes`], Saved vs grew's
//!   [`Data::change_breakdown`] and Balance dates' [`Data::snapshot_freshness`]. Nothing here
//!   posts, answers or fills in anything.
//! - **A tick is a fact** ([`Standing::Settled`]): the book has records that say nothing is left.
//!   Where no record could say so (spending, a goal, income nobody scheduled) a row is only
//!   [`Standing::Look`].
//! - **Whose month.** A reminder, a scheduled payment and a loan payment belong to the month they
//!   were due in, whenever they were answered. A CSV draft belongs to each month its rows still to
//!   add or review are dated in.
//! - **The two snapshots** ([`Data::month_ends`]). Net worth is compared between the snapshot nearest
//!   the month's first day and the one nearest its last, before or after, each at most [`NEAR_DAYS`]
//!   away and [`APART_DAYS`] or more from each other. One as near inside the month comes before one
//!   outside it. Where the nearest to each day are too close together, the nearest pair that isn't is
//!   used. Without such a pair there is no change at all, never one over a longer or a much shorter
//!   time. Income, spent and kept don't depend on any of it.
//!
//! Worked example (the household, October 2026): three entries $10,051.45 less 20 bills $5,029.30
//! kept $5,022.15, 50.0%; Oct 1 to Nov 1 net worth fell $3,517.31, of which $4,283.13 was paid in
//! and −$7,800.44 growth and costs.

use serde::{Deserialize, Serialize};

use super::cashflow_calendar::{EntryId, EntryStatus};
use super::csv_import::RowBucket;
use super::expenses::{Period, Scope};
use super::freshness::BalanceOrigin;
use super::income::Flow;
use super::loans::{Note, Unsure};
use super::periods::{Choice, whole_month};
use super::saved_change::ChangeBreakdown;
use super::schedules::{IncomeSchedule, ScheduledOrigin};
use super::spending::BillSelection;
use super::tags::TagFilter;
use super::{AccountId, Data, Date, GoalId, IncomeScheduleId, Money, ReminderId, Snapshot, SnapshotId, payees};

pub const MAX_REVIEW_NOTE: usize = 500;
/// How far from a month's first or last day a snapshot can be and still stand for it: who updates on
/// the 1st, at a month's end or in the middle of each month always has one.
pub const NEAR_DAYS: i64 = 16;
/// How far apart the two have to be: two that are closer say what part of a month did.
pub const APART_DAYS: i64 = 20;
/// How far back the months to choose from go.
const MONTHS_BACK: i32 = 600;

/// What a person left in a month. Kept only while it has either.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewedMonth {
    /// The month's first day.
    pub month: Date,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The day Finish review was pressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<Date>,
}

/// What a row of the review can claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Something the records show is unfinished.
    Open,
    /// The records show nothing is left.
    Settled,
    /// Worth a look; nothing could say it is done.
    Look,
}

/// One row: what was found, and enough to open the one place that deals with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// Rows of the open CSV draft dated in the month and not yet in the book.
    Import { rows: usize, to_review: usize },
    Bills { logged: usize, open: Vec<(ReminderId, u32)>, answered: usize, skipped: usize },
    /// `paid` loans have a payment logged in the month. Nothing says what was paid on the `unlinked`.
    Loans { gaps: Vec<AccountId>, paid: usize, notes: Vec<Note>, unlinked: Vec<AccountId> },
    /// `held` wait for a choice; `unrecorded` are due and not recorded (a book opened read-only).
    Income { sources: Vec<(String, usize)>, held: Vec<(IncomeScheduleId, Date)>, unrecorded: usize, scheduled: bool },
    Balances(Balances),
    /// How much more was spent than the month before, and than the same dates a year before.
    Spending { before: Option<Money>, year_ago: Option<(Period, Money)> },
    /// The goal to name, and how it stands: `None` when one of its balances is missing.
    Goals { first: GoalId, stands: Option<GoalStands>, count: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoalStands {
    pub as_of: Date,
    pub reached: bool,
    /// Its share of the target, in tenths of a percent.
    pub tenths: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Balances {
    /// `missing` accounts had a balance before and have none in this snapshot.
    Recorded { snapshot: SnapshotId, on: Date, accounts: usize, carried: usize, missing: usize },
    /// No snapshot stands for the month's end; the last one before it.
    Missing { last: Option<Date> },
    /// The first snapshot came well after the month.
    BeforeFirst { first: Date },
    /// The month isn't over; the latest snapshot.
    SoFar { last: Option<Date> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Start,
    End,
    Both,
}

/// A month's change in net worth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Worth {
    Between(Box<ChangeBreakdown>),
    /// No balances stand for `missing`. The last recorded up to it (its last day, of both), and the first
    /// after.
    Unknown { missing: Ends, before: Option<Date>, after: Option<Date> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthReview {
    /// What is counted: the month, through today in the current one.
    pub period: Period,
    pub over: bool,
    pub flow: Flow,
    /// A loan payment is known to be missing: there is no kept or rate, as in Cash flow.
    pub gap: bool,
    /// The rate counts logged bills only, as in Cash flow.
    pub logged_only: bool,
    pub worth: Worth,
    pub items: Vec<Item>,
}

impl Item {
    pub fn standing(&self) -> Standing {
        let open = match self {
            Item::Import { .. } => true,
            Item::Bills { open, .. } => !open.is_empty(),
            Item::Loans { gaps, .. } => !gaps.is_empty(),
            Item::Income { held, unrecorded, .. } => !held.is_empty() || *unrecorded > 0,
            Item::Balances(b) => matches!(b, Balances::Missing { .. } | Balances::Recorded { missing: 1.., .. }),
            Item::Spending { .. } | Item::Goals { .. } => false,
        };
        let settled = match self {
            Item::Bills { answered, skipped, .. } => answered + skipped > 0,
            Item::Loans { notes, unlinked, .. } => unlinked.is_empty() && notes.iter().all(|n| n.why != Unsure::NotYet),
            Item::Income { scheduled, .. } => *scheduled,
            Item::Balances(b) => matches!(b, Balances::Recorded { .. }),
            Item::Import { .. } | Item::Spending { .. } | Item::Goals { .. } => false,
        };
        match (open, settled) {
            (true, _) => Standing::Open,
            (false, true) => Standing::Settled,
            (false, false) => Standing::Look,
        }
    }
}

impl MonthReview {
    pub fn kept(&self) -> Option<Money> {
        self.flow.kept().filter(|_| !self.gap)
    }

    pub fn rate_tenths(&self) -> Option<i64> {
        self.flow.rate_tenths().filter(|_| !self.gap)
    }

    /// How many rows are settled, of those that can be.
    pub fn settled(&self) -> (usize, usize) {
        let count = |s: Standing| self.items.iter().filter(|i| i.standing() == s).count();
        (count(Standing::Settled), count(Standing::Settled) + count(Standing::Open))
    }
}

/// The last month that is over on `today`.
pub fn last_complete(today: Date) -> Date {
    today.first_of_month().add_months(-1)
}

/// A note as it is kept: its own line breaks, and nothing around it.
fn tidy(note: &str) -> String {
    note.replace("\r\n", "\n").trim().to_owned()
}

impl Data {
    pub fn reviewed_month(&self, month: Date) -> Option<&ReviewedMonth> {
        self.reviewed_months.iter().find(|r| r.month == month)
    }

    fn leave_in_month(&mut self, month: Date, change: impl FnOnce(&mut ReviewedMonth)) {
        let at = self.reviewed_months.partition_point(|r| r.month < month);
        if self.reviewed_months.get(at).is_none_or(|r| r.month != month) {
            self.reviewed_months.insert(at, ReviewedMonth { month, note: String::new(), finished: None });
        }
        change(&mut self.reviewed_months[at]);
        self.reviewed_months.retain(|r| !r.note.is_empty() || r.finished.is_some());
    }

    /// Keeps `note` for `month`; an empty one is removed.
    pub fn set_review_note(&mut self, month: Date, note: &str) {
        self.leave_in_month(month, |r| r.note = tidy(note));
    }

    /// Finish review on a day, or takes it back with `None`.
    pub fn set_review_finished(&mut self, month: Date, on: Option<Date>) {
        self.leave_in_month(month, |r| r.finished = on);
    }

    /// Restores what a hand-edited file may have broken: one entry a month, each on its first
    /// day. Two for one month keep both notes and the later finish.
    pub(super) fn normalize_reviewed_months(&mut self) {
        let loaded = std::mem::take(&mut self.reviewed_months);
        for r in loaded {
            let (note, month) = (tidy(&r.note), r.month.first_of_month());
            self.leave_in_month(month, |kept| {
                if kept.note.is_empty() {
                    kept.note = note;
                } else if !note.is_empty() && note != kept.note {
                    kept.note = format!("{}\n{note}", kept.note);
                }
                kept.finished = kept.finished.max(r.finished);
            });
        }
    }

    /// The months that can be reviewed, newest first: this one back to the first with a bill,
    /// income or balances, and always the last one that is over.
    pub fn review_months(&self, today: Date) -> Vec<Date> {
        let this = today.first_of_month();
        let first = self.bills.iter().map(|b| b.date).chain(self.receipts.iter().map(|r| r.date))
            .chain(self.snapshots.first().map(|s| s.date)).chain(self.reviewed_months.first().map(|r| r.month))
            .min().map_or(this, Date::first_of_month);
        let back = first.months_until(this).clamp(1, MONTHS_BACK);
        (0..=back).map(|n| this.add_months(-n)).collect()
    }

    /// The snapshots that stand for `month`'s first and last day. Without two that do, one stands for a
    /// day only where balances from the other end of the month would be far enough from it.
    fn month_ends(snapshots: &[Snapshot], month: Period) -> (Option<&Snapshot>, Option<&Snapshot>) {
        // How far from the day, and then whether it is outside the month.
        let near = |day: Date| -> Vec<(i64, bool, &Snapshot)> {
            snapshots.iter().map(|s| (s.date.days_until(day).abs(), !month.contains(s.date), s)).filter(|(off, ..)| *off <= NEAR_DAYS).collect()
        };
        let (starts, ends) = (near(month.from), near(month.to));
        let pairs = starts.iter().flat_map(|a| ends.iter().map(move |b| (a, b))).filter(|(a, b)| a.2.date.days_until(b.2.date) >= APART_DAYS);
        if let Some((a, b)) = pairs.min_by_key(|(a, b)| (a.0 + b.0, u8::from(a.1) + u8::from(b.1))) {
            return (Some(a.2), Some(b.2));
        }
        let nearest = |mut all: Vec<(i64, bool, _)>, room: &dyn Fn(Date) -> i64| {
            all.retain(|(.., s): &(i64, bool, &Snapshot)| room(s.date) >= APART_DAYS);
            all.into_iter().min_by_key(|(off, out, _)| (*off, *out)).map(|(off, _, s)| (off, s))
        };
        // (A month's closing balances are those of the day after it.)
        match (nearest(starts, &|on| on.days_until(month.to.add_days(1))), nearest(ends, &|on| month.from.days_until(on))) {
            (Some(a), Some(b)) => if a.0 <= b.0 { (Some(a.1), None) } else { (None, Some(b.1)) },
            (a, b) => (a.map(|a| a.1), b.map(|b| b.1)),
        }
    }

    /// What `month` comes to on `today`.
    pub fn month_review(&self, month: Date, today: Date) -> MonthReview {
        let whole = whole_month(month);
        let period = Period { from: whole.from, to: whole.to.min(today) };
        let over = whole.to < today;
        let flow = self.flow(period);
        let gaps: Vec<AccountId> = self.loan_gaps(period, today).into_iter().map(|g| g.debt).collect();
        let notes: Vec<Note> = self.loan_notes(period, today).into_iter().filter(Note::qualifies).collect();
        // (None dated ahead: the Mac's clock was put back, or the file came from another one.)
        let snapshots = &self.snapshots[..self.snapshots.partition_point(|s| s.date <= today)];
        let (from, to) = Self::month_ends(snapshots, whole);
        let worth = from.zip(to).and_then(|(a, b)| self.change_breakdown(a.id, b.id)).map_or_else(|| {
            let (missing, day) = match (from, to) {
                (Some(_), _) => (Ends::End, whole.to),
                (None, Some(_)) => (Ends::Start, whole.from),
                (None, None) => (Ends::Both, whole.to),
            };
            Worth::Unknown {
                missing,
                before: snapshots.iter().rev().map(|s| s.date).find(|d| *d <= day),
                after: snapshots.iter().map(|s| s.date).find(|d| *d > day),
            }
        }, |change| Worth::Between(Box::new(change)));

        let mut items = Vec::new();
        items.extend(self.import_item(period));
        let calendar = self.cashflow_calendar(month.year(), month.month(), today);
        items.extend(self.bills_item(month, &flow, &gaps, &calendar));
        let paid = self.payable_debts().iter().filter(|a| self.paid_in(a.id, month, today)).count();
        let unlinked = self.unlinked_loans(today);
        let logged_only = !notes.is_empty() || !unlinked.is_empty();
        if !gaps.is_empty() || !notes.is_empty() || paid > 0 {
            // (A loan first recorded after the month says nothing about it.)
            let known = whole.to.add_days(NEAR_DAYS);
            let unlinked = unlinked.into_iter().filter(|id| snapshots.iter().any(|s| s.date <= known && s.balance(*id).is_some())).collect();
            items.push(Item::Loans { gaps: gaps.clone(), paid, notes, unlinked });
        }
        items.extend(self.income_item(period, &calendar));
        items.extend(self.balances_item(snapshots, over, whole.to, to.map(|s| s.id), today).map(Item::Balances));
        items.extend(self.spending_item(period, over, &flow, today));
        if month >= last_complete(today) {
            items.extend(self.goals_item());
        }
        MonthReview { period, over, flow, gap: !gaps.is_empty(), logged_only, worth, items }
    }

    fn import_item(&self, period: Period) -> Option<Item> {
        let draft = self.import.draft.as_ref()?;
        let left: Vec<RowBucket> = draft.rows.iter()
            .filter(|r| draft.parsed(r).is_some_and(|p| period.contains(p.date)))
            .map(|r| r.state.bucket()).filter(|b| *b != RowBucket::Skipped).collect();
        let to_review = left.iter().filter(|b| **b == RowBucket::ToReview).count();
        (!left.is_empty()).then_some(Item::Import { rows: left.len(), to_review })
    }

    fn bills_item(&self, month: Date, flow: &Flow, gaps: &[AccountId], calendar: &super::cashflow_calendar::CalendarMonth) -> Option<Item> {
        // A loan's reminder in a month its payment is missing is the loan's row.
        let of_a_gap = |id: ReminderId| self.reminder(id).and_then(|r| r.debt).is_some_and(|d| gaps.contains(&d));
        let open = calendar.entries.iter().filter(|e| e.status == EntryStatus::UsuallyLoggedByNow)
            .filter_map(|e| match e.id {
                EntryId::ReminderOccurrence { reminder, occurrence } => Some((reminder, occurrence)),
                _ => None,
            })
            .filter(|(id, _)| !of_a_gap(*id)).collect();
        let (mut answered, mut skipped) = (0, 0);
        for r in &self.reminders {
            let now = r.resolved.iter().map(|x| (r.date_of(x.occurrence), x.bill));
            for (_, bill) in now.chain(r.earlier.iter().map(|x| (x.date, x.bill))).filter(|(d, _)| d.first_of_month() == month) {
                if bill.is_some() { answered += 1 } else { skipped += 1 }
            }
        }
        (!self.bills.is_empty() || !self.reminders.is_empty()).then_some(Item::Bills { logged: flow.bills, open, answered, skipped })
    }

    fn income_item(&self, period: Period, calendar: &super::cashflow_calendar::CalendarMonth) -> Option<Item> {
        if self.receipts.is_empty() && self.income_schedules.is_empty() {
            return None;
        }
        // By source, the one with the most entries first; the newest spelling of its name.
        let mut sources: Vec<(String, String, usize)> = Vec::new();
        for r in self.receipts_in(period) {
            let key = payees::key(&r.source);
            match sources.iter_mut().find(|(k, ..)| *k == key) {
                Some((.., n)) => *n += 1,
                None => sources.push((key, r.source_label().to_owned(), 1)),
            }
        }
        sources.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        let held = calendar.entries.iter().filter(|e| e.date <= period.to).filter_map(|e| match e.id {
            EntryId::PendingIncome { schedule, nominal } => Some((schedule, nominal)),
            _ => None,
        }).collect();
        // A scheduled payment that was skipped, or settled by an entry typed by hand, leaves no
        // receipt of its own; its date having come round does. One moved to another month is that month's.
        // (Two schedules with one id, in a hand-edited file, record nothing.)
        let repeated = self.duplicate_schedule_ids();
        let elsewhere = |s: &IncomeSchedule, nominal: Date| {
            s.exception(nominal).is_some_and(|e| !period.contains(e.effective_date()))
                || s.pending_matches.iter().any(|p| p.nominal == nominal && !period.contains(p.date))
                || self.receipts.iter().any(|r| r.scheduled_origin == Some(ScheduledOrigin { schedule: s.id, nominal }) && !period.contains(r.date))
        };
        let scheduled = self.receipts_in(period).iter().any(|r| r.scheduled_origin.is_some())
            || self.income_schedules.iter().filter(|s| !repeated.contains(&s.id)).any(|s| s.nominal_slots_in(period.from, period.to).into_iter().any(|d| !elsewhere(s, d)));
        Some(Item::Income {
            sources: sources.into_iter().map(|(_, name, n)| (name, n)).collect(),
            held, unrecorded: calendar.due_unrecorded_income_count, scheduled,
        })
    }

    fn balances_item(&self, snapshots: &[Snapshot], over: bool, end: Date, ends_on: Option<SnapshotId>, today: Date) -> Option<Balances> {
        let active = self.active_accounts().next().is_some();
        if !active && snapshots.is_empty() {
            return None;
        }
        let last = snapshots.iter().rev().map(|s| s.date).find(|d| *d <= end);
        if !over {
            return Some(Balances::SoFar { last });
        }
        if let Some(f) = ends_on.and_then(|id| self.snapshot_freshness(id, today)) {
            return Some(Balances::Recorded {
                snapshot: f.snapshot,
                on: f.date,
                accounts: f.counts.total() - f.counts.missing,
                carried: f.counts.carried + f.counts.kept,
                missing: f.rows.iter().filter(|r| !r.archived && r.status == BalanceOrigin::Missing && r.has_earlier_balance).count(),
            });
        }
        match (last, snapshots.first()) {
            (None, Some(first)) => Some(Balances::BeforeFirst { first: first.date }),
            _ => active.then_some(Balances::Missing { last }),
        }
    }

    fn spending_item(&self, period: Period, over: bool, flow: &Flow, today: Date) -> Option<Item> {
        if flow.bills == 0 {
            return None;
        }
        // Part of a month isn't set against the whole of another.
        let before = self.flow(whole_month(period.from.add_months(-1)));
        let before = (over && before.bills > 0).then(|| flow.spent - before.spent);
        let changes = self.spending_changes(Choice::Dates(period), today, &BillSelection::new(Scope::All, TagFilter::default()));
        let year_ago = changes.window.last.filter(|_| changes.has_prior).map(|last| (last, changes.diff));
        (before.is_some() || year_ago.is_some()).then_some(Item::Spending { before, year_ago })
    }

    /// The first goal as the Goals page lists them, which says where it stands now.
    fn goals_item(&self) -> Option<Item> {
        let order = self.goal_order(1);
        let (goal, status) = order.first()?;
        Some(Item::Goals {
            first: goal.id,
            stands: status.as_ref().map(|s| GoalStands { as_of: s.as_of, reached: s.reached(goal.target), tenths: s.percent_tenths(goal.target) }),
            count: order.len(),
        })
    }
}

#[cfg(test)]
#[path = "monthly_review_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "monthly_review_ends_tests.rs"]
mod ends_tests;
