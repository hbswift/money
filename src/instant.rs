//! Switching is instant (the owner's call, December 2026: "i dont want any animation or
//! transition animation. it should be instant").
//!
//! Rune animates a commit that input caused: an element that appears fades in (0.3 s), one
//! that goes fades out (0.24 s), what moves springs to its new place and colours ease (a
//! segmented control's thumb slides). A switch of screen, of a page inside one or of a view
//! is applied instead as `Tx::instant()` applies a change: everything lands in the next
//! frame. Two ways cover every switch:
//!
//! - [`Shown`]: the screen, the page inside it and its view, compared by `main`'s poll after
//!   every handler (`App::page_switched`). Whatever changed it (the sidebar, ⌘1–⌘7, a menu
//!   command, a row opening an account's page, "‹ Net worth", Show bill…), the poll that
//!   follows the handler in the same frame makes its commit instant.
//! - [`PickNow`]: every `SegmentedControl` (a view switch, a tab, a scope, a choice in a
//!   form) picks with `on_pick_now`, which ends its handler with `tx.instant()`. clippy
//!   refuses a plain `on_pick` (`clippy.toml`).
//!
//! Left as they were: dialogs, menus, popovers and toasts opening and closing, the sidebar's
//! collapse, hover and press feedback, scrolling.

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
    locked: bool,
    newer: bool,
    account: Option<AccountId>,
    networth_tab: crate::networth::Tab,
    holding_kind: Option<crate::model::portfolio::KindKey>,
    holdings_by: crate::model::portfolio::By,
    cost_view: bool,
    expenses: crate::expenses::View,
    grid_tab: bool,
    payees_tab: bool,
    cashflow_income: bool,
    projections: crate::projections::View,
    by_year: bool,
    scenario: Option<ScenarioId>,
    goal: Option<GoalId>,
    person: Option<PersonId>,
    backups: bool,
}

impl App {
    fn plain_shown(&self) -> Plain {
        Plain {
            route: Some(self.route),
            locked: self.books.locked.is_some(),
            newer: self.books.newer.is_some(),
            account: self.networth.account,
            networth_tab: self.networth.tab,
            holding_kind: self.networth.portfolio.kind,
            holdings_by: self.networth.portfolio.by,
            cost_view: self.networth.cost_view,
            expenses: self.expenses.view,
            grid_tab: self.expenses.grid_tab,
            payees_tab: self.expenses.payees_tab,
            cashflow_income: self.cashflow.income,
            projections: self.projections.view,
            by_year: self.projections.by_year,
            scenario: self.projections.selected,
            goal: self.projections.goals.open,
            person: self.pay.person,
            backups: self.backups.page,
        }
    }

    /// Whether the screen, a page inside it, its view, tab, person or grouping changed since
    /// the last call (`main`'s poll, and the shortcut and sidebar handlers, then make the
    /// frame's commit instant). Allocates nothing unless something changed.
    pub fn page_switched(&mut self) -> bool {
        let plain = self.plain_shown();
        let book = self.book.as_deref();
        let holding = self.networth.portfolio.group.as_deref();
        let payee = self.expenses.payee.as_deref();
        let was = &self.shown;
        if plain == was.plain && book == was.book.as_deref() && holding == was.holding.as_deref() && payee == was.payee.as_deref() {
            return false;
        }
        self.shown = Shown { plain, book: book.map(str::to_owned), holding: holding.map(str::to_owned), payee: payee.map(str::to_owned) };
        true
    }

    /// For a handler that may switch what is shown: makes its own commit instant when it did.
    /// Rune commits a handler's change before the next queued key event (a key's release, the
    /// next key) is routed, which can come before the poll's check: the shortcuts, the menu
    /// commands and the sidebar settle it themselves (`menu::run`, `shell::nav_row`).
    pub fn land_switch(&mut self, tx: &mut Tx) {
        if self.page_switched() {
            tx.instant();
        }
    }
}

/// `SegmentedControl::on_pick` whose change lands at once (no sliding thumb, no fades).
pub trait PickNow {
    fn on_pick_now<S: 'static>(self, f: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static) -> Self;
}

impl PickNow for SegmentedControl {
    #[allow(clippy::disallowed_methods)]
    fn on_pick_now<S: 'static>(self, f: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static) -> Self {
        self.on_pick(move |s: &mut S, i: usize, tx: &mut Tx| {
            f(s, i, tx);
            tx.instant();
        })
    }
}

#[cfg(test)]
#[path = "instant_tests.rs"]
mod tests;
