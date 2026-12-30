//! Date entry: the kit's segmented `DateField` (YYYY-MM-DD, with a calendar popover), bridged to
//! the model's [`Date`].

use rune::{El, icon, row, text};
use rune_kit::{DateField, DateFieldState, DateValue, Field, Kit};

use crate::model::Date;

/// A date being entered: the kit field's state plus a validation error.
#[derive(Clone, Debug)]
pub struct DateDraft {
    pub state: DateFieldState,
    pub error: Option<String>,
}

impl DateDraft {
    /// Prefilled with `date` (pass `app.today` for "default today").
    pub fn new(date: Date) -> DateDraft {
        DateDraft { state: DateFieldState::new(to_value(date)), error: None }
    }

    /// The entered date, if complete and real.
    pub fn date(&self) -> Option<Date> {
        self.state.value().and_then(from_value)
    }

    /// The entered date, or `None` with an error stored to show under the field.
    pub fn validate(&mut self) -> Option<Date> {
        let d = self.date();
        self.error = d.is_none().then(|| "Enter a date.".to_owned());
        d
    }
}

impl Default for DateDraft {
    fn default() -> DateDraft {
        DateDraft { state: DateFieldState::empty(), error: None }
    }
}

/// The kit's value for a model date (`None` outside the kit's years 1–9999).
pub fn to_value(d: Date) -> Option<DateValue> {
    DateValue::new(d.year(), u8::try_from(d.month()).ok()?, u8::try_from(d.day()).ok()?)
}

/// The model date for a kit value.
pub fn from_value(v: DateValue) -> Option<Date> {
    Date::new(v.year(), u32::from(v.month()), u32::from(v.day()))
}

type DateSubmit<S> = Box<dyn Fn(&mut S, &mut rune::Tx)>;

/// A labelled date field with a calendar button. Its calendar opens in `layer`.
///
/// ```ignore
/// DateInput::new(&ui.date).label("Date").key("networth/update/date")
///     .build(k, layer, |s: &mut App| &mut s.networth.update.date)
/// ```
pub struct DateInput<'a> {
    draft: &'a DateDraft,
    label: String,
    key: Option<String>,
    inline: Option<bool>,
}

impl<'a> DateInput<'a> {
    pub fn new(draft: &'a DateDraft) -> DateInput<'a> {
        DateInput { draft, label: "Date".into(), key: None, inline: None }
    }

    /// In a form row, show a short date until its editing segments have
    /// focus. For a plain date, pass the error to `form_row` so it gets the full width.
    pub fn inline(mut self, boxed: bool) -> Self {
        self.inline = Some(boxed);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn build<S: 'static>(
        self,
        k: &Kit,
        layer: &mut Vec<El>,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut DateDraft + Clone + 'static,
    ) -> El {
        self.build_with_change(k, layer, draft, |_| {})
    }

    /// Run a form's dependent-field update after accepting a new date.
    pub fn build_with_change<S: 'static>(
        self,
        k: &Kit,
        layer: &mut Vec<El>,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut DateDraft + Clone + 'static,
        change: impl Fn(&mut S) + 'static,
    ) -> El {
        self.field(k, layer, draft, change, None)
    }

    /// In an entry dialog, Return on a segment should submit just as it does in a text
    /// field. The kit's on_commit also fires on blur, stepping and calendar selection.
    pub fn build_with_submit<S: 'static>(
        self,
        k: &Kit,
        layer: &mut Vec<El>,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut DateDraft + Clone + 'static,
        submit: fn(&mut S),
    ) -> El {
        self.field(k, layer, draft, |_| {}, Some(Box::new(move |s, _| submit(s))))
    }

    /// Like [`DateInput::build_with_change`] and [`DateInput::build_with_submit`] combined,
    /// passing `&mut Tx` to the submit handler so forms can focus error fields on Return.
    pub fn build_with_change_and_submit<S: 'static>(
        self,
        k: &Kit,
        layer: &mut Vec<El>,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut DateDraft + Clone + 'static,
        change: impl Fn(&mut S) + 'static,
        submit: fn(&mut S, &mut rune::Tx),
    ) -> El {
        self.field(k, layer, draft, change, Some(Box::new(submit)))
    }

    fn field<S: 'static>(
        self,
        k: &Kit,
        layer: &mut Vec<El>,
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut DateDraft + Clone + 'static,
        change: impl Fn(&mut S) + 'static,
        submit: Option<DateSubmit<S>>,
    ) -> El {
        let clear = draft.clone();
        let mut field = DateField::new(&self.draft.state)
            .label(self.label.clone())
            .invalid(self.draft.error.is_some())
            .on_edit(move |s: &mut S| &mut draft(s).state)
            .on_change(move |s: &mut S, _| {
                clear(s).error = None;
                change(s);
            })
            .disabled(super::edits::locked());
        if let Some(submit) = submit {
            field = field.on_key(move |s: &mut S, ev, tx| {
                if ev.key != rune::Key::Enter || ev.mods != rune::Mods::NONE {
                    return false;
                }
                if !tx.key_repeat() {
                    submit(s, tx);
                }
                true
            });
        }
        if let Some(boxed) = self.inline {
            field = field.date_order(rune_kit::DateOrder::Mdy).width(Some(150.0)).height(32.0);
            if !boxed { field = field.plain(); }
        }
        if let Some(key) = self.key { field = field.key(key); }
        let input = field.build(k, layer);
        if let Some(boxed) = self.inline {
            let mut control = rune::col().w(150.0).gap(4.0).child(input);
            if let Some(d) = self.draft.date()
                && !self.draft.state.is_focused() && !self.draft.state.is_picker_open()
            {
                let short = text(d.short()).font(k.ty.ui_medium).color(k.c.text_base).single_line();
                let calendar = icon(&super::icons::CALENDAR, 16.0).color(k.c.icon_muted);
                let face = row().absolute(0.0, 0.0).size(150.0, 32.0).items_center().gap(8.0)
                    .fill(super::theme::card_fill(k)).a11y_hidden();
                control = control.child(if boxed {
                    face.px(8.0).radius(k.radius.md).border(1.0, k.c.border_weak).child(calendar).child(short)
                        .child(icon(&super::icons::CHEVRON_DOWN, 12.0).color(k.c.icon_muted))
                } else {
                    face.justify_end().child(short).child(calendar)
                });
            }
            if boxed && let Some(error) = &self.draft.error {
                control = control.child(text(error.clone()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert"));
            }
            return control;
        }
        Field::new().label(self.label).control(input).error_opt(self.draft.error.clone()).build(k)
    }
}
