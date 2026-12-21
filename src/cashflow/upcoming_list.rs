//! Lower table of Cash flow › Schedules: `Upcoming payments` with month & source filters,
//! Undo bar, virtual rows, moved-out references, and month-drill footer (windows 98, 101,
//! 103, 104, 116, 119).

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Select, SelectOption};

use super::income::{badge, source_ink, status_chip};
use super::months::note;
use super::receipt_form::date_short;
use crate::app::App;
use crate::model::schedules::{MovedOutRef, Occurrence};
use crate::model::{Date, Money, payees};
use crate::ui::{MoneyText, buttons, icons, theme};

/// Lower table: `Upcoming payments` with filters, Undo bar, virtual rows, and drill footer.
pub(super) fn upcoming_section(s: &App, k: &Kit, layer: &mut Vec<El>, order: &[String], compact: bool) -> El {
    let today = s.today;
    let tomorrow = today.checked_add_days(1).unwrap_or(today);

    // Filter selects are looking-only (usable even in a read-only newer book).
    let (month_sel, src_sel, src_names) = {
        let _looking = crate::ui::edits::looking();
        let this_month = today.first_of_month();
        let mut month_opts = vec![SelectOption::new("all", "All dates")];
        let mut preset_months: Vec<Date> = (0..=12).filter_map(|m| this_month.checked_shift_months(m, 1, false)).collect();
        if let Some(chosen) = s.cashflow.schedules_month
            && !preset_months.contains(&chosen)
        {
            preset_months.push(chosen);
            preset_months.sort_unstable();
        }
        for m in &preset_months {
            month_opts.push(SelectOption::new(format!("m:{}", m.iso()), format!("{} {}", m.month_long(), m.year())));
        }
        month_opts.push(SelectOption::new("choose", "Choose month\u{2026}"));
        let cur_month = s.cashflow.schedules_month.map_or_else(|| "all".into(), |m| format!("m:{}", m.iso()));
        let mut quiet = k.clone();
        quiet.c.text_base = k.c.text_muted;
        let month_sel = Select::options("cashflow/upcoming/month", &month_opts)
            .label("Payment month")
            .current(Some(&cur_month))
            .open_state(&s.cashflow.schedules_month_menu, |s: &mut App| &mut s.cashflow.schedules_month_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
                if id == "choose" {
                    s.open_choose_month();
                } else if id == "all" {
                    s.cashflow.schedules_month = None;
                    s.cashflow.schedules_drill = None;
                } else if let Some(iso) = id.strip_prefix("m:")
                    && let Some(d) = Date::parse_iso(iso)
                {
                    s.cashflow.schedules_month = Some(d.first_of_month());
                    if s.cashflow.schedules_drill.as_ref().is_some_and(|dr| dr.month != d.first_of_month()) {
                        s.cashflow.schedules_drill = None;
                    }
                }
            })
            .build(&quiet, layer);

        let mut src_names: Vec<String> = Vec::new();
        for sc in &s.data.income_schedules {
            let key = payees::key(&sc.source);
            if !key.is_empty() && !src_names.iter().any(|x| payees::key(x) == key) {
                src_names.push(sc.source.clone());
            }
        }
        let mut src_opts = vec![SelectOption::new("all", "All sources")];
        for name in &src_names {
            src_opts.push(SelectOption::new(format!("src:{}", payees::key(name)), name.clone()));
        }
        let cur_src = s.cashflow.schedules_source.as_ref().map_or_else(|| "all".into(), |key| format!("src:{key}"));
        let src_sel = Select::options("cashflow/upcoming/source", &src_opts)
            .label("Scheduled source")
            .current(Some(&cur_src))
            .open_state(&s.cashflow.schedules_source_menu, |s: &mut App| &mut s.cashflow.schedules_source_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
                s.cashflow.schedules_source = id.strip_prefix("src:").map(str::to_owned);
            })
            .build(&quiet, layer);
        (month_sel, src_sel, src_names)
    };

    let head = row()
        .key("cashflow/upcoming/heading")
        .focusable(true)
        .tab_index(-1)
        .w_full()
        .min_h(28.0)
        .gap(10.0)
        .items_center()
        .child(text("Upcoming payments").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(month_sel)
        .child(src_sel);

    let mut section = col().key("cashflow/upcoming").w_full().gap(10.0).child(head);

    // Undo strip (windows 103, 104).
    if let Some(undo) = &s.cashflow.schedules_undo {
        let mut actions_row = row().gap(6.0).items_center();
        if let Some(target_date) = undo.moved_to {
            let m = target_date.first_of_month();
            actions_row = actions_row.child(
                Button::new("Show payment")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        s.cashflow.schedules_month = Some(m);
                        s.cashflow.schedules_source = None;
                    })
                    .build(k)
                    .key("cashflow/upcoming/undo-show"),
            );
        }
        actions_row = actions_row.child(
            Button::new("Undo")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .disabled(crate::ui::edits::locked())
                .on_press(|s: &mut App, _: &mut Tx| s.undo_schedule_exception())
                .build(k)
                .key("cashflow/upcoming/undo"),
        );
        section = section.child(
            row()
                .key("cashflow/upcoming/undo-bar")
                .w_full()
                .gap(9.0)
                .px(if compact { 10.0 } else { 12.0 })
                .py(if compact { 6.0 } else { 8.0 })
                .items_center()
                .radius(10.0)
                .fill(theme::tint(k))
                .border(1.0, k.c.border_weak)
                .role("status")
                .child(icon(&icons::INFO, 15.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(undo.message.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(actions_row),
        );
    }

    // Compute date range for the lower list.
    let (range_from, range_to) = match s.cashflow.schedules_month {
        Some(m) => (m.max(tomorrow), m.last_of_month()),
        None => {
            let months_ahead = (s.cashflow.schedules_blocks + 1) as i64 * 12;
            let to = today
                .first_of_month()
                .checked_shift_months(months_ahead, 1, true)
                .unwrap_or_else(|| Date::new(9999, 12, 31).unwrap());
            (tomorrow, to)
        }
    };
    let src_filter = s.cashflow.schedules_source.as_deref();
    let mut items: Vec<Occurrence> = s
        .data
        .upcoming_payments(today, range_from, range_to)
        .into_iter()
        .filter(|o| src_filter.is_none_or(|k| payees::key(&o.source) == k))
        .collect();

    // Moved-out reference rows when viewing a specific month.
    let moved_out: Vec<MovedOutRef> = match s.cashflow.schedules_month {
        Some(m) => s
            .data
            .moved_out_of(today, m, m.last_of_month())
            .into_iter()
            .filter(|r| src_filter.is_none_or(|k| payees::key(&r.source) == k))
            .collect(),
        None => Vec::new(),
    };

    if items.is_empty() && moved_out.is_empty() {
        section = section.child(empty_filter_box(s, k, &src_names));
    } else {
        let ro = crate::ui::edits::locked();
        let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        let gap = if compact { 8.0 } else { 11.0 };
        let header = if compact {
            let mut h = row()
                .w_full()
                .h(29.0)
                .gap(gap)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(row().w(106.0).child(small("Date")))
                .child(row().grow(1.0).w(0.0).child(small("Source")))
                .child(row().w(91.0).justify_end().child(small("Amount")));
            if !ro {
                h = h.child(el().w(165.0));
            }
            h
        } else {
            let mut h = row()
                .w_full()
                .h(29.0)
                .gap(gap)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(row().w(117.0).child(small("Date")))
                .child(row().grow(1.0).w(0.0).child(small("Source")))
                .child(row().w(155.0).child(small("Change")))
                .child(row().w(130.0).child(small("Note")))
                .child(row().w(108.0).justify_end().child(small("Amount")));
            if !ro {
                h = h.child(el().w(165.0));
            }
            h
        };

        let any_details = compact && items.iter().any(|o| o.changed || o.skipped);
        let row_h = if compact { if any_details { 44.0 } else { 40.0 } } else { 44.0 };
        let occs = std::rc::Rc::new(std::mem::take(&mut items));
        let (occs_k, occs_r, kit, ord) = (occs.clone(), occs.clone(), k.clone(), std::rc::Rc::new(order.to_vec()));
        let vrows = col().key("cashflow/upcoming/rows").w_full().growth(rune::GrowthSpec::default()).virtual_rows(
            occs.len(),
            row_h,
            move |_: &App, i| {
                occs_k.get(i).map_or_else(
                    || format!("cashflow/upcoming/row-{i}"),
                    |o| format!("cashflow/upcoming/row-{}-{}", o.schedule, o.nominal.iso()),
                ).into()
            },
            move |s: &App, i| match occs_r.get(i) {
                Some(o) => upcoming_row(s, &kit, &ord, o, compact, row_h, gap, ro),
                None => el().h(row_h),
            },
        );
        let has_banner = s.read_only()
            || s.cashflow.schedules_undo.is_some()
            || s.cashflow.recorded_notice.as_ref().is_some_and(|n| !n.is_empty(&s.data));
        let max_vis = if compact { 4 } else if has_banner { 6 } else { 7 };
        let list_h = row_h * occs.len().min(max_vis) as f32;
        let mut tbl = col().w_full().role("table").label("Upcoming payments").child(header);
        if occs.len() > max_vis {
            tbl = tbl.child(el().key("cashflow/upcoming/scroll").w_full().h(list_h).scroll(rune::ScrollSpec::default()).child(vrows));
        } else if !occs.is_empty() {
            tbl = tbl.child(el().w_full().h(list_h).child(vrows));
        }
        for mv in &moved_out {
            tbl = tbl.child(moved_out_row(s, k, order, mv, compact, gap));
        }
        section = section.child(tbl);

        // Month drill footer or monthly subtotal (windows 101, 103, 104).
        if let Some(m) = s.cashflow.schedules_month {
            let sum: Money = occs.iter().filter(|o| !o.skipped).map(|o| o.amount).sum();
            let mut foot = row().key("cashflow/upcoming/month-footer").w_full().pt(4.0).gap(12.0).items_center();
            if s.cashflow.schedules_drill.is_some() {
                let back = row()
                    .key("cashflow/upcoming/back-ahead")
                    .gap(4.0)
                    .items_center()
                    .role("link")
                    .label("Next 12 months")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .radius(6.0)
                    .hover_fill(k.c.hover)
                    .on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| s.return_to_ahead(tx)))
                    .child(icon(&icons::CHEVRON_LEFT, 13.0).color(k.c.text_accent))
                    .child(text("Next 12 months").font(k.ty.ui_medium).color(k.c.text_accent).single_line());
                foot = foot.child(k.focus_ring(back, 2.0, 2.0));
            }
            foot = foot
                .child(el().grow(1.0))
                .child(text(format!("{} income", m.month_long())).font(k.ty.ui).color(k.c.text_muted))
                .child(MoneyText::new(sum, s.symbol()).style(theme::tabular(k.ty.ui_medium)).build(k));
            section = section.child(foot);
        } else {
            let after = range_to.checked_add_days(1);
            let has_more = after.is_some_and(|next| {
                s.data.income_schedules.iter().any(|sc| {
                    src_filter.is_none_or(|k| payees::key(&sc.source) == k)
                        && (sc.next_nominal_date(next).is_some()
                            || sc.exceptions.iter().any(|e| !e.skipped && e.effective_date() >= next))
                })
            });
            let footer_words = if s.read_only() {
                "This book is read-only. No scheduled payments will be recorded."
            } else {
                "Money records payments in Income when they\u{2019}re due. Change or skip one here before it\u{2019}s recorded."
            };
            if has_more {
                let _looking = crate::ui::edits::looking();
                let more = buttons::section_action("Show more")
                    .on_press(|s: &mut App, _: &mut Tx| s.cashflow.schedules_blocks += 1)
                    .build(k)
                    .key("cashflow/upcoming/show-more");
                section = section.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .items_center()
                        .child(row().grow(1.0).w(0.0).child(note(k, footer_words)))
                        .child(more),
                );
            } else {
                section = section.child(note(k, footer_words));
            }
        }
    }

    section
}

#[allow(clippy::too_many_arguments)]
fn upcoming_row(s: &App, k: &Kit, order: &[String], o: &Occurrence, compact: bool, row_h: f32, gap: f32, ro: bool) -> El {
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
        MoneyText::new(o.amount, sym).style(theme::tabular(k.ty.ui_medium)).build(k)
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
            .label(format!("Change {} payment on {}\u{2026}", o.source, o.date.short()));
        let skip = Button::new("Skip once")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App, _: &mut Tx| s.toggle_skip_occurrence(sid, nominal, true))
            .build(k)
            .key(format!("cashflow/upcoming/skip-{sid}-{}", nominal.iso()))
            .label(format!("Skip {} on {}", o.source, o.date.short()));
        Some(row().w(165.0).gap(4.0).justify_end().items_center().child(change).child(skip))
    };

    let mut line = row()
        .key(format!("cashflow/upcoming/row-{sid}-{}", nominal.iso()))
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
            .child(row().grow(1.0).w(0.0).min_w(0.0).gap(9.0).items_center().child(badge(k, ink, &o.source)).child(name_row))
            .child(row().w(155.0).child(text(change_desc).font(k.ty.small).color(k.c.text_muted).single_line().truncate()))
            .child(row().w(130.0).child(text(note_str).font(k.ty.ui).color(k.c.text_muted).single_line().truncate()))
            .child(row().w(108.0).justify_end().child(amount_el))
            .children(actions_el);
    }
    line
}

fn moved_out_row(s: &App, k: &Kit, order: &[String], mv: &MovedOutRef, compact: bool, gap: f32) -> El {
    let ink = source_ink(order, k, &mv.source);
    let target_month = mv.moved_to.first_of_month();
    let link = buttons::link(
        k,
        &format!("cashflow/upcoming/moved-{}-{}", mv.schedule, mv.nominal.iso()),
        format!("Moved to {}", date_short(mv.moved_to, s.today)),
        move |s: &mut App, _: &mut Tx| {
            s.cashflow.schedules_month = Some(target_month);
            s.cashflow.schedules_source = None;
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
                .gap(8.0)
                .items_center()
                .child(badge(k, ink, &mv.source))
                .child(text(mv.source.clone()).font(k.ty.ui).color(k.c.text_muted)),
        )
        .child(link)
}

/// Window 119: Empty filtered upcoming list.
fn empty_filter_box(s: &App, k: &Kit, src_names: &[String]) -> El {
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
    if src_name.is_some() {
        actions = actions.child(
            buttons::section_action("Show all sources")
                .on_press(|s: &mut App, _: &mut Tx| s.cashflow.schedules_source = None)
                .build(k)
                .key("cashflow/upcoming/show-all-sources"),
        );
    } else if s.cashflow.schedules_month.is_some() {
        actions = actions.child(
            buttons::section_action("Show all dates")
                .on_press(|s: &mut App, _: &mut Tx| {
                    s.cashflow.schedules_month = None;
                    s.cashflow.schedules_drill = None;
                })
                .build(k)
                .key("cashflow/upcoming/show-all-dates"),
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
