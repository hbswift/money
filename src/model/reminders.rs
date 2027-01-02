//! Recurring bills (B3): reminders that a bill is usually logged by now. A reminder never
//! counts as a bill and never adds one by itself: it only offers the ordinary bill form,
//! prefilled, or a bill already logged to use.
//!
//! - **Occurrences.** Occurrence `i` (from zero) is the anchor moved `i × every` months, the
//!   day clamped only in the result (a Jan 31 anchor: Feb 28 or 29, then Mar 31). The next
//!   reminder is the earliest occurrence neither resolved by a bill nor skipped; it is
//!   pending on or before today. One resolution per occurrence; a bill resolves at most one.
//! - **A new repeat or next date** (editing, resuming) starts the schedule again from the
//!   new date, exactly as chosen, and changes unanswered occurrences only: an answered one
//!   on or after that date stays answered as the new schedule's occurrence in its calendar
//!   month, when there is one; every other stays as it was, with its date and bill
//!   ([`Reminder::earlier`]), so its bill is never offered as a match again.
//! - **Last logged** is the most recent existing positive bill a resolution links (or the
//!   bill the reminder was made from).
//! - **Matches.** A bill may answer a reminder when it is positive, has the same payee (B9's
//!   key), the same category, falls in the occurrence's calendar month, resolves no other
//!   occurrence, and pays no other debt.

use serde::{Deserialize, Serialize};

use super::expenses::Bill;
use super::subscriptions::{Pause, ReminderState};
use super::{AccountId, BillId, CategoryId, Data, Date, ReminderId, payees};

/// How often a reminder comes round, in months.
pub const EVERY: [u8; 5] = [1, 2, 3, 6, 12];

/// One reminder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: ReminderId,
    pub payee: String,
    pub category: CategoryId,
    /// The debt each bill confirmed from it pays, by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt: Option<AccountId>,
    /// The bill it was made from (the last confirmed reference at the start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<BillId>,
    /// Months between occurrences (one of [`EVERY`]).
    pub every: u8,
    /// Occurrence zero's date.
    pub anchor: Date,
    /// Paused by hand, until resumed by hand. A subscription's pause isn't here: ask
    /// [`Data::reminder_state`], [`Data::reminder_next`] and [`Data::reminder_skips`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// Fill in the last amount when a bill is logged from it.
    #[serde(default = "yes")]
    pub fill_amount: bool,
    /// What became of each occurrence answered so far.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved: Vec<Resolution>,
    /// Occurrences answered under a schedule since replaced, with their dates then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<Answered>,
}

fn yes() -> bool {
    true
}

/// An occurrence answered: by a bill, or skipped (`bill` none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub occurrence: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bill: Option<BillId>,
}

/// An occurrence answered under an earlier schedule: its date then, and its bill (`None`:
/// skipped).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answered {
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bill: Option<BillId>,
}

/// `Monthly`, `Every 3 months`, `Yearly`.
pub fn every_words(every: u8) -> String {
    match every {
        1 => "Monthly".into(),
        12 => "Yearly".into(),
        n => format!("Every {n} months"),
    }
}

/// The form's choice: `Every month`, `Every 2 months`, `Every year`.
pub fn every_choice(every: u8) -> String {
    match every {
        1 => "Every month".into(),
        12 => "Every year".into(),
        n => format!("Every {n} months"),
    }
}

impl Reminder {
    /// Occurrence `i`'s date.
    pub fn date_of(&self, i: u32) -> Date {
        self.anchor.add_months(i.saturating_mul(u32::from(self.every)).min(i32::MAX as u32) as i32)
    }

    pub fn resolution(&self, i: u32) -> Option<&Resolution> {
        self.resolved.iter().find(|r| r.occurrence == i)
    }

    /// The earliest occurrence neither resolved nor skipped, nor inside one of `pauses`, and its
    /// date. [`Data::reminder_next`] knows a reminder's pauses.
    pub(super) fn next_outside(&self, pauses: &[Pause]) -> (u32, Date) {
        self.first_open(0, pauses, |_| true)
    }

    /// The first occurrence from `i` on that is open and dated as `wanted`.
    fn first_open(&self, mut i: u32, pauses: &[Pause], wanted: impl Fn(Date) -> bool) -> (u32, Date) {
        loop {
            let d = self.date_of(i);
            let open = self.resolution(i).is_none() && wanted(d) && !pauses.iter().any(|p| p.covers(d));
            if open || i >= 100_000 {
                return (i, d);
            }
            i += 1;
        }
    }

    /// Whether `bill` resolves one of this reminder's occurrences, now or under an earlier
    /// schedule.
    pub fn resolves(&self, bill: BillId) -> bool {
        self.resolved.iter().any(|r| r.bill == Some(bill)) || self.earlier.iter().any(|r| r.bill == Some(bill))
    }

    /// Resumes the original schedule on `today`: the occurrences missed while it was paused are
    /// recorded as skipped (never surfaced as due, never paid), and the anchor, with its day of
    /// the month, stays.
    pub fn resume(&mut self, today: Date) {
        self.paused = false;
        for i in (0..100_000).take_while(|i| self.date_of(*i) < today).collect::<Vec<_>>() {
            if self.resolution(i).is_none() {
                self.resolved.push(Resolution { occurrence: i, bill: None });
            }
        }
        self.resolved.sort_by_key(|x| x.occurrence);
    }

    /// A new repeat and next date: the schedule starts again at `anchor`, exactly. Answered
    /// occurrences on or after it stay answered as the new occurrence in their calendar month
    /// (when the new schedule has one there); every other answer is kept with its date.
    pub fn reschedule(&mut self, every: u8, anchor: Date) {
        let old = self.clone();
        self.every = every.max(1);
        self.anchor = anchor;
        self.resolved.clear();
        self.earlier.clear();
        let month = |d: Date| i64::from(d.year()) * 12 + i64::from(d.month());
        // Answers under the schedule being replaced, and those kept from earlier ones: a
        // schedule that comes back to a month answered before finds its answer again.
        let answers = old.resolved.iter().map(|x| (old.date_of(x.occurrence), x.bill)).chain(old.earlier.iter().map(|x| (x.date, x.bill)));
        for (date, bill) in answers {
            let x = Resolution { occurrence: 0, bill };
            let m = month(date) - month(anchor);
            let j = (date >= anchor && m % i64::from(self.every) == 0).then(|| u32::try_from(m / i64::from(self.every)).ok()).flatten();
            match j {
                Some(j) if self.resolution(j).is_none() => self.resolved.push(Resolution { occurrence: j, bill: x.bill }),
                _ => self.earlier.push(Answered { date, bill: x.bill }),
            }
        }
        self.resolved.sort_by_key(|x| x.occurrence);
        self.earlier.sort_by_key(|x| x.date);
    }
}

impl Data {
    /// Resuming `r` on `today` (B3 workflow 9): the first occurrence of the original schedule on
    /// or after today (after the pause of its subscription, if that is paused).
    /// Counted from the anchor, so a 31st stays the 31st where the month has one.
    pub fn reminder_resumes(&self, r: &Reminder, today: Date) -> Date {
        let (i, _) = self.reminder_next(r);
        r.first_open(i, self.reminder_pauses(r), |d| d >= today).1
    }

    pub fn reminder(&self, id: ReminderId) -> Option<&Reminder> {
        self.reminders.iter().find(|r| r.id == id)
    }

    pub fn reminder_mut(&mut self, id: ReminderId) -> Option<&mut Reminder> {
        self.reminders.iter_mut().find(|r| r.id == id)
    }

    /// The most recent existing positive bill a reminder links (or its seed).
    pub fn last_logged(&self, r: &Reminder) -> Option<&Bill> {
        r.resolved
            .iter()
            .filter_map(|x| x.bill)
            .chain(r.earlier.iter().filter_map(|x| x.bill))
            .chain(r.seed)
            .filter_map(|id| self.bill(id))
            .filter(|b| b.amount > super::Money::ZERO)
            .max_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)))
    }

    /// Every bill that resolves an occurrence of some reminder (answered now or under an
    /// earlier schedule): [`Data::bill_resolves_any`] for many bills at once.
    pub fn resolving_bills(&self) -> std::collections::HashSet<BillId> {
        self.reminders.iter().flat_map(|r| r.resolved.iter().filter_map(|x| x.bill).chain(r.earlier.iter().filter_map(|x| x.bill))).collect()
    }

    /// Whether `bill` resolves an occurrence of any reminder (other than `except`).
    pub fn bill_resolves_any(&self, bill: BillId, except: Option<ReminderId>) -> bool {
        self.reminders.iter().any(|r| Some(r.id) != except && r.resolves(bill))
    }

    /// Bills that may answer occurrence `i` of reminder `r`: positive, the same payee and
    /// category, in that occurrence's calendar month, resolving nothing else, paying no other
    /// debt. Nearest the occurrence's date first, then newest.
    pub fn reminder_matches(&self, r: &Reminder, i: u32) -> Vec<&Bill> {
        let due = r.date_of(i);
        let key = payees::key(&r.payee);
        let mut v: Vec<&Bill> = self
            .bills
            .iter()
            .filter(|b| {
                b.amount > super::Money::ZERO
                    && payees::key(&b.payee) == key
                    && b.has_category(r.category)
                    && b.date.year() == due.year()
                    && b.date.month() == due.month()
                    && !self.bill_resolves_any(b.id, None)
                    && (b.debt.is_none() || b.debt == r.debt)
            })
            .collect();
        v.sort_by(|a, b| {
            let da = due.days_until(a.date).abs();
            let db = due.days_until(b.date).abs();
            da.cmp(&db).then(b.date.cmp(&a.date)).then(b.id.cmp(&a.id))
        });
        v
    }

    /// The pending occurrences, earliest first, then by payee.
    pub fn pending_reminders(&self, today: Date) -> Vec<(ReminderId, u32, Date)> {
        let mut v: Vec<(ReminderId, u32, Date, String)> =
            self.reminders.iter().filter(|r| self.reminder_state(r, today) == ReminderState::Active)
                .map(|r| (r, self.reminder_next(r)))
                .filter(|(_, (_, d))| *d <= today)
                .map(|(r, (i, d))| (r.id, i, d, r.payee.to_lowercase()))
                .collect();
        v.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.3.cmp(&b.3)));
        v.into_iter().map(|(id, i, d, _)| (id, i, d)).collect()
    }

    /// Resolves occurrence `i` of reminder `id` by `bill` (`None`: skipped). A bill already
    /// resolving another occurrence isn't used twice.
    pub fn resolve_reminder(&mut self, id: ReminderId, i: u32, bill: Option<BillId>) -> bool {
        if let Some(b) = bill
            && self.bill_resolves_any(b, None)
        {
            return false;
        }
        let Some(r) = self.reminder_mut(id) else { return false };
        if r.resolution(i).is_some() {
            return false;
        }
        r.resolved.push(Resolution { occurrence: i, bill });
        r.resolved.sort_by_key(|x| x.occurrence);
        true
    }

    /// The one reminder occurrence that linking `bill` to `debt` answers (B3 point 8): an active
    /// reminder for that debt with the bill's payee and category, whose occurrence in the
    /// bill's calendar month is unanswered. None when there is no such occurrence, or more
    /// than one (they stay pending until reviewed), or the bill isn't a payment.
    pub fn reminder_linked_by(&self, bill: BillId, debt: AccountId) -> Option<(ReminderId, u32, Date)> {
        let b = self.bill(bill).filter(|b| b.amount > super::Money::ZERO && !self.bill_resolves_any(b.id, None))?;
        let key = payees::key(&b.payee);
        let month = b.date.first_of_month();
        let mut found = self.reminders.iter()
            .filter(|r| !r.paused && r.debt == Some(debt) && b.has_category(r.category) && payees::key(&r.payee) == key)
            .filter_map(|r| {
                let mut i = 0u32;
                loop {
                    let d = r.date_of(i);
                    if d.first_of_month() > month || i > 10_000 {
                        return None;
                    }
                    if d.first_of_month() == month && r.resolution(i).is_none() {
                        return Some((r.id, i, d));
                    }
                    i += 1;
                }
            });
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    /// Undoes a skip of occurrence `i`, made for `on`: nothing when the schedule has moved
    /// since and occurrence `i` falls on another date (it would be another month's skip).
    pub fn unskip_reminder(&mut self, id: ReminderId, i: u32, on: Date) -> bool {
        let Some(r) = self.reminder_mut(id) else { return false };
        if r.date_of(i) != on {
            return false;
        }
        let before = r.resolved.len();
        r.resolved.retain(|x| !(x.occurrence == i && x.bill.is_none()));
        r.resolved.len() != before
    }

    /// Whether editing `bill` to `amount` and `debt` opens an occurrence it answered again: a
    /// refund does; so does moving it off the debt it paid, unless it now pays the debt of a
    /// reminder it answers (a reminder whose debt was changed since, its old bill brought to
    /// the new debt, still matches). An unlinked answer given a debt keeps its answer, and so
    /// does any answer of a reminder with no debt (it takes any positive bill).
    pub fn edit_reopens(&self, bill: BillId, amount: super::Money, debt: Option<AccountId>) -> bool {
        let was = self.bill(bill).and_then(|b| b.debt);
        self.reminders.iter().filter(|r| r.resolves(bill))
            .any(|r| amount <= super::Money::ZERO || (r.debt.is_some() && was.is_some() && was != debt && debt != r.debt))
    }

    /// A bill deleted or made a refund: the occurrence it resolved is open again. Returns the
    /// reminders reopened, with the occurrence's date.
    pub fn reopen_for_bill(&mut self, bill: BillId) -> Vec<(ReminderId, Date)> {
        let mut out = Vec::new();
        for r in &mut self.reminders {
            let dates: Vec<Date> = r.resolved.iter().filter(|x| x.bill == Some(bill)).map(|x| r.date_of(x.occurrence)).collect();
            if !dates.is_empty() {
                r.resolved.retain(|x| x.bill != Some(bill));
                out.extend(dates.into_iter().map(|d| (r.id, d)));
            }
            // An answer under an earlier schedule has no occurrence to open again.
            r.earlier.retain(|x| x.bill != Some(bill));
            if r.seed == Some(bill) {
                r.seed = None;
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "reminders_tests.rs"]
mod tests;
