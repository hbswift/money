//! Compare: two snapshots side by side, account by account, with subtotals and net worth.

use rune::{El, Tx, col, row, text};
use rune_kit::{Kit, Select};

use super::cells::{self, GAP, PAD_X};
use crate::app::App;
use crate::model::accounts::{CompareRow, Comparison};
use crate::model::{Money, SnapshotId, Totals};
use crate::ui::{EmptyState, icons, section};

/// The two snapshots Compare shows: the user's picks if they still exist, else the one before
/// the latest and the latest.
pub fn picked(s: &App) -> Option<(SnapshotId, SnapshotId)> {
    let d = &s.data;
    let exists = |id: Option<SnapshotId>| id.filter(|id| d.snapshot(*id).is_some());
    let from = exists(s.networth.compare.from).or_else(|| d.previous_snapshot().map(|x| x.id))?;
    let to = exists(s.networth.compare.to).or_else(|| d.latest_snapshot().map(|x| x.id))?;
    Some((from, to))
}

pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let d = &s.data;
    let Some(c) = picked(s).and_then(|(from, to)| d.compare(from, to)) else {
        return EmptyState::new(
            "Nothing to compare yet",
            "Compare needs two snapshots. Update your balances again next month to see what changed, \
             account by account.",
        )
        .icon(&icons::NET_WORTH)
        .build(k);
    };
    let sym = s.symbol();
    let trailing = pickers(s, k, layer, &c);
    let columns = [c.from_date.short(), c.to_date.short(), "Change".to_owned()];
    let from_totals = c.totals_from();
    let to_totals = c.totals_to();
    let delta = c.change();
    let mut body = col().w_full().child(cells::header(k, "Account", &columns));
    for (title, rows, liability, pick) in [
        ("Assets", &c.assets, false, (|t: Totals| t.assets) as fn(Totals) -> Money),
        ("Liabilities", &c.liabilities, true, |t: Totals| t.liabilities),
    ] {
        if rows.is_empty() {
            continue;
        }
        body = body
            .child(text(title).font(k.ty.small_medium).color(k.c.text_muted).px(PAD_X).pt(12.0).pb(2.0))
            .children(rows.iter().map(|r| account_row(k, sym, r)))
            .child(total_row(
                k,
                sym,
                &format!("Total {}", title.to_lowercase()),
                (pick(from_totals), pick(to_totals), pick(delta)),
                liability,
                false,
            ));
    }
    body = body.child(total_row(
        k,
        sym,
        "Net worth",
        (from_totals.net_worth, to_totals.net_worth, delta.net_worth),
        false,
        true,
    ));
    section(k, "networth/compare", "Compare snapshots", Some(trailing), body)
}

/// "From [date ▾] to [date ▾]": every snapshot, newest first.
fn pickers(s: &App, k: &Kit, layer: &mut Vec<El>, c: &Comparison) -> El {
    let d = &s.data;
    let labels: Vec<String> = d.snapshots.iter().rev().map(|x| x.date.short()).collect();
    let id_of = |s: &App, label: &str| s.data.snapshots.iter().find(|x| x.date.short() == label).map(|x| x.id);
    let from = Select::new("networth/compare/from", &labels)
        .label("From")
        .width(150.0)
        .current(Some(&c.from_date.short()))
        .open_state(&s.networth.compare.from_menu, |s: &mut App| &mut s.networth.compare.from_menu)
        .on_choose(move |s: &mut App, label: &str, _: &mut Tx| {
            if let Some(id) = id_of(s, label) {
                s.networth.compare.from = Some(id);
            }
        })
        .build(k, layer)
        .key("networth/compare/from-trigger");
    let to = Select::new("networth/compare/to", &labels)
        .label("To")
        .width(150.0)
        .current(Some(&c.to_date.short()))
        .open_state(&s.networth.compare.to_menu, |s: &mut App| &mut s.networth.compare.to_menu)
        .on_choose(move |s: &mut App, label: &str, _: &mut Tx| {
            if let Some(id) = id_of(s, label) {
                s.networth.compare.to = Some(id);
            }
        })
        .build(k, layer)
        .key("networth/compare/to-trigger");
    row()
        .gap(8.0)
        .items_center()
        .child(from)
        .child(text("to").font(k.ty.ui).color(k.c.text_muted))
        .child(to)
}

fn account_row(k: &Kit, sym: &str, r: &CompareRow) -> El {
    let mut sub = r.category.label().to_owned();
    if r.archived {
        sub.push_str(" · archived");
    }
    let names = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(1.0)
        .child(text(r.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
        .child(text(sub).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
    let change = match (r.from, r.to) {
        (Some(_), Some(_)) => cells::change(k, sym, r.change(), r.ratio(), r.is_liability(), false),
        (None, _) => with_note(cells::change(k, sym, r.change(), None, r.is_liability(), false), k, "New"),
        (_, None) => with_note(cells::change(k, sym, r.change(), None, r.is_liability(), false), k, "Not recorded"),
    };
    row()
        .key(format!("networth/compare/account-{}", r.account))
        .w_full()
        .min_h(40.0)
        .py(5.0)
        .px(PAD_X)
        .gap(GAP)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(names)
        .child(cells::amount(k, sym, r.from, false))
        .child(cells::amount(k, sym, r.to, false))
        .child(change)
}

fn with_note(cell: El, k: &Kit, note: &str) -> El {
    cell.child(text(note.to_owned()).font(k.ty.small).color(k.c.text_muted).align(rune::Align::End).w_full())
}

/// A subtotal or the net-worth line: `(from, to, change)`.
fn total_row(k: &Kit, sym: &str, label: &str, (from, to, change): (Money, Money, Money), liability: bool, net: bool) -> El {
    let key = format!("networth/compare/{}", label.to_lowercase().replace(' ', "-"));
    let style = if net { crate::ui::theme::SECTION_TITLE } else { k.ty.ui_medium };
    row()
        .key(key)
        .w_full()
        .min_h(36.0)
        .py(6.0)
        .px(PAD_X)
        .gap(GAP)
        .items_center()
        .mt(if net { 8.0 } else { 0.0 })
        .border_sides([if net { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], k.c.border_base)
        .label(format!("{label}: {} to {}", from.format(sym), to.format(sym)))
        .child(text(label.to_owned()).font(style).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).single_line().truncate())
        .child(cells::amount(k, sym, Some(from), true))
        .child(cells::amount(k, sym, Some(to), true))
        .child(cells::change(k, sym, change, from.change_ratio(to), liability, true))
}
