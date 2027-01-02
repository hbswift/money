//! A month in a form (a goal's target month, an event's first and last): a field naming it and,
//! while open, a popover with the twelve months, the year and Done.
//!
//! Keys under the field's own `key`: `/month` (the field), `/month-{1..12}`, `/year-less`,
//! `/year-more`, `/clear-month`, `/month-done`.

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit, Placement, Popover};

use crate::app::App;
use crate::model::Date;
use crate::model::life_events::YearMonth;
use crate::ui::{icons, theme};

/// What was done with the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The field was pressed: open the popover, or close it.
    Toggle,
    /// A month or a year was chosen in the popover, not yet taken.
    Draft(YearMonth),
    /// Done: the field takes the popover's month.
    Done,
    Clear,
    /// Escape, or a press elsewhere.
    Close,
}

pub struct MonthField<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub value: Option<YearMonth>,
    /// What the field says with no month.
    pub none: &'a str,
    /// The popover's month while it is open.
    pub draft: Option<YearMonth>,
    /// The first and last year offered.
    pub years: (i32, i32),
    /// Whether the popover has "Clear month".
    pub clear: bool,
}

impl MonthField<'_> {
    pub fn build(self, k: &Kit, layer: &mut Vec<El>, act: impl Fn(&mut App, Pick) + Copy + 'static) -> El {
        let key = self.key;
        let value = self.value.and_then(|(y, m)| Date::new(y, m, 1));
        let words = value.map_or(self.none.to_owned(), |d| d.month_year());
        let off = crate::ui::edits::locked();
        let height = k.metrics.field.unwrap_or_else(|| rune_kit::FieldMetrics::kit(k)).height;
        let trigger = row().key(format!("{key}/month")).w_full().h(height).px(12.0).gap(8.0).items_center().radius(k.radius.md)
            .border(1.0, k.c.border_base).fill(k.c.bg_base).role("button").focusable(!off).disabled(off)
            .label(format!("{}, {words}", self.label))
            .child(icon(&icons::CALENDAR, 16.0).color(k.c.icon_muted))
            .child(text(words).font(theme::tabular(k.ty.ui)).color(if value.is_some() { k.c.text_base } else { k.c.text_muted }).grow(1.0))
            .child(icon(&icons::CHEVRON_DOWN, 12.0).color(k.c.icon_muted));
        let trigger = if off { trigger } else {
            trigger.hover(k.c.hover).press(k.c.pressed).press_on_return().cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App, _: &mut Tx| act(s, Pick::Toggle))
        };
        let trigger = k.disabled_dim(k.focus_ring(trigger, 2.0, 2.0), off);
        // The same popover open or closed, so the field keeps the focus when it closes it.
        let popover = Popover::new(format!("{key}/month-picker")).trigger(trigger).label(self.label.to_owned()).open(self.draft.is_some())
            .focus_return_key(format!("{key}/month"));
        let Some((year, month)) = self.draft else { return popover.build(k, layer).w_full() };
        let (first, last) = self.years;
        let mut grid = col().w_full().gap(4.0).role("radiogroup").label("Month");
        for r in 0..3u32 {
            let mut line = row().w_full().gap(4.0);
            for c in 0..4u32 {
                let m = r * 4 + c + 1;
                let on = m == month;
                let name = crate::model::month_short(m);
                let cell = row().key(format!("{key}/month-{m}")).grow(1.0).w(0.0).h(28.0).center().radius(k.radius.md)
                    .fill(if on { k.c.bg_accent } else { theme::tint(k) }).role("radio").a11y_selected(on).focusable(true).press_on_return()
                    .label(name).cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut App, _: &mut Tx| act(s, Pick::Draft((year, m))))
                    .child(text(name).font(k.ty.small_medium).color(if on { k.c.white } else { k.c.text_base }));
                let cell = if on {
                    cell.hover(k.c.contrast_hover).press(k.c.contrast_pressed)
                } else {
                    cell.hover(k.c.hover).press(k.c.pressed)
                };
                line = line.child(k.focus_ring(cell, 2.0, 1.0));
            }
            grid = grid.child(line);
        }
        // Return presses each button here; without it the form's own button would take the key and
        // save the form without the month.
        let step = |glyph: &'static rune::Icon, name: &str, other: &str, label: &str, to: i32, limit: i32, on: bool| {
            let other = format!("{key}/{other}");
            rune_kit::IconButton::new(glyph).variant(rune_kit::IconButtonVariant::GhostMuted).control_size(rune_kit::ControlSize::Small)
                .label(label.to_owned()).disabled(!on)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    act(s, Pick::Draft((to, month)));
                    // The arrow goes off at the last year: focus stays beside it, not on January.
                    if to == limit { tx.focus(other.clone(), true); }
                })
                .build(k).key(format!("{key}/{name}")).press_on_return()
        };
        let years = row().w_full().items_center().label("Year")
            .child(text("Year").font(k.ty.small).color(k.c.text_muted).grow(1.0))
            .child(step(&icons::CHEVRON_LEFT, "year-less", "year-more", "One year earlier", year.saturating_sub(1), first, year > first))
            .child(text(year.to_string()).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).w(52.0).align(Align::Center))
            .child(step(&icons::CHEVRON_RIGHT, "year-more", "year-less", "One year later", year.saturating_add(1), last, year < last));
        let clear = self.clear.then(|| Button::new("Clear month").variant(ButtonVariant::Neutral)
            .on_press(move |s: &mut App, _: &mut Tx| act(s, Pick::Clear)).build(k).key(format!("{key}/clear-month")).press_on_return());
        let body = col().w(232.0).gap(8.0)
            .child(text("Month").font(k.ty.small).color(k.c.text_muted))
            .child(grid)
            .child(years)
            .child(row().w_full().gap(8.0).pt(4.0).items_center()
                .children(clear)
                .child(el().grow(1.0))
                .child(Button::new("Done").variant(ButtonVariant::Contrast).on_press(move |s: &mut App, _: &mut Tx| act(s, Pick::Done)).build(k).key(format!("{key}/month-done")).press_on_return()));
        popover.placement(Placement::BottomStart).max_width(260.0).child(body)
            .on_close(move |s: &mut App| act(s, Pick::Close))
            .build(k, layer).w_full()
    }
}
