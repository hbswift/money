//! Thousands grouping drawn in a numeric field (`model::grouping` has the rule). Rune draws a
//! replacement for each digit that ends a group, the digit with a comma after it (`1,` over
//! the `1` of `1234`), without touching `TextEdit::text`, the undo history or "pristine". Each
//! `1,` is one unit for the caret, a click, a selection, Backspace and Delete, and every
//! displayed digit's edges are real offsets in the text; the accessibility value is the drawn
//! text; copy, cut and undo work on the text.
//!
//! **The text changes in one case only:** a correctly grouped number that arrives in one edit
//! (pasted, dropped or set by accessibility) has its commas taken out in [`draw`]
//! (`model::grouping::without_commas`, one undo step with that edit), so it looks the same and
//! keeps regrouping. Drawing alone never changes it.
//!
//! The replacements are given twice, both worked out from the text as it is:
//! - **by the view**, `TextInput::replace_ranges(commas(&edit.text))`: the element's own and
//!   the source of what is drawn, so every run of the view draws them right whatever happened
//!   to the draft (the runtime puts them on the field while it edits it, and takes them off
//!   again);
//! - **on the draft's `TextEdit`**, by [`draw`], wherever its text is set: built ([`edit`]),
//!   replaced ([`set_text`]) and after every edit (the field's `on_change`). Rune copies the
//!   draft's `TextEdit` into the field when the field gains focus without running the view
//!   (`sync_input_focus` in `runtime/input/focus/mod.rs`), and a copy without them would
//!   draw the caret and selection against the wrong characters until the next keystroke.
//!
//! Replacements an edit doesn't touch move with the text and still cover their own digit;
//! one an edit overlaps goes. So a draft whose replacements weren't drawn again can only
//! show a comma out of place until the view runs, never another digit.

use std::ops::Range;

use rune::TextEdit;

use crate::model::grouping;

/// The replacements that draw `text` grouped: `1234567.5` → `[(0..1, "1,"), (3..4, "4,")]`.
pub fn commas(text: &str) -> Vec<(Range<usize>, String)> {
    grouping::comma_after(text)
        .into_iter()
        .map(|i| {
            let digit = &text[i..i + 1];
            (i..i + 1, format!("{digit},"))
        })
        .collect()
}

/// What a numeric field held after its last change: its text and its undo and redo steps.
/// Kept beside the field's `TextEdit` in its draft, and kept by [`draw`], so a grouped number
/// arriving in one edit (a paste, a drop, accessibility's SetValue) can be told from typing
/// (`model::grouping::without_commas`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prior {
    text: String,
    undo: usize,
    redo: usize,
}

impl Prior {
    fn state(&self) -> grouping::State<'_> {
        grouping::State { text: &self.text, undo: self.undo, redo: self.redo }
    }
}

/// After a numeric field's text was set or changed: takes the commas out of a grouped number
/// that just arrived in one edit (one undo step with that edit, the caret mapped), puts on
/// `edit` the replacements that draw its text grouped, and remembers it in `prior`. The one
/// call wherever a numeric field's text is set: built ([`edit`]), replaced ([`set_text`]) and
/// in the field's `on_change`.
///
/// A `prior` out of date (the text replaced some other way) is caught: the commas are taken
/// out only when undoing the field's newest step gives back exactly `prior`'s text, so the
/// change is that one edit. Rune keeps no public content revision on a `TextEdit`; the undo is
/// tried on a copy, and only once the text has passed the rule's other tests (rarely).
pub fn draw(edit: &mut TextEdit, prior: &mut Prior) {
    let (undo, redo) = edit.history_len();
    let now = grouping::State { text: &edit.text, undo, redo };
    if let Some(plain) = grouping::without_commas(prior.state(), now)
        && undoes_to(edit, &prior.text)
    {
        edit.amend_text(plain);
    }
    edit.set_replacements(commas(&edit.text));
    let (undo, redo) = edit.history_len();
    if prior.text != edit.text {
        prior.text.clone_from(&edit.text);
    }
    (prior.undo, prior.redo) = (undo, redo);
}

/// Whether undoing `edit`'s newest step gives back exactly `text` (tried on a copy).
fn undoes_to(edit: &TextEdit, text: &str) -> bool {
    let mut probe = edit.clone();
    probe.undo();
    probe.text == text
}

/// A numeric field's `TextEdit` holding `text`, drawn grouped, and its [`Prior`].
pub fn edit(text: impl Into<String>) -> (TextEdit, Prior) {
    let mut e = TextEdit::new(text);
    let mut prior = Prior::default();
    draw(&mut e, &mut prior);
    (e, prior)
}

/// Replaces a numeric field's text as the app sets it (focus kept, caret at the end, the
/// history and "pristine" start again), drawn grouped.
pub fn set_text(edit: &mut TextEdit, prior: &mut Prior, text: impl Into<String>) {
    edit.replace_text(text);
    draw(edit, prior);
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "grouping_own_tests.rs"]
mod own_tests;

#[cfg(test)]
#[path = "grouping_paste_tests.rs"]
mod paste_tests;
