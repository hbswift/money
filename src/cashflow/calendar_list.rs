//! Dated entry list and selected-entry review bar for Cash flow › Calendar.
//!
//! Uses `virtual_rows` so months with many entries (such as daily income) render only visible
//! rows. Selecting an entry highlights its date in the grid; activating it or pressing the
//! review button opens the existing receipt, schedule, or bill review dialog.

use std::rc::Rc;

use rune::{Align, Cursor, El, Key, KeyEvent, Mods, ScrollSpec, Tx, col, el, row, text};
use rune_kit::Kit;

use super::receipt_form::date_short;
use crate::app::App;
use crate::model::cashflow_calendar::{
    CalendarEntry, CalendarFilter, CalendarMonth, EntryId, EntryKind, EntryStatus,
};
use crate::model::Date;
use crate::ui::{MoneyText, buttons, theme};

/// Uniform row height for the virtualized dated list.
pub fn list_row_height(entries: &[&CalendarEntry], today: Date) -> f32 {
    if entries.iter().any(|e| entry_subtitle(e, today).is_some()) { 56.0 } else { 44.0 }
}

/// Computes the quiet status/detail line shown under an entry's title, when applicable.
pub fn entry_subtitle(e: &CalendarEntry, today: Date) -> Option<(String, bool)> {
    match e.status {
        EntryStatus::UsuallyLoggedByNow => {
            let msg = match e.possible_match_date {
                Some(md) => format!("Usually logged by now \u{b7} A {} bill may match", date_short(md, today)),
                None => "Usually logged by now".to_owned(),
            };
            Some((msg, false))
        }
        EntryStatus::PendingReview => Some(("Needs review".to_owned(), true)),
        EntryStatus::DueNotRecorded => Some(("Not recorded yet".to_owned(), true)),
        EntryStatus::Recorded => {
            let msg = if e.note.is_empty() {
                "Recorded".to_owned()
            } else {
                format!("Recorded \u{b7} {}", e.note)
            };
            Some((msg, false))
        }
        EntryStatus::Estimated => e
            .possible_match_date
            .map(|md| (format!("A {} bill may match", date_short(md, today)), false)),
        EntryStatus::Scheduled => {
            if let Some(orig) = e.moved_from {
                Some((format!("Moved from {}", date_short(orig, today)), false))
            } else if !e.note.is_empty() {
                Some((e.note.clone(), false))
            } else if e.changed {
                Some(("Changed".to_owned(), false))
            } else {
                None
            }
        }
    }
}

/// Builds the right-hand (or stacked lower) dated list panel for `cal`.
#[allow(clippy::too_many_arguments)]
pub fn list(
    s: &App,
    k: &Kit,
    cal: &CalendarMonth,
    filter: CalendarFilter,
    selected_date: Option<Date>,
    selected_entry: Option<EntryId>,
    max_list_h: f32,
) -> El {
    let filtered: Vec<CalendarEntry> = cal.filtered(filter).into_iter().cloned().collect();
    let refs: Vec<&CalendarEntry> = filtered.iter().collect();
    let row_h = list_row_height(&refs, cal.today);
    let visible = ((max_list_h / row_h).floor() as usize).max(4);

    let first = cal.first_of_month();
    let month_title = if cal.year == s.today.year() {
        first.month_long().to_owned()
    } else {
        format!("{} {}", first.month_long(), first.year())
    };
    let count_words = if filtered.len() == 1 {
        "1 entry".to_owned()
    } else {
        format!("{} entries", crate::model::group_thousands(filtered.len() as u64))
    };

    let head = row()
        .key("cashflow/calendar/list-head")
        .w_full()
        .min_h(28.0)
        .pb(8.0)
        .gap(8.0)
        .items_center()
        .child(text(month_title).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(text(count_words).font(k.ty.small).color(k.c.text_muted).single_line());

    if filtered.is_empty() {
        return col()
            .key("cashflow/calendar/list")
            .w_full()
            .child(head)
            .child(empty_month_box(s, k, cal, filter));
    }

    let items = Rc::new(filtered);
    let (items_k, items_r, kit) = (items.clone(), items.clone(), k.clone());
    let today = s.today;
    let sym = s.money_fmt().to_owned();
    let total_len = items.len();
    let list_h = row_h * total_len.min(visible) as f32;

    let vrows = col()
        .key("cashflow/calendar/list-rows")
        .w_full()
        .role("listbox")
        .label(format!("{} calendar entries", first.month_long()))
        .focusable(true)
        .tab_index(if s.cashflow.calendar.list_focused { -1 } else { 0 })
        .on_focus_within_change(|s: &mut App, within: bool, _: &mut Tx| {
            s.cashflow.calendar.list_focused = within;
        })
        .on_focus_change(|s: &mut App, focused: bool, tx: &mut Tx| {
            if focused {
                s.focus_calendar_list(tx);
            }
        })
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            total_len,
            row_h,
            move |_: &App, i| {
                items_k.get(i).map_or_else(
                    || format!("cashflow/calendar/entry-row-{i}"),
                    |e| format!("cashflow/calendar/entry-{}", e.id.key_suffix()),
                ).into()
            },
            move |s: &App, i| match items_r.get(i) {
                Some(entry) => {
                    let prev_id = i.checked_sub(1).and_then(|j| items_r.get(j)).map(|e| (e.id, e.date, i - 1));
                    let next_id = items_r.get(i + 1).map(|e| (e.id, e.date, i + 1));
                    let is_highlighted = |e: &CalendarEntry| match selected_entry {
                        Some(id) => id == e.id,
                        None => selected_date == Some(e.date),
                    };
                    let highlighted = is_highlighted(entry);
                    let next_highlighted = items_r.get(i + 1).is_some_and(is_highlighted);
                    entry_row(
                        s,
                        &kit,
                        entry,
                        sym.as_fmt(),
                        today,
                        row_h,
                        visible,
                        total_len,
                        highlighted,
                        i + 1 == total_len || next_highlighted,
                        prev_id,
                        next_id,
                    )
                }
                None => el().h(row_h),
            },
        );

    let scroll = k.scroll_bar(
        col()
            .key("cashflow/calendar/list-scroll")
            .w_full()
            .h(list_h)
            .scroll(ScrollSpec::default())
            .child(vrows),
    );

    let action_bar = selected_entry_bar(s, k, &items, selected_date, selected_entry);

    col()
        .key("cashflow/calendar/list")
        .w_full()
        .gap(8.0)
        .child(col().w_full().child(head).child(scroll))
        .children(action_bar)
}

#[allow(clippy::too_many_arguments)]
fn entry_row(
    s: &App,
    k: &Kit,
    entry: &CalendarEntry,
    sym: crate::model::MoneyFmt<'_>,
    today: Date,
    row_h: f32,
    visible: usize,
    total_len: usize,
    highlighted: bool,
    last: bool,
    prev: Option<(EntryId, Date, usize)>,
    next: Option<(EntryId, Date, usize)>,
) -> El {
    let row_k = if highlighted { theme::selected_inks(k) } else { k.clone() };
    let id = entry.id;
    let date = entry.date;
    let sub = entry_subtitle(entry, today);

    let day_el = text(date.day().to_string())
        .font(theme::tabular(if highlighted { k.ty.ui_medium } else { k.ty.ui }))
        .color(if highlighted { row_k.c.text_accent } else { row_k.c.text_muted })
        .w(24.0)
        .align(Align::End)
        .single_line();

    let mut title_col = col()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .child(
            text(entry.title.clone())
                .font(k.ty.ui_medium)
                .color(row_k.c.text_base)
                .single_line()
                .truncate()
                .help_when_truncated(entry.title.clone()),
        );
    if let Some((words, warn)) = &sub {
        title_col = title_col.child(
            text(words.clone())
                .font(k.ty.small)
                .color(if *warn { row_k.c.warning.fg } else { row_k.c.text_muted })
                .single_line()
                .truncate()
                .help_when_truncated(words.clone()),
        );
    }

    let amount_el = match (entry.kind, entry.amount) {
        (EntryKind::Income, Some(m)) => MoneyText::new(m, sym)
            .change()
            .compact_if_huge()
            .style(theme::tabular(k.ty.ui_medium))
            .build(&row_k),
        (EntryKind::Bill, Some(m)) => MoneyText::new(m, sym)
            .compact_if_huge()
            .style(theme::tabular(k.ty.ui_medium))
            .build(&row_k),
        (_, None) => text("Amount unknown")
            .font(k.ty.small_medium)
            .color(row_k.c.text_muted)
            .single_line()
            .align(Align::End),
    };

    let amount_spoken = match (entry.kind, entry.amount) {
        (EntryKind::Income, Some(m)) => format!("+{}", m.format(sym)),
        (EntryKind::Bill, Some(m)) => m.format(sym),
        (_, None) => "Amount unknown".to_owned(),
    };
    let status_spoken = sub.as_ref().map_or_else(String::new, |(w, _)| format!(", {w}"));
    let a11y = format!("{}, {}, {amount_spoken}{status_spoken}", date.short(), entry.title);
    let ro = s.read_only();

    let mut line = row()
        .key(format!("cashflow/calendar/entry-{}", id.key_suffix()))
        .w_full()
        .h(row_h)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .role("option")
        .label(a11y)
        .a11y_selected(highlighted)
        .focusable(true)
        .tab_index(-1)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut App, _: &mut Tx| s.select_calendar_entry(id, date))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods != Mods::default() {
                return false;
            }
            match ev.key {
                Key::Enter if !tx.key_repeat() => {
                    if !ro {
                        s.open_calendar_entry(id, date, tx);
                    } else {
                        s.select_calendar_entry(id, date);
                    }
                    true
                }
                Key::Text(ref t) if t == " " => {
                    s.select_calendar_entry(id, date);
                    true
                }
                Key::Down => {
                    if let Some((nid, nd, nidx)) = next {
                        s.step_calendar_entry(nid, nd, nidx, row_h, visible, total_len, tx);
                    }
                    true
                }
                Key::Up => {
                    if let Some((pid, pd, pidx)) = prev {
                        s.step_calendar_entry(pid, pd, pidx, row_h, visible, total_len, tx);
                    }
                    true
                }
                _ => false,
            }
        })
        .child(day_el)
        .child(title_col)
        .child(amount_el);

    if highlighted {
        line = line.radius(k.radius.md).fill(theme::selected(k));
    } else {
        line = theme::row_rule(k, line.hover_fill(k.c.hover).press_fill(k.c.pressed), last);
    }
    k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0)
}

/// Quiet action strip directly under the dated list for opening the existing receipt,
/// schedule, or bill review dialog (hidden in read-only newer books).
fn selected_entry_bar(
    s: &App,
    k: &Kit,
    items: &[CalendarEntry],
    selected_date: Option<Date>,
    selected_entry: Option<EntryId>,
) -> Option<El> {
    if s.read_only() {
        return None;
    }
    if let Some(entry) = selected_entry.and_then(|id| items.iter().find(|e| e.id == id)) {
        let id = entry.id;
        let date = entry.date;
        let schedule = entry.schedule;
        let reminder = entry.reminder;
        let primary_label = match entry.id {
            EntryId::Receipt(_) => "Edit income",
            EntryId::UpcomingIncome { .. } => "Change payment",
            EntryId::PendingIncome { .. } => "Review match",
            EntryId::DueIncome { .. } => "Edit schedule",
            EntryId::ReminderOccurrence { .. } => {
                if entry.possible_match_date.is_some() { "Review match" } else { "Log bill" }
            }
            EntryId::RecordedBill(_) => "Edit bill",
        };
        let secondary_label = match entry.id {
            EntryId::UpcomingIncome { .. } if schedule.is_some() => Some("Edit schedule"),
            EntryId::ReminderOccurrence { .. } if reminder.is_some() => Some("Edit reminder"),
            _ => None,
        };
        let primary = buttons::row_edit(primary_label)
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_calendar_entry(id, date, tx))
            .build(k)
            .key("cashflow/calendar/action-primary")
            .label(format!("{primary_label} for {} on {}", entry.title, date.short()));
        let secondary = secondary_label.map(|lbl| {
            buttons::row_edit(lbl)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    s.open_calendar_entry_rule(id, date, schedule, reminder, tx);
                })
                .build(k)
                .key("cashflow/calendar/action-rule")
                .label(format!("{lbl} for {}", entry.title))
        });
        let date_suffix = format!("\u{b7} {}", date_short(date, s.today));
        return Some(
            row()
                .key("cashflow/calendar/entry-bar")
                .w_full()
                .py(8.0)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .radius(k.radius.md)
                .fill(theme::tint(k))
                .child(
                    row()
                        .gap(4.0)
                        .items_center()
                        .grow(1.0)
                        .w(0.0)
                        .min_w(80.0)
                        .child(
                            text(entry.title.clone())
                                .font(k.ty.small_medium)
                                .color(k.c.text_muted)
                                .single_line()
                                .truncate()
                                .shrink()
                                .min_w(0.0)
                                .help_when_truncated(entry.title.clone()),
                        )
                        .child(text(date_suffix).font(k.ty.small_medium).color(k.c.text_muted).single_line()),
                )
                .child(row().gap(4.0).items_center().children(secondary).child(primary)),
        );
    }

    if let Some(d) = selected_date {
        let on_day = items.iter().filter(|e| e.date == d).count();
        if on_day > 1 {
            return Some(
                row()
                    .key("cashflow/calendar/entry-bar")
                    .w_full()
                    .py(8.0)
                    .px(12.0)
                    .radius(k.radius.md)
                    .fill(theme::tint(k))
                    .child(
                        text(format!("{on_day} entries on {}. Select one to review.", date_short(d, s.today)))
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .wrap(),
                    ),
            );
        }
    }
    None
}

fn empty_month_box(s: &App, k: &Kit, cal: &CalendarMonth, filter: CalendarFilter) -> El {
    let first = cal.first_of_month();
    let month_name = format!("{} {}", first.month_long(), first.year());
    let has_other_kind = !cal.entries.is_empty();
    let (title, detail) = match filter {
        CalendarFilter::Income if has_other_kind => (
            if cal.is_past() {
                format!("No recorded scheduled income in {month_name}")
            } else {
                format!("No scheduled income in {month_name}")
            },
            "Switch to All to see recurring bills for this month.".to_owned(),
        ),
        CalendarFilter::Bills if has_other_kind => (
            if cal.is_past() {
                format!("No recorded reminder bills in {month_name}")
            } else {
                format!("No recurring bills in {month_name}")
            },
            "Switch to All to see scheduled income for this month.".to_owned(),
        ),
        _ => (
            format!("Nothing on the calendar for {month_name}"),
            "Only scheduled income and bills with a reminder appear here.".to_owned(),
        ),
    };

    let _looking = crate::ui::edits::looking();
    let action = if filter != CalendarFilter::All && has_other_kind {
        Some(
            buttons::section_action("Show all")
                .on_press(|s: &mut App, tx: &mut Tx| s.set_calendar_filter_tx(CalendarFilter::All, tx))
                .build(k)
                .key("cashflow/calendar/show-all"),
        )
    } else if (cal.year, cal.month) != (s.today.year(), s.today.month()) {
        Some(
            buttons::section_action("Go to this month")
                .on_press(|s: &mut App, tx: &mut Tx| s.go_calendar_today(tx))
                .build(k)
                .key("cashflow/calendar/go-today"),
        )
    } else {
        None
    };

    col()
        .key("cashflow/calendar/empty-month")
        .w_full()
        .py(32.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .radius(k.radius.lg)
        .border(1.0, k.c.border_weak)
        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).align(Align::Center).wrap())
        .child(text(detail).font(k.ty.small).color(k.c.text_muted).align(Align::Center).wrap())
        .children(action)
}
