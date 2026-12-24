//! Updating Money itself: one check at each launch, then only what the person asks for.
//!
//! `model::updates` has the phases and the one function that moves between them, `github.rs`
//! what goes out and what is trusted, `mac.rs` the bundle and the swap, `words.rs`
//! the wording. This file runs the work on threads of its own and takes the answers in `poll`.
//!
//! **Restarting goes through Money's own quit checks** (`exit.rs`): nothing is handed to the
//! installer until the book is saved, and an ordinary quit never installs anything, because
//! the helper that swaps the app is only started by [`App::install_update`].
//!
//! Keys: `updates/button` (the footer's), `updates/card` with `updates/notes`; `updates/dialog`
//! (`/cancel`, `/confirm`); `updates/strip` (`/act`, `/dismiss`); `settings/version`.

pub mod button;
pub mod dialogs;
#[cfg(any(test, target_os = "macos"))]
pub mod github;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod scenes;
pub mod source;
pub mod words;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod restart_tests;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rune::{LiveRegion, Tx};

pub use source::Source;

use crate::app::{App, Route};
use crate::model::release::Version;
use crate::model::updates::{Action, Asked, Event, Failure, Phase, Trouble, Unanswered, step};

/// Where the person last asked for something: a result is shown there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum From {
    /// Nobody asked: the launch check.
    #[default]
    Launch,
    Footer,
    Settings,
    Dialog,
}

/// The line under the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strip {
    Downloaded,
    /// This launch is the first of a new version.
    Updated,
    /// What the footer asked for failed.
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Says what the phase is and follows it: a check's result, a download's progress, the
    /// restart question, a failure.
    Status,
    /// Something typed has to be finished before a restart.
    Unfinished(Unfinished),
}

/// What is typed and not saved, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    Bill,
    Edit,
    FirstBook,
    Password,
}

/// The release card over the footer's button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Card {
    #[default]
    Closed,
    /// The pointer is on the button or the card.
    Hovered,
    /// The pointer left at this moment; it may be on its way to the card.
    Leaving(Instant),
    /// Opened by the keyboard's focus, and there until the focus leaves.
    Focused,
    /// The focus is about to come back from a dialog: that alone doesn't open it.
    Returning,
}

/// The time the pointer has to cross from the button to the card.
const CROSSING: Duration = Duration::from_millis(150);

/// What a working thread leaves for `poll`.
enum News {
    Event(Event),
    /// The helper is waiting for this process to end.
    HandedOver,
}

pub struct Ui {
    pub phase: Phase,
    /// The version running.
    pub installed: Version,
    pub from: From,
    pub strip: Option<Strip>,
    pub dialog: Option<Dialog>,
    pub card: Card,
    /// The version being installed as this process quits. The next launch finds it here
    /// (`view_prefs`) and compares it with the version it is.
    pub installing: Option<String>,
    inbox: Arc<Mutex<Vec<News>>>,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui {
            phase: Phase::default(),
            installed: Version::parse(crate::menu::VERSION).expect("Cargo.toml's version is major.minor.patch"),
            from: From::default(),
            strip: None,
            dialog: None,
            card: Card::default(),
            installing: None,
            inbox: Arc::default(),
        }
    }
}

impl App {
    /// Whether the last session's install took, then the one check nobody presses anything for.
    pub fn updates_at_launch(&mut self) {
        if let Some(version) = self.updates.installing.take().as_deref().and_then(Version::parse) {
            if version == self.updates.installed {
                self.log.line("updates", format!("Money was updated to {version}"));
                self.updates.strip = Some(Strip::Updated);
            } else if version > self.updates.installed {
                self.log.line("updates", format!("{version} didn't install: still {}", self.updates.installed));
                self.updates.phase = Phase::Failed(Failure::NotInstalled { version, offer: None });
            }
        }
        self.check_for_updates(Asked::Launch);
    }

    fn check_for_updates(&mut self, asked: Asked) {
        let was_checking = matches!(self.updates.phase, Phase::Checking { .. });
        self.move_update(Event::Check(asked));
        if was_checking || !matches!(self.updates.phase, Phase::Checking { .. }) {
            return;
        }
        self.work("check", |source, _| match source.check() {
            Ok(found) => News::Event(Event::Found(found)),
            Err(Trouble::Signature) => News::Event(Event::Failed(Trouble::Signature)),
            Err(Trouble::NoRelease) => News::Event(Event::CheckFailed(Unanswered::NoRelease)),
            Err(_) => News::Event(Event::CheckFailed(Unanswered::NoReply)),
        }, News::Event(Event::CheckFailed(Unanswered::NoReply)));
    }

    /// Runs `job` on a thread of its own; what it returns, and what it reports on the way, is
    /// taken in `poll_updates`. `never` is the answer when it can't be run at all.
    fn work(&mut self, name: &str, job: impl FnOnce(&dyn Source, &dyn Fn(Event)) -> News + Send + 'static, never: News) {
        let inbox = self.updates.inbox.clone();
        let leave = move |inbox: &Mutex<Vec<News>>, news: News| inbox.lock().unwrap_or_else(PoisonError::into_inner).push(news);
        let Some(source) = self.update_source.clone() else {
            // A scene, or a test that brought none.
            leave(&inbox, never);
            return;
        };
        let (theirs, waker) = (inbox.clone(), self.waker());
        let wake = move || {
            if let Some(w) = &waker {
                w();
            }
        };
        let spawned = std::thread::Builder::new().name("money-updates".into()).spawn(move || {
            let shown = std::cell::Cell::new(0);
            let report = |event: Event| {
                // A whole percent at a time is all that is drawn.
                if let Event::Progress(done) = event {
                    let reached = done / PROGRESS_STEP;
                    if shown.replace(reached) == reached {
                        return;
                    }
                }
                leave(&theirs, News::Event(event));
                wake();
            };
            let news = job(source.as_ref(), &report);
            leave(&theirs, news);
            wake();
        });
        if let Err(e) = spawned {
            self.log.line("updates", format!("the {name} couldn't be started ({e})"));
            leave(&inbox, never);
        }
    }

    fn move_update(&mut self, event: Event) {
        let phase = std::mem::take(&mut self.updates.phase);
        self.updates.phase = step(phase, event);
    }

    /// The footer's or Settings' button.
    pub fn press_update(&mut self, from: From, tx: &mut Tx) {
        let Some(action) = self.updates.phase.action() else { return };
        self.updates.from = from;
        self.updates.strip = None;
        match action {
            Action::Check => {
                self.check_for_updates(Asked::Person);
                tx.instant();
            }
            Action::Download => {
                self.download_update();
                tx.instant();
            }
            Action::Confirm | Action::Explain => {
                // "Retry install" asks the question again, not the failure it was dismissed from.
                self.move_update(Event::AskAgain);
                self.open_update_dialog(Dialog::Status);
                if from == From::Footer {
                    self.updates.card = Card::Returning;
                }
            }
        }
    }

    /// Money › Check for Updates…: a dialog with the answer. A download at hand or under way
    /// is what it answers with.
    pub fn check_from_menu(&mut self) {
        self.updates.from = From::Dialog;
        self.updates.strip = None;
        self.check_for_updates(Asked::Person);
        self.open_update_dialog(Dialog::Status);
    }

    pub fn open_update_dialog(&mut self, dialog: Dialog) {
        self.updates.card = Card::Closed;
        self.updates.dialog = Some(dialog);
    }

    /// Rune gives the focus back to what had it: the button, or the very field being typed in.
    pub fn close_update_dialog(&mut self) {
        self.updates.dialog = None;
    }

    /// The dialog's main button.
    pub fn confirm_update_dialog(&mut self, tx: &mut Tx) {
        self.updates.from = From::Dialog;
        match self.updates.phase.action() {
            Some(Action::Check) if matches!(self.updates.phase, Phase::Failed(_)) => self.check_for_updates(Asked::Person),
            Some(Action::Download) => self.download_update(),
            // A copy that couldn't be put in place: the question first, again.
            Some(Action::Confirm) if matches!(self.updates.phase, Phase::Failed(_)) => self.move_update(Event::AskAgain),
            Some(Action::Confirm | Action::Explain) if let Some(what) = self.unfinished() => self.updates.dialog = Some(Dialog::Unfinished(what)),
            Some(Action::Confirm) => self.install_update(),
            // An ordinary quit, so that the app can be moved: asked and saved like any other.
            Some(Action::Explain) => {
                self.updates.dialog = None;
                if self.may_quit() {
                    tx.quit();
                }
            }
            _ => self.close_update_dialog(),
        }
    }

    fn download_update(&mut self) {
        self.move_update(Event::Download);
        let Phase::Downloading { offer, .. } = &self.updates.phase else { return };
        let offer = offer.clone();
        self.work("download", move |source, report| News::Event(source.download(&offer, report)), News::Event(Event::Failed(Trouble::Network)));
    }

    /// The restart was asked for: Money's own quit checks, then the installer. When a check
    /// refuses, its dialog's Retry comes back here (`exit.rs`).
    pub fn install_update(&mut self) {
        self.updates.dialog = None;
        if !self.may_restart() {
            return;
        }
        self.move_update(Event::Install);
        self.work("installer", |source, _| match source.install() {
            Ok(()) => News::HandedOver,
            Err(why) => News::Event(Event::Failed(why)),
        }, News::Event(Event::Failed(Trouble::Lost)));
    }

    /// Typed work a restart would lose.
    fn unfinished(&self) -> Option<Unfinished> {
        if self.expenses.form.is_some() {
            return Some(Unfinished::Bill);
        }
        // Before the two screens below: New book and Import open over them as well.
        if crate::menu::editor_open(self) {
            return Some(Unfinished::Edit);
        }
        if self.book.is_none() {
            let first = &self.books.first;
            // The suggested name, or none at all, is nothing typed.
            let typed = !matches!(first.name.value().trim(), "" | "Home") || !first.password.is_empty() || !first.again.is_empty();
            return typed.then_some(Unfinished::FirstBook);
        }
        let lock = self.books.locked.as_ref()?;
        (!lock.password.is_empty()).then_some(Unfinished::Password)
    }

    /// `main`'s poll: takes what the working thread left. Returns whether anything on screen
    /// changed.
    pub fn poll_updates(&mut self, tx: &mut Tx) -> bool {
        let mut changed = self.close_left_card(tx);
        let news = std::mem::take(&mut *self.updates.inbox.lock().unwrap_or_else(PoisonError::into_inner));
        for news in news {
            changed = true;
            let event = match news {
                News::Event(event) => event,
                News::HandedOver => {
                    self.updates.installing = self.updates.phase.offer().map(|o| o.version.to_string());
                    tx.quit();
                    continue;
                }
            };
            let progress = matches!(event, Event::Progress(_));
            let before = self.updates.phase.clone();
            let installing = matches!(before, Phase::Installing(_));
            self.move_update(event);
            if installing {
                self.stay_open();
                self.open_update_dialog(Dialog::Status);
            }
            if progress || self.updates.phase == before {
                continue;
            }
            self.show_update_result();
            // A launch with nothing to offer says nothing aloud either.
            if self.updates.from != From::Launch || self.updates.phase.offer().is_some() {
                tx.announce(words::detail(&self.updates.phase), LiveRegion::Polite);
            }
        }
        changed
    }

    /// A result is shown where it was asked for: the dialog follows by itself, Settings has its
    /// line, and otherwise the strip says it.
    fn show_update_result(&mut self) {
        let watched = self.updates.dialog == Some(Dialog::Status) || (self.updates.from == From::Settings && self.route == Route::Settings && !self.backups.page);
        if watched || self.updates.from == From::Launch {
            return;
        }
        self.updates.strip = match self.updates.phase {
            Phase::Ready(_) => Some(Strip::Downloaded),
            Phase::Failed(_) => Some(Strip::Failed),
            _ => return,
        };
    }

    fn close_left_card(&mut self, tx: &mut Tx) -> bool {
        let Card::Leaving(at) = self.updates.card else { return false };
        let left = CROSSING.saturating_sub(at.elapsed());
        if !left.is_zero() {
            tx.wake_after(left);
            return false;
        }
        self.updates.card = Card::Closed;
        true
    }

    /// While a dialog is up the card waits as it is: closed, or for the focus to come back.
    pub fn hover_update_card(&mut self, over: bool, tx: &mut Tx) {
        if self.updates.dialog.is_some() {
            return;
        }
        self.updates.card = match (self.updates.card, over) {
            (Card::Focused, _) => Card::Focused,
            (_, true) => Card::Hovered,
            (Card::Hovered, false) => {
                tx.wake_after(CROSSING);
                Card::Leaving(Instant::now())
            }
            (card, false) => card,
        };
    }

    pub fn focus_update_card(&mut self, inside: bool) {
        if self.updates.dialog.is_some() {
            return;
        }
        self.updates.card = match (self.updates.card, inside) {
            // A press focuses the button too; the pointer already has the card.
            (Card::Hovered, true) => Card::Hovered,
            (Card::Returning, true) => Card::Closed,
            (_, true) => Card::Focused,
            (Card::Focused | Card::Returning, false) => Card::Closed,
            (card, false) => card,
        };
    }
}

/// How many bytes a report of progress is apart: about one percent of a release.
const PROGRESS_STEP: u64 = 500_000;
