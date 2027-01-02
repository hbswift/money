//! Switching is instant (the owner's call, December 2026: "i dont want any animation or
//! transition animation. it should be instant").
//!
//! Rune animates a commit that input caused: an element that appears fades in (0.3 s), one
//! that goes fades out (0.24 s), what moves springs to its new place and colours ease (a
//! segmented control's thumb slides). A switch of screen, of a page inside one or of a view
//! is applied instead as `Tx::instant()` applies a change: everything lands in the next
//! frame. Rune has no switch that turns only switches' motion off for a part of the window
//! (`El::time_scale` speeds up everything under it, and `El::instant_changes` lands the
//! container's own layout, sidebar motion and period changes too), so every switch lands
//! its own commit:
//!
//! - [`Shown`] is what a switch changes: the screen, the book, the page inside a screen, its
//!   view, tab, person or grouping. [`App::land_switch`] compares it with what was last shown
//!   and, when it changed, makes the commit instant.
//! - **Every handler that can change [`Shown`] lands its own commit**: wrap a press handler
//!   in [`switching`], or end any other handler with `s.land_switch(tx)`. The poll that follows
//!   a handler can't be relied on: Rune commits a handler's change before it routes the next
//!   queued input event (a key or modifier let go in the same frame), ahead of the poll.
//! - [`PickNow`]: every `SegmentedControl` (a view switch, a tab, a scope, a choice in a
//!   form) picks with `on_pick_now`, which ends its handler with `tx.instant()`. clippy
//!   refuses a plain `on_pick` (`clippy.toml`).
//! - `main`'s poll still lands what changed [`Shown`] without a handler (a store's reply:
//!   another book, the lock screen). A switch it finds *before* `App::poll` runs was left by a
//!   handler that didn't land it: it is landed all the same and counted in `App::unlanded`,
//!   which the tests (`instant_tests.rs`) keep at 0 after real clicks and keys.
//!
//! Left as they were: dialogs, menus, popovers and toasts opening and closing, the sidebar's
//! collapse, hover and press feedback, scrolling, and a period, year, filter, search or sort
//! chosen for the same page (the owner's to decide).

use rune::Tx;
use rune_kit::SegmentedControl;

use crate::app::{App, Route};
use crate::model::{AccountId, GoalId, PersonId, ScenarioId};

/// What a page switch changes: which screen, book (or lock screen, or newer-Money page), page
/// inside a screen, view, tab, person or grouping is on screen. A period, year, filter,
/// search or sort chosen for the same page is not in it: that changes the page's content, and
/// keeps its motion (the owner's to decide).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    plain: Plain,
    book: Option<String>,
    holding: Option<String>,
    payee: Option<String>,
}

/// The parts of [`Shown`] that are copied, not allocated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Plain {
    route: Option<Route>,
    hide_amounts: bool,
    review: Option<crate::model::Date>,
    locked: bool,
    newer: bool,
    account: Option<AccountId>,
    networth_tab: crate::networth::Tab,
    accounts_view: crate::networth::AccountsView,
    saved_view: crate::networth::SavedView,
    history_view: crate::networth::HistoryView,
    milestones_hidden: bool,
    overview_page: Option<crate::networth::OverviewPage>,
    holding_kind: Option<crate::model::portfolio::KindKey>,
    holdings_by: crate::model::portfolio::By,
    cost_view: bool,
    expenses: crate::expenses::View,
    recurring_page: crate::expenses::RecurringPage,
    what_changed_unit: crate::model::spending_change::ChangeUnit,
    trends_mode: crate::model::spending_trend::TrendMode,
    import_open: bool,
    import_view: crate::import::ImportView,
    expenses_flow: bool,
    expenses_flow_overflow: bool,
    expenses_flow_scope: crate::model::expenses::Scope,
    lower: crate::expenses::Lower,
    cashflow_view: crate::cashflow::View,
    cashflow_review: bool,
    cashflow_schedules_drill: bool,
    projections: crate::projections::View,
    life_shows: crate::projections::life::Shows,
    forecast: Option<crate::model::SavedForecastId>,
    forecast_date: Option<crate::model::SnapshotId>,
    forecast_difference: bool,
    forecast_assumptions: bool,
    by_year: bool,
    scenario: Option<ScenarioId>,
    goal: Option<GoalId>,
    person: Option<PersonId>,
    backups: bool,
}

impl App {
    fn plain_shown(&self) -> Plain {
        let account = self.networth.account.filter(|id| self.data.account(*id).is_some());
        let in_flow = self.route == Route::Expenses && self.expenses.view == crate::expenses::View::Spending && self.expenses.flow.on;
        Plain {
            route: Some(self.route),
            hide_amounts: self.hide_amounts,
            review: self.review_shown(),
            locked: self.books.locked.is_some(),
            newer: self.books.newer.is_some(),
            // What is effectively shown: an account's page only while the account exists (its
            // page goes when it is deleted, the id left as it was), the person Pay shows.
            account,
            networth_tab: self.networth.tab,
            accounts_view: if self.networth.tab == crate::networth::Tab::Accounts {
                self.networth.accounts_view
            } else {
                Default::default()
            },
            saved_view: if self.networth.tab == crate::networth::Tab::Saved {
                self.networth.saved_view
            } else {
                Default::default()
            },
            history_view: if self.networth.tab == crate::networth::Tab::Snapshots { self.networth.history_view } else { Default::default() },
            milestones_hidden: self.networth.milestones.hidden,
            overview_page: self.networth.overview_page,
            holding_kind: self.networth.portfolio.kind.filter(|_| {
                self.route == Route::NetWorth
                    && self.networth.tab == crate::networth::Tab::Holdings
                    && !self.data.snapshots.is_empty()
                    && account.is_none()
                    && self.networth.portfolio.group.is_none()
                    && self.data.has_portfolio()
            }),
            holdings_by: self.networth.portfolio.by,
            cost_view: self.networth.cost_view,
            expenses: self.expenses.view,
            recurring_page: if self.route == Route::Expenses && self.expenses.view == crate::expenses::View::Recurring {
                self.expenses.subscriptions.page
            } else {
                Default::default()
            },
            what_changed_unit: if self.route == Route::Expenses && self.expenses.view == crate::expenses::View::WhatChanged {
                self.expenses.what_changed.unit
            } else {
                Default::default()
            },
            trends_mode: if self.route == Route::Expenses && self.expenses.view == crate::expenses::View::Trends {
                self.expenses.trends.mode
            } else {
                Default::default()
            },
            import_open: self.route == Route::Expenses && self.import.open && self.has_import_draft(),
            import_view: self.import.view,
            expenses_flow: in_flow,
            expenses_flow_overflow: in_flow && self.expenses.flow.overflow,
            expenses_flow_scope: if in_flow {
                self.expenses.scope
            } else {
                crate::model::expenses::Scope::All
            },
            lower: self.expenses.lower,
            cashflow_view: self.cashflow.view,
            cashflow_review: self.cashflow.review_batch.is_some(),
            cashflow_schedules_drill: self.cashflow.schedules_drill.is_some(),
            projections: self.projections.view,
            life_shows: self.projections.life.shows,
            forecast: self.shown_forecast().map(|f| f.id),
            forecast_date: self.projections.saved.picked,
            forecast_difference: self.projections.saved.difference,
            forecast_assumptions: self.projections.saved.assumptions,
            by_year: self.projections.by_year,
            // The scenario whose assumptions are shown, not the stored choice: with none chosen
            // the Expected one shows, and choosing or renaming that same one switches nothing.
            scenario: self.edited_scenario().map(|sc| sc.id),
            goal: self.projections.goals.open,
            person: crate::pay::shown(self).map(|p| p.id),
            backups: self.backups.page,
        }
    }

    /// Whether the screen, a page inside it, its view, tab, person or grouping changed since
    /// the last call (`main`'s poll, and the shortcut and sidebar handlers, then make the
    /// frame's commit instant). The first call (the first frame's poll) only records what is
    /// shown. Allocates nothing unless something changed.
    pub fn page_switched(&mut self) -> bool {
        let plain = self.plain_shown();
        let book = self.book.as_deref();
        let holding = self.networth.portfolio.group.as_deref();
        let payee = self.expenses.payee.as_deref();
        let seeded = self.shown.is_some();
        if let Some(was) = &self.shown
            && plain == was.plain
            && book == was.book.as_deref()
            && holding == was.holding.as_deref()
            && payee == was.payee.as_deref()
        {
            return false;
        }
        self.shown = Some(Shown { plain, book: book.map(str::to_owned), holding: holding.map(str::to_owned), payee: payee.map(str::to_owned) });
        // The first call only learns what the first frame shows: nothing was switched.
        seeded
    }

    /// For a handler that may switch what is shown: makes its own commit instant when it did
    /// (see the module header; [`switching`] wraps a press handler in it).
    pub fn land_switch(&mut self, tx: &mut Tx) {
        if self.page_switched() {
            tx.instant();
        }
    }
}

/// A press handler that may switch what is shown, landing its own commit
/// ([`App::land_switch`] after it): `.on_press(switching(move |s, _| s.open_account(id)))`.
pub fn switching(f: impl Fn(&mut App, &mut Tx) + Clone + 'static) -> impl Fn(&mut App, &mut Tx) + Clone + 'static {
    move |s: &mut App, tx: &mut Tx| {
        f(s, tx);
        s.land_switch(tx);
    }
}

/// `SegmentedControl::on_pick` whose change lands at once (no sliding thumb, no fades), and
/// whose switch, when it makes one, is counted as landed.
pub trait PickNow {
    fn on_pick_now(self, f: impl Fn(&mut App, usize, &mut Tx) + Clone + 'static) -> Self;
}

impl PickNow for SegmentedControl {
    #[allow(clippy::disallowed_methods)]
    fn on_pick_now(self, f: impl Fn(&mut App, usize, &mut Tx) + Clone + 'static) -> Self {
        self.on_pick(move |s: &mut App, i: usize, tx: &mut Tx| {
            f(s, i, tx);
            s.page_switched();
            tx.instant();
        })
    }
}

#[cfg(test)]
#[path = "instant_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "instant_more_tests.rs"]
mod more_tests;
