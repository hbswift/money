//! Thousands grouping as an amount or a quantity is typed (`model::grouping` has the rule, the
//! two states and the caret's place). A numeric field keeps a [`Typing`] beside its
//! `TextEdit` in its draft, and its draft implements [`Numeric`]. The field then has three
//! hooks, all built from one lens to the draft:
//!
//! ```ignore
//! TextInput::new(&d.edit)
//!     .on_edit(grouping::edit_lens(|s: &mut App| &mut s.form.amount))
//!     .on_change(|s: &mut App, _: &mut Tx| grouping::after_edit(&mut s.form.amount))
//!     .build(k)
//!     .on_key_preview(grouping::comma_keys(|s: &mut App| &mut s.form.amount))
//! ```
//!
//! **Knowing the edit exactly.** Rune gives `on_change` no "text before". But every edit the
//! runtime makes to a focused field (typing, Backspace and Delete, paste, cut, undo, IME, the
//! field's menu, a drop) runs through `with_focused_state_dyn` (`runtime/input/keys.rs`) or
//! `edit_input_at_path` (`runtime/selection/drag/apply.rs`), and both call the field's
//! `on_edit` lens to reach the `TextEdit` *before* the edit is applied (to read the text for
//! `on_change` and the carets for `on_selection_change`), then again after it, then call
//! `on_change`. So the lens ([`edit_lens`]) records what it sees ([`Typing::note`]): the text
//! and selection whenever the text is the same as last time, and when the text has changed,
//! what it saw before. At `on_change` the last state seen with another text than the field
//! now holds is the field just before the edit, selection included, whoever set that text
//! (a handler replacing it is seen too). With that and the text after, `model::grouping`
//! knows exactly what the edit put in. An `on_key_preview` alone wouldn't do: a paste into a
//! focused field never passes through one.
//!
//! When the state just before isn't one the field was left in by grouping (a handler replaced
//! the text without [`Typing::set`]), its state is worked out from the text: the person's own
//! if any comma is out of grouping's places. When nothing usable was recorded the model fails
//! safe (a text with commas is left alone).
//!
//! The regrouping goes through `TextEdit::amend_text`, which folds it into the edit that
//! caused it: one ⌘Z undoes a keystroke and its regrouping together, the typing run stays one
//! undo step, and a field left at its prefilled text stays pristine (Update balances' "Kept").
//! While an input method is composing, or the edit leaves a selection, nothing is regrouped.

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::model::grouping;

/// The field as the lens saw it: its text and selection (ordered).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Look {
    text: String,
    selection: (usize, usize),
}

impl Look {
    fn of(edit: &TextEdit) -> Look {
        Look { text: edit.text.clone(), selection: (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus)) }
    }
}

/// A numeric field's grouping state, kept in its draft beside its `TextEdit`.
#[derive(Clone, Debug, Default)]
pub struct Typing {
    /// The text as grouping last left it.
    seen: String,
    /// Whether `seen`'s commas are the person's own (`model::grouping`'s two states).
    own: bool,
    /// What the lens saw last.
    last: Option<Look>,
    /// What it saw before the text last changed under it.
    earlier: Option<Look>,
}

impl Typing {
    /// The state of a field showing `text` (a prefilled value is Grouped; a text whose commas
    /// aren't where grouping puts them is the person's own).
    pub fn new(text: &str) -> Typing {
        Typing { seen: text.to_owned(), own: !grouping::is_grouped(text), last: None, earlier: None }
    }

    /// Replaces `edit`'s text as the app (not the person) sets it, keeping the state in step:
    /// the caret goes to the end, the focus stays, the history and "pristine" start again
    /// (`TextEdit::replace_text`). Use this, never `edit = TextEdit::new(..)`, for any numeric
    /// field whose draft is already shown.
    pub fn set(&mut self, edit: &mut TextEdit, text: impl Into<String>) {
        edit.replace_text(text);
        *self = Typing::new(&edit.text);
    }

    /// Records the field as the lens finds it (see the module header). Cheap when nothing
    /// changed: one comparison.
    pub fn note(&mut self, edit: &TextEdit) {
        match &mut self.last {
            Some(last) if last.text == edit.text => last.selection = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus)),
            _ => self.earlier = self.last.replace(Look::of(edit)),
        }
    }

    /// Whether `text`'s commas are the person's own: as grouping left it, or worked out.
    fn own_for(&self, text: &str) -> bool {
        if text == self.seen { self.own } else { !grouping::is_grouped(text) }
    }

    /// The field just before the edit that left `now`.
    fn before(&self, now: &str) -> Option<&Look> {
        match (&self.last, &self.earlier) {
            (Some(last), earlier) if last.text == now => earlier.as_ref(),
            (Some(last), _) => Some(last),
            (None, _) => None,
        }
    }
}

/// A draft holding a numeric field: its `TextEdit` and its [`Typing`].
pub trait Numeric {
    fn parts(&mut self) -> (&mut TextEdit, &mut Typing);
}

/// The field's `on_edit` lens: reaches the draft's `TextEdit`, noting what it sees.
pub fn edit_lens<S: 'static, D: Numeric + 'static>(draft: impl for<'a> Fn(&'a mut S) -> &'a mut D + Clone + 'static) -> impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + Clone + 'static {
    move |s| {
        let (edit, typing) = draft(s).parts();
        typing.note(edit);
        edit
    }
}

/// After an edit to the draft's field (first thing in its `on_change`): regroups or leaves it
/// as the rule says, putting the caret after the same character, and records the state.
pub fn after_edit(draft: &mut impl Numeric) {
    let (edit, typing) = draft.parts();
    let before = typing.before(&edit.text).map(|look| grouping::Before { text: &look.text, selection: look.selection, own: typing.own_for(&look.text) });
    let paused = edit.preedit().is_some() || edit.anchor != edit.focus;
    let next = if paused {
        let own = edit.text.contains(',') && (before.is_some_and(|b| b.own) || !grouping::is_grouped(&edit.text));
        grouping::Next { regrouped: None, own }
    } else {
        grouping::regroup(before, &edit.text, edit.focus)
    };
    if let Some(r) = next.regrouped {
        edit.amend_text(r.text);
        if edit.focus != r.caret {
            edit.set_caret(r.caret);
        }
    }
    typing.seen.clone_from(&edit.text);
    typing.own = next.own;
}

/// `text` as typing would show it (`1234.50` → `1,234.50`): for a field's prefilled value.
pub fn shown(text: String) -> String {
    grouping::group(&text).unwrap_or(text)
}

/// A key preview for a numeric field (or its wrapper): plain Backspace with the caret just
/// after a grouping comma selects the digit before it with the comma (Delete: the comma and
/// the digit after), and lets the key go on to the field, which deletes that. Only while the
/// field is Grouped: a comma of the person's own is deleted like any character. Never takes
/// the key.
pub fn comma_keys<S: 'static, D: Numeric + 'static>(draft: impl for<'a> Fn(&'a mut S) -> &'a mut D + 'static) -> impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static {
    move |s: &mut S, ev: &KeyEvent, _: &mut Tx| {
        let back = match ev.key {
            Key::Backspace => true,
            Key::Delete => false,
            _ => return false,
        };
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || ev.mods.logo {
            return false;
        }
        let (e, typing) = draft(s).parts();
        if e.anchor == e.focus
            && e.preedit().is_none()
            && !typing.own_for(&e.text)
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

#[cfg(test)]
#[path = "grouping_own_tests.rs"]
mod own_tests;
