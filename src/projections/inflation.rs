//! Today's money (B5, windows 36–39): the switch that shows Projections' future amounts in
//! today's purchasing power, and the rate it uses (Retirement's, read live, or this book's
//! own). The switch is this Mac's per-book view choice; the rate is the book's
//! (`Data::inflation`). Nothing here changes a projection: `Projection::in_todays_money`
//! converts what the engine produced.

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit, Placement, Popover, Switch, TextInput};

use crate::app::App;
use crate::model::inflation::{parse_rate, rate_words};
use crate::ui::{icons, theme};

/// The rate popover while open.
#[derive(Clone, Debug, Default)]
pub struct RateDraft {
    /// "Use Retirement's rate" chosen (else "Other annual rate").
    pub follow: bool,
    pub edit: TextEdit,
    pub error: Option<String>,
}

/// `3`, `2.5`, `2.25`: a rate in hundredths of a percent, as typed.
fn number(bp: u32) -> String {
    rate_words(bp).trim_end_matches("% a year").to_owned()
}

impl App {
    /// Whether this book's Projections show today's money (this Mac's choice, per book).
    pub fn todays_money(&self) -> bool {
        self.book.as_ref().is_some_and(|b| self.projections.real_books.iter().any(|x| x == b))
    }

    pub fn set_todays_money(&mut self, on: bool) {
        let Some(book) = self.book.clone() else { return };
        self.projections.real_books.retain(|b| *b != book);
        if on {
            self.projections.real_books.push(book);
        } else {
            self.projections.rate = None;
        }
    }

    /// The rate button: the popover with the current source chosen.
    pub fn open_inflation_rate(&mut self) {
        let follow = self.data.inflation.custom_bp.is_none();
        let seed = self.data.inflation.custom_bp.unwrap_or_else(|| self.data.inflation_bp());
        let mut edit = TextEdit::new(number(seed));
        edit.focused = !follow;
        self.projections.rate = Some(RateDraft { follow, edit, error: None });
    }

    /// Apply: Retirement's rate clears the override; another rate must be 0–20%.
    pub fn apply_inflation_rate(&mut self) {
        let Some(r) = &mut self.projections.rate else { return };
        let custom = if r.follow {
            None
        } else {
            match parse_rate(&r.edit.text) {
                Ok(bp) => Some(bp),
                Err(e) => {
                    r.error = Some(e.to_owned());
                    return;
                }
            }
        };
        self.projections.rate = None;
        if self.data.inflation.custom_bp != custom {
            self.edit(|d| d.inflation.custom_bp = custom);
        }
    }
}

/// A radio row of the popover.
fn radio(k: &Kit, key: &str, on: bool, label: &str, trailing: El, pick: fn(&mut App)) -> El {
    let dot = if on {
        el().size(16.0, 16.0).radius(8.0).fill(k.c.bg_accent).center().child(el().size(6.0, 6.0).radius(3.0).fill(k.c.white))
    } else {
        el().size(16.0, 16.0).radius(8.0).border(1.5, k.c.border_strong)
    };
    let choice = row().key(key.to_owned()).w_full().min_h(36.0).gap(8.0).items_center().radius(k.radius.sm).hover_fill(k.c.hover)
        .role("radio").a11y_selected(on).label(label.to_owned()).focusable(true).cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut App, _: &mut Tx| pick(s))
        .child(dot)
        .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base).grow(1.0).w(0.0))
        .child(trailing);
    k.focus_ring(choice, 2.0, 1.0)
}

/// The rate button and, while open, its popover (38).
fn rate_button(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let bp = s.data.inflation_bp();
    let words = rate_words(bp);
    let button = row().key("projections/inflation-rate").gap(4.0).items_center().px(4.0).h(24.0).radius(k.radius.sm)
        .role("button").label(format!("Inflation rate, {words}")).focusable(true).press_on_return()
        .cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
        .on_press(|s: &mut App, _: &mut Tx| if s.projections.rate.is_some() { s.projections.rate = None } else { s.open_inflation_rate() })
        .child(text(words).font(k.ty.ui_medium).color(k.c.text_accent))
        .child(icon(&icons::CHEVRON_DOWN, 12.0).color(k.c.text_accent));
    let button = k.focus_ring(button, 2.0, 2.0);
    let Some(r) = &s.projections.rate else { return button };
    let retire = number(s.data.retire.inflation_bp.clamp(0, crate::model::inflation::MAX_BP as i32) as u32);
    let locked = crate::ui::edits::locked();
    let field = TextInput::new(&r.edit).label("Other annual rate").width(Some(88.0)).disabled(r.follow || locked)
        .text_style(theme::tabular(k.ty.ui)).invalid(r.error.is_some()).select_all_on_focus(true)
        .trailing(text("%").font(k.ty.ui).color(k.c.text_muted).pr(8.0))
        .on_edit(|s: &mut App| &mut s.projections.rate.get_or_insert_with(Default::default).edit)
        .on_change(|s: &mut App, _: &mut Tx| if let Some(r) = &mut s.projections.rate { r.error = None; })
        .on_submit(|s: &mut App, _: &mut Tx| s.apply_inflation_rate())
        .build(k).key("projections/inflation-custom");
    let mut body = col().w(270.0).gap(12.0)
        .child(text("Inflation").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(col().w_full().gap(4.0).role("radiogroup").label("Inflation assumption")
            .child(radio(k, "projections/inflation-follow", r.follow, "Use Retirement\u{2019}s rate", text(format!("{retire}%")).font(theme::tabular(k.ty.ui)).color(k.c.text_base), |s| {
                if let Some(r) = &mut s.projections.rate { r.follow = true; r.error = None; r.edit.focused = false; }
            }))
            .child(radio(k, "projections/inflation-other", !r.follow, "Other annual rate", field, |s| {
                if let Some(r) = &mut s.projections.rate { r.follow = false; r.edit.focused = true; }
            })));
    if let Some(e) = &r.error {
        body = body.child(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert").wrap());
    }
    body = body
        .child(text("This rate applies only to Projections. It leaves your Retirement settings unchanged.").font(k.ty.small).color(k.c.text_muted).wrap())
        .child(theme::divider(k))
        .child(row().w_full().gap(8.0).items_center().child(el().grow(1.0))
            .child(Button::new("Cancel").variant(ButtonVariant::Neutral).on_press(|s: &mut App, _: &mut Tx| s.projections.rate = None).build(k).key("projections/inflation-cancel"))
            .child(Button::new("Apply").variant(ButtonVariant::Contrast).disabled(locked).on_press(|s: &mut App, _: &mut Tx| s.apply_inflation_rate()).build(k).key("projections/inflation-apply")));
    Popover::new("projections/inflation")
        .trigger(button)
        .label("Inflation")
        .open(true)
        .placement(Placement::TopStart)
        .max_width(302.0)
        .child(body)
        .on_close(|s: &mut App| s.projections.rate = None)
        .build(k, layer)
}

/// The switch and its label.
pub(super) fn switch(s: &App, k: &Kit, key: &str) -> El {
    let on = s.todays_money();
    let switch = Switch::new(on).label("Today\u{2019}s money").hide_label()
        .on_toggle(|s: &mut App| { let on = !s.todays_money(); s.set_todays_money(on); })
        .build(k).key(key.to_owned())
        .append_control_description("Show future values in today\u{2019}s purchasing power. Your payments and growth rates stay as entered.");
    row().gap(8.0).min_h(24.0).items_center()
        .child(switch)
        .child(text("Today\u{2019}s money").font(k.ty.ui_medium).color(k.c.text_base).a11y_hidden()
            .cursor(rune::Cursor::Pointer).on_press(|s: &mut App, _: &mut Tx| { let on = !s.todays_money(); s.set_todays_money(on); }))
}

/// [`switch`] and (on) the rate button: under the chart and in the calculator.
pub fn control(s: &App, k: &Kit, layer: &mut Vec<El>, key: &str) -> El {
    let mut r = switch(s, k, key);
    if s.todays_money() {
        r = r.child(el().w(6.0)).child(rate_button(s, k, layer));
    }
    r
}

/// The sentence beside the switch under the chart.
pub fn sentence(s: &App, nominal_end: crate::model::Money, real_end: crate::model::Money, compact: bool) -> String {
    let sym = s.money_fmt();
    let on = s.todays_money();
    match (on, compact) {
        (true, false) => format!("{} before inflation. Monthly payments and growth rates stay as entered.", nominal_end.format_whole(sym)),
        (true, true) => format!("At {}% inflation, {} then buys what {} buys today.", number(s.data.inflation_bp()), nominal_end.format_whole(sym), real_end.format_whole(sym)),
        (false, false) => "Values compound monthly. Future amounts exclude inflation.".into(),
        (false, true) => "Future amounts exclude inflation.".into(),
    }
}
