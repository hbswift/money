//! Expenses' changes to the app: `impl App` methods the view's handlers call. Every change to
//! saved data goes through `self.edit(..)`.

use rune::Tx;

use super::bill_form::{BillForm, FIRST_FIELD};
use super::categories::{CategoriesDialog, CategoryForm};
use crate::app::App;
use crate::model::expenses::{BillInput, Scope};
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
        let before = super::Before {
            category: ui.category,
            scope: ui.scope,
            tags: std::mem::take(&mut ui.tags),
            search: ui.search.text.clone(),
            payee: ui.payee.take(),
            payee_search: ui.payee_search.text.clone(),
            grid_tab: ui.grid_tab,
            payees_tab: ui.payees_tab,
        };
        ui.drill = Some(super::Drill { category, span, before, budget_origin: None });
        ui.linked_only = false;
        ui.bills.clear_selection();
        ui.category = category;
        ui.scope = Scope::All;
        ui.view = super::View::Spending;
        ui.grid_tab = false;
        ui.payees_tab = false;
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
            let ui = &mut self.expenses;
            ui.category = b.category;
            ui.scope = b.scope;
            ui.tags = b.tags;
            ui.search = rune::TextEdit::new(&b.search);
            ui.payee = b.payee;
            ui.payee_search = rune::TextEdit::new(&b.payee_search);
            ui.grid_tab = b.grid_tab;
            ui.payees_tab = b.payees_tab;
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
        self.expenses.trends.return_to = None;
        self.set_spending_period(crate::model::periods::Choice::Year(year));
        let utility = self.data.category(b.category).is_some_and(|c| c.utility);
        if self.expenses.scope == Scope::Utilities && !utility {
            self.set_expense_scope(Scope::All);
        }
        let ui = &mut self.expenses;
        if ui.category.is_some_and(|c| c != b.category) {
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
        self.expenses.grid_tab = false;
        self.expenses.payees_tab = false;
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
        }
        self.expenses.view = view;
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

    /// Opens the "Add bill" dialog dated today, on the bill list's filtered category if any.
    pub fn open_add_bill(&mut self) {
        if self.import.open {
            self.leave_import_draft();
        }
        let category = self.expenses.category.filter(|c| self.data.category(*c).is_some_and(|c| !c.archived));
        self.expenses.form = Some(BillForm::new(self.today, category));
    }

    /// [`App::open_add_bill`] with focus on the category, the first field to fill.
    pub fn open_add_bill_focused(&mut self, tx: &mut Tx) {
        // File commands can arrive while a menu or popover still owns focus.
        self.close_menus();
        self.open_add_bill();
        tx.focus_when_shown(FIRST_FIELD, true);
    }

    /// Opens the dialog on bill `id`.
    pub fn open_edit_bill(&mut self, id: BillId) {
        if let Some(b) = self.data.bill(id) {
            self.expenses.seen_bills.push((crate::model::payees::key(&b.payee), b.category));
        }
        if let Some(b) = self.data.bill(id) {
            self.expenses.form = Some(BillForm::edit(b));
        }
    }

    pub fn open_edit_bill_focused(&mut self, id: BillId, tx: &mut Tx) {
        self.open_edit_bill(id);
        tx.focus_when_shown(FIRST_FIELD, true);
    }

    pub fn cancel_bill_form(&mut self) {
        self.expenses.form = None;
    }

    /// Validates the form; if it's good, saves the bill and closes the dialog. Returns the
    /// bill's id, or `None` with the errors shown.
    pub fn submit_bill_form(&mut self) -> Option<BillId> {
        self.save_bill_form(false, None)
    }

    /// [`App::submit_bill_form`], bringing the outside-period notice into view when set.
    pub fn submit_bill_form_tx(&mut self, tx: &mut Tx) -> Option<BillId> {
        self.save_bill_form(false, Some(tx))
    }

    /// "Add another": saves the bill and keeps the dialog open for the next one, with the date
    /// and category kept. Only adding offers it; an edit always closes.
    pub fn submit_bill_form_and_stay(&mut self) -> Option<BillId> {
        self.save_bill_form(true, None)
    }

    fn save_bill_form(&mut self, stay: bool, tx: Option<&mut Tx>) -> Option<BillId> {
        let saved = self.save_bill_form_now(stay, tx);
        // A bill logged from Cash flow's review of missing loans: the review goes once nothing
        // is left in it.
        if saved.is_some() {
            self.settle_loan_reviews();
        }
        saved
    }

    fn save_bill_form_now(&mut self, stay: bool, tx: Option<&mut Tx>) -> Option<BillId> {
        let symbol = self.symbol().to_owned();
        let known: Vec<CategoryId> = self.data.categories.iter().map(|c| c.id).collect();
        let f = self.expenses.form.as_mut()?;
        let date = f.date.validate();
        let category = f.category.filter(|c| known.contains(c));
        f.category_error = category.is_none().then(|| "Choose a category.".to_owned());
        let amount = f.amount.validate(&symbol, true);
        if amount.is_some_and(|a| a.is_zero()) {
            f.amount.error = Some("Enter an amount other than zero.".to_owned());
        }
        let (Some(date), Some(category), Some(amount)) = (date, category, amount) else { return None };
        if f.amount.error.is_some() {
            return None;
        }
        // The chips, and whatever is typed and not yet one, as it stands.
        let tags = f.tags.for_saving(&self.data)?;
        let debt = f.debt;
        let from = f.from;
        let input = BillInput { date, category, amount, payee: f.payee.value().to_owned(), note: f.note.value().to_owned(), tags, debt };
        let editing = f.editing;
        // Saved vs grew: the first linked bill in a pair replaces a typed amount, the last one
        // leaving orphans an adjustment. Asked first; resolved in the same edit.
        let mut trial = self.data.clone();
        match editing {
            Some(id) => { trial.update_bill(id, input.clone()); }
            None => { trial.add_bill(input.clone()); }
        }
        let then = crate::networth::link_question::Then::SaveBill { stay };
        let links = self.links_settled(then, &trial)?;
        self.clear_replaced_drafts(&links);
        match editing {
            Some(id) => {
                // A bill made a refund, or moved off the debt it paid, opens the occurrence it
                // answered again. Its own link is what counts: a reminder whose debt was
                // changed or first set since leaves its past answers as they were made, so
                // giving an unlinked answer a debt keeps the answer, and so does an edit to
                // anything else.
                // (`Data::edit_reopens`: not when the new debt is the reminder's own.)
                let reopen = self.data.edit_reopens(id, amount, debt);
                let reopened = self.edit(|d| {
                    d.update_bill(id, input);
                    d.resolve_link_changes(&links);
                    if reopen { d.reopen_for_bill(id) } else { Vec::new() }
                });
                self.expenses.form = None;
                self.settle_saved_adjust();
                self.prune_change_state();
                self.prune_what_changed_state();
                self.prune_trends_state();
                if let Some((rid, date)) = reopened.first() {
                    let payee = self.data.reminder(*rid).map(|r| r.payee.clone()).unwrap_or_default();
                    self.expenses.status = Some(super::recurring::Status::said(format!("The {} reminder for {payee} is open again.", date.short())));
                }
                Some(id)
            }
            None => {
                let id = self.edit(|d| {
                    let id = d.add_bill(input);
                    d.resolve_link_changes(&links);
                    id
                });
                self.prune_change_state();
                self.prune_what_changed_state();
                self.prune_trends_state();
                if let Some((rid, i)) = from {
                    self.answer_reminder(rid, i, id, amount, debt);
                }
                // Added on Spending, What changed?, or Trends outside its period: the period stays, and says so.
                let shown = self.expenses.choice(self.today).resolve(self.today);
                self.expenses.outside = (self.route == crate::app::Route::Expenses
                    && matches!(self.expenses.view, super::View::Spending | super::View::WhatChanged | super::View::Trends)
                    && !shown.contains(date))
                .then_some(id);
                if self.expenses.outside.is_some()
                    && let Some(tx) = tx
                {
                    tx.scroll_into_view_in("expenses/page", "expenses/page-top");
                    tx.scroll_into_view_in("expenses/page", "expenses/outside");
                }
                match &mut self.expenses.form {
                    Some(f) if stay => {
                        f.added.push(id);
                        f.next();
                    }
                    _ => self.expenses.form = None,
                }
                Some(id)
            }
        }
    }

    /// [`App::submit_bill_form_and_stay`], then focus back on the first field for the next bill.
    pub fn submit_bill_form_and_stay_tx(&mut self, tx: &mut Tx) {
        if self.save_bill_form(true, Some(tx)).is_some() && self.expenses.form.is_some() {
            tx.focus(FIRST_FIELD, true);
        }
    }

    pub fn ask_delete_bill(&mut self, id: BillId) {
        self.expenses.delete = Some(id);
    }

    /// Deletes the bill waiting for confirmation (an occurrence it answered is open again).
    pub fn confirm_delete_bill(&mut self) {
        if let Some(id) = self.expenses.delete.take() {
            // The delete confirmation names an adjustment it would orphan: confirming it agrees.
            let mut trial = self.data.clone();
            trial.delete_bill(id);
            let then = crate::networth::link_question::Then::DeleteBill(id);
            if self.networth.link_ok.is_none() && !self.link_changes_to(&trial).is_empty() {
                self.networth.link_ok = Some(then);
            }
            let Some(links) = self.links_settled(then, &trial) else { return };
            let reopened = self.edit(|d| {
                let r = d.reopen_for_bill(id);
                d.delete_bill(id);
                d.resolve_link_changes(&links);
                r
            });
            self.settle_saved_adjust();
            self.prune_change_state();
            self.prune_what_changed_state();
            self.prune_trends_state();
            if let Some((rid, date)) = reopened.first() {
                let payee = self.data.reminder(*rid).map(|r| r.payee.clone()).unwrap_or_default();
                self.expenses.status = Some(super::recurring::Status::said(format!("The {} reminder for {payee} is open again.", date.short())));
            }
            self.expenses.bills.clear_selection();
        }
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
