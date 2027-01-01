//! New / Edit income schedule dialog (windows 84–88, 97, 106, 114).

use rune::{El, Tx};
use rune_kit::{Kit, SelectState};

use crate::app::{App, Route};
use crate::model::schedules::{
    Cadence, CadenceKind, IncomeSchedule, OrphanedException, PayLink, ScheduleInput, ScheduledOrigin,
    SecondDay, ordinal,
};
use crate::model::{Date, IncomeScheduleId, Money, PersonId};
use crate::ui::{AmountDraft, DateDraft, TextDraft};

pub(super) const SOURCE_KEY: &str = "cashflow/schedule/source";

/// Draft state for New / Edit income schedule.
#[derive(Clone, Debug, Default)]
pub struct ScheduleForm {
    pub editing: Option<IncomeScheduleId>,
    /// The `Next date` shown when the Edit form opened (so leaving it untouched across midnight
    /// does not falsely turn a clamped date into a new anchor).
    pub initial_next: Option<Date>,
    pub source: TextDraft,
    pub amount: AmountDraft,
    pub kind: CadenceKind,
    pub last_day: bool,
    pub twice_first: u8,
    pub twice_second: SecondDay,
    pub first_date: DateDraft,
    pub has_end: bool,
    pub end_date: DateDraft,
    pub freq_menu: SelectState,
    pub day_mode_menu: SelectState,
    pub first_day_menu: SelectState,
    pub second_day_menu: SelectState,
    pub twice_error: Option<String>,
    pub duplicate_id: Option<IncomeScheduleId>,
    pub source_pick: usize,
    pub source_closed: bool,
    pub pay_link: Option<PayLink>,
}

/// Confirmation state when editing a schedule would drop future exceptions (window 107).
#[derive(Clone, Debug)]
pub struct OrphanConfirm {
    pub schedule: IncomeScheduleId,
    pub input: ScheduleInput,
    pub phase_changed: bool,
    pub updated: IncomeSchedule,
    pub orphaned: Vec<OrphanedException>,
}

/// Confirmation state when creating a schedule due today collides with an existing entry (window 96).
#[derive(Clone, Debug)]
pub struct TodayDuplicate {
    pub input: ScheduleInput,
    pub existing_amounts: Vec<Money>,
    pub gone_confirm: bool,
}

/// Review dialog for held pending matches (duplicate collisions found on return).
#[derive(Clone, Debug)]
pub struct PendingReview {
    pub schedule: IncomeScheduleId,
    pub nominal: Date,
    pub gone_confirm: bool,
}

impl ScheduleForm {
    pub fn new(today: Date) -> ScheduleForm {
        ScheduleForm {
            editing: None,
            initial_next: None,
            source: TextDraft::default(),
            amount: AmountDraft::default(),
            kind: CadenceKind::Monthly,
            last_day: false,
            twice_first: 15,
            twice_second: SecondDay::LastDay,
            first_date: DateDraft::new(today),
            has_end: false,
            end_date: DateDraft::new(today),
            freq_menu: SelectState::default(),
            day_mode_menu: SelectState::default(),
            first_day_menu: SelectState::default(),
            second_day_menu: SelectState::default(),
            twice_error: None,
            duplicate_id: None,
            source_pick: 0,
            source_closed: false,
            pay_link: None,
        }
    }

    pub fn from_schedule(sc: &IncomeSchedule, today: Date) -> ScheduleForm {
        let initial_next = sc.next_nominal_date(today);
        let next = initial_next.unwrap_or(sc.first_date);
        let (twice_first, twice_second) = match sc.cadence {
            Cadence::TwiceAMonth { first, second } => (first, second),
            _ => (15, SecondDay::LastDay),
        };
        ScheduleForm {
            editing: Some(sc.id),
            initial_next,
            source: TextDraft::new(&sc.source),
            amount: AmountDraft::new(Some(sc.amount)),
            kind: sc.cadence.kind(),
            last_day: sc.cadence.is_last_day(),
            twice_first,
            twice_second,
            first_date: DateDraft::new(next),
            has_end: sc.end_date.is_some(),
            end_date: DateDraft::new(sc.end_date.unwrap_or(next)),
            freq_menu: SelectState::default(),
            day_mode_menu: SelectState::default(),
            first_day_menu: SelectState::default(),
            second_day_menu: SelectState::default(),
            twice_error: None,
            duplicate_id: None,
            source_pick: 0,
            source_closed: true,
            pay_link: sc.pay_link,
        }
    }

    pub fn cadence(&self) -> Cadence {
        match self.kind {
            CadenceKind::Daily => Cadence::Daily,
            CadenceKind::Weekly => Cadence::Weekly,
            CadenceKind::EveryTwoWeeks => Cadence::EveryTwoWeeks,
            CadenceKind::TwiceAMonth => Cadence::TwiceAMonth { first: self.twice_first, second: self.twice_second },
            CadenceKind::Monthly => Cadence::Monthly { last_day: self.last_day },
            CadenceKind::Quarterly => Cadence::Quarterly { last_day: self.last_day },
            CadenceKind::Yearly => Cadence::Yearly { last_day: self.last_day },
        }
    }

    pub(super) fn is_untouched_date(&self, sc: &IncomeSchedule, today: Date, fd: Date) -> bool {
        let current_next = sc.next_nominal_date(today);
        (self.initial_next.is_none() && fd == sc.first_date)
            || current_next == Some(fd)
            || self.initial_next == Some(fd)
    }
}

pub(super) fn form(s: &mut App) -> &mut ScheduleForm {
    let today = s.today;
    s.cashflow.schedule_form.get_or_insert_with(|| ScheduleForm::new(today))
}

impl App {
    pub fn open_new_schedule(&mut self, tx: &mut Tx) {
        if self.read_only() {
            return;
        }
        (self.cashflow.schedules_undo, self.cashflow.calendar.undo) = (None, None);
        self.cashflow.pay_return = None;
        self.cashflow.ahead_return = false;
        self.cashflow.schedule_orphans = None;
        self.cashflow.schedule_today_dup = None;
        self.cashflow.schedule_form = Some(ScheduleForm::new(self.today));
        tx.focus_when_shown(SOURCE_KEY, true);
    }

    pub fn open_new_schedule_from_ahead(&mut self, tx: &mut Tx) {
        self.open_new_schedule(tx);
        if self.cashflow.schedule_form.is_some() {
            self.cashflow.ahead_return = true;
        }
    }

    pub fn open_new_schedule_from_pay(&mut self, person: PersonId, tx: &mut Tx) {
        if self.read_only() {
            return;
        }
        (self.cashflow.schedules_undo, self.cashflow.calendar.undo) = (None, None);
        self.cashflow.ahead_return = false;
        self.cashflow.schedule_orphans = None;
        self.cashflow.schedule_today_dup = None;
        self.cashflow.schedule_form = Some(ScheduleForm::new(self.today));
        self.fill_schedule_from_pay(person, tx);
    }

    fn open_edit_schedule_focusing(&mut self, id: IncomeScheduleId, focus_key: impl Into<String>, tx: &mut Tx) {
        if self.read_only() || self.data.duplicate_schedule_ids().contains(&id) {
            return;
        }
        let Some(sc) = self.data.income_schedule(id).cloned() else { return };
        (self.cashflow.schedules_undo, self.cashflow.calendar.undo) = (None, None);
        self.cashflow.pay_return = None;
        self.cashflow.ahead_return = false;
        self.cashflow.schedule_orphans = None;
        self.cashflow.schedule_today_dup = None;
        self.cashflow.schedule_form = Some(ScheduleForm::from_schedule(&sc, self.today));
        tx.focus_when_shown(focus_key.into(), true);
    }

    pub fn open_edit_schedule(&mut self, id: IncomeScheduleId, tx: &mut Tx) {
        self.open_edit_schedule_focusing(id, SOURCE_KEY, tx);
    }

    /// Opens Edit schedule from a row's Pay-changed notice, focusing that person's Fill from Pay
    /// button when a positive take-home is available so one press fills the draft.
    pub fn open_edit_schedule_from_pay(&mut self, id: IncomeScheduleId, person: PersonId, tx: &mut Tx) {
        let key = if self.hide_amounts || self.data.pay_link_for(person, self.today).is_some() {
            format!("cashflow/schedule/pay-{person}")
        } else {
            SOURCE_KEY.to_owned()
        };
        self.open_edit_schedule_focusing(id, key, tx);
    }

    pub fn fill_schedule_from_pay(&mut self, person: PersonId, tx: &mut Tx) {
        let today = self.today;
        let Some(p) = self.data.pay.people.iter().find(|p| p.id == person) else { return };
        let link = self.data.pay_link_for(person, today);
        if link.is_none() && !self.hide_amounts { return; }
        let (name, cad) = (p.name.trim().to_owned(), Cadence::from_pay(link.map_or(p.frequency, |l| l.frequency)));
        let f = form(self);
        f.source = TextDraft::new(&name);
        f.source_closed = true;
        if link.is_some() || f.amount.edit.text.is_empty() {
            f.amount = AmountDraft::grouped(link.map(|l| l.amount));
            f.amount.edit.set_selection(0, f.amount.edit.text.len());
        }
        if f.kind != cad.kind() {
            (f.kind, f.last_day) = (cad.kind(), cad.is_last_day());
            if let Cadence::TwiceAMonth { first, second } = cad { (f.twice_first, f.twice_second) = (first, second); }
        }
        f.pay_link = link;
        f.first_date.error = None;
        f.twice_error = None;
        f.duplicate_id = None;
        tx.focus_when_shown("cashflow/schedule/amount", true);
    }

    /// Clears the draft's remembered Pay link (takes effect on Save).
    pub fn unlink_schedule_from_pay(&mut self) {
        if let Some(f) = self.cashflow.schedule_form.as_mut() {
            f.pay_link = None;
        }
    }

    pub fn cancel_schedule_form(&mut self, tx: &mut Tx) {
        self.cashflow.schedule_form = None;
        self.cashflow.schedule_orphans = None;
        self.cashflow.schedule_today_dup = None;
        if let Some(person) = self.cashflow.pay_return.take() {
            self.route = Route::Pay;
            self.pay.person = Some(person);
            self.land_switch(tx);
        } else if self.cashflow.ahead_return {
            self.cashflow.ahead_return = false;
            self.set_cashflow_view(super::View::Next12Months);
            self.land_switch(tx);
        }
    }

    /// Validates and submits the schedule form (Create or Edit).
    pub fn submit_schedule_form(&mut self, tx: &mut Tx) -> bool {
        if self.read_only() {
            return false;
        }
        let symbol = self.currency_symbol().to_owned();
        let today = self.today;
        let editing = self.cashflow.schedule_form.as_ref().and_then(|f| f.editing);
        let existing_sc = editing.and_then(|id| self.data.income_schedule(id)).cloned();

        let Some(f) = self.cashflow.schedule_form.as_mut() else { return false };
        f.duplicate_id = None;
        f.twice_error = None;

        let source = f.source.value().trim().to_owned();
        f.source.error = if source.is_empty() {
            Some("Enter a source.".into())
        } else if source.chars().count() > 80 {
            Some("Use at most 80 characters.".into())
        } else {
            None
        };

        let amount = f.amount.validate(&symbol, false);
        if amount.is_some_and(|a| !a.is_positive()) {
            f.amount.error = Some("Enter a positive amount.".into());
        }

        let first_date = f.first_date.validate();
        let cadence = f.cadence();

        if let Cadence::TwiceAMonth { first, second } = cadence {
            let bad_order = !(1..=27).contains(&first)
                || matches!(second, SecondDay::Day(d) if d <= first || d > 31);
            if bad_order {
                f.twice_error = Some("Choose two different days in order.".into());
            } else if let Some(fd) = first_date {
                let d2 = second.day_in(fd.year(), fd.month());
                if Some(fd.day()) != Some(u32::from(first)) && Some(fd.day()) != d2 {
                    f.first_date.error = Some(format!(
                        "Choose a first date on the {} or {}.",
                        ordinal(first),
                        second.words()
                    ));
                }
            }
        } else if let Some(fd) = first_date
            && !cadence.is_valid(fd)
        {
            f.first_date.error = Some("Choose the last day of a month, or switch Day of month.".into());
        }

        let mut phase_changed = false;
        let mut phase_or_resume = false;
        let parsed_end = if f.has_end { f.end_date.date() } else { None };
        let resuming_ended = existing_sc.as_ref().is_some_and(|sc| {
            sc.end_date.is_some_and(|e| e < today) && (!f.has_end || parsed_end.is_some_and(|ed| ed >= today))
        });

        if let Some(fd) = first_date && f.first_date.error.is_none() {
            if editing.is_none() {
                if fd < today {
                    f.first_date.error = Some("Choose today or later.".into());
                }
            } else if let Some(sc) = &existing_sc {
                let untouched_date = f.is_untouched_date(sc, today, fd);
                phase_changed = cadence != sc.cadence || !untouched_date;
                phase_or_resume = phase_changed || resuming_ended;
                if phase_or_resume {
                    if fd <= today {
                        f.first_date.error = Some("Choose a date after today.".into());
                    } else if let Some(pt) = sc.processed_through
                        && fd <= pt
                    {
                        f.first_date.error = Some(format!("Choose a date after {}.", pt.short()));
                    } else if self.due_check_pending && sc.has_unskipped_due_payment(today) {
                        f.first_date.error = Some("Finish saving pending payments before changing dates.".into());
                    } else if sc.is_consumed_early(fd)
                        || self.data.receipts.iter().any(|r| {
                            r.scheduled_origin == Some(ScheduledOrigin { schedule: sc.id, nominal: fd })
                        })
                    {
                        f.first_date.error = Some("That date was already recorded for this schedule. Choose a later date.".into());
                    }
                }
            }
        }

        let end_date = if f.has_end {
            let ed = f.end_date.validate();
            if let (Some(fd), Some(ed)) = (first_date, ed) {
                let min_end = match &existing_sc {
                    Some(sc) if !phase_or_resume => sc.first_date,
                    _ => fd,
                };
                if ed < min_end {
                    f.end_date.error = Some("Choose an end date on or after the first date.".into());
                } else if let Some(sc) = &existing_sc
                    && sc.end_date != Some(ed)
                    && ed < today
                {
                    f.end_date.error = Some("Choose today or later.".into());
                }
            }
            ed
        } else {
            f.end_date.error = None;
            None
        };

        // Guard ALL schedule edits (end date including unchecking, source, amount) while an
        // unskipped due payment is deferred under `due_check_pending`, so historical unsettled
        // payments cannot be silently rewritten or lost.
        if let Some(sc) = &existing_sc
            && self.due_check_pending
            && sc.has_unskipped_due_payment(today)
        {
            if end_date != sc.end_date && f.end_date.error.is_none() {
                f.end_date.error = Some("Finish saving pending payments before changing the end date.".into());
            } else if source != sc.source.trim() && f.source.error.is_none() {
                f.source.error = Some("Finish saving pending payments before changing this schedule.".into());
            } else if amount != Some(sc.amount) && f.amount.error.is_none() {
                f.amount.error = Some("Finish saving pending payments before changing this schedule.".into());
            }
        }

        let first_err: Option<&'static str> = if f.source.error.is_some() {
            Some(SOURCE_KEY)
        } else if f.amount.error.is_some() {
            Some("cashflow/schedule/amount")
        } else if f.first_date.error.is_some() {
            Some("cashflow/schedule/first-date")
        } else if f.twice_error.is_some() {
            Some("cashflow/schedule/first-day")
        } else if f.end_date.error.is_some() {
            Some(if f.has_end { "cashflow/schedule/end-date" } else { "cashflow/schedule/has-end" })
        } else {
            None
        };
        if let Some(key) = first_err {
            tx.focus(key, true);
            return false;
        }
        let (Some(amount), Some(first_date)) = (amount, first_date) else { return false };
        // Preserve the existing anchor on non-phase edits so a clamped Next date (e.g. Feb 28
        // for a Jan 31 monthly rule) never masks duplicate checks or re-anchors across midnight.
        let effective_first = match &existing_sc {
            Some(sc) if !phase_changed => sc.first_date,
            _ => first_date,
        };
        let effective_cadence = match &existing_sc {
            Some(sc) if !phase_changed => sc.cadence,
            _ => cadence,
        };
        let pay_link = f.pay_link;
        let input = ScheduleInput { source, amount, cadence: effective_cadence, first_date: effective_first, end_date, pay_link };

        if let Some(sc) = existing_sc {
            let (updated, orphaned) = sc.preview_edit_with_phase(today, &input, phase_changed);
            if let Some(dup_id) = self.data.duplicate_schedule_for(&updated, today, Some(sc.id)) {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.duplicate_id = Some(dup_id);
                }
                return false;
            }
            if !orphaned.is_empty() {
                self.cashflow.schedule_orphans = Some(OrphanConfirm {
                    schedule: sc.id,
                    input,
                    phase_changed,
                    updated,
                    orphaned,
                });
                return false;
            }
            self.edit(|d| d.apply_schedule_edit(updated));
            self.finish_schedule_save(tx);
            return true;
        }

        // Check duplicate schedule pattern on Create.
        if let Some(dup_id) = self.data.duplicate_schedule(&input, today, None) {
            if let Some(f) = self.cashflow.schedule_form.as_mut() {
                f.duplicate_id = Some(dup_id);
            }
            return false;
        }

        // Create: if starting today, check for a same-day same-source entry in Income (96).
        if input.first_date == today {
            let matches: Vec<Money> = self.data.matching_receipts_on(today, &input.source).into_iter().map(|r| r.amount).collect();
            if !matches.is_empty() {
                self.cashflow.schedule_today_dup = Some(TodayDuplicate {
                    input,
                    existing_amounts: matches,
                    gone_confirm: false,
                });
                return false;
            }
        }
        let (_, outcome) = self.edit(|d| d.create_income_schedule(input, today, false, false));
        if !outcome.recorded.is_empty() || outcome.new_pending > 0 || !outcome.invalid_schedules.is_empty() {
            self.record_due_outcome(&outcome.recorded, outcome.new_pending > 0, outcome.invalid_schedules);
        }
        self.finish_schedule_save(tx);
        true
    }

    pub(crate) fn prune_schedules_source_filter(&mut self) {
        let valid_key = |key: &str| {
            self.data
                .income_schedules
                .iter()
                .any(|sc| crate::model::payees::key(&sc.source) == key)
        };
        if let Some(key) = &self.cashflow.schedules_source
            && !valid_key(key)
        {
            self.cashflow.schedules_source = None;
        }
        if let Some(drill) = &mut self.cashflow.schedules_drill
            && let Some(key) = &drill.prev_source
            && !valid_key(key)
        {
            drill.prev_source = None;
        }
    }

    pub(crate) fn finish_schedule_save(&mut self, tx: &mut Tx) {
        self.cashflow.schedule_form = None;
        self.cashflow.schedule_orphans = None;
        self.cashflow.schedule_today_dup = None;
        self.cashflow.pay_return = None;
        self.prune_schedules_source_filter();
        if self.cashflow.ahead_return {
            self.cashflow.ahead_return = false;
            self.set_cashflow_view(super::View::Next12Months);
            self.land_switch(tx);
        } else if self.cashflow.view != super::View::Calendar {
            self.set_cashflow_view(super::View::Schedules);
            self.land_switch(tx);
        }
    }
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    super::schedule_form_view::dialogs(s, k, layer);
}
