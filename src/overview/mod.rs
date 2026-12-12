//! Overview: the landing dashboard, answering at a glance what you're worth, which way it's
//! moving, what you're spending this year, and where it's heading.
//!
//! The page: an optional reminder when the latest balances are over a month old; the net worth
//! block (the figure, its change since the previous snapshot, assets and liabilities, and a
//! small history chart); then three tiles: spending this year and utilities this year (each
//! against last year to the same date) and net worth in ten years under the Expected scenario,
//! with the range across scenarios. Every block is a button that opens its screen (click,
//! Space or Return). Each block degrades on its own: missing bills don't blank net worth.
//!
//! A brand-new file (no accounts, no bills) gets a welcome instead: what the app does, and the
//! first step.
//!
//! Arithmetic comes from the feature models and `model::overview`; this module only lays out.

mod lists;
mod net_worth;
mod scenes;
#[cfg(test)]
mod tests;
mod tiles;
mod welcome;

use rune::{Cx, El, Tx, row};
use rune_kit::Kit;

pub use scenes::SCENES;

use crate::app::{App, Route};
use crate::ui::{Screen, TopBar, buttons, icons, page};

/// Overview's transient view state.
#[derive(Default)]
pub struct Ui {
    /// The net-worth chart's hovered point.
    pub hover: Option<usize>,
    /// "Biggest changes" reads by place rather than by account (offered when the book's
    /// accounts name places).
    pub changes_by_place: bool,
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> Screen {
    let d = &s.data;
    let add_bill = buttons::secondary("Add bill").icon(&icons::PLUS).on_press(crate::menu::add_bill).build(k).key("overview/add-bill");
    let bar = TopBar::new("Overview").subtitle(s.today.short()).action(add_bill);
    if d.accounts.is_empty() && d.bills.is_empty() {
        let add = buttons::primary("Add account").icon(&icons::PLUS).on_press(crate::menu::add_account).build(k).key("overview/add-account");
        return bar.action(add).over(welcome::view(s, k));
    }
    let update = buttons::primary("Update balances").on_press(crate::menu::update_balances).build(k).key("overview/update-balances");
    let bar = bar.action(update);
    let mut blocks = Vec::new();
    blocks.extend(crate::books::note::view(s, k));
    if let Some(reminder) = net_worth::stale_reminder(s, k) {
        blocks.push(reminder);
    }
    blocks.push(net_worth::block(s, k));
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
    blocks.push(tiles::row_of_tiles(s, k, cx.window_size().0 - sidebar < 820.0, page_w));
    blocks.extend(lists::view(s, k));
    bar.over(page(k, "overview", blocks))
}

/// Makes `card` a button that opens `route`: pointer, Space and Return, with the kit's focus
/// ring and a hover border. `label` is what assistive technology reads.
fn link(k: &Kit, card: El, route: Route, label: String) -> El {
    let card = card
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(label)
        .on_press(move |s: &mut App, _: &mut Tx| s.navigate(route))
        .hover_border(k.c.border_strong)
        .cursor(rune::Cursor::Pointer);
    k.focus_ring(card, 2.0, 2.0)
}

/// A block's heading: its icon and name, and a chevron after it (the block opens a screen).
fn heading(k: &Kit, glyph: &'static rune::Icon, title: String) -> El {
    row()
        .w_full()
        .gap(7.0)
        .items_center()
        .child(rune::icon(glyph, 15.0).color(k.c.icon_muted))
        .child(rune::text(title).font(crate::ui::theme::CARD_LABEL).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0))
        .child(rune::icon(&crate::ui::icons::CHEVRON_RIGHT, 12.0).color(k.c.text_muted))
}

/// `up $534.93 (2.6%)`, `down $3,517.31 (0.8%)`, `no change`: a change for assistive technology.
fn change_words(change: crate::model::Money, ratio: Option<f64>, sym: &str) -> String {
    if change.is_zero() {
        return "no change".to_owned();
    }
    let dir = if change.is_positive() { "up" } else { "down" };
    match ratio {
        Some(r) => format!("{dir} {} ({})", change.abs().format(sym), crate::ui::percent(r.abs())),
        None => format!("{dir} {}", change.abs().format(sym)),
    }
}
