//! Cash flow (B2): what arrived against what was spent, month by month, and the receipts
//! themselves. Its own screen, fourth in the sidebar (View › Cash Flow ⌘4), with its own
//! period (B10's presets, separate from Expenses').
//!
//! Keys are `cashflow/…`.

use rune::{Cx, El};
use rune_kit::Kit;

use crate::app::{App, Scene};
use crate::ui::{Screen, TopBar, page};

/// Cash flow's transient view state.
#[derive(Default)]
pub struct Ui {}

pub const SCENES: &[Scene] = &[];

pub fn view(_s: &App, _cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> Screen {
    TopBar::new("Cash flow").over(page(k, "cashflow", []))
}

impl App {
    /// File › Add Income… and the page's button: the receipt form, empty.
    pub fn open_receipt_form(&mut self, _tx: &mut rune::Tx) {}
}
