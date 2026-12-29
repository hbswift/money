//! Virtualized Transactions table (design `971536ec...png`, `ba04accc...png`) with native
//! Shift/Command/keyboard multi-select and pinned row details.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::{Cell, Kit, Table, TableColumn, TableStyle};

use super::copy::{
    account_label, parse_row_key, row_badge, row_category_text, row_key, status_pill,
};
use crate::app::App;
use crate::model::csv_import::{
    ImportReview, ImportRowId, RowBucket, RowState, SkipReason, StatementKind,
};
use crate::ui::{Layout, MoneyText, icons, theme};

/// Renders the Transactions table plus the single-row detail card (pinned below on normal windows,
/// or beside the table on `Layout::wide()` windows).
pub fn view(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    layout: Layout,
    multi_count: usize,
) -> El {
    let visible = draft.filtered_rows(&s.import.filter);
    if visible.is_empty() {
        return empty_filtered(k);
    }
    let ids: Vec<ImportRowId> = visible.iter().map(|r| r.id).collect();
    let show_detail = multi_count <= 1 && s.import.detail_open;
    let selected_row = show_detail
        .then(|| s.import.selected.and_then(|id| visible.iter().copied().find(|r| r.id == id)))
        .flatten();

    let reveal_marker = (multi_count <= 1)
        .then(|| s.import.selected.filter(|id| ids.contains(id)))
        .flatten()
        .map(|id| {
            rune::el()
                .key(format!("import/transactions/reveal-{}", id.0))
                .size(0.0, 0.0)
                .a11y_hidden()
                .on_mount(move |_: &mut App, tx: &mut Tx| {
                    tx.scroll_into_view_in("import/transactions/table", row_key(id));
                    tx.live_only();
                })
        });

    if layout.wide() && let Some(r) = selected_row {
        let side_w = 460.0;
        let table_w = (layout.width - side_w - 20.0).max(600.0);
        let table_slot = col()
            .w(0.0)
            .grow(1.0)
            .h_full()
            .min_h(0.0)
            .child(table(s, k, draft, &ids, table_w).w_full().grow(1.0).min_h(0.0))
            .children(reveal_marker);
        let detail_el = super::detail::card(s, k, layer, draft, r, false, true)
            .w(side_w)
            .max_h_full();
        return row()
            .key("import/transactions")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(20.0)
            .items_start()
            .child(table_slot)
            .child(detail_el);
    }

    let compact = layout.height < 640.0;
    let table_slot = col()
        .w_full()
        .grow(1.0)
        .min_h(if compact { 76.0 } else { 120.0 })
        .child(table(s, k, draft, &ids, layout.width).w_full().grow(1.0).min_h(0.0))
        .children(reveal_marker);
    let detail_el = selected_row.map(|r| super::detail::card(s, k, layer, draft, r, compact, false));

    col()
        .key("import/transactions")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(if compact { 8.0 } else { 10.0 })
        .child(table_slot)
        .children(detail_el)
}

pub fn empty_filtered(k: &Kit) -> El {
    row()
        .key("import/empty-filter")
        .w_full()
        .py(36.0)
        .gap(8.0)
        .center()
        .child(text("No transactions in this view.").font(k.ty.ui).color(k.c.text_muted))
        .child(
            crate::ui::buttons::section_action("Show all")
                .on_press(|s: &mut App, _: &mut Tx| s.clear_import_filters())
                .build(k)
                .key("import/empty-filter/show-all"),
        )
}

fn table(s: &App, k: &Kit, draft: &ImportReview, ids: &[ImportRowId], width: f32) -> El {
    let pos: HashMap<ImportRowId, usize> =
        draft.rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let indices: Vec<usize> = ids.iter().filter_map(|id| pos.get(id).copied()).collect();
    let rows = Rc::new(indices);
    let count = rows.len();

    let style = TableStyle {
        row_height: 43.0,
        header_height: 33.0,
        cell_pad: 2.0,
        font: k.ty.ui,
        header_font: theme::body(12.5, 475.0, 18.0),
        text: k.c.text_base,
        selected: theme::selected(k),
        rule: k.c.border_weak,
        ..theme::table_style(k)
    };

    let show_account = width >= 760.0;
    let show_category = width >= 580.0;
    let date_w = if width >= 760.0 { 110.0 } else { 98.0 };
    // 10pt trailing pad on Amount + 2pt + 2pt cell_pad + 10pt leading pad on Status = 24pt gutter.
    const GUTTER_HALF: f32 = 10.0;
    let amount_w = if width >= 760.0 { 126.0 } else { 108.0 };
    let status_w = if width >= 760.0 { 124.0 } else { 112.0 };
    let cell_w = s
        .import
        .table
        .column_width("amount")
        .unwrap_or(amount_w)
        .max(94.0)
        - 2.0 * style.cell_pad
        - GUTTER_HALF;

    let kit = k.clone();
    let chosen = theme::selected_inks(k);
    let symbol = s.symbol().to_owned();
    let (cells, ids_of) = (rows.clone(), rows);

    let mut tbl = Table::new(
        |s: &App| &s.import.table,
        |s: &mut App| &mut s.import.table,
        move |_: &App| count,
        move |s: &App, i| {
            Cow::Owned(
                ids_of
                    .get(i)
                    .and_then(|&j| s.data.import.draft.as_ref()?.rows.get(j))
                    .map(|r| row_key(r.id))
                    .unwrap_or_default(),
            )
        },
    )
    .name("Transactions")
    .style(style)
    .column(TableColumn::new("date", "Date").width(date_w).min(86.0))
    .column(TableColumn::new("payee", "Payee").flex(1.4).min(110.0));

    if show_account {
        tbl = tbl.column(TableColumn::new("account", "Account").flex(0.85).min(96.0));
    }
    if show_category {
        tbl = tbl.column(TableColumn::new("category", "Category").flex(0.75).min(80.0));
    }
    let header_font = style.header_font;
    tbl = tbl
        .column(TableColumn::new("amount", "Amount").width(amount_w).min(94.0).align(Align::End))
        .column(TableColumn::new("status", "Status").width(status_w).min(98.0))
        .column(TableColumn::new("chev", "").label("Details").width(22.0).min(20.0).resizable(false))
        .header_cell(move |_s, col_id, k| match col_id {
            "amount" => Some(
                text("Amount")
                    .font(header_font)
                    .color(k.c.text_muted)
                    .single_line()
                    .pr(GUTTER_HALF),
            ),
            "status" => Some(
                text("Status")
                    .font(header_font)
                    .color(k.c.text_muted)
                    .single_line()
                    .pl(GUTTER_HALF),
            ),
            _ => None,
        });

    tbl.cell(move |s: &App, i, column| {
        let Some(draft) = s.data.import.draft.as_ref() else { return Cell::text("") };
        let Some(r) = cells.get(i).and_then(|&j| draft.rows.get(j)) else { return Cell::text("") };
        let Some(parsed) = draft.parsed(r) else { return Cell::text("") };
        let is_selected =
            s.import.table.is_selected(&row_key(r.id)) || s.import.multi_selected.contains(&r.id);
        let k = if is_selected { &chosen } else { &kit };
        let skipped = r.state.bucket() == RowBucket::Skipped;
        let ink = if skipped { k.c.text_muted } else { k.c.text_base };

        match column {
            "date" => Cell::el(
                text(parsed.date.short())
                    .font(theme::tabular(k.ty.ui))
                    .color(ink)
                    .single_line(),
            ),
            "payee" => {
                let name = draft.display_payee(r);
                let badge = row_badge(s, k, draft, r).disc(28.0);
                let mut lead = col()
                    .w(0.0)
                    .min_w(0.0)
                    .grow(1.0)
                    .child(text(name.to_owned()).font(k.ty.ui_medium).color(ink).single_line().truncate());
                if !show_account {
                    lead = lead.child(
                        text(account_label(s, r.source_account))
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .single_line()
                            .truncate(),
                    );
                }
                Cell::el(row().w_full().gap(9.0).items_center().child(badge).child(lead))
            }
            "account" => Cell::el(
                text(account_label(s, r.source_account))
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate(),
            ),
            "category" => {
                let color = if r.state.bucket() == RowBucket::ToReview {
                    theme::amber(k)
                } else if skipped {
                    k.c.text_muted
                } else {
                    k.c.text_base
                };
                Cell::el(
                    text(row_category_text(s, r))
                        .font(k.ty.ui)
                        .color(color)
                        .single_line()
                        .truncate(),
                )
            }
            "amount" => {
                let el = if r.is_income_row() {
                    let pos = -parsed.amount;
                    text(format!("+{}", pos.format(&symbol)))
                        .font(theme::tabular(k.ty.ui_medium))
                        .color(theme::gain(k))
                        .w(cell_w)
                        .align(Align::End)
                        .single_line()
                } else if matches!(r.state, RowState::Skipped(SkipReason::Transfer { .. }))
                    || (skipped && parsed.statement_kind == StatementKind::CardPayment)
                {
                    MoneyText::new(parsed.amount.abs(), &symbol)
                        .muted()
                        .compact_if_huge()
                        .style(k.ty.ui_medium)
                        .column(k, cell_w)
                } else {
                    let mt = MoneyText::new(parsed.amount, &symbol)
                        .compact_if_huge()
                        .style(k.ty.ui_medium);
                    let mt = if skipped { mt.muted() } else { mt };
                    mt.column(k, cell_w)
                };
                Cell::el(el.pr(GUTTER_HALF))
            }
            "status" => Cell::el(status_pill(k, &r.state).pl(GUTTER_HALF)),
            _ => Cell::el(
                row()
                    .w_full()
                    .center()
                    .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.icon_muted).a11y_hidden()),
            ),
        }
    })
    .on_select(|s: &mut App, id: &str, tx: &mut Tx| {
        if let Some(rid) = parse_row_key(id) && s.set_import_selection(Some(rid), true) {
            s.reveal_selected_import_row(tx);
        }
    })
    .on_open(|s: &mut App, id: &str, tx: &mut Tx| {
        if let Some(rid) = parse_row_key(id) && s.set_import_selection(Some(rid), true) {
            s.reveal_selected_import_row(tx);
        }
    })
    .row({
        let rule = k.c.border_weak;
        let sel_fill = theme::selected(k);
        let ids_for_row = ids.to_vec();
        move |s: &App, i, r| {
            let r = r.border_sides([0.0, 0.0, 1.0, 0.0], rule);
            if ids_for_row.get(i).is_some_and(|id| s.import.multi_selected.contains(id)) {
                r.fill(sel_fill)
            } else {
                r
            }
        }
    })
    .scroll_bar(true)
    .build(s, k)
    .on_key_preview(|s: &mut App, _: &rune::KeyEvent, _: &mut Tx| {
        (!s.import.detail_tags.typed().trim().is_empty()
            || !s.import.bulk_tags.typed().trim().is_empty())
            && !s.flush_typed_import_tags()
    })
    .chain_on_layout_tx(|s: &mut App, rect: [f32; 4], tx: &mut Tx| {
        let h = rect[3];
        if (h - s.import.table_height).abs() > 0.5 {
            s.import.table_height = h;
            s.reveal_selected_import_row(tx);
            tx.live_only();
        }
    })
    .on_unmount(|s: &mut App, tx: &mut Tx| {
        s.import.table_height = 0.0;
        tx.live_only();
    })
}
