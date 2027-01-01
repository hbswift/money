//! Right column of Expenses › What changed?: the selected category's card with prior and
//! current totals, ranked payees (virtualized when > 8 payees), and the individual bills
//! behind the selected payee's change (`change_bills.rs`).

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Cursor, El, Key, KeyEvent, Mods, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::change_bills::{bills_section, hash_version, widest_money_width};
use super::change_chart::{value_el, value_words};
use crate::app::App;
use crate::model::periods::Choice;
use crate::model::spending_change::{ChangeGroup, ChangeUnit, PayeeChange, PercentChange, SpendingChanges};
use crate::model::spending_trend::{TrendCategory, TrendSubject};
use crate::model::Money;
use crate::ui::layout::widest_figure;
use crate::ui::{badges, buttons, describe_row, theme};

const PAYEE_VIRTUAL_THRESHOLD: usize = 8;

pub(super) fn payee_row_key(key: &str) -> String {
    if key.is_empty() {
        "expenses/change/payee".to_owned()
    } else {
        format!("expenses/change/payee-{key}")
    }
}

fn widest_payee_val(payees: &[PayeeChange], unit: ChangeUnit, sym: crate::model::MoneyFmt<'_>, style: rune::TextStyle) -> f32 {
    if sym.is_hidden() {
        return widest_figure([crate::model::MASK.to_owned()], style);
    }
    match unit {
        ChangeUnit::Amount => widest_money_width(payees.iter().map(|p| p.diff), sym, style, true),
        ChangeUnit::Percent => {
            let mut max_finite: Option<(f64, Money, PercentChange)> = None;
            let (mut has_zero, mut has_unch, mut has_new, mut has_nr, mut has_pz, mut has_pr) =
                (false, false, false, false, false, false);
            for p in payees {
                match p.percent {
                    PercentChange::Finite(_) if p.diff.is_zero() => has_zero = true,
                    PercentChange::Finite(r) => {
                        let a = r.abs();
                        if max_finite.is_none_or(|(best, _, _)| a > best) {
                            max_finite = Some((a, p.diff, p.percent));
                        }
                    }
                    PercentChange::Unchanged => has_unch = true,
                    PercentChange::New => has_new = true,
                    PercentChange::NewRefund => has_nr = true,
                    PercentChange::PriorZeroNet => has_pz = true,
                    PercentChange::PriorRefund => has_pr = true,
                }
            }
            let mut samples: Vec<String> = Vec::with_capacity(8);
            if let Some((_, diff, pct)) = max_finite {
                let shown = value_words(diff, pct, unit, sym);
                samples.push(format!("\u{2212}{}", shown.trim_start_matches(['+', '\u{2212}'])));
                samples.push(shown);
            }
            if has_zero { samples.push("0.0%".into()); }
            if has_unch { samples.push("Unchanged".into()); }
            if has_new { samples.push("New".into()); }
            if has_nr { samples.push("New refund".into()); }
            if has_pz { samples.push("Zero prior".into()); }
            if has_pr { samples.push("Prior refund".into()); }
            samples.into_iter().map(|s| widest_figure([s], style)).fold(0.0, f32::max)
        }
    }
}

/// Renders the selected category detail card (payees, totals, and individual bills).
#[allow(clippy::too_many_arguments)]
pub(super) fn detail_card(
    s: &App,
    k: &Kit,
    report: &Rc<SpendingChanges>,
    cat_idx: usize,
    fell_back: bool,
    choice: Choice,
    width: f32,
    layout: crate::ui::Layout,
) -> El {
    let cat = &report.categories[cat_idx];
    let unit = s.expenses.what_changed.unit;
    let sym = s.money_fmt();
    let ordered_payees = Rc::new(cat.payee_order(unit));
    let selected_payee_idx = (!fell_back)
        .then_some(s.expenses.what_changed.selected_payee.as_deref())
        .flatten()
        .and_then(|pk| cat.payees.iter().position(|p| p.key == pk))
        .or_else(|| ordered_payees.first().copied());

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
    let cat_group = cat.group;
    let cat_trend_subj = match cat_group {
        ChangeGroup::Utilities => TrendSubject::Category(TrendCategory::Utilities),
        ChangeGroup::Category(id) => TrendSubject::Category(TrendCategory::Category(id)),
    };
    let cat_trend_btn = {
        let _looking = crate::ui::edits::looking();
        buttons::section_action("See trend")
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                s.expenses.what_changed.selected_group = Some(cat_group);
                s.open_trend_from_what_changed(cat_trend_subj.clone(), tx);
            }))
            .build(k)
            .label(format!("See spending trend for {}", cat.label))
            .key("expenses/change/category-trend")
    };
    let totals = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(
            text(totals_line)
                .key("expenses/change/detail-totals")
                .font(theme::tabular(k.ty.ui))
                .color(k.c.text_muted)
                .wrap()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .child(cat_trend_btn);

    let val_w = widest_payee_val(&cat.payees, unit, sym, k.ty.ui_medium).max(68.0);

    let payee_head = row()
        .w_full()
        .px(8.0)
        .gap(8.0)
        .items_center()
        .child(text("Payee").font(k.ty.small_medium).color(k.c.text_muted).grow(1.0).single_line())
        .child(text("Change").font(k.ty.small_medium).color(k.c.text_muted).single_line());

    let row_h = layout.size(34.0, 40.0);
    let selected_payee_key = selected_payee_idx.map(|i| cat.payees[i].key.as_str());
    let payee_list = payee_list_el(
        s,
        k,
        report,
        cat_idx,
        &ordered_payees,
        selected_payee_key,
        choice,
        unit,
        val_w,
        row_h,
    );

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

    if let Some(p_idx) = selected_payee_idx {
        card = card
            .child(theme::divider(k))
            .child(bills_section(s, k, report, cat_idx, p_idx, choice, width));
    }

    card
}

#[allow(clippy::too_many_arguments)]
fn payee_row_el(
    k: &Kit,
    selected_kit: &Kit,
    report: &Rc<SpendingChanges>,
    cat_idx: usize,
    ordered_payees: &Rc<Vec<usize>>,
    pos: usize,
    is_selected: bool,
    unit: ChangeUnit,
    sym: crate::model::MoneyFmt<'_>,
    val_w: f32,
    row_h: f32,
    virtualized: bool,
) -> El {
    let cat = &report.categories[cat_idx];
    let p = &cat.payees[ordered_payees[pos]];
    let row_k = if is_selected { selected_kit } else { k };
    let group = cat.group;
    let pkey = p.key.clone();
    let pkey_key = p.key.clone();
    let pct_spoken = if sym.is_hidden() {
        crate::model::MASK.to_owned()
    } else {
        match p.percent.plain_reason() {
            Some(reason) => reason.to_owned(),
            None => p.percent.short_label(p.diff),
        }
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
    let nav_report = report.clone();
    let nav_order = ordered_payees.clone();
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
        .on_press(move |s: &mut App, tx: &mut Tx| s.select_what_changed_payee(group, pkey.clone(), tx))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods != Mods::default() {
                return false;
            }
            let n = nav_order.len();
            let target = match &ev.key {
                Key::Text(t) if t == " " => {
                    s.select_what_changed_payee(group, pkey_key.clone(), tx);
                    return true;
                }
                Key::Down if n > 0 => (pos + 1) % n,
                Key::Up if n > 0 => (pos + n - 1) % n,
                Key::Home if n > 0 => 0,
                Key::End if n > 0 => n - 1,
                _ => return false,
            };
            let next_key = payee_row_key(&nav_report.categories[cat_idx].payees[nav_order[target]].key);
            if virtualized {
                tx.scroll_into_view_in("expenses/page", "expenses/change/payees-scroll");
                tx.scroll_to_y("expenses/change/payees-scroll", (target as f32 * row_h - 120.0).max(0.0));
                tx.focus_when_shown(next_key, true);
            } else {
                tx.focus(next_key.clone(), true);
                tx.scroll_into_view_in("expenses/page", next_key);
            }
            true
        });
    r = if is_selected {
        r.fill(theme::selected(k))
    } else {
        r.hover_fill(k.c.hover).press_fill(k.c.pressed)
    };
    k.focus_ring(describe_row(r), 2.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn payee_list_el(
    s: &App,
    k: &Kit,
    report: &Rc<SpendingChanges>,
    cat_idx: usize,
    ordered_payees: &Rc<Vec<usize>>,
    selected_payee_key: Option<&str>,
    choice: Choice,
    unit: ChangeUnit,
    val_w: f32,
    row_h: f32,
) -> El {
    let cat = &report.categories[cat_idx];
    let sym = s.money_fmt();
    let selected_kit = theme::selected_inks(k);

    if ordered_payees.len() <= PAYEE_VIRTUAL_THRESHOLD {
        let mut rows = col()
            .key("expenses/change/payees")
            .w_full()
            .role("listbox")
            .label(format!("Payees in {}", cat.label));
        for pos in 0..ordered_payees.len() {
            let is_sel = selected_payee_key == Some(cat.payees[ordered_payees[pos]].key.as_str());
            rows = rows.child(payee_row_el(
                k, &selected_kit, report, cat_idx, ordered_payees, pos, is_sel, unit, sym, val_w, row_h, false,
            ));
        }
        return rows;
    }

    let count = ordered_payees.len();
    let version = hash_version((
        s.data_revision,
        s.today,
        choice,
        s.expenses.scope,
        &s.expenses.tags,
        cat.group,
        unit,
        selected_payee_key,
        s.hide_amounts,
        k.dark,
        row_h.to_bits(),
        val_w.to_bits(),
    ));
    let (r_key, o_key) = (report.clone(), ordered_payees.clone());
    let (r_row, o_row) = (report.clone(), ordered_payees.clone());
    let (kit, sel_kit) = (k.clone(), selected_kit);
    let sym_rc = Rc::new(sym.to_owned());
    let sel_owned = selected_payee_key.map(str::to_owned);
    let vrows = col()
        .key("expenses/change/payees")
        .w_full()
        .role("listbox")
        .label(format!("Payees in {}", cat.label))
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            count,
            row_h,
            move |_: &App, i| {
                o_key.get(i).map_or_else(
                    || Cow::Owned(format!("expenses/change/payee-empty-{i}")),
                    |&pi| Cow::Owned(payee_row_key(&r_key.categories[cat_idx].payees[pi].key)),
                )
            },
            move |_: &App, i| {
                if i >= o_row.len() {
                    return el().h(row_h);
                }
                let pk = &r_row.categories[cat_idx].payees[o_row[i]].key;
                let is_sel = sel_owned.as_deref() == Some(pk.as_str());
                payee_row_el(&kit, &sel_kit, &r_row, cat_idx, &o_row, i, is_sel, unit, sym_rc.as_fmt(), val_w, row_h, true)
            },
        )
        .virtual_rows_version(version);

    k.scroll_bar(
        col()
            .key("expenses/change/payees-scroll")
            .w_full()
            .h(280.0)
            .scroll(ScrollSpec::default())
            .child(vrows),
    )
}
