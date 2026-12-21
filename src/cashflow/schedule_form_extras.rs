//! Live next-payments preview inset and source suggestion popover for the income schedule
//! form (windows 84, 86, 87, 97, 106).

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, Placement, TextInput, popover};

use super::schedule_form::{SOURCE_KEY, ScheduleForm, form};
use crate::app::App;
use crate::model::schedules::{CadenceKind, IncomeSchedule, ScheduleInput};
use crate::model::{Date, IncomeScheduleId, Money};
use crate::ui::theme;

pub(super) fn preview_inset(s: &App, k: &Kit, f: &ScheduleForm) -> Option<El> {
    let fd = f.first_date.date()?;
    let cad = f.cadence();
    if !cad.is_valid(fd) {
        return None;
    }
    let existing = f.editing.and_then(|id| s.data.income_schedule(id));
    let phase_changed = match existing {
        Some(sc) => {
            let current_next = sc.next_nominal_date(s.today);
            let untouched = fd == sc.first_date || current_next == Some(fd) || f.initial_next == Some(fd);
            cad != sc.cadence || !untouched
        }
        None => true,
    };
    let parsed_end = if f.has_end { Some(f.end_date.date()?) } else { None };
    let resuming_ended = existing.is_some_and(|sc| {
        sc.end_date.is_some_and(|e| e < s.today) && parsed_end.is_none_or(|ed| ed >= s.today)
    });
    let phase_or_resume = phase_changed || resuming_ended;
    let end = if let Some(ed) = parsed_end {
        let min_end = match existing {
            Some(sc) if !phase_or_resume => sc.first_date,
            _ => fd,
        };
        if ed < min_end || existing.is_some_and(|sc| sc.end_date != Some(ed) && ed < s.today) {
            return None;
        }
        Some(ed)
    } else {
        None
    };
    if f.editing.is_none() && fd < s.today {
        return None;
    }
    if let Some(sc) = existing
        && phase_or_resume
        && (fd <= s.today
            || sc.processed_through.is_some_and(|pt| fd <= pt)
            || sc.is_consumed_early(fd)
            || s.data.receipts.iter().any(|r| {
                r.scheduled_origin
                    == Some(crate::model::schedules::ScheduledOrigin {
                        schedule: sc.id,
                        nominal: fd,
                    })
            }))
    {
        return None;
    }
    let editing = f.editing;
    let probe = match existing {
        Some(ex) => {
            let input = ScheduleInput {
                source: if f.source.value().trim().is_empty() { "Preview".into() } else { f.source.value().trim().to_owned() },
                amount: Money::from_units(1),
                cadence: if phase_changed { cad } else { ex.cadence },
                first_date: if phase_changed { fd } else { ex.first_date },
                end_date: end,
            };
            ex.preview_edit_with_phase(s.today, &input, phase_changed).0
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

pub(super) fn source_suggestions(s: &App, f: &ScheduleForm) -> Vec<String> {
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

pub(super) fn source_input(k: &Kit, f: &ScheduleForm, names: &[String]) -> El {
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

pub(super) fn suggestions_popover(k: &Kit, f: &ScheduleForm, names: &[String]) -> Option<El> {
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
