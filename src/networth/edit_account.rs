//! "Edit account": rename, change category, a credit card's limit or place, archive or restore, delete (only without history),
//! and the "Delete account?" confirmation.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ControlSize, Field, Kit, Select, SelectAppearance, SelectState};

use super::add_account::category_options;
use crate::app::App;
use crate::model::tiers::{AssetClass, Breakdown};
use crate::model::{AccountCategory, AccountId};
use crate::ui::{AmountDraft, ConfirmDialog, FormDialog, LabeledInput, TextDraft, buttons, theme};

/// The form's state while the dialog is open.
#[derive(Clone, Debug)]
pub struct EditAccount {
    pub id: AccountId,
    pub name: TextDraft,
    pub category: AccountCategory,
    pub category_menu: SelectState,
    /// A credit card's limit; optional, and only shown for one.
    pub credit_limit: AmountDraft,
    /// Where it is held; optional.
    pub place: TextDraft,
    /// Staged Net worth › Overview breakdown overrides (committed with Save).
    pub breakdown: Option<Breakdown>,
    /// Inline status or conflict message after a category change.
    pub category_notice: Option<String>,
    /// True when a category change caused the default primary class to match `split.second_class`.
    pub conflict: bool,
    /// When remounting after closing Net worth choices, return focus to Change.
    pub focus_breakdown_change: bool,
}

impl EditAccount {
    pub fn set_category(&mut self, next: AccountCategory) {
        if self.category == next {
            return;
        }
        let kind_changed = self.category.kind() != next.kind();
        self.category = next;
        if kind_changed {
            if self.breakdown.take().is_some() {
                self.category_notice = Some("Changing between asset and debt resets this account\u{2019}s breakdown.".into());
            } else {
                self.category_notice = None;
            }
            self.conflict = false;
            return;
        }
        let primary = self.breakdown.and_then(|b| b.asset_class).or_else(|| AssetClass::default_for(next));
        if let Some(sp) = self.breakdown.and_then(|b| b.split)
            && Some(sp.second_class) == primary
        {
            self.conflict = true;
            self.category_notice = Some("Choose a different second class or turn off Split by class.".into());
        } else {
            self.conflict = false;
            self.category_notice = None;
        }
    }
}

impl Default for EditAccount {
    fn default() -> EditAccount {
        EditAccount {
            id: AccountId::default(),
            name: TextDraft::default(),
            category: AccountCategory::Cash,
            category_menu: SelectState::default(),
            credit_limit: AmountDraft::default(),
            place: TextDraft::default(),
            breakdown: None,
            category_notice: None,
            conflict: false,
            focus_breakdown_change: false,
        }
    }
}

fn form(s: &mut App) -> &mut EditAccount {
    s.networth.edit.get_or_insert_with(EditAccount::default)
}

/// Mounts "Edit account" and "Delete account?" in `layer` while they're open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let child_open = s.networth.choices.as_ref().is_some_and(|c| c.is_child_of_edit());
    if !child_open
        && let Some(f) = &s.networth.edit
        && let Some(account) = s.data.account(f.id)
    {
        let name = LabeledInput::new(&f.name, "Name").key("networth/edit/name").build(k, |s: &mut App| &mut form(s).name);
        let category = Select::grouped("networth/edit/category", &category_options())
            .appearance(SelectAppearance::Field)
            .fill()
            .label("Category")
            .current(Some(f.category.label()))
            .open_state(&f.category_menu, |s: &mut App| &mut form(s).category_menu)
            .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
                if let Some(c) = AccountCategory::ALL.into_iter().find(|c| c.label() == label) {
                    form(s).set_category(c);
                }
            })
            .build(k, layer)
            .key("networth/edit/category-trigger");
        // A debt bills pay made into something they can't pay: what goes, said before Save.
        let losing = s.data.unpayable_links(f.id, f.category).map(|(bills, reminders, adjustments)| {
            let mut words = Vec::new();
            if bills > 0 {
                words.push(format!("Bills will stay in Expenses without the link to {}.", account.name));
            }
            if reminders > 0 {
                words.push("Its reminders will be paused.".to_owned());
            }
            if adjustments > 0 {
                words.push("Its adjustments to linked bills in Saved vs grew will be removed.".to_owned());
            }
            format!("Only a mortgage, loan or other debt can be paid by bills. {}", words.join(" "))
        });
        let category = Field::new().label("Category").control(category).build(k);
        let category = match losing {
            Some(w) => col().w_full().gap(4.0).child(category).child(text(w).font(k.ty.small).color(k.c.text_muted).wrap().role("status").key("networth/edit/category-links")),
            None => category,
        };
        let limit = (f.category == AccountCategory::CreditCard)
            .then(|| super::credit::field(s, k, "networth/edit", &f.credit_limit, |s: &mut App| &mut form(s).credit_limit));
        let place = super::places::held_at(s, k, "networth/edit", (&f.place, f.category == AccountCategory::Crypto), |s: &mut App| &mut form(s).place);
        let summary_text = super::choices::summary_line(f.category, f.breakdown, true);
        let summary_row = row()
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(12.0)
            .radius(k.radius.md)
            .fill(theme::tint(k))
            .items_center()
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(text("Net worth").font(k.ty.ui_medium).color(k.c.text_base))
                    .child(text(summary_text).font(k.ty.small).color(k.c.text_muted).wrap()),
            )
            .child({
                let btn = buttons::row_edit("Change")
                    .press_on_return(true)
                    .on_press(|s: &mut App, _: &mut Tx| s.open_choices_from_edit())
                    .build(k)
                    .key("networth/edit/breakdown-change");
                if f.focus_breakdown_change { btn.autofocus() } else { btn }
            });
        let breakdown_block = match &f.category_notice {
            Some(msg) => col()
                .w_full()
                .gap(4.0)
                .child(summary_row)
                .child(
                    text(msg.clone())
                        .font(k.ty.small)
                        .color(if f.conflict { k.c.danger.fg } else { k.c.text_muted })
                        .wrap()
                        .role(if f.conflict { "alert" } else { "status" })
                        .key("networth/edit/breakdown-notice"),
                ),
            None => summary_row,
        };
        let has_history = s.data.account_has_history(f.id);
        let (message, button) = if account.archived {
            (
                "Archived: left out of Update balances. Its history stays in past snapshots.",
                Button::new("Restore account").disabled(crate::ui::edits::locked()).on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.set_account_archived(false))).control_size(ControlSize::Regular).build(k),
            )
        } else if has_history {
            (
                "Archive an account you've closed: it leaves Update balances, and past snapshots keep its balances.",
                Button::new("Archive account").disabled(crate::ui::edits::locked()).on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.set_account_archived(true))).control_size(ControlSize::Regular).build(k),
            )
        } else {
            (
                "No balances have been recorded for this account, so it can be deleted.",
                crate::ui::buttons::build_danger(
                    crate::ui::buttons::form_danger("Delete account").on_press(|s: &mut App, _: &mut Tx| s.ask_delete_account()),
                    k,
                ),
            )
        };
        let manage = col()
            .w_full()
            .gap(8.0)
            .pt(12.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(text(message).font(k.ty.small).color(k.c.text_muted).wrap())
            .child(row().child(button.key("networth/edit/manage")));
        let mut dialog = FormDialog::new("networth/edit", "Edit account").open(true).field(name).field(category);
        if let Some(limit) = limit {
            dialog = dialog.privacy(crate::ui::privacy::dialog_notice(s, k, "networth/edit")).field(limit);
        }
        dialog
            .field(place)
            .field(breakdown_block)
            .field(manage)
            .submit("Save", |s: &mut App, tx: &mut Tx| {
                if s.networth.edit.as_ref().is_some_and(|f| f.conflict) {
                    tx.focus("networth/edit/breakdown-change", true);
                    return;
                }
                s.submit_edit_account();
                s.land_switch(tx);
            })
            .on_cancel(|s: &mut App, _: &mut Tx| s.networth.edit = None)
            .build(k, layer);
    }
    if let Some(id) = s.networth.delete_account
        && let Some(a) = s.data.account(id)
    {
        // B4: what goes with it beyond the account (said only when there is something).
        let entered = s.data.paid_in.iter().any(|p| p.account == id) || s.data.holdings.iter().any(|h| h.account == id && h.cost.is_some());
        let removed = match (a.credit_limit.is_some(), entered) {
            (true, true) => " Its credit limit, its amounts between snapshots and the costs of its holdings will also be removed.",
            (true, false) => " Its credit limit will also be removed.",
            (false, true) => " Its amounts between snapshots and the costs of its holdings will also be removed.",
            (false, false) => "",
        };
        let goals = match s.data.goals_using(id) {
            0 => String::new(),
            1 => " This account is used by 1 goal. Review it after deleting it.".to_owned(),
            n => format!(" This account is used by {n} goals. Review them after deleting it."),
        };
        let events = match s.data.life_events_using(id) {
            0 => "",
            1 => " A life event in Projections is on it, and won\u{2019}t count until you choose another account.",
            _ => " Some life events in Projections are on it, and won\u{2019}t count until you choose another account.",
        };
        // B3: a debt's bills keep their spending without the link, and its reminders pause.
        let links = if s.data.bills.iter().any(|b| b.debt == Some(id)) || s.data.reminders.iter().any(|r| r.debt == Some(id)) {
            format!(" Bills will stay in Expenses without the link to {}. Its reminders will be paused.", a.name)
        } else { String::new() };
        ConfirmDialog::new(
            "networth/delete-account",
            format!("Delete “{}”?", a.name),
            // "Nothing else changes" only when nothing else is listed after it.
            if links.is_empty() && goals.is_empty() && events.is_empty() && removed.is_empty() {
                "It has no recorded balances, so nothing else changes. This can't be undone.".to_owned()
            } else {
                format!("It has no recorded balances. This can't be undone.{links}{goals}{events}{removed}")
            },
        )
        .open(true)
        .confirm("Delete account", crate::instant::switching(|s: &mut App, _: &mut Tx| s.confirm_delete_account()))
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.delete_account = None)
        .build(k, layer);
    }
}
