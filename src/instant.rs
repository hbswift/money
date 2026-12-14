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
use crate::model::{AccountId, GoalId};

/// What a page switch changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    route: Option<Route>,
    book: Option<String>,
    account: Option<AccountId>,
    networth_tab: crate::networth::Tab,
    holding: Option<String>,
    holding_kind: Option<crate::model::portfolio::KindKey>,
    expenses: crate::expenses::View,
    cashflow_income: bool,
    projections: crate::projections::View,
    goal: Option<GoalId>,
    backups: bool,
}

impl App {
    fn shown_now(&self) -> Shown {
        Shown {
            route: Some(self.route),
            book: self.book.clone(),
            account: self.networth.account,
            networth_tab: self.networth.tab,
            holding: self.networth.portfolio.group.clone(),
            holding_kind: self.networth.portfolio.kind,
            expenses: self.expenses.view,
            cashflow_income: self.cashflow.income,
            projections: self.projections.view,
            goal: self.projections.goals.open,
            backups: self.backups.page,
        }
    }

    /// Whether the screen, a page inside it or its view changed since the last call (`main`'s
    /// poll then makes the frame's commit instant).
    pub fn page_switched(&mut self) -> bool {
        let now = self.shown_now();
        if now == self.shown {
            return false;
        }
        self.shown = now;
        true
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
