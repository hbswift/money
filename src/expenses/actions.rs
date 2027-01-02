//! Expenses' changes to the app: `impl App` methods the view's handlers call. Every change to
//! saved data goes through `self.edit(..)`.

use rune::Tx;

use super::categories::{CategoriesDialog, CategoryForm};
use crate::app::App;
use crate::model::expenses::Scope;
use crate::model::{BillId, CategoryId};
use crate::ui::TextDraft;

impl App {
    /// Shows `year`.
    pub fn set_expense_year(&mut self, year: i32) {
        self.set_spending_period(crate::model::periods::Choice::Year(year));
    }

    /// The outside-period bill notice, while that bill still exists and sits outside the
    /// period currently shown.
    pub fn outside_bill(&self) -> Option<BillId> {
        let id = self.expenses.outside?;
        let shown = self.expenses.choice(self.today).resolve(self.today);
        self.data.bill(id).filter(|b| !shown.contains(b.date)).map(|b| b.id)
    }

    /// Starts showing another screen's bills on Spending over `span` (a budget's `category`,
    /// or a Cash flow month's with none): every filter that could hide them is set aside.
    pub fn start_drill(&mut self, category: Option<CategoryId>, span: crate::model::expenses::Period) {
        self.end_drill();
        let ui = &mut self.expenses;
        ui.unusual = Default::default();
        let before = super::Before {
            category: ui.category,
            scope: ui.scope,
            tags: std::mem::take(&mut ui.tags),
            search: ui.search.text.clone(),
            payee: ui.payee.take(),
            payee_search: ui.payee_search.text.clone(),
            lower: ui.lower,
        };
        ui.drill = Some(super::Drill { category, span, before, budget_origin: None });
        ui.linked_only = false;
        ui.bills.clear_selection();
        ui.category = category;
        ui.scope = Scope::All;
        ui.view = super::View::Spending;
        ui.lower = super::Lower::Bills;
        ui.search = rune::TextEdit::default();
        ui.payee_search = rune::TextEdit::default();
        ui.hover = None;
        ui.flow.close_overflow();
        ui.flow.utilities_drill = None;
        ui.flow.category_from = None;
    }

    /// Ends a drill: Spending's own period and filters come back. An outside notice the dates
    /// until now had already hidden goes for good, or other dates would bring it back.
    pub fn end_drill(&mut self) {
        self.expenses.outside = self.outside_bill();
        if let Some(d) = self.expenses.drill.take() {
            let b = d.before;
            let keep_cat = b.category.filter(|&id| {
                self.data
                    .category(id)
                    .is_some_and(|c| b.scope != Scope::Utilities || c.utility)
            });
            let ui = &mut self.expenses;
            ui.category = keep_cat;
            ui.scope = b.scope;
            ui.tags = b.tags;
            ui.search = rune::TextEdit::new(&b.search);
            ui.payee = b.payee;
            ui.payee_search = rune::TextEdit::new(&b.payee_search);
            ui.lower = b.lower;
            ui.linked_only = false;
            ui.bills.clear_selection();
            ui.flow.close_overflow();
            ui.flow.utilities_drill = None;
            ui.flow.category_from = None;
        }
    }

    /// Every bill in the list again, whatever was searched for.
    pub fn clear_bill_search(&mut self) {
        self.expenses.search = rune::TextEdit::default();
        self.expenses.bills.clear_selection();
    }

    /// Every category in the list again.
    pub fn clear_bill_category(&mut self) {
        self.expenses.category = None;
        self.expenses.flow.category_from = None;
    }

    /// Ends a drill the way its line on the page does: a budget's bills go back to Budgets, a
    /// Cash flow month's dates come off Spending.
    pub fn leave_drill(&mut self, tx: &mut Tx) {
        let Some(drill) = self.expenses.drill.as_mut().filter(|d| d.category.is_some()) else {
            return self.end_drill();
        };
        let origin = drill.budget_origin.take();
        self.set_expenses_view(super::View::Budgets);
        tx.scroll_into_view_in("expenses/page", "expenses/page-top");
        if let Some((key, keyboard)) = origin {
            tx.scroll_into_view_in("expenses/page", key.clone());
            if keyboard { tx.focus_when_shown(key, true); }
        }
    }

    /// Show bill: the bill's calendar year, the bill selected and in view. A filter that would
    /// hide it (Utilities only, a category, tags, a payee, a search, linked bills only) is
    /// cleared first, so what is selected is shown.
    pub fn show_outside_bill(&mut self, tx: &mut Tx) {
        let Some(id) = self.expenses.outside.take() else { return };
        let Some(b) = self.data.bill(id).cloned() else { return };
        let year = b.date.year();
        self.expenses.view = super::View::Spending;
        self.expenses.unusual = Default::default();
        self.expenses.trends.return_to = None;
        self.set_spending_period(crate::model::periods::Choice::Year(year));
        let utility = self.data.is_utility(&b);
        if self.expenses.scope == Scope::Utilities && !utility {
            self.set_expense_scope(Scope::All);
        }
        let ui = &mut self.expenses;
        if ui.category.is_some_and(|c| !b.has_category(c)) {
            ui.category = None;
        }
        let mut tags_cleared = false;
        if ui.tags.is_active() && !ui.tags.matches(&b) {
            ui.tags = Default::default();
            tags_cleared = true;
        }
        if ui.payee.as_ref().is_some_and(|p| *p != crate::model::payees::key(&b.payee)) {
            ui.payee = None;
        }
        if !ui.search.text.trim().is_empty() {
            ui.search = rune::TextEdit::default();
        }
        if ui.linked_only && b.debt.is_none() {
            ui.linked_only = false;
        }
        self.expenses.lower = super::Lower::Bills;
        if tags_cleared {
            self.prune_what_changed_state();
            self.prune_trends_state();
        }
        let row = super::bills::row_id(id);
        self.expenses.bills.clear_selection();
        self.expenses.bills.select(row.clone());
        super::bills::reveal_selected(row, tx);
    }

    /// Spending, Budgets or Recurring bills.
    pub fn set_expenses_view(&mut self, view: super::View) {
        // Leaving a budget's bills puts Spending back as it was.
        self.end_drill();
        // A skip's Undo goes on leaving Recurring bills, not on choosing it again.
        if view != super::View::Recurring {
            self.forget_skip_undo();
            self.expenses.subscriptions.said = None;
        }
        self.expenses.view = view;
        self.expenses.unusual = Default::default();
        self.expenses.linked_only = false;
        self.expenses.hover = None;
        self.expenses.flow.close_overflow();
        self.expenses.flow.category_from = None;
        self.expenses.trends.return_to = None;
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.expenses.trends.revealed_chart = None;
        self.expenses.trends.subject_menu.close();
        // A shortcut works over an open Tags menu, and what it shows may have no Tags control.
        self.expenses.tags_menu = false;
    }

    /// All spending or utilities only. Drops a bill-list category filter the new scope hides.
    pub fn set_expense_scope(&mut self, scope: Scope) {
        self.expenses.scope = scope;
        self.expenses.hover = None;
        self.expenses.flow.close_overflow();
        self.expenses.flow.utilities_drill = None;
        self.expenses.flow.category_from = None;
        if scope == Scope::Utilities
            && let Some(c) = self.expenses.category
            && !self.data.category(c).is_some_and(|c| c.utility)
        {
            self.expenses.category = None;
        }
        // Keep What changed?'s selected group aligned with utility grouping across scope switches,
        // except when Spending is temporarily in a budget/Cash flow drill (whose scope is temporary).
        if self.expenses.drill.is_none() {
            match (scope, self.expenses.what_changed.selected_group) {
                (Scope::All, Some(crate::model::spending_change::ChangeGroup::Category(c)))
                    if self.data.category(c).is_some_and(|cat| cat.utility) =>
                {
                    self.expenses.what_changed.selected_group = Some(crate::model::spending_change::ChangeGroup::Utilities);
                    self.expenses.what_changed.selected_payee = None;
                }
                (Scope::Utilities, Some(crate::model::spending_change::ChangeGroup::Utilities)) => {
                    self.expenses.what_changed.selected_group = None;
                    self.expenses.what_changed.selected_payee = None;
                }
                (Scope::Utilities, Some(crate::model::spending_change::ChangeGroup::Category(c)))
                    if !self.data.category(c).is_some_and(|cat| cat.utility) =>
                {
                    self.expenses.what_changed.selected_group = None;
                    self.expenses.what_changed.selected_payee = None;
                }
                (_, None) => {
                    self.expenses.what_changed.selected_payee = None;
                }
                _ => {}
            }
            self.prune_what_changed_state();
        }
        self.align_trends_for_scope(scope);
    }

    pub fn open_categories(&mut self) {
        self.expenses.categories = Some(CategoriesDialog::List);
    }

    pub fn close_categories(&mut self) {
        self.expenses.categories = None;
    }

    pub fn open_add_category(&mut self) {
        self.expenses.category_form = CategoryForm::default();
        self.expenses.categories = Some(CategoriesDialog::Edit);
    }

    pub fn open_edit_category(&mut self, id: CategoryId) {
        let Some(c) = self.data.category(id) else { return };
        self.expenses.category_form = CategoryForm { editing: Some(id), name: TextDraft::new(&c.name), utility: c.utility };
        self.expenses.categories = Some(CategoriesDialog::Edit);
    }

    /// Validates the category form; if it's good, saves it and goes back to the list. Returns
    /// the category's id.
    pub fn submit_category_form(&mut self) -> Option<CategoryId> {
        let editing = self.expenses.category_form.editing;
        let name = self.expenses.category_form.name.require("Enter a name for the category.")?;
        if self.data.category_name_taken(&name, editing) {
            self.expenses.category_form.name.error = Some(format!("There's already a category named “{name}”."));
            return None;
        }
        let utility = self.expenses.category_form.utility;
        let id = match editing {
            Some(id) => {
                self.edit(|d| d.update_category(id, &name, utility));
                if !utility && self.expenses.scope == Scope::Utilities && self.expenses.category == Some(id) {
                    self.expenses.category = None;
                }
                let wc_scope = self.expenses.drill.as_ref().map_or(self.expenses.scope, |d| d.before.scope);
                if wc_scope == Scope::All
                    && utility
                    && self.expenses.what_changed.selected_group == Some(crate::model::spending_change::ChangeGroup::Category(id))
                {
                    self.expenses.what_changed.selected_group = Some(crate::model::spending_change::ChangeGroup::Utilities);
                } else if wc_scope == Scope::Utilities
                    && !utility
                    && self.expenses.what_changed.selected_group == Some(crate::model::spending_change::ChangeGroup::Category(id))
                {
                    self.expenses.what_changed.selected_group = None;
                    self.expenses.what_changed.selected_payee = None;
                }
                self.prune_what_changed_state();
                self.prune_trends_state();
                id
            }
            None => self.edit(|d| d.add_category(&name, utility)),
        };
        self.expenses.categories = Some(CategoriesDialog::List);
        Some(id)
    }

    /// Archives (or restores) a category. Its bills keep it.
    pub fn archive_category(&mut self, id: CategoryId, archived: bool) {
        self.edit(|d| d.set_category_archived(id, archived));
    }

    /// Deletes the category waiting for confirmation (only ever offered when unused).
    pub fn confirm_delete_category(&mut self) {
        if let Some(CategoriesDialog::Delete(id)) = self.expenses.categories {
            if !self.data.category_in_use(id) {
                self.edit(|d| d.delete_category(id));
            }
            if self.expenses.category == Some(id) {
                self.expenses.category = None;
            }
            self.prune_what_changed_state();
            self.prune_trends_state();
        }
        self.expenses.categories = Some(CategoriesDialog::List);
    }
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod outside_tests;
