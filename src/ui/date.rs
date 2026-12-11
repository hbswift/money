//! Date entry: the kit's segmented `DateField` (YYYY-MM-DD, with a calendar popover), bridged to
//! the model's [`Date`].

use rune::El;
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
}

impl<'a> DateInput<'a> {
    pub fn new(draft: &'a DateDraft) -> DateInput<'a> {
        DateInput { draft, label: "Date".into(), key: None }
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
        let clear = draft.clone();
        let mut input = DateField::new(&self.draft.state)
            .label(self.label.clone())
            .invalid(self.draft.error.is_some())
            .on_edit(move |s: &mut S| &mut draft(s).state)
            .on_change(move |s: &mut S, _| clear(s).error = None)
            .build(k, layer);
        if let Some(key) = self.key {
            input = input.key(key);
        }
        Field::new().label(self.label).control(input).error_opt(self.draft.error.clone()).build(k)
    }
}
