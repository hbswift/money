//! Selected month's exact bills card for Expenses › Trends (issue #37).
//! Virtualizes lists with more than 10 bills via `El::virtual_rows`.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rune::{Cursor, El, Key, KeyEvent, Mods, ScrollSpec, Tx, col, el, row, text};
use rune_kit::Kit;

use super::trend_chart::{month_heading, prior_label, status_words, suppress_prior_diff};
use crate::app::App;
use crate::model::book::plural;
use crate::model::periods::Choice;
use crate::model::spending_trend::{MonthStatus, SpendingTrend, TrendBill, TrendCategory, TrendSubject};
use crate::model::{Date, Money};
use crate::ui::layout::widest_figure;
use crate::ui::{MoneyText, describe_row, theme};

const BILL_VIRTUAL_THRESHOLD: usize = 10;
const BILL_ROW_H: f32 = 36.0;
const HUGE_CENTS: u64 = 1_000_000_000_000;

pub(super) fn hash_ver(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

pub(super) fn widest_money(
    amounts: impl Iterator<Item = Money>,
    sym: crate::model::MoneyFmt<'_>,
    style: rune::TextStyle,
    signed: bool,
) -> f32 {
    let (mut max_p, mut min_n, mut max_nh_p, mut min_nh_n) =
        (None::<Money>, None::<Money>, None::<Money>, None::<Money>);
    for m in amounts {
        let abs = m.cents().unsigned_abs();
        if m.is_negative() {
            if min_n.is_none_or(|x| m < x) { min_n = Some(m); }
            if abs < HUGE_CENTS && min_nh_n.is_none_or(|x| m < x) { min_nh_n = Some(m); }
        } else {
            if max_p.is_none_or(|x| m > x) { max_p = Some(m); }
            if abs < HUGE_CENTS && max_nh_p.is_none_or(|x| m > x) { max_nh_p = Some(m); }
        }
    }
    let samples = [max_p, min_n, max_nh_p, min_nh_n].into_iter().flatten().map(|m| {
        let t = MoneyText::new(m, sym).compact_if_huge();
        if signed { t.change().good_when_down().shown() } else { t.shown() }
    });
    widest_figure(samples, style)
}

fn bill_date(d: Date, multi_year: bool) -> String {
    if multi_year { d.short() } else { format!("{} {}", d.month_short(), d.day()) }
}

/// Renders the selected month's detail card with every individual bill behind that month's point.
pub(super) fn month_detail_card(
    s: &App,
    k: &Kit,
    trend: &Rc<SpendingTrend>,
    month_idx: usize,
    choice: Choice,
    card_w: f32,
) -> El {
    let m = &trend.months[month_idx];
    let sym = s.money_fmt();
    let heading = month_heading(m, s.today);
    let multi_year = trend.window.full.from.year() != trend.window.full.to.year();
    let total_el = match m.status {
        MonthStatus::BeforeRecords | MonthStatus::RecordGap => {
            text("\u{2014}").font(theme::SECTION_TITLE).color(k.c.text_muted).single_line()
        }
        _ => MoneyText::new(m.total, sym).compact_if_huge().style(theme::SECTION_TITLE).build(k),
    };

    let head = row()
        .key("expenses/trends/month-head")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(heading.clone())
                .font(theme::SECTION_TITLE)
                .color(k.c.text_base)
                .role("heading")
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .single_line()
                .truncate()
                .help_when_truncated(heading.clone()),
        )
        .child(total_el);

    let mut meta_parts: Vec<String> = Vec::new();
    if let Some(st) = status_words(m, s.today) {
        meta_parts.push(st);
    }
    if !matches!(m.status, MonthStatus::BeforeRecords | MonthStatus::RecordGap) {
        meta_parts.push(plural(m.bill_count, "bill"));
        if let Some(avg) = m.average_bill {
            meta_parts.push(format!("{} avg", avg.format(sym)));
        }
        if !sym.is_hidden() && m.refund_count > 0 {
            meta_parts.push(format!("includes {}", plural(m.refund_count, "refund")));
        }
    }
    if let Some(r) = m.rolling_avg {
        meta_parts.push(format!("3-month avg {}", r.format(sym)));
    }
    if let Some(p) = m.prior {
        let diff = if suppress_prior_diff(m, s.today) {
            String::new()
        } else {
            format!(" ({})", (m.total - p).format_signed(sym))
        };
        meta_parts.push(format!("{} {}{diff}", prior_label(m, s.today), p.format(sym)));
    }
    let meta = text(meta_parts.join("  \u{b7}  "))
        .key("expenses/trends/month-meta")
        .font(theme::tabular(k.ty.small))
        .color(k.c.text_muted)
        .wrap();

    let body = if m.bills.is_empty() {
        let empty_msg = match m.status {
            MonthStatus::BeforeRecords => match trend.first_book_bill {
                Some(first) => format!("No bills \u{2014} book records start in {}.", first.month_year()),
                None => "No bills recorded yet.".to_owned(),
            },
            MonthStatus::RecordGap => {
                format!("No bills were recorded anywhere in {} for {} {}.", s.book_name(), m.from.month_long(), m.year)
            }
            MonthStatus::Incomplete(crate::model::spending_trend::IncompleteKind::Future) => {
                format!("No {} bills in {} {} (future month).", trend.label, m.from.month_long(), m.year)
            }
            MonthStatus::Incomplete(_) => {
                format!("No {} bills logged so far in this partial month.", trend.label)
            }
            MonthStatus::Complete => {
                format!("No {} bills in {} {}.", trend.label, m.from.month_long(), m.year)
            }
        };
        text(empty_msg)
            .key("expenses/trends/month-empty")
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .wrap()
            .py(8.0)
    } else {
        let amt_w = widest_money(m.bills.iter().map(|b| b.amount), sym, k.ty.ui_medium, false)
            .max(68.0)
            .min((card_w * 0.42).max(80.0));
        let show_category = matches!(
            trend.subject,
            TrendSubject::Payee(_) | TrendSubject::Category(TrendCategory::Utilities)
        );
        if m.bills.len() <= BILL_VIRTUAL_THRESHOLD {
            let mut list = col().key("expenses/trends/bills").w_full().gap(4.0);
            for b in &m.bills {
                list = list.child(render_bill_row(s, k, &trend.subject, m.ym(), b, show_category, multi_year, amt_w, None));
            }
            list
        } else {
            let count = m.bills.len();
            let ym = m.ym();
            let version = hash_ver((
                s.data_revision,
                s.today,
                choice,
                s.expenses.scope,
                &s.expenses.tags,
                &trend.subject,
                ym,
                s.read_only(),
                s.hide_amounts,
                k.dark,
                amt_w.to_bits(),
            ));
            let (t_key, t_row) = (trend.clone(), trend.clone());
            let kit = k.clone();
            let vrows = col()
                .key("expenses/trends/bills")
                .w_full()
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    count,
                    BILL_ROW_H,
                    move |_: &App, i| {
                        t_key.months[month_idx].bills.get(i).map_or_else(
                            || Cow::Owned(format!("expenses/trends/bill-empty-{i}")),
                            |b| Cow::Owned(format!("expenses/trends/bill-{}", b.id)),
                        )
                    },
                    move |app: &App, i| {
                        let Some(b) = t_row.months[month_idx].bills.get(i) else {
                            return el().h(BILL_ROW_H);
                        };
                        render_bill_row(app, &kit, &t_row.subject, ym, b, show_category, multi_year, amt_w, Some(BILL_ROW_H))
                    },
                )
                .virtual_rows_version(version);
            k.scroll_bar(
                col()
                    .key("expenses/trends/bills-scroll")
                    .w_full()
                    .h(280.0)
                    .scroll(ScrollSpec::default())
                    .child(vrows),
            )
        }
    };

    col()
        .key("expenses/trends/month-detail")
        .role("region")
        .label(format!("{heading} bills"))
        .w_full()
        .min_w(0.0)
        .padding(theme::INSET_PAD)
        .gap(12.0)
        .radius(k.radius.lg)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .child(col().w_full().gap(4.0).child(head).child(meta))
        .child(body)
}

#[allow(clippy::too_many_arguments)]
fn render_bill_row(
    s: &App,
    k: &Kit,
    subject: &TrendSubject,
    ym: (i32, u32),
    b: &TrendBill,
    show_category: bool,
    multi_year: bool,
    amt_w: f32,
    fixed_h: Option<f32>,
) -> El {
    let sym = s.money_fmt();
    let ro = s.read_only();
    let date_str = bill_date(b.date, multi_year);
    let primary = if matches!(subject, TrendSubject::Payee(_)) {
        b.category_label.clone()
    } else {
        b.payee_label.clone()
    };
    let mut sub_parts: Vec<String> = Vec::new();
    if show_category && !matches!(subject, TrendSubject::Payee(_)) {
        sub_parts.push(b.category_label.clone());
    }
    if !b.note.is_empty() {
        sub_parts.push(b.note.clone());
    }
    let secondary = sub_parts.join(" \u{b7} ");

    let mut mid = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(
            text(primary.clone())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .single_line()
                .truncate()
                .help_when_truncated(primary.clone())
                .shrink()
                .min_w(0.0),
        );
    if !secondary.is_empty() {
        mid = mid.child(
            text(secondary.clone())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .truncate()
                .help_when_truncated(secondary)
                .shrink()
                .min_w(0.0),
        );
    }

    let amt = MoneyText::new(b.amount, sym).compact_if_huge().style(k.ty.ui_medium).column(k, amt_w);
    let of_whole = b.bill_total.map(|whole| {
        text(format!("of {}", MoneyText::new(whole, sym).compact_if_huge().shown()))
            .font(theme::tabular(k.ty.small))
            .color(k.c.text_muted)
            .single_line()
    });
    let mut base = row()
        .key(format!("expenses/trends/bill-{}", b.id))
        .w_full()
        .px(8.0)
        .gap(12.0)
        .items_center()
        .radius(4.0)
        .child(
            text(date_str)
                .font(theme::tabular(k.ty.ui))
                .color(k.c.text_muted)
                .w(if multi_year { 92.0 } else { 54.0 })
                .single_line(),
        )
        .child(mid)
        .children(of_whole)
        .child(amt);
    base = match fixed_h {
        Some(h) => base.h(h),
        None => base.min_h(32.0).py(4.0),
    };

    let amt_desc = match b.bill_total {
        Some(whole) => format!("{} of {}", b.amount.format(sym), whole.format(sym)),
        None => b.amount.format(sym),
    };
    if ro {
        base.label(format!("{}, {}, {amt_desc}", b.date.short(), primary))
    } else {
        let id = b.id;
        let subj_press = subject.clone();
        let subj_key = subject.clone();
        let btn = base
            .role("button")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(k.c.hover)
            .press_fill(k.c.pressed)
            .label(format!("Edit bill on {}, {}, {amt_desc}", b.date.short(), primary))
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_trend_bill(subj_press.clone(), ym, id, tx))
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                if ev.mods == Mods::default() && matches!(&ev.key, Key::Text(t) if t == " ") {
                    s.open_trend_bill(subj_key.clone(), ym, id, tx);
                    true
                } else {
                    false
                }
            });
        k.focus_ring(describe_row(btn), 2.0, 1.0)
    }
}
