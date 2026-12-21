//! Deterministic due-payment processing for recurring income schedules.
//!
//! Rules:
//! - Runs only for an open, writable, unlocked book on a real foreground trigger (open,
//!   unlock, create starting today, calendar day roll, returning to the app). Never runs on
//!   a read-only or newer-Money book, never in a headless scene render.
//! - Enumerates regular nominal slots strictly after `processed_through` (or from `first_date`
//!   if none) through `today`, excluding slots held by `exceptions`, `consumed_early`, or
//!   `pending_matches`. Separately evaluates all live `exceptions` with `effective_date <= today`.
//! - Processes in deterministic order: `(effective_date, schedule_id, nominal)`.
//! - Idempotency: skips any slot whose `(schedule_id, nominal)` already exists as a receipt's
//!   `scheduled_origin`. Advances `processed_through` monotonically and marks early-moved slots
//!   in `consumed_early` so deleting a receipt or rolling the clock back never recreates it.
//! - Collisions: if another receipt already exists on `effective_date` with the same normalized
//!   nonempty source (`payees::key`), holds the slot in `pending_matches` instead of silently
//!   merging or duplicating.
//! - Zero empty writes: if no receipts were added, no skips consumed, and no pending matches
//!   created, returns `changed = false` and leaves the book untouched.

use std::collections::HashSet;

use super::income::ReceiptInput;
use super::schedules::{PendingMatch, ScheduledOrigin};
use super::{Data, Date, IncomeScheduleId, Money, ReceiptId, payees};

/// One due candidate ready to be settled.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DueCandidate {
    schedule: IncomeScheduleId,
    nominal: Date,
    effective: Date,
    source: String,
    amount: Money,
    note: String,
    skipped: bool,
    from_exception: bool,
}

/// Result of running [`Data::process_due_schedules`] on `today`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DueOutcome {
    /// New receipt ids created in this pass, in chronological order.
    pub recorded: Vec<ReceiptId>,
    /// Number of newly held collision slots added to `pending_matches`.
    pub new_pending: usize,
    /// Number of due skips consumed without a receipt.
    pub skips_consumed: usize,
    /// Schedules whose loaded terms are malformed and were skipped safely.
    pub invalid_schedules: Vec<(IncomeScheduleId, String)>,
    /// Whether the document actually changed and should be saved.
    pub changed: bool,
}

/// How the user resolves a held [`PendingMatch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingResolution {
    /// Keep the existing entry in Income and consume this scheduled slot.
    KeepOne,
    /// Record this scheduled payment as well (adds a marked receipt).
    RecordBoth,
    /// Explicitly skip this held slot (no receipt recorded).
    SkipOnce,
}

impl Data {
    /// Returns any schedule IDs that appear more than once in a loaded file.
    pub fn duplicate_schedule_ids(&self) -> HashSet<IncomeScheduleId> {
        let mut seen = HashSet::new();
        let mut dup = HashSet::new();
        for sc in &self.income_schedules {
            if !seen.insert(sc.id) {
                dup.insert(sc.id);
            }
        }
        dup
    }

    /// Counts how many overdue unskipped occurrences would be due on `today` without modifying
    /// the book (used in a read-only newer-Money book's guard banner, window 116).
    pub fn overdue_schedule_count(&self, today: Date) -> usize {
        let dup_ids = self.duplicate_schedule_ids();
        let origins: HashSet<ScheduledOrigin> =
            self.receipts.iter().filter_map(|r| r.scheduled_origin).collect();
        let mut count = 0usize;
        for sc in &self.income_schedules {
            if !sc.is_valid() || dup_ids.contains(&sc.id) {
                continue;
            }
            let ex_nominals: HashSet<Date> = sc.exceptions.iter().map(|e| e.nominal).collect();
            let start = match sc.processed_through {
                Some(pt) => match pt.checked_add_days(1) {
                    Some(d) => d.max(sc.first_date),
                    None => continue,
                },
                None => sc.first_date,
            };
            if start <= today {
                for nominal in sc.nominal_slots_in(start, today) {
                    if ex_nominals.contains(&nominal)
                        || sc.is_consumed_early(nominal)
                        || sc.has_pending(nominal)
                        || origins.contains(&ScheduledOrigin { schedule: sc.id, nominal })
                    {
                        continue;
                    }
                    count += 1;
                }
            }
            for ex in &sc.exceptions {
                let eff = ex.effective_date();
                if eff <= today
                    && !ex.skipped
                    && !sc.is_consumed_early(ex.nominal)
                    && !sc.has_pending(ex.nominal)
                    && sc.end_date.is_none_or(|e| eff <= e)
                    && !origins.contains(&ScheduledOrigin { schedule: sc.id, nominal: ex.nominal })
                {
                    count += 1;
                }
            }
        }
        count
    }

    /// Fast read-only check for whether running [`Data::process_due_schedules`] on `today`
    /// would mutate the book (so callers avoid dirtying an unchanged book).
    pub fn has_due_schedule_work(&self, today: Date) -> bool {
        let dup_ids = self.duplicate_schedule_ids();
        for sc in &self.income_schedules {
            if !sc.is_valid() || dup_ids.contains(&sc.id) {
                continue;
            }
            let ex_nominals: HashSet<Date> = sc.exceptions.iter().map(|e| e.nominal).collect();
            let reg_start = match sc.processed_through {
                Some(pt) => pt.checked_add_days(1).map(|d| d.max(sc.first_date)),
                None => Some(sc.first_date),
            };
            if let Some(start) = reg_start
                && start <= today
            {
                for nominal in sc.nominal_slots_in(start, today) {
                    if !ex_nominals.contains(&nominal) && !sc.is_consumed_early(nominal) && !sc.has_pending(nominal) {
                        return true;
                    }
                }
            }
            for ex in &sc.exceptions {
                let eff = ex.effective_date();
                if eff <= today
                    && !sc.is_consumed_early(ex.nominal)
                    && !sc.has_pending(ex.nominal)
                    && sc.end_date.is_none_or(|e| eff <= e)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Processes all due scheduled occurrences through `today` atomically on `&mut self`.
    pub fn process_due_schedules(&mut self, today: Date) -> DueOutcome {
        let mut outcome = DueOutcome::default();
        let dup_ids = self.duplicate_schedule_ids();
        let mut existing_origins: HashSet<ScheduledOrigin> =
            self.receipts.iter().filter_map(|r| r.scheduled_origin).collect();

        let mut candidates: Vec<DueCandidate> = Vec::new();
        for sc in &self.income_schedules {
            if !sc.is_valid() || dup_ids.contains(&sc.id) {
                outcome.invalid_schedules.push((sc.id, sc.source.clone()));
                continue;
            }
            let ex_nominals: HashSet<Date> = sc.exceptions.iter().map(|e| e.nominal).collect();

            // 1. Regular nominal slots in (processed_through, today] not held by exceptions,
            //    consumed_early, or pending_matches.
            let reg_start = match sc.processed_through {
                Some(pt) => pt.checked_add_days(1).map(|d| d.max(sc.first_date)),
                None => Some(sc.first_date),
            };
            if let Some(start) = reg_start
                && start <= today
            {
                for nominal in sc.nominal_slots_in(start, today) {
                    if ex_nominals.contains(&nominal) || sc.is_consumed_early(nominal) || sc.has_pending(nominal) {
                        continue;
                    }
                    candidates.push(DueCandidate {
                        schedule: sc.id,
                        nominal,
                        effective: nominal,
                        source: sc.source.clone(),
                        amount: sc.amount,
                        note: String::new(),
                        skipped: false,
                        from_exception: false,
                    });
                }
            }

            // 2. All live exceptions whose effective date <= today (including past-nominal
            //    moves whose effective date just arrived, and early-moved slots).
            for ex in &sc.exceptions {
                let eff = ex.effective_date();
                if eff > today || sc.is_consumed_early(ex.nominal) || sc.has_pending(ex.nominal) {
                    continue;
                }
                if sc.end_date.is_some_and(|e| eff > e) {
                    continue;
                }
                candidates.push(DueCandidate {
                    schedule: sc.id,
                    nominal: ex.nominal,
                    effective: eff,
                    source: sc.source.clone(),
                    amount: ex.amount.unwrap_or(sc.amount),
                    note: ex.note.clone(),
                    skipped: ex.skipped,
                    from_exception: true,
                });
            }
        }

        if candidates.is_empty() {
            return outcome;
        }

        // Deterministic ordering: effective date ascending, schedule id, nominal date.
        candidates.sort_by(|a, b| {
            a.effective
                .cmp(&b.effective)
                .then(a.schedule.cmp(&b.schedule))
                .then(a.nominal.cmp(&b.nominal))
        });

        let mut max_settled_nominal: std::collections::HashMap<IncomeScheduleId, Date> = std::collections::HashMap::new();
        let mut touched: HashSet<IncomeScheduleId> = HashSet::new();

        for c in candidates {
            let origin = ScheduledOrigin { schedule: c.schedule, nominal: c.nominal };
            let already_recorded = existing_origins.contains(&origin);

            if !already_recorded {
                if c.skipped {
                    outcome.skips_consumed += 1;
                    outcome.changed = true;
                } else if self.has_same_day_source_receipt(c.effective, &c.source) {
                    if let Some(sc) = self.income_schedule_mut(c.schedule) {
                        sc.pending_matches.push(PendingMatch {
                            nominal: c.nominal,
                            date: c.effective,
                            source: c.source.clone(),
                            amount: c.amount,
                            note: c.note.clone(),
                        });
                    }
                    outcome.new_pending += 1;
                    outcome.changed = true;
                } else {
                    let id = self.add_scheduled_receipt(
                        ReceiptInput {
                            date: c.effective,
                            amount: c.amount,
                            source: c.source.clone(),
                            note: c.note.clone(),
                        },
                        origin,
                    );
                    existing_origins.insert(origin);
                    outcome.recorded.push(id);
                    outcome.changed = true;
                }
            }

            // Settle this slot on the schedule so it can never fire again.
            if let Some(sc) = self.income_schedule_mut(c.schedule) {
                touched.insert(c.schedule);
                if c.from_exception {
                    let before = sc.exceptions.len();
                    sc.exceptions.retain(|e| e.nominal != c.nominal);
                    if sc.exceptions.len() != before {
                        outcome.changed = true;
                    }
                }
                if c.nominal > today {
                    // Moved earlier than its nominal date: remember in consumed_early until
                    // processed_through passes `c.nominal`.
                    if !sc.is_consumed_early(c.nominal) {
                        sc.consumed_early.push(c.nominal);
                        outcome.changed = true;
                    }
                } else {
                    let entry = max_settled_nominal.entry(c.schedule).or_insert(c.nominal);
                    if c.nominal > *entry {
                        *entry = c.nominal;
                    }
                }
            }
        }

        // Advance `processed_through` monotonically across settled nominal dates <= today,
        // pruning any `consumed_early` entries now covered by `processed_through`.
        for (id, max_nom) in max_settled_nominal {
            if let Some(sc) = self.income_schedule_mut(id) {
                let next_pt = sc.processed_through.map_or(max_nom, |pt| pt.max(max_nom));
                if sc.processed_through != Some(next_pt) {
                    sc.processed_through = Some(next_pt);
                    outcome.changed = true;
                }
            }
        }
        // Normalize ONLY the valid, unique-ID schedules actually settled in this pass so
        // corrupted loaded schedules keep their conflicts intact and stay suspended.
        for id in touched {
            if let Some(sc) = self.income_schedule_mut(id) {
                sc.normalize();
            }
        }

        outcome
    }

    fn has_same_day_source_receipt(&self, date: Date, source: &str) -> bool {
        let key = payees::key(source);
        if key.is_empty() {
            return false;
        }
        self.receipts.iter().any(|r| r.date == date && payees::key(&r.source) == key)
    }

    /// Creates a new schedule starting on `input.first_date`, handling the case where
    /// `input.first_date == today`:
    /// - If `keep_existing_today` is true (`Keep one` on window 96), consumes today's slot
    ///   without adding a receipt.
    /// - If `record_both_today` is true (`Record both` on window 96), creates today's marked
    ///   receipt even though a matching entry already exists.
    /// - Otherwise, if `input.first_date == today`, runs normal due processing for this rule.
    pub fn create_income_schedule(
        &mut self,
        input: super::schedules::ScheduleInput,
        today: Date,
        keep_existing_today: bool,
        record_both_today: bool,
    ) -> (IncomeScheduleId, DueOutcome) {
        let id = self.add_income_schedule(input.clone());
        if input.first_date > today {
            return (id, DueOutcome::default());
        }
        if keep_existing_today {
            if let Some(sc) = self.income_schedule_mut(id) {
                sc.processed_through = Some(today);
            }
            return (id, DueOutcome::default());
        }
        if record_both_today {
            let origin = ScheduledOrigin { schedule: id, nominal: input.first_date };
            let rid = self.add_scheduled_receipt(
                ReceiptInput {
                    date: input.first_date,
                    amount: input.amount,
                    source: input.source.trim().to_owned(),
                    note: String::new(),
                },
                origin,
            );
            if let Some(sc) = self.income_schedule_mut(id) {
                sc.processed_through = Some(today);
            }
            let outcome = DueOutcome { recorded: vec![rid], changed: true, ..Default::default() };
            return (id, outcome);
        }
        // Settle ONLY this newly created schedule's today slot so unrelated deferred schedules
        // never bypass foreground safety checks (e.g. under `lock_refused`).
        let mut outcome = DueOutcome::default();
        if self.has_same_day_source_receipt(input.first_date, &input.source) {
            if let Some(sc) = self.income_schedule_mut(id) {
                sc.pending_matches.push(PendingMatch {
                    nominal: input.first_date,
                    date: input.first_date,
                    amount: input.amount,
                    source: input.source.trim().to_owned(),
                    note: String::new(),
                });
                sc.processed_through = Some(today);
                sc.normalize();
            }
            outcome.new_pending = 1;
            outcome.changed = true;
        } else {
            let origin = ScheduledOrigin { schedule: id, nominal: input.first_date };
            let rid = self.add_scheduled_receipt(
                ReceiptInput {
                    date: input.first_date,
                    amount: input.amount,
                    source: input.source.trim().to_owned(),
                    note: String::new(),
                },
                origin,
            );
            if let Some(sc) = self.income_schedule_mut(id) {
                sc.processed_through = Some(today);
            }
            outcome.recorded.push(rid);
            outcome.changed = true;
        }
        (id, outcome)
    }

    /// All valid pending duplicate matches across valid, unique-ID schedules, in chronological order.
    pub fn all_pending_matches(&self) -> Vec<(IncomeScheduleId, PendingMatch)> {
        let dup_ids = self.duplicate_schedule_ids();
        let mut out = Vec::new();
        for sc in &self.income_schedules {
            if !sc.is_valid() || dup_ids.contains(&sc.id) {
                continue;
            }
            for m in &sc.pending_matches {
                if m.amount.is_positive() && !m.source.trim().is_empty() {
                    out.push((sc.id, m.clone()));
                }
            }
        }
        out.sort_by(|a, b| a.1.date.cmp(&b.1.date).then(a.0.cmp(&b.0)).then(a.1.nominal.cmp(&b.1.nominal)));
        out
    }

    /// Resolves one held [`PendingMatch`] (chronologically). Returns `None` if not found,
    /// if the schedule is invalid or its ID is duplicated, or if `RecordBoth` is refused
    /// because the frozen terms are invalid or `item.date > today` (after a clock rollback).
    pub fn resolve_pending_match(
        &mut self,
        schedule: IncomeScheduleId,
        nominal: Date,
        resolution: PendingResolution,
        today: Date,
    ) -> Option<Option<ReceiptId>> {
        if self.duplicate_schedule_ids().contains(&schedule) {
            return None;
        }
        let sc = self.income_schedule_mut(schedule)?;
        if !sc.is_valid() {
            return None;
        }
        let idx = sc.pending_matches.iter().position(|m| m.nominal == nominal)?;
        let cand = &sc.pending_matches[idx];
        if resolution == PendingResolution::RecordBoth
            && (cand.date > today || !cand.amount.is_positive() || cand.source.trim().is_empty())
        {
            return None;
        }
        let item = sc.pending_matches.remove(idx);
        let rid = match resolution {
            PendingResolution::KeepOne | PendingResolution::SkipOnce => None,
            PendingResolution::RecordBoth => {
                let origin = ScheduledOrigin { schedule, nominal: item.nominal };
                if self.receipts.iter().any(|r| r.scheduled_origin == Some(origin)) {
                    None
                } else {
                    Some(self.add_scheduled_receipt(
                        ReceiptInput {
                            date: item.date,
                            amount: item.amount,
                            source: item.source,
                            note: item.note,
                        },
                        origin,
                    ))
                }
            }
        };
        Some(rid)
    }
}

#[cfg(test)]
#[path = "schedules_due_tests.rs"]
mod tests;
