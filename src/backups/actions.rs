//! What the backups' commands do, and what happens when the store answers.

use crate::app::App;
use crate::store::Reply;

impl App {
    /// The store's answers about backups (from `handle_reply`).
    pub fn backup_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Backups(state) => self.backups.state = *state,
            _ => {}
        }
    }
}
