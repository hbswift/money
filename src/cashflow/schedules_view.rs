//! Cash flow's Schedules view (windows 82, 89, 98, 101, 103, 104, 114, 115, 116, 119).
//!
//! Upper table: saved income schedules in stable creation order (`Income schedules`).
//! Lower table: virtualized upcoming payments with month & source filters, single-payment
//! Change / Skip once / Restore, Undo strip, moved-out references, and month-drill footer.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::income::{badge, source_ink, source_order};
use super::months::note;
use super::receipt_form::date_short;
use super::upcoming_list::upcoming_section;
use crate::app::{App, Route};
use crate::model::schedules::{ExceptionUndo, IncomeSchedule, PayLinkStatus, ScheduleStatus};
use crate::model::{Date, IncomeScheduleId};
use crate::ui::{EmptyState, MoneyText, buttons, icons, theme};

pub use super::payment_dialog::{ChangePaymentForm, ChooseMonthForm};

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    super::payment_dialog::dialogs(s, k, layer);
}

impl App {
    /// Every income schedule has ended: Schedules shows that in place of Upcoming payments and
    /// its filters.
    pub fn schedules_ended(&self) -> bool {
        let all = &self.data.income_schedules;
        !all.is_empty() && all.iter().all(|sc| sc.status(self.today) == ScheduleStatus::Ended)
    }

    /// Skips or restores a single future occurrence (window 104).
    pub fn toggle_skip_occurrence(&mut self, id: IncomeScheduleId, nominal: Date, skip: bool) {
        if self.read_only() {
            return;
        }
        let today = self.today;
        let Some(sc) = self.data.income_schedule(id).cloned() else { return };
        let eff = sc.exception(nominal).map_or(nominal, |e| e.effective_date());
        if eff <= today {
            return;
        }
        if !skip && sc.has_date_collision(today, nominal, eff) {
            return;
        }
        let prev = self.edit(|d| d.set_occurrence_skipped(id, nominal, skip));
        if skip && let Some(previous) = prev {
            self.cashflow.schedules_undo = Some(ExceptionUndo {
                schedule: id,
                nominal,
                previous,
                message: format!("Skipped {}\u{2019}s {} payment.", sc.source, date_short(eff, today)),
                moved_to: None,
            });
        } else {
            self.cashflow.schedules_undo = None;
        }
    }

    /// Reverses the most recent single-payment change or skip while its date is still future.
    pub fn undo_schedule_exception(&mut self) {
        if self.read_only() {
            return;
        }
        let Some(undo) = self.cashflow.schedules_undo.take() else { return };
        let today = self.today;
        self.edit(|d| d.undo_occurrence_exception(&undo, today));
    }

    /// Drills from a Next 12 months row into Schedules filtered to that month (window 101).
    pub fn drill_schedules_month(&mut self, month: Date, tx: &mut Tx) {
        if self.cashflow.ahead_draft_dirty {
            self.commit_ahead_spending();
        }
        let prev_month = self.cashflow.schedules_month;
        let prev_source = self.cashflow.schedules_source.clone();
        let ahead_page = self.cashflow.ahead_page;
        self.cashflow.schedules_drill = Some(super::SchedulesDrill {
            month,
            prev_month,
            prev_source,
            ahead_page,
        });
        self.cashflow.schedules_month = Some(month);
        self.cashflow.schedules_source = None;
        self.cashflow.schedules_undo = None;
        self.cashflow.ahead_focus_month = Some(month);
        self.cashflow.view = super::View::Schedules;
        tx.focus_when_shown("cashflow/upcoming/heading", false);
    }

    /// Returns from a month drill back to Next 12 months, restoring prior Schedules filters
    /// and Next 12 months' page, trial, and row focus.
    pub fn return_to_ahead(&mut self, tx: &mut Tx) {
        let mut focus_month = self.cashflow.ahead_focus_month;
        if let Some(d) = self.cashflow.schedules_drill.take() {
            self.cashflow.schedules_month = d.prev_month;
            self.cashflow.schedules_source = d.prev_source;
            self.cashflow.ahead_page = d.ahead_page;
            focus_month = Some(d.month);
        }
        self.prune_schedules_source_filter();
        self.cashflow.schedules_undo = None;
        self.cashflow.view = super::View::Next12Months;
        if let Some(m) = focus_month {
            tx.focus_when_shown(format!("cashflow/ahead/month-{}", m.iso()), false);
        }
    }
}

pub fn page(s: &App, k: &Kit, layer: &mut Vec<El>, compact: bool) -> Vec<El> {
    if s.data.income_schedules.is_empty() {
        return empty_schedules(s, k);
    }
    let order = source_order(s);
    let mut out = Vec::new();
    out.push(schedules_section(s, k, &order, compact));

    // Pending duplicate matches held on return.
    let pending = s.data.all_pending_matches().len();
    if pending > 0 && !s.read_only() {
        let words = if pending == 1 {
            "1 scheduled payment may already be in Income.".to_owned()
        } else {
            format!("{pending} scheduled payments may already be in Income.")
        };
        out.push(
            crate::ui::Banner::Info.row(k, compact).key("cashflow/schedules/pending")
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(
                    Button::new("Review")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Small)
                        .on_press(|s: &mut App, _: &mut Tx| s.open_pending_match_review())
                        .build(k)
                        .key("cashflow/schedules/pending-review"),
                ),
        );
    }

    // Check whether all schedules have ended (window 115).
    if s.schedules_ended() {
        out.push(ended_empty_state(s, k));
        return out;
    }

    out.push(upcoming_section(s, k, layer, &order, compact));
    out
}

/// Window 82 & 114: No income schedules yet.
fn empty_schedules(s: &App, k: &Kit) -> Vec<El> {
    let empty = EmptyState::new(
        "No income schedules yet",
        "Choose a first date and how often you\u{2019}re paid. Money will record each payment in Income, even if it hasn\u{2019}t arrived.",
    )
    .icon(&icons::CALENDAR)
    .action_icon(&icons::PLUS)
    .action("cashflow/schedules/empty-new", "New schedule", |s: &mut App, tx: &mut Tx| s.open_new_schedule(tx))
    // Opened from a month of Next 12 months whose last schedule was then deleted: the way back.
    .below(s.cashflow.schedules_drill.is_some().then(|| super::upcoming_list::back_to_ahead(k)))
    .build(k)
    .key("cashflow/schedules/empty");

    let mut out = vec![empty];
    if !s.data.pay.people.is_empty() {
        let sym = s.money_fmt();
        let mut btns = row().w_full().gap(12.0).flex_wrap();
        for p in &s.data.pay.people {
            let pid = p.id;
            let amt = s.data.payday_take_home(p, s.today).filter(|m| m.is_positive());
            let label = match amt {
                Some(m) => format!("{} \u{b7} {}", p.name, m.format(sym)),
                None if sym.is_hidden() => format!("{} \u{b7} {}", p.name, crate::model::MASK),
                None => p.name.clone(),
            };
            let mut b = Button::new(label)
                .variant(ButtonVariant::Neutral)
                .icon(&icons::PLUS)
                .disabled((amt.is_none() && !sym.is_hidden()) || crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_new_schedule_from_pay(pid, tx))
                .build(k)
                .key(format!("cashflow/schedules/from-pay-{pid}"));
            if amt.is_none() && !sym.is_hidden() {
                b = b.append_control_description("No positive take-home amount is available. Enter an amount yourself.");
            }
            btns = btns.child(b);
        }
        let open_pay = buttons::link(k, "cashflow/schedules/open-pay", "Open Pay".into(), crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.route = Route::Pay;
        }));
        out.push(
            col()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .w_full()
                        .min_h(28.0)
                        .gap(8.0)
                        .items_center()
                        .child(text("Start from Pay").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
                        .child(open_pay),
                )
                .child(text("Copy the take-home amount and frequency. Money will let you know if Pay changes, without updating the schedule automatically.").font(k.ty.ui).color(k.c.text_muted).wrap())
                .child(btns.pt(4.0)),
        );
    } else {
        out.push(note(k, "You can change or skip any future payment before its date arrives."));
    }
    out
}

/// Window 115: All schedules ended.
fn ended_empty_state(s: &App, k: &Kit) -> El {
    let msg = if s.data.income_schedules.len() == 1 {
        let sc = &s.data.income_schedules[0];
        match sc.end_date {
            Some(ed) => format!("{}\u{2019}s schedule ended on {}. The payments you already recorded are still in Income.", sc.source, date_short(ed, s.today)),
            None => format!("{}\u{2019}s schedule has ended. Earlier payments are still in Income.", sc.source),
        }
    } else {
        "These schedules have ended. Earlier payments are still in Income.".to_owned()
    };
    let link = buttons::link(k, "cashflow/schedules/view-income", "View income".into(), crate::instant::switching(|s: &mut App, _: &mut Tx| {
        s.set_cashflow_view(super::View::Income);
    }));
    col()
        .key("cashflow/schedules/ended")
        .w_full()
        .py(32.0)
        .px(24.0)
        .gap(8.0)
        .items_center()
        .radius(16.0)
        .border(1.0, k.c.border_weak)
        .child(row().size(32.0, 32.0).radius(8.0).center().fill(theme::tint(k)).child(icon(&icons::CALENDAR, 16.0).color(k.c.icon_muted)))
        .child(text("No upcoming payments").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(msg).font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(link.pt(4.0))
        // Opened from a month of Next 12 months whose schedules were then ended: the way back.
        .children(s.cashflow.schedules_drill.is_some().then(|| super::upcoming_list::back_to_ahead(k)))
}

/// Upper table: `Income schedules`.
fn schedules_section(s: &App, k: &Kit, order: &[String], compact: bool) -> El {
    let count = s.data.income_schedules.len();
    let count_str = if count == 1 { "1 schedule".to_owned() } else { format!("{count} schedules") };
    let mut head = row()
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .items_center()
        .child(text("Income schedules").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(count_str).font(k.ty.ui).color(k.c.text_muted))
        .child(el().grow(1.0));
    if !s.data.pay.people.is_empty() {
        head = head.child(buttons::link(
            k,
            "cashflow/schedules/open-pay",
            "Open Pay".into(),
            crate::instant::switching(|s: &mut App, _: &mut Tx| {
                s.route = Route::Pay;
            }),
        ));
    }

    let dup_ids = std::rc::Rc::new(s.data.duplicate_schedule_ids());
    let any_pay_changed = s
        .data
        .income_schedules
        .iter()
        .any(|sc| !dup_ids.contains(&sc.id) && s.data.schedule_pay_change(sc, s.today).is_some());

    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let gap = if compact { 8.0 } else { 12.0 };
    let tail_w = if any_pay_changed {
        if compact { 80.0 } else { 88.0 }
    } else {
        12.0
    };
    let header = if compact {
        row()
            .w_full()
            .h(32.0)
            .gap(gap)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(1.0).w(0.0).child(small("Source")))
            .child(row().w(if any_pay_changed { 98.0 } else { 115.0 }).child(small("Next payment")))
            .child(row().w(if any_pay_changed { 94.0 } else { 110.0 }).child(small("End date")))
            .child(row().w(if any_pay_changed { 98.0 } else { 108.0 }).justify_end().child(small("Amount")))
            .child(el().w(tail_w))
    } else {
        row()
            .w_full()
            .h(32.0)
            .gap(gap)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(1.25).w(0.0).child(small("Source")))
            .child(row().grow(1.15).w(0.0).child(small("Frequency")))
            .child(row().grow(1.0).w(0.0).child(small("Next payment")))
            .child(row().grow(1.0).w(0.0).child(small("End date")))
            .child(row().w(124.0).justify_end().child(small("Amount")))
            .child(el().w(tail_w))
    };

    let row_h = if any_pay_changed {
        if compact { 72.0 } else { 60.0 }
    } else if compact {
        44.0
    } else {
        48.0
    };
    let n_sched = s.data.income_schedules.len();
    let ids: std::rc::Rc<Vec<IncomeScheduleId>> = std::rc::Rc::new(s.data.income_schedules.iter().map(|sc| sc.id).collect());
    let (keys, dups_k, dups_r, kit, ord) = (
        ids.clone(),
        dup_ids.clone(),
        dup_ids,
        k.clone(),
        std::rc::Rc::new(order.to_vec()),
    );
    let rows_el = col().key("cashflow/schedules/rows").w_full().growth(rune::GrowthSpec::default()).virtual_rows(
        n_sched,
        row_h,
        move |_: &App, i| {
            keys.get(i).map_or_else(
                || format!("cashflow/schedules/r-{i}"),
                |id| {
                    if dups_k.contains(id) {
                        format!("cashflow/schedules/row-dup-{i}-{id}")
                    } else {
                        format!("cashflow/schedules/row-{id}")
                    }
                },
            ).into()
        },
        move |s: &App, i| match s.data.income_schedules.get(i) {
            Some(sc) => {
                let is_dup = dups_r.contains(&sc.id);
                schedule_row(s, &kit, &ord, sc, i, is_dup, compact, any_pay_changed, row_h, gap, tail_w)
            }
            None => el().h(row_h),
        },
    );
    let visible = n_sched.min(4);
    let list_body = k.scroll_bar(
        col()
            .key("cashflow/schedules/scroll")
            .w_full()
            .h(row_h * visible as f32)
            .scroll(rune::ScrollSpec::default())
            .child(rows_el),
    );
    col()
        .key("cashflow/schedules/list")
        .w_full()
        .gap(8.0)
        .child(head)
        .child(col().w_full().role("table").label("Income schedules").child(header).child(list_body))
}

fn pay_change_words(status: &PayLinkStatus, sym: crate::model::MoneyFmt<'_>) -> Option<String> {
    let PayLinkStatus::Changed {
        copied_amount,
        copied_frequency,
        current_amount,
        current_frequency,
        ..
    } = status
    else {
        return None;
    };
    Some(match current_amount {
        Some(cur) if cur != copied_amount && current_frequency != copied_frequency => format!("Pay is now {} \u{b7} {}", cur.format(sym), current_frequency.label()),
        Some(cur) if cur != copied_amount => format!("Pay is now {}", cur.format(sym)),
        Some(_) => format!("Pay is now {}", current_frequency.label()),
        None if sym.is_hidden() && current_frequency != copied_frequency => format!("Pay is now {} \u{b7} {}", crate::model::MASK, current_frequency.label()),
        None if sym.is_hidden() => format!("Pay is now {}", crate::model::MASK),
        None => "Pay has no take-home now".to_owned(),
    })
}

#[allow(clippy::too_many_arguments)]
fn schedule_row(
    s: &App,
    k: &Kit,
    order: &[String],
    sc: &IncomeSchedule,
    idx: usize,
    is_dup: bool,
    compact: bool,
    any_pay_changed: bool,
    row_h: f32,
    gap: f32,
    tail_w: f32,
) -> El {
    let id = sc.id;
    let sym = s.money_fmt();
    let ink = source_ink(order, k, &sc.source);
    let cad_words = sc.cadence.display_label();
    let next_str = if is_dup {
        "Duplicate ID".into()
    } else if !sc.is_valid() {
        "Needs review".into()
    } else {
        match sc.status(s.today) {
            ScheduleStatus::Next(d) => d.short(),
            ScheduleStatus::AllSkipped => "All skipped".into(),
            ScheduleStatus::Ended => "Ended".into(),
        }
    };
    let end_str = sc.end_date.map_or_else(|| "\u{2014}".into(), Date::short);
    let ro = s.read_only() || is_dup;
    let row_key = if is_dup {
        format!("cashflow/schedules/row-dup-{idx}-{id}")
    } else {
        format!("cashflow/schedules/row-{id}")
    };
    let pay_change = (!is_dup).then(|| s.data.schedule_pay_change(sc, s.today)).flatten();
    let pay_note = pay_change.as_ref().and_then(|st| pay_change_words(st, sym));

    let mut src = col()
        .min_w(0.0)
        .shrink()
        .child(text(sc.source.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate());
    if compact {
        src = src.child(text(cad_words.clone()).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
    }
    if let Some(note_str) = &pay_note {
        src = src.child(
            text(note_str.clone())
                .font(k.ty.small_medium)
                .color(k.c.warning.fg)
                .single_line()
                .truncate()
                .help_when_truncated(note_str.clone()),
        );
    }
    let src_col = |grow: f32| {
        row().grow(grow).w(0.0).min_w(0.0).gap(8.0).items_center().child(badge(k, ink, &sc.source)).child(src)
    };
    let amount_el = MoneyText::new(sc.amount, sym).style(theme::tabular(k.ty.ui_medium)).build(k);
    let cols = if compact {
        row()
            .h(row_h)
            .gap(gap)
            .items_center()
            .child(src_col(1.0))
            .child(row().w(if any_pay_changed { 98.0 } else { 115.0 }).child(text(next_str).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(row().w(if any_pay_changed { 94.0 } else { 110.0 }).child(text(end_str).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(row().w(if any_pay_changed { 98.0 } else { 108.0 }).justify_end().child(amount_el))
    } else {
        row()
            .h(row_h)
            .gap(gap)
            .items_center()
            .child(src_col(1.25))
            .child(row().grow(1.15).w(0.0).min_w(0.0).child(text(cad_words.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate()))
            .child(row().grow(1.0).w(0.0).child(text(next_str).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(row().grow(1.0).w(0.0).child(text(end_str).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(row().w(124.0).justify_end().child(amount_el))
    };

    let a11y_label = match &pay_note {
        Some(n) if !ro => format!("Edit {} income schedule, {n}", sc.source),
        Some(n) => format!("{} income schedule, {}, {}, {n}", sc.source, cad_words, sc.amount.format(sym)),
        None if !ro => format!("Edit {} income schedule", sc.source),
        None => format!("{} income schedule, {}, {}", sc.source, cad_words, sc.amount.format(sym)),
    };

    // When a Pay change notice is present, keep the action button a sibling of the clickable row
    // so there are no nested interactive buttons and read-only mode still renders the notice.
    if let Some(status) = pay_change {
        let pid = status.person();
        let has_amount = !sym.is_hidden() && !matches!(status, PayLinkStatus::Changed { current_amount: None, .. });
        let btn_text = if has_amount { "Update" } else { "Review" };
        let btn_a11y = if has_amount {
            format!("Update {} from Pay", sc.source)
        } else {
            format!("Review {} in Edit schedule", sc.source)
        };
        let main = if !ro {
            k.focus_ring(
                crate::ui::describe_row(cols.key(row_key)
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .hover_fill(k.c.hover).press_fill(k.c.pressed)
                    .label(a11y_label)
                    .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_schedule(id, tx))),
                2.0,
                -2.0,
            )
        } else {
            cols.key(row_key).grow(1.0).w(0.0).min_w(0.0).label(a11y_label)
        };
        let update_btn = buttons::row_edit(btn_text)
            .disabled(ro || crate::ui::edits::locked())
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_schedule_from_pay(id, pid, tx))
            .build(k)
            .key(format!("cashflow/schedules/pay-update-{id}"))
            .label(btn_a11y);
        return row()
            .w_full()
            .h(row_h)
            .gap(gap)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(main)
            .child(row().w(tail_w).justify_end().items_center().child(update_btn));
    }

    let mut line = cols
        .key(row_key)
        .w_full()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(row().w(tail_w).justify_end().children((!ro).then(|| icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted))));
    if !ro {
        line = line
            .role("button")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(k.c.hover).press_fill(k.c.pressed)
            .label(a11y_label)
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_schedule(id, tx));
        k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0)
    } else {
        line.label(a11y_label)
    }
}
