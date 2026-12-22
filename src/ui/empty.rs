//! What a screen shows before there is anything to show: what it's for, and the first step.

use rune::{El, Icon, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use super::theme::{SECTION_TITLE, card_fill};

type Action = Box<dyn FnOnce(&Kit) -> El>;

/// A centred message with one primary action.
///
/// ```ignore
/// EmptyState::new("No accounts yet", "Add your bank accounts, investments and debts to see your net worth.")
///     .icon(&icons::NET_WORTH)
///     .action("networth/empty-add", "Add account", |s: &mut App, _: &mut Tx| s.networth.open_add(s.today))
///     .build(k)
/// ```
pub struct EmptyState {
    title: String,
    message: String,
    icon: Option<&'static Icon>,
    action: Option<Action>,
    before: Option<Action>,
    glyph: Option<&'static Icon>,
    below: Option<El>,
    short: bool,
    on_return: bool,
}

impl EmptyState {
    pub fn new(title: impl Into<String>, message: impl Into<String>) -> EmptyState {
        EmptyState { title: title.into(), message: message.into(), icon: None, action: None, before: None, glyph: None, below: None, short: false, on_return: false }
    }

    /// Lets Return activate the primary button while focused (opt-in so dialogs using
    /// `EmptyState` keep Return for their default button).
    pub fn press_on_return(mut self) -> Self {
        self.on_return = true;
        self
    }

    pub fn icon(mut self, i: &'static Icon) -> Self {
        self.icon = Some(i);
        self
    }

    /// The primary button: its key, label and press.
    /// A leading icon on the primary button (set before [`EmptyState::action`]).
    pub fn action_icon(mut self, glyph: &'static Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    pub fn action<S: 'static>(mut self, key: &str, label: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let (key, label, glyph, on_return) = (key.to_owned(), label.to_owned(), self.glyph, self.on_return);
        self.action = Some(Box::new(move |k: &Kit| {
            let b = Button::new(label).variant(ButtonVariant::Contrast).press_on_return(on_return).disabled(super::edits::locked()).on_press(f);
            match glyph { Some(g) => b.icon(g), None => b }.build(k).key(key)
        }));
        self
    }

    /// A quieter button (neutral, with a leading icon) for a next step that isn't the
    /// screen's main one (the Backups page's "Import a Money file").
    pub fn neutral_action<S: 'static>(mut self, key: &str, label: &str, glyph: &'static Icon, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let (key, label, on_return) = (key.to_owned(), label.to_owned(), self.on_return);
        self.action = Some(Box::new(move |k: &Kit| Button::new(label).variant(ButtonVariant::Neutral).icon(glyph).press_on_return(on_return).disabled(super::edits::locked()).on_press(f).build(k).key(key)));
        self
    }

    /// A neutral button before the primary one (66: "Choose dates" beside "Add bill"),
    /// one that only looks: on in a book that can't be changed.
    pub fn before_action<S: 'static>(mut self, key: &str, label: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let (key, label) = (key.to_owned(), label.to_owned());
        self.before = Some(Box::new(move |k: &Kit| Button::new(label).variant(ButtonVariant::Neutral).on_press(f).build(k).key(key)));
        self
    }

    /// [`EmptyState::before_action`] for a button that changes the book ("Add bill"): off
    /// while it can't be changed.
    pub fn before_edit_action<S: 'static>(mut self, key: &str, label: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let (key, label) = (key.to_owned(), label.to_owned());
        self.before = Some(Box::new(move |k: &Kit| Button::new(label).variant(ButtonVariant::Neutral).disabled(super::edits::locked()).on_press(f).build(k).key(key)));
        self
    }

    /// Something under the buttons: a link back to where the page was opened from.
    pub fn below(mut self, link: Option<El>) -> Self {
        self.below = link;
        self
    }

    /// The shorter panel (30 points above and below, not 48), inside a section.
    pub fn short(mut self) -> Self {
        self.short = true;
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let mut body = col().key("empty").w_full().max_w(420.0).gap(10.0).items_center();
        if let Some(i) = self.icon {
            body = body.child(
                row()
                    .size(44.0, 44.0)
                    .radius(12.0)
                    .center()
                    .fill(k.c.hover)
                    .child(icon(i, 22.0).color(k.c.icon_muted)),
            );
        }
        body = body
            .child(text(self.title).font(SECTION_TITLE).color(k.c.text_base).role("heading"))
            .child(text(self.message).font(k.ty.ui).color(k.c.text_muted).wrap().align(rune::Align::Center));
        if self.action.is_some() || self.before.is_some() {
            body = body.child(row().pt(6.0).gap(10.0).children(self.before.map(|b| b(k))).children(self.action.map(|a| a(k))));
        }
        body = body.children(self.below);
        col()
            .w_full()
            .items_center()
            .py(if self.short { 30.0 } else { 48.0 })
            .px(24.0)
            .radius(k.radius.lg)
            .fill(card_fill(k))
            .border(1.0, k.c.border_weak)
            .child(body)
    }
}
