//! Overview: the landing dashboard across every feature.
//!
//! STUB: replace with the real dashboard (see "Overview" in AGENTS.md). Keep `Ui`, `view`'s
//! signature and `SCENES`' names; add whatever else you need.

use rune::{Cx, El, Tx, row};
use rune_kit::Kit;

use crate::app::{App, Route, Scene};
use crate::model::{Data, demo};
use crate::ui::{EmptyState, PageHeader, StatCard, icons, page};

/// Overview's transient view state.
#[derive(Default)]
pub struct Ui {}

pub const SCENES: &[Scene] = &[
    ("overview", |s| *s = App::scene(demo::data(), Route::Overview)),
    ("overview-empty", |s| *s = App::scene(Data::new_file(), Route::Overview)),
];

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let header = PageHeader::new("Overview").subtitle(s.today.short()).build(k);
    if s.data.accounts.is_empty() {
        let empty = EmptyState::new(
            "Start with your accounts",
            "Money tracks your net worth from the balances of your accounts. Add them first, then \
             log bills and plan ahead.",
        )
        .icon(&icons::OVERVIEW)
        .action("overview/start", "Add accounts", |s: &mut App, _: &mut Tx| s.navigate(Route::NetWorth))
        .build(k);
        return page(k, "overview", header, [empty]);
    }
    let sym = s.symbol();
    let t = s.data.current_totals();
    let figures = row()
        .key("overview/figures")
        .w_full()
        .gap(16.0)
        .child(
            StatCard::new("Net worth", t.net_worth, sym)
                .caption("Placeholder: the Overview dashboard goes here")
                .on_press(|s: &mut App, _: &mut Tx| s.navigate(Route::NetWorth))
                .build(k)
                .key("overview/net-worth")
                .grow(1.0)
                .w(0.0),
        )
        .child(StatCard::new("Assets", t.assets, sym).build(k).grow(1.0).w(0.0))
        .child(StatCard::new("Liabilities", t.liabilities, sym).build(k).grow(1.0).w(0.0));
    page(k, "overview", header, [figures])
}
