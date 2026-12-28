//! The categories dialog: every category with its utility flag and how many bills use it; add,
//! edit (rename, utility or not), archive / restore, and delete when no bill uses it.
//!
//! One dialog at a time: the list, the add / edit form, or the delete confirmation. The form
//! and the confirmation go back to the list when they close.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Dialog, Kit};

use crate::app::App;
use crate::model::{CategoryId, ExpenseCategory};
use crate::ui::{ConfirmDialog, FormDialog, LabeledInput, TextDraft, buttons};

/// Which part of the categories dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoriesDialog {
    List,
    /// The add / edit form, its state in `Ui::category_form`.
    Edit,
    Delete(CategoryId),
}

/// The add / edit category form.
#[derive(Clone, Debug, Default)]
pub struct CategoryForm {
    /// The category being edited; `None` when adding.
    pub editing: Option<CategoryId>,
    pub name: TextDraft,
    pub utility: bool,
}

fn form(s: &mut App) -> &mut CategoryForm {
    &mut s.expenses.category_form
}

/// Mounts whichever part of the dialog is open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    match &s.expenses.categories {
        None => {}
        Some(CategoriesDialog::List) => list(s, k, layer),
        Some(CategoriesDialog::Edit) => edit(k, layer, &s.expenses.category_form),
        Some(CategoriesDialog::Delete(id)) => {
            let Some(c) = s.data.category(*id) else { return };
            ConfirmDialog::new(
                "expenses/category-delete",
                format!("Delete “{}”?", c.name),
                "No bill uses this category. This can't be undone.",
            )
            .open(true)
            .confirm("Delete category", |s: &mut App, tx: &mut Tx| {
                s.confirm_delete_category();
                s.land_switch(tx);
            })
            .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.categories = Some(CategoriesDialog::List))
            .build(k, layer);
        }
    }
}

fn list(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let d = &s.data;
    let add = buttons::section_add("New category")
        .on_press(|s: &mut App, _: &mut Tx| s.open_add_category())
        .build(k)
        .key("expenses/categories/add");
    // Active categories first, then archived ones, each in list order.
    let mut cats: Vec<&ExpenseCategory> = d.categories.iter().collect();
    cats.sort_by_key(|c| c.archived);
    let rows = col().key("expenses/categories/list").w_full().children(cats.into_iter().map(|c| category_row(s, k, c)));
    // Changes save as they're made, so there is nothing to cancel: a kit dialog with one Done
    // button (Enter and Esc close it too) rather than a FormDialog's Cancel / submit pair.
    let done = Button::new("Done")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut App, _: &mut Tx| s.close_categories())
        .build(k)
        .default_button()
        .key("expenses/categories/done");
    Dialog::new("expenses/categories", "Categories")
        .description(
            "Utility categories make up the utilities totals and the Utilities only view. Archived \
             categories stay on their bills and in past totals, but aren't offered for new bills.",
        )
        .open(true)
        .width(540.0)
        .fit()
        .body_padded(true)
        .body_scrollable(true)
        .close_button(false)
        .child(col().w_full().gap(12.0).child(row().w_full().child(add)).child(rows))
        .footer(row().gap(8.0).child(done))
        .on_close_tx(|s: &mut App, _: &mut Tx| s.close_categories())
        .build(k, layer);
}

fn category_row(s: &App, k: &Kit, c: &ExpenseCategory) -> El {
    let id = c.id;
    let used = s.data.category_bill_count(id);
    let mut facts = Vec::new();
    if c.utility {
        facts.push("Utility".to_owned());
    }
    if c.archived {
        facts.push("Archived".to_owned());
    }
    facts.push(match used {
        0 => "No bills".to_owned(),
        1 => "1 bill".to_owned(),
        n => format!("{} bills", crate::model::group_thousands(n as u64)),
    });
    let ink = if c.archived { k.c.text_muted } else { k.c.text_base };
    let names = row()
        .items_center()
        .gap(10.0)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(text(c.name.clone()).font(k.ty.ui_medium).color(ink).single_line().truncate().shrink().min_w(0.0))
        .child(text(facts.join(" · ")).font(k.ty.small).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0));
    let small = |label: &str| buttons::row_edit(label.to_owned());
    let mut actions = row().gap(6.0).items_center().child(
        small("Edit").on_press(move |s: &mut App, _: &mut Tx| s.open_edit_category(id)).build(k).key(format!("expenses/category-{id}/edit")),
    );
    actions = if c.archived {
        actions.child(
            small("Restore")
                .on_press(move |s: &mut App, _: &mut Tx| s.archive_category(id, false))
                .build(k)
                .key(format!("expenses/category-{id}/restore")),
        )
    } else {
        actions.child(
            small("Archive")
                .on_press(move |s: &mut App, _: &mut Tx| s.archive_category(id, true))
                .build(k)
                .key(format!("expenses/category-{id}/archive")),
        )
    };
    if !s.data.category_in_use(id) {
        actions = actions.child(
            buttons::build_danger(
                buttons::row_danger("Delete")
                    .on_press(move |s: &mut App, _: &mut Tx| s.expenses.categories = Some(CategoriesDialog::Delete(id))),
                k,
            )
            .key(format!("expenses/category-{id}/delete")),
        );
    }
    row()
        .key(format!("expenses/category-{id}"))
        .w_full()
        .min_h(38.0)
        .gap(8.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(names)
        .child(actions)
}

fn edit(k: &Kit, layer: &mut Vec<El>, f: &CategoryForm) {
    let name = LabeledInput::new(&f.name, "Name")
        .placeholder("Pet care")
        .key("expenses/category/name")
        .build(k, |s: &mut App| &mut form(s).name);
    let utility = Checkbox::new(f.utility)
        .label("Utility")
        .description("Counted in the utilities total and shown in the Utilities only view.")
        .on_toggle(|s: &mut App| {
            let f = form(s);
            f.utility = !f.utility;
        })
        .build(k)
        .key("expenses/category/utility");
    let editing = f.editing.is_some();
    FormDialog::new("expenses/category", if editing { "Edit category" } else { "New category" })
        .open(true)
        .field(name)
        .field(utility)
        .submit(if editing { "Save" } else { "Add category" }, |s: &mut App, tx: &mut Tx| {
            s.submit_category_form();
            s.land_switch(tx);
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.categories = Some(CategoriesDialog::List))
        .build(k, layer);
}
