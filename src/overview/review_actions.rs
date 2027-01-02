//! The monthly review's state, and what its buttons do. A form opens over the page, which stays
//! where it is; a view opens its own screen, which then has a way back (`shell::toolbar`, Escape)
//! to the same month, the same place down the page and the button that was left.

use std::rc::Rc;

use rune::{Selector, TextEdit, Tx};

use crate::app::{App, Route};
use crate::cashflow::View;
use crate::model::expenses::Period;
use crate::model::monthly_review::{APART_DAYS, Balances, Ends, Item, MonthReview, NEAR_DAYS, Worth, last_complete};
use crate::model::{Date, IncomeScheduleId, ReminderId, SnapshotId};

const PAGE: &str = "overview/review/page";

/// Where the review is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum At {
    #[default]
    Closed,
    /// It is the page Overview shows.
    Open,
    /// One of its buttons opened another screen.
    Away,
}

/// The page's buttons that open something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Import,
    Bills,
    Loans,
    Income,
    Balances,
    Spending,
    Goals,
    CashFlow,
    /// Why net worth moved: its breakdown, or the balances it needs.
    Worth,
}

impl Row {
    pub fn of(item: &Item) -> Row {
        match item {
            Item::Import { .. } => Row::Import,
            Item::Bills { .. } => Row::Bills,
            Item::Loans { .. } => Row::Loans,
            Item::Income { .. } => Row::Income,
            Item::Balances(_) => Row::Balances,
            Item::Spending { .. } => Row::Spending,
            Item::Goals { .. } => Row::Goals,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Row::Import => "overview/review/import",
            Row::Bills => "overview/review/bills",
            Row::Loans => "overview/review/loans",
            Row::Income => "overview/review/income",
            Row::Balances => "overview/review/balances",
            Row::Spending => "overview/review/spending",
            Row::Goals => "overview/review/goals",
            Row::CashFlow => "overview/review/cashflow",
            Row::Worth => "overview/review/worth",
        }
    }
}

/// The one thing a button opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    // Forms, over the page.
    Reminder(ReminderId, u32),
    AddBill(Date),
    MissingLoans(Period),
    HeldIncome(IncomeScheduleId, Date),
    AddIncome(Date),
    UpdateBalances,
    /// Balances for a day gone by, typed from nothing.
    PastBalances(Date),
    EditSnapshot(SnapshotId),
    // Views, on their own screens.
    Draft,
    Reminders,
    Bills { period: Period, loans: bool },
    Income(Period),
    Schedules,
    Snapshots,
    Spending(Period),
    WhatChanged(Period),
    Goals,
    CashFlow(Period),
    Breakdown(SnapshotId, SnapshotId),
}

impl Opens {
    /// Whether there is nothing to do there in a book that can't be changed.
    pub fn changes_book(self) -> bool {
        self.is_form() || self == Opens::Draft
    }

    /// What `item` of `r` opens, and the words on its button.
    pub fn from(s: &App, r: &MonthReview, item: &Item) -> (Opens, &'static str) {
        let d = &s.data;
        match item {
            Item::Import { .. } => (Opens::Draft, "Resume"),
            Item::Bills { open, logged, .. } => match open.as_slice() {
                [(id, i)] if d.reminder(*id).is_some_and(|x| !d.reminder_matches(x, *i).is_empty()) => (Opens::Reminder(*id, *i), "Review"),
                [(id, i)] => (Opens::Reminder(*id, *i), "Log bill"),
                [] if *logged == 0 => (Opens::AddBill(r.period.to), "Add bill"),
                [] => (Opens::Bills { period: r.period, loans: false }, "Bills"),
                _ => (Opens::Reminders, "Reminders"),
            },
            Item::Loans { gaps, paid, .. } if gaps.is_empty() && *paid > 0 => (Opens::Bills { period: r.period, loans: true }, "Loan bills"),
            Item::Loans { gaps, .. } if gaps.is_empty() => (Opens::CashFlow(r.period), "Cash flow"),
            Item::Loans { .. } => (Opens::MissingLoans(r.period), "Review"),
            Item::Income { held, unrecorded, sources, .. } => match held.first() {
                Some((id, nominal)) => (Opens::HeldIncome(*id, *nominal), "Review"),
                None if *unrecorded > 0 => (Opens::Schedules, "Schedules"),
                None if sources.is_empty() => (Opens::AddIncome(r.period.to), "Add income"),
                None => (Opens::Income(r.period), "Income"),
            },
            Item::Balances(Balances::Recorded { snapshot, missing: 1.., .. }) => (Opens::EditSnapshot(*snapshot), "Edit snapshot"),
            Item::Balances(Balances::Recorded { .. } | Balances::BeforeFirst { .. }) => (Opens::Snapshots, "Snapshots"),
            Item::Balances(Balances::Missing { .. }) => (Opens::balances_for(s, r, Ends::End), "Update balances"),
            Item::Balances(Balances::SoFar { .. }) => (Opens::UpdateBalances, "Update balances"),
            Item::Spending { year_ago: None, .. } => (Opens::Spending(r.period), "Spending"),
            Item::Spending { .. } => (Opens::WhatChanged(r.period), "What changed?"),
            Item::Goals { .. } => (Opens::Goals, "Goals"),
        }
    }

    /// Update balances for the end of `r`'s month that has none (its last, of both). Today's do while
    /// they would stand for it. After that they say what is true now, so the form is for the day
    /// itself (a snapshot is the opening of its date) and offers no amounts.
    pub fn balances_for(s: &App, r: &MonthReview, missing: Ends) -> Opens {
        // Halfway through this month today's would stand for neither end.
        let halfway = !r.over && s.today.days_until(r.period.from.last_of_month().add_days(1)) < APART_DAYS;
        match missing {
            Ends::Start => Opens::PastBalances(r.period.from),
            Ends::Both if halfway => Opens::PastBalances(r.period.from),
            _ if !r.over || r.period.to.days_until(s.today) <= NEAR_DAYS => Opens::UpdateBalances,
            _ => Opens::PastBalances(r.period.to.add_days(1)),
        }
    }

    /// What is beside why net worth moved: its breakdown, or the balances it needs. While the month
    /// isn't over its end has none to record yet, and today's are offered by the row of balances.
    pub fn for_worth(s: &App, r: &MonthReview) -> Option<Opens> {
        match &r.worth {
            Worth::Between(b) => Some(Opens::Breakdown(b.from, b.to)),
            Worth::Unknown { missing: Ends::End, .. } if !r.over => None,
            Worth::Unknown { missing, .. } => s.data.active_accounts().next().map(|_| Opens::balances_for(s, r, *missing)),
        }
    }

    /// Whether it opens over the page.
    pub fn is_form(self) -> bool {
        matches!(self, Opens::Reminder(..) | Opens::AddBill(_) | Opens::MissingLoans(_) | Opens::HeldIncome(..)
            | Opens::AddIncome(_) | Opens::UpdateBalances | Opens::PastBalances(_) | Opens::EditSnapshot(_))
    }
}

/// A note being written, for the month it was opened in.
pub struct NoteDraft {
    pub month: Date,
    pub edit: TextEdit,
}

/// What a button changed on the screen it opened, as the person had it: back when that screen is left.
enum Aside {
    Compared(Option<SnapshotId>, Option<SnapshotId>),
    Reminders(crate::expenses::recurring::Filter),
    Schedules { month: Option<Date>, source: Option<String> },
}

#[derive(Default)]
pub struct State {
    pub at: At,
    /// `None`: the last month that is over.
    pub month: Option<Date>,
    pub month_menu: bool,
    pub note: Option<NoteDraft>,
    /// The button that was pressed, and whether by the keyboard: where the focus goes back to.
    left: Option<(Row, bool)>,
    /// How far down the page was: Rune forgets it once the page is gone.
    scroll: f32,
    aside: Option<Aside>,
    cache: Selector<MonthReview>,
}

impl App {
    /// The month under review.
    pub fn review_month(&self) -> Date {
        // (The clock can be put back while the page shows this month.)
        self.overview.review.month.map_or_else(|| last_complete(self.today), |m| m.min(self.today.first_of_month()))
    }

    /// The review, while it is the page on screen.
    pub fn review_shown(&self) -> Option<Date> {
        (self.route == Route::Overview && self.overview.review.at == At::Open).then(|| self.review_month())
    }

    pub(super) fn month_review(&self) -> Rc<MonthReview> {
        let month = self.review_month();
        let d = &self.data;
        // The counts are for tests, which change `data` without `App::edit`.
        let stamp = (self.data_revision, d.next_id, d.bills.len(), d.snapshots.len());
        self.overview.review.cache.get_or_compute((stamp, month, self.today), || d.month_review(month, self.today))
    }

    /// Monthly review, on the last month that is over.
    pub fn open_review(&mut self, tx: &mut Tx) {
        self.navigate(Route::Overview);
        self.recompute_import_draft();
        self.overview.review.at = At::Open;
        self.overview.review.month = Some(last_complete(self.today));
        tx.scroll_to_instant(PAGE, 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Back to Overview, and the focus to the way in.
    pub fn close_review(&mut self, tx: &mut Tx) {
        self.navigate(Route::Overview);
        tx.focus_when_shown(super::review::LINK, tx.by_keys());
        self.land_switch(tx);
    }

    pub fn show_review_month(&mut self, month: Date, tx: &mut Tx) {
        self.finish_review_note();
        self.overview.review.month_menu = false;
        self.overview.review.month = Some(month);
        tx.scroll_to_instant(PAGE, 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Finish review, or Reopen review.
    pub fn set_review_finished(&mut self, finished: bool) {
        let (month, on) = (self.review_month(), finished.then_some(self.today));
        self.edit(|d| d.set_review_finished(month, on));
    }

    pub fn open_review_note(&mut self, tx: &mut Tx) {
        self.finish_review_note();
        let month = self.review_month();
        let mut edit = TextEdit::new(self.data.reviewed_month(month).map_or("", |r| r.note.as_str()));
        edit.set_caret(edit.text.len());
        self.overview.review.note = Some(NoteDraft { month, edit });
        tx.focus_when_shown_and_reveal(super::review::NOTE, true);
    }

    /// Keeps what was typed in the note and closes it: from Done and Escape, and whenever the page,
    /// the month or the book is left (`App::finish_forecast_inputs`).
    pub(crate) fn finish_review_note(&mut self) {
        let Some(n) = self.overview.review.note.take() else { return };
        if n.edit.text.trim() != self.data.reviewed_month(n.month).map_or("", |r| r.note.as_str()) {
            self.edit(|d| d.set_review_note(n.month, &n.edit.text));
        }
    }

    pub fn close_review_note(&mut self, tx: &mut Tx) {
        self.finish_review_note();
        tx.focus_when_shown(super::review::EDIT_NOTE, tx.by_keys());
    }

    /// Opens what `row` is for.
    pub fn open_from_review(&mut self, row: Row, opens: Opens, tx: &mut Tx) {
        let ring = tx.by_keys();
        let month = self.review_month();
        match opens {
            Opens::Reminder(id, i) => self.log_reminder_bill(id, i, tx),
            Opens::AddBill(on) => {
                self.expenses.form = Some(crate::expenses::BillForm::new(on, None));
                tx.focus_when_shown(crate::expenses::FIRST_FIELD, true);
            }
            Opens::MissingLoans(period) => {
                // Cash flow's review covers its own dates: these, until it closes (`poll_review`).
                self.show_receipts_for(period);
                self.cashflow.review = Some(month);
            }
            Opens::HeldIncome(schedule, nominal) => self.open_pending_match_in_place(schedule, nominal),
            Opens::AddIncome(on) => {
                self.open_receipt_form(tx);
                if let Some(f) = &mut self.cashflow.form { f.date = crate::ui::DateDraft::new(on); }
            }
            Opens::UpdateBalances => self.open_update_balances(None),
            Opens::PastBalances(on) => self.open_past_balances(on),
            Opens::EditSnapshot(id) => self.open_update_balances(Some(id)),
            Opens::Draft => {
                // All of it: a list chosen there before may have none of these.
                self.import.filter = Default::default();
                self.open_import_from_goto();
            }
            Opens::Reminders => {
                super::month::open_reminders(self, tx);
                // The open ones, whichever list was chosen there before.
                let was = std::mem::take(&mut self.expenses.reminder_filter);
                self.overview.review.aside = Some(Aside::Reminders(was));
            }
            Opens::Bills { period, loans } => self.show_bills_for(period, loans, tx),
            Opens::Income(period) => {
                self.navigate(Route::CashFlow);
                self.show_receipts_for(period);
            }
            Opens::Schedules => {
                self.navigate(Route::CashFlow);
                self.set_cashflow_view(View::Schedules);
                let (month, source) = (self.cashflow.schedules_month.take(), self.cashflow.schedules_source.take());
                self.overview.review.aside = Some(Aside::Schedules { month, source });
            }
            Opens::Snapshots => {
                self.navigate(Route::NetWorth);
                self.set_networth_tab(if self.data.snapshots.is_empty() { Default::default() } else { crate::networth::Tab::Snapshots }, tx);
                self.networth.history_view = crate::networth::HistoryView::Snapshots;
            }
            Opens::Spending(period) | Opens::WhatChanged(period) => {
                // Over this month, with the filters of Expenses set aside until it is left.
                self.navigate(Route::Expenses);
                self.start_drill(None, period);
                if matches!(opens, Opens::WhatChanged(_)) { self.expenses.view = crate::expenses::View::WhatChanged; }
                self.prune_what_changed_state();
                tx.scroll_to_instant("expenses/page", 0.0, 0.0);
            }
            Opens::Goals => {
                self.navigate(Route::Projections);
                self.set_projections_view(crate::projections::View::Goals);
            }
            Opens::CashFlow(period) => {
                self.navigate(Route::CashFlow);
                self.show_receipts_for(period);
                self.cashflow.view = View::Months;
            }
            Opens::Breakdown(from, to) => {
                self.navigate(Route::NetWorth);
                self.overview.review.aside = Some(Aside::Compared(self.networth.compare.from, self.networth.compare.to));
                self.open_change_breakdown(from, to, tx);
            }
        }
        self.overview.review.left = Some((row, ring));
        if !opens.is_form() {
            self.overview.review.at = At::Away;
            tx.read_scroll_offset(PAGE, |s: &mut App, at, _| if let Some(at) = at { s.overview.review.scroll = at.offset[1]; });
        }
        self.land_switch(tx);
    }

    fn put_back(&mut self) {
        match self.overview.review.aside.take() {
            Some(Aside::Compared(from, to)) => (self.networth.compare.from, self.networth.compare.to) = (from, to),
            Some(Aside::Reminders(filter)) => self.expenses.reminder_filter = filter,
            Some(Aside::Schedules { month, source }) => {
                // (A month opened there since has its own way back to the filters, which are none.)
                self.cashflow.schedules_drill = None;
                (self.cashflow.schedules_month, self.cashflow.schedules_source) = (month, source);
            }
            None => {}
        }
    }

    /// Back from a screen the review opened.
    pub fn return_to_review(&mut self, tx: &mut Tx) {
        // (Ends what the button started there: a month's bills, its dates, the import's page.)
        self.navigate(Route::Overview);
        self.put_back();
        self.recompute_import_draft();
        self.overview.review.at = At::Open;
        if let Some((_, ring)) = &mut self.overview.review.left { *ring = tx.by_keys(); }
        tx.scroll_to_instant(PAGE, 0.0, self.overview.review.scroll);
        self.land_switch(tx);
    }

    /// Whether another screen has the way back to the review.
    pub fn review_waits(&self) -> bool {
        self.overview.review.at == At::Away && self.route != Route::Overview
    }

    /// Forgets the review, from the sidebar, the menu or Go to: those go where they say.
    pub fn leave_review(&mut self) {
        self.finish_review_note();
        self.put_back();
        self.overview.review.at = At::Closed;
        self.overview.review.left = None;
    }

    /// From `poll`: once the page shows again without a form over it, the focus goes back to the
    /// button that was pressed, or to the first one when its row has gone.
    pub fn poll_review(&mut self, tx: &mut Tx) -> bool {
        if self.review_shown().is_none() || self.overview.review.left.is_none() || crate::menu::dialog_open(self) {
            return false;
        }
        let Some((row, ring)) = self.overview.review.left.take() else { return false };
        if row == Row::Loans {
            self.set_cashflow_view(View::Months);
        }
        let review = self.month_review();
        let rows: Vec<Row> = review.items.iter().map(Row::of).collect();
        let stays = match row {
            Row::CashFlow => true,
            Row::Worth => Opens::for_worth(self, &review).is_some(),
            row => rows.contains(&row),
        };
        let key = if stays { row.key() } else { rows.first().map_or(Row::CashFlow.key(), |r| r.key()) };
        tx.focus_when_shown(key, ring);
        true
    }
}
