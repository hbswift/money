//! Pure derivation for Cash flow › Calendar (issue #23).
//!
//! Combines recurring income schedules (and their recorded receipts / held pending matches)
//! with recurring bill reminders (and their recorded bills) for a single calendar month.
//!
//! Rules:
//! - Strictly read-only: viewing any month never records income, posts bills, or mutates data.
//! - Reuses `Data::upcoming_payments`, `Reminder::date_of`, `Reminder::resolution`,
//!   `Data::last_logged`, and `Data::reminder_matches` directly.
//! - One-off receipts (without `scheduled_origin`) and bills not linked to a reminder
//!   (`resolved`, `earlier`, or `seed`) are excluded.
//! - Skipped income occurrences and skipped bill reminders are excluded from entries and totals.
//! - A recorded receipt or bill replaces its scheduled/reminder estimate so it appears once.
//! - Unrecorded and recorded totals are kept strictly separate and never mixed.
//! - A reminder with no prior positive bill has `amount: None`, is excluded from
//!   `estimated_bills`, and increments `unknown_bills_count`.

use std::collections::HashMap;
use std::collections::HashSet;

use super::expenses::Bill;
use super::payees;
use super::schedules::ScheduledOrigin;
use super::BillId;
use super::CategoryId;
use super::Data;
use super::Date;
use super::IncomeScheduleId;
use super::Money;
use super::ReceiptId;
use super::ReminderId;

/// Filter controlling which entries the calendar highlights and lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CalendarFilter {
    #[default]
    All,
    Income,
    Bills,
}

impl CalendarFilter {
    pub fn index(self) -> usize {
        match self {
            CalendarFilter::All => 0,
            CalendarFilter::Income => 1,
            CalendarFilter::Bills => 2,
        }
    }

    pub fn from_index(i: usize) -> CalendarFilter {
        match i {
            1 => CalendarFilter::Income,
            2 => CalendarFilter::Bills,
            _ => CalendarFilter::All,
        }
    }

    pub fn matches(self, kind: EntryKind) -> bool {
        match self {
            CalendarFilter::All => true,
            CalendarFilter::Income => kind == EntryKind::Income,
            CalendarFilter::Bills => kind == EntryKind::Bill,
        }
    }
}

/// Whether a calendar entry is income (from a schedule) or a bill (from a reminder).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Income,
    Bill,
}

/// Stable, collision-free identity for a calendar entry (used for selection and Rune keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EntryId {
    Receipt(ReceiptId),
    UpcomingIncome { schedule: IncomeScheduleId, nominal: Date },
    PendingIncome { schedule: IncomeScheduleId, nominal: Date },
    DueIncome { schedule: IncomeScheduleId, nominal: Date },
    ReminderOccurrence { reminder: ReminderId, occurrence: u32 },
    RecordedBill(BillId),
}

impl EntryId {
    pub fn key_suffix(self) -> String {
        match self {
            EntryId::Receipt(id) => format!("receipt-{id}"),
            EntryId::UpcomingIncome { schedule, nominal } => format!("income-{schedule}-{}", nominal.iso()),
            EntryId::PendingIncome { schedule, nominal } => format!("pending-{schedule}-{}", nominal.iso()),
            EntryId::DueIncome { schedule, nominal } => format!("due-{schedule}-{}", nominal.iso()),
            EntryId::ReminderOccurrence { reminder, occurrence } => format!("reminder-{reminder}-{occurrence}"),
            EntryId::RecordedBill(id) => format!("bill-{id}"),
        }
    }
}

/// Recording status of a calendar entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryStatus {
    /// Future scheduled income not yet recorded.
    Scheduled,
    /// Due scheduled income held for duplicate review (`PendingMatch`).
    PendingReview,
    /// Due scheduled income (`<= today`) not yet recorded (e.g. read-only newer book).
    DueNotRecorded,
    /// Already recorded receipt (from a schedule) or bill (answering a reminder).
    Recorded,
    /// Future bill reminder estimate (not yet logged).
    Estimated,
    /// Unlogged bill reminder whose date is on or before `today` ("Usually logged by now").
    UsuallyLoggedByNow,
}

impl EntryStatus {
    pub fn is_recorded(self) -> bool {
        self == EntryStatus::Recorded
    }
}

/// One item displayed on the Cash flow calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEntry {
    pub id: EntryId,
    pub date: Date,
    pub kind: EntryKind,
    pub title: String,
    /// Exact amount for recorded/scheduled entries, last logged estimate for reminders, or
    /// `None` when a reminder has no prior positive bill.
    pub amount: Option<Money>,
    pub status: EntryStatus,
    /// When an upcoming/due income occurrence was moved from another date, its original nominal date.
    pub moved_from: Option<Date>,
    /// True when an upcoming/due income occurrence has an overridden amount or note.
    pub changed: bool,
    /// Optional note (from a receipt or single-payment exception).
    pub note: String,
    /// Date of the closest candidate bill when an unanswered reminder has possible matches.
    pub possible_match_date: Option<Date>,
    /// Originating income schedule (when still present in the book).
    pub schedule: Option<IncomeScheduleId>,
    /// Originating reminder (when still present in the book).
    pub reminder: Option<ReminderId>,
}

/// Complete calendar derivation for one `(year, month)` relative to `today`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarMonth {
    pub year: i32,
    pub month: u32,
    pub today: Date,
    /// Sunday-first grid rows (4, 5, or 6 weeks). `None` only outside supported civil years 1..=9999.
    pub weeks: Vec<[Option<Date>; 7]>,
    /// All entries in this month, sorted chronologically then by kind/title/id.
    pub entries: Vec<CalendarEntry>,
    /// Sum and count of unrecorded income entries (`None` if total exceeds `±MAX_CENTS`).
    pub scheduled_income: Option<Money>,
    pub scheduled_income_count: usize,
    pub pending_income_count: usize,
    pub due_unrecorded_income_count: usize,
    /// Sum and count of recorded receipts from schedules in this month (`None` on overflow).
    pub recorded_income: Option<Money>,
    pub recorded_income_count: usize,
    /// Sum and count of unrecorded bill reminders with a known estimate (`None` on overflow).
    pub estimated_bills: Option<Money>,
    pub estimated_bills_count: usize,
    /// Count of unrecorded bill reminders with no prior bill (excluded from `estimated_bills`).
    pub unknown_bills_count: usize,
    /// Sum and count of recorded reminder bills in this month (`None` on overflow).
    pub recorded_bills: Option<Money>,
    pub recorded_bills_count: usize,
    /// True if the book has any income schedule, reminder, scheduled receipt, or reminder bill.
    pub has_any_sources: bool,
}

impl CalendarMonth {
    pub fn first_of_month(&self) -> Date {
        Date::new(self.year, self.month, 1).unwrap_or(self.today.first_of_month())
    }

    pub fn is_past(&self) -> bool {
        self.first_of_month().last_of_month() < self.today
    }

    pub fn filtered(&self, filter: CalendarFilter) -> Vec<&CalendarEntry> {
        self.entries.iter().filter(|e| filter.matches(e.kind)).collect()
    }

    pub fn entries_on(&self, date: Date, filter: CalendarFilter) -> Vec<&CalendarEntry> {
        self.entries.iter().filter(|e| e.date == date && filter.matches(e.kind)).collect()
    }

    /// Default date highlighted before the user picks one.
    pub fn default_date(&self, filter: CalendarFilter) -> Option<Date> {
        let in_this_month = self.today.year() == self.year && self.today.month() == self.month;
        let matching = self.filtered(filter);
        if in_this_month && matching.iter().any(|e| e.date == self.today) {
            return Some(self.today);
        }
        if in_this_month
            && let Some(next) = matching.iter().find(|e| e.date >= self.today)
        {
            return Some(next.date);
        }
        if let Some(first) = matching.first() {
            return Some(first.date);
        }
        in_this_month.then_some(self.today)
    }
}

/// Builds a Sunday-first monthly calendar grid (4, 5, or 6 rows) for `(year, month)`.
/// Leading and trailing cells hold the adjacent months' dates (`None` only outside 1..=9999).
pub fn month_grid(year: i32, month: u32) -> Vec<[Option<Date>; 7]> {
    let (Some(first), Some(days)) = (Date::new(year, month, 1), Date::days_in_month(year, month)) else {
        return Vec::new();
    };
    let lead = first.weekday_sun0();
    let rows = (lead + days).div_ceil(7);
    let mut weeks = Vec::with_capacity(rows as usize);
    for r in 0..rows {
        let mut week = [None; 7];
        for (c, slot) in week.iter_mut().enumerate() {
            let offset = i64::from(r * 7 + c as u32) - i64::from(lead);
            *slot = first.checked_add_days(offset);
        }
        weeks.push(week);
    }
    weeks
}

#[allow(clippy::too_many_arguments)]
fn income_entry(
    id: EntryId, date: Date, title: String, amount: Money, status: EntryStatus,
    moved_from: Option<Date>, changed: bool, note: String, schedule: Option<IncomeScheduleId>,
) -> CalendarEntry {
    CalendarEntry {
        id, date, kind: EntryKind::Income, title, amount: Some(amount), status,
        moved_from, changed, note, possible_match_date: None, schedule, reminder: None,
    }
}

fn bill_entry(
    id: EntryId, date: Date, title: String, amount: Option<Money>,
    status: EntryStatus, note: String, reminder: ReminderId,
) -> CalendarEntry {
    CalendarEntry {
        id, date, kind: EntryKind::Bill, title, amount, status,
        moved_from: None, changed: false, note, possible_match_date: None,
        schedule: None, reminder: Some(reminder),
    }
}

fn checked_money(c: i128) -> Option<Money> {
    let max = i128::from(super::MAX_CENTS);
    (c >= -max && c <= max).then(|| Money::from_cents(c as i64))
}

impl Data {
    /// Whether the book has any income schedule, reminder, or scheduled receipt for Calendar.
    pub fn calendar_has_sources(&self) -> bool {
        !self.income_schedules.is_empty()
            || !self.reminders.is_empty()
            || self.receipts.iter().any(|r| r.scheduled_origin.is_some())
    }

    /// Derives the Cash flow calendar for `(year, month)` relative to `today`.
    /// Pure and read-only: never modifies schedules, receipts, reminders, or bills.
    pub fn cashflow_calendar(&self, year: i32, month: u32, today: Date) -> CalendarMonth {
        let weeks = month_grid(year, month);
        let has_any_sources = self.calendar_has_sources();
        let Some(month_start) = Date::new(year, month, 1) else {
            return CalendarMonth {
                year, month, today, weeks, entries: Vec::new(),
                scheduled_income: Some(Money::ZERO), scheduled_income_count: 0,
                pending_income_count: 0, due_unrecorded_income_count: 0,
                recorded_income: Some(Money::ZERO), recorded_income_count: 0,
                estimated_bills: Some(Money::ZERO), estimated_bills_count: 0, unknown_bills_count: 0,
                recorded_bills: Some(Money::ZERO), recorded_bills_count: 0, has_any_sources,
            };
        };
        let month_end = month_start.last_of_month();
        let mut entries = Vec::new();
        self.collect_calendar_income(month_start, month_end, today, &mut entries);
        self.collect_calendar_bills(year, month, month_start, month_end, today, &mut entries);

        entries.sort_by(|a, b| {
            let rank = |k: EntryKind| match k { EntryKind::Income => 0u8, EntryKind::Bill => 1u8 };
            a.date.cmp(&b.date)
                .then(rank(a.kind).cmp(&rank(b.kind)))
                .then_with(|| payees::key(&a.title).cmp(&payees::key(&b.title)))
                .then(a.id.cmp(&b.id))
        });

        let (mut sched_inc, mut rec_inc, mut est_bills, mut rec_bills) = (0i128, 0i128, 0i128, 0i128);
        let (mut sched_inc_n, mut pending_inc_n, mut due_inc_n, mut rec_inc_n) = (0usize, 0usize, 0usize, 0usize);
        let (mut est_bills_n, mut unk_bills_n, mut rec_bills_n) = (0usize, 0usize, 0usize);
        for e in &entries {
            match (e.kind, e.status) {
                (EntryKind::Income, EntryStatus::Recorded) => {
                    if let Some(m) = e.amount { rec_inc += i128::from(m.cents()); }
                    rec_inc_n += 1;
                }
                (EntryKind::Income, EntryStatus::PendingReview) => {
                    if let Some(m) = e.amount { sched_inc += i128::from(m.cents()); }
                    sched_inc_n += 1;
                    pending_inc_n += 1;
                }
                (EntryKind::Income, EntryStatus::DueNotRecorded) => {
                    if let Some(m) = e.amount { sched_inc += i128::from(m.cents()); }
                    sched_inc_n += 1;
                    due_inc_n += 1;
                }
                (EntryKind::Income, _) => {
                    if let Some(m) = e.amount { sched_inc += i128::from(m.cents()); }
                    sched_inc_n += 1;
                }
                (EntryKind::Bill, EntryStatus::Recorded) => {
                    if let Some(m) = e.amount { rec_bills += i128::from(m.cents()); }
                    rec_bills_n += 1;
                }
                (EntryKind::Bill, _) => match e.amount {
                    Some(m) => { est_bills += i128::from(m.cents()); est_bills_n += 1; }
                    None => unk_bills_n += 1,
                },
            }
        }
        CalendarMonth {
            year, month, today, weeks, entries,
            scheduled_income: checked_money(sched_inc),
            scheduled_income_count: sched_inc_n,
            pending_income_count: pending_inc_n,
            due_unrecorded_income_count: due_inc_n,
            recorded_income: checked_money(rec_inc),
            recorded_income_count: rec_inc_n,
            estimated_bills: checked_money(est_bills),
            estimated_bills_count: est_bills_n,
            unknown_bills_count: unk_bills_n,
            recorded_bills: checked_money(rec_bills),
            recorded_bills_count: rec_bills_n,
            has_any_sources,
        }
    }

    fn collect_calendar_income(&self, month_start: Date, month_end: Date, today: Date, entries: &mut Vec<CalendarEntry>) {
        let dup_ids = self.duplicate_schedule_ids();
        let mut recorded_origins: HashSet<ScheduledOrigin> = HashSet::new();
        for r in &self.receipts {
            let Some(origin) = r.scheduled_origin else { continue };
            recorded_origins.insert(origin);
            if r.date < month_start || r.date > month_end {
                continue;
            }
            let live = self.income_schedule(origin.schedule).filter(|sc| !dup_ids.contains(&sc.id)).map(|sc| sc.id);
            entries.push(income_entry(
                EntryId::Receipt(r.id), r.date, r.source_label().to_owned(), r.amount,
                EntryStatus::Recorded, None, false, r.note.clone(), live,
            ));
        }

        for sc in &self.income_schedules {
            if !sc.is_valid() || dup_ids.contains(&sc.id) {
                continue;
            }
            for pm in &sc.pending_matches {
                let origin = ScheduledOrigin { schedule: sc.id, nominal: pm.nominal };
                if !pm.amount.is_positive() || pm.source.trim().is_empty()
                    || pm.date < month_start || pm.date > month_end || recorded_origins.contains(&origin)
                {
                    continue;
                }
                let changed = pm.date != pm.nominal || pm.amount != sc.amount || !pm.note.is_empty();
                entries.push(income_entry(
                    EntryId::PendingIncome { schedule: sc.id, nominal: pm.nominal }, pm.date, pm.source.clone(),
                    pm.amount, EntryStatus::PendingReview, (pm.date != pm.nominal).then_some(pm.nominal),
                    changed, pm.note.clone(), Some(sc.id),
                ));
            }
            let ex_nominals: HashSet<Date> = sc.exceptions.iter().map(|e| e.nominal).collect();
            let reg_start = match sc.processed_through {
                Some(pt) => pt.checked_add_days(1).map(|d| d.max(sc.first_date)),
                None => Some(sc.first_date),
            };
            let due_end = month_end.min(today);
            if let Some(start) = reg_start {
                let from = start.max(month_start);
                if from <= due_end {
                    for nominal in sc.nominal_slots_in(from, due_end) {
                        if ex_nominals.contains(&nominal) || sc.is_consumed_early(nominal) || sc.has_pending(nominal)
                            || recorded_origins.contains(&ScheduledOrigin { schedule: sc.id, nominal })
                        {
                            continue;
                        }
                        entries.push(income_entry(
                            EntryId::DueIncome { schedule: sc.id, nominal }, nominal, sc.source.clone(),
                            sc.amount, EntryStatus::DueNotRecorded, None, false, String::new(), Some(sc.id),
                        ));
                    }
                }
            }
            for ex in &sc.exceptions {
                let eff = ex.effective_date();
                if eff > today || eff < month_start || eff > month_end || ex.skipped
                    || sc.is_consumed_early(ex.nominal) || sc.has_pending(ex.nominal)
                    || sc.end_date.is_some_and(|e| eff > e)
                    || recorded_origins.contains(&ScheduledOrigin { schedule: sc.id, nominal: ex.nominal })
                {
                    continue;
                }
                entries.push(income_entry(
                    EntryId::DueIncome { schedule: sc.id, nominal: ex.nominal }, eff, sc.source.clone(),
                    ex.amount.unwrap_or(sc.amount), EntryStatus::DueNotRecorded,
                    (eff != ex.nominal).then_some(ex.nominal), ex.has_changes(), ex.note.clone(), Some(sc.id),
                ));
            }
        }

        if month_end > today {
            for occ in self.upcoming_payments(today, month_start, month_end) {
                if occ.skipped || recorded_origins.contains(&ScheduledOrigin { schedule: occ.schedule, nominal: occ.nominal }) {
                    continue;
                }
                entries.push(income_entry(
                    EntryId::UpcomingIncome { schedule: occ.schedule, nominal: occ.nominal }, occ.date, occ.source,
                    occ.amount, EntryStatus::Scheduled, (occ.date != occ.nominal).then_some(occ.nominal),
                    occ.changed, occ.note, Some(occ.schedule),
                ));
            }
        }
    }

    fn collect_calendar_bills(&self, year: i32, month: u32, month_start: Date, month_end: Date, today: Date, entries: &mut Vec<CalendarEntry>) {
        if self.reminders.is_empty() {
            return;
        }
        let bills_by_id: HashMap<BillId, &Bill> = self.bills.iter().map(|b| (b.id, b)).collect();
        let resolving = self.resolving_bills();
        let mut month_candidates: HashMap<(CategoryId, String), Vec<&Bill>> = HashMap::new();
        for b in &self.bills {
            if b.amount.is_positive() && b.date >= month_start && b.date <= month_end && !resolving.contains(&b.id) {
                let pkey = payees::key(&b.payee);
                for (cat, _) in b.parts() { month_candidates.entry((cat, pkey.clone())).or_default().push(b); }
            }
        }
        let mut emitted: HashSet<BillId> = HashSet::new();
        for r in &self.reminders {
            let mut last: Option<&Bill> = None;
            let linked = r.resolved.iter().filter_map(|x| x.bill)
                .chain(r.earlier.iter().filter_map(|x| x.bill))
                .chain(r.seed);
            for bill_id in linked {
                let Some(&b) = bills_by_id.get(&bill_id) else { continue };
                if b.amount.is_positive() && last.is_none_or(|cur| (b.date, b.id) > (cur.date, cur.id)) {
                    last = Some(b);
                }
                if !emitted.insert(bill_id) || !b.amount.is_positive() || b.date < month_start || b.date > month_end {
                    continue;
                }
                let title = if b.payee.trim().is_empty() { r.payee.clone() } else { b.payee.clone() };
                entries.push(bill_entry(
                    EntryId::RecordedBill(b.id), b.date, title, Some(b.amount),
                    EntryStatus::Recorded, b.note.clone(), r.id,
                ));
            }
            if r.paused {
                continue;
            }
            let every = i32::from(r.every.max(1));
            let dm = r.anchor.months_until(month_start);
            if dm < 0 || dm % every != 0 {
                continue;
            }
            let Ok(occ_idx) = u32::try_from(dm / every) else { continue };
            let due = r.date_of(occ_idx);
            if due.year() != year || due.month() != month || r.resolution(occ_idx).is_some() || self.reminder_skips(r, due)
                || due <= today && self.reminder_state(r, today) != super::subscriptions::ReminderState::Active {
                continue;
            }
            let key = payees::key(&r.payee);
            let match_date = month_candidates.get(&(r.category, key)).and_then(|bucket| {
                bucket.iter().copied()
                    .filter(|b| b.debt.is_none() || b.debt == r.debt)
                    .min_by(|a, b| due.days_until(a.date).abs().cmp(&due.days_until(b.date).abs()).then(b.date.cmp(&a.date)).then(b.id.cmp(&a.id)))
                    .map(|b| b.date)
            });
            let status = if due <= today { EntryStatus::UsuallyLoggedByNow } else { EntryStatus::Estimated };
            let mut entry = bill_entry(
                EntryId::ReminderOccurrence { reminder: r.id, occurrence: occ_idx }, due,
                r.payee.clone(), last.map(|b| b.amount), status, String::new(), r.id,
            );
            entry.possible_match_date = match_date;
            entries.push(entry);
        }
    }
}

#[cfg(test)]
#[path = "cashflow_calendar_tests.rs"]
mod tests;
