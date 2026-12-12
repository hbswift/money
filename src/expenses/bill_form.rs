//! The bill dialog (add and edit) and the delete confirmation.
//!
//! The dialog opens on the category. "Add bill" (or Enter) saves the bill and closes. For a run
//! of bills, "Add another" (or Command-Enter, from any field) saves and keeps the dialog open
//! with the date and category kept, the rest cleared and focus back on the category, until Esc
//! (or Done). A kept value is replaced by typing: the date field's parts take digits over what
//! they hold, and the category list jumps to what is typed.

use rune::{El, Tx};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectOption, SelectState};

use super::summary::category_label;
use super::tag_input::TagsDraft;
use crate::app::App;
use crate::model::{Bill, BillId, CategoryId, Date};
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, DateDraft, DateInput, FormDialog, LabeledInput, TextDraft};

/// Where focus goes when the dialog opens and after each bill is added.
pub const FIRST_FIELD: &str = "expenses/bill/category-trigger";

/// The bill form's state while the dialog is open.
#[derive(Clone, Debug, Default)]
pub struct BillForm {
    /// The bill being edited; `None` when adding.
    pub editing: Option<BillId>,
    pub date: DateDraft,
    pub category: Option<CategoryId>,
    pub category_menu: SelectState,
    pub category_error: Option<String>,
    pub amount: AmountDraft,
    pub payee: TextDraft,
    pub note: TextDraft,
    /// The bill's tags as chips, the one being typed, and the list of matches.
    pub tags: TagsDraft,
    /// Bills added since the dialog opened, oldest first.
    pub added: Vec<BillId>,
}

impl BillForm {
    /// An empty form dated `date`.
    pub fn new(date: Date, category: Option<CategoryId>) -> BillForm {
        BillForm { date: DateDraft::new(date), category, ..BillForm::default() }
    }

    /// The form prefilled with `bill`.
    pub fn edit(bill: &Bill) -> BillForm {
        BillForm {
            editing: Some(bill.id),
            date: DateDraft::new(bill.date),
            category: Some(bill.category),
            amount: AmountDraft::new(Some(bill.amount)),
            payee: TextDraft::new(&bill.payee),
            note: TextDraft::new(&bill.note),
            tags: TagsDraft::of(&bill.tags),
            ..BillForm::default()
        }
    }

    /// Ready for the next bill: date and category kept, everything else cleared.
    pub fn next(&mut self) {
        self.amount = AmountDraft::default();
        self.payee = TextDraft::default();
        self.note = TextDraft::default();
        self.tags = TagsDraft::default();
        self.category_error = None;
        self.date.error = None;
    }
}

fn form(s: &mut App) -> &mut BillForm {
    // The dialog only exists while `form` is Some; a stray event after it closed edits a
    // throwaway form instead of panicking.
    s.expenses.form.get_or_insert_with(BillForm::default)
}

/// Mounts the bill dialog in `layer` while it's open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.expenses.form else { return };
    let d = &s.data;
    let date = DateInput::new(&f.date).label("Date").key("expenses/bill/date").build(k, layer, |s: &mut App| &mut form(s).date);
    // Active categories, plus the bill's own if it has since been archived.
    let mut shown: Vec<_> = d.categories.iter().filter(|c| !c.archived || Some(c.id) == f.category).collect();
    shown.sort_by_key(|c| !c.utility); // stable: utilities first, each group in list order
    let options: Vec<SelectOption> = shown
        .into_iter()
        .map(|c| {
            SelectOption::new(c.id.to_string(), category_label(d, c.id)).group(if c.utility { "Utilities" } else { "Other spending" })
        })
        .collect();
    let current = f.category.map(|c| c.to_string());
    let category = Select::options("expenses/bill/category", &options)
        .appearance(SelectAppearance::Field)
        .fill()
        .label("Category")
        .placeholder("Choose…")
        .invalid(f.category_error.is_some())
        .current(current.as_deref())
        .open_state(&f.category_menu, |s: &mut App| &mut form(s).category_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let f = form(s);
            f.category = id.parse().ok().map(CategoryId);
            f.category_error = None;
        })
        .build(k, layer)
        .key(FIRST_FIELD);
    let category = Field::new().label("Category").control(category).error_opt(f.category_error.clone()).build(k);
    let amount = AmountField::new(&f.amount, s.symbol())
        .label("Amount")
        .help("A refund is a negative amount.")
        .key("expenses/bill/amount")
        .build(k, |s: &mut App| &mut form(s).amount);
    let payee = LabeledInput::new(&f.payee, "Payee")
        .placeholder("Optional")
        .key("expenses/bill/payee")
        .build(k, |s: &mut App| &mut form(s).payee);
    let note = LabeledInput::new(&f.note, "Note")
        .placeholder("Optional")
        .key("expenses/bill/note")
        .build(k, |s: &mut App| &mut form(s).note);
    let (tags, tag_list) = super::tag_input::field(s, k, f);
    let editing = f.editing.is_some();
    let mut dialog = FormDialog::new("expenses/bill", if editing { "Edit bill" } else { "Add bill" })
        .open(true)
        .width(440.0)
        .field(date)
        .field(category)
        .field(amount)
        .field(payee)
        .field(note)
        .field(tags)
        .submit(if editing { "Save" } else { "Add bill" }, |s: &mut App, _: &mut Tx| {
            s.submit_bill_form();
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_bill_form());
    if !editing {
        dialog = dialog.secondary("Add another", |s: &mut App, tx: &mut Tx| s.submit_bill_form_and_stay_tx(tx));
    }
    if let Some(last) = f.added.last().and_then(|id| d.bill(*id)) {
        let n = f.added.len();
        let mut what = vec![category_label(d, last.category), last.amount.format(s.symbol()), last.date.short()];
        if !last.payee.is_empty() {
            what.insert(0, last.payee.clone());
        }
        let what = what.join(" \u{b7} ");
        let line = if n == 1 { format!("Added {what}.") } else { format!("Added {what}. {n} bills added.") };
        dialog = dialog
            .saved(Some(line))
            .description("The date and category are kept from the last bill; typing in either replaces it. Press Esc when you're done.")
            .cancel_label("Done");
    }
    dialog.build(k, layer);
    // The list of matching tags hangs under the field, above the dialog.
    layer.extend(tag_list);
}

/// "Delete this bill?" while one is waiting for confirmation.
pub fn delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(bill) = s.expenses.delete.and_then(|id| s.data.bill(id)) else { return };
    let what = format!(
        "{} · {} · {}. This can't be undone.",
        category_label(&s.data, bill.category),
        bill.amount.format(s.symbol()),
        bill.date.short()
    );
    ConfirmDialog::new("expenses/delete-bill", "Delete this bill?", what)
        .open(true)
        .confirm("Delete bill", |s: &mut App, _: &mut Tx| s.confirm_delete_bill())
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.delete = None)
        .build(k, layer);
}
