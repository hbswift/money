//! History: net worth over time (optionally with assets and liabilities), and every snapshot
//! with its note, net worth and change, editable and deletable.

use std::borrow::Cow;

use rune::{Align, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Cell, ControlSize, Kit, SegmentedControl, Table, TableColumn};

use crate::app::App;
use crate::model::SnapshotId;
use crate::model::accounts::HistoryEntry;
use crate::ui::{ConfirmDialog, MoneyLineChart, MoneyText, section};

/// Rows the snapshot list shows before it scrolls.
const VISIBLE_ROWS: usize = 10;

pub fn view(s: &App, k: &Kit) -> El {
    let history = s.data.history();
    col().w_full().gap(crate::ui::theme::SECTION_GAP).child(chart(s, k, &history)).child(list(s, k, &history))
}

fn chart(s: &App, k: &Kit, history: &[HistoryEntry]) -> El {
    let sym = s.symbol();
    let toggle = SegmentedControl::new(&["Net worth", "With assets & liabilities"], Some(usize::from(s.networth.breakdown)))
        .label("Chart lines")
        .fit()
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.networth.breakdown = i == 1)
        .build(k)
        .key("networth/chart-lines");
    let body = if history.len() < 2 {
        col()
            .w_full()
            .h(120.0)
            .center()
            .child(text("The chart starts with your second snapshot.").font(k.ty.ui).color(k.c.text_muted))
    } else {
        let mut c = MoneyLineChart::new("networth/chart", sym)
            .label("Net worth over time")
            .labels(history.iter().map(|h| h.date.month_year()))
            .series("Net worth", history.iter().map(|h| h.totals.net_worth).collect());
        if s.networth.breakdown {
            c = c
                .series("Assets", history.iter().map(|h| h.totals.assets).collect())
                .series("Liabilities", history.iter().map(|h| h.totals.liabilities).collect());
        }
        c.height(200.0)
            .max_x_labels(6)
            .hovered(s.networth.hover)
            .on_hover(|s: &mut App, i| s.networth.hover = i)
            .build(k)
    };
    section(k, "networth/history-chart", "Net worth over time", Some(toggle), body)
}

/// The selected snapshot in the list, if it still exists.
pub fn selected(s: &App) -> Option<SnapshotId> {
    let id = s.networth.snapshots.selected().next()?.parse().ok().map(SnapshotId)?;
    s.data.snapshot(id).map(|x| x.id)
}

fn list(s: &App, k: &Kit, history: &[HistoryEntry]) -> El {
    let sel = selected(s);
    let edit = Button::new("Edit…")
        .control_size(ControlSize::Regular)
        .disabled(sel.is_none())
        .on_press(|s: &mut App, _: &mut Tx| {
            if let Some(id) = selected(s) {
                s.open_update_balances(Some(id));
            }
        })
        .build(k)
        .key("networth/snapshot-edit");
    let delete = Button::new("Delete…")
        .control_size(ControlSize::Regular)
        .variant(ButtonVariant::Ghost)
        .disabled(sel.is_none())
        .on_press(|s: &mut App, _: &mut Tx| s.networth.delete_snapshot = selected(s))
        .build(k)
        .key("networth/snapshot-delete");
    let trailing = row().gap(6.0).items_center().child(edit).child(delete);
    let sym = s.symbol().to_owned();
    let n = history.len();
    // Newest first: row i is history[n - 1 - i].
    let entry = |s: &App, i: usize| s.data.snapshots.len().checked_sub(i + 1).and_then(|j| s.data.history_at(j));
    let kk = k.clone();
    let table = Table::new(
        |s: &App| &s.networth.snapshots,
        |s: &mut App| &mut s.networth.snapshots,
        |s: &App| s.data.snapshots.len(),
        |s: &App, i| {
            let n = s.data.snapshots.len();
            Cow::Owned(n.checked_sub(i + 1).and_then(|j| s.data.snapshots.get(j)).map(|x| x.id.to_string()).unwrap_or_default())
        },
    )
    .name("Snapshots")
    .column(TableColumn::new("date", "Date").width(120.0).resizable(false))
    .column(TableColumn::new("note", "Note").flex(1.0).min(80.0).resizable(false))
    .column(TableColumn::new("net", "Net worth").width(130.0).align(Align::End).resizable(false))
    .column(TableColumn::new("change", "Change").width(130.0).align(Align::End).resizable(false))
    .cell(move |s: &App, i, column| {
        let Some(h) = entry(s, i) else { return Cell::text("") };
        match column {
            "date" => Cell::text(h.date.short()),
            "note" => Cell::text(h.note.clone()).muted(),
            "net" => Cell::el(MoneyText::new(h.totals.net_worth, &sym).style(kk.ty.text_small).build(&kk).w_full()),
            _ => match h.change {
                Some(c) => Cell::el(MoneyText::new(c.net_worth, &sym).change().style(kk.ty.text_small).build(&kk).w_full()),
                None => Cell::text("First").muted(),
            },
        }
    })
    .on_open(|s: &mut App, id: &str, _: &mut Tx| {
        if let Some(id) = id.parse().ok().map(SnapshotId) {
            s.open_update_balances(Some(id));
        }
    })
    .build(s, k);
    let style = rune_kit::TableStyle::from_kit(k);
    let height = style.header_height + style.row_height * n.clamp(1, VISIBLE_ROWS) as f32 + 2.0;
    let body = col()
        .w_full()
        .gap(8.0)
        .child(col().key("networth/snapshots").w_full().h(height).min_h(0.0).clip_rounded(k.radius.md).child(table.grow(1.0).min_h(0.0)))
        .child(
            text("Select a snapshot to edit or delete it; double-click or press Return to edit.")
                .font(k.ty.small)
                .color(k.c.text_muted),
        );
    section(k, "networth/history", "Snapshots", Some(trailing), body)
}

/// "Delete snapshot?" while one is waiting for confirmation.
pub fn confirm_delete(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(snap) = s.networth.delete_snapshot.and_then(|id| s.data.snapshot(id)) else { return };
    let n = snap.balances.len();
    ConfirmDialog::new(
        "networth/delete-snapshot",
        format!("Delete the snapshot of {}?", snap.date.short()),
        format!(
            "Its {n} balance{} and note will be removed from your history. This can't be undone.",
            if n == 1 { "" } else { "s" }
        ),
    )
    .open(true)
    .confirm("Delete snapshot", |s: &mut App, _: &mut Tx| s.confirm_delete_snapshot())
    .on_cancel(|s: &mut App, _: &mut Tx| s.networth.delete_snapshot = None)
    .build(k, layer);
}
