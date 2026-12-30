//! Add income's Source field with its suggestions (B2, Entry and editing 5): the book's
//! sources that start with what is typed, six at most, the most recent first, listed under
//! the field. The arrows move in the list and Return takes the highlighted one (the field
//! keeps the focus); Escape shuts the list before the dialog; Tab moves on and keeps what was
//! typed, chosen or not. A click takes a row. Text that matches no source is a new spelling.
//!
//! As with the bill form's tags (`expenses::tag_input`), the keys are caught in
//! `on_key_preview` on the field's wrapper, and the list hangs outside the dialog (pushed to
//! the layer after it), so the field's accessible description says what it offers.
//!
//! Keys: the field `cashflow/receipt/source`, the list `cashflow/receipt/sources` with rows
//! `cashflow/receipt/source-{i}`.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, Placement, popover};

use super::receipt_form::ReceiptForm;
use crate::app::App;

pub const INPUT: &str = "cashflow/receipt/source";

/// The suggestions for the form's typed source (none while it is shut or unfocused).
pub fn shown(s: &App, f: &ReceiptForm) -> Vec<String> {
    if f.source_closed || !f.source.edit.focused {
        return Vec::new();
    }
    let sources = super::income::cached_sources(s);
    crate::model::income::source_suggestions_from(&sources, &f.source.edit.text)
}

/// Takes suggestion `i`: the field holds it, the caret at its end, the focus kept.
fn take(f: &mut ReceiptForm, name: &str) {
    let mut edit = TextEdit::new(name);
    edit.set_caret(name.len());
    edit.focused = f.source.edit.focused;
    f.source.edit = edit;
    f.source.error = None;
    f.source_closed = true;
}

/// The arrows, Return and Escape while the list is up (true: used here).
pub fn on_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if !matches!(ev.key, Key::Down | Key::Up | Key::Enter | Key::Escape) {
        return false;
    }
    let Some(f) = s.cashflow.form.as_ref() else { return false };
    let list = shown(s, f);
    if list.is_empty() {
        return false;
    }
    let Some(f) = s.cashflow.form.as_mut() else { return false };
    let n = list.len();
    let at = f.source_pick.min(n - 1);
    match &ev.key {
        Key::Down => f.source_pick = (at + 1) % n,
        Key::Up => f.source_pick = (at + n - 1) % n,
        Key::Enter if !ev.mods.cmd => take(f, &list[at]),
        Key::Escape => f.source_closed = true,
        _ => return false,
    }
    true
}

/// The list under the field, while it has something to offer.
pub fn list(k: &Kit, f: &ReceiptForm, names: &[String]) -> Option<El> {
    if names.is_empty() {
        return None;
    }
    let chosen = f.source_pick.min(names.len() - 1);
    let rows: Vec<El> = names.iter().enumerate().map(|(i, name)| {
        let pick = name.clone();
        let r = row().key(format!("cashflow/receipt/source-{i}")).w_full().h(32.0).px(8.0).items_center().radius(8.0)
            .role("option").label(name.clone()).a11y_selected(i == chosen)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                if let Some(f) = s.cashflow.form.as_mut() {
                    take(f, &pick);
                }
                tx.focus(INPUT, false);
            })
            .child(text(name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate());
        let r = k.interactive(r);
        if i == chosen { r.fill(k.c.hover) } else { r }
    }).collect();
    // A press in the list keeps the field's focus (the list shows only while it has it).
    let rows = col().key("cashflow/receipt/sources").w(260.0).padding(4.0).role("listbox").label("Sources").preserve_focus_on_press(true).children(rows);
    Some(popover::anchored(k, popover::raised(k, rows, k.radius.md), INPUT, Placement::BottomEnd, 4.0))
}

/// What the field offers, for its accessible description.
pub fn offered(names: &[String]) -> Option<String> {
    (!names.is_empty()).then(|| format!("Suggestions: {}. Up and down arrows choose, Return takes one.", names.join(", ")))
}
