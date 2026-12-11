//! Projections: per-account assumptions, scenarios, the projection chart and milestone table.
//!
//! STUB: replace with the real screen (see "Projections" in AGENTS.md). Keep `Ui`, `view`'s
//! signature and `SCENES`' names; add whatever else you need.

use rune::{Cx, El, Tx, text};
use rune_kit::Kit;

use crate::app::{App, Route, Scene};
use crate::model::{Data, demo};
use crate::ui::{EmptyState, PageHeader, icons, page, section};

/// Projections' transient view state.
#[derive(Default)]
pub struct Ui {}

pub const SCENES: &[Scene] = &[
    ("projections", |s| *s = App::scene(demo::data(), Route::Projections)),
    ("projections-empty", |s| *s = App::scene(Data::new_file(), Route::Projections)),
];

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let header = PageHeader::new("Projections").subtitle("Where your net worth is heading").build(k);
    let Some(latest) = s.data.latest_snapshot() else {
        let empty = EmptyState::new(
            "Nothing to project yet",
            "Projections start from your latest balances. Add your accounts and record their \
             balances on the Net worth screen first.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Go to Net worth", |s: &mut App, _: &mut Tx| s.navigate(Route::NetWorth))
        .build(k);
        return page(k, "projections", header, [empty]);
    };
    let names: Vec<&str> = s.data.scenarios.iter().map(|x| x.name.as_str()).collect();
    let note = text(format!(
        "Placeholder: projecting from {} with scenarios {}. The projections screen goes here.",
        latest.date.short(),
        names.join(", ")
    ))
    .font(k.ty.ui)
    .color(k.c.text_muted)
    .wrap();
    page(k, "projections", header, [section(k, "projections/placeholder", "Scenarios", None, note)])
}
