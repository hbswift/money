//! Settings: the currency symbol, and where the data file lives.

#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Field, Kit, TextInput};

use crate::app::{App, Route, Scene};
use crate::model::{Data, Money, demo};
use crate::ui::{PageHeader, TextDraft, page, section, theme};

/// Settings' transient view state.
pub struct Ui {
    /// The currency symbol field. Valid input applies as you type.
    pub symbol: TextDraft,
}

impl Ui {
    pub fn new(data: &Data) -> Ui {
        Ui { symbol: TextDraft::new(data.symbol()) }
    }
}

pub const SCENES: &[Scene] = &[
    ("settings", |s| {
        *s = App::scene(demo::data(), Route::Settings);
        s.data_path = Some("/Users/you/Library/Application Support/Money/money.json".into());
    }),
    ("settings-invalid", |s| {
        *s = App::scene(demo::data(), Route::Settings);
        s.settings.symbol.edit = rune::TextEdit::new("12");
        s.apply_currency_symbol();
    }),
    ("notice", |s| {
        *s = App::scene(demo::data(), Route::Settings);
        s.data_path = Some("/Users/you/Library/Application Support/Money/money.json".into());
        s.notice = Some(
            "Money couldn't read your data file (not valid JSON: expected value at line 1 column 1). It \
             has been kept, unchanged, as /Users/you/Library/Application Support/Money/money.json.corrupt-\
             20261120-091500. You're starting with an empty document."
                .into(),
        );
    }),
];

/// Why `symbol` can't be a currency symbol, if it can't.
pub fn symbol_error(symbol: &str) -> Option<&'static str> {
    let s = symbol.trim();
    if s.is_empty() {
        Some("Enter a symbol, like $ or €.")
    } else if s.chars().count() > 4 {
        Some("Use at most 4 characters.")
    } else if s.chars().any(|c| c.is_ascii_digit() || "+-−.,()".contains(c)) {
        Some("Digits, signs, commas, periods and brackets would be confused with amounts.")
    } else {
        None
    }
}

impl App {
    /// Applies the symbol field when it's valid; shows why not otherwise.
    pub fn apply_currency_symbol(&mut self) {
        let typed = self.settings.symbol.value().to_owned();
        match symbol_error(&typed) {
            Some(e) => self.settings.symbol.error = Some(e.to_owned()),
            None => {
                self.settings.symbol.error = None;
                if typed != self.data.symbol() {
                    self.edit(|d| d.settings.currency_symbol = typed);
                }
            }
        }
    }
}

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let header = PageHeader::new("Settings").build(k);
    let draft = &s.settings.symbol;
    let input = TextInput::new(&draft.edit)
        .label("Currency symbol")
        .width(Some(120.0))
        .invalid(draft.error.is_some())
        .on_edit(|s: &mut App| &mut s.settings.symbol.edit)
        .on_change(|s: &mut App, _: &mut Tx| s.apply_currency_symbol())
        .build(k)
        .key("settings/symbol");
    let example = Money::from_cents(-123_456).format(s.symbol());
    let symbol = Field::new()
        .label("Currency symbol")
        .control(input)
        .suffix(format!("Amounts look like {} and {example}.", Money::from_cents(123_456).format(s.symbol())))
        .error_opt(draft.error.clone())
        .build(k);
    let currency = section(k, "settings/currency", "Currency", None, symbol);

    let location = match &s.data_path {
        Some(path) => {
            let shown = path.display().to_string();
            let reveal_to = path.clone();
            col()
                .gap(10.0)
                .child(text(shown).font(theme::tabular(k.ty.mono)).color(k.c.text_base).selectable(true).wrap())
                .child(
                    row().child(
                        Button::new(if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" })
                            .variant(ButtonVariant::Neutral)
                            .on_press(move |_: &mut App, tx: &mut Tx| {
                                tx.reveal_path(&reveal_to).ok();
                            })
                            .build(k)
                            .key("settings/reveal"),
                    ),
                )
        }
        None => col().child(
            text("Changes are not being saved in this session.").font(k.ty.ui).color(k.c.text_muted).wrap(),
        ),
    };
    let blurb = text(
        "Everything you enter is kept in this one file on this Mac. Nothing is sent anywhere. Back it \
         up like any other document.",
    )
    .font(k.ty.ui)
    .color(k.c.text_muted)
    .wrap();
    let file = section(k, "settings/file", "Data file", None, col().w_full().gap(12.0).child(blurb).child(location));
    page(k, "settings", header, [currency, file])
}
