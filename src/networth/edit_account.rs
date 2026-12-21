//! "Edit account": rename, change category or place, archive or restore, delete (only without history),
//! and the "Delete account?" confirmation.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ControlSize, Field, Kit, Select, SelectAppearance, SelectState};

use super::add_account::category_options;
use crate::app::App;
use crate::model::{AccountCategory, AccountId};
use crate::ui::{ConfirmDialog, FormDialog, LabeledInput, TextDraft};

/// The form's state while the dialog is open.
#[derive(Clone, Debug)]
pub struct EditAccount {
    pub id: AccountId,
    pub name: TextDraft,
    pub category: AccountCategory,
    pub category_menu: SelectState,
    /// Where it is held; optional.
    pub place: TextDraft,
}

impl Default for EditAccount {
    fn default() -> EditAccount {
        EditAccount {
            id: AccountId::default(),
            name: TextDraft::default(),
            category: AccountCategory::Cash,
            category_menu: SelectState::default(),
            place: TextDraft::default(),
        }
    }
}

fn form(s: &mut App) -> &mut EditAccount {
    s.networth.edit.get_or_insert_with(EditAccount::default)
}

/// Mounts "Edit account" and "Delete account?" in `layer` while they're open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.networth.edit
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
                    form(s).category = c;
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
            Some(w) => col().w_full().gap(6.0).child(category).child(text(w).font(k.ty.small).color(k.c.text_muted).wrap().role("status").key("networth/edit/category-links")),
            None => category,
        };
        let place = super::places::held_at(s, k, "networth/edit", (&f.place, f.category == AccountCategory::Crypto), |s: &mut App| &mut form(s).place);
        let has_history = s.data.account_has_history(f.id);
        let (message, button) = if account.archived {
            (
                "Archived: left out of Update balances. Its history stays in past snapshots.",
                Button::new("Restore account").disabled(crate::ui::edits::locked()).on_press(|s: &mut App, _: &mut Tx| s.set_account_archived(false)).control_size(ControlSize::Regular).build(k),
            )
        } else if has_history {
            (
                "Archive an account you've closed: it leaves Update balances, and past snapshots keep its balances.",
                Button::new("Archive account").disabled(crate::ui::edits::locked()).on_press(|s: &mut App, _: &mut Tx| s.set_account_archived(true)).control_size(ControlSize::Regular).build(k),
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
            .pt(14.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(text(message).font(k.ty.small).color(k.c.text_muted).wrap())
            .child(row().child(button.key("networth/edit/manage")));
        FormDialog::new("networth/edit", "Edit account")
            .open(true)
            .field(name)
            .field(category)
            .field(place)
            .field(manage)
            .submit("Save", |s: &mut App, _: &mut Tx| {
                s.submit_edit_account();
            })
            .on_cancel(|s: &mut App, _: &mut Tx| s.networth.edit = None)
            .build(k, layer);
    }
    if let Some(id) = s.networth.delete_account
        && let Some(a) = s.data.account(id)
    {
        // B4: what goes with it beyond the account (said only when there is something).
        let removed = if s.data.paid_in.iter().any(|p| p.account == id) || s.data.holdings.iter().any(|h| h.account == id && h.cost.is_some()) {
            " Its amounts between snapshots and the costs of its holdings will also be removed."
        } else { "" };
        let goals = match s.data.goals_using(id) {
            0 => String::new(),
            1 => " This account is used by 1 goal. Review it after deleting it.".to_owned(),
            n => format!(" This account is used by {n} goals. Review them after deleting it."),
        };
        // B3: a debt's bills keep their spending without the link, and its reminders pause.
        let links = if s.data.bills.iter().any(|b| b.debt == Some(id)) || s.data.reminders.iter().any(|r| r.debt == Some(id)) {
            format!(" Bills will stay in Expenses without the link to {}. Its reminders will be paused.", a.name)
        } else { String::new() };
        ConfirmDialog::new(
            "networth/delete-account",
            format!("Delete “{}”?", a.name),
            // "Nothing else changes" only when nothing else is listed after it.
            if links.is_empty() && goals.is_empty() && removed.is_empty() {
                "It has no recorded balances, so nothing else changes. This can't be undone.".to_owned()
            } else {
                format!("It has no recorded balances. This can't be undone.{links}{goals}{removed}")
            },
        )
        .open(true)
        .confirm("Delete account", crate::instant::switching(|s: &mut App, _: &mut Tx| s.confirm_delete_account()))
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.delete_account = None)
        .build(k, layer);
    }
}
