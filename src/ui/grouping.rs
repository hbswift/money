//! Thousands grouping as an amount or a quantity is typed (`model::grouping` has the rule and
//! the caret's place). A numeric field keeps what it showed after its last edit (`seen`, in
//! its draft) and, in its `on_change`, calls [`after_edit`] before anything reads the text:
//!
//! ```ignore
//! .on_change(move |s: &mut App, _: &mut Tx| {
//!     let d = draft(s);
//!     grouping::after_edit(&mut d.edit, &mut d.seen);
//!     …
//! })
//! ```
//!
//! and gives its wrapper `.on_key_preview(grouping::comma_keys(lens))`, so Backspace just
//! after a grouping comma (Delete just before one) takes the digit beyond it rather than a
//! comma grouping would put straight back.
//!
//! The regrouping goes through `TextEdit::amend_text`, which folds it into the edit that
//! caused it: one ⌘Z undoes a keystroke and its regrouping together, the typing run stays one
//! undo step, and a field left at its prefilled text stays pristine (Update balances' "Kept").

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::model::grouping;

/// After an edit to `edit`: regroups it when the rule says so, putting the caret after the
/// same character, and records what it now shows in `seen`.
pub fn after_edit(edit: &mut TextEdit, seen: &mut String) {
    if edit.preedit().is_none()
        && edit.anchor == edit.focus
        && let Some(r) = grouping::regroup(Some(seen.as_str()), &edit.text, edit.focus)
    {
        edit.amend_text(r.text);
        if edit.focus != r.caret {
            edit.set_caret(r.caret);
        }
    }
    seen.clone_from(&edit.text);
}

/// `text` as typing would show it (`1234.50` → `1,234.50`): for a field's prefilled value.
pub fn shown(text: String) -> String {
    grouping::group(&text).unwrap_or(text)
}

/// A key preview for a numeric field's wrapper: plain Backspace with the caret just after a
/// grouping comma selects the digit before it with the comma (Delete: the comma and the digit
/// after), and lets the key go on to the field, which deletes that. Never takes the key.
pub fn comma_keys<S: 'static>(edit: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static) -> impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static {
    move |s: &mut S, ev: &KeyEvent, _: &mut Tx| {
        let back = match ev.key {
            Key::Backspace => true,
            Key::Delete => false,
            _ => return false,
        };
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || ev.mods.logo {
            return false;
        }
        let e = edit(s);
        if e.anchor == e.focus
            && e.preedit().is_none()
            && let Some((a, b)) = grouping::comma_neighbour(&e.text, e.focus, back)
        {
            e.set_selection(a, b);
        }
        false
    }
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;
