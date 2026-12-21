//! Lower table of Cash flow › Schedules: `Upcoming payments` with month & source filters,
//! Undo bar, virtual rows, moved-out references, and month-drill footer (windows 98, 101,
//! 103, 104, 116, 119).

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Select, SelectOption};

use super::months::note;
use super::upcoming_rows::{empty_filter_box, moved_out_row, upcoming_row};
use crate::app::App;
use crate::model::schedules::{MovedOutRef, Occurrence, ScheduleStatus};
use crate::model::{Date, Money, payees};
use crate::ui::{MoneyText, buttons, icons, theme};

fn upcoming_row_height(items: &[Occurrence], compact: bool) -> f32 {
    let any_details = compact && items.iter().any(|o| o.changed || o.skipped);
    if compact && !any_details { 40.0 } else { 44.0 }
}

fn upcoming_max_visible(s: &App, compact: bool) -> usize {
    let has_banner = s.read_only()
        || s.cashflow.schedules_undo.is_some()
        || s.cashflow.recorded_notice.as_ref().is_some_and(|n| !n.is_empty(&s.data));
    if compact { 4 } else if has_banner { 6 } else { 7 }
}

impl App {
    /// Upcoming payments on every date (a month drill's way back goes with its month).
    pub fn show_all_schedule_dates(&mut self) {
        self.cashflow.schedules_month = None;
        self.cashflow.schedules_drill = None;
    }

    /// Upcoming payments from every source.
    pub fn show_all_schedule_sources(&mut self) {
        self.cashflow.schedules_source = None;
    }

    /// Opens `month` in Upcoming payments (clearing any source filter), scrolls the
    /// virtualized list so `(schedule, nominal)` is centered and mounted, and focuses the row.
    pub fn reveal_upcoming_payment(
        &mut self,
        month: Date,
        schedule: crate::model::IncomeScheduleId,
        nominal: Date,
        compact: bool,
        tx: &mut Tx,
    ) {
        let month = month.first_of_month();
        self.cashflow.schedules_month = Some(month);
        self.cashflow.schedules_source = None;
        if self.cashflow.schedules_drill.as_ref().is_some_and(|dr| dr.month != month) {
            self.cashflow.schedules_drill = None;
            self.land_switch(tx);
        }
        let tomorrow = self.today.checked_add_days(1).unwrap_or(self.today);
        let items = self.data.upcoming_payments(self.today, month.max(tomorrow), month.last_of_month());
        let row_key = format!("cashflow/upcoming/row-{schedule}-{}", nominal.iso());
        if let Some(idx) = items.iter().position(|o| o.schedule == schedule && o.nominal == nominal) {
            let row_h = upcoming_row_height(&items, compact);
            let max_vis = upcoming_max_visible(self, compact);
            let view_h = row_h * items.len().min(max_vis) as f32;
            let y = (idx as f32 * row_h - (view_h - row_h) * 0.5).max(0.0);
            tx.scroll_to_y("cashflow/upcoming/scroll", y);
        }
        tx.scroll_center_in_instant("cashflow/page", row_key.clone());
        tx.focus_when_shown(row_key, false);
    }
}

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
            .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
                if id == "choose" {
                    s.open_choose_month();
                } else if id == "all" {
                    let had_drill = s.cashflow.schedules_drill.is_some();
                    s.show_all_schedule_dates();
                    if had_drill {
                        s.land_switch(tx);
                    }
                } else if let Some(iso) = id.strip_prefix("m:")
                    && let Some(d) = Date::parse_iso(iso)
                {
                    s.cashflow.schedules_month = Some(d.first_of_month());
                    if s.cashflow.schedules_drill.as_ref().is_some_and(|dr| dr.month != d.first_of_month()) {
                        s.cashflow.schedules_drill = None;
                        s.land_switch(tx);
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
            let sid = undo.schedule;
            let nominal = undo.nominal;
            actions_row = actions_row.child(
                Button::new("Show payment")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Small)
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        s.reveal_upcoming_payment(m, sid, nominal, compact, tx);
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

    let dup_ids = s.data.duplicate_schedule_ids();
    let has_more = s.cashflow.schedules_month.is_none()
        && s.data.income_schedules.iter().any(|sc| {
            !dup_ids.contains(&sc.id)
                && sc.is_valid()
                && src_filter.is_none_or(|k| payees::key(&sc.source) == k)
                && matches!(sc.status(range_to), ScheduleStatus::Next(_) | ScheduleStatus::AllSkipped)
        });

    if items.is_empty() && moved_out.is_empty() {
        section = section.child(empty_filter_box(s, k, &src_names, has_more));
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
                h = h.child(el().w(172.0));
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
                h = h.child(el().w(172.0));
            }
            h
        };

        let row_h = upcoming_row_height(&items, compact);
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
        let max_vis = upcoming_max_visible(s, compact);
        let list_h = row_h * occs.len().min(max_vis) as f32;
        let mut tbl = col().w_full().role("table").label("Upcoming payments").child(header);
        if !occs.is_empty() {
            tbl = tbl.child(k.scroll_bar(
                col()
                    .key("cashflow/upcoming/scroll")
                    .w_full()
                    .h(list_h)
                    .scroll(rune::ScrollSpec::default())
                    .child(vrows),
            ));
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
