//! The "Add account" dialog: name, category, optional current balance, and where it is held.

use rune::{El, Tx};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectState};

use crate::app::App;
use crate::model::{Account, AccountCategory, AccountId};
use crate::ui::{AmountDraft, AmountField, FormDialog, LabeledInput, TextDraft};

/// The form's state while the dialog is open.
#[derive(Clone, Debug)]
pub struct AddAccount {
    pub name: TextDraft,
    pub category: AccountCategory,
    pub category_menu: SelectState,
    /// Optional: when filled, recorded as the account's balance today.
    pub balance: AmountDraft,
    /// Where it is held ("Fidelity"); optional.
    pub place: TextDraft,
    /// Accounts added since the dialog opened ("Add another"), oldest first.
    pub added: Vec<AccountId>,
}

/// Where focus goes when the dialog opens and after "Add another".
pub const FIRST_FIELD: &str = "networth/add/name";

impl AddAccount {
    /// Ready for the next account: the category and the place are kept, name and balance
    /// cleared.
    pub fn next(&mut self) {
        self.name = TextDraft::default();
        self.balance = AmountDraft::default();
    }
}

impl Default for AddAccount {
    fn default() -> AddAccount {
        AddAccount {
            name: TextDraft::default(),
            category: AccountCategory::Cash,
            category_menu: SelectState::default(),
            balance: AmountDraft::default(),
            place: TextDraft::default(),
            added: Vec::new(),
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
        "Optional. What you owe, as a positive amount; a card paid over is a negative one."
    } else {
        "Optional. Recorded as today's balance. An overdrawn account is a negative amount."
    };
    let balance = AmountField::new(&form.balance, s.symbol())
        .label("Current balance")
        .help(help)
        .key("networth/add/balance")
        .build(k, |s: &mut App| &mut add(s).balance);
    let place = super::places::held_at(s, k, "networth/add", (&form.place, form.category == AccountCategory::Crypto), |s: &mut App| &mut add(s).place);
    let mut dialog = FormDialog::new("networth/add", "Add account")
        .open(true)
        .field(name)
        .field(category)
        .field(balance)
        .field(place)
        .submit("Add account", crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.submit_add_account();
        }))
        .secondary("Add another", crate::instant::switching(|s: &mut App, tx: &mut Tx| s.submit_add_account_and_stay(tx)))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_add_account());
    if let Some(last) = form.added.last().and_then(|id| s.data.account(*id)) {
        dialog = dialog.saved(Some(added_line(s, last, form.added.len()))).description(KEPT).cancel_label("Done");
    }
    dialog.build(k, layer);
}

/// What "Add another" keeps, said under the title once it has saved something.
const KEPT: &str = "The category and the place are kept from the last account; name and balance are cleared. Press Esc when you're done.";

/// "Added Roth IRA · Retirement · $48,315.94. 4 accounts added."
fn added_line(s: &App, last: &Account, n: usize) -> String {
    let mut what = vec![last.name.clone(), last.category.label().to_owned()];
    what.extend(last.place().map(str::to_owned));
    if let Some(b) = s.data.latest_balance(last.id) {
        what.push(if last.is_liability() { crate::ui::owed_words(b, s.symbol()) } else { b.format(s.symbol()) });
    }
    let what = what.join(" \u{b7} ");
    if n == 1 { format!("Added {what}.") } else { format!("Added {what}. {n} accounts added.") }
}
