//! Session-only state, month navigation, selection, and review actions for Cash flow › Calendar.

use std::rc::Rc;

use rune::{El, Tx, col, row};
use rune_kit::{Field, Kit, Select, SelectOption, SelectState};

use super::payment_dialog::ChooseMonthForm;
use crate::app::App;
use crate::model::cashflow_calendar::{CalendarFilter, CalendarMonth, EntryId};
use crate::model::{Date, IncomeScheduleId, ReminderId};
use crate::ui::{FormDialog, LabeledInput, TextDraft};

/// Transient view state for Cash flow › Calendar (never saved in the book).
#[derive(Default)]
pub struct CalendarUi {
    /// Viewed `(year, month)`. `None` follows `app.today`'s current month.
    pub month: Option<(i32, u32)>,
    /// Active filter: All / Income / Bills.
    pub filter: CalendarFilter,
    /// Explicitly chosen or pinned date.
    pub selected_date: Option<Date>,
    /// Explicitly chosen entry in the dated list.
    pub selected_entry: Option<EntryId>,
    /// Toolbar month dropdown menu open state (closed by `App::close_menus`).
    pub month_menu: bool,
    /// Custom month picker dialog (`Choose month…`).
    pub choose_month: Option<ChooseMonthForm>,
    /// Cached month derivation keyed on `(data_revision, today, year, month)`.
    pub(crate) cache: rune::Selector<CalendarMonth>,
}

/// Resolves the effective highlighted date and targeted entry against the current month and filter.
/// Prunes stale entry/date pins gracefully when records change, move, or get filtered out.
pub fn resolve_selection(cal: &CalendarMonth, ui: &CalendarUi) -> (Option<Date>, Option<EntryId>) {
    let filtered = cal.filtered(ui.filter);
    if let Some(id) = ui.selected_entry
        && let Some(entry) = filtered.iter().find(|e| e.id == id)
    {
        return (Some(entry.date), Some(entry.id));
    }
    if let Some(d) = ui.selected_date
        && d.year() == cal.year
        && d.month() == cal.month
    {
        let on_day: Vec<_> = filtered.iter().filter(|e| e.date == d).collect();
        let sole = (on_day.len() == 1).then(|| on_day[0].id);
        return (Some(d), sole);
    }
    if let Some(d) = cal.default_date(ui.filter) {
        let on_day: Vec<_> = filtered.iter().filter(|e| e.date == d).collect();
        let sole = (on_day.len() == 1).then(|| on_day[0].id);
        return (Some(d), sole);
    }
    (None, None)
}

impl App {
    /// Active `(year, month)` shown by Cash flow › Calendar (`today`'s month by default).
    pub fn calendar_month(&self) -> (i32, u32) {
        self.cashflow.calendar.month.unwrap_or((self.today.year(), self.today.month()))
    }

    /// Cached derivation for the active Calendar month (zero scans on idle/hover/selection frames).
    pub fn calendar_data(&self) -> Rc<CalendarMonth> {
        let (year, month) = self.calendar_month();
        self.cashflow.calendar.cache.get_or_compute(
            (self.data_revision, self.today, year, month),
            || self.data.cashflow_calendar(year, month, self.today),
        )
    }

    /// Navigates Calendar to `(year, month)`, optionally selecting `date`. Never mutates data.
    pub fn set_calendar_month(&mut self, year: i32, month: u32, date: Option<Date>) {
        if Date::new(year, month, 1).is_none() {
            return;
        }
        let ui = &mut self.cashflow.calendar;
        ui.month = Some((year, month));
        ui.month_menu = false;
        ui.selected_date = date;
        ui.selected_entry = None;
    }

    /// Moves Calendar forward or backward by `delta` calendar months within years 1..=9999.
    pub fn step_calendar_month(&mut self, delta: i64) {
        let (y, m) = self.calendar_month();
        let Some(first) = Date::new(y, m, 1) else { return };
        let Some(next) = first.checked_shift_months(delta, 1, false) else { return };
        self.set_calendar_month(next.year(), next.month(), None);
    }

    /// Jumps Calendar to `today`'s month and highlights `today`.
    pub fn go_calendar_today(&mut self) {
        let today = self.today;
        self.set_calendar_month(today.year(), today.month(), Some(today));
    }

    /// Changes the Calendar filter (`All`, `Income`, `Bills`), pinning the active month.
    pub fn set_calendar_filter(&mut self, filter: CalendarFilter) {
        let (y, m) = self.calendar_month();
        let ui = &mut self.cashflow.calendar;
        ui.month = Some((y, m));
        ui.filter = filter;
        ui.selected_entry = None;
    }

    /// Selects a date from the grid, pinning the month and scrolling the dated list to that
    /// date's first entry (and revealing the list on stacked narrow screens).
    pub fn select_calendar_date(
        &mut self,
        date: Date,
        reveal_list: bool,
        row_h: f32,
        visible_rows: usize,
        tx: &mut Tx,
    ) {
        let ui = &mut self.cashflow.calendar;
        ui.month = Some((date.year(), date.month()));
        ui.month_menu = false;
        ui.selected_date = Some(date);
        ui.selected_entry = None;
        let filter = ui.filter;
        let cal = self.calendar_data();
        let filtered = cal.filtered(filter);
        if let Some(idx) = filtered.iter().position(|e| e.date == date) {
            let view_h = row_h * filtered.len().min(visible_rows.max(1)) as f32;
            let y = (idx as f32 * row_h - (view_h - row_h) * 0.5).max(0.0);
            tx.scroll_to_y("cashflow/calendar/list-scroll", y);
            if reveal_list {
                tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/list");
                tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/list-head");
            }
        }
    }

    /// Moves focus and selection across the calendar grid via keyboard arrows, crossing month
    /// and year boundaries seamlessly and landing focus on the target day cell.
    pub fn arrow_calendar_date(&mut self, next: Date, row_h: f32, visible_rows: usize, tx: &mut Tx) {
        self.select_calendar_date(next, false, row_h, visible_rows, tx);
        tx.focus_when_shown(format!("cashflow/calendar/day-{}", next.iso()), true);
        tx.instant();
    }

    /// Selects an entry in the dated list, pinning the month and highlighting its date in the grid.
    pub fn select_calendar_entry(&mut self, id: EntryId, date: Date) {
        let ui = &mut self.cashflow.calendar;
        ui.month = Some((date.year(), date.month()));
        ui.selected_date = Some(date);
        ui.selected_entry = Some(id);
    }

    /// Opens the existing receipt, schedule, or bill review dialog for `id`, pinning the active
    /// month, date, and entry so closing the dialog returns to the exact same Calendar view.
    pub fn open_calendar_entry(&mut self, id: EntryId, date: Date, tx: &mut Tx) {
        self.select_calendar_entry(id, date);
        if self.read_only() {
            return;
        }
        match id {
            EntryId::Receipt(rid) => self.open_edit_receipt(rid, tx),
            EntryId::UpcomingIncome { schedule, nominal } => self.open_change_payment(schedule, nominal, tx),
            EntryId::PendingIncome { schedule, nominal } => self.open_pending_match_in_place(schedule, nominal),
            EntryId::DueIncome { schedule, .. } => self.open_edit_schedule(schedule, tx),
            EntryId::ReminderOccurrence { reminder, occurrence } => self.log_reminder_bill(reminder, occurrence, tx),
            EntryId::RecordedBill(bid) => self.open_edit_bill_focused(bid, tx),
        }
    }

    /// Opens the underlying schedule or reminder rule editor from a calendar entry.
    pub fn open_calendar_entry_rule(
        &mut self,
        id: EntryId,
        date: Date,
        schedule: Option<IncomeScheduleId>,
        reminder: Option<ReminderId>,
        tx: &mut Tx,
    ) {
        self.select_calendar_entry(id, date);
        if self.read_only() {
            return;
        }
        if let Some(sid) = schedule {
            self.open_edit_schedule(sid, tx);
        } else if let Some(rid) = reminder {
            self.open_edit_reminder(rid, tx);
        }
    }

    /// Opens the pending-match review dialog for `(schedule, nominal)` without leaving Calendar.
    pub fn open_pending_match_in_place(&mut self, schedule: IncomeScheduleId, nominal: Date) {
        if self.read_only() {
            return;
        }
        let Some(m) = self
            .data
            .income_schedule(schedule)
            .and_then(|sc| sc.pending_matches.iter().find(|m| m.nominal == nominal))
            .cloned()
        else {
            return;
        };
        let gone = self.data.matching_receipts_on(m.date, &m.source).is_empty();
        self.cashflow.pending_review = Some(super::schedule_form::PendingReview {
            schedule,
            nominal: m.nominal,
            gone_confirm: gone,
        });
    }

    /// Opens the `Choose month` dialog for Calendar (reusing `ChooseMonthForm`).
    pub fn open_calendar_choose_month(&mut self) {
        let (y, m) = self.calendar_month();
        self.cashflow.calendar.month_menu = false;
        self.cashflow.calendar.choose_month = Some(ChooseMonthForm {
            year: y,
            month: m,
            month_menu: SelectState::default(),
            year_draft: TextDraft::new(&y.to_string()),
        });
    }
}

/// `Choose month` dialog for jumping Calendar to any month in years 1..=9999.
pub fn choose_month_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.cashflow.calendar.choose_month else { return };
    let _looking = crate::ui::edits::looking();
    let months: Vec<SelectOption> = (1u32..=12)
        .map(|m| {
            let d = Date::new(2026, m, 1).unwrap();
            SelectOption::new(m.to_string(), d.month_long())
        })
        .collect();
    let cur = f.month.to_string();
    let month_sel = Select::options("cashflow/calendar/choose-month/month", &months)
        .label("Month")
        .current(Some(&cur))
        .width(180.0)
        .open_state(&f.month_menu, |s: &mut App| {
            &mut s.cashflow.calendar.choose_month.get_or_insert_with(ChooseMonthForm::default).month_menu
        })
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            if let (Some(cm), Ok(m)) = (&mut s.cashflow.calendar.choose_month, id.parse()) {
                cm.month = m;
            }
        })
        .build(k, layer);
    let year_in = LabeledInput::new(&f.year_draft, "Year")
        .key("cashflow/calendar/choose-month/year")
        .build(k, |s: &mut App| {
            &mut s.cashflow.calendar.choose_month.get_or_insert_with(ChooseMonthForm::default).year_draft
        });
    FormDialog::new("cashflow/calendar/choose-month", "Choose month")
        .in_book(s, k)
        .width(400.0)
        .open(true)
        .only_looks()
        .field(
            row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(col().grow(1.0).w(0.0).child(Field::new().label("Month").control(month_sel).build(k)))
                .child(col().grow(1.0).w(0.0).child(year_in)),
        )
        .submit("Show month", |s: &mut App, _: &mut Tx| {
            let Some(cm) = &mut s.cashflow.calendar.choose_month else { return };
            let Ok(y) = cm.year_draft.value().parse::<i32>() else {
                cm.year_draft.error = Some("Enter a year from 1 to 9999.".into());
                return;
            };
            let Some(first) = Date::new(y, cm.month, 1).filter(|d| (1..=9999).contains(&d.year())) else {
                cm.year_draft.error = Some("Enter a year from 1 to 9999.".into());
                return;
            };
            s.cashflow.calendar.choose_month = None;
            s.set_calendar_month(first.year(), first.month(), None);
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.calendar.choose_month = None)
        .build(k, layer);
}
