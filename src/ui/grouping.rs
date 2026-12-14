//! Thousands grouping drawn in a numeric field (`model::grouping` has the rule). The field's
//! text is never changed: Rune draws a replacement for each digit that begins a group, the
//! digit with a comma before it, without touching `TextEdit::text`, the undo history or
//! "pristine". Each `,2` is one unit for the caret, a click, a selection, Backspace and
//! Delete; the accessibility value is the drawn text; copy, cut and undo work on the text.
//!
//! The replacements are given twice, both worked out from the text as it is:
//! - **by the view**, `TextInput::replace_ranges(commas(&edit.text))`: the element's own, so
//!   every run of the view draws them right whatever happened to the draft (the runtime puts
//!   them on the field while it edits it, and takes them off again);
//! - **on the draft's `TextEdit`** ([`draw`]), wherever its text is set: built ([`edit`]),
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

/// The replacements that draw `text` grouped: `1234567.5` → `[(1..2, ",2"), (4..5, ",5")]`.
pub fn commas(text: &str) -> Vec<(Range<usize>, String)> {
    grouping::group_starts(text)
        .into_iter()
        .map(|i| {
            let digit = &text[i..i + 1];
            (i..i + 1, format!(",{digit}"))
        })
        .collect()
}

/// Puts on `edit` the replacements that draw its text grouped (none when it isn't a number
/// or holds a comma).
pub fn draw(edit: &mut TextEdit) {
    edit.set_replacements(commas(&edit.text));
}

/// A numeric field's `TextEdit` holding `text`, drawn grouped.
pub fn edit(text: impl Into<String>) -> TextEdit {
    let mut e = TextEdit::new(text);
    draw(&mut e);
    e
}

/// Replaces a numeric field's text as the app sets it (focus kept, caret at the end, the
/// history and "pristine" start again), drawn grouped.
pub fn set_text(edit: &mut TextEdit, text: impl Into<String>) {
    edit.replace_text(text);
    draw(edit);
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "grouping_own_tests.rs"]
mod own_tests;
