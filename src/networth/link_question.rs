//! "Use the linked bills instead?" and "Remove this adjustment?" (B4, points 3 and 4): asked
//! before a bill saved, a bill deleted, a bill linked or a snapshot saved would replace an
//! amount the owner entered for a pair (saved, or only typed in Money in and out) or leave an
//! adjustment with no bill. Cancel (the default) aborts the edit that asked; Use bills /
//! Continue runs it again, resolving every affected pair in the same edit
//! (`model::saved_links`).

use rune::{El, Tx, col, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::saved_links::{LinkChange, LinkKind, gains_bills, link_changes};
use crate::model::{AccountId, BillId, Data, ReminderId};
use crate::ui::ConfirmDialog;

/// The edit that asked, to be run again once the owner agrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    SaveBill { stay: bool },
    DeleteBill(BillId),
    LinkBill,
    UpdateBalances,
    /// A reminder answered with a bill already logged (Use this bill), which links it.
    UseBill { reminder: ReminderId, occurrence: u32, bill: BillId },
}

/// The question while it is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkQuestion {
    pub changes: Vec<LinkChange>,
    pub then: Then,
}

/// "Oct 1 through Oct 31, 2026".
pub fn span_words(c: &LinkChange) -> String {
    span_words_of(crate::model::expenses::Period { from: c.first, to: c.through })
}

/// [`span_words`] for any dates.
pub fn span_words_of(p: crate::model::expenses::Period) -> String {
    crate::model::periods::range_words(p).replace(" \u{2013} ", " through ")
}

/// The question's lines, one per affected pair, oldest first.
pub fn lines(s: &App, changes: &[LinkChange], appended: bool) -> Vec<String> {
    let sym = s.money_fmt();
    let name = |c: &LinkChange| s.data.account(c.account).map_or_else(String::new, |a| a.name.clone());
    let replaced = changes.iter().any(|c| c.kind == LinkKind::Replaced);
    let mut out: Vec<String> = changes.iter().map(|c| match c.kind {
        LinkKind::Replaced => format!("{} already has {} entered for {}. Using the bills replaces this entry.", name(c), c.amount.format(sym), span_words(c)),
        LinkKind::Orphaned if replaced || appended => format!("This also removes the {} adjustment for {} from {}.", c.amount.format(sym), name(c), span_words(c)),
        LinkKind::Orphaned => format!("This removes the {} adjustment for {} from {}.", c.amount.format(sym), name(c), span_words(c)),
    }).collect();
    if replaced {
        out.push("Spending won\u{2019}t be counted twice.".into());
    }
    out
}

impl App {
    /// What `trial` (the book as the edit would leave it) does to Saved vs grew's entries,
    /// with what is typed in an open Money in and out for its pair counted as entered.
    pub fn link_changes_to(&self, trial: &Data) -> Vec<LinkChange> {
        let mut changes = link_changes(&self.data, trial);
        if let Some(f) = &self.networth.saved {
            let sym = self.currency_symbol();
            for ln in &f.lines {
                let Ok(typed) = ln.draft.parse(sym, true) else { continue };
                if ln.draft.edit.text.trim().is_empty() || !gains_bills(&self.data, trial, ln.account, f.from, f.to) {
                    continue;
                }
                let (Some(e), Some(l)) = (trial.snapshot(f.from), trial.snapshot(f.to)) else { continue };
                changes.retain(|c| !(c.account == ln.account && c.from == f.from && c.to == f.to));
                changes.push(LinkChange { kind: LinkKind::Replaced, account: ln.account, from: f.from, to: f.to, first: e.date, through: l.date.add_days(-1), amount: typed, draft: true });
            }
            // An adjustment staged in Money in and out (or being typed in the debt's payments)
            // that the edit would leave with no bill is asked about like a saved one.
            for ln in &f.lines {
                let open = f.adjust.as_ref().filter(|a| a.account == ln.account).and_then(|a| a.draft.parse(sym, true).ok().filter(|_| !a.draft.edit.text.trim().is_empty()));
                let Some(adj) = open.or(ln.adjustment) else { continue };
                let loses = crate::model::saved_links::linked(&self.data, ln.account, f.from, f.to) > 0 && crate::model::saved_links::linked(trial, ln.account, f.from, f.to) == 0;
                let (Some(e), Some(l)) = (trial.snapshot(f.from), trial.snapshot(f.to)) else { continue };
                if !loses {
                    continue;
                }
                changes.retain(|c| !(c.account == ln.account && c.from == f.from && c.to == f.to));
                changes.push(LinkChange { kind: LinkKind::Orphaned, account: ln.account, from: f.from, to: f.to, first: e.date, through: l.date.add_days(-1), amount: adj, draft: true });
            }
            changes.sort_by_key(|c| c.first);
        }
        changes
    }

    /// The guard every such edit passes: `Some(changes)` to go ahead (resolving `changes` in
    /// the same edit), `None` when the question is now asked and the edit must stop.
    pub fn links_settled(&mut self, then: Then, trial: &Data) -> Option<Vec<LinkChange>> {
        let changes = self.link_changes_to(trial);
        let agreed = self.networth.link_ok.take() == Some(then);
        if changes.is_empty() || agreed {
            return Some(changes);
        }
        self.networth.link_question = Some(LinkQuestion { changes, then });
        None
    }

    /// A debt's payments left with no linked bill (the last one unlinked or deleted from
    /// inside it) go back to Money in and out (B4 point 8), its adjustment draft with them,
    /// and any adjustment staged there for a debt with no linked bill left goes too (the
    /// owner agreed to that first: [`App::link_changes_to`]).
    pub fn settle_saved_adjust(&mut self) {
        let Some(f) = &mut self.networth.saved else { return };
        let (from, to) = (f.from, f.to);
        let unlinked = |a: AccountId| crate::model::saved_links::linked(&self.data, a, from, to) == 0;
        if f.adjust.as_ref().is_some_and(|a| unlinked(a.account)) {
            f.adjust = None;
        }
        for ln in f.lines.iter_mut().filter(|l| l.adjustment.is_some()) {
            if unlinked(ln.account) {
                ln.adjustment = None;
            }
        }
    }

    /// Typed amounts in Money in and out that the bills replaced go with the saved ones.
    pub fn clear_replaced_drafts(&mut self, changes: &[LinkChange]) {
        let Some(f) = &mut self.networth.saved else { return };
        for c in changes.iter().filter(|c| c.draft && c.from == f.from && c.to == f.to) {
            if let Some(ln) = f.lines.iter_mut().find(|l| l.account == c.account) {
                ln.draft = Default::default();
            }
        }
    }

    /// Use bills / Continue: the edit runs again with the owner's agreement.
    pub fn answer_link_question(&mut self, tx: &mut Tx) {
        let Some(q) = self.networth.link_question.take() else { return };
        self.networth.link_ok = Some(q.then);
        match q.then {
            Then::SaveBill { stay: false } => { self.submit_bill_form_tx(tx); }
            Then::SaveBill { stay: true } => self.submit_bill_form_and_stay_tx(tx),
            Then::DeleteBill(id) => {
                self.expenses.delete = Some(id);
                self.confirm_delete_bill();
            }
            Then::LinkBill => self.link_bill(),
            Then::UpdateBalances => { self.submit_update_balances_tx(tx); }
            Then::UseBill { reminder, occurrence, bill } => self.use_bill_for_reminder(reminder, occurrence, bill),
        }
        self.networth.link_ok = None;
    }
}

/// The question (mounted above every screen: the edits that ask come from Expenses, Cash flow
/// and Net worth).
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(q) = &s.networth.link_question else { return };
    let replaced = q.changes.iter().any(|c| c.kind == LinkKind::Replaced);
    let (title, confirm) = if replaced { ("Use the linked bills instead?", "Use bills") } else { ("Remove this adjustment?", "Continue") };
    let mut words = lines(s, &q.changes, false);
    let first = words.remove(0);
    let body = col()
        .w_full()
        .gap(8.0)
        .children(crate::ui::privacy::dialog_notice(s, k, "networth/link-question"))
        .children(words.into_iter().map(|w| text(w).font(k.ty.ui).color(k.c.text_base).wrap().w_full()));
    ConfirmDialog::new("networth/link-question", title, first)
        .width(440.0).open(true).cancel_is_default()
        .body(body)
        .confirm(confirm, crate::instant::switching(|s: &mut App, tx: &mut Tx| s.answer_link_question(tx)))
        .on_cancel(|s: &mut App, _: &mut Tx| {
            s.networth.link_question = None;
            // An approval given on the way here was for the change just cancelled.
            if let Some(f) = &mut s.networth.update {
                f.break_ok = None;
            }
        })
        .build(k, layer);
}
