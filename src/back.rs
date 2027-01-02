//! Escape goes back (the owner's call, 21 December 2026): each press undoes exactly one thing
//! on the screen it is pressed on.
//!
//! **Where it runs.** The window's key handler (`shell::on_key`, `AppSpec::on_key`), the last
//! step of Rune's key routing: a menu, a popover, a list of suggestions and a field being
//! edited have each had the key by then and kept their own Escape. With nothing focused Rune
//! asks the window *before* an open dialog, so [`on_escape`] checks for one itself
//! (`menu::dialog_open`, which also covers no book, a locked one and a book job under way).
//!
//! **A field, a page's search included:** Escape leaves the field (putting its old value back
//! where it did before) and keeps what was typed; the next press clears the search.
//!
//! **The order** ([`App::back_step`]), only ever what the page shows now:
//!
//! 1. what narrows the list in front, narrowest first: on Spending the bill or payee search,
//!    the payee, the category, then the tags (they narrow the whole page); on Recurring bills
//!    the payee search, the reminder status or the archived subscriptions; on Cash flow the income or the scheduled source;
//! 2. what brought the person there: a budget's bills or a Cash flow month's, a month's
//!    receipts, the just recorded payments, a month opened from Next 12 months. Each ends as
//!    its own chip or back button ends it and puts back what it set aside. Whatever a drill
//!    itself chose (a budget's category, linked loan bills only) goes with it.
//!    The milestones a press on Net worth's chart chose are let go the same way;
//! 3. a page over a tab, by its own back button: an account, a holding, a page under Net
//!    worth › Overview, a goal, what a saved forecast assumed, Backups, the monthly review (its note first,
//!    which is kept). (A filter behind such a page waits until it is seen.)
//! 4. a screen the monthly review opened: back to the review, straight from the month's bills, the month's
//!    income or the import that it opened (after the import's open card).
//!
//! With none of those it does nothing. It never changes the screen, tab, view, period, scope or
//! horizon (except back to where a drill started, as the drill's own button does), and never
//! touches anything typed. Every step calls the method its chip or button calls, and only
//! navigates, so it works in a newer Money's read-only book.

use rune::{Key, KeyEvent, Mods, Tx};

use crate::app::{App, Route};
use crate::networth::{OverviewPage, Tab};

/// The one thing a press of Escape would undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    BillSearch,
    PayeeSearch,
    Payee,
    Category,
    FlowOverflow,
    FlowUtilities,
    Tags,
    TrendsReturn,
    SpendingDrill,
    ImportMultiSelect,
    ImportDetail,
    ImportBucket,
    ImportAccount,
    ImportReview,
    ReminderSearch,
    ReminderStatus,
    SubscriptionList,
    IncomeSource,
    IncomeDrill,
    RecordedReview,
    ScheduleSource,
    ScheduleDrill,
    ScheduleMonth,
    CalendarFilter,
    Account,
    FreshnessFilter,
    ChangeParts,
    Milestones,
    Holding,
    OverviewPage,
    HoldingKind,
    Goal,
    ForecastAssumptions,
    ForecastGroups,
    Backups,
    ReviewNote,
    /// Back to the monthly review from a screen it opened.
    ReturnToReview,
    Review,
}

/// The window's Escape. Returns whether the key was used.
pub fn on_escape(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Escape || ev.mods != Mods::default() || tx.text_focused() || crate::menu::dialog_open(s) {
        return false;
    }
    let Some(step) = s.back_step() else { return false };
    // Once a press: a held Escape goes back once.
    if !tx.key_repeat() {
        s.go_back(step, tx);
        // What it lands is instant, a switch or not, and counted as landed.
        s.page_switched();
        tx.instant();
    }
    true
}

impl App {
    /// What Escape would undo on the page as it is shown, if anything.
    pub fn back_step(&self) -> Option<Step> {
        let step = self.page_step();
        // What the review itself opened goes back to it in one press.
        // (A category's bills were opened from Budgets since, and go back there.)
        let opened = match step {
            None | Some(Step::IncomeDrill | Step::ImportReview) => true,
            Some(Step::SpendingDrill) => self.expenses.drill.as_ref().is_some_and(|d| d.category.is_none()),
            Some(_) => false,
        };
        if self.review_waits() && opened { Some(Step::ReturnToReview) } else { step }
    }

    fn page_step(&self) -> Option<Step> {
        match self.route {
            Route::NetWorth => self.networth_step(),
            Route::Expenses => self.expenses_step(),
            Route::CashFlow => self.cashflow_step(),
            Route::Projections => {
                let ui = &self.projections;
                if ui.view == crate::projections::View::Saved {
                    let page = ui.saved.assumptions && self.shown_forecast().is_some();
                    return if page { Some(Step::ForecastAssumptions) } else { self.forecast_groups_open().then_some(Step::ForecastGroups) };
                }
                let goal = ui.goals.open.filter(|_| ui.view == crate::projections::View::Goals);
                goal.and_then(|id| self.data.goal(id)).map(|_| Step::Goal)
            }
            Route::Settings => self.backups.page.then_some(Step::Backups),
            Route::Overview if self.review_shown().is_some() => {
                let writing = self.overview.review.note.as_ref().is_some_and(|n| n.month == self.review_month());
                Some(if writing { Step::ReviewNote } else { Step::Review })
            }
            Route::Overview | Route::Pay | Route::Retirement | Route::Widgets => None,
        }
    }

    /// The pages over Net worth's tabs, in the order `networth::view` looks for them.
    fn networth_step(&self) -> Option<Step> {
        let ui = &self.networth;
        if ui.account.is_some_and(|id| self.data.account(id).is_some()) {
            return Some(Step::Account);
        }
        if let Some(key) = &ui.portfolio.group
            && self.data.portfolio(crate::model::portfolio::By::Holding, None).groups.iter().any(|g| g.key == *key)
        {
            return Some(Step::Holding);
        }
        if crate::networth::milestones::any_chosen(self) {
            return Some(Step::Milestones);
        }
        if self.data.snapshots.is_empty() {
            return None;
        }
        let page = ui.overview_page.is_some_and(|p| match p {
            OverviewPage::Class(c) => !self.data.class_contributors(c).is_empty(),
            OverviewPage::Tier(_) | OverviewPage::Review => true,
        });
        if page {
            return Some(Step::OverviewPage);
        }
        if crate::networth::freshness::filter_shown(self) {
            return Some(Step::FreshnessFilter);
        }
        if crate::networth::change::has_open_parts(self) {
            return Some(Step::ChangeParts);
        }
        (ui.tab == Tab::Holdings && ui.portfolio.kind.is_some() && self.data.has_portfolio()).then_some(Step::HoldingKind)
    }

    fn import_step(&self) -> Option<Step> {
        let ui = &self.import;
        if ui.view == crate::import::ImportView::Transactions && self.selected_import_rows().len() > 1 {
            return Some(Step::ImportMultiSelect);
        }
        if ui.detail_open && ui.selected.is_some() {
            return Some(Step::ImportDetail);
        }
        if ui.filter.bucket.is_some() {
            return Some(Step::ImportBucket);
        }
        if ui.filter.account.is_some() {
            return Some(Step::ImportAccount);
        }
        Some(Step::ImportReview)
    }

    fn expenses_step(&self) -> Option<Step> {
        if self.import.open && self.has_import_draft() {
            return self.import_step();
        }
        use crate::expenses::{View, recurring::Filter};
        let ui = &self.expenses;
        match ui.view {
            View::Spending => self.spending_step(),
            View::Budgets => None,
            View::Recurring if ui.subscriptions.page == crate::expenses::RecurringPage::Subscriptions => {
                (ui.subscriptions.shown(&self.subscriptions()).0 != Default::default()).then_some(Step::SubscriptionList)
            }
            // The payee search is over the bills to repeat: with no bill it isn't there.
            View::Recurring if self.data.reminders.is_empty() => (!ui.suggest_search.text.is_empty() && !self.data.bills.is_empty()).then_some(Step::ReminderSearch),
            View::Recurring => (ui.reminder_filter != Filter::Active).then_some(Step::ReminderStatus),
            View::WhatChanged => (ui.tags.is_active() && !self.data.bills.is_empty()).then_some(Step::Tags),
            View::Trends => {
                if ui.trends.return_to.is_some() {
                    Some(Step::TrendsReturn)
                } else {
                    (ui.tags.is_active() && !self.data.bills.is_empty()).then_some(Step::Tags)
                }
            }
        }
    }

    fn spending_step(&self) -> Option<Step> {
        let ui = &self.expenses;
        // The list and its filters show only over dates with a bill (`expenses::spending`).
        let listed = {
            let tagged = ui.tags.is_active().then(|| self.data.tagged(&ui.tags));
            let d = tagged.as_ref().unwrap_or(&self.data);
            d.has_bills(d.window(ui.choice(self.today), self.today).full, ui.scope)
        };
        let bills = ui.lower == crate::expenses::Lower::Bills;
        let drilled = ui.drill.as_ref().and_then(|d| d.category);
        let steps = [
            (Step::BillSearch, listed && bills && !ui.search.text.is_empty()),
            (Step::PayeeSearch, listed && ui.lower == crate::expenses::Lower::Payees && !ui.payee_search.text.is_empty()),
            (Step::Payee, listed && bills && ui.payee.is_some()),
            (Step::Category, listed && ui.lower != crate::expenses::Lower::Grid && ui.category.is_some() && ui.category != drilled),
            (Step::FlowOverflow, listed && self.flow_overflow_shown()),
            (Step::FlowUtilities, ui.flow.on && ui.flow.utilities_drill.is_some() && ui.scope == crate::model::expenses::Scope::Utilities),
            (Step::Tags, ui.tags.is_active() && !self.data.bills.is_empty()),
            (Step::SpendingDrill, ui.drill.is_some()),
        ];
        steps.into_iter().find(|(_, on)| *on).map(|(step, _)| step)
    }

    fn cashflow_step(&self) -> Option<Step> {
        use crate::cashflow::View;
        let ui = &self.cashflow;
        match ui.view {
            View::Months | View::Next12Months => None,
            View::Income if ui.review_batch.is_some() => Some(Step::RecordedReview),
            View::Income => {
                let span = self.cashflow_span();
                if ui.source.is_some() && self.data.receipts.iter().any(|r| span.contains(r.date)) {
                    Some(Step::IncomeSource)
                } else {
                    ui.drill.is_some().then_some(Step::IncomeDrill)
                }
            }
            // No schedules, or every one ended: no list and no filters, only a drill's way back.
            View::Schedules if self.data.income_schedules.is_empty() || self.schedules_ended() => ui.schedules_drill.is_some().then_some(Step::ScheduleDrill),
            View::Schedules if ui.schedules_source.is_some() => Some(Step::ScheduleSource),
            View::Schedules if ui.schedules_drill.is_some() => Some(Step::ScheduleDrill),
            View::Schedules => ui.schedules_month.is_some().then_some(Step::ScheduleMonth),
            View::Calendar => (ui.calendar.filter != crate::model::cashflow_calendar::CalendarFilter::All
                && self.data.calendar_has_sources())
                .then_some(Step::CalendarFilter),
        }
    }

    /// Does `step` as the page's own chip, clear button or back button does.
    fn go_back(&mut self, step: Step, tx: &mut Tx) {
        match step {
            Step::BillSearch => self.clear_bill_search(),
            Step::PayeeSearch => self.reset_payee_search(),
            Step::Payee => self.clear_payee(),
            Step::Category => self.escape_bill_category(tx),
            Step::FlowOverflow => self.close_flow_overflow(tx),
            Step::FlowUtilities => self.leave_flow_utilities(tx),
            Step::Tags => self.clear_tag_filter(),
            Step::TrendsReturn => self.return_from_trend(tx),
            Step::SpendingDrill => self.leave_drill(tx),
            Step::ImportMultiSelect => self.clear_import_multi_select(),
            Step::ImportDetail => self.close_import_detail(),
            Step::ImportBucket => {
                self.flush_typed_import_tags();
                self.import.filter.bucket = None;
                self.sync_import_selection();
            }
            Step::ImportAccount => {
                self.flush_typed_import_tags();
                self.import.filter.account = None;
                self.sync_import_selection();
            }
            Step::ImportReview => self.leave_import_draft(),
            Step::ReminderSearch => self.expenses.suggest_search = Default::default(),
            Step::ReminderStatus => self.expenses.reminder_filter = Default::default(),
            Step::SubscriptionList => self.expenses.subscriptions.listed = Default::default(),
            Step::IncomeSource => self.show_all_income_sources(),
            Step::IncomeDrill => self.end_income_drill(),
            Step::RecordedReview => self.end_recorded_review(None),
            Step::ScheduleSource => self.show_all_schedule_sources(),
            Step::ScheduleDrill => self.return_to_ahead(tx),
            Step::ScheduleMonth => self.show_all_schedule_dates(),
            Step::CalendarFilter => self.set_calendar_filter_tx(crate::model::cashflow_calendar::CalendarFilter::All, tx),
            Step::Account => self.close_account(),
            Step::FreshnessFilter => self.clear_freshness_filter(),
            Step::ChangeParts => self.close_change_parts(),
            Step::Milestones => self.networth.milestones.chosen.clear(),
            Step::Holding => self.close_holding_group(),
            Step::OverviewPage => self.close_overview_page(),
            Step::HoldingKind => self.clear_holding_kind(),
            Step::Goal => self.close_goal(),
            Step::ForecastAssumptions => self.close_forecast_assumptions(),
            Step::ForecastGroups => self.projections.saved.open.clear(),
            Step::Backups => self.close_backups(),
            Step::ReviewNote => self.close_review_note(tx),
            Step::ReturnToReview => self.return_to_review(tx),
            Step::Review => self.close_review(tx),
        }
    }
}

#[cfg(test)]
#[path = "back_tests.rs"]
mod tests;
