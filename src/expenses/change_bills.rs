//! Individual bills section inside the Expenses › What changed? detail card.
//!
//! Disambiguates bill keys by comparison side (`bill-cur-{id}` / `bill-pri-{id}`) so
//! overlapping custom ranges never duplicate sibling keys, and virtualizes lists with more
//! than 10 bills via `El::virtual_rows`.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rune::{Cursor, El, Key, Mods, ScrollSpec, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::book::plural;
use crate::model::periods::{Choice, range_no_year};
use crate::model::spending_change::{ChangeBill, ChangeGroup, PayeeChange, SpendingChanges};
use crate::model::spending_trend::TrendSubject;
use crate::model::{BillId, Date, Money};
use crate::ui::layout::widest_figure;
use crate::ui::{MoneyText, buttons, describe_row, theme};

const BILL_VIRTUAL_THRESHOLD: usize = 10;
const BILL_ROW_H: f32 = 32.0;
const HUGE_CENTS: u64 = 1_000_000_000_000;

pub(super) fn bill_row_key(is_current: bool, id: BillId) -> String {
    if is_current {
        format!("expenses/change/bill-cur-{id}")
    } else {
        format!("expenses/change/bill-pri-{id}")
    }
}

pub(super) fn hash_version(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Picks the widest formatted candidate among `Money` amounts in O(N) integer comparisons without
/// allocating strings for every row on large lists.
pub(super) fn widest_money_width(amounts: impl Iterator<Item = Money>, sym: crate::model::MoneyFmt<'_>, style: rune::TextStyle, signed: bool) -> f32 {
    let (mut max_pos, mut min_neg, mut max_non_huge_pos, mut min_non_huge_neg) =
        (None::<Money>, None::<Money>, None::<Money>, None::<Money>);
    for m in amounts {
        let abs = m.cents().unsigned_abs();
        if m.is_negative() {
            if min_neg.is_none_or(|x| m < x) {
                min_neg = Some(m);
            }
            if abs < HUGE_CENTS && min_non_huge_neg.is_none_or(|x| m < x) {
                min_non_huge_neg = Some(m);
            }
        } else {
            if max_pos.is_none_or(|x| m > x) {
                max_pos = Some(m);
            }
            if abs < HUGE_CENTS && max_non_huge_pos.is_none_or(|x| m > x) {
                max_non_huge_pos = Some(m);
            }
        }
    }
    let samples = [max_pos, min_neg, max_non_huge_pos, min_non_huge_neg]
        .into_iter()
        .flatten()
        .map(|m| {
            let t = MoneyText::new(m, sym).compact_if_huge();
            if signed { t.change().good_when_down().shown() } else { t.shown() }
        });
    widest_figure(samples, style)
}

fn bill_date_words(date: Date, multi_year: bool) -> String {
    if multi_year {
        date.short()
    } else {
        format!("{} {}", date.month_short(), date.day())
    }
}

fn payee_bills_summary(report: &SpendingChanges, payee: &PayeeChange, sym: crate::model::MoneyFmt<'_>) -> String {
    let (c, p) = (payee.current_bills.len(), payee.prior_bills.len());
    let w = &report.window;
    match w.year() {
        Some(y) => {
            let span_suffix = if w.to_date || w.since.is_some() {
                format!(" ({})", range_no_year(w.this))
            } else {
                String::new()
            };
            match (c, p) {
                (c, 0) => format!("{} \u{b7} {} in {y}, none in {}{span_suffix}", payee.label, plural(c, "bill"), y - 1),
                (0, p) => format!("{} \u{b7} none in {y}, {} in {}{span_suffix}", payee.label, plural(p, "bill"), y - 1),
                (c, p) => format!(
                    "{} \u{b7} {} in {y} ({}), {} in {} ({}){span_suffix}",
                    payee.label,
                    plural(c, "bill"),
                    payee.current.format(sym),
                    plural(p, "bill"),
                    y - 1,
                    payee.prior.format(sym),
                ),
            }
        }
        None => match (c, p) {
            (c, 0) => format!("{} \u{b7} {} in this period, none in the prior period", payee.label, plural(c, "bill")),
            (0, p) => format!("{} \u{b7} none in this period, {} in the prior period", payee.label, plural(p, "bill")),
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

#[derive(Clone, Copy)]
enum BillSlot {
    CurHeader,
    PriHeader,
    CurBill(usize),
    PriBill(usize),
}

#[allow(clippy::too_many_arguments)]
fn render_bill_row(
    s: &App,
    k: &Kit,
    group: ChangeGroup,
    payee_key: &str,
    b: &ChangeBill,
    is_current: bool,
    multi_year: bool,
    amt_w: f32,
    fixed_h: Option<f32>,
) -> El {
    let sym = s.money_fmt();
    let ro = s.read_only();
    let date_str = bill_date_words(b.date, multi_year);
    let extra = (group == ChangeGroup::Utilities)
        .then(|| {
            if let Some(full) = s.data.bill(b.id)
                && full.is_split()
            {
                let names: Vec<String> = full
                    .parts()
                    .filter(|(c, _)| s.data.category(*c).is_some_and(|cat| cat.utility))
                    .filter_map(|(c, _)| s.data.category(c).map(|cat| cat.name.clone()))
                    .collect();
                if !names.is_empty() {
                    return Some(names.join(", "));
                }
            }
            s.data.category(b.category).map(|c| c.name.clone())
        })
        .flatten();
    let mut left = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(
            text(date_str)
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
    let of_whole = b.bill_total.map(|whole| {
        text(format!("of {}", MoneyText::new(whole, sym).compact_if_huge().shown()))
            .font(theme::tabular(k.ty.small))
            .color(k.c.text_muted)
            .single_line()
    });
    let mut base = row()
        .key(bill_row_key(is_current, b.id))
        .w_full()
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(4.0)
        .child(left)
        .children(of_whole)
        .child(amt);
    base = match fixed_h {
        Some(h) => base.h(h),
        None => base.min_h(28.0).py(4.0),
    };
    let amt_desc = match b.bill_total {
        Some(whole) => format!("{} of {}", b.amount.format(sym), whole.format(sym)),
        None => b.amount.format(sym),
    };
    if ro {
        base.label(format!("{}, {amt_desc}", b.date.short()))
    } else {
        let id = b.id;
        let pk_press = payee_key.to_owned();
        let pk_key = payee_key.to_owned();
        let btn = base
            .role("button")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(k.c.hover)
            .press_fill(k.c.pressed)
            .label(format!("Edit bill on {}, {amt_desc}", b.date.short()))
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_what_changed_bill(group, pk_press.clone(), id, tx))
            .on_key(move |s: &mut App, ev, tx| {
                if ev.mods == Mods::default() && matches!(&ev.key, Key::Text(t) if t == " ") {
                    s.open_what_changed_bill(group, pk_key.clone(), id, tx);
                    true
                } else {
                    false
                }
            });
        k.focus_ring(describe_row(btn), 2.0, 1.0)
    }
}

pub(super) fn bills_section(
    s: &App,
    k: &Kit,
    report: &Rc<SpendingChanges>,
    cat_idx: usize,
    payee_idx: usize,
    choice: Choice,
    card_w: f32,
) -> El {
    let cat = &report.categories[cat_idx];
    let payee = &cat.payees[payee_idx];
    let group = cat.group;
    let sym = s.money_fmt();
    let summary = payee_bills_summary(report, payee, sym);
    let both = !payee.current_bills.is_empty() && !payee.prior_bills.is_empty();
    let multi_year_cur = report.window.this.from.year() != report.window.this.to.year();
    let multi_year_pri = report.window.last.is_some_and(|p| p.from.year() != p.to.year());
    let amt_w = widest_money_width(
        payee.current_bills.iter().chain(&payee.prior_bills).map(|b| b.amount),
        sym,
        k.ty.ui_medium,
        false,
    )
    .max(68.0)
    .min((card_w * 0.45).max(80.0));

    let (cur_label, pri_label) = match report.window.year() {
        Some(y) => (format!("In {y}"), format!("In {}", y - 1)),
        None => ("This period".to_owned(), "Prior period".to_owned()),
    };
    let cur_head = format!("{cur_label} \u{b7} {}", payee.current.format(sym));
    let pri_head = format!("{pri_label} \u{b7} {}", payee.prior.format(sym));

    let total_bills = payee.current_bills.len() + payee.prior_bills.len();
    let list_el = if total_bills <= BILL_VIRTUAL_THRESHOLD {
        let mut list = col().key("expenses/change/bills").w_full().gap(4.0);
        if !payee.current_bills.is_empty() {
            if both {
                list = list.child(
                    text(cur_head)
                        .key("expenses/change/bills-cur-head")
                        .font(theme::tabular(k.ty.small_medium))
                        .color(k.c.text_muted)
                        .px(8.0),
                );
            }
            for b in &payee.current_bills {
                list = list.child(render_bill_row(s, k, group, &payee.key, b, true, multi_year_cur, amt_w, None));
            }
        }
        if !payee.prior_bills.is_empty() {
            if both {
                list = list.child(
                    text(pri_head)
                        .key("expenses/change/bills-pri-head")
                        .font(theme::tabular(k.ty.small_medium))
                        .color(k.c.text_muted)
                        .px(8.0)
                        .pt(8.0),
                );
            }
            for b in &payee.prior_bills {
                list = list.child(render_bill_row(s, k, group, &payee.key, b, false, multi_year_pri, amt_w, None));
            }
        }
        list
    } else {
        let mut slots = Vec::with_capacity(total_bills + 2);
        if !payee.current_bills.is_empty() {
            if both { slots.push(BillSlot::CurHeader); }
            for i in 0..payee.current_bills.len() { slots.push(BillSlot::CurBill(i)); }
        }
        if !payee.prior_bills.is_empty() {
            if both { slots.push(BillSlot::PriHeader); }
            for i in 0..payee.prior_bills.len() { slots.push(BillSlot::PriBill(i)); }
        }
        let slots = Rc::new(slots);
        let version = hash_version((
            s.data_revision,
            s.today,
            choice,
            s.expenses.scope,
            &s.expenses.tags,
            group,
            &payee.key,
            s.read_only(),
            s.hide_amounts,
            k.dark,
            amt_w.to_bits(),
        ));
        let (s_key, r_key) = (slots.clone(), report.clone());
        let (s_row, r_row) = (slots.clone(), report.clone());
        let kit = k.clone();
        let (cur_h_rc, pri_h_rc) = (Rc::new(cur_head), Rc::new(pri_head));
        let vrows = col()
            .key("expenses/change/bills")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                slots.len(),
                BILL_ROW_H,
                move |_: &App, i| match s_key.get(i).copied() {
                    Some(BillSlot::CurHeader) => Cow::Borrowed("expenses/change/bills-cur-head"),
                    Some(BillSlot::PriHeader) => Cow::Borrowed("expenses/change/bills-pri-head"),
                    Some(BillSlot::CurBill(bi)) => Cow::Owned(bill_row_key(true, r_key.categories[cat_idx].payees[payee_idx].current_bills[bi].id)),
                    Some(BillSlot::PriBill(bi)) => Cow::Owned(bill_row_key(false, r_key.categories[cat_idx].payees[payee_idx].prior_bills[bi].id)),
                    None => Cow::Owned(format!("expenses/change/bill-empty-{i}")),
                },
                move |app: &App, i| {
                    let p = &r_row.categories[cat_idx].payees[payee_idx];
                    match s_row.get(i).copied() {
                        Some(BillSlot::CurHeader) => row()
                            .key("expenses/change/bills-cur-head")
                            .w_full()
                            .h(BILL_ROW_H)
                            .px(8.0)
                            .items_center()
                            .child(text((*cur_h_rc).clone()).font(theme::tabular(kit.ty.small_medium)).color(kit.c.text_muted)),
                        Some(BillSlot::PriHeader) => row()
                            .key("expenses/change/bills-pri-head")
                            .w_full()
                            .h(BILL_ROW_H)
                            .px(8.0)
                            .items_center()
                            .child(text((*pri_h_rc).clone()).font(theme::tabular(kit.ty.small_medium)).color(kit.c.text_muted)),
                        Some(BillSlot::CurBill(bi)) => render_bill_row(
                            app, &kit, group, &p.key, &p.current_bills[bi], true, multi_year_cur, amt_w, Some(BILL_ROW_H),
                        ),
                        Some(BillSlot::PriBill(bi)) => render_bill_row(
                            app, &kit, group, &p.key, &p.prior_bills[bi], false, multi_year_pri, amt_w, Some(BILL_ROW_H),
                        ),
                        None => el().h(BILL_ROW_H),
                    }
                },
            )
            .virtual_rows_version(version);
        k.scroll_bar(
            col()
                .key("expenses/change/bills-scroll")
                .w_full()
                .h(280.0)
                .scroll(ScrollSpec::default())
                .child(vrows),
        )
    };

    let pk_for_trend = payee.key.clone();
    let payee_trend_btn = {
        let _looking = crate::ui::edits::looking();
        buttons::section_action("See trend")
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                s.expenses.what_changed.selected_group = Some(group);
                s.expenses.what_changed.selected_payee = Some(pk_for_trend.clone());
                s.open_trend_from_what_changed(TrendSubject::Payee(pk_for_trend.clone()), tx);
            }))
            .build(k)
            .label(format!("See spending trend for {}", payee.label))
            .key("expenses/change/payee-trend")
    };
    col()
        .key("expenses/change/bills-section")
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .px(8.0)
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .child(
                    text(summary)
                        .key("expenses/change/bills-summary")
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted)
                        .wrap()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0),
                )
                .child(payee_trend_btn),
        )
        .child(list_el)
}
