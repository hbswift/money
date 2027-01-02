//! Net worth's changes to the app: `impl App` methods the view's handlers call. Every change
//! to saved data goes through `self.edit(..)`.

use super::{AddAccount, EditAccount, OverviewPage, Tab, UpdateBalances};
use crate::app::App;
use crate::model::{AccountId, Balance, SnapshotId};
use crate::ui::{AmountDraft, TextDraft};

impl App {
    /// Resets Net worth's main page scroll to the top (used on general Net worth entry and tab switches).
    pub fn reset_networth_scroll(&self, tx: &mut rune::Tx) {
        tx.scroll_to_instant("networth/page", 0.0, 0.0);
    }

    /// One of Net worth's tabs, at its start: any page open over it goes.
    pub fn set_networth_tab(&mut self, tab: super::Tab, tx: &mut rune::Tx) {
        self.show_networth_tab(tab);
        self.reset_networth_scroll(tx);
    }

    /// The same without the scroll, which would win over a handler's own to something in the tab.
    pub fn show_networth_tab(&mut self, tab: super::Tab) {
        self.networth.tab = tab;
        self.networth.account = None;
        self.networth.portfolio.group = None;
        self.networth.overview_page = None;
        self.networth.overview_tip = None;
        self.networth.change_open.clear();
        self.networth.change_hover = None;
        self.networth.milestones.chosen.clear();
    }

    /// Opens Net worth › Saved vs grew › Breakdown for the snapshot pair `(from, to)`.
    pub fn open_change_breakdown(&mut self, from: SnapshotId, to: SnapshotId, tx: &mut rune::Tx) {
        let (a, b) = match (self.data.snapshot(from), self.data.snapshot(to)) {
            (Some(e), Some(l)) if e.date > l.date => (to, from),
            (Some(_), Some(_)) => (from, to),
            _ => return,
        };
        self.networth.compare.from = Some(a);
        self.networth.compare.to = Some(b);
        self.networth.tab = Tab::Saved;
        self.networth.saved_view = super::SavedView::Breakdown;
        self.networth.account = None;
        self.networth.portfolio.group = None;
        self.networth.overview_page = None;
        self.networth.overview_tip = None;
        self.networth.change_open.clear();
        self.networth.change_hover = None;
        self.reset_networth_scroll(tx);
    }

    /// Expands or collapses one part of Net worth › Saved vs grew › Breakdown.
    pub fn toggle_change_part(&mut self, kind: crate::model::saved_change::ChangePartKind) {
        if !self.networth.change_open.remove(&kind) {
            self.networth.change_open.insert(kind);
        }
    }

    /// Collapses every open part of Net worth › Saved vs grew › Breakdown.
    pub fn close_change_parts(&mut self) {
        self.networth.change_open.clear();
    }

    /// Clears stale Breakdown hover and drops any expanded part that no longer exists.
    pub(crate) fn prune_change_state(&mut self) {
        self.networth.change_hover = None;
        if self.networth.change_open.is_empty() {
            return;
        }
        let Some((from, to)) = super::saved::pair(self).filter(|(f, t)| f != t) else {
            self.networth.change_open.clear();
            return;
        };
        let cached = super::change::cached_breakdown(self, from, to);
        match cached.as_ref().as_ref() {
            Some(b) => self.networth.change_open.retain(|k| b.has_part(*k)),
            None => self.networth.change_open.clear(),
        }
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
        let symbol = self.currency_symbol().to_owned();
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
        let limit = super::credit::validate(&mut form.credit_limit, form.category, &symbol);
        let (Some(name), Some(balance), Some(place), Some(limit)) = (name, balance, place, limit) else { return None };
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
            d.set_credit_limit(id, limit);
            if let Some(amount) = balance {
                d.record_balance(today, id, amount);
            }
            id
        });
        if balance.is_some() {
            self.networth.reset_snapshot_picks();
        }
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
            credit_limit: AmountDraft::new(a.credit_limit),
            place: TextDraft::new(&a.place),
            breakdown: a.breakdown,
            ..EditAccount::default()
        });
    }

    /// Saves the name, category, limit, place and breakdown if they're valid, and closes the dialog.
    /// Returns whether it saved.
    pub fn submit_edit_account(&mut self) -> bool {
        let symbol = self.currency_symbol().to_owned();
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
        let limit = super::credit::validate(&mut form.credit_limit, form.category, &symbol);
        let place = super::places::validate(&mut form.place);
        let (Some(limit), Some(place)) = (limit, place) else { return false };
        let (id, category) = (form.id, form.category);
        let breakdown = form.breakdown.and_then(|b| b.canonical(category));
        let unchanged = data.account(id).is_some_and(|a| {
            a.name == name && a.category == category && a.credit_limit == limit && a.place().unwrap_or("") == place && a.breakdown == breakdown
        });
        if !unchanged {
            self.edit(|d| {
                d.update_account(id, &name, category);
                d.set_place(id, &place);
                d.set_breakdown(id, breakdown);
                d.set_credit_limit(id, limit);
            });
            self.clear_stale_holding_kind();
            self.close_empty_class_page();
            self.prune_change_state();
        }
        self.networth.edit = None;
        true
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
        self.prune_change_state();
        self.prune_freshness_filter();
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
            self.prune_change_state();
            self.prune_freshness_filter();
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

    /// Opens the balances form for a day gone by with no snapshot, without any amounts: the
    /// latest ones aren't that day's.
    pub fn open_past_balances(&mut self, on: crate::model::Date) {
        self.networth.update = Some(UpdateBalances::past(&self.data, on));
    }

    /// Opens the balances form focused on a set of accounts needing review (from Balance dates).
    pub fn open_update_balances_review(&mut self, review: Vec<AccountId>, label: &'static str) {
        self.networth.update = Some(UpdateBalances::review(&self.data, self.today, review, label));
    }

    /// Clears Balance dates' review filter back to all accounts.
    pub fn clear_freshness_filter(&mut self) {
        self.networth.freshness_filter = super::FreshnessFilter::All;
    }

    /// Drops a stale review filter if the inspected snapshot no longer has a review subset to filter.
    pub(crate) fn prune_freshness_filter(&mut self) {
        if self.networth.freshness_filter != super::FreshnessFilter::All {
            let has_filter = super::freshness::inspected_snapshot(self)
                .and_then(|id| self.data.snapshot_freshness(id, self.today))
                .is_some_and(|r| r.has_review_filter());
            if !has_filter {
                self.networth.freshness_filter = super::FreshnessFilter::All;
            }
        }
    }

    /// [`App::submit_update_balances`], focusing and revealing the first invalid field when
    /// validation fails, and moving focus onto Balance dates if saving cleared the Review button.
    pub fn submit_update_balances_tx(&mut self, tx: &mut rune::Tx) -> Option<SnapshotId> {
        let from_review = self.networth.update.as_ref().is_some_and(|f| f.from_review);
        let saved = self.submit_update_balances();
        if saved.is_none()
            && let Some((row, field)) = self.networth.update.as_ref().and_then(|f| f.first_invalid(&self.data))
        {
            crate::ui::reveal_invalid_in_dialog(tx, "networth/update", None, row, field);
        } else if saved.is_some()
            && from_review
            && self.route == crate::app::Route::NetWorth
            && self.networth.tab == Tab::Accounts
            && self.networth.accounts_view == super::AccountsView::Freshness
            && let Some(report) = super::freshness::inspected_snapshot(self)
                .and_then(|id| self.data.snapshot_freshness(id, self.today))
            && report.review.total() == 0
        {
            let target = report
                .rows
                .first()
                .map(|r| format!("networth/freshness/account-{}", r.account))
                .unwrap_or_else(|| "networth/accounts-mode".to_owned());
            tx.focus(target, tx.by_keys());
        }
        saved
    }

    /// Validates the balances form; if it's good, saves the snapshot (replacing one on the same
    /// date), shows it and closes the form. Returns the snapshot's id.
    pub fn submit_update_balances(&mut self) -> Option<SnapshotId> {
        let symbol = self.currency_symbol().to_owned();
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
            if form.review_only
                && form.lines.iter().any(|l| l.amount.error.is_some() && !form.is_line_shown(l))
            {
                form.review_only = false;
            }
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
        // Show what changed: Compare, Balance dates and the cards default to the latest again.
        self.networth.reset_snapshot_picks();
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
            let was_inspected = super::freshness::inspected_snapshot(self) == Some(id);
            self.edit(|d| {
                d.delete_snapshot(id);
                d.prune_paid_in();
            });
            if self.networth.compare.from == Some(id) || self.networth.compare.to == Some(id) {
                self.networth.compare.from = None;
                self.networth.compare.to = None;
            }
            self.networth.change_open.clear();
            self.networth.change_hover = None;
            if was_inspected {
                self.networth.freshness_snapshot = None;
                self.networth.freshness_filter = super::FreshnessFilter::All;
            } else {
                self.prune_freshness_filter();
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
