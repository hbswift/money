//! Modal dialogs: the standard form frame and the destructive-action confirm.
//!
//! Both wrap the kit `Dialog`. Keyboard: the primary button is the window's default button, so
//! Enter in any field (none of ours sets `on_submit`) submits; Esc and the scrim cancel; Tab
//! walks the fields in order. Focus returns to whatever opened the dialog.

use std::rc::Rc;

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit};

type Handler<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// `b` pressing `h`.
fn press<S: 'static>(b: Button, h: &Option<Handler<S>>) -> Button {
    match h {
        Some(h) => {
            let h = h.clone();
            b.on_press(move |s: &mut S, tx: &mut Tx| h(s, tx))
        }
        None => b,
    }
}

/// `d` calling `h` on Esc / scrim.
fn closes<S: 'static>(d: Dialog, h: &Option<Handler<S>>) -> Dialog {
    match h {
        Some(h) => {
            let h = h.clone();
            d.on_close_tx(move |s: &mut S, tx: &mut Tx| h(s, tx))
        }
        None => d,
    }
}

/// A form in a dialog: title, fields stacked in order, an optional form-level error, and a
/// Cancel / primary button footer. Open state and drafts live in the feature's `Ui`.
///
/// ```ignore
/// FormDialog::new("networth/add", "Add account")
///     .open(ui.add.is_some())
///     .field(LabeledInput::new(&d.name, "Name").key("networth/add/name").build(k, |s: &mut App| ..))
///     .submit("Add account", |s: &mut App, _: &mut Tx| s.submit_add_account())
///     .on_cancel(|s: &mut App, _: &mut Tx| s.networth.add = None)
///     .build(k, layer);
/// ```
///
/// Keys: the dialog is `key`, its buttons `{key}/submit` and `{key}/cancel` (and
/// `{key}/secondary` when there is one).
pub struct FormDialog<S> {
    key: String,
    title: String,
    description: Option<String>,
    open: bool,
    fields: Vec<El>,
    error: Option<String>,
    submit_label: String,
    cancel_label: String,
    submit: Option<Handler<S>>,
    cancel: Option<Handler<S>>,
    secondary: Option<(String, Handler<S>)>,
    width: f32,
}

impl<S: 'static> FormDialog<S> {
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> FormDialog<S> {
        FormDialog {
            key: key.into(),
            title: title.into(),
            description: None,
            open: false,
            fields: Vec::new(),
            error: None,
            submit_label: "Save".into(),
            cancel_label: "Cancel".into(),
            submit: None,
            cancel: None,
            secondary: None,
            width: 420.0,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn description(mut self, d: impl Into<String>) -> Self {
        self.description = Some(d.into());
        self
    }

    /// A field, below the previous one. Tab order follows this order.
    pub fn field(mut self, e: El) -> Self {
        self.fields.push(e);
        self
    }

    /// A message about the whole form (field errors go under their fields).
    pub fn error(mut self, e: Option<impl Into<String>>) -> Self {
        self.error = e.map(Into::into);
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    /// The primary button's label and press (also what Enter does). Validate here; close the
    /// dialog only when the form was accepted.
    pub fn submit(mut self, label: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.submit_label = label.into();
        self.submit = Some(Rc::new(f));
        self
    }

    /// The dismiss button's label (default "Cancel"): "Done" once a form that stays open for
    /// another entry has saved something.
    pub fn cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = label.into();
        self
    }

    /// A second action beside the primary one, such as "Add another" (save and keep the form
    /// open). Enter still runs the primary button.
    pub fn secondary(mut self, label: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.secondary = Some((label.into(), Rc::new(f)));
        self
    }

    /// Cancel, Esc and the scrim: close without saving.
    pub fn on_cancel(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.cancel = Some(Rc::new(f));
        self
    }

    /// Mounts the dialog in `layer` when open (nothing otherwise).
    pub fn build(self, k: &Kit, layer: &mut Vec<El>) {
        let submit = press(Button::new(self.submit_label).variant(ButtonVariant::Contrast), &self.submit).build(k);
        let cancel = press(Button::new(self.cancel_label).variant(ButtonVariant::Ghost), &self.cancel).build(k);
        let mut footer = row().gap(8.0).child(cancel.key(format!("{}/cancel", self.key)));
        if let Some((label, handler)) = self.secondary {
            let second = press(Button::new(label).variant(ButtonVariant::Neutral), &Some(handler)).build(k);
            footer = footer.child(second.key(format!("{}/secondary", self.key)));
        }
        let footer = footer.child(submit.default_button().key(format!("{}/submit", self.key)));
        let mut body = col().w_full().gap(14.0).children(self.fields);
        if let Some(e) = self.error {
            body = body.child(text(e).font(k.ty.ui).color(k.c.danger.fg).wrap().role("alert"));
        }
        let mut d = Dialog::new(self.key.clone(), self.title)
            .open(self.open)
            .width(self.width)
            .fit()
            .body_padded(true)
            .body_scrollable(true)
            .close_button(false)
            .child(body)
            .footer(footer);
        if let Some(desc) = self.description {
            d = d.description(desc);
        }
        closes(d, &self.cancel).build(k, layer);
    }
}

/// "Delete this?" with the consequence spelled out and a red confirm button (also Enter).
///
/// Keys: the dialog is `key`, its buttons `{key}/confirm` and `{key}/cancel`.
pub struct ConfirmDialog<S> {
    key: String,
    title: String,
    message: String,
    confirm_label: String,
    open: bool,
    confirm: Option<Handler<S>>,
    cancel: Option<Handler<S>>,
}

impl<S: 'static> ConfirmDialog<S> {
    pub fn new(key: impl Into<String>, title: impl Into<String>, message: impl Into<String>) -> ConfirmDialog<S> {
        ConfirmDialog {
            key: key.into(),
            title: title.into(),
            message: message.into(),
            confirm_label: "Delete".into(),
            open: false,
            confirm: None,
            cancel: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn confirm(mut self, label: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.confirm_label = label.into();
        self.confirm = Some(Rc::new(f));
        self
    }

    pub fn on_cancel(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.cancel = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Kit, layer: &mut Vec<El>) {
        let confirm = press(Button::new(self.confirm_label).variant(ButtonVariant::Danger), &self.confirm).build(k);
        let cancel = press(Button::new("Cancel").variant(ButtonVariant::Ghost), &self.cancel).build(k);
        let footer = row()
            .gap(8.0)
            .child(cancel.key(format!("{}/cancel", self.key)))
            .child(confirm.default_button().key(format!("{}/confirm", self.key)));
        let d = Dialog::new(self.key.clone(), self.title)
            .description(self.message)
            .open(self.open)
            .width(400.0)
            .fit()
            .close_button(false)
            .footer(footer);
        closes(d, &self.cancel).build(k, layer);
    }
}
