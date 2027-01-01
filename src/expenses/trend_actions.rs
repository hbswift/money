//! Session-only state and `App` actions for Expenses › Trends (issue #37).

use rune::Tx;
use rune_kit::SelectState;

use crate::app::App;
use crate::model::expenses::Scope;
use crate::model::periods::Choice;
use crate::model::spending::BillSelection;
use crate::model::spending_trend::{TrendCatalog, TrendCategory, TrendMode, TrendSubject};
use crate::model::BillId;

/// Where Trends was opened from via a "See trend" link, so Back / Escape returns there with
/// its selection intact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrendReturn {
    WhatChanged,
    Spending,
}

/// Session-only view state for Expenses › Trends (never saved).
#[derive(Default)]
pub struct State {
    pub mode: TrendMode,
    pub selected_category: Option<TrendCategory>,
    pub selected_payee: Option<String>,
    /// Selected month as `(year, month 1..=12)` (stable across edits and period changes).
    pub selected_month: Option<(i32, u32)>,
    pub hover: Option<usize>,
    pub focused_month: Option<usize>,
    pub subject_menu: SelectState,
    pub return_to: Option<TrendReturn>,
}

/// Encodes a [`TrendSubject`] into a collision-free option id for the subject `Select`.
pub(super) fn subject_option_id(subject: &TrendSubject) -> String {
    match subject {
        TrendSubject::Category(TrendCategory::Utilities) => "utilities".to_owned(),
        TrendSubject::Category(TrendCategory::Category(id)) => format!("cat-{id}"),
        TrendSubject::Payee(pk) if pk.is_empty() => "blank".to_owned(),
        TrendSubject::Payee(pk) => format!("p:{pk}"),
    }
}

/// Decodes a subject `Select` option id back to a [`TrendSubject`].
pub(super) fn parse_subject_option_id(id: &str) -> Option<TrendSubject> {
    if id == "utilities" {
        return Some(TrendSubject::Category(TrendCategory::Utilities));
    }
    if let Some(rest) = id.strip_prefix("cat-") {
        return rest.parse().ok().map(|n| TrendSubject::Category(TrendCategory::Category(crate::model::CategoryId(n))));
    }
    if id == "blank" {
        return Some(TrendSubject::Payee(String::new()));
    }
    id.strip_prefix("p:").map(|pk| TrendSubject::Payee(pk.to_owned()))
}

/// Resolves the active subject for `state.mode` against `catalog`, falling back to the top
/// option if the stored choice is absent or no longer available.
pub(super) fn resolve_subject(catalog: &TrendCatalog, state: &State) -> Option<TrendSubject> {
    let options = catalog.options(state.mode);
    let stored = match state.mode {
        TrendMode::Category => state.selected_category.map(TrendSubject::Category),
        TrendMode::Payee => state.selected_payee.clone().map(TrendSubject::Payee),
    };
    if let Some(subj) = stored
        && options.iter().any(|o| o.subject == subj)
    {
        return Some(subj);
    }
    options.first().map(|o| o.subject.clone())
}

impl App {
    /// Pins `subject` into Trends' view state so edits that change spending rank never jump.
    fn pin_trend_subject(&mut self, subject: TrendSubject) {
        self.expenses.trends.mode = subject.mode();
        match subject {
            TrendSubject::Category(c) => self.expenses.trends.selected_category = Some(c),
            TrendSubject::Payee(p) => self.expenses.trends.selected_payee = Some(p),
        }
    }

    /// Switches Trends between By category and By payee.
    pub fn set_trend_mode(&mut self, mode: TrendMode, tx: &mut Tx) {
        if self.expenses.trends.mode != mode {
            self.expenses.trends.mode = mode;
            self.expenses.trends.hover = None;
            self.expenses.trends.focused_month = None;
            self.expenses.trends.subject_menu.close();
            tx.scroll_to_y("expenses/trends/bills-scroll", 0.0);
            tx.scroll_to_y("expenses/trends/breakdown-scroll", 0.0);
            self.land_switch(tx);
        }
    }

    /// Selects a specific category or payee in Trends (from the picker or a breakdown row).
    pub fn select_trend_subject(&mut self, subject: TrendSubject, scroll_top: bool, tx: &mut Tx) {
        self.pin_trend_subject(subject);
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.subject_menu.close();
        tx.scroll_to_y("expenses/trends/bills-scroll", 0.0);
        tx.scroll_to_y("expenses/trends/breakdown-scroll", 0.0);
        if scroll_top {
            tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        }
        self.land_switch(tx);
        tx.instant();
    }

    /// Selects a month bar on the trend chart, pinning both subject and month so edits keep
    /// them intact, and scrolls the month detail card into view on compact/stacked screens.
    pub fn select_trend_month(
        &mut self,
        subject: TrendSubject,
        ym: (i32, u32),
        reveal_detail: bool,
        tx: &mut Tx,
    ) {
        self.pin_trend_subject(subject);
        if self.expenses.trends.selected_month != Some(ym) {
            self.expenses.trends.selected_month = Some(ym);
            tx.scroll_to_y("expenses/trends/bills-scroll", 0.0);
            tx.instant();
        }
        if reveal_detail {
            tx.scroll_into_view_in("expenses/page", "expenses/trends/month-detail");
            tx.scroll_into_view_in("expenses/page", "expenses/trends/month-head");
        }
    }

    /// Opens Edit bill from Trends' month detail after pinning the active subject and month.
    pub fn open_trend_bill(&mut self, subject: TrendSubject, ym: (i32, u32), id: BillId, tx: &mut Tx) {
        self.pin_trend_subject(subject);
        self.expenses.trends.selected_month = Some(ym);
        self.open_edit_bill_focused(id, tx);
    }

    /// Opens Trends from What changed? for a chosen category, Utilities group, or payee,
    /// keeping the current period, scope, tags, and What changed?'s selection for return.
    pub fn open_trend_from_what_changed(&mut self, subject: TrendSubject, tx: &mut Tx) {
        self.close_menus();
        self.expenses.view = super::View::Trends;
        self.expenses.trends.return_to = Some(TrendReturn::WhatChanged);
        self.expenses.trends.selected_month = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.pin_trend_subject(subject);
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Opens Trends from Spending for a selected category or payee, keeping Spending's period,
    /// scope, tags, and active drill/filter intact on return.
    pub fn open_trend_from_spending(&mut self, subject: TrendSubject, tx: &mut Tx) {
        self.close_menus();
        self.expenses.view = super::View::Trends;
        self.expenses.trends.return_to = Some(TrendReturn::Spending);
        self.expenses.trends.selected_month = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.pin_trend_subject(subject);
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Returns from Trends to the Expenses view that opened it, keeping its selection intact.
    pub fn return_from_trend(&mut self, tx: &mut Tx) {
        let Some(origin) = self.expenses.trends.return_to.take() else { return };
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.subject_menu.close();
        self.expenses.tags_menu = false;
        self.expenses.view = match origin {
            TrendReturn::WhatChanged => super::View::WhatChanged,
            TrendReturn::Spending => super::View::Spending,
        };
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Jumps from Trends to Spending › Bills filtered to `subject`, keeping period, scope, and tags.
    pub fn view_trend_bills_in_spending(&mut self, subject: TrendSubject, tx: &mut Tx) {
        self.expenses.trends.return_to = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.subject_menu.close();
        self.expenses.view = super::View::Spending;
        self.expenses.grid_tab = false;
        self.expenses.payees_tab = false;
        self.expenses.search = rune::TextEdit::default();
        self.expenses.linked_only = false;
        self.expenses.bills.clear_selection();
        match subject {
            TrendSubject::Category(TrendCategory::Category(id)) => {
                self.expenses.category = Some(id);
                self.expenses.payee = None;
            }
            TrendSubject::Category(TrendCategory::Utilities) => {
                self.expenses.category = None;
                self.expenses.payee = None;
            }
            TrendSubject::Payee(pk) => {
                self.expenses.category = None;
                self.expenses.payee = Some(pk);
            }
        }
        self.land_switch(tx);
        super::bills::reveal_list(tx);
    }

    /// Clears stale Trends selection after edits, deletes, category/tag/scope/period changes,
    /// or imports so vanished categories, payees, or out-of-range months never linger.
    pub(crate) fn prune_trends_state(&mut self) {
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;

        // Evaluate against Trends' own period, scope, and tags even while Spending is
        // temporarily showing a budget or Cash flow drill (unless Trends itself is showing it).
        let (choice, scope, tags) = match (&self.expenses.drill, self.expenses.view) {
            (Some(d), v) if v != super::View::Trends => (
                self.expenses.period.unwrap_or(Choice::Year(self.today.year())),
                d.before.scope,
                d.before.tags.clone(),
            ),
            _ => (self.expenses.choice(self.today), self.expenses.scope, self.expenses.tags.clone()),
        };

        let sel = BillSelection::new(scope, tags);
        let catalog = self.data.trend_catalog(choice, self.today, &sel);

        if let Some(cat) = self.expenses.trends.selected_category
            && !catalog.has_subject(&TrendSubject::Category(cat))
        {
            self.expenses.trends.selected_category = None;
        }
        if let Some(pk) = &self.expenses.trends.selected_payee
            && !catalog.has_subject(&TrendSubject::Payee(pk.clone()))
        {
            self.expenses.trends.selected_payee = None;
        }
        if let Some((y, m)) = self.expenses.trends.selected_month {
            let buckets = crate::model::periods::buckets(catalog.window.full);
            let valid = buckets.iter().any(|b| b.from.year() == y && b.from.month() == m);
            if !valid {
                self.expenses.trends.selected_month = None;
            }
        }
    }

    /// Updates Trends' category selection when scope switches between All spending and Utilities only.
    pub(crate) fn align_trends_for_scope(&mut self, scope: Scope) {
        if self.expenses.drill.is_some() && self.expenses.view != super::View::Trends {
            return;
        }
        if scope == Scope::Utilities {
            match self.expenses.trends.selected_category {
                Some(TrendCategory::Utilities) => self.expenses.trends.selected_category = None,
                Some(TrendCategory::Category(c)) if !self.data.category(c).is_some_and(|cat| cat.utility) => {
                    self.expenses.trends.selected_category = None;
                }
                _ => {}
            }
        }
        self.prune_trends_state();
    }
}
