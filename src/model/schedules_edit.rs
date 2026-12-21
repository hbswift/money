//! Schedule editing, duplicate-pattern detection, upcoming occurrence queries, and
//! per-occurrence exception mutations.

use super::schedules::{
    Cadence, ExceptionUndo, IncomeSchedule, Occurrence, OrphanedException, ScheduleException,
    ScheduleInput, ScheduleStatus,
};
use super::{Data, Date, IncomeScheduleId, Money, payees};

impl IncomeSchedule {
    /// Computes which existing future exceptions would be removed if this schedule were updated
    /// to `input` (and whether the schedule phase changed).
    pub fn preview_edit(&self, today: Date, input: &ScheduleInput) -> (IncomeSchedule, Vec<OrphanedException>) {
        // Did the calendar phase change? Compare cadence and whether the edited next date
        // differs from the current nominal next date (so an unchanged clamped date does NOT
        // overwrite the original anchor!).
        let current_next = self.next_nominal_date(today);
        let phase_changed = input.cadence != self.cadence
            || match current_next {
                Some(n) => input.first_date != n && input.first_date != self.first_date,
                None => input.first_date != self.first_date,
            };
        self.preview_edit_with_phase(today, input, phase_changed)
    }

    /// Same as [`IncomeSchedule::preview_edit`] with an explicit `phase_changed` decision
    /// (used when re-computing an orphan confirmation across midnight without re-interpreting
    /// a clamped `Next date` as a new anchor).
    pub fn preview_edit_with_phase(
        &self,
        today: Date,
        input: &ScheduleInput,
        phase_changed: bool,
    ) -> (IncomeSchedule, Vec<OrphanedException>) {
        let mut updated = self.clone();
        updated.source = input.source.trim().to_owned();
        updated.amount = input.amount;
        updated.end_date = input.end_date;
        // Clear old exceptions while evaluating the new cadence/end so `updated.is_valid()`
        // reflects the new rule rather than stale exceptions about to be filtered below.
        updated.exceptions.clear();

        if phase_changed {
            updated.cadence = input.cadence;
            updated.first_date = input.first_date;
        }
        // Never back-fill a deliberately ended interval when extending or clearing `end_date`.
        let was_ended = self.end_date.is_some_and(|e| e < today) || self.status(today) == ScheduleStatus::Ended;
        if was_ended && updated.end_date.is_none_or(|e| e >= today) {
            updated.processed_through = Some(updated.processed_through.map_or(today, |pt| pt.max(today)));
        }

        let mut orphaned = Vec::new();
        let mut kept = Vec::new();
        let mut due_kept = Vec::new();
        let floor = self.future_nominal_floor(today);

        let retire_elapsed = |u: &mut IncomeSchedule, nominal: Date| {
            if nominal <= today
                && u.processed_through.is_none_or(|pt| nominal > pt)
                && !u.consumed_early.contains(&nominal)
            {
                u.consumed_early.push(nominal);
            }
        };

        for ex in &self.exceptions {
            let eff = ex.effective_date();
            // Keep due/elapsed exceptions (e.g. while due recording is deferred under lock_refused)
            // so the recorder honours their skip/amount when it next runs.
            if eff <= today {
                due_kept.push(ex.clone());
                continue;
            }
            let exceeds_end = updated.end_date.is_some_and(|e| eff > e);
            let past_nominal_move = floor.is_some_and(|f| ex.nominal < f);
            let still_in_series = if past_nominal_move {
                true
            } else {
                updated.contains_nominal(ex.nominal)
            };
            if exceeds_end || !still_in_series {
                // Find a nearby replacement nominal date in the same calendar month (for 107).
                let replacement_date = updated
                    .nominal_slots_in(ex.nominal.first_of_month(), ex.nominal.last_of_month())
                    .into_iter()
                    .find(|d| *d > today && *d != ex.nominal);
                retire_elapsed(&mut updated, ex.nominal);
                orphaned.push(OrphanedException {
                    nominal: ex.nominal,
                    effective: eff,
                    amount: ex.amount.unwrap_or(self.amount),
                    base_amount: self.amount,
                    note: ex.note.clone(),
                    skipped: ex.skipped,
                    replacement_date,
                });
            } else {
                kept.push(ex.clone());
            }
        }
        updated.exceptions = kept;

        // Also check if any kept exception now collides with an untouched regular slot in the
        // updated schedule or with another kept exception (looping to a fixed point so valid
        // crossing moves like Dec 4 -> Dec 18 & Dec 18 -> Dec 20 are preserved together).
        loop {
            let pending_kept = std::mem::take(&mut updated.exceptions);
            let active_nominals: std::collections::HashSet<Date> =
                pending_kept.iter().map(|k| k.nominal).collect();
            let mut final_kept: Vec<ScheduleException> = Vec::new();
            let mut dropped_any = false;
            for ex in pending_kept {
                let eff = ex.effective_date();
                let collides_regular = eff != ex.nominal
                    && updated.contains_nominal(eff)
                    && updated.future_nominal_floor(today).is_some_and(|f| eff >= f)
                    && !updated.is_consumed_early(eff)
                    && !updated.has_pending(eff)
                    && !active_nominals.contains(&eff);
                let collides_kept = final_kept.iter().any(|k| k.effective_date() == eff);
                if collides_regular || collides_kept {
                    retire_elapsed(&mut updated, ex.nominal);
                    orphaned.push(OrphanedException {
                        nominal: ex.nominal,
                        effective: eff,
                        amount: ex.amount.unwrap_or(self.amount),
                        base_amount: self.amount,
                        note: ex.note.clone(),
                        skipped: ex.skipped,
                        replacement_date: None,
                    });
                    dropped_any = true;
                } else {
                    final_kept.push(ex);
                }
            }
            updated.exceptions = final_kept;
            if !dropped_any {
                break;
            }
        }
        updated.exceptions.extend(due_kept);
        updated.normalize();
        (updated, orphaned)
    }

    /// Whether two schedules have the same source, amount and remaining future pattern
    /// (including phase and end date) from `today` onward.
    pub fn matches_future_pattern(&self, other: &ScheduleInput, today: Date) -> bool {
        if !self.is_valid() {
            return false;
        }
        if payees::key(&self.source) != payees::key(&other.source)
            || self.amount != other.amount
            || self.cadence != other.cadence
            || self.end_date != other.end_date
        {
            return false;
        }
        // Compare remaining unsettled nominal dates (skipping processed_through, consumed_early,
        // and pending_matches) so duplicates created on payday or after an early-moved payment
        // are caught cleanly.
        let a_start = self
            .processed_through
            .and_then(|pt| pt.checked_add_days(1))
            .map_or(today, |d| d.max(today));
        let Some(a_next) = self.first_unsettled_nominal_on_or_after(a_start) else {
            return false;
        };
        let probe = IncomeSchedule {
            id: IncomeScheduleId(0),
            source: other.source.clone(),
            amount: other.amount,
            cadence: other.cadence,
            first_date: other.first_date,
            end_date: other.end_date,
            processed_through: None,
            exceptions: Vec::new(),
            consumed_early: Vec::new(),
            pending_matches: Vec::new(),
        };
        let Some(b_next) = probe.first_nominal_on_or_after(today) else {
            return false;
        };
        let same_phase = a_next == b_next
            || (b_next == today && a_start > today && probe.first_nominal_on_or_after(a_start) == Some(a_next));
        if !same_phase {
            return false;
        }
        // For numeric monthly/quarterly/yearly, also verify anchor day matches (e.g. Jan 31 vs Jan 30).
        if matches!(self.cadence, Cadence::Monthly { last_day: false } | Cadence::Quarterly { last_day: false } | Cadence::Yearly { last_day: false })
            && self.first_date.day() != other.first_date.day()
        {
            return false;
        }
        true
    }
}

/// A moved-out reference in a month (when an occurrence whose nominal date was in this month
/// was moved to another month). Excluded from sums and counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedOutRef {
    pub schedule: IncomeScheduleId,
    pub source: String,
    pub nominal: Date,
    pub moved_to: Date,
    pub skipped: bool,
}

impl Data {
    pub fn income_schedule(&self, id: IncomeScheduleId) -> Option<&IncomeSchedule> {
        self.income_schedules.iter().find(|s| s.id == id)
    }

    pub fn income_schedule_mut(&mut self, id: IncomeScheduleId) -> Option<&mut IncomeSchedule> {
        self.income_schedules.iter_mut().find(|s| s.id == id)
    }

    /// Finds an existing schedule with the same source, amount and remaining future pattern.
    pub fn duplicate_schedule(&self, input: &ScheduleInput, today: Date, except: Option<IncomeScheduleId>) -> Option<IncomeScheduleId> {
        self.income_schedules
            .iter()
            .find(|s| Some(s.id) != except && s.matches_future_pattern(input, today))
            .map(|s| s.id)
    }

    /// Adds a new schedule (without running due processing; call `process_due_schedules` or
    /// `add_schedule_with_today` as appropriate).
    pub fn add_income_schedule(&mut self, input: ScheduleInput) -> IncomeScheduleId {
        let id = IncomeScheduleId(self.new_id());
        self.income_schedules.push(IncomeSchedule {
            id,
            source: input.source.trim().to_owned(),
            amount: input.amount,
            cadence: input.cadence,
            first_date: input.first_date,
            end_date: input.end_date,
            processed_through: None,
            exceptions: Vec::new(),
            consumed_early: Vec::new(),
            pending_matches: Vec::new(),
        });
        id
    }

    /// Applies an edited schedule computed via `IncomeSchedule::preview_edit`, preserving any
    /// newer `processed_through`, `consumed_early` and `pending_matches` recorded since the
    /// preview was built (e.g. across a midnight roll while a confirmation dialog was open).
    pub fn apply_schedule_edit(&mut self, mut updated: IncomeSchedule) -> bool {
        if self.duplicate_schedule_ids().contains(&updated.id) {
            return false;
        }
        let Some(slot) = self.income_schedule_mut(updated.id) else { return false };
        updated.processed_through = match (slot.processed_through, updated.processed_through) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        for d in &slot.consumed_early {
            if !updated.consumed_early.contains(d) {
                updated.consumed_early.push(*d);
            }
        }
        for pm in &slot.pending_matches {
            if !updated.pending_matches.iter().any(|x| x.nominal == pm.nominal) {
                updated.pending_matches.push(pm.clone());
            }
        }
        updated.exceptions.retain(|e| slot.exceptions.iter().any(|live| live.nominal == e.nominal));
        updated.normalize();
        *slot = updated;
        true
    }

    /// Deletes a schedule and all its future exceptions/pending matches. Past receipts stay.
    pub fn delete_income_schedule(&mut self, id: IncomeScheduleId) -> bool {
        if self.duplicate_schedule_ids().contains(&id) {
            return false;
        }
        let before = self.income_schedules.len();
        self.income_schedules.retain(|s| s.id != id);
        self.income_schedules.len() != before
    }

    /// All upcoming occurrences across all valid, unique-ID schedules in `[from, to]`, sorted by
    /// `(effective_date, normalized_source, schedule_id, nominal)`.
    pub fn upcoming_payments(&self, today: Date, from: Date, to: Date) -> Vec<Occurrence> {
        let dup_ids = self.duplicate_schedule_ids();
        let mut out = Vec::new();
        for sc in &self.income_schedules {
            if dup_ids.contains(&sc.id) {
                continue;
            }
            out.extend(sc.upcoming_in(today, from, to));
        }
        out.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| payees::key(&a.source).cmp(&payees::key(&b.source)))
                .then(a.schedule.cmp(&b.schedule))
                .then(a.nominal.cmp(&b.nominal))
        });
        out
    }

    /// Occurrences whose nominal date fell in `[month_start, month_end]` but were moved to an
    /// effective date outside that month (for the `Moved to {date}` reference row).
    pub fn moved_out_of(&self, today: Date, month_start: Date, month_end: Date) -> Vec<MovedOutRef> {
        let dup_ids = self.duplicate_schedule_ids();
        let mut out = Vec::new();
        for sc in &self.income_schedules {
            if !sc.is_valid() || dup_ids.contains(&sc.id) {
                continue;
            }
            for ex in &sc.exceptions {
                let eff = ex.effective_date();
                if ex.nominal >= month_start
                    && ex.nominal <= month_end
                    && eff > today
                    && (eff < month_start || eff > month_end)
                    && sc.end_date.is_none_or(|e| eff <= e)
                    && !sc.is_consumed_early(ex.nominal)
                    && !sc.has_pending(ex.nominal)
                {
                    out.push(MovedOutRef {
                        schedule: sc.id,
                        source: sc.source.clone(),
                        nominal: ex.nominal,
                        moved_to: eff,
                        skipped: ex.skipped,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.nominal.cmp(&b.nominal).then(a.schedule.cmp(&b.schedule)));
        out
    }

    /// Sets or updates a one-off exception on `(schedule, nominal)`. Returns the previous
    /// exception (for session Undo).
    pub fn set_occurrence_exception(
        &mut self,
        id: IncomeScheduleId,
        nominal: Date,
        date: Option<Date>,
        amount: Option<Money>,
        note: String,
        skipped: bool,
    ) -> Option<Option<ScheduleException>> {
        let sc = self.income_schedule_mut(id)?;
        let prev = sc.exception(nominal).cloned();
        let ex = ScheduleException {
            nominal,
            date: date.filter(|d| *d != nominal),
            amount: amount.filter(|a| *a != sc.amount),
            note: note.trim().to_owned(),
            skipped,
        };
        sc.exceptions.retain(|e| e.nominal != nominal);
        if !ex.is_empty() {
            sc.exceptions.push(ex);
            sc.normalize();
        }
        Some(prev)
    }

    /// Restores a previous exception state (session Undo). Refuses if the slot has already
    /// elapsed (`effective <= today`).
    pub fn undo_occurrence_exception(&mut self, undo: &ExceptionUndo, today: Date) -> bool {
        let Some(sc) = self.income_schedule_mut(undo.schedule) else { return false };
        if sc.is_consumed_early(undo.nominal) || sc.has_pending(undo.nominal) {
            return false;
        }
        // Check that both current and restored effective dates are still strictly future.
        let current_eff = sc.exception(undo.nominal).map_or(undo.nominal, ScheduleException::effective_date);
        let prev_eff = undo.previous.as_ref().map_or(undo.nominal, ScheduleException::effective_date);
        if current_eff <= today || prev_eff <= today {
            return false;
        }
        sc.exceptions.retain(|e| e.nominal != undo.nominal);
        if let Some(prev) = &undo.previous
            && !prev.is_empty()
        {
            sc.exceptions.push(prev.clone());
            sc.normalize();
        }
        true
    }

    /// Toggles skip on a single future occurrence, preserving underlying overrides.
    pub fn set_occurrence_skipped(&mut self, id: IncomeScheduleId, nominal: Date, skipped: bool) -> Option<Option<ScheduleException>> {
        let sc = self.income_schedule(id)?;
        let existing = sc.exception(nominal).cloned();
        let (date, amount, note) = match existing {
            Some(e) => (e.date, e.amount, e.note),
            None => (None, None, String::new()),
        };
        self.set_occurrence_exception(id, nominal, date, amount, note, skipped)
    }

    /// Next unskipped payment date for a schedule, used in Delete receipt confirmation (94).
    pub fn next_payment_for_schedule(&self, id: IncomeScheduleId, today: Date) -> Option<Date> {
        let sc = self.income_schedule(id)?;
        match sc.status(today) {
            ScheduleStatus::Next(d) => Some(d),
            _ => None,
        }
    }
}
