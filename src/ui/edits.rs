//! Whether the book on screen can be changed. A book saved by a newer Money can't
//! (`books::guard`): while the shell builds its screens it holds an [`Off`] scope, and the
//! shared widgets that change a book (the header buttons, dialogs' submit and confirm,
//! amount, text and date fields, the colour and icon choices, empty states' actions) build
//! themselves disabled. Screens use [`locked`] for their own controls that change data.
//! What only looks, filters or navigates (a period's dates, a dialog whose button is Done,
//! a way to another screen or book) stays on: [`looking`] lifts the scope around it, and
//! `FormDialog::only_looks` keeps a Done dialog's button on.
//! `App::edit` is the backstop: in such a book it changes nothing that is shown.

use std::cell::Cell;

thread_local! {
    static OFF: Cell<bool> = const { Cell::new(false) };
}

/// Whether controls that change the book are off (inside an [`Off`] scope).
pub fn locked() -> bool {
    OFF.with(Cell::get)
}

/// The words a dialog shows while its book can't be changed.
pub const WHY: &str = "This book was saved by a newer Money. Nothing in it can be changed here.";

/// Turns book-changing controls off until dropped (when `on`).
pub struct Off(bool);

impl Off {
    pub fn new(on: bool) -> Off {
        let was = OFF.with(|c| c.replace(on || c.get()));
        Off(was)
    }
}

impl Drop for Off {
    fn drop(&mut self) {
        let was = self.0;
        OFF.with(|c| c.set(was));
    }
}

/// A segmented control that changes the book: every segment off while it can't be changed.
pub trait OffWhenLocked {
    fn off_when_locked(self) -> Self;
}

impl OffWhenLocked for rune_kit::SegmentedControl {
    fn off_when_locked(self) -> Self {
        if !locked() {
            return self;
        }
        // More states than segments are left unused.
        (0..8).fold(self, |c, i| c.segment_state(i, rune_kit::State::Disabled))
    }
}

/// Lifts [`Off`] until dropped, for what only looks, filters or navigates inside a book that
/// can't be changed: a period's dates, a dialog that only shows, a way to another screen or
/// to another book.
pub struct Looking(bool);

/// See [`Looking`].
pub fn looking() -> Looking {
    Looking(OFF.with(|c| c.replace(false)))
}

impl Drop for Looking {
    fn drop(&mut self) {
        let was = self.0;
        OFF.with(|c| c.set(was));
    }
}
