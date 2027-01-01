//! Refund bar, no-positive-streams summary, and the "More categories" overflow list for Flow.

use std::rc::Rc;

use rune::{Align, Cursor, El, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::canvas::swatch;
use super::{RowSource, header, item_spoken, mode_switch, row_key_nav};
use crate::app::App;
use crate::instant::switching;
use crate::model::book::plural;
use crate::model::expenses::{Period, Scope};
use crate::model::flow::{FlowData, FlowKind, RefundItem};
use crate::model::{Data, Money};
use crate::ui::layout::{text_width, widest_figure};
use crate::ui::{MoneyText, badges, buttons, chip, headline_label, icons, loss, theme};

/// While privacy mode is on, folds net-refund categories into `flow.items` and re-applies
/// `max_rows` so refund signs never split into a separate section or exceed the row cap.
pub(super) fn fold_refunds_for_privacy(
    d: &Data,
    period: Period,
    scope: Scope,
    flow: &mut FlowData,
    max_rows: usize,
) {
    if flow.refunds.is_empty() {
        return;
    }
    let existing_more = flow.items.iter().position(|i| i.kind == FlowKind::More).map(|p| flow.items.remove(p));
    for r in flow.refunds.drain(..) {
        flow.items.push(crate::model::flow::FlowItem {
            kind: r.kind,
            label: r.label,
            match_name: r.match_name,
            amount: r.amount,
            share_tenths: 0,
            bills: r.bills,
        });
    }
    let cap = max_rows.max(2);
    let needs_more = existing_more.is_some() || flow.items.len() > cap;
    if needs_more {
        let keep = cap - 1;
        if flow.items.len() > keep {
            let excess: Vec<_> = flow.items.drain(keep..).collect();
            let mut combined = excess;
            combined.append(&mut flow.overflow);
            flow.overflow = combined;
        }
        let bills = d.flow_bill_count(period, scope, &flow.overflow);
        let amount: Money = flow.overflow.iter().map(|i| i.amount).sum();
        flow.items.push(crate::model::flow::FlowItem {
            kind: FlowKind::More,
            label: format!("{} more categories", flow.overflow.len()),
            match_name: String::new(),
            amount,
            share_tenths: 0,
            bills,
        });
    }
}

fn source_title(has_refunds: bool, scope: Scope) -> &'static str {
    if has_refunds { "Before net refunds" } else if scope == Scope::Utilities { "Total utilities" } else { "Total spent" }
}

pub(super) fn region_summary(s: &App, flow: &FlowData, caption: &str, sym: crate::model::MoneyFmt<'_>) -> String {
    let scope_words = if s.expenses.scope == Scope::Utilities { "utilities only, " } else { "" };
    let tags_words = if s.expenses.tags.is_active() { format!("tagged {}, ", s.expenses.tags.words()) } else { String::new() };
    if !flow.refunds.is_empty() && !flow.items.is_empty() {
        format!(
            "Spending flow, {caption}, {scope_words}{tags_words}before net refunds {}, total spent {}",
            flow.positive_total.format(sym), flow.net_total.format(sym)
        )
    } else {
        format!("Spending flow, {caption}, {scope_words}{tags_words}total spent {}", flow.net_total.format(sym))
    }
}

/// Minimum vertical height the left total column needs (including wrapped title, caption and
/// active tag chips) so the diagram never clips or spills over into neighbouring sections.
pub(super) fn source_min_height(
    s: &App, k: &Kit, flow: &FlowData, caption: &str,
    width: f32, total_size: f32,
) -> f32 {
    let avail = (width - 12.0).max(80.0);
    let title = source_title(!flow.refunds.is_empty(), s.expenses.scope);
    let title_h = rune::text::measure(title, &[], theme::CARD_LABEL, Some(avail)).1;
    let amount_h = theme::display(total_size).line_height;
    let caption_h = rune::text::measure(caption, &[], k.ty.small, Some(avail)).1;
    let mut h = title_h + 4.0 + amount_h + 4.0 + caption_h;
    if s.expenses.tags.is_active() {
        let join = if s.expenses.tags.all { "and" } else { "or" };
        let join_w = text_width(join, k.ty.small);
        let chip_max = (avail - 20.0).max(72.0);
        let mut x = text_width("Tagged", k.ty.small);
        let mut lines = 1usize;
        let push = |x: &mut f32, lines: &mut usize, w: f32| {
            if *x > 0.0 && *x + 4.0 + w > avail {
                *lines += 1;
                *x = w;
            } else if *x > 0.0 {
                *x += 4.0 + w;
            } else {
                *x = w;
            }
        };
        for (i, t) in s.expenses.tags.tags.iter().enumerate() {
            if i > 0 { push(&mut x, &mut lines, join_w); }
            let cw = (text_width(t, k.ty.small_medium) + 16.0).min(chip_max);
            push(&mut x, &mut lines, cw);
        }
        let line_h = chip::CHIP_HEIGHT.max(k.ty.small.line_height);
        h += 8.0 + lines as f32 * line_h + lines.saturating_sub(1) as f32 * 4.0;
    }
    (h + 8.0).ceil()
}

/// Left column of the Flow diagram: title, total figure, period caption, and active tags.
pub(super) fn source_column(
    s: &App, k: &Kit, flow: &FlowData, caption: &str,
    width: f32, height: f32, total_size: f32,
) -> El {
    let sym = s.money_fmt();
    let title = source_title(!flow.refunds.is_empty(), s.expenses.scope);
    let exact = flow.positive_total.format(sym);
    let compact = flow.positive_total.format_compact(sym);
    let amount = headline_label(k, Some(flow.positive_total), &exact, &compact, (width - 12.0).max(80.0), total_size);
    let mut box_el = col().key("expenses/flow/total").w(width).h(height).pr(12.0).justify_center().gap(4.0)
        .child(text(title).font(theme::CARD_LABEL).color(k.c.text_muted).wrap())
        .child(amount)
        .child(text(caption.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap());
    if s.expenses.tags.is_active() {
        box_el = box_el.child(tag_line(s, k, width - 12.0));
    }
    box_el
}

fn tag_line(s: &App, k: &Kit, max_w: f32) -> El {
    let join = if s.expenses.tags.all { "and" } else { "or" };
    let mut line = row().key("expenses/flow/tags").w_full().mt(4.0).gap(4.0).items_center().flex_wrap()
        .child(text("Tagged").font(k.ty.small).color(k.c.text_muted));
    for (i, t) in s.expenses.tags.tags.iter().enumerate() {
        if i > 0 {
            line = line.child(text(join).font(k.ty.small).color(k.c.text_muted));
        }
        line = line.child(
            chip::Chip::<App>::new(t.clone()).max_width((max_w - 20.0).max(72.0)).build(k)
                .key(format!("expenses/flow/tag-{}", crate::model::tags::tag_key(t))),
        );
    }
    line
}

pub(super) fn refund_key(kind: FlowKind) -> String {
    match kind {
        FlowKind::Category(id) => format!("expenses/flow/refund-{id}"),
        FlowKind::Utilities => "expenses/flow/refund-utilities".to_owned(),
        FlowKind::More => "expenses/flow/refund-more".to_owned(),
    }
}

pub(super) fn overflow_key(kind: FlowKind) -> String {
    match kind {
        FlowKind::Category(id) => format!("expenses/flow/overflow-cat-{id}"),
        FlowKind::Utilities => "expenses/flow/overflow-utilities".to_owned(),
        FlowKind::More => "expenses/flow/overflow-more".to_owned(),
    }
}

fn refund_spoken(item: &RefundItem, sym: crate::model::MoneyFmt<'_>) -> String {
    let action = match item.kind {
        FlowKind::Utilities => "Show utility categories",
        _ => "Show bills",
    };
    if sym.is_hidden() {
        return format!("{}, {}, {}, {action}", item.label, item.amount.format(sym), plural(item.bills, "bill"));
    }
    format!("{} refund, {}, Net refund, {}, {action}", item.label, item.amount.format(sym), plural(item.bills, "bill"))
}

pub(super) fn refund_section(
    s: &App, k: &Kit, flow: &FlowData, nav_keys: Rc<Vec<String>>, nav_offset: usize, tiny: bool,
) -> El {
    let sym = s.money_fmt();
    let single = flow.refunds.len() == 1 && !tiny;
    let total_el = row().key("expenses/flow/net-total").gap(12.0).items_center()
        .child(text("Total spent").font(k.ty.ui_medium).color(k.c.text_muted).single_line())
        .child(MoneyText::new(flow.net_total, sym).compact_if_huge().style(if tiny { theme::CARD_LABEL } else { theme::SECTION_TITLE }).build(k));

    let refund_row = |i: usize, r: &RefundItem| {
        let kind = r.kind;
        let nav_idx = nav_offset + i;
        let keys = nav_keys.clone();
        let selected = matches!(kind, FlowKind::Category(id) if s.expenses.category == Some(id));
        let mut item = row().key(refund_key(kind)).h(if tiny { 30.0 } else { 36.0 }).px(8.0).gap(8.0)
            .items_center().radius(8.0).role("button").focusable(true).press_on_return()
            .cursor(Cursor::Pointer).hover_fill(theme::selected(k)).label(refund_spoken(r, sym));
        if selected {
            item = item.fill(theme::selected(k).alpha(0.65)).border(1.0, k.c.border_focus.alpha(0.45));
        }
        item.child(text(format!("{} refund", r.label)).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().grow(1.0).w(0.0).min_w(0.0))
            .child(MoneyText::new(r.amount, sym).compact_if_huge().style(if tiny { k.ty.ui_medium } else { theme::CARD_LABEL }).build(k))
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden())
            .on_focus_change(|s: &mut App, is_focused: bool, tx: &mut Tx| {
                if is_focused && tx.focus_visible() && s.expenses.flow.hover.is_some() {
                    s.expenses.flow.clear_hover();
                } else {
                    tx.live_only();
                }
            })
            .on_press(move |s: &mut App, tx: &mut Tx| s.activate_flow_item(kind, RowSource::Refund, tx))
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| row_key_nav(s, ev, tx, kind, RowSource::Refund, nav_idx, &keys))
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
        list.child(row().w_full().pt(4.0).px(8.0).gap(8.0).items_center()
            .child(text("Total spent").font(if tiny { k.ty.ui_medium } else { theme::CARD_LABEL }).color(k.c.text_base).grow(1.0))
            .child(MoneyText::new(flow.net_total, sym).compact_if_huge().style(if tiny { theme::CARD_LABEL } else { theme::SECTION_TITLE }).build(k))
            .child(el().w(12.0).a11y_hidden()))
    }
}

/// Flow view when there are bills in the period, yet no category has spending left after refunds.
pub(super) fn no_positive_view(s: &App, k: &Kit, flow: &FlowData, caption: &str, region_label: &str, page_w: f32, tiny: bool) -> El {
    let sym = s.money_fmt();
    let total_color = if sym.is_hidden() || !flow.net_total.is_negative() { k.c.text_base } else { loss(k) };
    let note = if sym.is_hidden() {
        "No streams to draw.".to_owned()
    } else if flow.refunds.is_empty() {
        format!("Bills and refunds balance to {}, so no category has spending left after refunds.", Money::ZERO.format(sym))
    } else {
        "No category has spending left after refunds, so there are no streams to draw.".to_owned()
    };
    let exact = flow.net_total.format(sym);
    let compact = flow.net_total.format_compact(sym);
    let amount = headline_label(k, Some(flow.net_total), &exact, &compact, (page_w - 32.0).max(120.0), 28.0)
        .color(total_color);
    let mut card = col().key("expenses/flow/empty-positive").w_full().py(16.0).px(16.0).radius(8.0).fill(theme::tint(k)).gap(4.0)
        .child(text(if sym.is_hidden() || flow.refunds.is_empty() { "Total spent" } else { "Net refund" }).font(k.ty.small_medium).color(k.c.text_muted))
        .child(amount)
        .child(text(format!("{caption} \u{b7} {note}")).font(k.ty.small).color(k.c.text_muted).wrap());
    if s.expenses.tags.is_active() {
        card = card.child(tag_line(s, k, (page_w - 32.0).max(120.0)));
    }
    let mut box_el = col().key("expenses/flow").role("region").label(region_label.to_owned()).w_full().gap(12.0)
        .child(header(s, k))
        .child(card);
    if !flow.refunds.is_empty() {
        let nav_keys = Rc::new(flow.refunds.iter().map(|r| refund_key(r.kind)).collect());
        box_el = box_el.child(refund_section(s, k, flow, nav_keys, 0, tiny));
    }
    box_el
}

/// The "More categories" view opened from the overflow row.
pub(super) fn overflow_view(s: &App, k: &Kit, flow: &FlowData, tiny: bool, roomy: bool) -> El {
    let sym = s.money_fmt();
    let more_total: Money = flow.overflow.iter().map(|i| i.amount).sum();
    let has_refunds = !flow.refunds.is_empty();
    let back = buttons::back(k, "By category", switching(|s: &mut App, tx: &mut Tx| s.close_flow_overflow(tx)))
        .key("expenses/flow/back").ml(buttons::BACK_EDGE);
    let top = row().w_full().items_center().justify_between().child(back).child(mode_switch(s, k));
    let heading = row().key("expenses/flow/overflow-head").w_full().items_center().justify_between().pb(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("More categories").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(MoneyText::new(more_total, sym).compact_if_huge().style(theme::SECTION_TITLE).build(k));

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
        let mut r = row().key(overflow_key(kind)).w_full().h(if roomy { 40.0 } else { 36.0 }).px(8.0).gap(8.0)
            .items_center()
            .role("button").focusable(true).press_on_return().cursor(Cursor::Pointer)
            .hover_fill(theme::selected(k)).label(item_spoken(item, sym, has_refunds));
        if selected {
            r = r.fill(theme::selected(k).alpha(0.65));
        }
        if !tiny {
            r = r.child(
                row().size(24.0, 24.0).center().radius(12.0).fill(color.alpha(if k.dark { 0.15 } else { 0.10 })).a11y_hidden()
                    .child(icon(badges::category_icon(&item.match_name), 16.0).color(color).a11y_hidden()),
            );
        }
        r = r
            .child(text(item.label.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(item.label.clone()).grow(1.0).w(0.0).min_w(0.0))
            .child(MoneyText::new(item.amount, sym).compact_if_huge().style(amount_font).column(k, amount_w))
            .child(text(sym.mask_text(item.share_words())).font(share_font).color(k.c.text_muted).align(Align::End).w(share_w).single_line())
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden())
            .on_press(move |s: &mut App, tx: &mut Tx| s.activate_flow_item(kind, RowSource::Overflow, tx))
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| row_key_nav(s, ev, tx, kind, RowSource::Overflow, i, &keys));
        rows = rows.child(theme::row_rule(k, r, i + 1 == flow.overflow.len()));
    }

    col().key("expenses/flow").role("region").label(format!("More categories, {}", more_total.format(sym))).w_full().gap(8.0)
        .child(top).child(heading).child(rows)
}
