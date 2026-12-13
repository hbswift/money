//! Password fields: Rune's secure text input (masked, no copy or cut, secure keyboard entry,
//! wiped when dropped) with the autofill hint password managers look for. Paste is never
//! blocked: copy-and-paste from a password manager must always work.

use rune::{Autofill, El, TextEdit, Tx};
use rune_kit::{Field, Kit, TextInput};

/// A password being typed, and why it was refused.
#[derive(Clone, Debug)]
pub struct PasswordDraft {
    pub edit: TextEdit,
    pub error: Option<String>,
}

impl Default for PasswordDraft {
    fn default() -> PasswordDraft {
        PasswordDraft { edit: TextEdit::default().secure(), error: None }
    }
}

impl PasswordDraft {
    /// Tests and scenes: a field holding `text`.
    pub fn holding(text: &str) -> PasswordDraft {
        PasswordDraft { edit: TextEdit::new(text).secure(), error: None }
    }

    pub fn text(&self) -> &str {
        &self.edit.text
    }

    pub fn is_empty(&self) -> bool {
        self.edit.text.is_empty()
    }

    /// Empties the field (after it was used).
    pub fn clear(&mut self) {
        *self = PasswordDraft::default();
    }
}

/// A labelled password field.
pub struct PasswordInput<'a> {
    draft: &'a PasswordDraft,
    label: String,
    key: Option<String>,
    help: Option<String>,
    placeholder: String,
    new: bool,
    autofocus: bool,
    lock: bool,
}

impl<'a> PasswordInput<'a> {
    /// A field for the password a book already has (`current-password`).
    pub fn new(draft: &'a PasswordDraft, label: impl Into<String>) -> PasswordInput<'a> {
        PasswordInput { draft, label: label.into(), key: None, help: None, placeholder: String::new(), new: false, autofocus: false, lock: false }
    }

    /// A password being set (`new-password`), so a password manager offers to make one.
    pub fn new_password(mut self) -> Self {
        self.new = true;
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn lock_icon(mut self) -> Self {
        self.lock = true;
        self
    }

    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    pub fn build<S: 'static>(self, k: &Kit, draft: impl for<'s> Fn(&'s mut S) -> &'s mut PasswordDraft + Clone + 'static) -> El {
        let (edit, clear) = (draft.clone(), draft);
        let mut input = TextInput::new(&self.draft.edit)
            .label(self.label.clone())
            .placeholder(self.placeholder)
            .width(None)
            .secure()
            .autofill(if self.new { Autofill::NewPassword } else { Autofill::CurrentPassword })
            .invalid(self.draft.error.is_some())
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_change(move |s: &mut S, _: &mut Tx| clear(s).error = None);
        if self.lock {
            input = input.leading_icon(&super::icons::LOCK).leading_icon_size(k.ty.ui_compact.size + 4.0);
        }
        if self.autofocus {
            input = input.autofocus();
        }
        let mut input = input.build(k);
        if let Some(key) = self.key {
            input = input.key(key);
        }
        let mut field = Field::new().label(self.label).control(input).error_opt(self.draft.error.clone());
        if let Some(h) = self.help {
            field = field.suffix(h);
        }
        field.build(k)
    }
}

/// The "username" a password manager files a book's password under: the book's name, shown
/// read-only above the password so each book's entry is offered for the right book.
pub fn username(k: &Kit, name: &str, key: &str) -> El {
    let edit = TextEdit::new(name);
    let input = TextInput::new(&edit).label("Book").width(None).read_only(true).autofill(Autofill::Username).build(k).key(key.to_owned());
    Field::new().label("Book").control(input).build(k)
}
