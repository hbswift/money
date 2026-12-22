//! Saved vs grew (B4, windows 30–32): between two snapshots, each account's net paid in, its
//! growth and costs (the rest of the change) and the change itself. The arithmetic is
//! `model::saved`; the entry dialogs are `saved_form.rs`.

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Select};

use crate::app::App;
use crate::model::saved::SplitRow;
use crate::model::{Data, Money, SnapshotId};
use crate::ui::{EmptyState, MoneyText, badges, icons, theme};

/// The two snapshots compared, earlier first (the same pair the Accounts table compares).
pub fn pair(s: &App) -> Option<(SnapshotId, SnapshotId)> {
    let (from, to) = super::table::picked(s)?;
    Some((from?, to))
}

/// The pickers and Edit amounts in the Saved vs grew heading.
pub fn controls(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let d = &s.data;
    let (from, to) = pair(s)?;
    let (e, l) = (d.snapshot(from)?, d.snapshot(to)?);
    let labels: Vec<String> = d.snapshots.iter().rev().map(|x| x.date.short()).collect();
    let mut look = k.clone();
    look.c.text_base = theme::book_ink(k, s.book_color());
    look.c.icon_muted = look.c.text_base;
    look.ty.ui_medium = theme::body(14.5, 520.0, 19.0);
    let mut pick = |key: &str, label: &str, current: String, earlier: bool| {
        let menu = if earlier { &s.networth.compare.from_menu } else { &s.networth.compare.to_menu };
        Select::new(key.to_owned(), &labels).label(label).current(Some(&current))
            .open_state(menu, move |s: &mut App| if earlier { &mut s.networth.compare.from_menu } else { &mut s.networth.compare.to_menu })
            .on_choose(move |s: &mut App, chosen: &str, _: &mut Tx| {
                if let Some(id) = s.data.snapshots.iter().find(|x| x.date.short() == chosen).map(|x| x.id) {
                    super::table::choose(s, earlier, id);
                }
            })
            .build(&look, layer)
    };
    let edit = d.split(from, to).filter(|x| x.known > 0 && !s.read_only()).map(|_| {
        rune_kit::Button::new("Edit amounts").variant(rune_kit::ButtonVariant::Neutral).control_size(rune_kit::ControlSize::Small)
            .on_press(|s: &mut App, _: &mut Tx| s.open_saved_amounts())
            .build(k).key("networth/saved/edit")
    });
    Some(row().gap(12.0).items_center()
        .child(pick("networth/saved/from", "Earlier snapshot", e.date.short(), true))
        .child(icon(&icons::ARROW_RIGHT, 14.0).color(k.c.icon_muted).a11y_hidden())
        .child(pick("networth/saved/to", "Later snapshot", l.date.short(), false))
        .children(edit))
}

/// The tab's body.
pub fn view(s: &App, k: &Kit, compact: bool, layout: crate::ui::Layout) -> El {
    let d = &s.data;
    let sym = s.symbol();
    if d.snapshots.len() < 2 {
        return EmptyState::new("Choose two different snapshots", "A second date is needed to show a change.")
            .icon(&icons::CALENDAR).short().build(k).key("networth/saved/one");
    }
    let Some((from, to)) = pair(s) else { return el() };
    // The same date in both pickers (B4: "One date or same date twice"); the pickers stay.
    if from == to {
        return EmptyState::new("Choose two different snapshots", "A second date is needed to show a change.")
            .icon(&icons::CALENDAR).short().build(k).key("networth/saved/same");
    }
    let Some(split) = d.split(from, to) else { return el() };
    let (Some(e), Some(l)) = (d.snapshot(from), d.snapshot(to)) else { return el() };
    if split.rows.iter().all(|r| r.change.is_none()) {
        return EmptyState::new("No matching balances", "Choose two dates with a balance for the same account.")
            .icon(&icons::NET_WORTH).short()
            .action("networth/saved/update", "Update balances", |s: &mut App, _: &mut Tx| s.open_update_balances(None))
            .build(k).key("networth/saved/disjoint");
    }
    if split.known == 0 {
        let words = format!("Enter how much went into or out of each account from {} to {}. Money shows the rest of the change separately.", dates(e.date, l.date).0, dates(e.date, l.date).1);
        return EmptyState::new("How much did you put in?", words)
            .icon(&icons::NET_WORTH)
            .action("networth/saved/enter", "Enter amounts", |s: &mut App, _: &mut Tx| s.open_saved_amounts())
            .build(k).key("networth/saved/empty");
    }
    let mut out = col().key("networth/saved").w_full().gap(10.0);
    if split.unknown > 0 || split.unrecorded > 0 {
        let unknown = split.unknown + split.unrecorded;
        let first = if unknown == 1 { "1 account has no entry.".to_owned() } else { format!("{unknown} accounts have no entry.") };
        let second = if split.known == 1 { "The total below covers only the account with an amount.".to_owned() } else { format!("The total below covers only the {} with amounts.", split.known) };
        let extra = if split.unrecorded > 0 { " A missing balance can\u{2019}t be split." } else { "" };
        out = out.child(row().key("networth/saved/partial").w_full().gap(9.0).items_center().py(6.0).px(11.0).radius(10.0)
            .fill(k.c.warning.bg).border(1.0, k.c.warning.border).role("status")
            .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(text(format!("{first} {second}{extra}")).font(theme::body(13.0, 450.0, 19.0)).color(k.c.text_base).wrap().grow(1.0).w(0.0)));
    }
    let tracks: [f32; 4] = if compact { [1.52, 0.95, 1.04, 1.25] } else { [1.66, 1.0, 1.0, 1.17] };
    let cell = |i: usize, e: El, end: bool| {
        let c = row().grow(tracks[i]).w(0.0).min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(e)
    };
    let small = |w: &str, end: bool| { let t = text(w.to_owned()).font(theme::body(12.2, 450.0, 17.0)).color(k.c.text_muted).single_line(); if end { t.align(Align::End).w_full() } else { t } };
    let row_h = if compact { 31.0 } else if split.unknown > 0 { 30.0 } else { 33.0 };
    let mut table = col().key("networth/saved/table").w_full().role("table").label("Saved vs grew")
        .child(row().w_full().h(29.0).gap(11.0).px(10.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(cell(0, small("Account", false), false)).child(cell(1, small("Net paid in", true), true))
            .child(cell(2, small("Growth & costs", true), true)).child(cell(3, small("Change to net worth", true), true)));
    let dash = || text("\u{2014}").font(k.ty.ui).color(k.c.text_muted);
    let neutral = |m: Money| text(m.format_signed(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line();
    let change = |m: Money| MoneyText::new(m, sym).change().style(theme::tabular(k.ty.ui)).build(k);
    for r in &split.rows {
        let Some(a) = d.account(r.account) else { continue };
        let name = row().gap(9.0).items_center().min_w(0.0)
            .child(badges::account(k, a.category, &a.name).glyph(16.0))
            .child(text(a.name.clone()).font(theme::body(13.1, 505.0, 18.0)).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0))
            .children(r.liability.then(|| text("Debt").font(k.ty.small).color(k.c.text_muted)))
            .children(a.archived.then(|| text("Archived").font(k.ty.small).color(k.c.text_muted)));
        // Beside the summary a long name is cut at its cell's edge, not drawn over the amounts.
        let name = if layout.wide() { name.w_full() } else { name };
        table = table.child(row().key(format!("networth/saved/row-{}", a.id)).w_full().h(row_h).gap(11.0).px(10.0).items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).label(row_words(d, r, sym))
            .child(cell(0, name, false))
            .child(cell(1, r.paid.map_or_else(dash, neutral), true))
            .child(cell(2, r.growth.map_or_else(dash, change), true))
            .child(cell(3, r.change.map_or_else(dash, change), true)));
    }
    let total_name = if split.unknown + split.unrecorded == 0 { "Net worth".to_owned() } else if split.known == 1 { "1 account with an entry".to_owned() } else { format!("{} accounts with entries", split.known) };
    table = table.child(row().key("networth/saved/total").w_full().h(row_h + 4.0).gap(11.0).px(10.0).items_center().fill(theme::selected(k)).radius(8.0)
        .child(cell(0, text(total_name).font(k.ty.ui_medium).color(k.c.text_base).single_line(), false))
        .child(cell(1, text(split.paid.format_signed(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
        .child(cell(2, MoneyText::new(split.growth, sym).change().style(theme::tabular(k.ty.ui_medium)).build(k), true))
        .child(cell(3, MoneyText::new(split.change, sym).change().style(theme::tabular(k.ty.ui_medium)).build(k), true)));
    out.child(table).child(row().w_full().gap(8.0).items_start()
        .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
        .child(text("Linked bills fill in loan payments. Growth and costs can include price changes, interest, fees and corrections.")
            .font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)))
}

/// `Oct 1` and `Nov 1, 2026`: the year once when both share it.
pub fn dates(a: crate::model::Date, b: crate::model::Date) -> (String, String) {
    if a.year() == b.year() { (format!("{} {}", a.month_short(), a.day()), b.short()) } else { (a.short(), b.short()) }
}

fn row_words(d: &Data, r: &SplitRow, sym: &str) -> String {
    let name = d.account(r.account).map(|a| a.name.clone()).unwrap_or_default();
    match (r.change, r.paid, r.growth) {
        (None, _, _) => format!("{name}, Balance not recorded"),
        (Some(c), Some(p), Some(g)) => format!("{name}, net paid in {}, growth and costs {}, change {}", p.format_signed(sym), g.format_signed(sym), c.format_signed(sym)),
        (Some(c), _, _) => format!("{name}, no entry, change {}", c.format_signed(sym)),
    }
}
