//! What an update needs of the outside, as the app sees it: `github.rs` on a Mac, a test's
//! stand-in, and nothing at all in a scene.

use crate::model::release::{Offer, Version};
use crate::model::updates::{Event, Trouble};

/// The project whose releases these are.
pub const PROJECT: &str = "https://github.com/hbswift/money";

/// The page of one version's release.
pub fn release_page(version: Version) -> String {
    format!("{PROJECT}/releases/tag/v{version}")
}

/// What the app needs of the outside: GitHub and the app bundle, or a test's stand-in. Every
/// call blocks and runs on a thread of its own (`updates::App::work`).
pub trait Source: Send + Sync {
    /// The newest release after the installed one, if there is one. Downloads nothing else.
    fn check(&self) -> Result<Option<Offer>, Trouble>;
    /// Downloads and verifies exactly `offer`, reporting on the way, and says how it ended.
    fn download(&self, offer: &Offer, report: &dyn Fn(Event)) -> Event;
    /// Hands the verified copy to the process that swaps it in once this one has quit.
    fn install(&self) -> Result<(), Trouble>;
}
