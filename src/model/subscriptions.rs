//! Subscriptions (issue #36): what a book remembers about a recurring charge, and the one
//! rule that pauses a reminder with its subscription.
//!
//! - **Saved:** which bills the person confirmed (by id), how often they come, the linked
//!   reminder, every pause with its dates, and whether it was archived (with the date it ended)
//!   or dismissed as a suggestion. Nothing else: prices, history and next dates are worked out
//!   from the bills each time ([`super::subscription_report`]), never kept beside them.
//! - **Phases.** [`Stage`] is what is saved; [`Phase`] is what it is on a day. A pause ends by
//!   itself because [`Subscription::phase`] asks today's date: nothing is saved for it to end.
//! - **Reminders.** A linked reminder is for the same charge and never pays a debt: one edited
//!   into something else loses the link ([`Data::reminder_leaves`]). A pause lives on the subscription only. Everything that reads a reminder's
//!   dates asks [`Data::reminder_state`], [`Data::reminder_next`] or [`Data::reminder_skips`],
//!   so Recurring bills, Overview and Cash flow can't disagree, during a pause or after it. An occurrence dated inside a pause is passed over for good; one from before
//!   the pause is still there afterwards.

use serde::{Deserialize, Serialize};

use super::expenses::Bill;
use super::reminders::{EVERY, Reminder, Resolution};
use super::subscription_charges::{follows, off_schedule, slack};
use super::{AccountId, BillId, Data, Date, ReminderId, SubscriptionId, payees};

/// One recurring charge the person confirmed, or a suggestion they dismissed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subscription {
    pub id: SubscriptionId,
    /// The payee when it was confirmed. Its bills say what it is called now
    /// ([`super::subscription_report`]); this is for when they are gone.
    pub payee: String,
    /// Months between charges (one of [`EVERY`]).
    pub every: u8,
    /// The bills it is known by. Later ones are found from these, not added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bills: Vec<BillId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<ReminderId>,
    #[serde(default)]
    pub stage: Stage,
    /// Oldest first. Past ones are kept: the dates in them stay skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pauses: Vec<Pause>,
}

/// What is saved about where a subscription stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    #[default]
    Active,
    /// Cancelled; its last day.
    Archived { ended: Date },
    /// Not a subscription: never suggested again from its bills or the ones that follow them.
    Dismissed,
}

/// A pause: from the day it was made up to, but not including, the day it resumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pause {
    pub from: Date,
    pub until: Date,
}

impl Pause {
    pub fn covers(self, d: Date) -> bool {
        self.from <= d && d < self.until
    }
}

/// Where a subscription stands on a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Active,
    Paused(Pause),
    Archived { ended: Date },
    Dismissed,
}

/// What a person can do to a saved subscription.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Pauses it until `until`, or moves the date a paused one resumes.
    Pause { until: Date },
    Resume,
    /// Archives it, or changes the date an archived one ended. Never a day still to come.
    Archive { ended: Date },
    Restore,
}

/// Whether a reminder is asking for its bills on a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderState {
    Active,
    /// Paused by hand, or stopped with its subscription, until the person resumes it.
    Paused,
    /// Paused with its subscription.
    PausedUntil(Date),
}

impl Subscription {
    pub fn phase(&self, today: Date) -> Phase {
        match self.stage {
            Stage::Archived { ended } => Phase::Archived { ended },
            Stage::Dismissed => Phase::Dismissed,
            Stage::Active => self.pauses.iter().find(|p| p.covers(today)).map_or(Phase::Active, |p| Phase::Paused(*p)),
        }
    }

    /// Takes `step` on `today`. False, and nothing changed, when it can't be taken from where
    /// the subscription stands, a pause would end on or before today, or it would end after it.
    pub fn take(&mut self, step: Step, today: Date) -> bool {
        match (self.phase(today), step) {
            (now @ (Phase::Active | Phase::Paused(_)), Step::Pause { until }) if until > today => {
                let from = if let Phase::Paused(p) = now { p.from } else { today };
                // A pause from a day still to come (the Mac's clock was set back) gives way.
                self.pauses.retain(|p| p.from < from);
                self.pauses.push(Pause { from, until });
            }
            (Phase::Paused(_), Step::Resume) => self.end_pause(today),
            (_, Step::Archive { ended }) if ended > today => return false,
            (Phase::Active | Phase::Paused(_), Step::Archive { ended }) => {
                self.end_pause(today);
                self.stage = Stage::Archived { ended };
            }
            (Phase::Archived { .. }, Step::Archive { ended }) => self.stage = Stage::Archived { ended },
            (Phase::Archived { .. }, Step::Restore) => self.stage = Stage::Active,
            _ => return false,
        }
        true
    }

    fn end_pause(&mut self, today: Date) {
        self.pauses.iter_mut().for_each(|p| p.until = p.until.min(today));
        self.pauses.retain(|p| p.from < p.until);
    }
}

impl Data {
    pub fn subscription(&self, id: SubscriptionId) -> Option<&Subscription> {
        self.subscriptions.iter().find(|s| s.id == id)
    }

    /// Takes `step` on subscription `id`. Archiving stops its reminder (an open-ended pause, so
    /// restoring leaves it paused until the person resumes it). No bill is ever touched.
    pub fn step_subscription(&mut self, id: SubscriptionId, step: Step, today: Date) -> bool {
        let Some(s) = self.subscriptions.iter_mut().find(|s| s.id == id) else { return false };
        let was = s.phase(today);
        if !s.take(step, today) {
            return false;
        }
        let stops = matches!(step, Step::Archive { .. }) && !matches!(was, Phase::Archived { .. });
        if let Some(r) = s.reminder.filter(|_| stops).and_then(|r| self.reminder_mut(r)) {
            r.paused = true;
        }
        true
    }

    /// Remembers a charge: confirmed (with the reminder it already has, if any) or dismissed.
    pub fn add_subscription(&mut self, payee: &str, every: u8, bills: Vec<BillId>, stage: Stage) -> SubscriptionId {
        let reminder = if stage == Stage::Active { self.reminder_like(payee, every, &bills, None) } else { None };
        let id = SubscriptionId(self.new_id());
        self.subscriptions.push(Subscription { id, payee: payees::tidy(payee), every, bills, reminder, stage, pauses: Vec::new() });
        id
    }

    /// Forgets a subscription (Undo of a confirmation or a dismissal): it may be suggested again.
    pub fn forget_subscription(&mut self, id: SubscriptionId) {
        self.subscriptions.retain(|s| s.id != id);
    }

    /// A reminder of that payee already made for the charge behind `bills`: one they answered or
    /// it was made from, else the only one that repeats as often and has no bill yet (its bills
    /// would say it is for another plan). Never one that pays a debt or that another
    /// subscription has.
    pub fn reminder_like(&self, payee: &str, every: u8, bills: &[BillId], except: Option<SubscriptionId>) -> Option<ReminderId> {
        let key = payees::key(payee);
        let others = || self.subscriptions.iter().filter(|s| Some(s.id) != except);
        let free = || self.reminders.iter().filter(|r| r.debt.is_none() && payees::key(&r.payee) == key && !others().any(|s| s.reminder == Some(r.id)));
        if let Some(r) = free().find(|r| bills.iter().any(|b| r.seed == Some(*b) || r.resolves(*b))) {
            return Some(r.id);
        }
        // With two plans at one payee only an answered bill tells whose reminder it is.
        if others().any(|s| s.stage == Stage::Active && s.every == every && payees::key(&s.payee) == key) {
            return None;
        }
        let mut same = free().filter(|r| r.every == every && self.last_logged(r).is_none());
        let first = same.next().filter(|_| same.next().is_none())?;
        // Nothing but its day says whose it is when the payee charges for another plan too.
        let mut rest: Vec<&Bill> = self.bills.iter().filter(|b| b.amount.is_positive() && !bills.contains(&b.id) && payees::key(&b.payee) == key).collect();
        rest.sort_by_key(|b| (b.amount, b.date));
        let another = rest.windows(2).any(|w| w[0].amount == w[1].amount && follows(w[0].date, w[1].date, every));
        let day = bills.iter().filter_map(|b| self.bill(*b)).map(|b| b.date).max();
        let near = |d: Date| d == first.anchor || off_schedule(d.min(first.anchor), d.max(first.anchor), every).0 <= slack(every);
        (!another || day.is_some_and(near)).then_some(first.id)
    }

    /// Links a reminder no other subscription has to subscription `id`.
    pub fn link_subscription_reminder(&mut self, id: SubscriptionId, reminder: ReminderId) {
        self.subscriptions.iter_mut().filter(|s| s.id == id).for_each(|s| s.reminder = Some(reminder));
    }

    /// Whether linked reminder `id`, changed to `payee` and `debt`, is no longer for its
    /// subscription's charge: it pays a debt, or goes to a payee that isn't its bills' now. Another
    /// repeat or date is still the same charge.
    pub fn reminder_leaves(&self, id: ReminderId, payee: &str, debt: Option<AccountId>) -> bool {
        let (Some(r), Some(s)) = (self.reminder(id), self.subscriptions.iter().find(|s| s.reminder == Some(id))) else { return false };
        let key = payees::key(payee);
        let bills: Vec<&Bill> = s.bills.iter().filter_map(|b| self.bill(*b)).collect();
        let named = bills.iter().filter(|b| payees::key(&b.payee) == key).count();
        debt.is_some() || named * 2 <= bills.len() && [&r.payee, &s.payee].into_iter().all(|p| payees::key(p) != key)
    }

    /// Ends reminder `id`'s link. The dates its pauses passed over before `before` are skipped,
    /// so they don't come back as due.
    pub fn unlink_reminder(&mut self, id: ReminderId, before: Date) {
        let Some(s) = self.subscriptions.iter_mut().find(|s| s.reminder == Some(id)) else { return };
        s.reminder = None;
        let pauses = s.pauses.clone();
        let Some(r) = self.reminder_mut(id) else { return };
        let passed: Vec<u32> = (0..100_000).take_while(|i| r.date_of(*i) < before)
            .filter(|i| r.resolution(*i).is_none() && pauses.iter().any(|p| p.covers(r.date_of(*i)))).collect();
        r.resolved.extend(passed.into_iter().map(|occurrence| Resolution { occurrence, bill: None }));
        r.resolved.sort_by_key(|x| x.occurrence);
    }

    /// Removes a reminder, and the link to it.
    pub fn delete_reminder(&mut self, id: ReminderId) {
        self.reminders.retain(|r| r.id != id);
        self.subscriptions.iter_mut().filter(|s| s.reminder == Some(id)).for_each(|s| s.reminder = None);
    }

    /// The pauses of the subscription `r` belongs to.
    pub(super) fn reminder_pauses(&self, r: &Reminder) -> &[Pause] {
        self.subscriptions.iter().find(|s| s.reminder == Some(r.id)).map_or(&[], |s| &s.pauses)
    }

    /// Whether `r` asks for anything on `today`.
    pub fn reminder_state(&self, r: &Reminder, today: Date) -> ReminderState {
        if r.paused {
            return ReminderState::Paused;
        }
        self.reminder_pauses(r).iter().find(|p| p.covers(today)).map_or(ReminderState::Active, |p| ReminderState::PausedUntil(p.until))
    }

    /// Whether an occurrence of `r` on `date` falls in a pause, and so is never due.
    pub fn reminder_skips(&self, r: &Reminder, date: Date) -> bool {
        self.reminder_pauses(r).iter().any(|p| p.covers(date))
    }

    /// `r`'s earliest occurrence neither answered, skipped nor inside a pause, and its date.
    pub fn reminder_next(&self, r: &Reminder) -> (u32, Date) {
        r.next_outside(self.reminder_pauses(r))
    }

    /// Restores what a hand-edited file may have broken.
    pub(super) fn normalize_subscriptions(&mut self) {
        let mut linked = std::collections::HashSet::new();
        let known: std::collections::HashSet<ReminderId> = self.reminders.iter().filter(|r| r.debt.is_none()).map(|r| r.id).collect();
        for s in &mut self.subscriptions {
            if !EVERY.contains(&s.every) {
                s.every = 1;
            }
            s.reminder = s.reminder.filter(|r| known.contains(r) && linked.insert(*r));
            s.pauses.retain(|p| p.from < p.until);
            s.pauses.sort_by_key(|p| p.from);
            s.pauses.dedup_by(|later, p| {
                let meets = later.from < p.until;
                p.until = if meets { p.until.max(later.until) } else { p.until };
                meets
            });
        }
    }
}

#[cfg(test)]
#[path = "subscriptions_tests.rs"]
mod tests;
