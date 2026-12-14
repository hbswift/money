//! Form inputs with inline validation: an amount field and a plain text field.
//!
//! The pattern for every form field: keep a draft (`AmountDraft` / `TextDraft`: the `TextEdit`
//! plus its error) in your feature's `Ui`, build the field with a lens to that draft, and call
//! `validate` on submit. Typing clears the error; a failed `validate` shows it under the field.

use rune::{El, TextEdit, Tx, text};
use rune_kit::{Field, Kit, TextInput};

use super::grouping;
use super::theme::tabular;
use crate::model::{Money, ParseMoneyError};

/// An amount being typed, and why it was rejected.
#[derive(Clone, Debug, Default)]
pub struct AmountDraft {
    pub edit: TextEdit,
    pub error: Option<String>,
    /// Its grouping state (`ui::grouping`): change the text with [`AmountDraft::set_text`].
    pub typing: grouping::Typing,
}

impl grouping::Numeric for AmountDraft {
    fn parts(&mut self) -> (&mut TextEdit, &mut grouping::Typing) {
        (&mut self.edit, &mut self.typing)
    }
}

impl AmountDraft {
    /// `text` in the field, as if typed there.
    pub fn with_text(text: impl Into<String>) -> AmountDraft {
        let text = text.into();
        AmountDraft { typing: grouping::Typing::new(&text), edit: TextEdit::new(text), error: None }
    }

    /// Replaces the text as the app sets it (focus kept, caret at the end), keeping the
    /// grouping state in step. The one way to change a shown draft's text.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.typing.set(&mut self.edit, text);
    }

    /// Prefilled with `amount` grouped as typing groups it (`1,234.50`, `-50.00`), or empty.
    pub fn new(amount: Option<Money>) -> AmountDraft {
        AmountDraft::with_text(amount.map(|m| grouping::shown(m.format_plain())).unwrap_or_default())
    }

    /// A prefilled balance in a column of amounts, written as the screens write amounts
    /// (`1,234.50`, `−50.00`). Keep the separator in the editable text so selection, typing and
    /// paste agree.
    pub fn grouped(amount: Option<Money>) -> AmountDraft {
        AmountDraft::with_text(amount.map(|m| m.format("")).unwrap_or_default())
    }

    /// The typed amount, without touching the error.
    pub fn parse(&self, symbol: &str, allow_negative: bool) -> Result<Money, ParseMoneyError> {
        if allow_negative { Money::parse(&self.edit.text, symbol) } else { Money::parse_non_negative(&self.edit.text, symbol) }
    }

    /// The typed amount, or `None` with the reason stored to show under the field.
    pub fn validate(&mut self, symbol: &str, allow_negative: bool) -> Option<Money> {
        match self.parse(symbol, allow_negative) {
            Ok(m) => {
                self.error = None;
                Some(m)
            }
            Err(e) => {
                self.error = Some(e.to_string());
                None
            }
        }
    }
}

/// Text being typed (a name, a payee), and why it was rejected.
#[derive(Clone, Debug, Default)]
pub struct TextDraft {
    pub edit: TextEdit,
    pub error: Option<String>,
    /// Its grouping state, when it holds a number ([`LabeledInput::number`]): change the text
    /// with [`TextDraft::set_text`].
    pub typing: grouping::Typing,
}

impl grouping::Numeric for TextDraft {
    fn parts(&mut self) -> (&mut TextEdit, &mut grouping::Typing) {
        (&mut self.edit, &mut self.typing)
    }
}

impl TextDraft {
    pub fn new(text: &str) -> TextDraft {
        TextDraft { edit: TextEdit::new(text), error: None, typing: grouping::Typing::new(text) }
    }

    /// Replaces the text as the app sets it (focus kept, caret at the end), keeping a
    /// number's grouping state in step.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.typing.set(&mut self.edit, text);
    }

    /// The text, trimmed.
    pub fn value(&self) -> &str {
        self.edit.text.trim()
    }

    /// The trimmed text, or `None` with `message` stored when it's empty.
    pub fn require(&mut self, message: &str) -> Option<String> {
        let v = self.value().to_owned();
        if v.is_empty() {
            self.error = Some(message.to_owned());
            None
        } else {
            self.error = None;
            Some(v)
        }
    }
}

/// A labelled amount field showing the currency symbol and its draft's error.
///
/// ```ignore
/// AmountField::new(&ui.balance, s.data.symbol())
///     .label("Balance")
///     .key("networth/add/balance")
///     .build(k, |s: &mut App| &mut s.networth.add.balance)
/// ```
pub struct AmountField<'a> {
    draft: &'a AmountDraft,
    symbol: &'a str,
    label: String,
    help: Option<String>,
    key: Option<String>,
    placeholder: String,
    select_all: bool,
    autofocus: bool,
    bare: bool,
    column: Option<(f32, f32)>,
}

impl<'a> AmountField<'a> {
    pub fn new(draft: &'a AmountDraft, symbol: &'a str) -> AmountField<'a> {
        AmountField {
            draft,
            symbol,
            label: "Amount".into(),
            help: None,
            key: None,
            placeholder: "0.00".into(),
            select_all: false,
            autofocus: false,
            bare: false,
            column: None,
        }
    }

    /// Selects the whole amount when the field is reached with Tab (or autofocus), so typing
    /// replaces a prefilled value.
    pub fn select_all_on_focus(mut self) -> Self {
        self.select_all = true;
        self
    }

    /// Focused when its dialog opens, instead of the dialog's first field.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Only the input, without the visible label, help or error around it: for a list of amounts
    /// that lays out its own labels. The label stays the input's accessible name and the error
    /// its invalid state; show `draft.error` yourself.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// In a ledger, use the flexible space after the fixed currency
    /// symbol to right-align the digits. Long entries scroll normally.
    pub fn column(mut self, width: f32, height: f32) -> Self {
        self.column = Some((width, height));
        self.bare = true;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Help under the field (replaced by the error when there is one).
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// The input's key (focus, tests): feature-prefixed, e.g. `networth/add/balance`.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }

    /// `draft` reaches the same draft this field was built from.
    pub fn build<S: 'static>(self, k: &Kit, draft: impl for<'s> Fn(&'s mut S) -> &'s mut AmountDraft + Clone + 'static) -> El {
        let typed = draft.clone();
        let style = tabular(k.ty.ui_compact);
        let prefix = text(self.symbol.to_owned()).font(style).color(k.c.text_muted);
        let prefix = if let Some((width, _)) = self.column {
            let contents = if self.draft.edit.text.is_empty() { &self.placeholder } else { &self.draft.edit.text };
            let measure = |t: &str| rune::text::measure(t, &[], style, None).0.ceil();
            let space = width - 2.0 * k.metrics.field.unwrap_or_else(|| rune_kit::FieldMetrics::kit(k)).padding_x - 9.0 - measure(contents);
            prefix.w(space.max(measure(self.symbol)))
        } else { prefix.pl(8.0) };
        let mut input = TextInput::new(&self.draft.edit)
            .label(self.label.clone())
            .placeholder(self.placeholder)
            .width(None)
            .text_style(style)
            .invalid(self.draft.error.is_some())
            .leading(prefix)
            .on_edit(grouping::edit_lens(draft.clone()))
            .on_change(move |s: &mut S, _: &mut Tx| {
                let d = typed(s);
                grouping::after_edit(d);
                d.error = None;
            })
            .select_all_on_focus(self.select_all)
            .disabled(super::edits::locked());
        if let Some((_, h)) = self.column {
            input = input.height(h);
        }
        if self.autofocus {
            input = input.autofocus();
        }
        let mut input = input.build(k).on_key_preview(grouping::comma_keys(draft));
        if let Some(key) = self.key {
            input = input.key(key);
        }
        if self.bare {
            return input;
        }
        let mut field = Field::new().label(self.label).control(input).error_opt(self.draft.error.clone());
        if let Some(h) = self.help {
            field = field.suffix(h);
        }
        field.build(k)
    }
}

/// A labelled single-line text field showing its draft's error.
pub struct LabeledInput<'a> {
    draft: &'a TextDraft,
    label: String,
    placeholder: String,
    key: Option<String>,
    select_all: bool,
    help: Option<String>,
    number: bool,
}

impl<'a> LabeledInput<'a> {
    pub fn new(draft: &'a TextDraft, label: impl Into<String>) -> LabeledInput<'a> {
        LabeledInput { draft, label: label.into(), placeholder: String::new(), key: None, select_all: false, help: None, number: false }
    }

    /// A quantity (shares, coins, a weight): thousands are grouped as it is typed
    /// (`ui::grouping`).
    pub fn number(mut self) -> Self {
        self.number = true;
        self
    }

    pub fn placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Help under the field (replaced by the error when there is one).
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Selects the whole text when Tab reaches the field, so typing replaces a value kept
    /// from the last entry.
    pub fn select_all_on_focus(mut self) -> Self {
        self.select_all = true;
        self
    }

    pub fn build<S: 'static>(self, k: &Kit, draft: impl for<'s> Fn(&'s mut S) -> &'s mut TextDraft + Clone + 'static) -> El {
        let typed = draft.clone();
        let number = self.number;
        let mut input = TextInput::new(&self.draft.edit)
            .label(self.label.clone())
            .placeholder(self.placeholder)
            .width(None)
            .invalid(self.draft.error.is_some())
            .on_edit(grouping::edit_lens(draft.clone()))
            .on_change(move |s: &mut S, _: &mut Tx| {
                let d = typed(s);
                if number {
                    grouping::after_edit(d);
                }
                d.error = None;
            })
            .select_all_on_focus(self.select_all)
            .disabled(super::edits::locked())
            .build(k);
        if number {
            input = input.on_key_preview(grouping::comma_keys(draft));
        }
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
