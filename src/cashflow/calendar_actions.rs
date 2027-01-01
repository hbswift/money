//! Session-only state, month navigation, selection, and review actions for Cash flow › Calendar.

use std::cell::Cell;
use std::rc::Rc;

use rune::{El, Tx, col, row};
use rune_kit::{Field, Kit, Select, SelectOption, SelectState};

use super::payment_dialog::ChooseMonthForm;
use crate::app::App;
use crate::model::cashflow_calendar::{CalendarFilter, CalendarMonth, EntryId};
use crate::model::schedules::ExceptionUndo;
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
    /// In-place Undo strip after changing a scheduled payment from Calendar.
    pub undo: Option<ExceptionUndo>,
    /// Quiet status message (e.g. refund or debt edit leaving/reopening a reminder).
    pub status: Option<String>,
    /// True while focus sits inside the dated list (via `on_focus_within_change` on `list-rows`).
    pub(crate) list_focused: bool,
    /// Laid-out grid cell height when side-by-side (`None` when stacked -> fixed 260 pt list cap).
    pub(crate) list_cell_h: Cell<Option<f32>>,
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

    fn effective_list_max_h(&self, target_weeks: usize) -> f32 {
        match self.cashflow.calendar.list_cell_h.get() {
            Some(ch) if ch > 0.0 => ch * target_weeks.max(4) as f32,
            _ => 260.0,
        }
    }

    fn scroll_list_index(&self, idx: usize, filtered: &[&crate::model::cashflow_calendar::CalendarEntry], target_weeks: usize, tx: &mut Tx) {
        let max_list_h = self.effective_list_max_h(target_weeks);
        let row_h = super::calendar_list::list_row_height(filtered, self.today);
        let visible = ((max_list_h / row_h).floor() as usize).max(4);
        let view_h = row_h * filtered.len().min(visible) as f32;
        let max_scroll = (filtered.len() as f32 * row_h - view_h).max(0.0);
        let y = (idx as f32 * row_h - (view_h - row_h) * 0.5).clamp(0.0, max_scroll);
        tx.scroll_to_y("cashflow/calendar/list-scroll", y);
    }

    /// Scrolls the dated list so `date` (or the month's default date) sits inside the viewport.
    /// Computes viewport height from the *target* month's week count so cross-month jumps
    /// (`6->5`, `5->4`) never clamp against the previous month's taller grid.
    /// When `reset_if_missing` is false (selecting an empty day in the same month), keeps the
    /// current scroll position instead of jumping back to the top.
    pub fn scroll_calendar_list_to(&self, date: Option<Date>, reset_if_missing: bool, tx: &mut Tx) {
        let cal = self.calendar_data();
        let filter = self.cashflow.calendar.filter;
        let filtered = cal.filtered(filter);
        if filtered.is_empty() {
            tx.scroll_to_y("cashflow/calendar/list-scroll", 0.0);
            return;
        }
        let target_date = date.or_else(|| cal.default_date(filter));
        let idx = match target_date {
            Some(d) => match filtered.iter().position(|e| e.date == d) {
                Some(i) => i,
                None if !reset_if_missing => return,
                None => filtered.iter().position(|e| e.date >= d).unwrap_or(filtered.len() - 1),
            },
            None => 0,
        };
        self.scroll_list_index(idx, &filtered, cal.weeks.len(), tx);
    }

    /// Aligns the dated list to the currently resolved selection (preserved across tab switches,
    /// falling back to `default_date` on first entry).
    pub fn align_calendar_list(&self, tx: &mut Tx) {
        let cal = self.calendar_data();
        let (sel_date, _) = resolve_selection(&cal, &self.cashflow.calendar);
        self.scroll_calendar_list_to(sel_date, true, tx);
    }

    /// Selects, scrolls to, and focuses a newly recorded reminder bill when acting from Calendar
    /// (`Log bill` or `Use this bill`), preserving keyboard ring state via `tx.by_keys()`.
    pub fn focus_recorded_calendar_bill(&mut self, bill: crate::model::BillId, tx: Option<&mut Tx>) {
        if self.route != crate::app::Route::CashFlow || self.cashflow.view != super::View::Calendar {
            return;
        }
        let Some(date) = self.data.bill(bill).map(|b| b.date) else { return };
        if (date.year(), date.month()) == self.calendar_month() {
            let entry = EntryId::RecordedBill(bill);
            self.cashflow.calendar.selected_date = Some(date);
            self.cashflow.calendar.selected_entry = Some(entry);
            if let Some(tx) = tx {
                self.scroll_calendar_list_to(Some(date), true, tx);
                let ring = tx.by_keys();
                tx.focus_when_shown(format!("cashflow/calendar/entry-{}", entry.key_suffix()), ring);
            }
        } else {
            self.cashflow.calendar.selected_entry = None;
            if let Some(tx) = tx
                && tx.by_keys()
                && let Some(d) = self.cashflow.calendar.selected_date
            {
                tx.focus_when_shown(format!("cashflow/calendar/day-{}", d.iso()), true);
            }
        }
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

    /// Navigates Calendar to `(year, month)` and aligns the dated list's scroll position.
    pub fn set_calendar_month_tx(&mut self, year: i32, month: u32, date: Option<Date>, tx: &mut Tx) {
        self.set_calendar_month(year, month, date);
        self.scroll_calendar_list_to(date, true, tx);
    }

    /// Moves Calendar forward or backward by `delta` calendar months within years 1..=9999.
    pub fn step_calendar_month(&mut self, delta: i64, tx: &mut Tx) {
        let (y, m) = self.calendar_month();
        let Some(first) = Date::new(y, m, 1) else { return };
        let Some(next) = first.checked_shift_months(delta, 1, false) else { return };
        self.set_calendar_month_tx(next.year(), next.month(), None, tx);
    }

    /// Jumps Calendar to `today`'s month, highlights `today`, and resumes tracking day rollovers.
    pub fn go_calendar_today(&mut self, tx: &mut Tx) {
        let today = self.today;
        let ui = &mut self.cashflow.calendar;
        ui.month = None;
        ui.month_menu = false;
        ui.selected_date = Some(today);
        ui.selected_entry = None;
        self.scroll_calendar_list_to(Some(today), true, tx);
    }

    /// Changes the Calendar filter (`All`, `Income`, `Bills`) without pinning an unpinned month.
    pub fn set_calendar_filter(&mut self, filter: CalendarFilter) {
        let ui = &mut self.cashflow.calendar;
        ui.filter = filter;
        ui.selected_entry = None;
    }

    /// Changes the Calendar filter and realigns the dated list's scroll position.
    pub fn set_calendar_filter_tx(&mut self, filter: CalendarFilter, tx: &mut Tx) {
        self.set_calendar_filter(filter);
        let date = self.cashflow.calendar.selected_date;
        self.scroll_calendar_list_to(date, true, tx);
    }

    /// Selects a date from the grid, crossing months if needed, and scrolls the dated list to
    /// that date's first entry (revealing the list on stacked narrow screens).
    pub fn select_calendar_date(&mut self, date: Date, reveal_list: bool, tx: &mut Tx) {
        let active = self.calendar_month();
        let crossed = (date.year(), date.month()) != active;
        let ui = &mut self.cashflow.calendar;
        if crossed {
            ui.month = Some((date.year(), date.month()));
        }
        ui.month_menu = false;
        ui.selected_date = Some(date);
        ui.selected_entry = None;
        let filter = ui.filter;
        self.scroll_calendar_list_to(Some(date), crossed, tx);
        if reveal_list && !self.calendar_data().entries_on(date, filter).is_empty() {
            tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/list");
            tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/list-head");
        }
    }

    /// Moves focus and selection across the calendar grid via keyboard arrows, crossing month
    /// and year boundaries seamlessly and keeping the target day cell visible and focused.
    pub fn arrow_calendar_date(&mut self, next: Date, tx: &mut Tx) {
        self.select_calendar_date(next, false, tx);
        let key = format!("cashflow/calendar/day-{}", next.iso());
        tx.scroll_into_view_in("cashflow/page", key.clone());
        tx.focus_when_shown(key, true);
        tx.instant();
    }

    /// Selects an entry in the dated list and highlights its date in the grid.
    pub fn select_calendar_entry(&mut self, id: EntryId, date: Date) {
        let active = self.calendar_month();
        let ui = &mut self.cashflow.calendar;
        if (date.year(), date.month()) != active {
            ui.month = Some((date.year(), date.month()));
        }
        ui.selected_date = Some(date);
        ui.selected_entry = Some(id);
    }

    /// Moves keyboard focus from the listbox entry point onto the active list row, scrolling
    /// it into view even if the user scrolled it out of the virtualized viewport.
    pub fn focus_calendar_list(&mut self, tx: &mut Tx) {
        let cal = self.calendar_data();
        let filter = self.cashflow.calendar.filter;
        let filtered = cal.filtered(filter);
        if filtered.is_empty() {
            return;
        }
        let (sel_date, sel_entry) = resolve_selection(&cal, &self.cashflow.calendar);
        let idx = sel_entry
            .and_then(|id| filtered.iter().position(|e| e.id == id))
            .or_else(|| {
                sel_date.map(|d| {
                    filtered
                        .iter()
                        .position(|e| e.date == d)
                        .or_else(|| filtered.iter().position(|e| e.date >= d))
                        .unwrap_or(filtered.len() - 1)
                })
            })
            .unwrap_or(0);
        let entry = filtered[idx];
        let key = format!("cashflow/calendar/entry-{}", entry.id.key_suffix());
        self.scroll_list_index(idx, &filtered, cal.weeks.len(), tx);
        tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/list");
        tx.focus_when_shown(key, true);
    }

    /// Steps keyboard selection in the virtualized dated list, scrolling the target row into
    /// view in both the list and page scrollers so it mounts, is visible, and receives focus.
    #[allow(clippy::too_many_arguments)]
    pub fn step_calendar_entry(
        &mut self,
        id: EntryId,
        date: Date,
        index: usize,
        row_h: f32,
        visible: usize,
        total: usize,
        tx: &mut Tx,
    ) {
        self.select_calendar_entry(id, date);
        let view_h = row_h * total.min(visible.max(1)) as f32;
        let max_scroll = (total as f32 * row_h - view_h).max(0.0);
        let y = (index as f32 * row_h - (view_h - row_h) * 0.5).clamp(0.0, max_scroll);
        let key = format!("cashflow/calendar/entry-{}", id.key_suffix());
        tx.scroll_to_y("cashflow/calendar/list-scroll", y);
        tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/list");
        tx.scroll_into_view_in("cashflow/page", key.clone());
        tx.focus_when_shown(key, true);
    }

    /// Undoes the most recent single-payment change made from Calendar.
    pub fn undo_calendar_exception(&mut self, tx: &mut Tx) {
        if self.read_only() {
            return;
        }
        let Some(undo) = self.cashflow.calendar.undo.take() else { return };
        let today = self.today;
        let mut trial = self.data.clone();
        if !trial.undo_occurrence_exception(&undo, today) {
            return;
        }
        self.edit(|d| d.undo_occurrence_exception(&undo, today));
        let date = undo.previous.as_ref().map_or(undo.nominal, |e| e.effective_date());
        let active = self.calendar_month();
        if (date.year(), date.month()) == active {
            self.cashflow.calendar.selected_date = Some(date);
            self.cashflow.calendar.selected_entry = Some(EntryId::UpcomingIncome {
                schedule: undo.schedule,
                nominal: undo.nominal,
            });
            self.scroll_calendar_list_to(Some(date), true, tx);
        }
    }

    /// Jumps Calendar to a scheduled payment that was moved into another month.
    pub fn show_calendar_moved_payment(
        &mut self,
        target_date: Date,
        schedule: IncomeScheduleId,
        nominal: Date,
        tx: &mut Tx,
    ) {
        self.cashflow.calendar.month = Some((target_date.year(), target_date.month()));
        if self.cashflow.calendar.filter == CalendarFilter::Bills {
            self.cashflow.calendar.filter = CalendarFilter::All;
        }
        self.cashflow.calendar.selected_date = Some(target_date);
        self.cashflow.calendar.selected_entry = Some(EntryId::UpcomingIncome { schedule, nominal });
        if let Some(u) = &mut self.cashflow.calendar.undo {
            u.moved_to = None;
        }
        self.scroll_calendar_list_to(Some(target_date), true, tx);
        tx.instant();
    }

    /// Opens the existing receipt, schedule, or bill review dialog for `id`, pinning the active
    /// month, date, and entry so closing the dialog returns to the exact same Calendar view.
    pub fn open_calendar_entry(&mut self, id: EntryId, date: Date, tx: &mut Tx) {
        self.select_calendar_entry(id, date);
        self.cashflow.calendar.status = None;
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
        .submit("Show month", |s: &mut App, tx: &mut Tx| {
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
            s.set_calendar_month_tx(first.year(), first.month(), None, tx);
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.calendar.choose_month = None)
        .build(k, layer);
}
