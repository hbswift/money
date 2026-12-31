//! Expanded account and linked-bill detail rows inside Net worth › Saved vs grew › Breakdown.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::change::plural;
use super::change_rows::part_slug;
use crate::app::App;
use crate::model::saved_change::{ChangeBreakdown, ChangePartKind, Contributor, GapReason};
use crate::model::Money;
use crate::ui::{MoneyText, badges, icons};

const PAD: f32 = 12.0;

fn contributor_detail(b: &ChangeBreakdown, kind: ChangePartKind, c: &Contributor, sym: &str) -> String {
    match kind {
        ChangePartKind::Deposits => {
            if c.recorded_zero {
                format!("Recorded as {}", Money::ZERO.format(sym))
            } else {
                match (c.earlier, c.later) {
                    (Some(e), Some(l)) => format!("{} \u{2192} {}", e.format(sym), l.format(sym)),
                    _ => c.category.label().to_owned(),
                }
            }
        }
        ChangePartKind::DebtPayments => {
            let bal = if c.change.is_positive() {
                format!("Balance fell {}", c.change.format(sym))
            } else if c.change.is_negative() {
                format!("Balance rose {}", c.change.abs().format(sym))
            } else {
                "Balance unchanged".to_owned()
            };
            let src = if !c.linked_bills.is_empty() {
                let n = c.linked_bills.len();
                if c.adjustments.is_some() {
                    format!("{n} linked {} + adjustment", plural(n, "bill", "bills"))
                } else {
                    format!("{n} linked {}", plural(n, "bill", "bills"))
                }
            } else if c.recorded_zero {
                format!("Recorded as {}", Money::ZERO.format(sym))
            } else {
                "Entered in Money in and out".to_owned()
            };
            format!("{bal} \u{b7} {src}")
        }
        ChangePartKind::Growth => {
            let paid = c.paid.unwrap_or_default();
            if c.liability {
                let bal = if c.change.is_positive() {
                    format!("Debt fell {}", c.change.format(sym))
                } else if c.change.is_negative() {
                    format!("Debt rose {}", c.change.abs().format(sym))
                } else {
                    "Debt unchanged".to_owned()
                };
                format!("{bal} \u{b7} Paid {}", paid.format_signed(sym))
            } else {
                format!("Change {} \u{b7} Paid in {}", c.change.format_signed(sym), paid.format_signed(sym))
            }
        }
        ChangePartKind::Unexplained => match c.gap {
            Some(GapReason::NoPaidIn { missing_pairs: 1 }) => {
                format!("No amount entered (unknown, not {})", Money::ZERO.format_whole(sym))
            }
            Some(GapReason::NoPaidIn { missing_pairs }) => {
                format!(
                    "Missing entries in {missing_pairs} intervals (unknown, not {})",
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
    let sym = s.symbol();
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
            .color(if c.amount.is_zero() { k.c.text_muted } else { k.c.text_base })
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
        .pl(32.0)
        .pr(PAD)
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
                    .gap(4.0)
                    .child(name)
                    .child(text(detail).font(k.ty.small).color(k.c.text_muted).wrap()),
            )
            .child(amt);
    } else {
        acct_row = acct_row
            .child(name.grow(1.0).w(0.0))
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
        let mut sub = row()
            .key(format!("networth/change/bill-{bill_id}"))
            .w_full()
            .pl(48.0)
            .pr(PAD)
            .h(28.0)
            .gap(8.0)
            .items_center()
            .child(
                text(line_text.clone())
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .help_when_truncated(line_text),
            )
            .child(bill_amt);
        if !s.read_only() {
            sub = sub
                .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden())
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
                .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_bill(bill_id));
            sub = k.focus_ring(crate::ui::describe_row(sub), 2.0, 1.0);
        }
        out = out.child(sub);
    }
    if let Some(adj) = c.adjustments {
        out = out.child(debt_sub_note(k, sym, "Adjustment in Money in and out", adj, amt_w, s.read_only()));
    }
    if let Some(ent) = c.entered {
        out = out.child(debt_sub_note(
            k,
            sym,
            "Entered in Money in and out (intervals without linked bills)",
            ent,
            amt_w,
            s.read_only(),
        ));
    }
    out
}

fn debt_sub_note(k: &Kit, sym: &str, label: &str, amount: Money, amt_w: f32, read_only: bool) -> El {
    let mut r = row()
        .w_full()
        .pl(48.0)
        .pr(PAD)
        .h(28.0)
        .gap(8.0)
        .items_center()
        .child(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .truncate()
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
        );
    if !read_only {
        r = r.child(el().w(12.0));
    }
    r
}
