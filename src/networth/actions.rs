//! Net worth's changes to the app: `impl App` methods the view's handlers call. Every change
//! to saved data goes through `self.edit(..)`.

use super::choices::{ChoicesEditor, ChoicesTarget};
use super::{AddAccount, EditAccount, OverviewPage, Tab, UpdateBalances};
use crate::app::App;
use crate::model::{AccountId, Balance, SnapshotId};
use crate::ui::TextDraft;

impl App {
    /// Resets Net worth's main page scroll to the top (used on general Net worth entry and tab switches).
    pub fn reset_networth_scroll(&self, tx: &mut rune::Tx) {
        tx.scroll_to_instant("networth/page", 0.0, 0.0);
    }

    /// One of Net worth's tabs, at its start: any page open over it goes.
    pub fn set_networth_tab(&mut self, tab: super::Tab, tx: &mut rune::Tx) {
        self.networth.tab = tab;
        self.networth.account = None;
        self.networth.portfolio.group = None;
        self.networth.overview_page = None;
        self.networth.overview_tip = None;
        self.reset_networth_scroll(tx);
    }

    /// Back from a page under Overview (a tier, a class, Review accounts).
    pub fn close_overview_page(&mut self) {
        self.networth.overview_tip = None;
        self.networth.overview_page = None;
    }

    /// Back from a holding's own page to the Holdings tab.
    pub fn close_holding_group(&mut self) {
        self.networth.portfolio.group = None;
    }

    /// Holdings of every kind again.
    pub fn clear_holding_kind(&mut self) {
        self.networth.portfolio.kind = None;
    }

    /// Opens the "Add account" dialog with an empty form.
    pub fn open_add_account(&mut self) {
        self.networth.add = Some(AddAccount::default());
    }

    pub fn cancel_add_account(&mut self) {
        self.networth.add = None;
    }

    /// Validates the form; if it's good, adds the account (and its balance today, if given)
    /// and closes the dialog. Otherwise leaves it open with the errors shown. Returns the new
    /// account's id.
    pub fn submit_add_account(&mut self) -> Option<AccountId> {
        self.save_add_account(false)
    }

    /// "Add another" (and Command-Enter): adds the account and keeps the dialog open for the
    /// next one, with the category kept, the rest cleared and focus back on the name.
    pub fn submit_add_account_and_stay(&mut self, tx: &mut rune::Tx) {
        if self.save_add_account(true).is_some() && self.networth.add.is_some() {
            tx.focus(super::add_account::FIRST_FIELD, true);
        }
    }

    /// The "Add another" state without a `Tx`, for scenes.
    pub(super) fn save_add_account_scene(&mut self) {
        self.save_add_account(true);
    }

    fn save_add_account(&mut self, stay: bool) -> Option<AccountId> {
        let symbol = self.symbol().to_owned();
        let data = &self.data;
        let form = self.networth.add.as_mut()?;
        if form.conflict {
            return None;
        }
        let name = form.name.require("Enter a name for the account.");
        if let Some(n) = &name
            && data.name_taken(n, None)
        {
            form.name.error = Some(format!("You already have an account named “{n}”."));
        }
        let balance = if form.balance.edit.text.trim().is_empty() {
            form.balance.error = None;
            Some(None)
        } else {
            // Below zero is allowed, as in Update balances: an overdrawn account, a card in
            // credit.
            form.balance.validate(&symbol, true).map(Some)
        };
        let place = super::places::validate(&mut form.place);
        let (Some(name), Some(balance), Some(place)) = (name, balance, place) else { return None };
        if form.name.error.is_some() {
            return None;
        }
        let category = form.category;
        let breakdown = form.breakdown.and_then(|b| b.canonical(category));
        let today = self.today;
        let id = self.edit(|d| {
            let id = d.add_account(&name, category);
            d.set_place(id, &place);
            d.set_breakdown(id, breakdown);
            if let Some(amount) = balance {
                d.record_balance(today, id, amount);
            }
            id
        });
        match &mut self.networth.add {
            Some(f) if stay => {
                f.added.push(id);
                f.next();
            }
            _ => self.networth.add = None,
        }
        Some(id)
    }

    /// Opens "Edit account" for `id`.
    pub fn open_edit_account(&mut self, id: AccountId) {
        let Some(a) = self.data.account(id) else { return };
        self.networth.edit = Some(EditAccount {
            id,
            name: TextDraft::new(&a.name),
            category: a.category,
            place: TextDraft::new(&a.place),
            breakdown: a.breakdown,
            ..EditAccount::default()
        });
    }

    /// Saves the name, category, place and breakdown if they're valid, and closes the dialog.
    /// Returns whether it saved.
    pub fn submit_edit_account(&mut self) -> bool {
        let data = &self.data;
        let Some(form) = self.networth.edit.as_mut() else { return false };
        if form.conflict {
            return false;
        }
        let Some(name) = form.name.require("Enter a name for the account.") else { return false };
        let archived = data.account(form.id).is_some_and(|a| a.archived);
        if !archived && data.name_taken(&name, Some(form.id)) {
            form.name.error = Some(format!("You already have an account named “{name}”."));
            return false;
        }
        let Some(place) = super::places::validate(&mut form.place) else { return false };
        let (id, category) = (form.id, form.category);
        let breakdown = form.breakdown.and_then(|b| b.canonical(category));
        let unchanged = data.account(id).is_some_and(|a| {
            a.name == name && a.category == category && a.place().unwrap_or("") == place && a.breakdown == breakdown
        });
        if !unchanged {
            self.edit(|d| {
                d.update_account(id, &name, category);
                d.set_place(id, &place);
                d.set_breakdown(id, breakdown);
            });
            self.clear_stale_holding_kind();
            self.close_empty_class_page();
        }
        self.networth.edit = None;
        true
    }

    /// Opens "Net worth choices" directly for an existing account (from Review or a Class page).
    pub fn open_choices_direct(&mut self, id: AccountId, return_focus: Option<String>) {
        if self.read_only() {
            return;
        }
        let Some(a) = self.data.account(id) else { return };
        let bal = self.data.latest_snapshot().and_then(|sn| sn.balance(id));
        self.networth.overview_tip = None;
        self.networth.choices = Some(ChoicesEditor::new(
            ChoicesTarget::Direct(id),
            &a.name,
            a.category,
            a.breakdown,
            bal,
            return_focus,
        ));
    }

    /// Opens "Net worth choices" as a child of Add account (unmounts parent while keeping draft).
    pub fn open_choices_from_add(&mut self) {
        if self.read_only() {
            return;
        }
        let sym = self.symbol().to_owned();
        let Some(f) = &self.networth.add else { return };
        let bal = f.balance.parse(&sym, true).ok();
        self.networth.overview_tip = None;
        self.networth.choices = Some(ChoicesEditor::new(
            ChoicesTarget::AddDraft,
            f.name.value(),
            f.category,
            f.breakdown,
            bal,
            Some("networth/add/breakdown-change".into()),
        ));
    }

    /// Opens "Net worth choices" as a child of Edit account (unmounts parent while keeping draft).
    pub fn open_choices_from_edit(&mut self) {
        if self.read_only() {
            return;
        }
        let Some(f) = &self.networth.edit else { return };
        let bal = self.data.latest_snapshot().and_then(|sn| sn.balance(f.id));
        self.networth.overview_tip = None;
        self.networth.choices = Some(ChoicesEditor::new(
            ChoicesTarget::EditDraft(f.id),
            f.name.value(),
            f.category,
            f.breakdown,
            bal,
            Some("networth/edit/breakdown-change".into()),
        ));
    }

    /// Saves or applies "Net worth choices", keeping the dialog open on validation error or
    /// stale balance preview.
    pub fn submit_choices(&mut self, tx: &mut rune::Tx) -> bool {
        let Some(ed) = self.networth.choices.as_mut() else { return false };
        let breakdown = match ed.validate() {
            Ok(b) => b,
            Err(focus_key) => {
                tx.focus(focus_key, true);
                return false;
            }
        };
        let target = ed.target;
        let preview_bal = ed.preview_balance;
        let was_page = self.networth.overview_page;
        let prev_class_idx = match (target, was_page) {
            (ChoicesTarget::Direct(id), Some(OverviewPage::Class(c))) => {
                self.data.class_contributors(c).iter().position(|x| x.account == id)
            }
            _ => None,
        };
        match target {
            ChoicesTarget::Direct(id) => {
                if self.data.account(id).is_none() {
                    let ret = self.networth.choices.take().and_then(|c| c.return_focus);
                    self.networth.overview_tip = None;
                    self.close_empty_class_page();
                    if let Some(k) = ret { tx.focus(k, true); }
                    self.land_switch(tx);
                    return false;
                }
                let current_bal = self.data.latest_snapshot().and_then(|sn| sn.balance(id));
                if current_bal != preview_bal {
                    if let Some(ed) = self.networth.choices.as_mut() {
                        ed.preview_balance = current_bal;
                        ed.stale_notice = Some("The latest balance changed while this dialog was open. Review the updated preview and save again.".into());
                    }
                    return false;
                }
                let unchanged = self.data.account(id).is_some_and(|a| a.breakdown == breakdown);
                if !unchanged {
                    self.edit(|d| {
                        d.set_breakdown(id, breakdown);
                    });
                }
            }
            ChoicesTarget::AddDraft => {
                if let Some(f) = self.networth.add.as_mut() {
                    f.breakdown = breakdown;
                    f.conflict = false;
                    f.category_notice = None;
                    f.focus_breakdown_change = true;
                }
            }
            ChoicesTarget::EditDraft(id) => {
                if self.data.account(id).is_none() {
                    self.networth.choices = None;
                    self.networth.edit = None;
                    self.networth.overview_tip = None;
                    self.close_empty_class_page();
                    self.land_switch(tx);
                    return false;
                }
                let current_bal = self.data.latest_snapshot().and_then(|sn| sn.balance(id));
                if current_bal != preview_bal {
                    if let Some(ed) = self.networth.choices.as_mut() {
                        ed.preview_balance = current_bal;
                        ed.stale_notice = Some("The latest balance changed while this dialog was open. Review the updated preview and apply again.".into());
                    }
                    return false;
                }
                if let Some(f) = self.networth.edit.as_mut() {
                    f.breakdown = breakdown;
                    f.conflict = false;
                    f.category_notice = None;
                    f.focus_breakdown_change = true;
                }
            }
        }
        let ret = self.networth.choices.take().and_then(|c| c.return_focus);
        self.networth.overview_tip = None;
        self.close_empty_class_page();
        let focus_target = match target {
            ChoicesTarget::Direct(id) => {
                if self.networth.overview_page.is_none() && matches!(was_page, Some(OverviewPage::Class(_))) {
                    let has_recorded = self.data.net_worth_overview().is_some_and(|r| r.recorded_count > 0);
                    Some(if has_recorded { "networth/overview/review".to_owned() } else { "networth/tabs".to_owned() })
                } else if let Some(OverviewPage::Class(c)) = self.networth.overview_page {
                    let contribs = self.data.class_contributors(c);
                    if contribs.iter().any(|x| x.account == id) {
                        ret
                    } else if let Some(neighbor) = prev_class_idx
                        .and_then(|i| contribs.get(i).or_else(|| contribs.last()))
                        .or_else(|| contribs.first())
                    {
                        Some(format!("networth/overview/class-change-{}", neighbor.account))
                    } else {
                        Some("networth/overview/back".to_owned())
                    }
                } else {
                    ret
                }
            }
            ChoicesTarget::AddDraft | ChoicesTarget::EditDraft(_) => ret,
        };
        if let Some(k) = focus_target {
            tx.focus(k, true);
        }
        self.land_switch(tx);
        true
    }

    /// Cancels "Net worth choices" (one level only, returning to parent draft or row).
    pub fn cancel_choices(&mut self, tx: &mut rune::Tx) {
        self.networth.overview_tip = None;
        let closed = self.networth.choices.take();
        if let Some(c) = &closed {
            match c.target {
                ChoicesTarget::AddDraft => {
                    if let Some(f) = self.networth.add.as_mut() {
                        f.focus_breakdown_change = true;
                    }
                }
                ChoicesTarget::EditDraft(_) => {
                    if let Some(f) = self.networth.edit.as_mut() {
                        f.focus_breakdown_change = true;
                    }
                }
                ChoicesTarget::Direct(_) => {}
            }
        }
        if let Some(k) = closed.and_then(|c| c.return_focus) {
            tx.focus(k, true);
        }
    }

    /// If an open asset-class drill-down no longer has any contributors, return to Overview.
    pub(crate) fn close_empty_class_page(&mut self) {
        if let Some(OverviewPage::Class(c)) = self.networth.overview_page
            && self.data.class_contributors(c).is_empty()
        {
            self.networth.overview_page = None;
        }
    }

    /// Archives or restores the account in the "Edit account" dialog, and closes it.
    pub fn set_account_archived(&mut self, archived: bool) {
        let Some(id) = self.networth.edit.as_ref().map(|f| f.id) else { return };
        if !archived {
            // Restoring next to an active account of the same name would make two; say so.
            let name = self.data.account(id).map(|a| a.name.clone()).unwrap_or_default();
            if self.data.name_taken(&name, Some(id)) {
                if let Some(f) = self.networth.edit.as_mut() {
                    f.name.error = Some(format!("Rename it first: you already have an account named “{name}”."));
                }
                return;
            }
        }
        self.edit(|d| d.set_archived(id, archived));
        self.clear_stale_holding_kind();
        self.close_empty_class_page();
        self.networth.edit = None;
    }

    /// Asks to delete the account in the "Edit account" dialog (only offered without history).
    pub fn ask_delete_account(&mut self) {
        self.networth.delete_account = self.networth.edit.take().map(|f| f.id);
    }

    /// Deletes the account awaiting confirmation. One with history is archived instead.
    pub fn confirm_delete_account(&mut self) {
        if let Some(id) = self.networth.delete_account.take() {
            self.edit(|d| d.delete_account(id));
            self.clear_stale_holding_kind();
            self.close_empty_class_page();
        }
    }

    /// Clears a stale Holdings kind filter once no eligible holdings remain in the book.
    pub(super) fn clear_stale_holding_kind(&mut self) {
        if !self.data.has_portfolio() {
            self.networth.portfolio.kind = None;
        }
    }

    /// Opens the balances form on today or on the snapshot being edited.
    pub fn open_update_balances(&mut self, editing: Option<SnapshotId>) {
        self.networth.update = Some(UpdateBalances::new(&self.data, editing, self.today));
    }

    /// Validates the balances form; if it's good, saves the snapshot (replacing one on the same
    /// date), shows it and closes the form. Returns the snapshot's id.
    pub fn submit_update_balances(&mut self) -> Option<SnapshotId> {
        let symbol = self.symbol().to_owned();
        let form = self.networth.update.as_mut()?;
        form.follow_date(&self.data);
        let date = form.date.validate();
        let mut balances = Vec::new();
        let mut ok = true;
        for line in &mut form.lines {
            if line.amount.edit.text.trim().is_empty() {
                line.amount.error = None;
                continue;
            }
            match line.amount.validate(&symbol, true) {
                Some(amount) => {
                    balances.push(Balance { account: line.account, amount, by: line.by() });
                }
                None => ok = false,
            }
        }
        form.error = None;
        if ok && balances.is_empty() {
            form.error = Some("Enter at least one balance.".into());
            ok = false;
        }
        let date = date?;
        if !ok {
            return None;
        }
        let (editing, note) = (form.editing, form.note.value().to_owned());
        let breaking = self.data.paid_in_broken_by(date, editing, &balances);
        let proposal: super::update::Proposal = (date, balances.iter().map(|b| (b.account, b.amount)).collect());
        if form.break_ok.as_ref() != Some(&proposal) {
            form.break_ok = None;
        }
        if breaking > 0 && form.break_ok.is_none() {
            form.breaking = Some((breaking, proposal));
            return None;
        }
        // A snapshot moved to another date can carry bills into or out of a pair.
        let mut trial = self.data.clone();
        trial.save_snapshot(editing, date, &note, balances.clone());
        trial.prune_paid_in();
        let links = self.links_settled(super::link_question::Then::UpdateBalances, &trial)?;
        let id = self.edit(|d| {
            let id = d.save_snapshot(editing, date, &note, balances);
            d.prune_paid_in();
            d.resolve_link_changes(&links);
            id
        });
        self.close_update_balances();
        self.close_empty_class_page();
        // Show what changed: Compare and the cards default to the latest two again.
        self.networth.compare.from = None;
        self.networth.compare.to = None;
        Some(id)
    }

    /// Closes the balances form, saved or cancelled. Opened from a goal's page, it goes back
    /// there (Projections, Goals, that goal if present else the Goals list) rather than leaving
    /// the owner on Net worth.
    pub fn close_update_balances(&mut self) {
        if let Some(goal) = self.networth.update.take().and_then(|f| f.back_to) {
            self.navigate(crate::app::Route::Projections);
            self.projections.view = crate::projections::View::Goals;
            self.projections.goals.open = self.data.goals.iter().any(|x| x.id == goal).then_some(goal);
        }
    }

    /// Deletes the snapshot awaiting confirmation.
    pub fn confirm_delete_snapshot(&mut self) {
        if let Some(id) = self.networth.delete_snapshot.take() {
            self.edit(|d| {
                d.delete_snapshot(id);
                d.prune_paid_in();
            });
            if self.networth.compare.from == Some(id) || self.networth.compare.to == Some(id) {
                self.networth.compare.from = None;
                self.networth.compare.to = None;
            }
            self.networth.snapshots.clear_selection();
            self.close_empty_class_page();
            if self.data.snapshots.is_empty() {
                self.networth.tab = Tab::Overview;
                self.networth.overview_page = None;
                self.networth.overview_tip = None;
            }
        }
    }
}
