//! What the store's answers about receipts do.

use crate::app::App;
use crate::store::{Refile, Reply};

impl App {
    /// The open book was saved with its receipts in another form: what it lists follows.
    pub fn receipts_refiled(&mut self, name: &str, encrypted: bool, r: Refile) {
        if self.book.as_deref() != Some(name) {
            return;
        }
        self.data.refile(&r.changes);
        let _ = encrypted;
    }

    pub fn receipt_reply(&mut self, _reply: Reply) {}
}
