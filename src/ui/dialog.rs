//! Modal dialogs: the standard form frame and the destructive-action confirm.
//!
//! Both wrap the kit `Dialog`. Keyboard: the primary button is the window's default button, so
//! Enter in any field (none of ours sets `on_submit`) submits; Esc and the scrim cancel; Tab
//! walks the fields in order. Focus returns to whatever opened the dialog. A form with a
//! second action ("Add another") runs it on Command-Enter, from any field or button: the
//! dialog's body and footer catch the key with `on_key_preview`, which reaches a focused text
//! field's ancestors (the `on_key` bubble walk does not).

use std::rc::Rc;

use rune::{El, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit};

use super::{buttons, icons, theme};

/// The keys printed on a form's two actions when it has a second one.
pub const RETURN_KEYCAP: &str = "\u{21a9}";
pub const STAY_KEYCAP: &str = "\u{2318}\u{21a9}";

/// Whether `ev` is Command-Enter (Ctrl-Enter off the Mac), the "save and stay" chord.
pub fn is_stay_chord(ev: &KeyEvent) -> bool {
    ev.key == Key::Enter && ev.mods.cmd && !ev.mods.shift && !ev.mods.alt
}

/// `b` with `keys` printed after its label, in the button's own ink.
fn keycap(b: Button, k: &Kit, keys: &'static str) -> Button {
    let style = k.ty.ui_compact;
    let opacity = if k.dark { 1.0 } else { 0.62 };
    b.trailing_with(move |ink| text(keys).font(style).color(rune::Color { a: ink.a * opacity, ..ink }).a11y_hidden())
}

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
    saved: Option<String>,
    width: f32,
    enabled: bool,
    book: Option<El>,
    preview: Option<El>,
    footer_leading: Option<El>,
    looks: bool,
    danger_submit: bool,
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
            saved: None,
            width: 420.0,
            enabled: true,
            book: None,
            preview: None,
            footer_leading: None,
            looks: false,
            danger_submit: false,
        }
    }

    /// Marks the submit button as destructive / overwriting (solid red): for forms whose submit
    /// replaces existing data (`Replace snapshot`, `Replace salary`) or removes encryption
    /// (`Remove password`).
    pub fn danger_submit(mut self, on: bool) -> Self {
        self.danger_submit = on;
        self
    }

    /// A dialog that only shows something (its button is Done): it stays usable in a book
    /// that can't be changed (`ui::edits`), whatever it holds that would change the book
    /// still built disabled.
    pub fn only_looks(mut self) -> Self {
        self.looks = true;
        self
    }

    /// For data entry, keep the destination book in view and the action bar
    /// pinned while the list of fields scrolls.
    pub fn in_book(mut self, s: &crate::app::App, k: &Kit) -> Self {
        self.book = Some(row().gap(7.0).items_center().shrink().min_w(0.0)
            .child(super::book::book_tile(k, s.book_color(), s.book_icon(), 20.0))
            .child(text(s.book_name().to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0)));
        self
    }

    pub fn preview(mut self, e: El) -> Self {
        self.preview = Some(e);
        self
    }

    /// A button or control placed at the footer's leading edge ("Use category defaults").
    pub fn footer_leading(mut self, e: El) -> Self {
        self.footer_leading = Some(e);
        self
    }

    /// Whether the primary button can be pressed (default true): off while what it needs is
    /// missing (a file to import) or while it's under way.
    pub fn submit_enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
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

    /// A line atop the form naming what the last "Add another" saved and counting the run
    /// ("Added Roth IRA · Fidelity. 4 accounts added."), in the gain colour with a tick.
    pub fn saved(mut self, line: Option<impl Into<String>>) -> Self {
        self.saved = line.map(Into::into);
        self
    }

    /// A second action beside the primary one, such as "Add another" (save and keep the form
    /// open). Enter still runs the primary button; Command-Enter runs this one, whatever in
    /// the dialog has the focus, and both buttons print their key.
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
        // A book that can't be changed (`ui::edits`): its forms can't be submitted, and say why.
        let locked = super::edits::locked() && !self.looks;
        let mut submit = Button::new(self.submit_label).variant(ButtonVariant::Contrast).disabled(!self.enabled || locked);
        // The keys are told apart only while both buttons are there: a book that can't be
        // changed drops the second one (below), and Done then needs no ↩ of its own.
        if self.secondary.is_some() && !super::edits::locked() {
            submit = keycap(submit, k, RETURN_KEYCAP).shortcut("enter");
        }
        let submit = press(submit, &self.submit);
        let submit = if self.danger_submit { buttons::build_danger_solid(submit, k) } else { submit.build(k) };
        let cancel = press(Button::new(self.cancel_label).variant(ButtonVariant::Neutral), &self.cancel).build(k);
        let sheet = self.book.is_some();
        let cancel = cancel.key(format!("{}/cancel", self.key));
        let mut footer = row().gap(8.0).items_center();
        let mut body = col().w_full().gap(if sheet { 17.0 } else { 14.0 });
        if let Some(book) = self.book {
            let head = row().w_full().items_center().gap(12.0)
                .child(text(self.title.clone()).font(theme::display(19.0)).color(k.c.text_base).role("heading").single_line())
                .child(rune::el().grow(1.0)).child(book);
            body = body.px(24.0).pt(24.0).pb(2.0).child(head);
            if let Some(d) = &self.description {
                body = body.child(text(d.clone()).font(k.ty.small).color(k.c.text_muted).wrap());
            }
            footer = footer.w_full().px(4.0);
            if let Some(preview) = self.preview {
                footer = footer.child(preview.grow(1.0).w(0.0).min_w(0.0)).child(cancel);
            } else {
                footer = footer.child(cancel).child(rune::el().grow(1.0));
            }
        } else if let Some(leading) = self.footer_leading {
            footer = footer.w_full().child(leading).child(rune::el().grow(1.0)).child(cancel);
        } else {
            footer = footer.child(cancel);
        }
        if let Some(line) = self.saved {
            let ink = super::theme::gain(k);
            body = body.child(
                row()
                    .key(format!("{}/saved", self.key))
                    .w_full()
                    .gap(8.0)
                    .items_start()
                    .role("status")
                    .child(icon(&icons::CHECK, 16.0).color(ink).mt(1.0))
                    .child(text(line).font(k.ty.ui).color(ink).wrap().grow(1.0).shrink().min_w(0.0)),
            );
        }
        if locked {
            body = body.child(text(super::edits::WHY).font(k.ty.ui).color(k.c.text_muted).wrap().role("status").key(format!("{}/locked", self.key)));
        }
        body = body.children(self.fields);
        if let Some((label, handler)) = self.secondary.filter(|_| !super::edits::locked()) {
            let second = keycap(Button::new(label).variant(ButtonVariant::Neutral), k, STAY_KEYCAP).shortcut("cmd+enter");
            let second = press(second, &Some(handler.clone())).build(k);
            footer = footer.child(second.key(format!("{}/secondary", self.key)));
            // Command-Enter from a field (body) or a button (footer).
            let stay = move |h: Handler<S>| move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| is_stay_chord(ev) && { h(s, tx); true };
            body = body.on_key_preview(stay(handler.clone()));
            footer = footer.on_key_preview(stay(handler));
        }
        let footer = footer.child(submit.default_button().key(format!("{}/submit", self.key)));
        if let Some(e) = self.error {
            body = body.child(text(e).font(k.ty.ui).color(k.c.danger.fg).wrap().role("alert"));
        }
        let mut d = Dialog::new(self.key.clone(), self.title)
            .open(self.open)
            .width(self.width)
            .fit()
            .header(!sheet)
            .body_padded(!sheet)
            .body_scrollable(true)
            .close_button(false)
            .child(body)
            .footer(footer);
        if sheet {
            // Blur below the modal, leaving its own calendar and menus sharp.
            if self.open {
                layer.insert(0, rune::el().key(format!("{}/frost", self.key)).absolute(0.0, 0.0)
                    .w_full().h_full().backdrop_blur(2.1).a11y_hidden());
            }
            let mut look = k.clone();
            look.c.border_base = rune::Color::TRANSPARENT;
            look.elevation.overlay = vec![
                rune::Shadow { y: 4.0, blur: 10.0, color: k.c.black.alpha(0.13), ..Default::default() },
                rune::Shadow { y: 20.0, blur: 58.0, color: k.c.black.alpha(if k.dark { 0.5 } else { 0.20 }), ..Default::default() },
            ];
            if let Some(m) = &mut look.metrics.dialog {
                m.fill = Some(theme::pair(k, "#f6f7f9", "#2d3b50"));
                m.border_color = Some(theme::pair(k, "#18243b", "#ffffff").alpha(0.16));
            }
            closes(d, &self.cancel).build(&look, layer);
        } else {
            if let Some(desc) = self.description {
                d = d.description(desc);
            }
            closes(d, &self.cancel).build(k, layer);
        }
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
    body: Option<El>,
    cancel_default: bool,
    enabled: bool,
    width: f32,
    plain: bool,
    cancel_label: String,
    apart: bool,
    badge: Option<El>,
    close_only: bool,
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
            body: None,
            cancel_default: false,
            enabled: true,
            width: 400.0,
            plain: false,
            cancel_label: "Cancel".into(),
            apart: false,
            badge: None,
            close_only: false,
        }
    }

    /// No confirm button: only the dismiss one (labelled with [`ConfirmDialog::cancel_label`]),
    /// the default, for a list to act on from its own rows.
    pub fn close_only(mut self) -> Self {
        self.close_only = true;
        self
    }

    /// The destructive button on its own at the footer's leading edge (a tinted red button),
    /// the safe one at the trailing edge as the primary, default button: for a choice whose
    /// safe answer is the expected one (Keep backups).
    pub fn apart(mut self) -> Self {
        self.apart = true;
        self.cancel_default = true;
        self
    }

    /// A mark at the title's trailing edge (the book the question is about).
    pub fn badge(mut self, e: El) -> Self {
        self.badge = Some(e);
        self
    }

    /// Content under the message (what goes and what stays).
    pub fn body(mut self, e: El) -> Self {
        self.body = Some(e);
        self
    }

    /// For a question that isn't destructive ("Use Touch ID?"): the confirm button takes the
    /// primary look instead of the danger one.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// The dismiss button's label (default "Cancel").
    pub fn cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = label.into();
        self
    }

    /// Makes Cancel the default button, so Return is safe (for what can't be undone in the
    /// app).
    pub fn cancel_is_default(mut self) -> Self {
        self.cancel_default = true;
        self
    }

    /// Whether the confirm button can be pressed (off while it's under way).
    pub fn confirm_enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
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
        if self.apart {
            return self.build_apart(k, layer);
        }
        let locked = super::edits::locked();
        let confirm = press(Button::new(self.confirm_label).disabled(!self.enabled || locked), &self.confirm);
        let confirm = if self.plain {
            confirm.variant(ButtonVariant::Contrast).build(k)
        } else {
            buttons::build_danger_solid(confirm, k)
        };
        let cancel = press(Button::new(self.cancel_label).variant(ButtonVariant::Neutral), &self.cancel).build(k);
        let (cancel, confirm) =
            if self.cancel_default || self.close_only { (cancel.default_button(), confirm) } else { (cancel, confirm.default_button()) };
        let footer = row().gap(8.0).child(cancel.key(format!("{}/cancel", self.key)));
        let footer = if self.close_only { footer } else { footer.child(confirm.key(format!("{}/confirm", self.key))) };
        let mut d = Dialog::new(self.key.clone(), self.title).open(self.open).width(self.width).fit().close_button(false).footer(footer);
        if !self.message.is_empty() {
            d = d.description(self.message);
        }
        if let Some(body) = self.body {
            d = d.body_padded(true).child(body);
        }
        closes(d, &self.cancel).build(k, layer);
    }

    fn build_apart(self, k: &Kit, layer: &mut Vec<El>) {
        let confirm = buttons::build_danger(
            press(Button::new(self.confirm_label).disabled(!self.enabled), &self.confirm),
            k,
        );
        let cancel = press(Button::new(self.cancel_label).variant(ButtonVariant::Contrast), &self.cancel).build(k).default_button();
        let footer = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(confirm.key(format!("{}/confirm", self.key)))
            .child(rune::el().grow(1.0))
            .child(cancel.key(format!("{}/cancel", self.key)));
        let mut body = col().w_full().gap(15.0);
        let header = self.badge.is_none();
        if let Some(badge) = self.badge {
            body = body.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .items_center()
                    .child(text(self.title.clone()).font(theme::body(18.0, 640.0, 24.0)).color(k.c.text_base).role("heading").wrap().grow(1.0).shrink().min_w(0.0))
                    .child(badge),
            );
        }
        if !self.message.is_empty() {
            body = body.child(text(self.message.clone()).font(k.ty.ui).color(k.c.text_base).wrap());
        }
        body = body.children(self.body);
        let d = Dialog::new(self.key.clone(), self.title)
            .open(self.open)
            .width(self.width)
            .fit()
            .header(header)
            .close_button(false)
            .body_padded(true)
            .body_scrollable(true)
            .child(body)
            .footer(footer);
        closes(d, &self.cancel).build(k, layer);
    }
}
