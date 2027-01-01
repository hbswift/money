//! Form inputs with inline validation: an amount field and a plain text field.
//!
//! The pattern for every form field: keep a draft (`AmountDraft` / `TextDraft`: the `TextEdit`
//! plus its error) in your feature's `Ui`, build the field with a lens to that draft, and call
//! `validate` on submit. Typing clears the error; a failed `validate` shows it under the field.

use rune::{El, TextEdit, Tx, el, text};
use rune_kit::{Field, Kit, TextInput};

use super::grouping;
use super::privacy::{apply_numeric_mask, draw_masked, masked_edit, numeric_drawn, sync_mask};
use super::theme::{self, tabular};
use crate::model::{Money, MoneyFmt, ParseMoneyError, has_symbol};

/// An amount being typed, and why it was rejected.
#[derive(Clone, Debug, Default)]
pub struct AmountDraft {
    pub edit: TextEdit,
    pub error: Option<String>,
    /// What the field held after its last change (`ui::grouping::draw` keeps it).
    pub prior: grouping::Prior,
}

impl AmountDraft {
    /// `text` in the field, as if typed there.
    pub fn with_text(text: impl Into<String>) -> AmountDraft {
        let (edit, prior) = grouping::edit(text);
        AmountDraft { edit, error: None, prior }
    }

    /// Replaces the text as the app sets it (focus kept, caret at the end; the history and
    /// "pristine" start again). The one way to change a draft's text.
    pub fn set_text(&mut self, text: impl Into<String>) {
        grouping::set_text(&mut self.edit, &mut self.prior, text);
    }

    /// Prefilled with `amount` (`1234.50`, `-50.00`: drawn `1,234.50`), or empty.
    pub fn new(amount: Option<Money>) -> AmountDraft {
        AmountDraft::with_text(amount.map(Money::format_plain).unwrap_or_default())
    }

    /// A prefilled balance in a column of amounts, signed as the screens write amounts
    /// (`1234.50`, `−50.00`: drawn `1,234.50`). Like every prefilled value it holds no comma:
    /// grouping is drawn (`ui::grouping`).
    pub fn grouped(amount: Option<Money>) -> AmountDraft {
        AmountDraft::with_text(amount.map(Money::format_plain_signed).unwrap_or_default())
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
    /// A quantity ([`TextDraft::number`]): its thousands are drawn grouped.
    number: bool,
    /// What a quantity's field held after its last change (`ui::grouping::draw` keeps it).
    prior: grouping::Prior,
}

impl TextDraft {
    pub fn new(text: &str) -> TextDraft {
        TextDraft { edit: TextEdit::new(text), error: None, number: false, prior: grouping::Prior::default() }
    }

    /// A quantity being typed (shares, coins, a weight), for [`LabeledInput::number`]: drawn
    /// with its thousands grouped.
    pub fn number(text: &str) -> TextDraft {
        let (edit, prior) = grouping::edit(text);
        TextDraft { edit, error: None, number: true, prior }
    }

    /// Replaces the text as the app sets it (focus kept, caret at the end; the history and
    /// "pristine" start again).
    pub fn set_text(&mut self, text: impl Into<String>) {
        if self.number {
            grouping::set_text(&mut self.edit, &mut self.prior, text);
        } else {
            self.edit.replace_text(text);
        }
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

/// A lens to a draft's `TextEdit`, from a lens to the draft (higher-ranked closures don't
/// compose inline).
fn edit_of<S: 'static, D: 'static>(
    draft: impl for<'s> Fn(&'s mut S) -> &'s mut D + Clone + 'static,
    edit: fn(&mut D) -> &mut TextEdit,
    hidden: bool,
    grouped: bool,
) -> impl for<'s> Fn(&'s mut S) -> &'s mut TextEdit + Clone + 'static {
    move |s| sync_mask(edit(draft(s)), hidden, grouped)
}

/// The book's symbol as a field draws it before the amount `typed` in it, unless `typed` has
/// one before its digits: that one takes this one's place, and the digits stay where they were.
fn leading_symbol<'a>(symbol: &'a str, typed: &str) -> &'a str {
    let digits = typed.find(|c: char| c.is_ascii_digit()).unwrap_or(typed.len());
    if has_symbol(&typed[..digits], symbol) { "" } else { symbol }
}

/// [`leading_symbol`] in grey. With a symbol typed after the digits ("50 €") its room stays,
/// empty, so that the digits don't move. Hidden while privacy mode is on so no currency symbol
/// sits beside masked dots.
pub fn symbol_before(k: &Kit, fmt: MoneyFmt<'_>, typed: &str, style: rune::TextStyle) -> El {
    let symbol = fmt.currency_symbol();
    if fmt.is_hidden() {
        return el().a11y_hidden();
    }
    let shown = leading_symbol(symbol, typed);
    if has_symbol(typed, symbol) {
        return text(shown.to_owned()).font(style).color(k.c.text_muted.alpha(0.0)).a11y_hidden();
    }
    text(shown.to_owned()).font(style).color(k.c.text_muted)
}

/// The least width of [`symbol_before`] where the digits end at the field's edge: the symbol's,
/// and none of a narrow field's room once the amount has one of its own (or while hidden).
pub fn symbol_room(fmt: MoneyFmt<'_>, typed: &str, style: rune::TextStyle) -> f32 {
    if fmt.is_hidden() {
        return 0.0;
    }
    let symbol = fmt.currency_symbol();
    if has_symbol(typed, symbol) { 0.0 } else { rune::text::measure(symbol, &[], style, None).0.ceil() }
}

/// A labelled amount field showing the currency symbol and its draft's error.
///
/// ```ignore
/// AmountField::new(&ui.balance, s.money_fmt())
///     .label("Balance")
///     .key("networth/add/balance")
///     .build(k, |s: &mut App| &mut s.networth.add.balance)
/// ```
pub struct AmountField<'a> {
    draft: &'a AmountDraft,
    fmt: MoneyFmt<'a>,
    label: String,
    help: Option<String>,
    key: Option<String>,
    placeholder: String,
    select_all: bool,
    autofocus: bool,
    layout: AmountLayout,
}

enum AmountLayout {
    Labeled,
    Bare,
    Column { width: f32, height: f32 },
    Centered,
}

impl<'a> AmountField<'a> {
    pub fn new(draft: &'a AmountDraft, fmt: MoneyFmt<'a>) -> AmountField<'a> {
        AmountField {
            draft,
            fmt,
            label: "Amount".into(),
            help: None,
            key: None,
            placeholder: "0.00".into(),
            select_all: false,
            autofocus: false,
            layout: AmountLayout::Labeled,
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
        self.layout = AmountLayout::Bare;
        self
    }

    /// The main amount in a bill or income sheet. The sheet places its label and error.
    pub fn centered(mut self) -> Self {
        self.layout = AmountLayout::Centered;
        self
    }

    /// In a ledger, use the flexible space after the fixed currency
    /// symbol to right-align the digits. Long entries scroll normally.
    pub fn column(mut self, width: f32, height: f32) -> Self {
        self.layout = AmountLayout::Column { width, height };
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
        self.build_with_change(k, draft, |_| {})
    }

    /// Like [`AmountField::build`], also running `changed` whenever the typed text changes (never
    /// on mere focus or blur).
    pub fn build_with_change<S: 'static>(
        self,
        k: &Kit,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut AmountDraft + Clone + 'static,
        changed: impl Fn(&mut S) + Clone + 'static,
    ) -> El {
        self.build_taking_paste(k, draft, changed, None)
    }

    /// [`AmountField::build_with_change`], offering `take` every paste first (a file or a
    /// picture the form has a place for). What it doesn't take is pasted as text, as ever.
    pub fn build_taking_paste<S: 'static>(
        self,
        k: &Kit,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut AmountDraft + Clone + 'static,
        changed: impl Fn(&mut S) + Clone + 'static,
        take: Option<fn(&mut S, &rune::ClipboardContent, &mut Tx) -> bool>,
    ) -> El {
        let hidden = self.fmt.is_hidden();
        let typed = &self.draft.edit.text;
        let contents = || if typed.is_empty() { self.placeholder.clone() } else { numeric_drawn(typed, hidden) };
        // Rune's editor needs the leading slot's six-point gap and three points for the caret.
        let reserved = 2.0 * k.metrics.field.unwrap_or_else(|| rune_kit::FieldMetrics::kit(k)).padding_x + 9.0;
        let style = tabular(k.ty.ui_compact);
        let prefix = |font| symbol_before(k, self.fmt, typed, font);
        let mut view_edit = None;
        let edit = masked_edit(&self.draft.edit, hidden, true, &mut view_edit);
        let edit_lens = edit_of(draft.clone(), |d: &mut AmountDraft| &mut d.edit, hidden, true);
        let pasted = draft.clone();
        let on_changed = move |s: &mut S, _: &mut Tx| {
            let d = draft(s);
            draw_masked(&mut d.edit, &mut d.prior, hidden, true);
            d.error = None;
            changed(s);
        };
        let mut input = apply_numeric_mask(
            TextInput::new(edit)
                .label(self.label.clone())
                .width(None)
                .text_style(style)
                .invalid(self.draft.error.is_some()),
            typed,
            hidden,
            true,
            edit_lens.clone(),
            on_changed.clone(),
        )
        .on_edit(edit_lens)
        .on_change(on_changed)
        .select_all_on_focus(self.select_all)
        .disabled(super::edits::locked());
        if let Some(take) = take {
            input = input.on_input_paste(move |s: &mut S, content, tx| {
                if take(s, content, tx) {
                    return true;
                }
                if hidden {
                    super::privacy::select_unseen(&mut pasted(s).edit);
                }
                false
            });
        }
        input = match self.layout {
            AmountLayout::Centered => {
                let shown = contents();
                let symbol = if hidden { "" } else { leading_symbol(self.fmt.currency_symbol(), typed) };
                let measure = |font| [symbol, shown.as_str()].into_iter().filter(|t| !t.is_empty()).map(|t| rune::text::measure(t, &[], font, None).0.ceil()).sum::<f32>();
                let max = 400.0;
                let size = theme::HEADLINE.size * ((max - reserved) / measure(tabular(theme::HEADLINE))).min(1.0);
                let font = tabular(theme::display(size.max(20.0)));
                let centered = input.plain().caret_color(k.c.text_accent).text_style(font).height(56.0)
                    .width(Some((measure(font) + reserved).min(max)))
                    .description(self.draft.error.as_deref().or(self.help.as_deref()).unwrap_or_default());
                if hidden { centered } else { centered.leading(prefix(font)) }
            }
            AmountLayout::Column { width, height } => {
                let space = width - reserved - rune::text::measure(&contents(), &[], style, None).0.ceil();
                input.height(height).leading(prefix(style).w(space.max(symbol_room(self.fmt, typed, style))))
            }
            _ => if hidden { input } else { input.leading(prefix(style).pl(8.0)) },
        };
        input = input.placeholder(self.placeholder);
        if self.autofocus {
            input = input.autofocus();
        }
        let mut input = input.build(k);
        if let Some(key) = self.key {
            input = input.key(key);
        }
        if !matches!(self.layout, AmountLayout::Labeled) {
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
    masked: bool,
}

impl<'a> LabeledInput<'a> {
    pub fn new(draft: &'a TextDraft, label: impl Into<String>) -> LabeledInput<'a> {
        LabeledInput { draft, label: label.into(), placeholder: String::new(), key: None, select_all: false, help: None, number: false, masked: false }
    }

    /// A quantity (shares, coins, a weight): thousands are drawn grouped as it is typed
    /// (`ui::grouping`).
    pub fn number(mut self) -> Self {
        self.number = true;
        self
    }

    /// Masks the field as a fixed six-dot replacement while privacy mode is on (for share/coin quantities).
    pub fn masked(mut self, hidden: bool) -> Self {
        self.masked = hidden;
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
        let hidden = self.masked;
        let number = self.number;
        let mut view_edit = None;
        let edit = masked_edit(&self.draft.edit, hidden, number, &mut view_edit);
        let edit_lens = edit_of(draft.clone(), |d: &mut TextDraft| &mut d.edit, hidden, number);
        let on_changed = move |s: &mut S, _: &mut Tx| {
            let d = draft(s);
            if number {
                d.number = true;
            }
            draw_masked(&mut d.edit, &mut d.prior, hidden, number);
            d.error = None;
        };
        let input = apply_numeric_mask(
            TextInput::new(edit)
                .label(self.label.clone())
                .placeholder(self.placeholder)
                .width(None)
                .invalid(self.draft.error.is_some()),
            &self.draft.edit.text,
            hidden,
            number,
            edit_lens.clone(),
            on_changed.clone(),
        );
        let mut input = input
            .on_edit(edit_lens)
            .on_change(on_changed)
            .select_all_on_focus(self.select_all)
            .disabled(super::edits::locked())
            .build(k);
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

#[cfg(test)]
#[path = "symbol_tests.rs"]
mod tests;
