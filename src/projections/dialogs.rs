//! The scenario name dialog (new / rename) and the delete confirmation.

use rune::{El, Tx};
use rune_kit::Kit;

use super::NameForm;
use crate::app::App;
use crate::ui::{ConfirmDialog, FormDialog, LabeledInput};

fn form(s: &mut App) -> &mut NameForm {
    // The dialog only exists while `name_form` is Some; a stray late event edits a throwaway.
    s.projections.name_form.get_or_insert_with(NameForm::default)
}

pub fn build(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.projections.name_form {
        let (title, submit, description) = match f.renaming {
            Some(_) => ("Rename scenario", "Rename", None),
            None => (
                "New scenario",
                "Add scenario",
                Some("It starts from the Expected defaults; set any account's rate and monthly amount after."),
            ),
        };
        let name = LabeledInput::new(&f.name, "Name")
            .placeholder("Retire at 55")
            .key("projections/name/name")
            .build(k, |s: &mut App| &mut form(s).name);
        let mut d = FormDialog::new("projections/name", title)
            .open(true)
            .field(name)
            .submit(submit, crate::instant::switching(|s: &mut App, _: &mut Tx| {
                s.submit_scenario_name();
            }))
            .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_scenario_name());
        if let Some(desc) = description {
            d = d.description(desc);
        }
        d.build(k, layer);
    }
    if let Some(sc) = s.projections.deleting.and_then(|id| s.data.scenario(id)) {
        ConfirmDialog::new(
            "projections/delete",
            format!("Delete “{}”?", sc.name),
            "Its line and every assumption set in it go. Your accounts and balances aren't touched.",
        )
        .open(true)
        .confirm("Delete scenario", crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.confirm_delete_scenario();
        }))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_delete_scenario())
        .build(k, layer);
    }
}
