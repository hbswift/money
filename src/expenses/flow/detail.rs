//! Refund bar, no-positive-streams summary, and the "More categories" overflow list for Flow.

use std::rc::Rc;

use rune::{Align, Cursor, El, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::canvas::swatch;
use super::{header, item_spoken, mode_switch, row_key_nav};
use crate::app::App;
use crate::instant::switching;
use crate::model::Money;
use crate::model::book::plural;
use crate::model::flow::{FlowData, FlowKind, RefundItem};
use crate::ui::layout::{text_width, widest_figure};
use crate::ui::{MoneyText, badges, buttons, icons, loss, theme};

pub(super) fn refund_key(kind: FlowKind) -> String {
    match kind {
        FlowKind::Category(id) => format!("expenses/flow/refund-{id}"),
        FlowKind::Utilities => "expenses/flow/refund-utilities".to_owned(),
        FlowKind::More => "expenses/flow/refund-more".to_owned(),
    }
}

fn overflow_key(kind: FlowKind) -> String {
    match kind {
        FlowKind::Category(id) => format!("expenses/flow/overflow-cat-{id}"),
        FlowKind::Utilities => "expenses/flow/overflow-utilities".to_owned(),
        FlowKind::More => "expenses/flow/overflow-more".to_owned(),
    }
}

fn refund_spoken(item: &RefundItem, sym: &str) -> String {
    let action = match item.kind {
        FlowKind::Utilities => "Show utility categories",
        _ => "Show bills",
    };
    format!("{} refund, {}, Net refund, {}, {action}", item.label, item.amount.format(sym), plural(item.bills, "bill"))
}

pub(super) fn refund_section(
    s: &App, k: &Kit, flow: &FlowData, nav_keys: Rc<Vec<String>>, nav_offset: usize, tiny: bool,
) -> El {
    let sym = s.symbol();
    let single = flow.refunds.len() == 1 && !tiny;
    let total_el = row().key("expenses/flow/net-total").gap(14.0).items_center()
        .child(text("Total spent").font(theme::body(if tiny { 12.5 } else { 13.5 }, 540.0, 19.0)).color(k.c.text_muted).single_line())
        .child(MoneyText::new(flow.net_total, sym).compact_if_huge().style(theme::body(if tiny { 13.5 } else { 17.0 }, 635.0, 22.0)).build(k));

    let refund_row = |i: usize, r: &RefundItem| {
        let kind = r.kind;
        let nav_idx = nav_offset + i;
        let keys = nav_keys.clone();
        let selected = matches!(kind, FlowKind::Category(id) if s.expenses.category == Some(id));
        let mut item = row().key(refund_key(kind)).h(if tiny { 30.0 } else { 36.0 }).px(8.0).gap(10.0)
            .items_center().radius(7.0).role("button").focusable(true).press_on_return()
            .cursor(Cursor::Pointer).hover_fill(theme::selected(k)).label(refund_spoken(r, sym));
        if selected {
            item = item.fill(theme::selected(k).alpha(0.65)).border(1.0, k.c.border_focus.alpha(0.45));
        }
        item.child(text(format!("{} refund", r.label)).font(theme::body(if tiny { 12.5 } else { 13.5 }, 520.0, 19.0)).color(k.c.text_base).single_line().truncate().grow(1.0).w(0.0).min_w(0.0))
            .child(MoneyText::new(r.amount, sym).compact_if_huge().style(theme::body(if tiny { 12.5 } else { 14.0 }, 580.0, 19.0)).build(k))
            .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.icon_muted).a11y_hidden())
            .on_press(move |s: &mut App, tx: &mut Tx| s.activate_flow_item(kind, tx))
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| row_key_nav(s, ev, tx, kind, nav_idx, &keys))
    };

    let wrap = col().key("expenses/flow/refunds").w_full().pt(8.0).gap(4.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak);
    if single {
        wrap.child(row().w_full().items_center().gap(16.0)
            .child(refund_row(0, &flow.refunds[0]).w_frac(0.48).min_w(240.0))
            .child(el().grow(1.0))
            .child(total_el))
    } else {
        let mut list = wrap;
        for (i, r) in flow.refunds.iter().enumerate() {
            list = list.child(refund_row(i, r).w_full());
        }
        list.child(row().w_full().pt(4.0).px(8.0).gap(10.0).items_center()
            .child(text("Total spent").font(theme::body(if tiny { 12.5 } else { 14.0 }, 600.0, 20.0)).color(k.c.text_base).grow(1.0))
            .child(MoneyText::new(flow.net_total, sym).compact_if_huge().style(theme::body(if tiny { 13.5 } else { 16.0 }, 640.0, 21.0)).build(k))
            .child(el().w(13.0).a11y_hidden()))
    }
}

/// Flow view when there are bills in the period, yet every category netted to a refund or $0.00.
pub(super) fn no_positive_view(s: &App, k: &Kit, flow: &FlowData, caption: &str, region_label: &str, tiny: bool) -> El {
    let sym = s.symbol();
    let total_color = if flow.net_total.is_negative() { loss(k) } else { k.c.text_base };
    let note = if flow.refunds.is_empty() {
        "Bills and refunds in this period balance to $0.00, so there are no spending streams to draw."
    } else {
        "Every category in this period is a net refund, so there are no positive spending streams to draw."
    };
    let mut box_el = col().key("expenses/flow").role("region").label(region_label.to_owned()).w_full().gap(12.0)
        .child(header(s, k))
        .child(col().key("expenses/flow/empty-positive").w_full().py(18.0).px(16.0).radius(10.0).fill(theme::tint(k)).gap(4.0)
            .child(text(if flow.refunds.is_empty() { "Total spent" } else { "Net refund" }).font(k.ty.small_medium).color(k.c.text_muted))
            .child(text(flow.net_total.format(sym)).font(theme::tabular(theme::display(28.0))).color(total_color))
            .child(text(format!("{caption} \u{b7} {note}")).font(k.ty.small).color(k.c.text_muted).wrap()));
    if !flow.refunds.is_empty() {
        let nav_keys = Rc::new(flow.refunds.iter().map(|r| refund_key(r.kind)).collect());
        box_el = box_el.child(refund_section(s, k, flow, nav_keys, 0, tiny));
    }
    box_el
}

/// The "More categories" view opened from the overflow row.
pub(super) fn overflow_view(s: &App, k: &Kit, flow: &FlowData, tiny: bool, roomy: bool) -> El {
    let sym = s.symbol();
    let more_total: Money = flow.overflow.iter().map(|i| i.amount).sum();
    let has_refunds = !flow.refunds.is_empty();
    let back = buttons::back("By category")
        .on_press(switching(|s: &mut App, tx: &mut Tx| s.close_flow_overflow(tx)))
        .build(k)
        .key("expenses/flow/back");
    let top = row().w_full().items_center().justify_between().child(back).child(mode_switch(s, k));
    let heading = row().key("expenses/flow/overflow-head").w_full().items_center().justify_between().pb(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("More categories").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(MoneyText::new(more_total, sym).compact_if_huge().style(theme::body(17.0, 620.0, 22.0)).build(k));

    let nav_keys: Rc<Vec<String>> = Rc::new(flow.overflow.iter().map(|i| overflow_key(i.kind)).collect());
    let amount_font = theme::tabular(k.ty.ui_medium);
    let share_font = theme::tabular(k.ty.small);
    let amount_w = widest_figure(flow.overflow.iter().map(|i| MoneyText::new(i.amount, sym).compact_if_huge().shown()), amount_font).max(76.0);
    let share_w = text_width("100.0%", share_font) + 2.0;

    let mut rows = col().key("expenses/flow/overflow-list").w_full();
    for (i, item) in flow.overflow.iter().enumerate() {
        let kind = item.kind;
        let keys = nav_keys.clone();
        let color = swatch(k, kind, &item.match_name, i + flow.items.len());
        let selected = matches!(kind, FlowKind::Category(id) if s.expenses.category == Some(id));
        let mut r = row().key(overflow_key(kind)).w_full().h(if roomy { 40.0 } else { 36.0 }).px(8.0).gap(10.0)
            .items_center().radius(7.0).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .role("button").focusable(true).press_on_return().cursor(Cursor::Pointer)
            .hover_fill(theme::selected(k)).label(item_spoken(item, sym, has_refunds));
        if selected {
            r = r.fill(theme::selected(k).alpha(0.65));
        }
        if !tiny {
            r = r.child(
                row().size(24.0, 24.0).center().radius(12.0).fill(color.alpha(if k.dark { 0.15 } else { 0.10 })).a11y_hidden()
                    .child(icon(badges::category_icon(&item.match_name), 14.0).color(color).a11y_hidden()),
            );
        }
        r = r
            .child(text(item.label.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(item.label.clone()).grow(1.0).w(0.0).min_w(0.0))
            .child(MoneyText::new(item.amount, sym).compact_if_huge().style(amount_font).column(k, amount_w))
            .child(text(item.share_words()).font(share_font).color(k.c.text_muted).align(Align::End).w(share_w).single_line())
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden())
            .on_press(move |s: &mut App, tx: &mut Tx| s.activate_flow_item(kind, tx))
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| row_key_nav(s, ev, tx, kind, i, &keys));
        rows = rows.child(r);
    }

    col().key("expenses/flow").role("region").label(format!("More categories, {}", more_total.format(sym))).w_full().gap(10.0)
        .child(top).child(heading).child(rows)
}
