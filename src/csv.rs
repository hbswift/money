//! CSV export (B7): the dialog's choices, the rows, and the file contract.

use crate::app::App;

/// Where an export was started from, which decides its dataset and filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Bills,
    Payees,
    Grid,
}

impl App {
    /// File › Export CSV…, Settings › Export CSV… and the Expenses button.
    pub fn open_csv_export(&mut self, _from: Option<Origin>) {}
}
