//! Cash flow › Calendar view (issue #23): scheduled income and recurring bill reminders
//! together by month, with separate totals, a monthly grid, and a virtualized dated list.

use rune::{Color, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Menu, MenuItem, SegmentedControl};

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
                    .on_select_tx(|s: &mut App, tx: &mut Tx| s.go_calendar_today(tx)),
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
                    .checked(!on_this_month && dy == year && dm == month)
                    .on_select_tx(move |s: &mut App, tx: &mut Tx| s.set_calendar_month_tx(dy, dm, None, tx)),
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
        .control_size(ControlSize::Small)
        .label("Previous month")
        .disabled(!can_prev)
        .on_press(|s: &mut App, tx: &mut Tx| s.step_calendar_month(-1, tx))
        .build(k)
        .key("cashflow/calendar/prev-month");
    let next = IconButton::new(&icons::CHEVRON_RIGHT)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label("Next month")
        .disabled(!can_next)
        .on_press(|s: &mut App, tx: &mut Tx| s.step_calendar_month(1, tx))
        .build(k)
        .key("cashflow/calendar/next-month");

    let on_today_month = (year, month) == (s.today.year(), s.today.month());
    let today_btn = (!on_today_month).then(|| {
        buttons::section_action("Today")
            .on_press(|s: &mut App, tx: &mut Tx| s.go_calendar_today(tx))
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
        (layout.width, 72.0, 260.0)
    } else {
        let gw = ((layout.width - 24.0) * 0.60).round();
        let ch = 80.0;
        let lh = ch * cal.weeks.len() as f32;
        (gw, ch, lh)
    };

    s.cashflow.calendar.list_cell_h.set((!stacked).then_some(cell_h));
    let list_el = list(s, k, &cal, filter, selected_date, selected_entry, max_list_h);
    let grid_el = grid(s, k, &cal, filter, selected_date, grid_w, cell_h, stacked);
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

    let mut sections = vec![strip];
    if let Some(bar) = feedback_bar(s, k, compact) {
        sections.push(bar);
    }
    sections.push(main);
    sections
}

fn feedback_bar(s: &App, k: &Kit, compact: bool) -> Option<El> {
    if let Some(undo) = &s.cashflow.calendar.undo {
        let mut actions = row().gap(4.0).items_center();
        if let Some(target_date) = undo.moved_to {
            let sid = undo.schedule;
            let nominal = undo.nominal;
            actions = actions.child(
                Button::new("Show payment")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Small)
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        s.show_calendar_moved_payment(target_date, sid, nominal, tx);
                    })
                    .build(k)
                    .key("cashflow/calendar/undo-show"),
            );
        }
        actions = actions
            .child(
                Button::new("Undo")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Small)
                    .disabled(crate::ui::edits::locked())
                    .on_press(|s: &mut App, tx: &mut Tx| s.undo_calendar_exception(tx))
                    .build(k)
                    .key("cashflow/calendar/undo"),
            )
            .child(
                buttons::section_action("Dismiss")
                    .on_press(|s: &mut App, _: &mut Tx| s.cashflow.calendar.undo = None)
                    .build(k)
                    .key("cashflow/calendar/undo-dismiss"),
            );
        return Some(
            crate::ui::Banner::Info
                .row(k, compact)
                .key("cashflow/calendar/undo-bar")
                .role("status")
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(undo.message.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(actions),
        );
    }
    let msg = s.cashflow.calendar.status.as_ref()?;
    Some(
        crate::ui::Banner::Info
            .row(k, compact)
            .key("cashflow/calendar/status-bar")
            .role("status")
            .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(text(msg.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
            .child(
                buttons::section_action("Dismiss")
                    .on_press(|s: &mut App, _: &mut Tx| s.cashflow.calendar.status = None)
                    .build(k)
                    .key("cashflow/calendar/status-dismiss"),
            ),
    )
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
    let sym = s.money_fmt();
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
            .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| {
                s.set_calendar_filter_tx(CalendarFilter::from_index(i), tx);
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
    sym: crate::model::MoneyFmt<'_>,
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

fn fmt_sum(m: Option<Money>, sym: crate::model::MoneyFmt<'_>) -> String {
    m.map_or_else(|| "too large to total".to_owned(), |v| v.format(sym))
}

fn spoken_summary(title: &str, amount: Option<Money>, sub: Option<&str>, sym: crate::model::MoneyFmt<'_>) -> String {
    match (amount, sub) {
        (Some(m), Some(s)) => format!("{title}: {}, {s}", m.format(sym)),
        (Some(m), None) => format!("{title}: {}", m.format(sym)),
        (None, Some(s)) => format!("{title}: {s}"),
        (None, None) => format!("{title}: none"),
    }
}

fn income_summary(cal: &CalendarMonth, sym: crate::model::MoneyFmt<'_>) -> (&'static str, Option<Money>, Option<String>, String) {
    let mut parts: Vec<String> = Vec::new();
    let (title, amount) = if cal.is_past() {
        let amt = (cal.recorded_income_count > 0).then_some(cal.recorded_income).flatten();
        if cal.recorded_income_count > 0 && cal.recorded_income.is_none() {
            parts.push("Too large to total".to_owned());
        }
        if cal.scheduled_income_count > 0 {
            let label = if cal.pending_income_count == cal.scheduled_income_count {
                format!("{} to review", fmt_sum(cal.scheduled_income, sym))
            } else {
                format!("{} not recorded yet", fmt_sum(cal.scheduled_income, sym))
            };
            parts.push(label);
            if cal.pending_income_count > 0 && cal.pending_income_count < cal.scheduled_income_count {
                parts.push(format!("{} to review", cal.pending_income_count));
            }
        } else if cal.recorded_income_count > 0 && cal.recorded_income.is_some() {
            parts.push("From schedules".to_owned());
        } else if cal.recorded_income_count == 0 {
            parts.push("None recorded".to_owned());
        }
        ("Recorded income", amt)
    } else if cal.scheduled_income_count > 0 {
        if cal.scheduled_income.is_none() {
            parts.push("Too large to total".to_owned());
        }
        if cal.recorded_income_count > 0 {
            parts.push(format!("{} already recorded", fmt_sum(cal.recorded_income, sym)));
        }
        if cal.pending_income_count > 0 {
            let p = cal.pending_income_count;
            parts.push(if parts.is_empty() {
                if p == 1 { "1 payment to review".to_owned() } else { format!("{p} payments to review") }
            } else {
                format!("{p} to review")
            });
        }
        if cal.due_unrecorded_income_count > 0 {
            let n = cal.due_unrecorded_income_count;
            parts.push(format!("{n} not recorded yet"));
        }
        ("Scheduled income", cal.scheduled_income)
    } else if cal.recorded_income_count > 0 {
        parts.push(if cal.recorded_income.is_none() { "Too large to total" } else { "From schedules" }.to_owned());
        ("Recorded income", cal.recorded_income)
    } else {
        parts.push("None scheduled".to_owned());
        ("Scheduled income", None)
    };
    let sub = (!parts.is_empty()).then(|| parts.join(" \u{b7} "));
    let spoken = spoken_summary(title, amount, sub.as_deref(), sym);
    (title, amount, sub, spoken)
}

fn bills_summary(cal: &CalendarMonth, sym: crate::model::MoneyFmt<'_>) -> (&'static str, Option<Money>, Option<String>, String) {
    let unknown_words = match cal.unknown_bills_count {
        0 => None,
        1 => Some("1 bill has no amount yet".to_owned()),
        n => Some(format!("{n} bills have no amount yet")),
    };
    let mut parts: Vec<String> = Vec::new();
    let (title, amount) = if cal.is_past() {
        let amt = (cal.recorded_bills_count > 0).then_some(cal.recorded_bills).flatten();
        if cal.recorded_bills_count > 0 && cal.recorded_bills.is_none() {
            parts.push("Too large to total".to_owned());
        }
        if cal.estimated_bills_count > 0 {
            parts.push(format!("{} estimated unlogged", fmt_sum(cal.estimated_bills, sym)));
        }
        if let Some(u) = unknown_words {
            parts.push(u);
        }
        if parts.is_empty() {
            parts.push(if cal.recorded_bills_count > 0 { "From reminders" } else { "None recorded" }.to_owned());
        }
        ("Recorded bills", amt)
    } else if cal.estimated_bills_count > 0 || cal.unknown_bills_count > 0 {
        let amt = (cal.estimated_bills_count > 0).then_some(cal.estimated_bills).flatten();
        if cal.estimated_bills_count > 0 && cal.estimated_bills.is_none() {
            parts.push("Too large to total".to_owned());
        }
        if cal.recorded_bills_count > 0 {
            parts.push(format!("{} already recorded", fmt_sum(cal.recorded_bills, sym)));
        }
        if let Some(u) = unknown_words {
            parts.push(u);
        }
        ("Estimated bills", amt)
    } else if cal.recorded_bills_count > 0 {
        parts.push(if cal.recorded_bills.is_none() { "Too large to total" } else { "From reminders" }.to_owned());
        ("Recorded bills", cal.recorded_bills)
    } else {
        parts.push("No reminders".to_owned());
        ("Estimated bills", None)
    };
    let sub = (!parts.is_empty()).then(|| parts.join(" \u{b7} "));
    let spoken = spoken_summary(title, amount, sub.as_deref(), sym);
    (title, amount, sub, spoken)
}
