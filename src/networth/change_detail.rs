//! Expanded account and linked-bill detail rows inside Net worth › Saved vs grew › Breakdown.

use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::change::plural;
use super::change_rows::part_slug;
use crate::app::App;
use crate::model::saved_change::{ChangeBreakdown, ChangePartKind, Contributor, GapReason};
use crate::model::Money;
use crate::ui::{MoneyText, badges, icons, owed_words};

const PAD: f32 = 12.0;

fn debt_balance_words(c: &Contributor, sym: crate::model::MoneyFmt<'_>, noun: &str) -> String {
    if sym.is_hidden() {
        return format!("{noun} {}", crate::model::MASK);
    }
    if let (Some(e), Some(l)) = (c.earlier, c.later)
        && (e.is_negative() || l.is_negative())
    {
        return format!("{} \u{2192} {}", owed_words(e, sym), owed_words(l, sym));
    }
    if c.change.is_positive() {
        format!("{noun} fell {}", c.change.format(sym))
    } else if c.change.is_negative() {
        format!("{noun} rose {}", c.change.abs().format(sym))
    } else {
        format!("{noun} unchanged")
    }
}

fn contributor_detail(b: &ChangeBreakdown, kind: ChangePartKind, c: &Contributor, sym: crate::model::MoneyFmt<'_>) -> String {
    match kind {
        ChangePartKind::Deposits => {
            if !sym.is_hidden() && c.recorded_zero {
                format!("Recorded as {}", Money::ZERO.format(sym))
            } else if !sym.is_hidden() && c.amount.is_zero() {
                match (c.earlier, c.later) {
                    (Some(e), Some(l)) => {
                        format!("Net {} \u{b7} {} \u{2192} {}", Money::ZERO.format(sym), e.format(sym), l.format(sym))
                    }
                    _ => format!("Net {}", Money::ZERO.format(sym)),
                }
            } else {
                match (c.earlier, c.later) {
                    (Some(e), Some(l)) => format!("{} \u{2192} {}", e.format(sym), l.format(sym)),
                    _ => c.category.label().to_owned(),
                }
            }
        }
        ChangePartKind::DebtPayments => {
            let bal = debt_balance_words(c, sym, "Balance");
            let src = if !c.linked_bills.is_empty() {
                let n = c.linked_bills.len();
                let mut parts = vec![format!("{n} linked {}", plural(n, "bill", "bills"))];
                if c.adjustments.is_some() {
                    parts.push("adjustment".to_owned());
                }
                if c.entered.is_some() {
                    parts.push("entered amounts".to_owned());
                }
                parts.join(" + ")
            } else if !sym.is_hidden() && c.recorded_zero {
                format!("Recorded as {}", Money::ZERO.format(sym))
            } else if !sym.is_hidden() && c.amount.is_zero() {
                format!("Net {} entered in Money in and out", Money::ZERO.format(sym))
            } else {
                "Entered in Money in and out".to_owned()
            };
            format!("{bal} \u{b7} {src}")
        }
        ChangePartKind::Growth => {
            let paid = c.paid.unwrap_or_default();
            if c.liability {
                let bal = debt_balance_words(c, sym, "Debt");
                format!("{bal} \u{b7} Paid {}", paid.format_signed(sym))
            } else {
                format!("Change {} \u{b7} Paid in {}", c.change.format_signed(sym), paid.format_signed(sym))
            }
        }
        ChangePartKind::Unexplained => match c.gap {
            Some(GapReason::NoPaidIn { missing_pairs }) if b.adjacent && missing_pairs == 1 => {
                format!("No amount entered (unknown, not {})", Money::ZERO.format_whole(sym))
            }
            Some(GapReason::NoPaidIn { missing_pairs }) => {
                format!(
                    "Missing {} in {missing_pairs} of {} intervals (unknown, not {})",
                    plural(missing_pairs, "entry", "entries"),
                    b.pair_count,
                    Money::ZERO.format_whole(sym),
                )
            }
            Some(GapReason::MissingEarlierBalance) => {
                format!("Not recorded on {}", b.from_date.short())
            }
            Some(GapReason::MissingLaterBalance) => {
                format!("Not recorded on {}", b.to_date.short())
            }
            Some(GapReason::MissingBetweenBalance) => {
                "Missing a balance in an intervening snapshot".to_owned()
            }
            None => "Missing input".to_owned(),
        },
    }
}

pub(super) fn contributor_block(
    s: &App,
    k: &Kit,
    b: &ChangeBreakdown,
    kind: ChangePartKind,
    c: &Contributor,
    narrow: bool,
    amt_w: f32,
) -> El {
    let sym = s.money_fmt();
    let acc_id = c.account;
    let detail = contributor_detail(b, kind, c, sym);

    let mut name = row()
        .gap(8.0)
        .items_center()
        .min_w(0.0)
        .child(badges::account(k, c.category, &c.name).glyph(16.0))
        .child(
            text(c.name.clone())
                .font(k.ty.ui_medium)
                .color(if c.archived { k.c.text_muted } else { k.c.text_base })
                .single_line()
                .truncate()
                .shrink()
                .min_w(0.0)
                .help_when_truncated(c.name.clone()),
        );
    if c.archived {
        name = name.child(text("Archived").font(k.ty.small).color(k.c.text_muted).single_line());
    }

    let amt = if kind == ChangePartKind::Unexplained {
        MoneyText::new(c.amount, sym)
            .change()
            .compact_if_huge()
            .style(k.ty.ui)
            .column(k, amt_w)
            .color(if sym.is_hidden() || c.amount.is_zero() { k.c.text_muted } else { k.c.text_base })
            .help(c.amount.format_signed(sym))
    } else {
        MoneyText::new(c.amount, sym)
            .change()
            .compact_if_huge()
            .style(k.ty.ui)
            .column(k, amt_w)
            .help(c.amount.format_signed(sym))
    };

    let mut acct_row = row()
        .key(format!("networth/change/{}-acct-{acc_id}", part_slug(kind)))
        .w_full()
        .px(PAD)
        .py(8.0)
        .min_h(36.0)
        .gap(12.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{}, {}, {detail}", c.name, c.amount.format_signed(sym)))
        .help(format!("Open {}", c.name))
        .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.open_account(acc_id)));

    if narrow {
        acct_row = acct_row
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .pl(24.0)
                    .gap(4.0)
                    .child(name)
                    .child(text(detail).font(k.ty.small).color(k.c.text_muted).wrap()),
            )
            .child(amt);
    } else {
        acct_row = acct_row
            .child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .child(name.pl(24.0).grow(1.0).w(0.0)),
            )
            .child(
                text(detail)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .grow(1.45)
                    .w(0.0)
                    .min_w(0.0)
                    .wrap(),
            )
            .child(amt);
    }

    let acct_row = k.focus_ring(crate::ui::describe_row(acct_row), 2.0, 1.0);
    if kind != ChangePartKind::DebtPayments || c.linked_bills.is_empty() {
        return acct_row;
    }

    let mut out = col().w_full().child(acct_row);
    for bill in &c.linked_bills {
        let bill_id = bill.bill;
        let line_text = format!("{} \u{b7} {}", bill.date.short(), bill.payee);
        let bill_amt = MoneyText::new(bill.amount, sym)
            .compact_if_huge()
            .style(k.ty.small)
            .muted()
            .column(k, amt_w)
            .help(bill.amount.format(sym));
        let mut title = row()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .pl(48.0)
            .gap(4.0)
            .items_center()
            .child(
                text(line_text.clone())
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .shrink()
                    .min_w(0.0)
                    .help_when_truncated(line_text),
            );
        if !s.read_only() {
            title = title.child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());
        }
        let mut sub = row()
            .key(format!("networth/change/bill-{bill_id}"))
            .w_full()
            .px(PAD)
            .h(28.0)
            .gap(12.0)
            .items_center()
            .child(title)
            .child(bill_amt);
        if !s.read_only() {
            sub = sub
                .hover_fill(k.c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!(
                    "Edit linked bill {} on {}, {}",
                    bill.payee,
                    bill.date.short(),
                    bill.amount.format(sym),
                ))
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_bill_focused(bill_id, tx));
            sub = k.focus_ring(crate::ui::describe_row(sub), 2.0, 1.0);
        }
        out = out.child(sub);
    }
    if let Some(adj) = c.adjustments {
        out = out.child(debt_sub_note(k, sym, "Adjustment in Money in and out", adj, amt_w));
    }
    if let Some(ent) = c.entered {
        out = out.child(debt_sub_note(
            k,
            sym,
            "Entered in Money in and out (intervals without linked bills)",
            ent,
            amt_w,
        ));
    }
    out
}

fn debt_sub_note(k: &Kit, sym: crate::model::MoneyFmt<'_>, label: &str, amount: Money, amt_w: f32) -> El {
    row()
        .w_full()
        .px(PAD)
        .h(28.0)
        .gap(12.0)
        .items_center()
        .child(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .truncate()
                .pl(48.0)
                .grow(1.0)
                .w(0.0)
                .min_w(0.0),
        )
        .child(
            MoneyText::new(amount, sym)
                .change()
                .compact_if_huge()
                .style(k.ty.small)
                .column(k, amt_w)
                .help(amount.format_signed(sym)),
        )
}
