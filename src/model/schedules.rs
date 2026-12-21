//! Recurring income schedules: definitions, calendar slot arithmetic, single-payment
//! exceptions, and schedule editing.
//!
//! Calendar rules (book-local civil dates, years 1..=9999; no UTC or business-day shifts):
//! - **Daily / Weekly / Every two weeks**: `anchor + i * (1 | 7 | 14)` days for `i >= 0`.
//! - **Monthly / Quarterly / Yearly**: shift `(anchor.year, anchor.month)` by `i * (1 | 3 | 12)`
//!   months; day is `last_of_month` when `last_day` is true, else `min(anchor.day, days_in_month)`.
//!   Always shifts from the original anchor day, never from a previously clamped date
//!   (Jan 31 -> Feb 28 -> Mar 31; Nov 30 numeric -> Dec 30; Nov 30 Last day -> Dec 31).
//! - **Twice a month**: two fixed calendar days each month, `first` in `1..=27` and `second` in
//!   `(first + 1)..=31` or `LastDay` (clamped in short months so February never collapses).
//!   `first_date` must match one of the two days in its month; earlier days in that month are
//!   excluded.
//! - **Exceptions**: keyed by `(schedule_id, original nominal date)`. Moving a payment keeps its
//!   nominal key, validates `effective > today`, `effective <= end_date` (if any), and no
//!   collision with any other active or skipped slot in the same schedule.
//!
//! Worked example (Home on 2026-11-20):
//! - Alex: Every two weeks from 2026-11-20, $2,686.67. Nov 20 records today; upcoming starts
//!   Dec 4, Dec 18, Jan 1, Jan 15, Jan 29...
//! - Sam: Monthly (Last day) from 2026-11-30, $3,974.94. Upcoming: Nov 30, Dec 31, Jan 31,
//!   Feb 28... Moving Alex's Dec 18 to Dec 17 ($2,250, "Unpaid leave") and skipping Sam's Dec 31
//!   leaves December with $2,686.67 + $2,250.00 = $4,936.67.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

pub use super::schedules_cadence::{Cadence, CadenceKind, ScheduledOrigin, SecondDay, ordinal};
pub use super::schedules_edit::MovedOutRef;
pub use super::schedules_pay::{PayLink, PayLinkStatus};
use super::{Date, IncomeScheduleId, Money};

/// One-off change or skip for a single nominal date of a schedule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleException {
    pub nominal: Date,
    /// Replacement effective date when moved from `nominal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    /// Replacement positive amount when changed from the schedule's regular amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Money>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Preserves `date`, `amount`, and `note` so Restore brings them back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
}

impl ScheduleException {
    pub fn effective_date(&self) -> Date {
        self.date.unwrap_or(self.nominal)
    }

    pub fn is_empty(&self) -> bool {
        self.date.is_none() && self.amount.is_none() && self.note.is_empty() && !self.skipped
    }

    pub fn has_changes(&self) -> bool {
        self.date.is_some() || self.amount.is_some() || !self.note.is_empty()
    }
}

/// A due occurrence held for user review because an entry with the same date and source
/// already existed in Income.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingMatch {
    pub nominal: Date,
    pub date: Date,
    pub source: String,
    pub amount: Money,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// One recurring income schedule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IncomeSchedule {
    pub id: IncomeScheduleId,
    pub source: String,
    /// Regular net payment, positive integer cents.
    pub amount: Money,
    pub cadence: Cadence,
    pub first_date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_date: Option<Date>,
    /// Monotone high-water mark of examined nominal dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processed_through: Option<Date>,
    /// Sparse per-occurrence overrides and skips, keyed by nominal date.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<ScheduleException>,
    /// Nominal dates beyond `processed_through` already settled via an earlier effective move.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumed_early: Vec<Date>,
    /// Due slots held for duplicate confirmation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_matches: Vec<PendingMatch>,
    /// Remembered Pay person and copied figures when filled from Pay (format level 7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_link: Option<PayLink>,
}

/// One resolved occurrence for display or forecast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub schedule: IncomeScheduleId,
    pub source: String,
    pub nominal: Date,
    pub date: Date,
    pub base_amount: Money,
    pub amount: Money,
    pub note: String,
    pub changed: bool,
    pub skipped: bool,
}

/// Input to create or update a schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleInput {
    pub source: String,
    pub amount: Money,
    pub cadence: Cadence,
    pub first_date: Date,
    pub end_date: Option<Date>,
    pub pay_link: Option<PayLink>,
}

/// An exception that would be dropped by a schedule edit (window 107).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrphanedException {
    pub nominal: Date,
    pub effective: Date,
    pub amount: Money,
    pub base_amount: Money,
    pub note: String,
    pub skipped: bool,
    /// Nearby replacement occurrence `(date, effective_amount)` in the updated schedule's
    /// same calendar month when the phase changed (for window 107 copy).
    pub replacement: Option<(Date, Money)>,
}

/// What a single-payment change or skip can undo (in-session only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExceptionUndo {
    pub schedule: IncomeScheduleId,
    pub nominal: Date,
    pub previous: Option<ScheduleException>,
    pub message: String,
    /// When a payment moved outside the active month filter, its new date (for Show payment).
    pub moved_to: Option<Date>,
}

/// Outcome of creating/validating a schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleStatus {
    /// Has an unskipped future payment on this date.
    Next(Date),
    /// Every remaining future occurrence is currently skipped (reversible).
    AllSkipped,
    /// No future occurrences remain.
    Ended,
}

impl IncomeSchedule {
    /// Whether `date` falls on this schedule's cadence grid within `first_date..=end_date`,
    /// without checking other schedule invariants (used internally by `is_valid` and edit previews).
    pub(crate) fn contains_cadence_slot(&self, date: Date) -> bool {
        if date < self.first_date || self.end_date.is_some_and(|e| date > e) {
            return false;
        }
        self.cadence
            .first_index_on_or_after(self.first_date, date)
            .and_then(|i| self.cadence.slot_at(self.first_date, i))
            == Some(date)
    }

    /// Whether this loaded schedule has valid core invariants and can safely generate slots.
    pub fn is_valid(&self) -> bool {
        let trimmed = self.source.trim();
        let mut pending_nominals = HashSet::with_capacity(self.pending_matches.len());
        if trimmed.is_empty()
            || trimmed.chars().count() > 80
            || !self.amount.is_positive()
            || !self.cadence.is_valid(self.first_date)
            || self.end_date.is_some_and(|e| e < self.first_date)
            || !self.pending_matches.iter().all(|m| {
                m.amount.is_positive()
                    && !m.source.trim().is_empty()
                    && pending_nominals.insert(m.nominal)
            })
        {
            return false;
        }
        let mut ex_nominals = HashSet::with_capacity(self.exceptions.len());
        let mut ex_effectives = HashSet::with_capacity(self.exceptions.len());
        for e in &self.exceptions {
            let eff = e.effective_date();
            if e.amount.is_some_and(|a| !a.is_positive())
                || self.end_date.is_some_and(|end| eff > end)
                || !ex_nominals.insert(e.nominal)
                || !ex_effectives.insert(eff)
            {
                return false;
            }
            if e.nominal >= self.first_date {
                if !self.contains_cadence_slot(e.nominal) {
                    return false;
                }
            } else if eff <= e.nominal {
                // Only a legitimate delayed move from a prior phase may have nominal < first_date.
                return false;
            }
        }
        // Reject moved exceptions landing on an untouched regular slot of the same schedule.
        for e in &self.exceptions {
            let eff = e.effective_date();
            if eff != e.nominal
                && self.contains_cadence_slot(eff)
                && self.processed_through.is_none_or(|pt| eff > pt)
                && !ex_nominals.contains(&eff)
                && !self.is_consumed_early(eff)
                && !self.has_pending(eff)
            {
                return false;
            }
        }
        true
    }

    /// Whether this valid schedule has any unskipped payment (regular slot or live exception)
    /// due on or before `today` that has not yet been settled.
    pub fn has_unskipped_due_payment(&self, today: Date) -> bool {
        if !self.is_valid() {
            return false;
        }
        let ex_nominals: HashSet<Date> = self.exceptions.iter().map(|e| e.nominal).collect();
        let reg_start = match self.processed_through {
            Some(pt) => pt.checked_add_days(1).map(|d| d.max(self.first_date)),
            None => Some(self.first_date),
        };
        if let Some(start) = reg_start
            && start <= today
            && self
                .nominal_slots_in(start, today)
                .into_iter()
                .any(|d| !ex_nominals.contains(&d) && !self.is_consumed_early(d) && !self.has_pending(d))
        {
            return true;
        }
        self.exceptions.iter().any(|ex| {
            let eff = ex.effective_date();
            !ex.skipped
                && eff <= today
                && self.end_date.is_none_or(|e| eff <= e)
                && !self.is_consumed_early(ex.nominal)
                && !self.has_pending(ex.nominal)
        })
    }

    /// Sorts sparse vectors on file load WITHOUT deduplicating conflicting exceptions or
    /// pending matches, so `is_valid()` catches hand-edited conflicts and suspends the rule.
    pub fn normalize_loaded(&mut self) {
        self.exceptions.retain(|e| !e.is_empty());
        self.exceptions.sort_by_key(|e| e.nominal);
        self.consumed_early.sort_unstable();
        self.consumed_early.dedup();
        if let Some(pt) = self.processed_through {
            self.consumed_early.retain(|d| *d > pt);
        }
        self.pending_matches.sort_by_key(|m| (m.date, m.nominal));
    }

    /// Keeps sparse vectors sorted and deduplicated by nominal date (last wins).
    pub fn normalize(&mut self) {
        self.exceptions.sort_by_key(|e| e.nominal);
        let mut ex: Vec<ScheduleException> = Vec::with_capacity(self.exceptions.len());
        for e in self.exceptions.drain(..) {
            if e.is_empty() {
                continue;
            }
            if ex.last().is_some_and(|last| last.nominal == e.nominal) {
                *ex.last_mut().unwrap() = e;
            } else {
                ex.push(e);
            }
        }
        self.exceptions = ex;

        self.consumed_early.sort_unstable();
        self.consumed_early.dedup();
        if let Some(pt) = self.processed_through {
            self.consumed_early.retain(|d| *d > pt);
        }

        self.pending_matches.sort_by_key(|m| (m.date, m.nominal));
        let mut pm: Vec<PendingMatch> = Vec::with_capacity(self.pending_matches.len());
        for m in self.pending_matches.drain(..) {
            if !pm.iter().any(|x| x.nominal == m.nominal) {
                pm.push(m);
            }
        }
        self.pending_matches = pm;
    }

    pub fn exception(&self, nominal: Date) -> Option<&ScheduleException> {
        self.exceptions.iter().find(|e| e.nominal == nominal)
    }

    pub fn is_consumed_early(&self, nominal: Date) -> bool {
        self.consumed_early.contains(&nominal)
    }

    pub fn has_pending(&self, nominal: Date) -> bool {
        self.pending_matches.iter().any(|m| m.nominal == nominal)
    }

    /// Whether `date` is a nominal slot of this schedule (within `first_date..=end_date`).
    pub fn contains_nominal(&self, date: Date) -> bool {
        self.is_valid() && self.contains_cadence_slot(date)
    }

    /// Nominal slots of this schedule in `[from, to]` (clamped to `first_date..=end_date`).
    pub fn nominal_slots_in(&self, from: Date, to: Date) -> Vec<Date> {
        if !self.is_valid() || to < from {
            return Vec::new();
        }
        let end = self.end_date.map_or(to, |e| e.min(to));
        let start = from.max(self.first_date);
        if end < start {
            return Vec::new();
        }
        let Some(mut i) = self.cadence.first_index_on_or_after(self.first_date, start) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        while let Some(d) = self.cadence.slot_at(self.first_date, i) {
            if d > end {
                break;
            }
            out.push(d);
            match i.checked_add(1) {
                Some(next) => i = next,
                None => break,
            }
        }
        out
    }

    /// First nominal slot strictly after `boundary` (and within `end_date`), or `None`.
    pub fn first_nominal_after(&self, boundary: Date) -> Option<Date> {
        let next_day = boundary.checked_add_days(1)?;
        self.first_nominal_on_or_after(next_day)
    }

    /// First nominal slot `>= from` (and within `end_date`), or `None`.
    pub fn first_nominal_on_or_after(&self, from: Date) -> Option<Date> {
        if !self.is_valid() {
            return None;
        }
        let start = from.max(self.first_date);
        if self.end_date.is_some_and(|e| start > e) {
            return None;
        }
        let i = self.cadence.first_index_on_or_after(self.first_date, start)?;
        let d = self.cadence.slot_at(self.first_date, i)?;
        self.end_date.is_none_or(|e| d <= e).then_some(d)
    }

    /// The strict lower bound for unprocessed nominal dates: slots `<= processed_boundary`
    /// have already been examined (unless still live in `exceptions`).
    pub fn future_nominal_floor(&self, today: Date) -> Option<Date> {
        let base = match self.processed_through {
            Some(pt) => pt.max(today),
            None => today,
        };
        base.checked_add_days(1)
    }

    /// Remaining future occurrences whose effective date falls in `[from, to]`, where `from > today`.
    /// Includes skipped occurrences (flagged `skipped = true`) and moved-in exceptions.
    pub fn upcoming_in(&self, today: Date, from: Date, to: Date) -> Vec<Occurrence> {
        if !self.is_valid() || to < from {
            return Vec::new();
        }
        let Some(tomorrow) = today.checked_add_days(1) else {
            return Vec::new();
        };
        let from = from.max(tomorrow);
        if to < from {
            return Vec::new();
        }
        let mut out = Vec::new();
        let ex_nominals: HashSet<Date> = self.exceptions.iter().map(|e| e.nominal).collect();

        // 1. Regular nominal slots in [max(from, future_nominal_floor), to] not held by
        //    exceptions, consumed_early, or pending_matches.
        if let Some(floor) = self.future_nominal_floor(today) {
            let reg_from = from.max(floor);
            for nominal in self.nominal_slots_in(reg_from, to) {
                if ex_nominals.contains(&nominal) || self.is_consumed_early(nominal) || self.has_pending(nominal) {
                    continue;
                }
                out.push(Occurrence {
                    schedule: self.id,
                    source: self.source.clone(),
                    nominal,
                    date: nominal,
                    base_amount: self.amount,
                    amount: self.amount,
                    note: String::new(),
                    changed: false,
                    skipped: false,
                });
            }
        }

        // 2. Live exceptions whose effective date falls in [from, to].
        for ex in &self.exceptions {
            let eff = ex.effective_date();
            if eff < from || eff > to {
                continue;
            }
            if self.is_consumed_early(ex.nominal) || self.has_pending(ex.nominal) {
                continue;
            }
            if self.end_date.is_some_and(|e| eff > e) {
                continue;
            }
            out.push(Occurrence {
                schedule: self.id,
                source: self.source.clone(),
                nominal: ex.nominal,
                date: eff,
                base_amount: self.amount,
                amount: ex.amount.unwrap_or(self.amount),
                note: ex.note.clone(),
                changed: ex.has_changes(),
                skipped: ex.skipped,
            });
        }

        out.sort_by(|a, b| a.date.cmp(&b.date).then(a.nominal.cmp(&b.nominal)));
        out
    }

    /// Status of this schedule for the upper Income schedules table (`Next payment` column).
    pub fn status(&self, today: Date) -> ScheduleStatus {
        if !self.is_valid() {
            return ScheduleStatus::Ended;
        }
        let Some(tomorrow) = today.checked_add_days(1) else {
            return ScheduleStatus::Ended;
        };
        let mut best_unskipped: Option<Date> = None;
        let mut any_skipped = false;

        // Check live future exceptions first.
        for ex in &self.exceptions {
            let eff = ex.effective_date();
            if eff < tomorrow || self.is_consumed_early(ex.nominal) || self.has_pending(ex.nominal) {
                continue;
            }
            if self.end_date.is_some_and(|e| eff > e) {
                continue;
            }
            if ex.skipped {
                any_skipped = true;
            } else {
                best_unskipped = Some(best_unskipped.map_or(eff, |b| b.min(eff)));
            }
        }

        // Find the earliest regular nominal slot >= future_nominal_floor not overridden/consumed/pending.
        if let Some(floor) = self.future_nominal_floor(today)
            && self.end_date.is_none_or(|e| floor <= e)
            && let Some(mut i) = self.cadence.first_index_on_or_after(self.first_date, floor.max(self.first_date))
        {
            let ex_nominals: HashSet<Date> = self.exceptions.iter().map(|e| e.nominal).collect();
            let bound = self.exceptions.len() + self.consumed_early.len() + self.pending_matches.len() + 2;
            for _ in 0..bound {
                let Some(d) = self.cadence.slot_at(self.first_date, i) else { break };
                if self.end_date.is_some_and(|e| d > e) {
                    break;
                }
                if !ex_nominals.contains(&d) && !self.is_consumed_early(d) && !self.has_pending(d) {
                    best_unskipped = Some(best_unskipped.map_or(d, |b| b.min(d)));
                    break;
                }
                match i.checked_add(1) {
                    Some(next) => i = next,
                    None => break,
                }
            }
        }

        match best_unskipped {
            Some(d) => ScheduleStatus::Next(d),
            None if any_skipped => ScheduleStatus::AllSkipped,
            None => ScheduleStatus::Ended,
        }
    }

    /// Earliest nominal slot on or after `floor` not already settled early or held pending.
    pub fn first_unsettled_nominal_on_or_after(&self, floor: Date) -> Option<Date> {
        if !self.is_valid() {
            return None;
        }
        if self.end_date.is_some_and(|e| floor > e) {
            return None;
        }
        let mut i = self.cadence.first_index_on_or_after(self.first_date, floor.max(self.first_date))?;
        let max_steps = self.consumed_early.len() + self.pending_matches.len() + 8;
        for _ in 0..max_steps {
            let d = self.cadence.slot_at(self.first_date, i)?;
            if self.end_date.is_some_and(|e| d > e) {
                return None;
            }
            if !self.is_consumed_early(d) && !self.has_pending(d) {
                return Some(d);
            }
            i = i.checked_add(1)?;
        }
        None
    }

    /// The `Next date` shown when opening Edit schedule: the earliest future nominal slot
    /// not already settled early or held pending (even if skipped or moved), or `None` for
    /// an ended schedule.
    pub fn next_nominal_date(&self, today: Date) -> Option<Date> {
        let floor = self.future_nominal_floor(today)?;
        self.first_unsettled_nominal_on_or_after(floor)
    }

    /// First `limit` effective, unskipped payment dates starting at `from` (for form preview:
    /// pass `today` on Create so today is included, or `tomorrow` on Edit).
    pub fn preview_dates(&self, from: Date, limit: usize) -> Vec<Date> {
        if !self.is_valid() || limit == 0 {
            return Vec::new();
        }
        let ex_nominals: HashSet<Date> = self.exceptions.iter().map(|e| e.nominal).collect();
        let mut dates: Vec<Date> = Vec::new();

        // Collect live unskipped exceptions with effective date >= from.
        for ex in &self.exceptions {
            let eff = ex.effective_date();
            if !ex.skipped && eff >= from && self.end_date.is_none_or(|e| eff <= e)
                && !self.is_consumed_early(ex.nominal) && !self.has_pending(ex.nominal)
            {
                dates.push(eff);
            }
        }

        // Walk regular slots starting at max(from, processed_through + 1).
        let floor = match self.processed_through {
            Some(pt) => pt.checked_add_days(1).map_or(from, |d| d.max(from)),
            None => from,
        };
        if self.end_date.is_none_or(|e| floor <= e)
            && let Some(mut i) = self.cadence.first_index_on_or_after(self.first_date, floor.max(self.first_date))
        {
            let mut regular_found = 0usize;
            let max_steps = limit + self.exceptions.len() + self.consumed_early.len() + self.pending_matches.len() + 4;
            for _ in 0..max_steps {
                let Some(d) = self.cadence.slot_at(self.first_date, i) else { break };
                if self.end_date.is_some_and(|e| d > e) {
                    break;
                }
                if !ex_nominals.contains(&d) && !self.is_consumed_early(d) && !self.has_pending(d) {
                    dates.push(d);
                    regular_found += 1;
                    if regular_found >= limit {
                        break;
                    }
                }
                match i.checked_add(1) {
                    Some(next) => i = next,
                    None => break,
                }
            }
        }
        dates.sort_unstable();
        dates.truncate(limit);
        dates
    }

    /// Returns whether `candidate_date` collides with any OTHER active or skipped slot in this
    /// schedule (reserving skipped dates too so Restore always works).
    pub fn has_date_collision(&self, today: Date, nominal: Date, candidate_date: Date) -> bool {
        // Check other exceptions by effective date.
        for ex in &self.exceptions {
            if ex.nominal != nominal && ex.effective_date() == candidate_date {
                return true;
            }
        }
        // Check if another untouched regular slot falls on candidate_date.
        if candidate_date != nominal
            && self.contains_nominal(candidate_date)
            && self.future_nominal_floor(today).is_some_and(|f| candidate_date >= f)
            && self.exception(candidate_date).is_none()
            && !self.is_consumed_early(candidate_date)
            && !self.has_pending(candidate_date)
        {
            return true;
        }
        false
    }

}

#[cfg(test)]
#[path = "schedules_tests.rs"]
mod tests;
