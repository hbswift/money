//! Monthly calendar grid for Cash flow › Calendar.
//!
//! Sunday-first 7-column grid (4, 5, or 6 week rows) matching Rune's date picker.
//! Supports mouse selection without showing keyboard focus rings, roving tabindex, and
//! arrow/Home/End/PageUp/PageDown keyboard navigation across month and year boundaries.

use rune::{Align, Color, Cursor, El, Key, KeyEvent, Mods, TextStyle, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::cashflow_calendar::{CalendarEntry, CalendarFilter, CalendarMonth, EntryKind, EntryStatus};
use crate::model::{Date, Money};
use crate::ui::theme;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAYS_FULL: [&str; 7] = [
    "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
];

/// Measures and builds the monthly calendar grid with weekday headers.
#[allow(clippy::too_many_arguments)]
pub fn grid(
    s: &App,
    k: &Kit,
    cal: &CalendarMonth,
    filter: CalendarFilter,
    selected_date: Option<Date>,
    grid_w: f32,
    cell_h: f32,
    stacked: bool,
) -> El {
    let first = cal.first_of_month();
    let tab_date = selected_date
        .filter(|d| d.year() == cal.year && d.month() == cal.month)
        .or_else(|| (s.today.year() == cal.year && s.today.month() == cal.month).then_some(s.today))
        .unwrap_or(first);

    let header = row().w_full().pb(8.0).children(WEEKDAYS.iter().enumerate().map(|(i, &day)| {
        row().grow(1.0).w(0.0).justify_center().child(
            text(day)
                .font(k.ty.small_medium)
                .color(k.c.text_muted)
                .align(Align::Center)
                .label(WEEKDAYS_FULL[i]),
        )
    }));

    let pill_max_w = ((grid_w / 7.0) - 8.0).max(28.0);
    let max_pills = if cell_h >= 100.0 { 3 } else { 2 };
    let sym = s.money_fmt();

    let mut body = col()
        .key("cashflow/calendar/grid")
        .w_full()
        .radius(k.radius.lg)
        .border(1.0, k.c.border_weak)
        .clip_rounded(k.radius.lg)
        .fill(theme::card_fill(k))
        .role("grid")
        .label(format!("Calendar, {} {}", first.month_long(), first.year()));

    let week_count = cal.weeks.len();
    for (wi, week) in cal.weeks.iter().enumerate() {
        let last_row = wi + 1 == week_count;
        let mut week_row = row().key(format!("cashflow/calendar/week-{wi}")).w_full().h(cell_h).role("row");
        for (ci, maybe_date) in week.iter().enumerate() {
            let last_col = ci == 6;
            let cell = match *maybe_date {
                Some(d) => day_cell(
                    s,
                    k,
                    cal,
                    d,
                    filter,
                    selected_date == Some(d),
                    d == tab_date,
                    sym,
                    pill_max_w,
                    max_pills,
                    cell_h,
                    stacked,
                    last_col,
                    last_row,
                ),
                None => blank_cell(k, cell_h, last_col, last_row),
            };
            week_row = week_row.child(cell);
        }
        body = body.child(week_row);
    }

    col().w_full().child(header).child(body)
}

fn blank_cell(k: &Kit, cell_h: f32, last_col: bool, last_row: bool) -> El {
    let c = el().grow(1.0).w(0.0).h(cell_h).fill(theme::tint(k));
    cell_rules(k, c, last_col, last_row)
}

fn cell_rules(k: &Kit, cell: El, last_col: bool, last_row: bool) -> El {
    let right = if last_col { 0.0 } else { 1.0 };
    let bottom = if last_row { 0.0 } else { 1.0 };
    if right == 0.0 && bottom == 0.0 {
        cell
    } else {
        cell.border_sides([0.0, right, bottom, 0.0], k.c.border_weak)
    }
}

#[allow(clippy::too_many_arguments)]
fn day_cell(
    s: &App,
    k: &Kit,
    cal: &CalendarMonth,
    d: Date,
    filter: CalendarFilter,
    selected: bool,
    is_tab_stop: bool,
    sym: crate::model::MoneyFmt<'_>,
    pill_max_w: f32,
    max_pills: usize,
    cell_h: f32,
    stacked: bool,
    last_col: bool,
    last_row: bool,
) -> El {
    let in_month = d.year() == cal.year && d.month() == cal.month;
    let is_today = d == s.today;
    let day_entries: Vec<&CalendarEntry> = if in_month {
        cal.entries_on(d, filter)
    } else {
        Vec::new()
    };

    let day_ink = if !in_month {
        k.c.text_faint
    } else if selected || is_today {
        k.c.text_accent
    } else {
        k.c.text_base
    };
    let day_num = text(d.day().to_string())
        .font(theme::tabular(if in_month { k.ty.small_medium } else { k.ty.small }))
        .color(day_ink)
        .align(Align::Center)
        .single_line();
    let day_head = if is_today && in_month {
        row()
            .items_center()
            .justify_center()
            .gap(4.0)
            .child(day_num)
            .child(el().size(4.0, 4.0).radius(2.0).fill(k.c.text_accent).a11y_hidden())
    } else {
        row().items_center().justify_center().child(day_num)
    };

    let mut content = col()
        .w_full()
        .h_full()
        .py(4.0)
        .px(4.0)
        .gap(4.0)
        .items_center()
        .child(day_head);

    if in_month && !day_entries.is_empty() {
        let (shown_n, overflow) = if day_entries.len() <= max_pills {
            (day_entries.len(), 0)
        } else {
            (max_pills - 1, day_entries.len() - (max_pills - 1))
        };
        let pill_h = if cell_h < 76.0 { 18.0 } else { 20.0 };
        for entry in day_entries.iter().take(shown_n) {
            content = content.child(entry_pill(k, entry, sym, pill_max_w, pill_h, d));
        }
        if overflow > 0 {
            content = content.child(
                text(format!("{overflow} more"))
                    .font(TextStyle { size: 11.0, line_height: 14.0, ..k.ty.small })
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .max_w(pill_max_w)
                    .align(Align::Center)
                    .a11y_hidden(),
            );
        }
    }

    let a11y = day_a11y_label(d, in_month, is_today, &day_entries, sym);
    let bg = if selected && in_month {
        theme::selected(k)
    } else if !in_month {
        theme::tint(k)
    } else {
        Color::TRANSPARENT
    };

    let mut cell = col()
        .key(format!("cashflow/calendar/day-{}", d.iso()))
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .h(cell_h)
        .fill(bg)
        .role("gridcell")
        .label(a11y)
        .a11y_selected(selected && in_month)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            s.select_calendar_date(d, stacked, tx);
            if !in_month {
                tx.instant();
            }
        })
        .child(content);

    if selected && in_month {
        cell = cell.border(2.0, k.c.border_focus);
    } else {
        cell = cell_rules(k, cell.hover_fill(k.c.hover).press_fill(k.c.pressed), last_col, last_row);
    }

    if in_month {
        cell = cell
            .focusable(true)
            .tab_index(if is_tab_stop { 0 } else { -1 })
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                handle_day_key(s, d, ev, stacked, tx)
            });
        k.focus_ring(cell, 2.0, -2.0)
    } else {
        cell
    }
}

fn handle_day_key(
    s: &mut App,
    d: Date,
    ev: &KeyEvent,
    stacked: bool,
    tx: &mut Tx,
) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let next = match ev.key {
        Key::Left => d.checked_add_days(-1),
        Key::Right => d.checked_add_days(1),
        Key::Up => d.checked_add_days(-7),
        Key::Down => d.checked_add_days(7),
        Key::Home => d.checked_add_days(-i64::from(d.weekday_sun0())),
        Key::End => d.checked_add_days(6 - i64::from(d.weekday_sun0())),
        Key::PageUp => d.checked_shift_months(-1, d.day(), false),
        Key::PageDown => d.checked_shift_months(1, d.day(), false),
        Key::Enter => {
            s.select_calendar_date(d, stacked, tx);
            return true;
        }
        Key::Text(ref t) if t == " " => {
            s.select_calendar_date(d, stacked, tx);
            return true;
        }
        _ => return false,
    };
    if let Some(target) = next {
        s.arrow_calendar_date(target, tx);
    }
    true
}

fn entry_pill(k: &Kit, entry: &CalendarEntry, sym: crate::model::MoneyFmt<'_>, max_w: f32, pill_h: f32, day: Date) -> El {
    let recorded = entry.status.is_recorded();
    let base_style = theme::tabular(TextStyle { size: 11.0, line_height: 14.0, ..k.ty.small_medium });
    let extra_w = if recorded { 12.0 } else { 0.0 };
    let text_room = (max_w - 8.0 - extra_w).max(16.0);
    let (label, style) = match (entry.kind, entry.amount) {
        (EntryKind::Income, Some(m)) => fit_pill_amount(m, sym, true, base_style, text_room),
        (EntryKind::Bill, Some(m)) => fit_pill_amount(m, sym, false, base_style, text_room),
        (_, None) => {
            let full = "Unknown";
            if rune::text::measure(full, &[], base_style, None).0 <= text_room {
                (full.to_owned(), base_style)
            } else {
                ("?".to_owned(), base_style)
            }
        }
    };

    // Recorded entries use a quiet outlined pill with a leading check mark so part-recorded
    // months can be read from the grid in both themes without relying on colour alone.
    let (fill, border, ink) = match (entry.kind, entry.status, entry.amount) {
        (EntryKind::Income, EntryStatus::Recorded, _) => (
            Color::TRANSPARENT,
            Some(crate::ui::gain(k).alpha(if k.dark { 0.42 } else { 0.34 })),
            crate::ui::gain(k),
        ),
        (EntryKind::Income, EntryStatus::PendingReview | EntryStatus::DueNotRecorded, _) => (
            k.c.warning.fg.alpha(if k.dark { 0.22 } else { 0.12 }),
            None,
            k.c.warning.fg,
        ),
        (EntryKind::Income, _, _) => (
            crate::ui::gain(k).alpha(if k.dark { 0.22 } else { 0.12 }),
            None,
            crate::ui::gain(k),
        ),
        (EntryKind::Bill, EntryStatus::Recorded, _) => (
            Color::TRANSPARENT,
            Some(k.c.border_strong),
            k.c.text_muted,
        ),
        (EntryKind::Bill, _, None) => (theme::tint(k), None, k.c.text_muted),
        (EntryKind::Bill, _, Some(_)) => (
            k.c.text_accent.alpha(if k.dark { 0.22 } else { 0.11 }),
            None,
            k.c.text_accent,
        ),
    };

    let mut pill = row()
        .key(format!("cashflow/calendar/pill-{}-{}", day.iso(), entry.id.key_suffix()))
        .h(pill_h)
        .px(4.0)
        .max_w(max_w)
        .radius(k.radius.sm)
        .fill(fill)
        .items_center()
        .justify_center()
        .a11y_hidden();
    if let Some(bc) = border {
        pill = pill.border(1.0, bc);
    }
    if recorded {
        pill = pill.child(rune::icon(&crate::ui::icons::CHECK, 10.0).color(ink).a11y_hidden());
    }
    pill.child(
        text(label)
            .font(style)
            .color(ink)
            .single_line()
            .truncate()
            .min_w(0.0),
    )
}

/// Formats a whole-unit pill amount, switching to compact form and scaling down slightly if
/// needed so long currencies and large figures never wrap, clip, or overflow a cell.
fn fit_pill_amount(m: Money, sym: crate::model::MoneyFmt<'_>, plus: bool, base: TextStyle, room: f32) -> (String, TextStyle) {
    if sym.is_hidden() {
        let masked = crate::model::MASK.to_owned();
        let mut style = base;
        for _ in 0..3 {
            let w = rune::text::measure(&masked, &[], style, None).0;
            if w <= room || style.size <= 9.0 { break; }
            style.size = (style.size * (room / w)).max(9.0);
        }
        return (masked, style);
    }
    let prefix = if plus { "+" } else { "" };
    let whole = format!("{prefix}{}", m.format_whole(sym));
    if rune::text::measure(&whole, &[], base, None).0 <= room {
        return (whole, base);
    }
    let compact = format!("{prefix}{}", m.format_compact(sym));
    let mut style = base;
    for _ in 0..3 {
        let w = rune::text::measure(&compact, &[], style, None).0;
        if w <= room || style.size <= 9.0 {
            break;
        }
        style.size = (style.size * (room / w)).max(9.0);
    }
    (compact, style)
}

fn day_a11y_label(d: Date, in_month: bool, is_today: bool, entries: &[&CalendarEntry], sym: crate::model::MoneyFmt<'_>) -> String {
    let wd = WEEKDAYS_FULL[d.weekday_sun0() as usize];
    if !in_month {
        return format!("{wd}, {}, switch to {} {}", d.short(), d.month_long(), d.year());
    }
    let today_tag = if is_today { ", today" } else { "" };
    if entries.is_empty() {
        return format!("{wd}, {}{today_tag}, no entries", d.short());
    }
    let parts: Vec<String> = entries
        .iter()
        .map(|e| {
            let amt = match (e.kind, e.amount) {
                (EntryKind::Income, Some(m)) => sym.format_prefixed("+", m),
                (EntryKind::Bill, Some(m)) => m.format(sym),
                (_, None) => "amount unknown".to_owned(),
            };
            let status_tag = match e.status {
                EntryStatus::Recorded => ", recorded",
                EntryStatus::UsuallyLoggedByNow => ", usually logged by now",
                EntryStatus::PendingReview => ", needs review",
                EntryStatus::DueNotRecorded => ", not recorded yet",
                EntryStatus::Estimated if e.amount.is_some() => ", estimated",
                EntryStatus::Estimated | EntryStatus::Scheduled => "",
            };
            format!("{} {amt}{status_tag}", e.title)
        })
        .collect();
    format!("{wd}, {}{today_tag}: {}", d.short(), parts.join(", "))
}
