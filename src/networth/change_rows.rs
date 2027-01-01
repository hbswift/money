//! The "What changed" table for Net worth › Saved vs grew › Breakdown: expandable rows for
//! Net deposits & withdrawals, Debt payments, Growth & costs, and Missing inputs, delegating
//! expanded account and linked-bill rows to `change_detail.rs`.

use rune::{Align, Cursor, El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::change::{missing_balance_phrase, plural};
use super::change_detail::contributor_block;
use crate::app::App;
use crate::model::saved_change::{ChangeBreakdown, ChangePart, ChangePartKind};
use crate::model::Money;
use crate::ui::theme::{self, tabular};
use crate::ui::{MoneyText, buttons, icons};

const PAD: f32 = 12.0;

pub(super) fn part_slug(kind: ChangePartKind) -> &'static str {
    match kind {
        ChangePartKind::Deposits => "deposits",
        ChangePartKind::DebtPayments => "debt-payments",
        ChangePartKind::Growth => "growth",
        ChangePartKind::Unexplained => "missing",
    }
}

fn part_title(kind: ChangePartKind) -> &'static str {
    match kind {
        ChangePartKind::Deposits => "Net deposits & withdrawals",
        ChangePartKind::DebtPayments => "Debt payments",
        ChangePartKind::Growth => "Growth & costs",
        ChangePartKind::Unexplained => "Missing inputs",
    }
}

fn signed_compact(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let body = m.format_compact(sym);
    if m.is_positive() && body != format!("{}0", sym.currency_symbol()) {
        format!("+\u{2060}{body}")
    } else if let Some(rest) = body.strip_prefix('\u{2212}') {
        format!("\u{2212}\u{2060}{rest}")
    } else {
        body
    }
}

fn capitalize_first(s: &mut String) {
    if let Some(ch) = s.chars().next() {
        let upper: String = ch.to_uppercase().collect();
        s.replace_range(..ch.len_utf8(), &upper);
    }
}

fn part_summary(b: &ChangeBreakdown, part: &ChangePart, sym: crate::model::MoneyFmt<'_>) -> String {
    let n = part.items.len();
    match part.kind {
        ChangePartKind::Deposits => {
            let zeros = if sym.is_hidden() { 0 } else { part.items.iter().filter(|c| c.recorded_zero).count() };
            if zeros > 0 {
                format!(
                    "{n} {} ({zeros} recorded as {})",
                    plural(n, "asset", "assets"),
                    Money::ZERO.format_whole(sym),
                )
            } else {
                format!("Deposits less withdrawals across {n} {}", plural(n, "asset", "assets"))
            }
        }
        ChangePartKind::DebtPayments => {
            let entered = part.items.iter().filter(|c| c.entered.is_some()).count();
            match (b.linked_bill_count, entered) {
                (0, _) => format!("Entered amounts across {n} {}", plural(n, "debt", "debts")),
                (bills, 0) => format!(
                    "{bills} linked {} across {n} {}",
                    plural(bills, "bill", "bills"),
                    plural(n, "debt", "debts"),
                ),
                (bills, _) => format!(
                    "{bills} linked {} and entered amounts across {n} {}",
                    plural(bills, "bill", "bills"),
                    plural(n, "debt", "debts"),
                ),
            }
        }
        ChangePartKind::Growth => {
            if sym.is_hidden() {
                return format!("Market changes, interest and costs across {n} {}", plural(n, "account", "accounts"));
            }
            let mut bits = Vec::new();
            if !b.investment_growth.is_zero() {
                bits.push(format!("investments {}", signed_compact(b.investment_growth, sym)));
            }
            if !b.other_asset_growth.is_zero() {
                bits.push(format!("other assets {}", signed_compact(b.other_asset_growth, sym)));
            }
            if !b.debt_growth.is_zero() {
                let label = if sym.is_hidden() || !b.debt_growth.is_negative() { "debts" } else { "debt costs" };
                bits.push(format!("{label} {}", signed_compact(b.debt_growth, sym)));
            }
            if let Some(first) = bits.first_mut() {
                capitalize_first(first);
                bits.join(" \u{b7} ")
            } else {
                format!("Market changes, interest and costs across {n} {}", plural(n, "account", "accounts"))
            }
        }
        ChangePartKind::Unexplained => {
            let bal = missing_balance_phrase(b);
            match (b.missing_entry_count, b.missing_balance_count) {
                (e, 0) if b.adjacent => {
                    format!("{e} {} with no Money in and out entry", plural(e, "account", "accounts"))
                }
                (e, 0) => {
                    format!("{e} {} missing a Money in and out entry", plural(e, "account", "accounts"))
                }
                (0, mb) => format!("{mb} {} {bal}", plural(mb, "account", "accounts")),
                (e, mb) => format!(
                    "{e} {} {} \u{b7} {mb} {bal}",
                    plural(e, "account", "accounts"),
                    if b.adjacent { "without entries" } else { "missing entries" },
                ),
            }
        }
    }
}

/// Renders the "What changed" section (heading, table of expandable parts, and total).
pub fn what_changed(s: &App, k: &Kit, b: &ChangeBreakdown, width: f32, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
    let narrow = width < 660.0;
    let amt_w = (if width >= 760.0 { 142.0 } else if narrow { 114.0 } else { 128.0 }) + layout.size(0.0, 17.0);
    // When the missing-inputs warning banner already offers Edit/Enter amounts directly above,
    // omit the duplicate heading button so there is one clear action.
    let banner_has_edit = b.unexplained_count > 0 && b.missing_entry_count > 0;
    let can_edit_amounts = !s.read_only() && !banner_has_edit && b.explained_count > 0;
    let edit_btn = can_edit_amounts.then(|| {
        buttons::section_action("Edit amounts")
            .on_press(|s: &mut App, _: &mut Tx| s.open_saved_amounts())
            .build(k)
            .key("networth/change/edit-amounts")
    });

    let heading = row()
        .w_full()
        .min_h(28.0)
        .gap(12.0)
        .items_center()
        .child(
            text("What changed")
                .font(theme::SECTION_TITLE)
                .color(k.c.text_base)
                .role("heading")
                .grow(1.0),
        )
        .children(edit_btn);

    let mut table = col()
        .key("networth/change/table")
        .w_full()
        .role("table")
        .label("What changed");

    let head = |w: &str| text(w.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line();
    let mut header = row()
        .w_full()
        .px(PAD)
        .h(32.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(head("Source").grow(1.0).w(0.0).min_w(0.0));
    if !narrow {
        header = header.child(head("How it changed").grow(1.45).w(0.0).min_w(0.0));
    }
    header = header.child(head("Effect on net worth").w(amt_w).align(Align::End));
    table = table.child(header);

    for part in [&b.deposits, &b.debt_payments, &b.growth].into_iter().flatten() {
        table = table.child(part_block(s, k, b, part, narrow, amt_w));
    }
    if b.explained_count > 0 && b.unexplained_count > 0 {
        table = table.child(subtotal_row(k, sym, b, narrow, amt_w));
    }
    if let Some(miss) = &b.unexplained {
        table = table.child(part_block(s, k, b, miss, narrow, amt_w));
    }
    table = table.child(total_row(k, sym, b, narrow, amt_w));

    col().key("networth/change/what-changed").w_full().gap(8.0).child(heading).child(table)
}

fn part_block(s: &App, k: &Kit, b: &ChangeBreakdown, part: &ChangePart, narrow: bool, amt_w: f32) -> El {
    let sym = s.money_fmt();
    let kind = part.kind;
    let open = s.networth.change_open.contains(&kind);
    let title = part_title(kind);
    let summary = part_summary(b, part, sym);
    let is_missing = kind == ChangePartKind::Unexplained;

    let chevron = icon(
        if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT },
        12.0,
    )
    .color(k.c.icon_muted)
    .a11y_hidden();

    let mut lead = row().gap(8.0).items_center().min_w(0.0).child(chevron);
    if is_missing {
        lead = lead.child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden());
    }
    lead = lead.child(
        text(title)
            .font(k.ty.ui_medium)
            .color(k.c.text_base)
            .single_line()
            .truncate()
            .shrink()
            .min_w(0.0),
    );

    let amt = if is_missing {
        let style = tabular(k.ty.ui_medium);
        MoneyText::new(part.total, sym)
            .change()
            .compact_if_huge()
            .style(style)
            .column(k, amt_w)
            .color(if sym.is_hidden() || part.total.is_zero() { k.c.text_muted } else { k.c.warning.fg })
            .help(part.total.format_signed(sym))
    } else {
        MoneyText::new(part.total, sym)
            .change()
            .compact_if_huge()
            .style(k.ty.ui_medium)
            .column(k, amt_w)
            .help(part.total.format_signed(sym))
    };

    let mut row_el = row()
        .key(format!("networth/change/part-{}", part_slug(kind)))
        .w_full()
        .px(PAD)
        .py(8.0)
        .min_h(40.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .label(format!("{title}, {}, {summary}", part.total.format_signed(sym)))
        .help(if open { "Hide contributing accounts" } else { "Show contributing accounts" })
        .on_press(move |s: &mut App, _: &mut Tx| s.toggle_change_part(kind));

    if narrow {
        let stacked = col()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(4.0)
            .child(lead)
            .child(text(summary).font(k.ty.small).color(k.c.text_muted).wrap().pl(24.0));
        row_el = row_el.child(stacked).child(amt);
    } else {
        row_el = row_el
            .child(lead.grow(1.0).w(0.0))
            .child(
                text(summary)
                    .font(k.ty.ui)
                    .color(k.c.text_muted)
                    .grow(1.45)
                    .w(0.0)
                    .min_w(0.0)
                    .wrap(),
            )
            .child(amt);
    }

    let trigger = k.focus_ring(crate::ui::describe_row(row_el), 2.0, 1.0);
    let details = open.then(|| {
        let mut details = col()
            .key(format!("networth/change/details-{}", part_slug(kind)))
            .w_full()
            .fill(theme::tint(k))
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
        for item in &part.items {
            details = details.child(contributor_block(s, k, b, kind, item, narrow, amt_w));
        }
        if is_missing && b.missing_entry_count > 0 {
            details = details.child(
                row()
                    .w_full()
                    .px(PAD)
                    .py(8.0)
                    .pl(32.0)
                    .gap(12.0)
                    .items_center()
                    .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
                    .child(
                        text(format!(
                            "Unknown entries stay distinct from a recorded {} until you enter them.",
                            Money::ZERO.format_whole(sym),
                        ))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap()
                        .grow(1.0)
                        .w(0.0)
                        .min_w(0.0),
                    ),
            );
        }
        details
    });
    col()
        .key(format!("networth/change/group-{}", part_slug(kind)))
        .w_full()
        .child(trigger)
        .children(details)
}

fn subtotal_row(k: &Kit, sym: crate::model::MoneyFmt<'_>, b: &ChangeBreakdown, narrow: bool, amt_w: f32) -> El {
    let note = format!(
        "{} {} (paid {} \u{b7} growth {})",
        b.explained_count,
        plural(b.explained_count, "account", "accounts"),
        signed_compact(b.net_paid, sym),
        signed_compact(b.growth_total, sym),
    );
    let mut r = row()
        .key("networth/change/explained-subtotal")
        .w_full()
        .px(PAD)
        .py(8.0)
        .min_h(36.0)
        .gap(12.0)
        .items_center()
        .fill(theme::tint(k))
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(
            text("Explained changes")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .single_line(),
        );
    if !narrow {
        r = r.child(
            text(note)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .grow(1.45)
                .w(0.0)
                .min_w(0.0)
                .wrap(),
        );
    }
    r.child(
        MoneyText::new(b.explained_total, sym)
            .change()
            .compact_if_huge()
            .style(k.ty.ui_medium)
            .column(k, amt_w)
            .help(b.explained_total.format_signed(sym)),
    )
}

fn total_row(k: &Kit, sym: crate::model::MoneyFmt<'_>, b: &ChangeBreakdown, narrow: bool, amt_w: f32) -> El {
    let note = format!(
        "{} {} \u{b7} {} to {}",
        b.total_accounts,
        plural(b.total_accounts, "account", "accounts"),
        b.from_date.short(),
        b.to_date.short(),
    );
    let mut r = row()
        .key("networth/change/total")
        .w_full()
        .px(PAD)
        .py(8.0)
        .min_h(40.0)
        .mt(4.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(theme::group(k))
        .label(format!("Total change, {}, {note}", b.change.format_signed(sym)))
        .child(
            text("Total")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .single_line(),
        );
    if !narrow {
        r = r.child(
            text(note)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .grow(1.45)
                .w(0.0)
                .min_w(0.0)
                .wrap(),
        );
    }
    r.child(
        MoneyText::new(b.change, sym)
            .change()
            .compact_if_huge()
            .style(k.ty.ui_medium)
            .column(k, amt_w)
            .help(b.change.format_signed(sym)),
    )
}
