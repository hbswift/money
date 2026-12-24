//! Updates' scenes: 0.1.0 running, 0.2.0 on offer, nothing asked of GitHub.

use super::{Card, Dialog, From, Strip, Unfinished};
use crate::app::{App, Route, Scene};
use crate::model::demo;
use crate::model::release::{Notes, Offer, Version};
use crate::model::updates::{Asked, Failure, Last, Phase, Unanswered};

const NOTES: &str = "- Compare two balance dates side by side.\n- Filter bills by tag to see what you spent.\n- See upcoming paydays in Cash flow.\n";

fn version(text: &str) -> Version {
    Version::parse(text).unwrap_or_else(|| super::Ui::default().installed)
}

/// The offer the design shows: 60 MB, published three hours before a scene's clock.
pub fn offer() -> Offer {
    let mut notes = Notes::parse(NOTES);
    notes.published = Some(1_800_000_000 - 3 * 3_600);
    Offer { version: version("0.2.0"), size: 60_000_000, digest: String::new(), notes }
}

fn at(s: &mut App, route: Route, phase: Phase) {
    *s = App::scene(demo::data(), route);
    s.updates.installed = version("0.1.0");
    s.updates.phase = phase;
}

fn asked(s: &mut App, phase: Phase) {
    at(s, Route::Overview, phase);
    s.updates.dialog = Some(Dialog::Status);
}

fn downloading() -> Phase {
    Phase::Downloading { offer: offer(), done: 25_200_000 }
}

pub const SCENES: &[Scene] = &[
    ("updates", |s| at(s, Route::Overview, Phase::default())),
    ("updates-settings", |s| at(s, Route::Settings, Phase::default())),
    ("updates-current", |s| at(s, Route::Settings, Phase::Idle(Last::Current))),
    ("updates-offline", |s| at(s, Route::Settings, Phase::Idle(Last::Failed(Unanswered::NoReply)))),
    ("updates-no-release", |s| at(s, Route::Settings, Phase::Idle(Last::Failed(Unanswered::NoRelease)))),
    ("updates-checking", |s| at(s, Route::Settings, Phase::Checking { asked: Asked::Launch, kept: None, missed: None })),
    ("updates-available", |s| at(s, Route::Overview, Phase::Available(offer()))),
    ("updates-available-settings", |s| at(s, Route::Settings, Phase::Available(offer()))),
    ("updates-notes", |s| {
        at(s, Route::Overview, Phase::Available(offer()));
        s.updates.card = Card::Focused;
    }),
    ("updates-notes-long", |s| {
        at(s, Route::Overview, Phase::Available(offer()));
        s.updates.card = Card::Focused;
        let long = "- Something that changed in this release, told at some length so that it wraps.\n- Something else.\n".repeat(12);
        if let Phase::Available(o) = &mut s.updates.phase {
            o.notes.bullets = Notes::parse(&long).bullets;
        }
    }),
    ("updates-downloading", |s| {
        at(s, Route::Settings, downloading());
        s.updates.card = Card::Focused;
    }),
    ("updates-verifying", |s| at(s, Route::Settings, Phase::Verifying(offer()))),
    ("updates-ready", |s| {
        at(s, Route::Settings, Phase::Ready(offer()));
        s.updates.strip = Some(Strip::Downloaded);
    }),
    ("updates-updated", |s| {
        at(s, Route::Settings, Phase::Idle(Last::Current));
        s.updates.installed = version("0.2.0");
        s.updates.strip = Some(Strip::Updated);
    }),
    ("updates-failed-strip", |s| {
        at(s, Route::Overview, Phase::Failed(Failure::Interrupted(offer())));
        s.updates.from = From::Footer;
        s.updates.strip = Some(Strip::Failed);
        s.updates.card = Card::Focused;
    }),
    ("updates-menu-checking", |s| asked(s, Phase::Checking { asked: Asked::Person, kept: None, missed: None })),
    ("updates-menu-current", |s| asked(s, Phase::Idle(Last::Current))),
    ("updates-menu-available", |s| asked(s, Phase::Available(offer()))),
    ("updates-menu-downloading", |s| asked(s, downloading())),
    ("updates-confirm", |s| asked(s, Phase::Ready(offer()))),
    ("updates-confirm-locked", |s| {
        *s = crate::books::scenes::family(Route::Overview);
        s.updates.installed = version("0.1.0");
        s.show_locked("Home".into(), Default::default(), Default::default(), false);
        s.updates.phase = Phase::Ready(offer());
        s.updates.dialog = Some(Dialog::Status);
    }),
    ("updates-unfinished", |s| {
        at(s, Route::Expenses, Phase::Ready(offer()));
        s.expenses.form = Some(Default::default());
        s.updates.dialog = Some(Dialog::Unfinished(Unfinished::Bill));
    }),
    ("updates-check-failed", |s| asked(s, Phase::Failed(Failure::Check(Unanswered::NoReply)))),
    ("updates-check-no-release", |s| asked(s, Phase::Failed(Failure::Check(Unanswered::NoRelease)))),
    ("updates-check-no-release-settings", |s| at(s, Route::Settings, Phase::Failed(Failure::Check(Unanswered::NoRelease)))),
    ("updates-interrupted", |s| asked(s, Phase::Failed(Failure::Interrupted(offer())))),
    ("updates-rejected", |s| asked(s, Phase::Failed(Failure::Rejected { version: Some(version("0.2.0")) }))),
    ("updates-wrong-place", |s| asked(s, Phase::Failed(Failure::WrongPlace(offer())))),
    ("updates-replaced", |s| asked(s, Phase::Failed(Failure::Replaced(offer())))),
    ("updates-not-writable", |s| asked(s, Phase::Failed(Failure::NotWritable { offer: offer(), staged: true }))),
    ("updates-not-installed", |s| asked(s, Phase::Failed(Failure::NotInstalled { version: version("0.2.0"), offer: Some(offer()) }))),
    ("updates-installing", |s| {
        at(s, Route::Overview, Phase::Installing(offer()));
        s.exit.purpose = crate::exit::Purpose::HandingOver;
    }),
];
