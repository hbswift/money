//! Snapshots: every snapshot with its note, net worth and change, editable and deletable.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, Cx, El, Tx, col, row, text};
use rune_kit::{Cell, Kit, Table, TableColumn};

use crate::app::App;
use crate::model::SnapshotId;
use crate::model::accounts::HistoryEntry;
use crate::ui::{ConfirmDialog, MoneyText, buttons, section, theme};

/// Rows the snapshot list shows before it scrolls, unless a tall window has room for more.
const VISIBLE_ROWS: usize = 10;

pub fn view(s: &App, cx: &Cx<App>, k: &Kit, layout: crate::ui::Layout) -> El {
    let history = s.networth.history_cache.get_or_compute(super::data_stamp(s), || s.data.history());
    list(s, cx, k, history, layout)
}

/// The selected snapshot in the list, if it still exists.
pub fn selected(s: &App) -> Option<SnapshotId> {
    let id = s.networth.snapshots.selected().next()?.parse().ok().map(SnapshotId)?;
    s.data.snapshot(id).map(|x| x.id)
}

fn list(s: &App, cx: &Cx<App>, k: &Kit, history: Rc<Vec<HistoryEntry>>, layout: crate::ui::Layout) -> El {
    let sel = selected(s);
    let edit = buttons::row_edit("Edit")
        .disabled(sel.is_none() || crate::ui::edits::locked())
        .on_press(|s: &mut App, _: &mut Tx| {
            if let Some(id) = selected(s) {
                s.open_update_balances(Some(id));
            }
        })
        .build(k)
        .key("networth/snapshot-edit");
    let delete = buttons::build_danger(
        buttons::row_danger("Delete")
            .disabled(sel.is_none() || crate::ui::edits::locked())
            .on_press(|s: &mut App, _: &mut Tx| s.networth.delete_snapshot = selected(s)),
        k,
    )
    .key("networth/snapshot-delete");
    let trailing = row().gap(8.0).items_center().child(edit).child(delete);
    let sym = s.money_fmt().to_owned();
    let n = history.len();
    let kit = k.clone();
    let chosen = theme::selected_inks(k);
    let mut on_card = k.clone();
    on_card.c.bg_base = theme::card_fill(k);
    let style = theme::table_style(&on_card);
    let amounts = |figures: &mut dyn Iterator<Item = MoneyText>| {
        let need = crate::ui::layout::widest_figure(figures.map(|m| m.shown()), k.ty.text_small) + 2.0 * style.cell_pad;
        need.max(130.0)
    };
    let net_w = amounts(&mut history.iter().map(|h| MoneyText::new(h.totals.net_worth, sym.as_fmt())));
    let change_w = amounts(&mut history.iter().filter_map(|h| h.change).map(|c| MoneyText::new(c.net_worth, sym.as_fmt()).change()));
    let date_w = 120.0;
    let room = crate::ui::section_body_width(layout.width) - date_w - net_w - change_w;
    let by_w = (room - 80.0).clamp(100.0, 190.0);
    let rows = history.clone();
    let table = Table::new(
        |s: &App| &s.networth.snapshots,
        |s: &mut App| &mut s.networth.snapshots,
        |s: &App| s.data.snapshots.len(),
        |s: &App, i| {
            let n = s.data.snapshots.len();
            Cow::Owned(n.checked_sub(i + 1).and_then(|j| s.data.snapshots.get(j)).map(|x| x.id.to_string()).unwrap_or_default())
        },
    )
    .name("Snapshots").style(style)
    .scroll_wide(true).scroll_bar(true).frozen_columns(1)
    .column(TableColumn::new("date", "Date").width(date_w).resizable(false))
    .column(TableColumn::new("note", "Note").flex(1.0).min(72.0).resizable(false))
    .column(TableColumn::new("by", "Recorded by").width(by_w).resizable(false))
    .column(TableColumn::new("net", "Net worth").width(net_w).align(Align::End).resizable(false))
    .column(TableColumn::new("change", "Change").width(change_w).align(Align::End).resizable(false))
    .cell(move |s: &App, i, column| {
        // Newest first: row i is rows[rows.len() - 1 - i].
        let Some(h) = rows.len().checked_sub(i + 1).and_then(|j| rows.get(j)) else { return Cell::text("") };
        let k = if sel == Some(h.id) { &chosen } else { &kit };
        match column {
            "date" => Cell::text(h.date.short()),
            "note" => Cell::text(h.note.clone()).color(k.c.text_muted),
            "by" => Cell::text(s.data.snapshots.get(rows.len() - 1 - i).map(|x| x.recorded_by().label()).unwrap_or_default()).color(k.c.text_muted),
            "net" => Cell::el(MoneyText::new(h.totals.net_worth, sym.as_fmt()).style(k.ty.text_small).build(k).w_full()),
            _ => match h.change {
                Some(c) => Cell::el(MoneyText::new(c.net_worth, sym.as_fmt()).change().style(k.ty.text_small).build(k).w_full()),
                None => Cell::text("First").color(k.c.text_muted),
            },
        }
    })
    .on_open(|s: &mut App, id: &str, _: &mut Tx| {
        if let Some(id) = id.parse().ok().map(SnapshotId) {
            s.open_update_balances(Some(id));
        }
    })
    .build(s, &on_card);
    let head = style.header_height + 2.0;
    let visible = layout.rows(cx, ["networth/page", "networth/snapshots", "networth/history"], head, style.row_height, VISIBLE_ROWS);
    let height = head + style.row_height * n.clamp(1, visible) as f32;
    let body = col()
        .w_full()
        .gap(8.0)
        .child(col().key("networth/snapshots").w_full().h(height).min_h(0.0).clip_rounded(k.radius.md).child(table.grow(1.0).min_h(0.0)))
        .child(
            text("Select a snapshot to edit or delete it. Double-click or press Return to edit.")
                .font(k.ty.small)
                .color(k.c.text_muted),
        );
    section(k, "networth/history", "Snapshots", Some(trailing), body)
}

/// "Delete snapshot?" while one is waiting for confirmation.
pub fn confirm_delete(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(snap) = s.networth.delete_snapshot.and_then(|id| s.data.snapshot(id)) else { return };
    let n = snap.balances.len();
    let mut after = s.data.clone();
    after.snapshots.retain(|x| x.id != snap.id);
    let broken = after.broken_paid_in();
    let extra = match broken {
        0 => String::new(),
        1 => " This change will remove 1 amount between snapshots. Enter it again for the new dates.".to_owned(),
        n => format!(" This change will remove {n} amounts between snapshots. Enter them again for the new dates."),
    };
    ConfirmDialog::new(
        "networth/delete-snapshot",
        format!("Delete the snapshot of {}?", snap.date.short()),
        format!(
            "Its {n} balance{} and note will be removed from your history. This can't be undone.{extra}",
            if n == 1 { "" } else { "s" }
        ),
    )
    .cancel_is_default()
    .open(true)
    .confirm("Delete snapshot", crate::instant::switching(|s: &mut App, _: &mut Tx| s.confirm_delete_snapshot()))
    .on_cancel(|s: &mut App, _: &mut Tx| s.networth.delete_snapshot = None)
    .build(k, layer);
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
