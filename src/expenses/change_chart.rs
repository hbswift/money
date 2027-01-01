//! Left column of Expenses › What changed?: `By category` heading with the `Amount | Percent`
//! switch, `Less` / `More` diverging bar chart around zero, and keyboard-navigable rows.

use std::rc::Rc;

use rune::{Align, Cursor, El, Key, KeyEvent, Mods, Tx, col, el, row, text};
use rune_kit::{Kit, SegmentedControl};

use crate::app::App;
use crate::instant::PickNow;
use crate::model::spending_change::{CategoryChange, ChangeGroup, ChangeUnit, SpendingChanges};
use crate::ui::layout::widest_figure;
use crate::ui::{MoneyText, describe_row, theme};

pub(super) fn group_key(group: ChangeGroup) -> String {
    match group {
        ChangeGroup::Utilities => "expenses/change/cat-utilities".to_owned(),
        ChangeGroup::Category(id) => format!("expenses/change/cat-{id}"),
    }
}

/// Formats a category or payee value string for the active unit (used for width measurement
/// and Percent mode display).
pub(super) fn value_words(diff: crate::model::Money, pct: crate::model::spending_change::PercentChange, unit: ChangeUnit, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    match unit {
        ChangeUnit::Amount => MoneyText::new(diff, sym).change().good_when_down().compact_if_huge().shown(),
        ChangeUnit::Percent => pct.short_label(diff),
    }
}

/// Renders the value cell in either Amount or Percent mode with gain/loss/muted colouring.
pub(super) fn value_el(
    k: &Kit,
    diff: crate::model::Money,
    pct: crate::model::spending_change::PercentChange,
    unit: ChangeUnit,
    sym: crate::model::MoneyFmt<'_>,
    style: rune::TextStyle,
    width: Option<f32>,
) -> El {
    match unit {
        ChangeUnit::Amount => {
            let m = MoneyText::new(diff, sym).change().good_when_down().compact_if_huge().style(style);
            match width {
                Some(w) => m.column(k, w).help(diff.format_signed(sym)),
                None => m.build(k).help(diff.format_signed(sym)),
            }
        }
        ChangeUnit::Percent => {
            if sym.is_hidden() {
                let el = text(crate::model::MASK)
                    .font(theme::tabular(style))
                    .color(k.c.text_muted)
                    .align(Align::End)
                    .single_line();
                return match width {
                    Some(w) => el.w(w),
                    None => el,
                };
            }
            let label = pct.short_label(diff);
            let ink = if diff.is_zero() {
                k.c.text_muted
            } else if diff.is_negative() {
                crate::ui::gain(k)
            } else {
                crate::ui::loss(k)
            };
            let help = pct.plain_reason().map_or_else(
                || diff.format_signed(sym),
                |reason| format!("{reason} ({})", diff.format_signed(sym)),
            );
            let el = text(label)
                .font(theme::tabular(style))
                .color(ink)
                .align(Align::End)
                .single_line()
                .help(help);
            match width {
                Some(w) => el.w(w),
                None => el,
            }
        }
    }
}

/// Renders the left-hand `By category` diverging bar chart.
#[allow(clippy::too_many_arguments)]
pub(super) fn category_chart(
    s: &App,
    k: &Kit,
    report: &SpendingChanges,
    ordered: &[usize],
    selected: Option<ChangeGroup>,
    stacked: bool,
    width: f32,
    layout: crate::ui::Layout,
) -> El {
    let unit = s.expenses.what_changed.unit;
    let sym = s.money_fmt();
    let labels = ["Amount", "Percent"];
    let unit_switch = SegmentedControl::new(&labels, Some(usize::from(unit == ChangeUnit::Percent)))
        .label("Change display unit")
        .width(Some(theme::segments_width(k, &labels)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.set_what_changed_unit(if i == 1 { ChangeUnit::Percent } else { ChangeUnit::Amount });
        })
        .build(&theme::segments(k))
        .key("expenses/change/unit");

    let head = row()
        .key("expenses/change/by-category-head")
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .items_center()
        .child(
            text("By category")
                .font(theme::SECTION_TITLE)
                .color(k.c.text_base)
                .role("heading")
                .grow(1.0)
                .single_line(),
        )
        .child(unit_switch);

    let val_style = k.ty.ui_medium;
    let val_w = ordered
        .iter()
        .map(|&i| {
            let c = &report.categories[i];
            widest_figure([value_words(c.diff, c.percent, unit, sym)], val_style)
        })
        .fold(76.0_f32, f32::max);

    let row_px = 8.0;
    let col_gap = 12.0;
    let name_w = if layout.roomy() {
        (width * 0.30).clamp(140.0, 280.0).floor()
    } else if width < 520.0 {
        (width * 0.28).clamp(88.0, 132.0).floor()
    } else {
        (width * 0.27).clamp(112.0, 168.0).floor()
    };

    let axis_head = row()
        .key("expenses/change/axis")
        .w_full()
        .px(row_px)
        .gap(col_gap)
        .items_center()
        .a11y_hidden()
        .child(el().w(name_w))
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .items_center()
                .child(
                    row()
                        .grow(1.0)
                        .w(0.0)
                        .justify_center()
                        .child(text("Less").font(k.ty.small).color(k.c.text_muted).single_line()),
                )
                .child(el().w(1.0))
                .child(
                    row()
                        .grow(1.0)
                        .w(0.0)
                        .justify_center()
                        .child(text("More").font(k.ty.small).color(k.c.text_muted).single_line()),
                ),
        )
        .child(el().w(val_w));

    let scale = report.bar_scale(unit);
    let nav_keys: Rc<Vec<String>> = Rc::new(
        ordered
            .iter()
            .map(|&i| group_key(report.categories[i].group))
            .collect(),
    );
    let selected_kit = theme::selected_inks(k);
    let row_h = layout.size(36.0, 44.0);

    let mut rows = col()
        .key("expenses/change/categories")
        .w_full()
        .role("listbox")
        .label("Spending change by category");

    for (pos, &i) in ordered.iter().enumerate() {
        let cat = &report.categories[i];
        let is_selected = selected == Some(cat.group);
        let row_k = if is_selected { &selected_kit } else { k };
        let frac = report.bar_fraction(cat, unit, scale);
        rows = rows.child(category_row(
            row_k,
            k,
            cat,
            unit,
            sym,
            selected,
            is_selected,
            stacked,
            frac,
            name_w,
            val_w,
            row_h,
            row_px,
            col_gap,
            pos,
            nav_keys.clone(),
        ));
    }

    let hint = text("Choose a category to see where the change came from.")
        .key("expenses/change/hint")
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap()
        .pt(8.0);

    col()
        .key("expenses/change/left")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(head)
        .child(axis_head)
        .child(rows)
        .child(hint)
}

#[allow(clippy::too_many_arguments)]
fn category_row(
    row_k: &Kit,
    base_k: &Kit,
    cat: &CategoryChange,
    unit: ChangeUnit,
    sym: crate::model::MoneyFmt<'_>,
    shown: Option<ChangeGroup>,
    is_selected: bool,
    stacked: bool,
    bar_frac: Option<f32>,
    name_w: f32,
    val_w: f32,
    row_h: f32,
    row_px: f32,
    col_gap: f32,
    nav_index: usize,
    nav_keys: Rc<Vec<String>>,
) -> El {
    let group = cat.group;
    let key = group_key(group);

    let bar_h = 8.0;
    let bars = if sym.is_hidden() {
        row()
            .grow(1.0)
            .w(0.0)
            .h_full()
            .min_w(0.0)
            .items_center()
            .a11y_hidden()
            .child(crate::ui::privacy::neutral_bar(base_k, bar_h))
    } else {
        let left_bar = (cat.diff.is_negative())
            .then_some(bar_frac)
            .flatten()
            .map(|f| el().w_frac(f).min_w(3.0).h(bar_h).radius(4.0).fill(crate::ui::gain(row_k)));
        let right_bar = (cat.diff.is_positive())
            .then_some(bar_frac)
            .flatten()
            .map(|f| el().w_frac(f).min_w(3.0).h(bar_h).radius(4.0).fill(crate::ui::loss(row_k)));
        row()
            .grow(1.0)
            .w(0.0)
            .h_full()
            .min_w(0.0)
            .items_center()
            .a11y_hidden()
            .child(row().grow(1.0).w(0.0).h_full().items_center().justify_end().children(left_bar))
            .child(el().w(1.0).h_full().fill(base_k.c.border_weak))
            .child(row().grow(1.0).w(0.0).h_full().items_center().justify_start().children(right_bar))
    };

    let pct_spoken = if sym.is_hidden() {
        crate::model::MASK.to_owned()
    } else {
        match cat.percent.plain_reason() {
            Some(reason) => reason.to_owned(),
            None => cat.percent.short_label(cat.diff),
        }
    };
    let spoken = format!(
        "{}, {}, {}, {} to {}",
        cat.label,
        cat.diff.format_signed(sym),
        pct_spoken,
        cat.prior.format(sym),
        cat.current.format(sym),
    );

    let name_el = text(cat.label.clone())
        .font(if is_selected { base_k.ty.ui_medium } else { base_k.ty.ui })
        .color(if is_selected { base_k.c.text_accent } else { base_k.c.text_base })
        .w(name_w)
        .single_line()
        .truncate()
        .help_when_truncated(cat.label.clone());

    let val = value_el(row_k, cat.diff, cat.percent, unit, sym, base_k.ty.ui_medium, Some(val_w));

    let mut r = row()
        .key(key)
        .w_full()
        .h(row_h)
        .px(row_px)
        .gap(col_gap)
        .items_center()
        .radius(8.0)
        .role("option")
        .a11y_selected(is_selected)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .label(spoken)
        .child(name_el)
        .child(bars)
        .child(val)
        .on_press(move |s: &mut App, tx: &mut Tx| s.select_what_changed_group(group, shown, stacked, tx))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            list_key_nav(ev, tx, nav_index, &nav_keys, |tx| s.select_what_changed_group(group, shown, stacked, tx))
        });

    r = if is_selected {
        r.fill(theme::selected(base_k))
    } else {
        r.hover_fill(base_k.c.hover).press_fill(base_k.c.pressed)
    };
    base_k.focus_ring(describe_row(r), 2.0, 1.0)
}

pub(super) fn list_key_nav(
    ev: &KeyEvent,
    tx: &mut Tx,
    index: usize,
    keys: &[String],
    activate: impl FnOnce(&mut Tx),
) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let next = match &ev.key {
        Key::Text(t) if t == " " => {
            activate(tx);
            return true;
        }
        Key::Down if !keys.is_empty() => &keys[(index + 1) % keys.len()],
        Key::Up if !keys.is_empty() => &keys[(index + keys.len() - 1) % keys.len()],
        Key::Home if !keys.is_empty() => &keys[0],
        Key::End if !keys.is_empty() => &keys[keys.len() - 1],
        _ => return false,
    };
    tx.focus(next.clone(), true);
    tx.scroll_into_view_in("expenses/page", next.clone());
    true
}
