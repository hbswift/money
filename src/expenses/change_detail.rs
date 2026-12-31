//! Right column of Expenses › What changed?: the selected category's card with prior and
//! current totals, ranked payees, and the individual bills behind the selected payee's change.

use std::rc::Rc;

use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::change_chart::{list_key_nav, value_el, value_words};
use crate::app::App;
use crate::model::book::plural;
use crate::model::spending_change::{
    CategoryChange, ChangeBill, ChangeGroup, ChangeUnit, PayeeChange, SpendingChanges,
};
use crate::model::Date;
use crate::ui::layout::widest_figure;
use crate::ui::{MoneyText, badges, describe_row, theme};

pub(super) fn payee_row_key(key: &str) -> String {
    format!("expenses/change/payee-{}", if key.is_empty() { "_none" } else { key })
}

fn bill_date_words(date: Date, multi_year: bool) -> String {
    if multi_year {
        date.short()
    } else {
        format!("{} {}", date.month_short(), date.day())
    }
}

/// Renders the selected category detail card (payees, totals, and individual bills).
pub(super) fn detail_card(
    s: &App,
    k: &Kit,
    report: &SpendingChanges,
    cat: &CategoryChange,
    width: f32,
    layout: crate::ui::Layout,
) -> El {
    let unit = s.expenses.what_changed.unit;
    let sym = s.symbol();
    let ordered_payees = cat.payee_order(unit);
    let selected_payee = s
        .expenses
        .what_changed
        .selected_payee
        .as_deref()
        .and_then(|pk| cat.payee(pk))
        .or_else(|| ordered_payees.first().map(|&i| &cat.payees[i]));

    let cat_icon = icon(badges::category_icon(&cat.match_name), 16.0)
        .color(k.c.text_accent)
        .a11y_hidden();

    let header = row()
        .key("expenses/change/detail-head")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(8.0)
                .items_center()
                .child(cat_icon)
                .child(
                    text(cat.label.clone())
                        .font(theme::SECTION_TITLE)
                        .color(k.c.text_base)
                        .role("heading")
                        .single_line()
                        .truncate()
                        .help_when_truncated(cat.label.clone())
                        .shrink()
                        .min_w(0.0),
                ),
        )
        .child(value_el(k, cat.diff, cat.percent, unit, sym, theme::SECTION_TITLE, None));

    let totals_line = match unit {
        ChangeUnit::Amount => format!("{}  \u{2192}  {}", cat.prior.format(sym), cat.current.format(sym)),
        ChangeUnit::Percent => format!(
            "{}  \u{2192}  {}  ({})",
            cat.prior.format(sym),
            cat.current.format(sym),
            cat.diff.format_signed(sym),
        ),
    };
    let totals = text(totals_line)
        .key("expenses/change/detail-totals")
        .font(theme::tabular(k.ty.ui))
        .color(k.c.text_muted)
        .wrap();

    let val_w = widest_figure(
        ordered_payees.iter().map(|&i| {
            let p = &cat.payees[i];
            value_words(p.diff, p.percent, unit, sym)
        }),
        k.ty.ui_medium,
    )
    .max(68.0);

    let payee_head = row()
        .w_full()
        .px(8.0)
        .gap(8.0)
        .items_center()
        .child(text("Payee").font(k.ty.small_medium).color(k.c.text_muted).grow(1.0).single_line())
        .child(text("Change").font(k.ty.small_medium).color(k.c.text_muted).single_line());

    let nav_keys: Rc<Vec<String>> = Rc::new(
        ordered_payees
            .iter()
            .map(|&i| payee_row_key(&cat.payees[i].key))
            .collect(),
    );
    let selected_kit = theme::selected_inks(k);
    let row_h = layout.size(34.0, 40.0);

    let mut payee_rows = col()
        .key("expenses/change/payees")
        .w_full()
        .role("listbox")
        .label(format!("Payees in {}", cat.label));

    for (pos, &i) in ordered_payees.iter().enumerate() {
        let p = &cat.payees[i];
        let is_selected = selected_payee.is_some_and(|sel| sel.key == p.key);
        let row_k = if is_selected { &selected_kit } else { k };
        let pkey = p.key.clone();
        let pkey_key = p.key.clone();
        let pct_spoken = match p.percent.plain_reason() {
            Some(reason) => reason.to_owned(),
            None => p.percent.short_label(p.diff),
        };
        let spoken = format!(
            "{}, {}, {}, {} to {}",
            p.label,
            p.diff.format_signed(sym),
            pct_spoken,
            p.prior.format(sym),
            p.current.format(sym),
        );
        let name_el = text(p.label.clone())
            .font(if is_selected { k.ty.ui_medium } else { k.ty.ui })
            .color(if is_selected { k.c.text_accent } else { k.c.text_base })
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .single_line()
            .truncate()
            .help_when_truncated(p.label.clone());
        let val = value_el(row_k, p.diff, p.percent, unit, sym, k.ty.ui_medium, Some(val_w));
        let row_keys = nav_keys.clone();
        let mut r = row()
            .key(payee_row_key(&p.key))
            .w_full()
            .h(row_h)
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(8.0)
            .role("option")
            .a11y_selected(is_selected)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .label(spoken)
            .child(name_el)
            .child(val)
            .on_press(move |s: &mut App, tx: &mut Tx| s.select_what_changed_payee(pkey.clone(), tx))
            .on_key(move |s: &mut App, ev, tx| {
                list_key_nav(ev, tx, pos, &row_keys, Some("expenses/change/payees-scroll"), |tx| s.select_what_changed_payee(pkey_key.clone(), tx))
            });
        r = if is_selected {
            r.fill(theme::selected(k))
        } else {
            r.hover_fill(k.c.hover).press_fill(k.c.pressed)
        };
        payee_rows = payee_rows.child(k.focus_ring(describe_row(r), 2.0, 1.0));
    }

    let payee_list = if ordered_payees.len() > 8 {
        k.scroll_bar(
            col()
                .key("expenses/change/payees-scroll")
                .w_full()
                .max_h(280.0)
                .scroll(ScrollSpec::default())
                .child(payee_rows),
        )
    } else {
        payee_rows
    };

    let mut card = col()
        .key("expenses/change/detail")
        .role("region")
        .label(format!("{} details", cat.label))
        .w_full()
        .min_w(0.0)
        .padding(theme::INSET_PAD)
        .gap(12.0)
        .radius(k.radius.lg)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .child(col().w_full().gap(4.0).child(header).child(totals))
        .child(col().w_full().gap(4.0).child(payee_head).child(payee_list));

    if let Some(payee) = selected_payee {
        card = card
            .child(theme::divider(k))
            .child(bills_section(s, k, report, cat.group, payee, width));
    }

    card
}

fn payee_bills_summary(report: &SpendingChanges, payee: &PayeeChange, sym: &str) -> String {
    let (c, p) = (payee.current_bills.len(), payee.prior_bills.len());
    match report.window.year() {
        Some(y) => match (c, p) {
            (c, 0) => format!("{} \u{b7} {} in {y}, none in {}", payee.label, plural(c, "bill"), y - 1),
            (0, p) => format!("{} \u{b7} none in {y}, {} in {}", payee.label, plural(p, "bill"), y - 1),
            (c, p) => format!(
                "{} \u{b7} {} in {y} ({}), {} in {} ({})",
                payee.label,
                plural(c, "bill"),
                payee.current.format(sym),
                plural(p, "bill"),
                y - 1,
                payee.prior.format(sym),
            ),
        },
        None => match (c, p) {
            (c, 0) => format!("{} \u{b7} {} in this period, none in prior", payee.label, plural(c, "bill")),
            (0, p) => format!("{} \u{b7} none in this period, {} in prior", payee.label, plural(p, "bill")),
            (c, p) => format!(
                "{} \u{b7} {} ({}) vs. {} ({})",
                payee.label,
                plural(c, "bill"),
                payee.current.format(sym),
                plural(p, "bill"),
                payee.prior.format(sym),
            ),
        },
    }
}

fn bills_section(
    s: &App,
    k: &Kit,
    report: &SpendingChanges,
    group: ChangeGroup,
    payee: &PayeeChange,
    card_w: f32,
) -> El {
    let sym = s.symbol();
    let ro = s.read_only();
    let summary = payee_bills_summary(report, payee, sym);
    let both = !payee.current_bills.is_empty() && !payee.prior_bills.is_empty();
    let multi_year_cur = report.window.this.from.year() != report.window.this.to.year();
    let multi_year_pri = report.window.last.is_some_and(|p| p.from.year() != p.to.year());
    let amt_w = widest_figure(
        payee
            .current_bills
            .iter()
            .chain(&payee.prior_bills)
            .map(|b| MoneyText::new(b.amount, sym).compact_if_huge().shown()),
        k.ty.ui_medium,
    )
    .max(68.0)
    .min((card_w * 0.45).max(80.0));

    let show_cat = group == ChangeGroup::Utilities;
    let render_bill = |b: &ChangeBill, multi_year: bool| -> El {
        let date_str = bill_date_words(b.date, multi_year);
        let extra = if show_cat {
            s.data.category(b.category).map(|c| c.name.clone())
        } else {
            None
        };
        let mut left = row()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(8.0)
            .items_center()
            .child(
                text(date_str.clone())
                    .font(theme::tabular(k.ty.ui_medium))
                    .color(k.c.text_base)
                    .single_line(),
            );
        if let Some(cat_name) = extra {
            left = left.child(
                text(cat_name)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            );
        }
        let amt = MoneyText::new(b.amount, sym)
            .compact_if_huge()
            .style(k.ty.ui_medium)
            .column(k, amt_w);
        let base = row()
            .key(format!("expenses/change/bill-{}", b.id))
            .w_full()
            .min_h(28.0)
            .px(8.0)
            .py(4.0)
            .gap(8.0)
            .items_center()
            .radius(4.0)
            .child(left)
            .child(amt);
        if ro {
            base.label(format!("{}, {}", b.date.short(), b.amount.format(sym)))
        } else {
            let id = b.id;
            let btn = base
                .role("button")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .hover_fill(k.c.hover)
                .press_fill(k.c.pressed)
                .label(format!("Edit bill on {}, {}", b.date.short(), b.amount.format(sym)))
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_bill_focused(id, tx))
                .on_key(move |s: &mut App, ev, tx| {
                    if ev.mods == rune::Mods::default() && matches!(&ev.key, rune::Key::Text(t) if t == " ") {
                        s.open_edit_bill_focused(id, tx);
                        true
                    } else {
                        false
                    }
                });
            k.focus_ring(describe_row(btn), 2.0, 1.0)
        }
    };

    let (cur_label, pri_label) = match report.window.year() {
        Some(y) => (format!("In {y}"), format!("In {}", y - 1)),
        None => ("This period".to_owned(), "Prior period".to_owned()),
    };

    let mut list = col().key("expenses/change/bills").w_full().gap(4.0);
    if !payee.current_bills.is_empty() {
        if both {
            list = list.child(
                text(format!("{cur_label} \u{b7} {}", payee.current.format(sym)))
                    .font(theme::tabular(k.ty.small_medium))
                    .color(k.c.text_muted)
                    .px(8.0),
            );
        }
        for b in &payee.current_bills {
            list = list.child(render_bill(b, multi_year_cur));
        }
    }
    if !payee.prior_bills.is_empty() {
        if both {
            list = list.child(
                text(format!("{pri_label} \u{b7} {}", payee.prior.format(sym)))
                    .font(theme::tabular(k.ty.small_medium))
                    .color(k.c.text_muted)
                    .px(8.0)
                    .pt(8.0),
            );
        }
        for b in &payee.prior_bills {
            list = list.child(render_bill(b, multi_year_pri));
        }
    }

    let total_bills = payee.current_bills.len() + payee.prior_bills.len();
    let list_el = if total_bills > 10 {
        k.scroll_bar(
            col()
                .key("expenses/change/bills-scroll")
                .w_full()
                .max_h(280.0)
                .scroll(ScrollSpec::default())
                .child(list),
        )
    } else {
        list
    };

    col()
        .key("expenses/change/bills-section")
        .w_full()
        .gap(8.0)
        .child(
            text(summary)
                .key("expenses/change/bills-summary")
                .font(k.ty.small_medium)
                .color(k.c.text_muted)
                .px(8.0)
                .wrap(),
        )
        .child(list_el)
}
