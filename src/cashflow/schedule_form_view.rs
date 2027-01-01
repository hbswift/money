//! View for the New / Edit income schedule dialog (windows 84–88, 97, 106, 114).

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, DateField, Field, Kit, Select, SelectAppearance, SelectOption};

use super::schedule_form::{ScheduleForm, form};
use super::schedule_form_extras::{preview_inset, source_input, source_suggestions, suggestions_popover};
use crate::app::App;
use crate::model::schedules::{CadenceKind, PayLinkStatus, SecondDay, ordinal};
use crate::ui::{AmountField, DateDraft, DateInput, FormDialog, icons};

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    super::schedule_confirms::dialogs(s, k, layer);
    let confirming = s.cashflow.schedule_delete.is_some()
        || s.cashflow.schedule_orphans.is_some()
        || s.cashflow.schedule_today_dup.is_some()
        || s.cashflow.pending_review.is_some();
    if confirming {
        return;
    }
    let Some(f) = &s.cashflow.schedule_form else { return };
    schedule_dialog(s, k, layer, f);
}

fn schedule_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &ScheduleForm) {
    let editing = f.editing.is_some();
    let sym = s.money_fmt();
    let mut d = FormDialog::new("cashflow/schedule", if editing { "Edit schedule" } else { "New income schedule" })
        .in_book(s, k)
        .width(486.0)
        .open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule"));

    // Fill from Pay bar (both Create and Edit, when Pay has people).
    if !s.data.pay.people.is_empty() {
        let mut btns = row().gap(8.0).flex_wrap().items_center();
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
                .control_size(ControlSize::Small)
                .disabled((amt.is_none() && !sym.is_hidden()) || crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.fill_schedule_from_pay(pid, tx))
                .build(k)
                .key(format!("cashflow/schedule/pay-{pid}"));
            if amt.is_none() && !sym.is_hidden() {
                b = b.append_control_description("No positive take-home amount is available. Enter an amount yourself.");
            }
            btns = btns.child(b);
        }
        let mut pay_block = col().w_full().gap(4.0).pb(8.0).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
        if let Some(status) = f.pay_link.and_then(|l| s.data.pay_link_status(l, s.today)) {
            let unlink = crate::ui::buttons::row_edit("Unlink")
                .on_press(|s: &mut App, _: &mut Tx| s.unlink_schedule_from_pay())
                .build(k)
                .key("cashflow/schedule/unlink");
            match status {
                PayLinkStatus::Changed {
                    person_name,
                    copied_amount,
                    copied_frequency,
                    current_amount,
                    current_frequency,
                    ..
                } => {
                    let msg = match current_amount {
                        Some(cur) if cur != copied_amount && current_frequency != copied_frequency => format!(
                            "{person_name}\u{2019}s pay is now {} \u{b7} {} (was {} \u{b7} {}).",
                            cur.format(sym),
                            current_frequency.label(),
                            copied_amount.format(sym),
                            copied_frequency.label(),
                        ),
                        Some(cur) if cur != copied_amount => format!(
                            "{person_name}\u{2019}s pay is now {} (was {}).",
                            cur.format(sym),
                            copied_amount.format(sym),
                        ),
                        Some(_) => format!(
                            "{person_name}\u{2019}s pay frequency is now {} (was {}).",
                            current_frequency.label(),
                            copied_frequency.label(),
                        ),
                        None if sym.is_hidden() && current_frequency != copied_frequency => format!(
                            "{person_name}\u{2019}s pay is now {} \u{b7} {} (was {} \u{b7} {}).",
                            crate::model::MASK,
                            current_frequency.label(),
                            copied_amount.format(sym),
                            copied_frequency.label(),
                        ),
                        None if sym.is_hidden() => format!(
                            "{person_name}\u{2019}s pay is now {} (was {}).",
                            crate::model::MASK,
                            copied_amount.format(sym),
                        ),
                        None => format!(
                            "{person_name} has no positive take-home in Pay right now (was {}).",
                            copied_amount.format(sym),
                        ),
                    };
                    pay_block = pay_block.child(
                        crate::ui::Banner::Warning.row(k, true).key("cashflow/schedule/pay-changed")
                            .child(rune::icon(&icons::INFO, 16.0).color(k.c.warning.fg).a11y_hidden())
                            .child(text(msg).font(k.ty.small_medium).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                            .child(unlink),
                    );
                }
                PayLinkStatus::Current { person_name, .. } => {
                    pay_block = pay_block.child(
                        row()
                            .key("cashflow/schedule/pay-linked")
                            .w_full()
                            .gap(8.0)
                            .items_center()
                            .role("status")
                            .child(
                                text(format!("Linked to {person_name} in Pay."))
                                    .font(k.ty.small)
                                    .color(k.c.text_muted)
                                    .wrap()
                                    .grow(1.0)
                                    .w(0.0),
                            )
                            .child(unlink),
                    );
                }
            }
        } else if f
            .editing
            .and_then(|id| s.data.income_schedule(id))
            .is_some_and(|sc| s.data.schedule_pay_status(sc, s.today).is_some())
        {
            pay_block = pay_block.child(
                text("Pay link will be removed when saved.")
                    .key("cashflow/schedule/pay-unlinking")
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .wrap()
                    .role("status"),
            );
        }
        pay_block = pay_block
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .flex_wrap()
                    .child(text("Fill from Pay").font(k.ty.ui_medium).color(k.c.text_muted).grow(1.0))
                    .child(btns),
            )
            .child(
                text("Fills amount, source and frequency from Pay. Money never updates schedules automatically.")
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .wrap(),
            );
        d = d.field(pay_block);
    }

    // Row 1: Source + Amount each time.
    let suggestions = source_suggestions(s, f);
    let source_el = Field::new()
        .label("Source")
        .control(source_input(k, f, &suggestions))
        .error_opt(f.source.error.clone())
        .build(k);
    let amount_el = AmountField::new(&f.amount, sym)
        .label("Amount each time")
        .key("cashflow/schedule/amount")
        .select_all_on_focus()
        .build(k, |s: &mut App| &mut form(s).amount);
    d = d.field(
        row()
            .w_full()
            .gap(16.0)
            .items_start()
            .child(col().grow(1.0).w(0.0).child(source_el))
            .child(col().grow(1.0).w(0.0).child(amount_el)),
    );

    // Row 2: Frequency + First date / Next date.
    let freq_opts: Vec<SelectOption> = CadenceKind::ALL
        .into_iter()
        .map(|ck| SelectOption::new(ck.id(), ck.label()))
        .collect();
    let freq_sel = Select::options("cashflow/schedule/frequency", &freq_opts)
        .label("Frequency")
        .appearance(SelectAppearance::Field)
        .current(Some(f.kind.id()))
        .width(214.0)
        .open_state(&f.freq_menu, |s: &mut App| &mut form(s).freq_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            if let Some(ck) = CadenceKind::from_id(id) {
                let f = form(s);
                f.kind = ck;
                f.twice_error = None;
                f.first_date.error = None;
                if !ck.supports_last_day() {
                    f.last_day = false;
                }
                if ck == CadenceKind::TwiceAMonth && !(1..=27).contains(&f.twice_first) {
                    f.twice_first = 15;
                    f.twice_second = SecondDay::LastDay;
                }
            }
        })
        .build(k, layer);
    let freq_field = Field::new().label("Frequency").control(freq_sel).build(k);
    let date_label = if editing { "Next date" } else { "First date" };
    let first_el = DateInput::new(&f.first_date)
        .label(date_label)
        .key("cashflow/schedule/first-date")
        .build_with_change_and_submit(
            k,
            layer,
            |s: &mut App| {
                let ui = &mut s.cashflow;
                ui.schedule_form.as_mut().map_or(&mut ui.closed_date, |f| &mut f.first_date)
            },
            |s: &mut App| {
                if let Some(f) = s.cashflow.schedule_form.as_mut()
                    && let Some(dt) = f.first_date.date()
                    && !dt.is_last_of_month()
                {
                    f.last_day = false;
                }
            },
            |s, tx| {
                s.submit_schedule_form(tx);
            },
        );
    d = d.field(
        row()
            .w_full()
            .gap(16.0)
            .items_start()
            .child(col().grow(1.0).w(0.0).child(freq_field))
            .child(col().grow(1.0).w(0.0).child(first_el)),
    );

    // Conditional Row 3a: Day of month (Monthly/Quarterly/Yearly when month-end or Last day).
    if f.kind.supports_last_day()
        && let Some(fd) = f.first_date.date()
        && (fd.is_last_of_month() || f.last_day)
    {
        let anchor_day = f
            .editing
            .and_then(|id| s.data.income_schedule(id))
            .filter(|sc| {
                !sc.cadence.is_last_day()
                    && sc.cadence.kind() == f.kind
                    && f.is_untouched_date(sc, s.today, fd)
            })
            .map_or(fd.day() as u8, |sc| sc.first_date.day() as u8);
        let num_label = ordinal(anchor_day);
        let opts = vec![
            SelectOption::new("num", num_label),
            SelectOption::new("last", "Last day"),
        ];
        let cur = if f.last_day { "last" } else { "num" };
        let day_sel = Select::options("cashflow/schedule/day-mode", &opts)
            .label("Day of month")
            .appearance(SelectAppearance::Field)
            .current(Some(cur))
            .width(182.0)
            .open_state(&f.day_mode_menu, |s: &mut App| &mut form(s).day_mode_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
                form(s).last_day = id == "last";
            })
            .build(k, layer);
        d = d.field(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(text("Day of month").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
                .child(day_sel),
        );
    }

    // Conditional Row 3b: First day + Second day (Twice a month).
    if f.kind == CadenceKind::TwiceAMonth {
        let first_opts: Vec<SelectOption> = (1u8..=27).map(|n| SelectOption::new(n.to_string(), ordinal(n))).collect();
        let cur_first = f.twice_first.to_string();
        let first_sel = Select::options("cashflow/schedule/first-day", &first_opts)
            .label("First day")
            .appearance(SelectAppearance::Field)
            .current(Some(&cur_first))
            .width(214.0)
            .open_state(&f.first_day_menu, |s: &mut App| &mut form(s).first_day_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
                if let Ok(n) = id.parse::<u8>() {
                    let f = form(s);
                    f.twice_first = n;
                    if let SecondDay::Day(d2) = f.twice_second && d2 <= n {
                        f.twice_second = SecondDay::LastDay;
                    }
                    f.twice_error = None;
                    f.first_date.error = None;
                }
            })
            .build(k, layer);
        let first_clamped = f.twice_first.clamp(1, 27);
        let mut second_opts: Vec<SelectOption> = ((first_clamped + 1)..=31)
            .map(|n| SelectOption::new(n.to_string(), ordinal(n)))
            .collect();
        second_opts.push(SelectOption::new("last", "Last day"));
        let cur_second = match f.twice_second {
            SecondDay::Day(n) => n.to_string(),
            SecondDay::LastDay => "last".into(),
        };
        let second_sel = Select::options("cashflow/schedule/second-day", &second_opts)
            .label("Second day")
            .appearance(SelectAppearance::Field)
            .current(Some(&cur_second))
            .width(214.0)
            .open_state(&f.second_day_menu, |s: &mut App| &mut form(s).second_day_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
                let f = form(s);
                f.twice_second = if id == "last" {
                    SecondDay::LastDay
                } else {
                    SecondDay::Day(id.parse().unwrap_or(30))
                };
                f.twice_error = None;
                f.first_date.error = None;
            })
            .build(k, layer);
        let mut pair = col().w_full().gap(4.0).child(
            row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(col().grow(1.0).w(0.0).child(Field::new().label("First day").control(first_sel).build(k)))
                .child(col().grow(1.0).w(0.0).child(Field::new().label("Second day").control(second_sel).build(k))),
        );
        if let Some(err) = &f.twice_error {
            pair = pair.child(text(err.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
        }
        d = d.field(pair);
    }

    // Row 4: End date checkbox + conditional DateInput.
    let end_check = Checkbox::new(f.has_end)
        .label("End date")
        .disabled(crate::ui::edits::locked())
        .on_toggle(|s: &mut App| {
            let today = s.today;
            let f = form(s);
            f.has_end = !f.has_end;
            if f.has_end {
                let start = f.first_date.date().unwrap_or(today);
                if f.end_date.date().is_none_or(|ed| ed < start) {
                    f.end_date = DateDraft::new(start);
                }
            }
            if !f.has_end {
                f.end_date.error = None;
            }
        })
        .build(k)
        .key("cashflow/schedule/has-end");
    let end_right = if f.has_end {
        DateField::new(&f.end_date.state)
            .label("End date")
            .key("cashflow/schedule/end-date")
            .width(Some(214.0))
            .invalid(f.end_date.error.is_some())
            .disabled(crate::ui::edits::locked())
            .on_edit(|s: &mut App| {
                let ui = &mut s.cashflow;
                ui.schedule_form.as_mut().map_or(&mut ui.closed_date.state, |f| &mut f.end_date.state)
            })
            .on_change(|s: &mut App, _| {
                if let Some(f) = s.cashflow.schedule_form.as_mut() {
                    f.end_date.error = None;
                }
            })
            .on_key(|s: &mut App, ev, tx| {
                if ev.key != rune::Key::Enter || ev.mods != rune::Mods::NONE {
                    return false;
                }
                if !tx.key_repeat() {
                    s.submit_schedule_form(tx);
                }
                true
            })
            .build(k, layer)
    } else {
        text("No end date").font(k.ty.ui).color(k.c.text_muted)
    };
    let mut end_row = col().w_full().gap(4.0).child(
        row()
            .w_full()
            .min_h(35.0)
            .gap(12.0)
            .items_center()
            .child(row().grow(1.0).child(end_check))
            .child(end_right),
    );
    if let Some(err) = &f.end_date.error {
        end_row = end_row.child(text(err.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
    }
    d = d.field(end_row);

    // Live Next payments preview inset (hidden when dates are invalid).
    if let Some(preview_el) = preview_inset(s, k, f) {
        d = d.field(preview_el);
    }

    // Duplicate schedule error with Show schedule action.
    if let Some(dup_id) = f.duplicate_id {
        d = d.field(
            row()
                .key("cashflow/schedule/duplicate-error")
                .w_full()
                .gap(8.0)
                .items_center()
                .role("alert")
                .child(text("This schedule already exists.").font(k.ty.small).color(k.c.danger.fg).grow(1.0))
                .child(
                    crate::ui::buttons::section_action("Show schedule")
                        .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                            s.cashflow.schedule_form = None;
                            s.cashflow.pay_return = None;
                            s.cashflow.ahead_return = false;
                            s.set_cashflow_view(super::View::Schedules);
                            tx.scroll_center_in_instant("cashflow/page", format!("cashflow/schedules/row-{dup_id}"));
                            tx.focus_when_shown(format!("cashflow/schedules/row-{dup_id}"), false);
                        }))
                        .build(k)
                        .key("cashflow/schedule/show-duplicate"),
                ),
        );
    }

    if let Some(id) = f.editing {
        d = d
            .field(
                row().w_full().child(
                    crate::ui::buttons::build_danger(
                        crate::ui::buttons::row_danger("Delete")
                            .on_press(move |s: &mut App, _: &mut Tx| s.cashflow.schedule_delete = Some(id)),
                        k,
                    )
                    .key("cashflow/schedule/delete"),
                ),
            )
            .submit("Save changes", |s: &mut App, tx: &mut Tx| {
                s.submit_schedule_form(tx);
            });
    } else {
        d = d.submit("Save schedule", |s: &mut App, tx: &mut Tx| {
            s.submit_schedule_form(tx);
        });
    }

    d.on_cancel(|s: &mut App, tx: &mut Tx| s.cancel_schedule_form(tx)).build(k, layer);
    layer.extend(suggestions_popover(k, f, &suggestions));
}
