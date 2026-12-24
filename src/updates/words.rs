//! What each phase of an update says: the approved wording (docs/spec/updates.md), in one place
//! for the footer's button, its card, Settings and the dialogs.

use crate::model::release::Version;
use crate::model::updates::{Failure, Last, Phase, Unanswered};

/// The button's help and accessible name.
pub fn help(phase: &Phase, installed: Version) -> String {
    match phase {
        Phase::Idle(Last::Never) => "Check for updates".into(),
        Phase::Idle(Last::Current) => format!("Money {installed} is the latest version. Click to check again."),
        Phase::Idle(Last::Failed(Unanswered::NoReply)) => "Check for updates. Money couldn\u{2019}t reach GitHub.".into(),
        Phase::Idle(Last::Failed(Unanswered::NoRelease)) => "Check for updates. GitHub didn\u{2019}t have the update information.".into(),
        Phase::Checking { .. } => "Checking for updates\u{2026}".into(),
        Phase::Available(o) => format!("Update {} ready to download ({}).", o.version, o.size_words()),
        Phase::Downloading { .. } => format!("Downloading update ({}%)", phase.percent()),
        Phase::Verifying(o) => format!("Verifying Money {}\u{2026}", o.version),
        Phase::Ready(o) => format!("Update {} downloaded. Click to restart and install.", o.version),
        Phase::Installing(o) => format!("Installing Money {}\u{2026}", o.version),
        Phase::Failed(f) => match f {
            Failure::Check(Unanswered::NoReply) => "Couldn\u{2019}t check for updates. Click to retry.".into(),
            Failure::Check(Unanswered::NoRelease) => "GitHub didn\u{2019}t have the update information. Click to retry.".into(),
            Failure::Rejected { .. } => "Invalid signature. Click to check again.".into(),
            Failure::Interrupted(o) => format!("Download failed for {}. Click to retry.", o.version),
            Failure::WrongPlace(_) => "Move Money to Applications. Click for instructions.".into(),
            Failure::Replaced(_) => "Money was moved or replaced. Click for instructions.".into(),
            Failure::NotWritable { offer, .. } => format!("Install failed for {}. Click to retry.", offer.version),
            Failure::NotInstalled { version, offer: Some(_) } => format!("Update {version} didn\u{2019}t install. Click to download again."),
            Failure::NotInstalled { version, offer: None } => format!("Update {version} didn\u{2019}t install. Click to check again."),
        },
    }
}

/// The release card's title; `None` where the help text alone is shown.
pub fn heading(phase: &Phase) -> Option<String> {
    Some(match phase {
        Phase::Available(_) => "Update ready to download".into(),
        Phase::Downloading { .. } => format!("Downloading update ({}%)", phase.percent()),
        Phase::Verifying(_) => "Verifying update".into(),
        Phase::Ready(_) => "Update ready to install".into(),
        Phase::Failed(Failure::Interrupted(_)) => "Download interrupted".into(),
        Phase::Failed(Failure::NotWritable { .. }) => "Install failed".into(),
        Phase::Failed(Failure::NotInstalled { .. }) => "The update didn\u{2019}t install".into(),
        _ => return None,
    })
}

/// Settings' status line, also the progress dialog's.
pub fn detail(phase: &Phase) -> String {
    match phase {
        Phase::Idle(Last::Never) => "Not checked yet.".into(),
        Phase::Idle(Last::Current) => "You have the latest version.".into(),
        Phase::Idle(Last::Failed(Unanswered::NoReply)) => "Last check couldn\u{2019}t reach GitHub.".into(),
        Phase::Idle(Last::Failed(Unanswered::NoRelease)) => "Last check found no update information.".into(),
        Phase::Checking { .. } => "Checking for updates\u{2026}".into(),
        Phase::Available(o) => format!("{} available \u{b7} {}", o.version, o.size_words()),
        Phase::Downloading { offer, .. } => format!("{} \u{b7} {}% of {}", offer.version, phase.percent(), offer.size_words()),
        Phase::Verifying(o) => format!("Verifying Money {}\u{2026}", o.version),
        Phase::Ready(o) => format!("{} is ready to install.", o.version),
        Phase::Installing(o) => format!("Installing Money {}\u{2026}", o.version),
        Phase::Failed(f) => match f {
            Failure::Check(Unanswered::NoReply) => "Couldn\u{2019}t reach GitHub. Check your internet connection.".into(),
            Failure::Check(Unanswered::NoRelease) => "GitHub didn\u{2019}t have the update information.".into(),
            Failure::Rejected { .. } => "Invalid signature. Nothing was installed.".into(),
            Failure::Interrupted(_) => "Download interrupted. Try again.".into(),
            Failure::WrongPlace(_) => "Move Money to Applications first.".into(),
            Failure::Replaced(_) => "Quit Money and open it again first.".into(),
            Failure::NotWritable { .. } => "Check permissions for Money in Applications.".into(),
            Failure::NotInstalled { version, .. } => format!("{version} didn\u{2019}t install."),
        },
    }
}

/// Settings' button.
pub fn button(phase: &Phase) -> &'static str {
    match phase {
        Phase::Idle(Last::Current) => "Up to date",
        Phase::Idle(_) => "Check for updates",
        Phase::Checking { .. } => "Checking",
        Phase::Available(_) => "Download",
        Phase::Downloading { .. } => "Downloading",
        Phase::Verifying(_) => "Verifying",
        Phase::Ready(_) => "Install",
        Phase::Installing(_) => "Installing",
        Phase::Failed(Failure::WrongPlace(_) | Failure::Replaced(_)) => "How to update",
        Phase::Failed(f) => retry(f),
    }
}

/// The button that goes on from a failure.
pub fn retry(failure: &Failure) -> &'static str {
    match failure {
        Failure::Check(_) => "Try again",
        Failure::Rejected { .. } | Failure::NotInstalled { offer: None, .. } => "Check again",
        Failure::Interrupted(_) | Failure::NotWritable { staged: false, .. } | Failure::NotInstalled { .. } => "Retry download",
        Failure::NotWritable { staged: true, .. } => "Retry install",
        Failure::WrongPlace(_) | Failure::Replaced(_) => "Quit Money",
    }
}

/// A failure's title and its explanation.
pub fn failure(failure: &Failure, installed: Version) -> (&'static str, String) {
    match failure {
        Failure::Check(why) => ("Couldn\u{2019}t check for updates", match why {
            Unanswered::NoReply => "Money couldn\u{2019}t reach GitHub. Check your internet connection and try again.".into(),
            Unanswered::NoRelease => "GitHub didn\u{2019}t have the update information. Try again later.".into(),
        }),
        Failure::Rejected { version } => {
            let what = version.map_or_else(|| "the update".to_owned(), |v| format!("Money {v}"));
            ("Money couldn\u{2019}t verify the update", format!("The signature for {what} was invalid. Nothing was installed. Check again for a new download."))
        }
        Failure::Interrupted(o) => ("Download interrupted", format!("The download stopped before it finished. Try downloading Money {} again.", o.version)),
        Failure::WrongPlace(_) => ("Move Money to Applications", "Quit Money, move it to the Applications folder, then open it there and check again.".into()),
        Failure::Replaced(_) => (
            "Money was moved or replaced while it was open",
            "The copy that\u{2019}s running isn\u{2019}t in its folder any more. Nothing was installed. Quit Money, then open it again.".into(),
        ),
        Failure::NotWritable { .. } => (
            "Money couldn\u{2019}t install the update",
            "You don\u{2019}t have permission to replace Money in Applications. Check the folder permissions, then try again.".into(),
        ),
        Failure::NotInstalled { version, offer } => {
            let next = if offer.is_some() { format!("Download {version} again to retry.") } else { "Check again to retry.".into() };
            ("The update didn\u{2019}t install", format!("You\u{2019}re still using Money {installed}. {next}"))
        }
    }
}
