//! Payee / category breakdown table for Expenses › Trends (issue #37).
//! Virtualizes lists with more than 8 rows via `El::virtual_rows`.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, Cursor, El, Key, KeyEvent, Mods, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::trend_detail::{hash_ver, widest_money};
use crate::app::App;
use crate::model::book::plural;
use crate::model::periods::Choice;
use crate::model::spending_change::PercentChange;
use crate::model::spending_trend::{SpendingTrend, TrendBreakdownRow, TrendCategory, TrendSubject};
use crate::ui::layout::widest_figure;
use crate::ui::{MoneyText, badges, buttons, describe_row, icons, theme};

const BREAKDOWN_VIRTUAL_THRESHOLD: usize = 8;

fn breakdown_row_key(subj: &TrendSubject) -> String {
    match subj {
        TrendSubject::Category(TrendCategory::Utilities) => "expenses/trends/row-utilities".to_owned(),
        TrendSubject::Category(TrendCategory::Category(id)) => format!("expenses/trends/row-cat-{id}"),
        TrendSubject::Payee(pk) if pk.is_empty() => "expenses/trends/row-payee".to_owned(),
        TrendSubject::Payee(pk) => format!("expenses/trends/row-payee-{pk}"),
    }
}

/// Renders the breakdown table beneath the chart: payees in a category, or categories for a payee.
pub(super) fn breakdown_section(
    s: &App,
    k: &Kit,
    trend: &Rc<SpendingTrend>,
    choice: Choice,
    width: f32,
    layout: crate::ui::Layout,
) -> Option<El> {
    if trend.breakdown.is_empty() {
        return None;
    }
    let sym = s.money_fmt();
    let is_cat = matches!(trend.subject, TrendSubject::Category(_));
    let title = if is_cat {
        format!("Payees in {}", trend.label)
    } else {
        format!("Categories for {}", trend.label)
    };
    let name_col = if is_cat { "Payee" } else { "Category" };
    let compact = width < 682.0;
    let has_prior = trend.has_prior;
    let matched_differs = has_prior
        && (trend.current_total != trend.full_total
            || trend.current_bills != trend.full_bills
            || trend.breakdown.iter().any(|r| r.current != r.full_total));
    let show_prior_col = has_prior && !compact && !matched_differs;

    let (cur_hdr, pri_hdr) = match trend.window.year() {
        Some(y) => (y.to_string(), (y - 1).to_string()),
        None => ("This period".to_owned(), "Prior".to_owned()),
    };
    let chg_hdr = if matched_differs { "Matched change" } else { "Change" };

    let bills_w = widest_figure(
        trend.breakdown.iter().map(|r| r.bills.to_string()).chain(["Bills".into()]),
        k.ty.ui_medium,
    )
    .max(40.0);
    let avg_w = widest_money(trend.breakdown.iter().filter_map(|r| r.average_bill), sym, k.ty.ui, false)
        .max(crate::ui::layout::text_width(if compact { "Avg" } else { "Avg bill" }, k.ty.small_medium) + 4.0)
        .max(60.0);
    let cur_w = widest_money(trend.breakdown.iter().map(|r| r.full_total), sym, k.ty.ui_medium, false)
        .max(crate::ui::layout::text_width(&cur_hdr, k.ty.small_medium) + 4.0)
        .max(68.0);
    let pri_w = if show_prior_col {
        widest_money(trend.breakdown.iter().map(|r| r.prior), sym, k.ty.ui, false)
            .max(crate::ui::layout::text_width(&pri_hdr, k.ty.small_medium) + 4.0)
            .max(68.0)
    } else {
        0.0
    };
    let chg_w = if has_prior {
        widest_money(trend.breakdown.iter().map(|r| r.diff), sym, k.ty.ui_medium, true)
            .max(crate::ui::layout::text_width(chg_hdr, k.ty.small_medium) + 4.0)
            .max(68.0)
    } else {
        0.0
    };

    let mut section_head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(title.clone())
                .font(theme::SECTION_TITLE)
                .color(k.c.text_base)
                .role("heading")
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .single_line()
                .truncate()
                .help_when_truncated(title),
        );
    let can_view_bills =
        trend.full_bills > 0 && !matches!(trend.subject, TrendSubject::Category(TrendCategory::Utilities));
    if can_view_bills {
        let subj = trend.subject.clone();
        let _looking = crate::ui::edits::looking();
        section_head = section_head.child(
            buttons::section_action(format!("View {}", plural(trend.full_bills, "bill")))
                .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                    s.view_trend_bills_in_spending(subj.clone(), tx);
                }))
                .build(k)
                .key("expenses/trends/view-bills"),
        );
    }

    let col_hdr = |lbl: String, w: f32| {
        text(lbl).font(k.ty.small_medium).color(k.c.text_muted).w(w).align(Align::End).single_line()
    };
    let mut table_head = row()
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text(name_col).font(k.ty.small_medium).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0).single_line())
        .child(col_hdr("Bills".into(), bills_w))
        .child(col_hdr(if compact { "Avg".into() } else { "Avg bill".into() }, avg_w));
    if show_prior_col {
        table_head = table_head.child(col_hdr(pri_hdr, pri_w));
    }
    table_head = table_head.child(col_hdr(cur_hdr, cur_w));
    if has_prior {
        table_head = table_head.child(col_hdr(chg_hdr.into(), chg_w));
    }
    table_head = table_head.child(el().w(12.0));

    let row_h = layout.size(38.0, 44.0);
    let cols = ColWidths { bills_w, avg_w, pri_w, cur_w, chg_w, show_prior_col, has_prior, matched_differs, row_h };

    let list = if trend.breakdown.len() <= BREAKDOWN_VIRTUAL_THRESHOLD {
        let mut rows = col().key("expenses/trends/breakdown-rows").w_full();
        for (i, r) in trend.breakdown.iter().enumerate() {
            let last = i + 1 == trend.breakdown.len();
            rows = rows.child(theme::row_rule(k, render_breakdown_row(k, r, sym, cols), last));
        }
        rows
    } else {
        let count = trend.breakdown.len();
        let version = hash_ver((
            s.data_revision,
            s.today,
            choice,
            s.expenses.scope,
            &s.expenses.tags,
            &trend.subject,
            s.hide_amounts,
            k.dark,
            compact,
            row_h.to_bits(),
            cur_w.to_bits(),
        ));
        let (t_key, t_row) = (trend.clone(), trend.clone());
        let kit = k.clone();
        let sym_rc = Rc::new(sym.to_owned());
        let vrows = col()
            .key("expenses/trends/breakdown-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                row_h,
                move |_: &App, i| {
                    t_key.breakdown.get(i).map_or_else(
                        || Cow::Owned(format!("expenses/trends/row-empty-{i}")),
                        |r| Cow::Owned(breakdown_row_key(&r.subject)),
                    )
                },
                move |_: &App, i| {
                    let Some(r) = t_row.breakdown.get(i) else { return el().h(row_h) };
                    theme::row_rule(&kit, render_breakdown_row(&kit, r, sym_rc.as_fmt(), cols), i + 1 == count)
                },
            )
            .virtual_rows_version(version);
        k.scroll_bar(
            col()
                .key("expenses/trends/breakdown-scroll")
                .w_full()
                .h(304.0)
                .scroll(ScrollSpec::default())
                .child(vrows),
        )
    };

    let matched_note = matched_differs.then(|| {
        let this_span = crate::model::periods::range_words(trend.window.this);
        let last_span = trend.window.last.map(crate::model::periods::range_words).unwrap_or_default();
        text(format!(
            "Matched changes compare {this_span} ({}) with {last_span} ({}).",
            trend.current_total.format(sym),
            trend.prior_total.format(sym),
        ))
        .key("expenses/trends/breakdown-note")
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap()
    });

    Some(
        col()
            .key("expenses/trends/breakdown")
            .w_full()
            .min_w(0.0)
            .gap(8.0)
            .child(section_head)
            .children(matched_note)
            .child(col().w_full().child(table_head).child(list)),
    )
}

#[derive(Clone, Copy)]
struct ColWidths {
    bills_w: f32,
    avg_w: f32,
    pri_w: f32,
    cur_w: f32,
    chg_w: f32,
    show_prior_col: bool,
    has_prior: bool,
    matched_differs: bool,
    row_h: f32,
}

fn render_breakdown_row(k: &Kit, r: &TrendBreakdownRow, sym: crate::model::MoneyFmt<'_>, c: ColWidths) -> El {
    let avg_el = match r.average_bill {
        Some(a) => MoneyText::new(a, sym).compact_if_huge().style(k.ty.ui).column(k, c.avg_w),
        None => text("\u{2014}").font(k.ty.ui).color(k.c.text_muted).w(c.avg_w).align(Align::End).single_line(),
    };
    let mut spoken = format!("{}, {}, {}", r.label, plural(r.bills, "bill"), r.full_total.format(sym));
    if let Some(a) = r.average_bill {
        spoken += &format!(", average bill {}", a.format(sym));
    }
    if c.has_prior {
        let pct = if sym.is_hidden() {
            crate::model::MASK.to_owned()
        } else {
            match r.percent {
                PercentChange::Finite(_) => r.percent.short_label(r.diff),
                other => other.plain_reason().unwrap_or("").to_owned(),
            }
        };
        if c.matched_differs {
            spoken += &format!(
                ", matched {} vs. {}, change {} ({pct})",
                r.current.format(sym),
                r.prior.format(sym),
                r.diff.format_signed(sym),
            );
        } else {
            spoken += &format!(", change {} ({pct})", r.diff.format_signed(sym));
        }
    }
    let subj_press = r.subject.clone();
    let subj_key = r.subject.clone();
    let mut line = row()
        .key(breakdown_row_key(&r.subject))
        .w_full()
        .h(c.row_h)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .role("button")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .hover_fill(k.c.hover)
        .press_fill(k.c.pressed)
        .label(format!("{spoken}, inspect trend"))
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(8.0)
                .items_center()
                .child(icon(badges::category_icon(&r.match_name), 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(
                    text(r.label.clone())
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .single_line()
                        .truncate()
                        .help_when_truncated(r.label.clone())
                        .shrink()
                        .min_w(0.0),
                ),
        )
        .child(
            text(r.bills.to_string())
                .font(theme::tabular(k.ty.ui))
                .color(k.c.text_base)
                .w(c.bills_w)
                .align(Align::End)
                .single_line(),
        )
        .child(avg_el);

    if c.show_prior_col {
        line = line.child(MoneyText::new(r.prior, sym).compact_if_huge().muted().style(k.ty.ui).column(k, c.pri_w));
    }
    line = line.child(MoneyText::new(r.full_total, sym).compact_if_huge().style(k.ty.ui_medium).column(k, c.cur_w));
    if c.has_prior {
        line = line.child(
            MoneyText::new(r.diff, sym)
                .change()
                .good_when_down()
                .compact_if_huge()
                .style(k.ty.ui_medium)
                .column(k, c.chg_w),
        );
    }
    line = line
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden())
        .on_press(move |s: &mut App, tx: &mut Tx| s.select_trend_subject(subj_press.clone(), true, tx))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods == Mods::default() && matches!(&ev.key, Key::Text(t) if t == " ") {
                s.select_trend_subject(subj_key.clone(), true, tx);
                true
            } else {
                false
            }
        });
    k.focus_ring(describe_row(line), 2.0, 1.0)
}
