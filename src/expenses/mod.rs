//! Expenses: the bill log, categories, annual and utility totals, year over year.
//!
//! STUB: replace with the real screen (see "Expenses" in AGENTS.md). Keep `Ui`, `view`'s
//! signature and `SCENES`' names; add whatever else you need. `networth/` is the worked
//! example of a dialog that validates and saves.

use rune::{Cx, El, Tx, text};
use rune_kit::{Button, Kit};

use crate::app::{App, Route, Scene};
use crate::model::{Data, demo};
use crate::ui::{EmptyState, PageHeader, icons, page, section};

/// Expenses' transient view state.
#[derive(Default)]
pub struct Ui {}

pub const SCENES: &[Scene] = &[
    ("expenses", |s| *s = App::scene(demo::data(), Route::Expenses)),
    ("expenses-empty", |s| *s = App::scene(Data::new_file(), Route::Expenses)),
];

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let add = Button::new("Add bill").on_press(|_: &mut App, _: &mut Tx| {}).build(k).key("expenses/add-bill");
    let header = PageHeader::new("Expenses").subtitle(format!("{}", s.today.year())).action(add).build(k);
    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Log each bill as you pay it — date, category and amount — to see what a year of \
             utilities and everything else really costs.",
        )
        .icon(&icons::EXPENSES)
        .action("expenses/empty-add", "Add a bill", |_: &mut App, _: &mut Tx| {})
        .build(k);
        return page(k, "expenses", header, [empty]);
    }
    let note = text(format!("Placeholder: {} bills logged. The expenses screen goes here.", s.data.bills.len()))
        .font(k.ty.ui)
        .color(k.c.text_muted);
    page(k, "expenses", header, [section(k, "expenses/placeholder", "Bills", None, note)])
}
