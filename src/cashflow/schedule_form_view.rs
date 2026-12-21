//! View for the New / Edit income schedule dialog (windows 84–88, 97, 106, 114).

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, DateField, Field, Kit, Placement, Select, SelectAppearance, SelectOption, TextInput, popover};

use super::schedule_form::{SOURCE_KEY, ScheduleForm, form};
use crate::app::App;
use crate::model::schedules::{CadenceKind, IncomeSchedule, ScheduleInput, SecondDay, ordinal};
use crate::model::{Date, IncomeScheduleId, Money};
use crate::ui::{AmountField, DateDraft, DateInput, FormDialog, theme};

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
    let sym = s.symbol();
    let mut d = FormDialog::new("cashflow/schedule", if editing { "Edit schedule" } else { "New income schedule" })
        .in_book(s, k)
        .width(486.0)
        .open(true);

    // Fill from Pay bar (Create only, when Pay has people).
    if !editing && !s.data.pay.people.is_empty() {
        let mut btns = row().gap(8.0).flex_wrap().items_center();
        for p in &s.data.pay.people {
            let pid = p.id;
            let amt = s.data.payday_take_home(p, s.today).filter(|m| m.is_positive());
            let label = match amt {
                Some(m) => format!("{} \u{b7} {}", p.name, m.format(sym)),
                None => p.name.clone(),
            };
            let mut b = Button::new(label)
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .disabled(amt.is_none() || crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.fill_schedule_from_pay(pid, tx))
                .build(k)
                .key(format!("cashflow/schedule/pay-{pid}"));
            if amt.is_none() {
                b = b.append_control_description("No positive take-home amount is available. Enter an amount yourself.");
            }
            btns = btns.child(b);
        }
        d = d.field(
            col()
                .w_full()
                .gap(4.0)
                .pb(4.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .items_center()
                        .flex_wrap()
                        .child(text("Fill from Pay").font(k.ty.ui_medium).color(k.c.text_muted).grow(1.0))
                        .child(btns),
                )
                .child(text("Copies the amount, source and frequency once.").font(k.ty.small).color(k.c.text_muted)),
        );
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
        .build_with_change(
            k,
            layer,
            |s: &mut App| &mut form(s).first_date,
            |s: &mut App| {
                let f = form(s);
                if let Some(dt) = f.first_date.date()
                    && !dt.is_last_of_month()
                {
                    f.last_day = false;
                }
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
        let num_label = ordinal(fd.day() as u8);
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
        let mut second_opts: Vec<SelectOption> = ((f.twice_first + 1)..=31)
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
        let mut pair = col().w_full().gap(6.0).child(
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
            if f.has_end && f.end_date.date().is_none() {
                f.end_date = DateDraft::new(f.first_date.date().unwrap_or(today));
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
            .on_edit(|s: &mut App| &mut form(s).end_date.state)
            .on_change(|s: &mut App, _| form(s).end_date.error = None)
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
                .gap(10.0)
                .items_center()
                .role("alert")
                .child(text("This schedule already exists.").font(k.ty.small).color(k.c.danger.fg).grow(1.0))
                .child(
                    crate::ui::buttons::section_action("Show schedule")
                        .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                            s.cashflow.schedule_form = None;
                            s.cashflow.view = super::View::Schedules;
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
                    crate::ui::buttons::row_edit("Delete\u{2026}")
                        .on_press(move |s: &mut App, _: &mut Tx| s.cashflow.schedule_delete = Some(id))
                        .build(k)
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

fn preview_inset(s: &App, k: &Kit, f: &ScheduleForm) -> Option<El> {
    let fd = f.first_date.date()?;
    let end = if f.has_end {
        let ed = f.end_date.date()?;
        if ed < fd {
            return None;
        }
        Some(ed)
    } else {
        None
    };
    let cad = f.cadence();
    if !cad.is_valid(fd) {
        return None;
    }
    if f.editing.is_none() && fd < s.today {
        return None;
    }
    let editing = f.editing;
    let probe = match editing.and_then(|id| s.data.income_schedule(id)) {
        Some(existing) => {
            let input = ScheduleInput {
                source: if f.source.value().is_empty() { existing.source.clone() } else { f.source.value().to_owned() },
                amount: existing.amount,
                cadence: cad,
                first_date: fd,
                end_date: end,
            };
            existing.preview_edit(s.today, &input).0
        }
        None => IncomeSchedule {
            id: IncomeScheduleId(0),
            source: "Preview".into(),
            amount: Money::from_units(1),
            cadence: cad,
            first_date: fd,
            end_date: end,
            processed_through: None,
            exceptions: Vec::new(),
            consumed_early: Vec::new(),
            pending_matches: Vec::new(),
        },
    };
    let from = if editing.is_some() { s.today.checked_add_days(1).unwrap_or(s.today) } else { s.today };
    let dates = probe.preview_dates(from, 3);
    let fmt_date = |d: Date| {
        if d.year() == s.today.year() {
            format!("{} {}", d.month_short(), d.day())
        } else {
            d.short()
        }
    };
    let heading = if dates.len() == 1 { "Next payment" } else { "Next payments" };
    let dates_text = if dates.is_empty() {
        String::new()
    } else {
        dates.iter().map(|d| fmt_date(*d)).collect::<Vec<_>>().join(" \u{b7} ")
    };
    let help = if dates.is_empty() {
        if editing.is_some() {
            "No more payments. Recorded income will stay in Income.".to_owned()
        } else {
            "No payments before the end date.".to_owned()
        }
    } else if editing.is_some() {
        let skipped: Vec<String> = probe
            .exceptions
            .iter()
            .filter(|e| e.skipped && e.effective_date() > s.today)
            .map(|e| fmt_date(e.effective_date()))
            .collect();
        if skipped.len() == 1 {
            format!("{} stays skipped. Income already recorded stays as it is.", skipped[0])
        } else if skipped.len() > 1 {
            format!("{} skipped dates stay skipped. Income already recorded stays as it is.", skipped.len())
        } else {
            "Income already recorded stays as it is.".to_owned()
        }
    } else if f.kind == CadenceKind::Daily {
        if dates.first() == Some(&s.today) {
            "Every calendar day, including weekends. Money records each payment in Income. The first payment will be recorded today.".to_owned()
        } else {
            "Every calendar day, including weekends. Money records each payment in Income.".to_owned()
        }
    } else if dates.first() == Some(&s.today) {
        "Money will record the first payment today. Check Income to make sure it arrived.".to_owned()
    } else {
        "Money records these in Income automatically. Check each payment when it\u{2019}s due.".to_owned()
    };

    Some(
        col()
            .key("cashflow/schedule/preview")
            .w_full()
            .gap(6.0)
            .px(14.0)
            .py(12.0)
            .radius(12.0)
            .fill(theme::tint(k))
            .role("status")
            .children((!dates.is_empty()).then(|| {
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(text(heading).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
                    .child(text(dates_text).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base))
            }))
            .child(text(help).font(k.ty.small).color(k.c.text_muted).wrap()),
    )
}

fn source_suggestions(s: &App, f: &ScheduleForm) -> Vec<String> {
    if f.source_closed || !f.source.edit.focused {
        return Vec::new();
    }
    s.data.schedule_source_suggestions(&f.source.edit.text)
}

fn take_suggestion(f: &mut ScheduleForm, name: &str) {
    let mut edit = TextEdit::new(name);
    edit.set_caret(name.len());
    edit.focused = f.source.edit.focused;
    f.source.edit = edit;
    f.source.error = None;
    f.source_closed = true;
}

fn on_source_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if !matches!(ev.key, Key::Down | Key::Up | Key::Enter | Key::Escape) {
        return false;
    }
    let Some(f) = s.cashflow.schedule_form.as_ref() else { return false };
    let list = source_suggestions(s, f);
    if list.is_empty() {
        return false;
    }
    let Some(f) = s.cashflow.schedule_form.as_mut() else { return false };
    let n = list.len();
    let at = f.source_pick.min(n - 1);
    match &ev.key {
        Key::Down => f.source_pick = (at + 1) % n,
        Key::Up => f.source_pick = (at + n - 1) % n,
        Key::Enter if !ev.mods.cmd => take_suggestion(f, &list[at]),
        Key::Escape => f.source_closed = true,
        _ => return false,
    }
    true
}

fn source_input(k: &Kit, f: &ScheduleForm, names: &[String]) -> El {
    let mut input = TextInput::new(&f.source.edit)
        .label("Source")
        .placeholder("Enter a source")
        .width(None)
        .invalid(f.source.error.is_some())
        .disabled(crate::ui::edits::locked())
        .on_edit(|s: &mut App| &mut form(s).source.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            let f = form(s);
            f.source.error = None;
            f.duplicate_id = None;
            f.source_pick = 0;
            f.source_closed = false;
        });
    if let Some(words) = super::source_input::offered(names) {
        input = input.description(words);
    }
    row().w_full().on_key_preview(on_source_key).child(input.build(k).key(SOURCE_KEY))
}

fn suggestions_popover(k: &Kit, f: &ScheduleForm, names: &[String]) -> Option<El> {
    if names.is_empty() {
        return None;
    }
    let chosen = f.source_pick.min(names.len() - 1);
    let rows: Vec<El> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let pick = name.clone();
            let r = row()
                .key(format!("cashflow/schedule/source-{i}"))
                .w_full()
                .h(30.0)
                .px(8.0)
                .items_center()
                .radius(6.0)
                .role("option")
                .label(name.clone())
                .a11y_selected(i == chosen)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Some(f) = s.cashflow.schedule_form.as_mut() {
                        take_suggestion(f, &pick);
                    }
                    tx.focus(SOURCE_KEY, false);
                })
                .child(text(name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate());
            let r = k.interactive(r);
            if i == chosen { r.fill(k.c.hover) } else { r }
        })
        .collect();
    let box_el = col()
        .key("cashflow/schedule/sources")
        .w(214.0)
        .padding(4.0)
        .gap(1.0)
        .role("listbox")
        .label("Sources")
        .preserve_focus_on_press(true)
        .children(rows);
    Some(popover::anchored(k, popover::raised(k, box_el, k.radius.md), SOURCE_KEY, Placement::BottomStart, 4.0))
}
