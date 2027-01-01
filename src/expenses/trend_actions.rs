//! Session-only state and `App` actions for Expenses › Trends (issue #37).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use rune::Tx;
use rune_kit::SelectState;

use crate::app::{App, Route};
use crate::model::expenses::Scope;
use crate::model::periods::Choice;
use crate::model::spending::BillSelection;
use crate::model::spending_change::ChangeGroup;
use crate::model::spending_trend::{TrendCatalog, TrendCategory, TrendMode, TrendSubject};
use crate::model::tags::TagFilter;
use crate::model::{BillId, CategoryId};

/// Which Expenses view opened Trends via a "See trend" link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrendOrigin {
    WhatChanged,
    Spending,
}

/// Originating view and filters captured when opening Trends via "See trend", restored on
/// Back / Escape even if the user changed period, scope, or tags while exploring Trends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrendReturn {
    pub origin: TrendOrigin,
    pub period: Option<Choice>,
    pub scope: Scope,
    pub tags: TagFilter,
    pub category: Option<CategoryId>,
    pub payee: Option<String>,
    pub search: String,
    pub payee_search: String,
    pub linked_only: bool,
    pub flow_overflow: bool,
    pub flow_utilities_drill: Option<super::flow::RowSource>,
    pub flow_category_from: Option<(CategoryId, super::flow::RowSource)>,
    pub grid_tab: bool,
    pub payees_tab: bool,
    pub drill: Option<super::Drill>,
    pub wc_group: Option<ChangeGroup>,
    pub wc_payee: Option<String>,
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
    /// Hash of the chart context last horizontally scrolled to reveal its selected month.
    pub revealed_chart: Option<u64>,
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

    fn capture_return(&self, origin: TrendOrigin) -> TrendReturn {
        let e = &self.expenses;
        TrendReturn {
            origin,
            period: e.period,
            scope: e.scope,
            tags: e.tags.clone(),
            category: e.category,
            payee: e.payee.clone(),
            search: e.search.text.clone(),
            payee_search: e.payee_search.text.clone(),
            linked_only: e.linked_only,
            flow_overflow: e.flow.overflow,
            flow_utilities_drill: e.flow.utilities_drill,
            flow_category_from: e.flow.category_from,
            grid_tab: e.grid_tab,
            payees_tab: e.payees_tab,
            drill: e.drill.clone(),
            wc_group: e.what_changed.selected_group,
            wc_payee: e.what_changed.selected_payee.clone(),
        }
    }

    /// Opens Trends from What changed? for a chosen category, Utilities group, or payee,
    /// keeping the current period, scope, tags, and What changed?'s selection for return.
    pub fn open_trend_from_what_changed(&mut self, subject: TrendSubject, tx: &mut Tx) {
        self.close_menus();
        let ret = self.capture_return(TrendOrigin::WhatChanged);
        self.expenses.view = super::View::Trends;
        self.expenses.trends.return_to = Some(ret);
        self.expenses.trends.selected_month = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.revealed_chart = None;
        self.pin_trend_subject(subject);
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Opens Trends from Spending for a selected category or payee, keeping Spending's period,
    /// scope, tags, and active drill/filter intact on return.
    pub fn open_trend_from_spending(&mut self, subject: TrendSubject, tx: &mut Tx) {
        self.close_menus();
        let ret = self.capture_return(TrendOrigin::Spending);
        self.expenses.view = super::View::Trends;
        self.expenses.trends.return_to = Some(ret);
        self.expenses.trends.selected_month = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.revealed_chart = None;
        self.pin_trend_subject(subject);
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Returns from Trends to the Expenses view that opened it, restoring its period, scope,
    /// tags, drill, and selection (pruned against any edits made while on Trends).
    pub fn return_from_trend(&mut self, tx: &mut Tx) {
        let Some(ret) = self.expenses.trends.return_to.take() else { return };
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.subject_menu.close();
        self.expenses.tags_menu = false;
        self.expenses.period = ret.period;
        self.expenses.scope = ret.scope;
        self.expenses.tags = ret.tags;
        self.expenses.drill = ret.drill;
        match ret.origin {
            TrendOrigin::WhatChanged => {
                self.expenses.view = super::View::WhatChanged;
                self.expenses.what_changed.selected_group = ret.wc_group;
                self.expenses.what_changed.selected_payee = ret.wc_payee;
                self.prune_what_changed_state();
            }
            TrendOrigin::Spending => {
                self.expenses.view = super::View::Spending;
                self.expenses.category = ret
                    .category
                    .filter(|c| self.data.category(*c).is_some_and(|cat| ret.scope == Scope::All || cat.utility));
                self.expenses.payee = ret.payee;
                self.expenses.search = rune::TextEdit::new(ret.search);
                self.expenses.payee_search = rune::TextEdit::new(ret.payee_search);
                self.expenses.linked_only = ret.linked_only;
                self.expenses.flow.overflow = ret.flow_overflow;
                self.expenses.flow.utilities_drill = (ret.scope == Scope::Utilities).then_some(ret.flow_utilities_drill).flatten();
                self.expenses.flow.category_from = ret.flow_category_from.filter(|(c, _)| self.expenses.category == Some(*c));
                self.expenses.grid_tab = ret.grid_tab;
                self.expenses.payees_tab = ret.payees_tab;
            }
        }
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        self.land_switch(tx);
    }

    /// Jumps from Trends to Spending › Bills filtered to `subject`, keeping period, scope, and tags.
    pub fn view_trend_bills_in_spending(&mut self, subject: TrendSubject, tx: &mut Tx) {
        self.expenses.trends.return_to = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.subject_menu.close();
        self.expenses.tags_menu = false;
        self.expenses.flow.close_overflow();
        self.expenses.flow.category_from = None;
        if let Some(drill) = self.expenses.drill.take() {
            self.expenses.period = Some(Choice::Dates(drill.span));
        }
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

    /// Horizontally reveals the selected month bar when a long scrolling trend opens or changes
    /// subject/period. Runs once per chart context so idle frames draw nothing.
    pub fn poll_trends(&mut self, tx: &mut Tx) -> bool {
        if self.route != Route::Expenses
            || self.import.open
            || self.expenses.view != super::View::Trends
            || self.data.bills.is_empty()
        {
            self.expenses.trends.revealed_chart = None;
            return false;
        }
        let choice = self.expenses.choice(self.today);
        let scope = self.expenses.scope;
        let tags = self.expenses.tags.clone();
        let sel = BillSelection::new(scope, tags.clone());
        let catalog = self.expenses.caches.trend_catalog.get_or_compute(
            (self.data_revision, self.today, choice, scope, tags.clone()),
            || self.data.trend_catalog(choice, self.today, &sel),
        );
        let Some(subject) = resolve_subject(&catalog, &self.expenses.trends) else {
            self.expenses.trends.revealed_chart = None;
            return false;
        };
        let trend = self.expenses.caches.trend.get_or_compute(
            (self.data_revision, self.today, choice, scope, tags.clone(), subject.clone()),
            || self.data.spending_trend(choice, self.today, &sel, subject.clone()),
        );
        let mut h = DefaultHasher::new();
        (choice, scope, &tags, &subject, trend.months.len()).hash(&mut h);
        let key = h.finish();
        if self.expenses.trends.revealed_chart == Some(key) {
            return false;
        }
        self.expenses.trends.revealed_chart = Some(key);
        if trend.months.len() > 12
            && let Some(idx) = trend.resolve_month(self.expenses.trends.selected_month)
        {
            let reveal_idx = if idx + 2 >= trend.months.len() { trend.months.len() - 1 } else { idx };
            tx.scroll_center_in_instant(
                "expenses/trends/monthly-scroll",
                format!("expenses/trends/monthly-band-{reveal_idx}"),
            );
            return true;
        }
        false
    }

    /// Clears stale Trends selection after edits, deletes, category/tag/scope/period changes,
    /// or imports so vanished categories, payees, or out-of-range months never linger.
    pub(crate) fn prune_trends_state(&mut self) {
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        if self.expenses.trends.selected_category.is_none()
            && self.expenses.trends.selected_payee.is_none()
            && self.expenses.trends.selected_month.is_none()
        {
            return;
        }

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

        let sel = BillSelection::new(scope, tags.clone());
        let catalog = self.expenses.caches.trend_catalog.get_or_compute(
            (self.data_revision, self.today, choice, scope, tags.clone()),
            || self.data.trend_catalog(choice, self.today, &sel),
        );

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
        if let Some(ym) = self.expenses.trends.selected_month {
            let valid = resolve_subject(&catalog, &self.expenses.trends).is_some_and(|subj| {
                let trend = self.expenses.caches.trend.get_or_compute(
                    (self.data_revision, self.today, choice, scope, tags.clone(), subj.clone()),
                    || self.data.spending_trend(choice, self.today, &sel, subj.clone()),
                );
                trend.has_month(ym)
            });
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
