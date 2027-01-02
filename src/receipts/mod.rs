//! Receipts on bills (issue #59), as the app shows them: previews (`draw.rs`), the bill form's
//! files (`files.rs`, drawn by `form.rs`), the viewer (`viewer.rs`) and exporting
//! (`export.rs`). The Receipts tab is Expenses' own (`expenses::receipts_tab`), the files
//! themselves are `books::receipts`, and the reasons for all of it are in
//! `docs/choices/receipts.md`.

mod actions;
pub mod draw;
pub mod export;
pub mod files;
pub mod form;
mod heic;
mod picture;
pub mod scenes;
#[cfg(test)]
mod leaving_tests;
#[cfg(test)]
mod race_tests;
#[cfg(test)]
mod tests;
pub mod viewer;
mod viewer_actions;
#[cfg(test)]
mod viewer_tests;

use std::collections::HashMap;

pub use actions::attaching;
pub use picture::tile;

use crate::books::receipts::Lost;
use crate::model::BillId;

/// What files are being attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The open bill form: they wait for its Save.
    Form,
    /// A bill on the Receipts tab: saved at once.
    Bill(BillId),
}

/// Files being written for a bill on the Receipts tab.
pub struct Adding {
    pub request: u64,
    pub bill: BillId,
    pub draft: files::FilesDraft,
}

/// Receipts' transient state for the open book. It goes whole when the book does: closed,
/// locked or switched, no picture and no byte of a file stays behind.
#[derive(Default)]
pub struct Ui {
    pub previews: draw::Previews,
    /// The stored files that can't be shown, and why, as last looked for.
    pub lost: HashMap<String, Lost>,
    /// Goes up whenever `lost` changes, for what is worked out from it.
    pub revision: u64,
    /// A readable receipt came back to a book with a password while something was open: it is
    /// encrypted once nothing is.
    unprotected: bool,
    /// The store couldn't encrypt one, and said so: quitting stops once for it.
    pub unencrypted: bool,
    /// What each request to read files is for.
    targets: HashMap<u64, Target>,
    adding: Vec<Adding>,
    /// A book to open once the files being attached are on their bills.
    pub then_open: Option<String>,
    /// Why the last file wasn't attached on the Receipts tab, and what the last action did.
    pub problem: Option<String>,
    pub said: Option<String>,
    /// A bill was added and the form stays: its first field takes the focus at the next poll.
    focus_form: bool,
    /// Something was attached to the form or refused: its Receipts come into view.
    reveal_form: bool,
    pub viewer: Option<viewer::Viewer>,
    pub export: Option<export::Export>,
    pub list: rune::Selector<crate::model::attachments::ReceiptList>,
}

impl Ui {
    fn cant_protect(&mut self, said: String, notice: &mut Option<String>) {
        self.unencrypted = true;
        *notice = Some(said);
    }

    /// The bill form was saved: a file of it open in the viewer isn't there to show any more.
    pub fn leave_form(&mut self) {
        self.viewer.take_if(|v| v.from == viewer::From::Form);
    }

    /// Files chosen for a bill on the Receipts tab are on their way to it: the book stays as it
    /// is until they are there.
    pub fn attaching(&self) -> bool {
        !self.adding.is_empty() || self.targets.values().any(|t| matches!(t, Target::Bill(_)))
    }

    /// A dialog of receipts' is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.viewer.is_some() || self.export.is_some()
    }
}
