//! Row and empty-state builders for Cash flow › Schedules' `Upcoming payments` table.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::income::{badge, source_ink, status_chip};
use super::receipt_form::date_short;
use crate::app::App;
use crate::model::payees;
use crate::model::schedules::{MovedOutRef, Occurrence};
use crate::ui::{MoneyText, buttons, theme};

#[allow(clippy::too_many_arguments)]
pub(super) fn upcoming_row(
    s: &App,
    k: &Kit,
    order: &[String],
    o: &Occurrence,
    compact: bool,
    row_h: f32,
    gap: f32,
    ro: bool,
) -> El {
    let sym = s.symbol();
    let ink = source_ink(order, k, &o.source);
    let sid = o.schedule;
    let nominal = o.nominal;
    let change_desc = if o.skipped {
        if compact { "Excluded".to_owned() } else { "Excluded from income".to_owned() }
    } else if o.changed {
        let mut parts = Vec::new();
        if o.date != o.nominal {
            if o.date.first_of_month() != o.nominal.first_of_month() {
                parts.push(format!("Moved from {}", date_short(o.nominal, s.today)));
            } else {
                parts.push(format!("Was {}", date_short(o.nominal, s.today)));
            }
        }
        if o.amount != o.base_amount {
            if parts.is_empty() {
                parts.push(format!("Was {}", o.base_amount.format(sym)));
            } else {
                parts.push(o.base_amount.format(sym));
            }
        }
        if parts.is_empty() { "\u{2014}".to_owned() } else { parts.join(" \u{b7} ") }
    } else {
        "\u{2014}".to_owned()
    };

    let mut name_row = row()
        .min_w(0.0)
        .gap(7.0)
        .items_center()
        .child(text(o.source.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0));
    if o.skipped {
        name_row = name_row.child(status_chip(k, "Skipped"));
    } else if o.changed {
        name_row = name_row.child(status_chip(k, "Changed"));
    }

    let amount_el = if o.skipped {
        let amt = text(o.amount.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).single_line();
        row()
            .items_center()
            .child(amt)
            .child(el().absolute(0.0, 9.0).w_full().h(1.0).fill(k.c.text_muted).a11y_hidden())
    } else {
        MoneyText::new(o.amount, sym).compact_if_huge().style(theme::tabular(k.ty.ui_medium)).build(k)
    };

    let actions_el = if ro {
        None
    } else if o.skipped {
        let restore = Button::new("Restore")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App, _: &mut Tx| s.toggle_skip_occurrence(sid, nominal, false))
            .build(k)
            .key(format!("cashflow/upcoming/restore-{sid}-{}", nominal.iso()))
            .label(format!("Restore {} on {}", o.source, o.date.short()));
        Some(row().w(165.0).justify_end().child(restore))
    } else {
        let mut accent = k.clone();
        accent.c.text_base = k.c.text_accent;
        let change = Button::new("Change\u{2026}")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_change_payment(sid, nominal, tx))
            .build(&accent)
            .key(format!("cashflow/upcoming/change-{sid}-{}", nominal.iso()))
            .label(format!("Change {} on {}", o.source, o.date.short()));
        let skip = Button::new("Skip once")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App, _: &mut Tx| s.toggle_skip_occurrence(sid, nominal, true))
            .build(k)
            .key(format!("cashflow/upcoming/skip-{sid}-{}", nominal.iso()))
            .label(format!("Skip {} on {}", o.source, o.date.short()));
        Some(row().w(165.0).gap(4.0).justify_end().items_center().child(change).child(skip))
    };

    let row_a11y = if o.skipped {
        format!("{}, {}, {}, Skipped", o.source, o.date.short(), o.amount.format(sym))
    } else {
        format!("{}, {}, {}", o.source, o.date.short(), o.amount.format(sym))
    };
    let mut line = row()
        .key(format!("cashflow/upcoming/row-{sid}-{}", nominal.iso()))
        .label(row_a11y)
        .focusable(true)
        .tab_index(-1)
        .w_full()
        .h(row_h)
        .gap(gap)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
    if !o.note.is_empty() && compact {
        line = line.help(o.note.clone());
    }
    if compact {
        let mut src_col = col().grow(1.0).w(0.0).min_w(0.0).child(name_row);
        if o.skipped || (o.changed && change_desc != "\u{2014}") {
            src_col = src_col.child(text(change_desc).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
        }
        line = line
            .child(row().w(106.0).child(text(o.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center().child(badge(k, ink, &o.source)).child(src_col))
            .child(row().w(91.0).justify_end().child(amount_el))
            .children(actions_el);
    } else {
        let note_str = if o.note.is_empty() { "\u{2014}".to_owned() } else { o.note.clone() };
        line = line
            .child(row().w(117.0).child(text(o.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .gap(9.0)
                    .items_center()
                    .child(badge(k, ink, &o.source))
                    .child(name_row.grow(1.0).w(0.0).min_w(0.0)),
            )
            .child(row().w(155.0).child(text(change_desc).font(k.ty.small).color(k.c.text_muted).single_line().truncate()))
            .child(row().w(130.0).child(text(note_str).font(k.ty.ui).color(k.c.text_muted).single_line().truncate()))
            .child(row().w(108.0).justify_end().child(amount_el))
            .children(actions_el);
    }
    line
}

pub(super) fn moved_out_row(s: &App, k: &Kit, order: &[String], mv: &MovedOutRef, compact: bool, gap: f32) -> El {
    let ink = source_ink(order, k, &mv.source);
    let target_month = mv.moved_to.first_of_month();
    let sid = mv.schedule;
    let nominal = mv.nominal;
    let link = buttons::link(
        k,
        &format!("cashflow/upcoming/moved-{sid}-{}", nominal.iso()),
        format!("Moved to {}", date_short(mv.moved_to, s.today)),
        move |s: &mut App, tx: &mut Tx| {
            s.reveal_upcoming_payment(target_month, sid, nominal, compact, tx);
        },
    );
    row()
        .key(format!("cashflow/upcoming/moved-row-{}-{}", mv.schedule, mv.nominal.iso()))
        .w_full()
        .h(if compact { 42.0 } else { 44.0 })
        .gap(gap)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(row().w(if compact { 106.0 } else { 117.0 }).child(text(mv.nominal.short()).font(k.ty.ui).color(k.c.text_muted)))
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(8.0)
                .items_center()
                .child(badge(k, ink, &mv.source))
                .child(text(mv.source.clone()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0)),
        )
        .child(link)
}

/// Window 119: Empty filtered upcoming list (or distant first payment in All dates).
pub(super) fn empty_filter_box(s: &App, k: &Kit, src_names: &[String], has_more: bool) -> El {
    let month_words = s
        .cashflow
        .schedules_month
        .map(|m| format!("{} {}", m.month_long(), m.year()))
        .unwrap_or_else(|| "these dates".into());
    let src_name = s
        .cashflow
        .schedules_source
        .as_deref()
        .and_then(|key| src_names.iter().find(|n| payees::key(n) == key))
        .cloned();
    let title = match &src_name {
        Some(name) => format!("No payments from {name} in {month_words}"),
        None => format!("No payments in {month_words}"),
    };
    let end_note = match (&src_name, s.cashflow.schedules_month) {
        (Some(name), Some(m)) => {
            let key = payees::key(name);
            let matching: Vec<_> = s.data.income_schedules.iter().filter(|sc| payees::key(&sc.source) == key).collect();
            if matching.len() == 1
                && let Some(end) = matching[0].end_date
                && end < m
            {
                Some(format!("{name}\u{2019}s schedule ends on {}.", end.short()))
            } else {
                None
            }
        }
        _ => None,
    };
    let mut actions = row().gap(10.0).items_center().pt(4.0);
    if s.cashflow.schedules_source.is_some() {
        let _looking = crate::ui::edits::looking();
        actions = actions.child(
            buttons::section_action("Show all sources")
                .on_press(|s: &mut App, _: &mut Tx| s.cashflow.schedules_source = None)
                .build(k)
                .key("cashflow/upcoming/show-all-sources"),
        );
    } else if s.cashflow.schedules_month.is_some() {
        let _looking = crate::ui::edits::looking();
        actions = actions.child(
            buttons::section_action("Show all dates")
                .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| {
                    s.cashflow.schedules_month = None;
                    s.cashflow.schedules_drill = None;
                }))
                .build(k)
                .key("cashflow/upcoming/show-all-dates"),
        );
    }
    if s.cashflow.schedules_month.is_none() && has_more {
        let _looking = crate::ui::edits::looking();
        actions = actions.child(
            buttons::section_action("Show more")
                .on_press(|s: &mut App, _: &mut Tx| s.cashflow.schedules_blocks += 1)
                .build(k)
                .key("cashflow/upcoming/show-more"),
        );
    }
    if s.cashflow.schedules_drill.is_some() {
        actions = actions.child(buttons::link(
            k,
            "cashflow/upcoming/empty-back-ahead",
            "Next 12 months".into(),
            crate::instant::switching(|s: &mut App, tx: &mut Tx| s.return_to_ahead(tx)),
        ));
    }
    col()
        .key("cashflow/upcoming/empty-filter")
        .w_full()
        .py(32.0)
        .gap(6.0)
        .items_center()
        .border_sides([1.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base))
        .children(end_note.map(|n| text(n).font(k.ty.small).color(k.c.text_muted)))
        .child(actions)
}
