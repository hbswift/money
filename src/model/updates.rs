//! Where an update of Money itself stands: one [`Phase`], moved only by [`step`].
//!
//! Checking and downloading are different phases with the person between them. No event of a
//! check leads to [`Phase::Downloading`]; only [`Event::Download`] does, and it names nothing: it
//! downloads the offer the phase holds. When the feed has moved on by then the answer is
//! [`Event::Moved`], which shows the new offer and downloads nothing.

use super::release::{Offer, Version};

/// Who asked for a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The one check at launch: it fails quietly.
    Launch,
    Person,
}

/// What the last finished check came to, when there is nothing to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Last {
    #[default]
    Never,
    Current,
    /// The launch check failed.
    Failed(Unanswered),
}

/// How a check failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unanswered {
    /// Nothing answered: offline, most likely.
    NoReply,
    /// GitHub answered, with an error or with something that isn't a release.
    NoRelease,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A check the person asked for.
    Check(Unanswered),
    /// The release, or what was downloaded, isn't what its signature says.
    Rejected { version: Option<Version> },
    /// The download stopped before its end.
    Interrupted(Offer),
    /// Money runs from the disk image or another place it can't replace itself in.
    WrongPlace(Offer),
    /// Where Money was opened from there is another version now, perhaps a newer one, or none.
    Replaced(Offer),
    /// The folder doesn't let this person replace Money. `staged`: the download is done.
    NotWritable { offer: Offer, staged: bool },
    /// Money restarted, or tried to, and is still the older version.
    NotInstalled { version: Version, offer: Option<Offer> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle(Last),
    /// `kept`: the offer to go back to if the check fails. `missed`: the version whose install
    /// didn't take, still to be said once it is found again.
    Checking { asked: Asked, kept: Option<Offer>, missed: Option<Version> },
    Available(Offer),
    Downloading { offer: Offer, done: u64 },
    Verifying(Offer),
    Ready(Offer),
    /// The person approved the restart and everything is saved.
    Installing(Offer),
    Failed(Failure),
}

impl Default for Phase {
    fn default() -> Phase {
        Phase::Idle(Last::Never)
    }
}

/// What the footer, Settings and the dialogs' main button do in a phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Check,
    Download,
    /// Ask before restarting.
    Confirm,
    /// Say what has to be done outside Money, which has to quit for it.
    Explain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Check(Asked),
    /// The check's answer: a newer release, or none.
    Found(Option<Offer>),
    CheckFailed(Unanswered),
    Download,
    Progress(u64),
    /// Every byte is here; the bundle is being verified.
    Downloaded,
    Staged,
    /// The feed no longer offers what was asked for, but this (or nothing).
    Moved(Option<Offer>),
    /// The next try at putting a verified copy in place is asked for like the first.
    AskAgain,
    /// The restart was approved and Money's own quit checks passed.
    Install,
    /// The download, or handing over to the installer, came to this.
    Failed(Trouble),
}

/// Why a download or an install stopped, as the code that does it knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Network,
    /// The feed answered with an error or something unusable.
    NoRelease,
    Signature,
    WrongPlace,
    NotWritable,
    Replaced,
    /// The verified copy is gone or couldn't be started.
    Lost,
}

impl Phase {
    /// The release this phase is about.
    pub fn offer(&self) -> Option<&Offer> {
        match self {
            Phase::Idle(_) => None,
            Phase::Checking { kept, .. } => kept.as_ref(),
            Phase::Available(o) | Phase::Downloading { offer: o, .. } | Phase::Verifying(o) | Phase::Ready(o) | Phase::Installing(o) => Some(o),
            Phase::Failed(f) => match f {
                Failure::Check(_) | Failure::Rejected { .. } => None,
                Failure::Interrupted(o) | Failure::WrongPlace(o) | Failure::Replaced(o) | Failure::NotWritable { offer: o, .. } => Some(o),
                Failure::NotInstalled { offer, .. } => offer.as_ref(),
            },
        }
    }

    /// Whether something is under way that a press can't hurry.
    pub fn busy(&self) -> bool {
        matches!(self, Phase::Checking { .. } | Phase::Downloading { .. } | Phase::Verifying(_) | Phase::Installing(_))
    }

    /// What pressing the update button does; nothing while busy.
    pub fn action(&self) -> Option<Action> {
        if self.busy() {
            return None;
        }
        Some(match self {
            Phase::Available(_) | Phase::Failed(Failure::Interrupted(_) | Failure::NotWritable { staged: false, .. } | Failure::NotInstalled { offer: Some(_), .. }) => Action::Download,
            Phase::Ready(_) | Phase::Failed(Failure::NotWritable { staged: true, .. }) => Action::Confirm,
            Phase::Failed(Failure::WrongPlace(_) | Failure::Replaced(_)) => Action::Explain,
            _ => Action::Check,
        })
    }

    /// How much of the download is here, 0 to 100.
    pub fn percent(&self) -> u64 {
        match self {
            Phase::Downloading { offer, done } => (*done).min(offer.size) * 100 / offer.size.max(1),
            _ => 0,
        }
    }
}

/// The phase after `event`. An event that doesn't belong to the phase (a late answer) changes
/// nothing.
pub fn step(phase: Phase, event: Event) -> Phase {
    match (phase, event) {
        // Pressed during the launch check: that check now answers the person.
        (Phase::Checking { kept, missed, .. }, Event::Check(Asked::Person)) => Phase::Checking { asked: Asked::Person, kept, missed },
        // A verified download is never given up for a check.
        (phase, Event::Check(asked)) if !phase.busy() && phase.action() != Some(Action::Confirm) => {
            let missed = match &phase {
                Phase::Failed(Failure::NotInstalled { version, .. }) => Some(*version),
                _ => None,
            };
            Phase::Checking { asked, kept: phase.offer().cloned(), missed }
        }
        (Phase::Checking { asked: Asked::Launch, missed: Some(version), .. }, Event::Found(Some(offer))) if offer.version == version => {
            Phase::Failed(Failure::NotInstalled { version, offer: Some(offer) })
        }
        (Phase::Checking { .. }, Event::Found(found)) | (Phase::Downloading { .. }, Event::Moved(found)) => match found {
            Some(offer) => Phase::Available(offer),
            None => Phase::Idle(Last::Current),
        },
        (Phase::Checking { asked, kept, missed }, Event::CheckFailed(why)) => match (asked, kept, missed) {
            (Asked::Launch, offer, Some(version)) => Phase::Failed(Failure::NotInstalled { version, offer }),
            (_, Some(offer), _) => Phase::Available(offer),
            (Asked::Launch, None, None) => Phase::Idle(Last::Failed(why)),
            (Asked::Person, None, _) => Phase::Failed(Failure::Check(why)),
        },
        (Phase::Checking { .. }, Event::Failed(Trouble::Signature)) => Phase::Failed(Failure::Rejected { version: None }),
        (phase, Event::Download) if phase.action() == Some(Action::Download) => match phase.offer() {
            Some(offer) => Phase::Downloading { offer: offer.clone(), done: 0 },
            None => phase,
        },
        (Phase::Downloading { offer, done }, Event::Progress(now)) => Phase::Downloading { offer, done: now.max(done) },
        (Phase::Downloading { offer, .. }, Event::Downloaded) => Phase::Verifying(offer),
        // A copy verified earlier is taken up without downloading it again.
        (Phase::Downloading { offer, .. } | Phase::Verifying(offer), Event::Staged) => Phase::Ready(offer),
        (Phase::Failed(Failure::NotWritable { offer, staged: true }), Event::AskAgain) => Phase::Ready(offer),
        (Phase::Ready(offer), Event::Install) => Phase::Installing(offer),
        (Phase::Downloading { offer, .. } | Phase::Verifying(offer), Event::Failed(why)) => Phase::Failed(match why {
            Trouble::Network | Trouble::NoRelease | Trouble::Lost => Failure::Interrupted(offer),
            Trouble::Signature => Failure::Rejected { version: Some(offer.version) },
            Trouble::WrongPlace => Failure::WrongPlace(offer),
            Trouble::Replaced => Failure::Replaced(offer),
            Trouble::NotWritable => Failure::NotWritable { offer, staged: false },
        }),
        (Phase::Installing(offer), Event::Failed(why)) => Phase::Failed(match why {
            Trouble::Signature => Failure::Rejected { version: Some(offer.version) },
            Trouble::WrongPlace => Failure::WrongPlace(offer),
            Trouble::Replaced => Failure::Replaced(offer),
            Trouble::NotWritable => Failure::NotWritable { offer, staged: true },
            Trouble::Network | Trouble::NoRelease | Trouble::Lost => Failure::NotInstalled { version: offer.version, offer: Some(offer) },
        }),
        (phase, _) => phase,
    }
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
