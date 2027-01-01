//! Bill add/edit/split/delete actions for Expenses (`impl App`).

use rune::Tx;

use super::bill_form::{BillForm, FIRST_FIELD};
use crate::app::App;
use crate::model::expenses::BillInput;
use crate::model::{BillId, CategoryId, Money};

impl App {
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
        let target = if self.expenses.form.as_ref().is_some_and(|f| f.splits.is_some()) {
            "expenses/bill/amount"
        } else {
            FIRST_FIELD
        };
        tx.focus_when_shown(target, true);
    }

    pub fn start_bill_split(&mut self, tx: &mut Tx) {
        let Some(f) = &mut self.expenses.form else { return };
        if f.splits.is_some() {
            return;
        }
        let sp = super::split_editor::SplitDraft::start(f.category);
        let focus = if f.category.is_some() {
            "expenses/bill/split/amt-1"
        } else {
            "expenses/bill/split/cat-1-trigger"
        };
        f.splits = Some(sp);
        f.category_error = None;
        tx.focus_when_shown(focus, true);
    }

    pub fn add_bill_split_line(&mut self, tx: &mut Tx) {
        let symbol = self.currency_symbol().to_owned();
        let Some(f) = &mut self.expenses.form else { return };
        let total = Money::parse(f.amount.edit.text.trim(), &symbol).ok();
        let Some(sp) = &mut f.splits else { return };
        let lid = sp.add_line(total, &symbol);
        tx.focus_when_shown(format!("expenses/bill/split/cat-{lid}-trigger"), true);
    }

    pub fn remove_bill_split_line(&mut self, lid: u64, tx: &mut Tx) {
        let Some(f) = &mut self.expenses.form else { return };
        let Some(sp) = &mut f.splits else { return };
        if let Some(remaining_cat) = sp.remove_line(lid) {
            f.category = remaining_cat;
            f.splits = None;
            tx.focus_when_shown(FIRST_FIELD, true);
        }
    }

    pub fn cancel_bill_form(&mut self) {
        // A Save that is writing its receipts finishes first.
        if self.expenses.form.as_ref().is_some_and(|f| f.files.writing.is_some()) {
            return;
        }
        if let Some(f) = self.expenses.form.take() {
            self.drop_receipts(f.files.unlisted());
        }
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

    pub(crate) fn save_bill_form(&mut self, stay: bool, tx: Option<&mut Tx>) -> Option<BillId> {
        let saved = self.save_bill_form_now(stay, tx);
        if saved.is_some() {
            self.receipts.leave_form();
        }
        // A bill logged from Cash flow's review of missing loans: the review goes once nothing
        // is left in it.
        if saved.is_some() {
            self.settle_loan_reviews();
        }
        saved
    }

    fn save_bill_form_now(&mut self, stay: bool, mut tx: Option<&mut Tx>) -> Option<BillId> {
        let symbol = self.currency_symbol().to_owned();
        let known: Vec<CategoryId> = self.data.categories.iter().map(|c| c.id).collect();
        let f = self.expenses.form.as_mut()?;
        let date = f.date.validate();
        let amount = f.amount.validate(&symbol, true);
        if amount.is_some_and(|a| a.is_zero()) {
            f.amount.error = Some("Enter an amount other than zero.".to_owned());
        }
        let (category, splits) = if let Some(sp) = &mut f.splits {
            let valid_amt = amount.filter(|a| !a.is_zero());
            let parsed_splits = valid_amt.and_then(|a| sp.validate(a, &known, &symbol));
            match parsed_splits {
                Some(lines) => (Some(lines[0].category), lines),
                None => (None, Vec::new()),
            }
        } else {
            let category = f.category.filter(|c| known.contains(c));
            f.category_error = category.is_none().then(|| "Choose a category.".to_owned());
            (category, Vec::new())
        };
        let failed = date.is_none() || category.is_none() || amount.is_none() || f.amount.error.is_some();
        if failed {
            if let Some(tx) = tx {
                if f.amount.error.is_some() {
                    crate::ui::reveal_invalid_in_dialog(tx, "expenses/bill", None, "expenses/bill/amount-wrap", "expenses/bill/amount");
                } else if let Some(sp) = &f.splits
                    && super::split_editor::reveal_invalid(sp, "expenses/bill", "expenses/bill/split", tx)
                {
                } else if f.category_error.is_some() {
                    crate::ui::reveal_invalid_in_dialog(tx, "expenses/bill", None, "expenses/bill/row-category", FIRST_FIELD);
                } else if f.date.error.is_some() {
                    crate::ui::reveal_invalid_in_dialog(tx, "expenses/bill", None, "expenses/bill/row-date", "expenses/bill/date");
                }
            }
            return None;
        }
        let (Some(date), Some(category), Some(amount)) = (date, category, amount) else { return None };
        // The chips, and whatever is typed and not yet one, as it stands.
        let tags = f.tags.for_saving(&self.data)?;
        // Its receipts are in the book's folder before the book lists them: this runs again
        // once they are written.
        if !self.form_files_ready(stay) {
            return None;
        }
        let f = self.expenses.form.as_ref()?;
        let files = f.files.entries();
        let debt = f.debt;
        let from = f.from;
        let input = BillInput { date, category, amount, payee: f.payee.value().to_owned(), note: f.note.value().to_owned(), tags, debt, splits };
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
                    d.set_bill_files(id, files);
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
                    self.set_reminder_status(format!("The {} reminder for {payee} is open again.", date.short()), tx);
                }
                Some(id)
            }
            None => {
                let id = self.edit(|d| {
                    let id = d.add_bill(input);
                    d.set_bill_files(id, files);
                    d.resolve_link_changes(&links);
                    id
                });
                self.prune_change_state();
                self.prune_what_changed_state();
                self.prune_trends_state();
                if let Some((rid, i)) = from {
                    self.answer_reminder(rid, i, id, amount, debt, tx.as_deref_mut());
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
                self.set_reminder_status(format!("The {} reminder for {payee} is open again.", date.short()), None);
            }
            self.expenses.bills.clear_selection();
        }
    }
}
