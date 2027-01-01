//! State and `App` actions for Expenses › What changed? (issue #24).

use rune::Tx;

use crate::app::App;
use crate::model::expenses::Scope;
use crate::model::payees;
use crate::model::periods::Choice;
use crate::model::spending::BillSelection;
use crate::model::spending_change::{ChangeGroup, ChangeUnit, SpendingChanges};
use crate::model::BillId;

/// Session-only view state for Expenses › What changed? (never saved).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub unit: ChangeUnit,
    pub selected_group: Option<ChangeGroup>,
    pub selected_payee: Option<String>,
}

/// Resolves the active category group against `report`, falling back to the first ranked row
/// whenever the stored choice is absent or no longer in the report. Returns `(group, fell_back)`
/// where `fell_back` is true when a previously stored group disappeared from `report`.
pub(super) fn resolve_group(
    report: &SpendingChanges,
    ordered: &[usize],
    stored: Option<ChangeGroup>,
) -> (Option<ChangeGroup>, bool) {
    if let Some(g) = stored {
        if report.has_group(g) {
            return (Some(g), false);
        }
        return (ordered.first().map(|&i| report.categories[i].group), true);
    }
    (ordered.first().map(|&i| report.categories[i].group), false)
}

impl App {
    /// Selects a category group in What changed?, pinning it in view state and resetting the
    /// payee selection when moving to a different category. In stacked layouts (small windows),
    /// reveals the detail card below the list so the change is immediately visible.
    pub fn select_what_changed_group(
        &mut self,
        group: ChangeGroup,
        shown: Option<ChangeGroup>,
        reveal_detail: bool,
        tx: &mut Tx,
    ) {
        if shown != Some(group) {
            self.expenses.what_changed.selected_group = Some(group);
            self.expenses.what_changed.selected_payee = None;
            tx.scroll_to_y("expenses/change/payees-scroll", 0.0);
            tx.scroll_to_y("expenses/change/bills-scroll", 0.0);
            tx.instant();
        } else if self.expenses.what_changed.selected_group != Some(group) {
            self.expenses.what_changed.selected_group = Some(group);
        }
        if reveal_detail {
            tx.scroll_into_view_in("expenses/page", "expenses/change/detail");
            tx.scroll_into_view_in("expenses/page", "expenses/change/detail-head");
        }
    }

    /// Selects a payee inside `group`, pinning both category and payee so subsequent edits or
    /// unit changes never jump to another category.
    pub fn select_what_changed_payee(&mut self, group: ChangeGroup, key: String, tx: &mut Tx) {
        self.expenses.what_changed.selected_group = Some(group);
        if self.expenses.what_changed.selected_payee.as_deref() != Some(key.as_str()) {
            self.expenses.what_changed.selected_payee = Some(key);
            tx.scroll_to_y("expenses/change/bills-scroll", 0.0);
            tx.instant();
        }
    }

    /// Opens Edit bill from What changed? after pinning the active category and payee so
    /// returning keeps them selected even if the edit changes their rank.
    pub fn open_what_changed_bill(&mut self, group: ChangeGroup, payee_key: String, id: BillId, tx: &mut Tx) {
        self.expenses.what_changed.selected_group = Some(group);
        self.expenses.what_changed.selected_payee = Some(payee_key);
        self.open_edit_bill_focused(id, tx);
    }

    /// Switches What changed? between Amount and Percent.
    pub fn set_what_changed_unit(&mut self, unit: ChangeUnit) {
        self.expenses.what_changed.unit = unit;
    }

    /// Clears stale What changed? selection after edits, deletes, category/tag/scope/period
    /// changes, or imports so vanished categories or payees never linger or leak into fallbacks.
    pub(crate) fn prune_what_changed_state(&mut self) {
        let Some(group) = self.expenses.what_changed.selected_group else {
            self.expenses.what_changed.selected_payee = None;
            return;
        };
        // Evaluate against What changed?'s own period, scope, and tags even while Spending is
        // temporarily showing a budget or Cash flow drill.
        let (choice, scope, tags) = match &self.expenses.drill {
            Some(d) => (
                self.expenses.period.unwrap_or(Choice::Year(self.today.year())),
                d.before.scope,
                d.before.tags.clone(),
            ),
            None => (self.expenses.choice(self.today), self.expenses.scope, self.expenses.tags.clone()),
        };
        let sel = BillSelection::new(scope, tags);
        let w = self.data.window_for(choice, self.today, &sel.tags);
        let utilities = self.data.utility_id_set();
        let target_payee = self.expenses.what_changed.selected_payee.as_deref();

        let (mut has_prior, mut group_cur, mut group_pri, mut payee_cur, mut payee_pri) =
            (false, false, false, false, false);
        for b in &self.data.bills {
            if !sel.matches(b, &utilities) {
                continue;
            }
            let in_this = w.this.contains(b.date);
            let in_last = w.last.is_some_and(|p| p.contains(b.date));
            if in_last {
                has_prior = true;
            }
            if !in_this && !in_last {
                continue;
            }
            let in_group = b.parts().any(|(cat, _)| {
                let b_group = if sel.scope == Scope::All && utilities.contains(&cat) {
                    ChangeGroup::Utilities
                } else {
                    ChangeGroup::Category(cat)
                };
                b_group == group
            });
            if !in_group {
                continue;
            }
            if in_this {
                group_cur = true;
            }
            if in_last {
                group_pri = true;
            }
            if let Some(pk) = target_payee
                && payees::key(&b.payee) == pk
            {
                if in_this {
                    payee_cur = true;
                }
                if in_last {
                    payee_pri = true;
                }
            }
        }
        let group_present = group_cur || (has_prior && group_pri);
        if !group_present {
            self.expenses.what_changed.selected_group = None;
            self.expenses.what_changed.selected_payee = None;
        } else if target_payee.is_some() && !(payee_cur || (has_prior && payee_pri)) {
            self.expenses.what_changed.selected_payee = None;
        }
    }
}
