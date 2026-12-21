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
        updated.pay_link = input.pay_link;
        // Clear old exceptions while evaluating the new cadence/end so `updated.is_valid()`
        // reflects the new rule rather than stale exceptions about to be filtered below.
        updated.exceptions.clear();

        if phase_changed {
            updated.cadence = input.cadence;
            updated.first_date = input.first_date;
        }
        // Never back-fill a deliberately ended interval when extending or clearing `end_date`.
        // Note: a schedule ending *today* still has today's due payment if deferred, so only
        // advance `processed_through` when `self` ended strictly before today or when
        // extending/clearing an ended schedule that has no unsettled due payment.
        let ended_before_today = self.end_date.is_some_and(|e| e < today);
        let extended_past_end = match (self.end_date, updated.end_date) {
            (Some(old), Some(new)) => new > old,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if (ended_before_today && updated.end_date.is_none_or(|e| e >= today))
            || (extended_past_end
                && self.status(today) == ScheduleStatus::Ended
                && !self.has_unskipped_due_payment(today))
        {
            updated.processed_through = Some(updated.processed_through.map_or(today, |pt| pt.max(today)));
        }

        // Repair any malformed pending matches (non-positive amount, empty source, or duplicates).
        updated.pending_matches.retain(|m| m.amount.is_positive() && !m.source.trim().is_empty());

        let mut orphaned = Vec::new();
        // Tagged `(exception, is_due)` so both future and deferred-due exceptions participate in
        // the same fixed-point collision check and `updated.is_valid()` is guaranteed on exit.
        let mut candidates: Vec<(ScheduleException, bool)> = Vec::new();
        let floor = self.future_nominal_floor(today);
        let source_valid = self.is_valid();

        // Detect conflicting duplicate nominal exceptions in a corrupted loaded schedule so
        // repair drops both conflicting entries rather than silently keeping one over a skip.
        let mut dup_nominals = std::collections::HashSet::new();
        if !source_valid {
            let mut seen_nom = std::collections::HashSet::new();
            for ex in &self.exceptions {
                if !seen_nom.insert(ex.nominal) {
                    dup_nominals.insert(ex.nominal);
                }
            }
        }

        let retire_elapsed = |u: &mut IncomeSchedule, nominal: Date, eff: Date| {
            if (nominal <= today || eff <= today)
                && u.processed_through.is_none_or(|pt| nominal > pt)
                && !u.consumed_early.contains(&nominal)
            {
                u.consumed_early.push(nominal);
            }
        };

        for ex in &self.exceptions {
            let eff = ex.effective_date();
            if dup_nominals.contains(&ex.nominal) {
                // Retire ambiguous elapsed conflicting slots so repair never manufactures
                // full regular income for a date that had a conflicting skip/override.
                retire_elapsed(&mut updated, ex.nominal, eff);
                continue;
            }
            let bad_amount = ex.amount.is_some_and(|a| !a.is_positive());
            let exceeds_end = updated.end_date.is_some_and(|e| eff > e);
            // Keep independently valid due/elapsed exceptions on `updated` (even when
            // repairing another broken field like amount == 0). If dropped, retire the
            // elapsed slot when valid or skipped so skipped/elapsed payments never resurrect,
            // while dropping a malformed non-skip override lets the base slot record cleanly.
            if eff <= today {
                let valid_on_updated = !bad_amount
                    && !exceeds_end
                    && if ex.nominal >= updated.first_date {
                        updated.contains_cadence_slot(ex.nominal)
                    } else {
                        eff > ex.nominal
                    };
                if valid_on_updated {
                    candidates.push((ex.clone(), true));
                } else if source_valid
                    || ex.skipped
                    || (!bad_amount && ex.nominal <= today && updated.contains_cadence_slot(ex.nominal))
                {
                    retire_elapsed(&mut updated, ex.nominal, eff);
                }
                continue;
            }
            let still_in_series = if ex.nominal >= updated.first_date {
                updated.contains_cadence_slot(ex.nominal)
            } else {
                eff > ex.nominal && floor.is_some_and(|f| ex.nominal < f)
            };
            if bad_amount || exceeds_end || !still_in_series {
                if source_valid && !bad_amount {
                    retire_elapsed(&mut updated, ex.nominal, eff);
                    orphaned.push(OrphanedException {
                        nominal: ex.nominal,
                        effective: eff,
                        amount: ex.amount.unwrap_or(self.amount),
                        base_amount: self.amount,
                        note: ex.note.clone(),
                        skipped: ex.skipped,
                        replacement: None,
                    });
                } else if (ex.skipped || !bad_amount)
                    && ex.nominal <= today
                    && updated.contains_cadence_slot(ex.nominal)
                {
                    retire_elapsed(&mut updated, ex.nominal, eff);
                }
            } else {
                candidates.push((ex.clone(), false));
            }
        }

        // Check if any kept exception collides with an untouched regular slot in the updated
        // schedule or with another kept exception (looping to a fixed point so valid crossing
        // moves like Dec 4 -> Dec 18 & Dec 18 -> Dec 20 are preserved together, and `due` and
        // `future` exceptions stay mutually consistent).
        loop {
            let pending = std::mem::take(&mut candidates);
            let active_nominals: std::collections::HashSet<Date> =
                pending.iter().map(|(k, _)| k.nominal).collect();
            let mut kept: Vec<(ScheduleException, bool)> = Vec::new();
            let mut dropped_any = false;
            for (ex, is_due) in pending {
                let eff = ex.effective_date();
                let collides_regular = eff != ex.nominal
                    && updated.contains_cadence_slot(eff)
                    && updated.processed_through.is_none_or(|pt| eff > pt)
                    && !updated.is_consumed_early(eff)
                    && !updated.has_pending(eff)
                    && !active_nominals.contains(&eff);
                let collides_kept = kept.iter().any(|(k, _)| k.effective_date() == eff);
                if collides_regular || collides_kept {
                    if source_valid
                        || ex.skipped
                        || (ex.nominal <= today && updated.contains_cadence_slot(ex.nominal))
                    {
                        retire_elapsed(&mut updated, ex.nominal, eff);
                        if source_valid && !is_due {
                            orphaned.push(OrphanedException {
                                nominal: ex.nominal,
                                effective: eff,
                                amount: ex.amount.unwrap_or(self.amount),
                                base_amount: self.amount,
                                note: ex.note.clone(),
                                skipped: ex.skipped,
                                replacement: None,
                            });
                        }
                    }
                    dropped_any = true;
                } else {
                    kept.push((ex, is_due));
                }
            }
            candidates = kept;
            if !dropped_any {
                break;
            }
        }
        updated.exceptions = candidates.into_iter().map(|(ex, _)| ex).collect();
        updated.normalize();
        // Populate `replacement` from the finalized effective schedule:
        // 1. If a moved skip was dropped while its original `nominal` slot returns as an active
        //    regular payment in `updated`, always disclose that returning payment (even when
        //    `end_date` was shortened without `phase_changed`).
        // 2. Otherwise, when `phase_changed` is true, find the replacement unskipped occurrence
        //    in the same calendar month using its real effective `occ.amount` (window 107).
        for o in &mut orphaned {
            if !o.skipped {
                continue;
            }
            if let Some(occ) = updated
                .upcoming_in(today, o.nominal, o.nominal)
                .into_iter()
                .find(|occ| !occ.skipped && occ.nominal == o.nominal)
            {
                o.replacement = Some((occ.date, occ.amount));
            } else if o.effective != o.nominal
                && let Some(occ) = updated
                    .upcoming_in(today, o.effective, o.effective)
                    .into_iter()
                    .find(|occ| !occ.skipped && occ.date == o.effective)
            {
                o.replacement = Some((occ.date, occ.amount));
            } else if phase_changed {
                let month_start = o.nominal.first_of_month();
                let month_end = o.nominal.last_of_month();
                o.replacement = updated
                    .upcoming_in(today, month_start, month_end)
                    .into_iter()
                    .find(|occ| !occ.skipped && occ.date > today && occ.date != o.nominal)
                    .map(|occ| (occ.date, occ.amount));
            }
        }
        (updated, orphaned)
    }

    /// Whether two schedules have the same source, amount and remaining future pattern
    /// (including phase and end date) from `today` onward.
    pub fn shares_future_pattern(&self, other: &IncomeSchedule, today: Date) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return false;
        }
        if payees::key(&self.source) != payees::key(&other.source)
            || self.amount != other.amount
            || self.end_date != other.end_date
            || !equivalent_cadence(self.cadence, self.first_date, other.cadence, other.first_date)
        {
            return false;
        }
        let a_start = self
            .processed_through
            .and_then(|pt| pt.checked_add_days(1))
            .map_or(today, |d| d.max(today));
        let b_start = other
            .processed_through
            .and_then(|pt| pt.checked_add_days(1))
            .map_or(today, |d| d.max(today));
        let (Some(a_next), Some(b_next)) = (
            self.first_unsettled_nominal_on_or_after(a_start),
            other.first_unsettled_nominal_on_or_after(b_start),
        ) else {
            return false;
        };
        if a_next == b_next {
            return true;
        }
        // When one schedule starts earlier than the other's next unsettled date, they are
        // duplicates only if they align at `later_next` AND every earlier slot before
        // `later_next` is already settled on `later` (via `processed_through`, `consumed_early`,
        // or `pending_matches`). Distinct future start dates (e.g. Dec 1 vs Jun 1) stay distinct.
        let (earlier, earlier_next, later, later_next) = if a_next < b_next {
            (self, a_next, other, b_next)
        } else {
            (other, b_next, self, a_next)
        };
        if earlier.first_nominal_on_or_after(later_next) != Some(later_next) {
            return false;
        }
        let Some(mut idx) = earlier.cadence.first_index_on_or_after(earlier.first_date, earlier_next) else {
            return false;
        };
        while let Some(d) = earlier.cadence.slot_at(earlier.first_date, idx) {
            if d >= later_next {
                return true;
            }
            let settled_on_later = later.contains_cadence_slot(d)
                && (later.processed_through.is_some_and(|pt| d <= pt)
                    || later.is_consumed_early(d)
                    || later.has_pending(d));
            if !settled_on_later {
                return false;
            }
            match idx.checked_add(1) {
                Some(next) => idx = next,
                None => return false,
            }
        }
        false
    }

    /// Convenience wrapper comparing this schedule against a raw [`ScheduleInput`].
    pub fn matches_future_pattern(&self, other: &ScheduleInput, today: Date) -> bool {
        let probe = IncomeSchedule {
            id: IncomeScheduleId(0),
            source: other.source.trim().to_owned(),
            amount: other.amount,
            cadence: other.cadence,
            first_date: other.first_date,
            end_date: other.end_date,
            processed_through: None,
            exceptions: Vec::new(),
            consumed_early: Vec::new(),
            pending_matches: Vec::new(),
            pay_link: None,
        };
        self.shares_future_pattern(&probe, today)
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

    /// Finds an existing valid, unique-ID schedule sharing the same future pattern as `candidate`.
    pub fn duplicate_schedule_for(
        &self,
        candidate: &IncomeSchedule,
        today: Date,
        except: Option<IncomeScheduleId>,
    ) -> Option<IncomeScheduleId> {
        let dup_ids = self.duplicate_schedule_ids();
        self.income_schedules
            .iter()
            .find(|s| Some(s.id) != except && !dup_ids.contains(&s.id) && s.shares_future_pattern(candidate, today))
            .map(|s| s.id)
    }

    /// Finds an existing schedule with the same source, amount and remaining future pattern.
    pub fn duplicate_schedule(&self, input: &ScheduleInput, today: Date, except: Option<IncomeScheduleId>) -> Option<IncomeScheduleId> {
        let candidate = match except.and_then(|id| self.income_schedule(id)) {
            Some(ex) => ex.preview_edit(today, input).0,
            None => IncomeSchedule {
                id: IncomeScheduleId(0),
                source: input.source.trim().to_owned(),
                amount: input.amount,
                cadence: input.cadence,
                first_date: input.first_date,
                end_date: input.end_date,
                processed_through: None,
                exceptions: Vec::new(),
                consumed_early: Vec::new(),
                pending_matches: Vec::new(),
                pay_link: None,
            },
        };
        self.duplicate_schedule_for(&candidate, today, except)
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
            pay_link: input.pay_link,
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
            if pm.amount.is_positive()
                && !pm.source.trim().is_empty()
                && !updated.pending_matches.iter().any(|x| x.nominal == pm.nominal)
            {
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
            amount,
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

    /// Toggles skip on a single future occurrence, preserving underlying overrides verbatim.
    pub fn set_occurrence_skipped(&mut self, id: IncomeScheduleId, nominal: Date, skipped: bool) -> Option<Option<ScheduleException>> {
        let sc = self.income_schedule_mut(id)?;
        let prev = sc.exception(nominal).cloned();
        let mut ex = prev.clone().unwrap_or(ScheduleException {
            nominal,
            date: None,
            amount: None,
            note: String::new(),
            skipped: false,
        });
        ex.skipped = skipped;
        sc.exceptions.retain(|e| e.nominal != nominal);
        if !ex.is_empty() {
            sc.exceptions.push(ex);
            sc.normalize();
        }
        Some(prev)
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

/// Whether two cadences with their anchor dates produce the exact same day-of-month rule
/// (including `Monthly { last_day: true }` vs numeric `31st`, `TwiceAMonth` `Day(31)` vs
/// `LastDay`, and `Yearly` Feb 29 vs `LastDay`, which hit identical dates indefinitely).
fn equivalent_cadence(a_cad: Cadence, a_first: Date, b_cad: Cadence, b_first: Date) -> bool {
    use super::schedules::SecondDay;
    match (a_cad, b_cad) {
        (Cadence::Monthly { last_day: false }, Cadence::Monthly { last_day: false })
        | (Cadence::Quarterly { last_day: false }, Cadence::Quarterly { last_day: false })
        | (Cadence::Yearly { last_day: false }, Cadence::Yearly { last_day: false }) => {
            a_first.day() == b_first.day()
        }
        (Cadence::Monthly { last_day: true }, Cadence::Monthly { last_day: false })
        | (Cadence::Quarterly { last_day: true }, Cadence::Quarterly { last_day: false }) => {
            b_first.day() == 31
        }
        (Cadence::Monthly { last_day: false }, Cadence::Monthly { last_day: true })
        | (Cadence::Quarterly { last_day: false }, Cadence::Quarterly { last_day: true }) => {
            a_first.day() == 31
        }
        (Cadence::Yearly { last_day: true }, Cadence::Yearly { last_day: false }) => {
            a_first.month() == b_first.month()
                && ((b_first.month() != 2 && b_first.is_last_of_month())
                    || (b_first.month() == 2 && b_first.day() == 29))
        }
        (Cadence::Yearly { last_day: false }, Cadence::Yearly { last_day: true }) => {
            a_first.month() == b_first.month()
                && ((a_first.month() != 2 && a_first.is_last_of_month())
                    || (a_first.month() == 2 && a_first.day() == 29))
        }
        (
            Cadence::TwiceAMonth { first: f1, second: s1 },
            Cadence::TwiceAMonth { first: f2, second: s2 },
        ) => {
            f1 == f2
                && (s1 == s2
                    || matches!(
                        (s1, s2),
                        (SecondDay::Day(31), SecondDay::LastDay)
                            | (SecondDay::LastDay, SecondDay::Day(31))
                    ))
        }
        _ => a_cad == b_cad,
    }
}
