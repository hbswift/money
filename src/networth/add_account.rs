//! The "Add account" dialog: name, category, optional current balance, a credit card's optional limit,
//! and where it is held.

use rune::{El, Tx, col, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectState};

use crate::app::App;
use crate::model::tiers::{AssetClass, Breakdown};
use crate::model::{Account, AccountCategory, AccountId};
use crate::ui::{AmountDraft, AmountField, FormDialog, LabeledInput, TextDraft, buttons, theme};

/// The form's state while the dialog is open.
#[derive(Clone, Debug)]
pub struct AddAccount {
    pub name: TextDraft,
    pub category: AccountCategory,
    pub category_menu: SelectState,
    /// Optional: when filled, recorded as the account's balance today.
    pub balance: AmountDraft,
    /// A credit card's limit; optional, and only shown for one.
    pub credit_limit: AmountDraft,
    /// Where it is held ("Fidelity"); optional.
    pub place: TextDraft,
    /// Staged Net worth › Overview breakdown overrides (committed with the account).
    pub breakdown: Option<Breakdown>,
    /// Inline status or conflict message after a category change.
    pub category_notice: Option<String>,
    /// True when a category change caused the default primary class to match `split.second_class`.
    pub conflict: bool,
    /// When remounting after closing Net worth choices, return focus to Change.
    pub focus_breakdown_change: bool,
    /// Accounts added since the dialog opened ("Add another"), oldest first.
    pub added: Vec<AccountId>,
}

/// Where focus goes when the dialog opens and after "Add another".
pub const FIRST_FIELD: &str = "networth/add/name";

impl AddAccount {
    /// Ready for the next account: the category and the place are kept, the rest
    /// is cleared, and the next account starts with category defaults.
    pub fn next(&mut self) {
        self.name = TextDraft::default();
        self.balance = AmountDraft::default();
        self.credit_limit = AmountDraft::default();
        self.breakdown = None;
        self.category_notice = None;
        self.conflict = false;
        self.focus_breakdown_change = false;
    }

    /// Updates category, recomputing unmodified defaults and flagging conflicts or kind resets.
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

impl Default for AddAccount {
    fn default() -> AddAccount {
        AddAccount {
            name: TextDraft::default(),
            category: AccountCategory::Cash,
            category_menu: SelectState::default(),
            balance: AmountDraft::default(),
            credit_limit: AmountDraft::default(),
            place: TextDraft::default(),
            breakdown: None,
            category_notice: None,
            conflict: false,
            focus_breakdown_change: false,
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
    if s.networth.choices.as_ref().is_some_and(|c| c.is_child_of_add()) {
        return;
    }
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
                add(s).set_category(c);
            }
        })
        .build(k, layer)
        .key("networth/add/category-trigger");
    let category = Field::new().label("Category").control(category).build(k);
    let card = form.category == AccountCategory::CreditCard;
    let help = if card {
        "Optional. Use a minus sign for a credit."
    } else if form.category.kind() == crate::model::AccountKind::Liability {
        "Optional. What you owe, as a positive amount; a debt paid over is a negative one."
    } else {
        "Optional. Recorded as today's balance. An overdrawn account is a negative amount."
    };
    let balance = AmountField::new(&form.balance, s.money_fmt())
        .label("Current balance")
        .help(help)
        .key("networth/add/balance")
        .build(k, |s: &mut App| &mut add(s).balance);
    let amounts = if card {
        let limit = super::credit::field(s, k, "networth/add", &form.credit_limit, |s: &mut App| &mut add(s).credit_limit);
        row().w_full().gap(12.0).items_start()
            .child(col().grow(1.0).w(0.0).child(balance))
            .child(col().grow(1.0).w(0.0).child(limit))
    } else {
        balance
    };
    let place = super::places::held_at(s, k, "networth/add", (&form.place, form.category == AccountCategory::Crypto), |s: &mut App| &mut add(s).place);
    let summary_text = super::choices::summary_line(form.category, form.breakdown, false);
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
                .on_press(|s: &mut App, _: &mut Tx| s.open_choices_from_add())
                .build(k)
                .key("networth/add/breakdown-change");
            if form.focus_breakdown_change { btn.autofocus() } else { btn }
        });
    let breakdown_block = match &form.category_notice {
        Some(msg) => col()
            .w_full()
            .gap(4.0)
            .child(summary_row)
            .child(
                text(msg.clone())
                    .font(k.ty.small)
                    .color(if form.conflict { k.c.danger.fg } else { k.c.text_muted })
                    .wrap()
                    .role(if form.conflict { "alert" } else { "status" })
                    .key("networth/add/breakdown-notice"),
            ),
        None => summary_row,
    };
    let mut dialog = FormDialog::new("networth/add", "Add account")
        .open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "networth/add"))
        .field(name)
        .field(category)
        .field(amounts)
        .field(place)
        .field(breakdown_block)
        .submit("Add account", crate::instant::switching(|s: &mut App, tx: &mut Tx| {
            if s.networth.add.as_ref().is_some_and(|f| f.conflict) {
                tx.focus("networth/add/breakdown-change", true);
                return;
            }
            s.submit_add_account();
        }))
        .secondary("Add another", crate::instant::switching(|s: &mut App, tx: &mut Tx| {
            if s.networth.add.as_ref().is_some_and(|f| f.conflict) {
                tx.focus("networth/add/breakdown-change", true);
                return;
            }
            s.submit_add_account_and_stay(tx);
        }))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_add_account());
    if let Some(last) = form.added.last().and_then(|id| s.data.account(*id)) {
        dialog = dialog.saved(Some(added_line(s, last, form.added.len()))).description(KEPT).cancel_label("Done");
    }
    dialog.build(k, layer);
}

/// What "Add another" keeps, said under the title once it has saved something.
const KEPT: &str = "The category and the place are kept from the last account; everything else is cleared. Press Esc when you're done.";

/// "Added Roth IRA · Retirement · $48,315.94. 4 accounts added."
fn added_line(s: &App, last: &Account, n: usize) -> String {
    let mut what = vec![last.name.clone(), last.category.label().to_owned()];
    what.extend(last.place().map(str::to_owned));
    if let Some(b) = s.data.latest_balance(last.id) {
        what.push(if last.is_liability() { crate::ui::owed_words(b, s.money_fmt()) } else { b.format(s.money_fmt()) });
    }
    let what = what.join(" \u{b7} ");
    if n == 1 { format!("Added {what}.") } else { format!("Added {what}. {n} accounts added.") }
}
