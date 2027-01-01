//! Cash flow › Calendar view (issue #23): scheduled income and recurring bill reminders
//! together by month, with separate totals, a monthly grid, and a virtualized dated list.

use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, Menu, MenuItem, SegmentedControl};

use super::calendar_actions::resolve_selection;
use super::calendar_grid::grid;
use super::calendar_list::list;
use super::months::note;
use crate::app::App;
use crate::instant::PickNow;
use crate::model::cashflow_calendar::{CalendarFilter, CalendarMonth};
use crate::model::{Date, Money};
use crate::ui::{EmptyState, Layout, buttons, headline_label, icons, theme};

/// Toolbar context control for Calendar: the same `expenses::period::trigger` button beside the
/// title divider as By month and Income, followed by previous/next month buttons (and `Today`
/// when viewing another month). Usable in read-only newer books.
pub fn month_context(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let _looking = crate::ui::edits::looking();
    let (year, month) = s.calendar_month();
    let first = Date::new(year, month, 1).unwrap_or_else(|| s.today.first_of_month());
    let label = first.month_year();
    let open = s.cashflow.calendar.month_menu;

    let trigger = crate::expenses::period::trigger(k, &label, |s: &mut App, _: &mut Tx| {
        s.cashflow.calendar.month_menu = !s.cashflow.calendar.month_menu;
    })
    .key("cashflow/calendar/month-button")
    .label(format!("Calendar month, {} {}", first.month_long(), first.year()));

    let mut m = Menu::new("cashflow/calendar/month-menu")
        .trigger(trigger)
        .open(open)
        .min_width(217.0)
        .max_width(217.0)
        .focus_return("cashflow/calendar/month-button")
        .on_close(|s: &mut App| s.cashflow.calendar.month_menu = false);

    if open {
        let this_month = s.today.first_of_month();
        let on_this_month = (year, month) == (this_month.year(), this_month.month());
        m = m
            .item(
                MenuItem::new(format!("This month ({})", this_month.month_year()))
                    .key("cashflow/calendar/month-this")
                    .checked(on_this_month)
                    .on_select(|s: &mut App| s.go_calendar_today()),
            )
            .separator()
            .group_label("Months");
        let mut quick: Vec<Date> = (-2..=10)
            .filter_map(|delta| this_month.checked_shift_months(delta, 1, false))
            .collect();
        if !quick.contains(&first) {
            quick.push(first);
            quick.sort_unstable();
        }
        for d in quick {
            let (dy, dm) = (d.year(), d.month());
            m = m.item(
                MenuItem::new(format!("{} {}", d.month_long(), d.year()))
                    .key(format!("cashflow/calendar/month-{dy}-{dm:02}"))
                    .checked(dy == year && dm == month)
                    .on_select(move |s: &mut App| s.set_calendar_month(dy, dm, None)),
            );
        }
        m = m.separator().item(
            MenuItem::new("Choose month\u{2026}")
                .key("cashflow/calendar/month-choose")
                .on_select(|s: &mut App| s.open_calendar_choose_month()),
        );
    }

    let can_prev = first.checked_shift_months(-1, 1, false).is_some();
    let can_next = first.checked_shift_months(1, 1, false).is_some();
    let prev = IconButton::new(&icons::CHEVRON_LEFT)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(rune_kit::ControlSize::Small)
        .label("Previous month")
        .disabled(!can_prev)
        .on_press(|s: &mut App, _: &mut Tx| s.step_calendar_month(-1))
        .build(k)
        .key("cashflow/calendar/prev-month");
    let next = IconButton::new(&icons::CHEVRON_RIGHT)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(rune_kit::ControlSize::Small)
        .label("Next month")
        .disabled(!can_next)
        .on_press(|s: &mut App, _: &mut Tx| s.step_calendar_month(1))
        .build(k)
        .key("cashflow/calendar/next-month");

    let on_today_month = (year, month) == (s.today.year(), s.today.month());
    let today_btn = (!on_today_month).then(|| {
        buttons::section_action("Today")
            .on_press(|s: &mut App, _: &mut Tx| s.go_calendar_today())
            .build(k)
            .key("cashflow/calendar/today-button")
            .label(format!("Go to {}", s.today.month_year()))
    });

    row()
        .items_center()
        .gap(4.0)
        .child(m.build(k, layer))
        .child(prev)
        .child(next)
        .children(today_btn)
}

/// Builds the Calendar page sections.
pub fn page(s: &App, k: &Kit, layout: Layout, compact: bool) -> Vec<El> {
    let cal = s.calendar_data();
    if !cal.has_any_sources {
        return vec![empty_book(k)];
    }

    let filter = s.cashflow.calendar.filter;
    let (selected_date, selected_entry) = resolve_selection(&cal, &s.cashflow.calendar);
    let stacked = layout.width < 780.0;

    let strip = summary_strip(s, k, &cal, filter, layout, compact);

    let (grid_w, cell_h, max_list_h) = if layout.wide() {
        let gw = (layout.width * 0.58).round();
        let ch = layout.size(80.0, 108.0);
        let lh = ch * cal.weeks.len() as f32;
        (gw, ch, lh)
    } else if stacked {
        (layout.width, 80.0, 260.0)
    } else {
        let gw = ((layout.width - 24.0) * 0.60).round();
        let ch = 80.0;
        let lh = ch * cal.weeks.len() as f32;
        (gw, ch, lh)
    };

    let (list_el, list_row_h, list_visible) = list(s, k, &cal, filter, selected_date, selected_entry, max_list_h);
    let grid_el = grid(
        s,
        k,
        &cal,
        filter,
        selected_date,
        grid_w,
        cell_h,
        stacked,
        list_row_h,
        list_visible,
    );
    let footnote = note(
        k,
        "Only scheduled income and bills with a reminder appear here. Bill estimates use the last amount logged for each reminder.",
    )
    .key("cashflow/calendar/note");

    let left = col().w_full().gap(12.0).child(grid_el).child(footnote);

    let main = if stacked {
        col().key("cashflow/calendar/body").w_full().gap(24.0).child(left).child(list_el)
    } else {
        let gap = if layout.wide() { layout.gap() } else { 24.0 };
        row()
            .key("cashflow/calendar/body")
            .w_full()
            .gap(gap)
            .items_start()
            .child(left.w(grid_w).min_w(0.0))
            .child(list_el.grow(1.0).w(0.0).min_w(0.0))
    };

    vec![strip, main]
}

fn empty_book(k: &Kit) -> El {
    EmptyState::new(
        "Nothing scheduled yet",
        "Add an income schedule or a recurring bill reminder to see paydays and upcoming bills together by month.",
    )
    .icon(&icons::CALENDAR)
    .before_edit_action("cashflow/calendar/empty-reminder", "New reminder", |s: &mut App, tx: &mut Tx| {
        s.open_new_reminder(tx);
    })
    .action_icon(&icons::PLUS)
    .action("cashflow/calendar/empty-schedule", "New schedule", |s: &mut App, tx: &mut Tx| {
        s.open_new_schedule(tx);
    })
    .build(k)
    .key("cashflow/calendar/empty")
}

/// Summary strip: separate Income and Bills totals on the left, `All | Income | Bills` on the right.
fn summary_strip(
    s: &App,
    k: &Kit,
    cal: &CalendarMonth,
    filter: CalendarFilter,
    layout: Layout,
    compact: bool,
) -> El {
    let sym = s.symbol();
    let fig_size = if compact { 24.0 } else { layout.size(28.0, 36.0) };
    let fig_w = if compact {
        ((layout.width - 180.0) * 0.5).max(120.0)
    } else if layout.wide() {
        layout.size(220.0, 320.0)
    } else {
        210.0
    };

    let income_block = (filter != CalendarFilter::Bills).then(|| {
        let (title, amount, sub, spoken) = income_summary(cal, sym);
        total_block(k, "cashflow/calendar/stat-income", crate::ui::gain(k), title, amount, sub, sym, fig_w, fig_size, spoken)
    });
    let bills_block = (filter != CalendarFilter::Income).then(|| {
        let (title, amount, sub, spoken) = bills_summary(cal, sym);
        total_block(k, "cashflow/calendar/stat-bills", theme::blue(k), title, amount, sub, sym, fig_w, fig_size, spoken)
    });

    let mut left = row().gap(if compact { 12.0 } else { 24.0 }).items_start().flex_wrap().grow(1.0).min_w(0.0);
    if let Some(inc) = income_block {
        left = left.child(inc);
    }
    if filter == CalendarFilter::All {
        left = left.child(el().w(1.0).h(if compact { 44.0 } else { 52.0 }).fill(k.c.border_weak).a11y_hidden());
    }
    if let Some(bills) = bills_block {
        left = left.child(bills);
    }

    let filter_labels = &["All", "Income", "Bills"];
    let filter_ctrl = {
        let _looking = crate::ui::edits::looking();
        SegmentedControl::new(filter_labels, Some(filter.index()))
            .label("Show on calendar")
            .width(Some(theme::segments_width(k, filter_labels)))
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
                s.set_calendar_filter(CalendarFilter::from_index(i));
            })
            .build(&theme::segments(k))
            .key("cashflow/calendar/filter")
    };

    row()
        .key("cashflow/calendar/summary")
        .w_full()
        .gap(16.0)
        .items_center()
        .flex_wrap()
        .child(left)
        .child(filter_ctrl)
}

#[allow(clippy::too_many_arguments)]
fn total_block(
    k: &Kit,
    key: &str,
    dot: Color,
    title: &str,
    amount: Option<Money>,
    sub: Option<String>,
    sym: &str,
    width: f32,
    size: f32,
    spoken: String,
) -> El {
    let head = row()
        .gap(8.0)
        .items_center()
        .child(el().size(8.0, 8.0).radius(4.0).fill(dot).a11y_hidden())
        .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted).single_line());
    let figure = match amount {
        Some(m) => headline_label(k, Some(m), &m.format(sym), &m.format_compact(sym), width, size),
        None => text("\u{2014}").font(theme::display(size)).color(k.c.text_muted),
    };
    col()
        .key(key.to_owned())
        .min_w(0.0)
        .gap(4.0)
        .label(spoken)
        .child(head)
        .child(figure)
        .children(sub.map(|w| text(w).font(k.ty.small).color(k.c.text_muted).wrap()))
}

fn income_summary(cal: &CalendarMonth, sym: &str) -> (&'static str, Option<Money>, Option<String>, String) {
    let review_suffix = match cal.pending_income_count {
        0 => String::new(),
        1 => " \u{b7} 1 to review".to_owned(),
        n => format!(" \u{b7} {n} to review"),
    };
    if cal.scheduled_income_count > 0 && cal.recorded_income_count > 0 {
        let sub = format!("{} already recorded{review_suffix}", cal.recorded_income.format(sym));
        let spoken = format!("Scheduled income: {}, {sub}", cal.scheduled_income.format(sym));
        ("Scheduled income", Some(cal.scheduled_income), Some(sub), spoken)
    } else if cal.scheduled_income_count > 0 {
        let sub = match cal.pending_income_count {
            0 => None,
            1 => Some("1 payment to review".to_owned()),
            n => Some(format!("{n} payments to review")),
        };
        let spoken = format!("Scheduled income: {}", cal.scheduled_income.format(sym));
        ("Scheduled income", Some(cal.scheduled_income), sub, spoken)
    } else if cal.recorded_income_count > 0 {
        let spoken = format!("Recorded income: {}, from schedules", cal.recorded_income.format(sym));
        ("Recorded income", Some(cal.recorded_income), Some("From schedules".to_owned()), spoken)
    } else if cal.is_past() {
        ("Recorded income", None, Some("None recorded".to_owned()), "Recorded income: none".to_owned())
    } else {
        ("Scheduled income", None, Some("None scheduled".to_owned()), "Scheduled income: none".to_owned())
    }
}

fn bills_summary(cal: &CalendarMonth, sym: &str) -> (&'static str, Option<Money>, Option<String>, String) {
    let unknown_words = match cal.unknown_bills_count {
        0 => None,
        1 => Some("1 bill has no amount yet".to_owned()),
        n => Some(format!("{n} bills have no amount yet")),
    };
    let has_unrecorded = cal.estimated_bills_count > 0 || cal.unknown_bills_count > 0;
    if has_unrecorded && cal.recorded_bills_count > 0 {
        let rec = format!("{} already recorded", cal.recorded_bills.format(sym));
        let sub = match unknown_words {
            Some(u) => format!("{rec} \u{b7} {u}"),
            None => rec,
        };
        let amt = (cal.estimated_bills_count > 0).then_some(cal.estimated_bills);
        let amt_words = amt.map_or_else(|| "none with a known amount".to_owned(), |m| m.format(sym));
        let spoken = format!("Estimated bills: {amt_words}, {sub}");
        ("Estimated bills", amt, Some(sub), spoken)
    } else if has_unrecorded {
        let amt = (cal.estimated_bills_count > 0).then_some(cal.estimated_bills);
        let spoken = match (amt, &unknown_words) {
            (Some(m), Some(u)) => format!("Estimated bills: {}, {u}", m.format(sym)),
            (Some(m), None) => format!("Estimated bills: {}", m.format(sym)),
            (None, Some(u)) => format!("Estimated bills: {u}"),
            (None, None) => "Estimated bills: none".to_owned(),
        };
        ("Estimated bills", amt, unknown_words, spoken)
    } else if cal.recorded_bills_count > 0 {
        let spoken = format!("Recorded bills: {}, from reminders", cal.recorded_bills.format(sym));
        ("Recorded bills", Some(cal.recorded_bills), Some("From reminders".to_owned()), spoken)
    } else if cal.is_past() {
        ("Recorded bills", None, Some("None recorded".to_owned()), "Recorded bills: none".to_owned())
    } else {
        ("Estimated bills", None, Some("No reminders".to_owned()), "Estimated bills: none".to_owned())
    }
}
