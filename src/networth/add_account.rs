//! The "Add account" dialog: name, category, optional current balance.

use rune::{El, Tx};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectState};

use crate::app::App;
use crate::model::AccountCategory;
use crate::ui::{AmountDraft, AmountField, FormDialog, LabeledInput, TextDraft};

/// The form's state while the dialog is open.
#[derive(Clone, Debug)]
pub struct AddAccount {
    pub name: TextDraft,
    pub category: AccountCategory,
    pub category_menu: SelectState,
    /// Optional: when filled, recorded as the account's balance today.
    pub balance: AmountDraft,
}

impl Default for AddAccount {
    fn default() -> AddAccount {
        AddAccount {
            name: TextDraft::default(),
            category: AccountCategory::Cash,
            category_menu: SelectState::default(),
            balance: AmountDraft::default(),
        }
    }
}

/// `(group, label)` for the category picker; the label is also the chosen value.
pub(super) fn category_options() -> Vec<(&'static str, &'static str)> {
    AccountCategory::ALL
        .iter()
        .map(|c| (if c.kind() == crate::model::AccountKind::Asset { "Assets" } else { "Liabilities" }, c.label()))
        .collect()
}

fn add(s: &mut App) -> &mut AddAccount {
    // The dialog only exists while `add` is Some; a stray event after it closed edits a
    // throwaway form instead of panicking.
    s.networth.add.get_or_insert_with(AddAccount::default)
}

/// Mounts the dialog in `layer` while it's open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &s.networth.add else { return };
    let name = LabeledInput::new(&form.name, "Name")
        .placeholder("Everyday Checking")
        .key("networth/add/name")
        .build(k, |s: &mut App| &mut add(s).name);
    let category = Select::grouped("networth/add/category", &category_options())
        .appearance(SelectAppearance::Field)
        .fill()
        .label("Category")
        .current(Some(form.category.label()))
        .open_state(&form.category_menu, |s: &mut App| &mut add(s).category_menu)
        .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
            if let Some(c) = AccountCategory::ALL.into_iter().find(|c| c.label() == label) {
                add(s).category = c;
            }
        })
        .build(k, layer)
        .key("networth/add/category-trigger");
    let category = Field::new().label("Category").control(category).build(k);
    let help = if form.category.kind() == crate::model::AccountKind::Liability {
        "Optional. Enter what you owe as a positive amount."
    } else {
        "Optional. Recorded as today's balance."
    };
    let balance = AmountField::new(&form.balance, s.symbol())
        .label("Current balance")
        .help(help)
        .key("networth/add/balance")
        .build(k, |s: &mut App| &mut add(s).balance);
    FormDialog::new("networth/add", "Add account")
        .open(true)
        .field(name)
        .field(category)
        .field(balance)
        .submit("Add account", |s: &mut App, _: &mut Tx| {
            s.submit_add_account();
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_add_account())
        .build(k, layer);
}
