//! Cash flow (B2 + recurring income schedules & next 12 months): what arrived against what
//! was spent, month by month; the receipts themselves; recurring income schedules with
//! upcoming occurrences; and the next 12 months forecast against one monthly spending figure.
//!
//! Its own screen, fourth in the sidebar (View › Cash Flow ⌘4), with five views in the fixed
//! row under the toolbar: By month, Income, Schedules, Calendar, Next 12 months.
//!
//! Keys are `cashflow/…`.

pub mod ahead;
mod ahead_table;
pub mod calendar;
pub mod calendar_actions;
mod calendar_grid;
mod calendar_list;
pub mod due;
mod income;
mod loans;
mod months;
pub mod payment_dialog;
mod receipt_form;
pub mod schedule_confirms;
pub mod schedule_form;
mod schedule_form_extras;
mod schedule_form_view;
pub mod schedules_view;
mod upcoming_list;
mod upcoming_rows;
pub mod scenes;
pub mod scenes_calendar;
pub mod scenes_schedules;
mod source_input;
#[cfg(test)]
mod calendar_tests;
#[cfg(test)]
mod calendar_more_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod period_tests;
#[cfg(test)]
mod loan_tests;
#[cfg(test)]
mod schedules_tests;
#[cfg(test)]
mod pay_link_tests;
#[cfg(test)]
mod ahead_tests;

use rune::{Cx, El, Tx, row};
use rune_kit::{Kit, Menu, MenuItem, SegmentedControl, SelectState};

use crate::app::{App, Route, Scene};
use crate::instant::PickNow;
use crate::model::expenses::Period;
use crate::model::income::DuplicateMatch;
use crate::model::periods::{Choice, range_words};
use crate::model::schedules::ExceptionUndo;
use crate::model::{Date, IncomeScheduleId, Money, PersonId, ReceiptId};
use crate::ui::{AmountDraft, Screen, TopBar, buttons, icons, page_gapped};

pub use receipt_form::ReceiptForm;

/// Cash flow's five views in the fixed tab row under the toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    #[default]
    Months,
    Income,
    Schedules,
    Calendar,
    Next12Months,
}

impl View {
    pub fn index(self) -> usize {
        match self {
            View::Months => 0,
            View::Income => 1,
            View::Schedules => 2,
            View::Calendar => 3,
            View::Next12Months => 4,
        }
    }

    pub fn from_index(i: usize) -> View {
        match i {
            1 => View::Income,
            2 => View::Schedules,
            3 => View::Calendar,
            4 => View::Next12Months,
            _ => View::Months,
        }
    }
}

/// Income filters set aside while reviewing a batch of just-recorded scheduled payments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewSaved {
    pub period: Option<Choice>,
    pub source: Option<String>,
    pub drill: Option<IncomeDrill>,
}

/// Schedules filters set aside when drilling into a single month from Next 12 months.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchedulesDrill {
    pub month: Date,
    pub prev_month: Option<Date>,
    pub prev_source: Option<String>,
    pub ahead_page: usize,
}

/// Cash flow's transient view state (session-only; cleared on book switch, lock or close).
#[derive(Default)]
pub struct Ui {
    /// Active tab in Cash flow.
    pub view: View,
    /// A receipt just added on a date the period shown leaves out (B2 workflow 6).
    pub outside: Option<ReceiptId>,
    /// Cash flow's own period (By month and Income); `None` follows the current year.
    pub period: Option<Choice>,
    pub period_menu: bool,
    pub dates: Option<crate::expenses::period::DatesForm>,
    pub last_dates: Option<Period>,
    /// The receipt form, while open.
    pub form: Option<ReceiptForm>,
    /// The kit may call the date edit lens on blur after Return closed the form.
    closed_date: crate::ui::DateDraft,
    /// The receipt waiting for delete confirmation.
    pub delete: Option<ReceiptId>,
    /// A receipt the form would record again: waiting for confirmation (95 / 121 / B2).
    pub duplicate: Option<DuplicateMatch>,
    /// The Income list's source filter (B9's key) and its menu.
    pub source: Option<String>,
    pub source_menu: SelectState,
    /// The month detail (78), by its first day.
    pub month: Option<Date>,
    /// The months review (68), by month, and its picker.
    pub review: Option<Date>,
    pub review_menu: SelectState,
    /// Loans without linked bills (B2: several loans with nothing linked, Review loans).
    pub review_loans: bool,
    /// The Income list oldest first (its Date header toggles; newest first to start).
    pub oldest_first: bool,
    /// Link a bill (71): the debt and the month.
    pub link: Option<loans::LinkDialog>,
    /// The first month the compact By month table shows, counted back from the newest.
    pub page: usize,
    /// A month's receipts opened from its detail (B2 workflow 2): a temporary date chip over
    /// the Income list, with the period and source it set aside.
    pub drill: Option<IncomeDrill>,

    // ---- Recurring income schedules & review ----
    /// Quiet inline status strip for recently recorded scheduled payments (89, 90).
    pub recorded_notice: Option<due::RecordedNotice>,
    /// Active batch review of just-recorded payments on Income (91).
    pub review_batch: Option<Vec<ReceiptId>>,
    /// Filters saved when entering `review_batch`.
    pub review_saved: Option<ReviewSaved>,
    /// One-line announcement after deleting the last entry in a review batch.
    pub review_empty_status: Option<String>,
    /// New / Edit income schedule dialog (84–88, 97, 106, 114).
    pub schedule_form: Option<schedule_form::ScheduleForm>,
    /// Delete schedule confirmation (108).
    pub schedule_delete: Option<IncomeScheduleId>,
    /// Confirm dropping orphaned future exceptions when editing a schedule (107).
    pub schedule_orphans: Option<schedule_form::OrphanConfirm>,
    /// Confirm creating a schedule due today when a manual entry already exists today (96).
    pub schedule_today_dup: Option<schedule_form::TodayDuplicate>,
    /// Review held pending matches chronologically.
    pub pending_review: Option<schedule_form::PendingReview>,
    /// Change one upcoming payment dialog (102, 105, 117).
    pub change_payment: Option<schedules_view::ChangePaymentForm>,
    /// Schedules' upcoming month filter (`None` = All dates; `Some(first_of_month)`).
    pub schedules_month: Option<Date>,
    pub schedules_month_menu: SelectState,
    /// Custom month picker dialog (`Choose month…`).
    pub schedules_choose_month: Option<schedules_view::ChooseMonthForm>,
    /// Schedules' upcoming source filter (`None` = All sources; `Some(payees::key)`).
    pub schedules_source: Option<String>,
    pub schedules_source_menu: SelectState,
    /// Month drill from Next 12 months into Schedules (101, 103, 104).
    pub schedules_drill: Option<SchedulesDrill>,
    /// Most recent single-payment change or skip undo bar (103, 104).
    pub schedules_undo: Option<ExceptionUndo>,
    /// Number of 12-month blocks loaded for "All dates" in Upcoming payments (default 0 -> 1 block).
    pub schedules_blocks: usize,
    /// Returning to Pay on Cancel when `Schedule in Cash flow` was opened from Pay (83).
    pub pay_return: Option<PersonId>,
    /// Returning to Next 12 months when `New schedule` was opened from its empty state (113).
    pub ahead_return: bool,

    // ---- Next 12 months ----
    /// Active spending draft while editing Monthly spending (None = follows committed/average).
    pub ahead_draft: Option<AmountDraft>,
    /// Whether the user has actually edited `ahead_draft` since focus (pristine focus never
    /// overrides the book's trailing average).
    pub ahead_draft_dirty: bool,
    /// Last valid committed custom spending override in this session (None = average mode).
    pub ahead_custom: Option<Money>,
    /// `About monthly spending` popover open state (110).
    pub ahead_info_open: bool,
    /// Compact 6-month page index (0 = first 6 months, 1 = last 6 months).
    pub ahead_page: usize,
    /// Last drilled month in Next 12 months (for restoring focus on return).
    pub ahead_focus_month: Option<Date>,
    /// Cached keyed receipt sources (`(key, display)`), newest first.
    pub(crate) sources_cache: rune::Selector<Vec<(String, String)>>,
    /// Cached `(SpendingHistory, base Forecast with spending=None)` for Next 12 months.
    pub(crate) ahead_cache: rune::Selector<(crate::model::forecast::SpendingHistory, Result<crate::model::forecast::Forecast, crate::model::forecast::ForecastError>)>,
    /// Calendar view state (month, filter, selection, month menu, cache).
    pub calendar: calendar_actions::CalendarUi,
}

/// The Income list's temporary dates, and what they set aside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomeDrill {
    pub span: Period,
    pub period: Option<Choice>,
    pub source: Option<String>,
}

pub const SCENES: &[Scene] = scenes::SCENES;

impl Ui {
    /// The period chosen (a month's dates while its receipts are drilled into).
    pub fn choice(&self, today: Date) -> Choice {
        if let Some(d) = &self.drill {
            return Choice::Dates(d.span);
        }
        self.period.unwrap_or(Choice::Year(today.year()))
    }
}

impl App {
    /// Cash flow's dates: the period chosen, never past today.
    pub fn cashflow_span(&self) -> Period {
        let p = self.cashflow.choice(self.today).resolve(self.today);
        Period { from: p.from, to: p.to.min(self.today) }
    }

    /// The dates chosen as they are named: Cash flow's dates, or the chosen dates themselves
    /// when they haven't arrived yet (never a range that ends before it starts).
    pub fn cashflow_named_span(&self) -> Period {
        let span = self.cashflow_span();
        if span.from > span.to { self.cashflow.choice(self.today).resolve(self.today) } else { span }
    }

    pub fn set_cashflow_period(&mut self, choice: Choice) {
        // A period chosen ends a drill (and is kept).
        self.cashflow.drill = None;
        self.cashflow.outside = None;
        self.cashflow.period = Some(choice);
        self.cashflow.period_menu = false;
        self.cashflow.page = 0;
    }

    /// Switches Cash flow's view tab cleanly, ending temporary review/drill states as required.
    pub fn set_cashflow_view(&mut self, next: View) {
        if next != View::Income {
            // End any recorded-batch review BEFORE ending Income drill so a drill saved prior
            // to entering review isn't restored after `end_income_drill` ran.
            if self.cashflow.review_batch.is_some() {
                self.end_recorded_review(None);
            }
            self.end_income_drill();
            self.cashflow.review_empty_status = None;
        }
        if next != View::Schedules {
            self.cashflow.schedules_undo = None;
            if let Some(d) = self.cashflow.schedules_drill.take() {
                self.cashflow.schedules_month = d.prev_month;
                self.cashflow.schedules_source = d.prev_source;
            }
        }
        if next != View::Calendar {
            self.cashflow.calendar.undo = None;
            self.cashflow.calendar.status = None;
            self.cashflow.calendar.list_focused = false;
            self.cashflow.calendar.list_cell_h.set(None);
        }
        self.cashflow.view = next;
    }

    /// Opens Cash flow › Schedules with a new schedule draft prefilled from Pay (window 83).
    pub fn open_schedule_from_pay(&mut self, person: PersonId, tx: &mut Tx) {
        if self.read_only() {
            return;
        }
        let Some(p) = self.data.pay.people.iter().find(|p| p.id == person) else { return };
        if !self.hide_amounts && self.data.payday_take_home(p, self.today).filter(|m| m.is_positive()).is_none() {
            return;
        }
        self.route = Route::CashFlow;
        self.set_cashflow_view(View::Schedules);
        self.cashflow.pay_return = Some(person);
        self.cashflow.ahead_return = false;
        self.open_new_schedule_from_pay(person, tx);
    }
}

/// The period picker: "Cash flow period, {selection}".
fn picker(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let ui = &s.cashflow;
    let choice = ui.choice(s.today);
    let label = choice.label();
    let trigger = crate::expenses::period::trigger(k, &label, |s: &mut App, _: &mut Tx| {
        s.cashflow.period_menu = !s.cashflow.period_menu;
    })
        .key("cashflow/period-button")
        .label(format!("Cash flow period, {label}")).help(range_words(s.cashflow_named_span()));
    let mut m = Menu::new("cashflow/period").trigger(trigger).open(ui.period_menu).min_width(217.0).max_width(217.0)
        .focus_return("cashflow/period-button")
        .on_close(|s: &mut App| s.cashflow.period_menu = false);
    if ui.period_menu {
        let mut years: Vec<i32> = s.data.bill_years(s.today);
        years.extend(s.data.receipts.iter().map(|r| r.date.year()));
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        m = m.group_label("Calendar years");
        for y in years {
            m = m.item(MenuItem::new(y.to_string()).key(format!("cashflow/period-{y}")).checked(choice == Choice::Year(y))
                .on_select(move |s: &mut App| s.set_cashflow_period(Choice::Year(y))));
        }
        m = m.separator().group_label("Through today")
            .item(MenuItem::new("Last 12 months").key("cashflow/period-last-12").checked(choice == Choice::Last12)
                .on_select(|s: &mut App| s.set_cashflow_period(Choice::Last12)))
            .separator()
            .item(MenuItem::new("Last 12 full months").key("cashflow/period-full-months").checked(choice == Choice::Last12Full)
                .on_select(|s: &mut App| s.set_cashflow_period(Choice::Last12Full)))
            .item(MenuItem::new("Choose dates\u{2026}").key("cashflow/period-dates").checked(matches!(choice, Choice::Dates(_)))
                .on_select(|s: &mut App| s.open_cashflow_dates()));
    }
    m.build(k, layer)
}

/// Link a bill, the months review, the income form and a held payment's choice, for the screens that
/// open them (Saved vs grew, the Overview and its monthly review).
pub fn shared_dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    [loans::dialogs as fn(&App, &Kit, &mut Vec<El>), receipt_form::dialogs, schedule_confirms::dialogs].iter().for_each(|d| d(s, k, layer));
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    receipt_form::dialogs(s, k, layer);
    loans::dialogs(s, k, layer);
    schedule_form::dialogs(s, k, layer);
    schedules_view::dialogs(s, k, layer);
    calendar_actions::choose_month_dialog(s, k, layer);
    if !loans::editing_from_review(s) {
        months::detail_dialog(s, k, layer);
    }
    months::dates_dialog(s, k, layer);

    let tab_labels = &["By month", "Income", "Schedules", "Calendar", "Next 12 months"];
    let tabs = SegmentedControl::new(tab_labels, Some(s.cashflow.view.index()))
        .label("Cash flow view").as_tabs().scrolls(false)
        .width(Some(crate::ui::theme::segments_width(k, tab_labels)))
        .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| {
            let next = View::from_index(i);
            s.set_cashflow_view(next);
            if next == View::Calendar {
                s.align_calendar_list(tx);
            }
        })
        .build(&crate::ui::theme::segments(k)).key("cashflow/view");

    let mut header = TopBar::new("Cash flow")
        .fixed_row(crate::ui::view_row("cashflow/view-row", tabs, None));

    let show_period = matches!(s.cashflow.view, View::Months | View::Income) && s.cashflow.review_batch.is_none();
    if show_period {
        header = header.context(picker(s, k, layer));
    } else if s.cashflow.view == View::Calendar && s.data.calendar_has_sources() {
        header = header.context(calendar::month_context(s, k, layer));
    }

    match s.cashflow.view {
        View::Months | View::Income => {
            let add_bill = buttons::secondary("Add bill").icon(&icons::PLUS)
                .on_press(|s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
                .build(k).key("cashflow/add-bill");
            header = header.action(add_bill);
            let empty = s.cashflow.review_batch.is_none()
                && s.data.receipts.iter().all(|r| !s.cashflow_span().contains(r.date));
            if !empty {
                header = header.action(buttons::primary("Add income").icon(&icons::PLUS)
                    .on_press(|s: &mut App, tx: &mut Tx| s.open_receipt_form(tx))
                    .build(k).key("cashflow/add-income"));
            }
        }
        View::Schedules => {
            if !s.data.income_schedules.is_empty() {
                header = header.action(buttons::primary("New schedule").icon(&icons::PLUS)
                    .on_press(|s: &mut App, tx: &mut Tx| s.open_new_schedule(tx))
                    .build(k).key("cashflow/schedules/new"));
            }
        }
        View::Calendar => {}
        View::Next12Months => {
            if !s.data.income_schedules.is_empty() {
                let btn = rune_kit::Button::new("View schedules").variant(rune_kit::ButtonVariant::Neutral)
                    .icon(&icons::CALENDAR)
                    .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| {
                        s.cashflow.schedules_month = None;
                        s.cashflow.schedules_source = None;
                        s.cashflow.schedules_drill = None;
                        s.set_cashflow_view(View::Schedules);
                    }))
                    .build(k).key("cashflow/ahead/view-schedules");
                header = header.action(btn);
            }
        }
    }

    let layout = crate::ui::Layout::new(s, cx);
    let width = layout.width;
    let compact = width < 682.0;
    let schedules_compact = width < 880.0;
    let mut sections = match s.cashflow.view {
        View::Months => months::page(s, k, layout, compact),
        View::Income => income::page(s, cx, k, layer, layout, compact),
        View::Schedules => schedules_view::page(s, k, layer, schedules_compact),
        View::Calendar => calendar::page(s, k, layout, compact),
        View::Next12Months => ahead::page(s, k, layer, layout, compact),
    };
    if matches!(s.cashflow.view, View::Months | View::Income) && s.cashflow.outside.is_some() {
        sections.insert(0, row().key("cashflow/outside").w_full().gap(8.0).items_center().role("status")
            .child(rune::text("Income added outside this period.").font(k.ty.ui).color(k.c.text_muted))
            .child(buttons::section_action("Show entry").on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| s.show_outside_receipt(tx))).build(k).key("cashflow/outside/show"))
            .child(buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.cashflow.outside = None).build(k).key("cashflow/outside/dismiss")));
    }
    let gap = match s.cashflow.view {
        View::Next12Months => if compact { 8.0 } else { 12.0 },
        View::Schedules if compact => 8.0,
        _ if compact => 12.0,
        _ => crate::ui::theme::SECTION_GAP,
    };
    if layout.wide() && matches!(s.cashflow.view, View::Months | View::Calendar | View::Next12Months) {
        header.over(layout.page(k, "cashflow", layout.gap(), sections))
    } else {
        header.over(page_gapped(k, layout, "cashflow", gap, sections))
    }
}

impl App {
    /// Show entry: Income on the receipt's calendar year, every source, the row in view.
    pub fn show_outside_receipt(&mut self, tx: &mut Tx) {
        let Some(id) = self.cashflow.outside.take() else { return };
        let Some(year) = self.data.receipt(id).map(|r| r.date.year()) else { return };
        self.cashflow.drill = None;
        self.cashflow.review_batch = None;
        self.cashflow.review_saved = None;
        self.cashflow.period = Some(Choice::Year(year));
        self.cashflow.source = None;
        self.cashflow.view = View::Income;
        tx.scroll_center_in_instant("cashflow/page", format!("cashflow/receipt-{id}"));
        // The list builds only the rows in view: the focus lands once the row is shown.
        tx.focus_when_shown(format!("cashflow/receipt-{id}"), false);
    }

    /// Opens a specific receipt on Income (e.g., from a stale single-payment edit).
    pub fn show_receipt_in_income(&mut self, id: ReceiptId, tx: &mut Tx) {
        let Some(year) = self.data.receipt(id).map(|r| r.date.year()) else { return };
        self.route = Route::CashFlow;
        self.set_cashflow_view(View::Income);
        self.cashflow.drill = None;
        self.cashflow.review_batch = None;
        self.cashflow.review_saved = None;
        self.cashflow.period = Some(Choice::Year(year));
        self.cashflow.source = None;
        tx.scroll_center_in_instant("cashflow/page", format!("cashflow/receipt-{id}"));
        tx.focus_when_shown(format!("cashflow/receipt-{id}"), false);
    }
}

impl Ui {
    /// A dialog of Cash flow's is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.form.is_some()
            || self.delete.is_some()
            || self.dates.is_some()
            || self.month.is_some()
            || self.review.is_some()
            || self.review_loans
            || self.link.is_some()
            || self.schedule_form.is_some()
            || self.schedule_delete.is_some()
            || self.schedule_orphans.is_some()
            || self.schedule_today_dup.is_some()
            || self.pending_review.is_some()
            || self.change_payment.is_some()
            || self.schedules_choose_month.is_some()
            || self.calendar.choose_month.is_some()
    }
}
