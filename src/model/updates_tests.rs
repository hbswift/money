use super::*;
use crate::model::release::Notes;

fn offer(version: &str) -> Offer {
    Offer { version: Version::parse(version).unwrap(), size: 60_000_000, digest: format!("digest of {version}"), notes: Notes::default() }
}

fn run(from: Phase, events: impl IntoIterator<Item = Event>) -> Phase {
    events.into_iter().fold(from, step)
}

/// One of every phase, the failures included.
fn every() -> Vec<Phase> {
    let o = || offer("0.2.0");
    let version = o().version;
    vec![
        Phase::Idle(Last::Never),
        Phase::Idle(Last::Current),
        Phase::Idle(Last::Failed(Unanswered::NoReply)),
        Phase::Idle(Last::Failed(Unanswered::NoRelease)),
        Phase::Checking { asked: Asked::Launch, kept: None, missed: None },
        Phase::Checking { asked: Asked::Person, kept: Some(o()), missed: None },
        Phase::Available(o()),
        Phase::Downloading { offer: o(), done: 3 },
        Phase::Verifying(o()),
        Phase::Ready(o()),
        Phase::Installing(o()),
        Phase::Failed(Failure::Check(Unanswered::NoReply)),
        Phase::Failed(Failure::Check(Unanswered::NoRelease)),
        Phase::Failed(Failure::Rejected { version: Some(version) }),
        Phase::Failed(Failure::Interrupted(o())),
        Phase::Failed(Failure::WrongPlace(o())),
        Phase::Failed(Failure::Replaced(o())),
        Phase::Failed(Failure::NotWritable { offer: o(), staged: false }),
        Phase::Failed(Failure::NotWritable { offer: o(), staged: true }),
        Phase::Failed(Failure::NotInstalled { version, offer: None }),
        Phase::Failed(Failure::NotInstalled { version, offer: Some(o()) }),
    ]
}

fn every_event() -> Vec<Event> {
    let mut all = vec![
        Event::Check(Asked::Launch),
        Event::Check(Asked::Person),
        Event::Found(None),
        Event::Found(Some(offer("0.3.0"))),
        Event::CheckFailed(Unanswered::NoReply),
        Event::CheckFailed(Unanswered::NoRelease),
        Event::Download,
        Event::Progress(9),
        Event::Downloaded,
        Event::Staged,
        Event::Moved(None),
        Event::Moved(Some(offer("0.3.0"))),
        Event::AskAgain,
        Event::Install,
    ];
    all.extend([Trouble::Network, Trouble::NoRelease, Trouble::Signature, Trouble::WrongPlace, Trouble::Replaced, Trouble::NotWritable, Trouble::Lost].map(Event::Failed));
    all
}

#[test]
fn only_the_persons_press_downloads_and_only_what_they_were_shown() {
    for phase in every() {
        for event in every_event() {
            let next = step(phase.clone(), event.clone());
            if let Phase::Downloading { offer, .. } = &next
                && !matches!(phase, Phase::Downloading { .. })
            {
                assert_eq!(event, Event::Download, "{phase:?}");
                assert_eq!(Some(offer), phase.offer());
                assert_eq!(phase.action(), Some(Action::Download));
            }
            // Nor does anything but an approved restart install, and only a verified copy.
            if matches!(next, Phase::Installing(_)) && !matches!(phase, Phase::Installing(_)) {
                assert_eq!(event, Event::Install);
                assert!(matches!(phase, Phase::Ready(_)), "{phase:?}");
            }
            if matches!(next, Phase::Ready(_)) && !matches!(phase, Phase::Ready(_)) {
                let kept = matches!(phase, Phase::Failed(Failure::NotWritable { staged: true, .. }));
                assert_eq!(event, if kept { Event::AskAgain } else { Event::Staged }, "{phase:?}");
            }
        }
    }
}

#[test]
fn a_verified_download_outlasts_everything_but_an_install() {
    let ready = Phase::Ready(offer("0.2.0"));
    for event in every_event().into_iter().filter(|e| *e != Event::Install) {
        assert_eq!(step(ready.clone(), event), ready);
    }
}

#[test]
fn an_update_from_launch_to_restart() {
    let found = run(Phase::default(), [Event::Check(Asked::Launch), Event::Found(Some(offer("0.2.0")))]);
    assert_eq!(found, Phase::Available(offer("0.2.0")));
    let half = run(found, [Event::Download, Event::Progress(25_200_000), Event::Progress(1)]);
    assert_eq!(half.percent(), 42);
    let ready = run(half, [Event::Progress(60_000_000), Event::Downloaded, Event::Staged]);
    assert_eq!(ready, Phase::Ready(offer("0.2.0")));
    assert_eq!(step(ready, Event::Install), Phase::Installing(offer("0.2.0")));
}

#[test]
fn a_feed_that_moved_on_shows_the_new_offer_without_fetching_it() {
    let downloading = step(Phase::Available(offer("0.2.0")), Event::Download);
    assert_eq!(step(downloading.clone(), Event::Moved(Some(offer("0.3.0")))), Phase::Available(offer("0.3.0")));
    assert_eq!(step(downloading, Event::Moved(None)), Phase::Idle(Last::Current));
}

#[test]
fn the_launch_check_fails_quietly_and_the_persons_says_so() {
    for why in [Unanswered::NoReply, Unanswered::NoRelease] {
        let failed = || Event::CheckFailed(why);
        assert_eq!(run(Phase::default(), [Event::Check(Asked::Launch), failed()]), Phase::Idle(Last::Failed(why)));
        assert_eq!(run(Phase::default(), [Event::Check(Asked::Person), failed()]), Phase::Failed(Failure::Check(why)));
        // Asked for while the launch check was still out.
        assert_eq!(run(Phase::default(), [Event::Check(Asked::Launch), Event::Check(Asked::Person), failed()]), Phase::Failed(Failure::Check(why)));
        // With an offer at hand the offer stays.
        let kept = run(Phase::Available(offer("0.2.0")), [Event::Check(Asked::Person), failed()]);
        assert_eq!(kept, Phase::Available(offer("0.2.0")));
    }
    // A release whose signature is wrong is never kept.
    let refused = run(Phase::Available(offer("0.2.0")), [Event::Check(Asked::Person), Event::Failed(Trouble::Signature)]);
    assert_eq!(refused, Phase::Failed(Failure::Rejected { version: None }));
}

#[test]
fn each_failure_leads_back_the_right_way() {
    let downloading = || step(Phase::Available(offer("0.2.0")), Event::Download);
    let installing = || step(Phase::Ready(offer("0.2.0")), Event::Install);
    for (from, why, action) in [
        (downloading(), Trouble::Network, Action::Download),
        (downloading(), Trouble::NoRelease, Action::Download),
        (downloading(), Trouble::Signature, Action::Check),
        (downloading(), Trouble::WrongPlace, Action::Explain),
        (downloading(), Trouble::NotWritable, Action::Download),
        (installing(), Trouble::NotWritable, Action::Confirm),
        (installing(), Trouble::Lost, Action::Download),
        (installing(), Trouble::Replaced, Action::Explain),
        (installing(), Trouble::Signature, Action::Check),
    ] {
        let failed = step(from, Event::Failed(why));
        assert!(matches!(failed, Phase::Failed(_)));
        assert_eq!(failed.action(), Some(action), "{failed:?}");
    }
}

#[test]
fn an_update_that_didnt_take_is_said_until_it_is_offered_again() {
    let version = offer("0.2.0").version;
    let start = Phase::Failed(Failure::NotInstalled { version, offer: None });
    let checking = step(start, Event::Check(Asked::Launch));
    let again = step(checking.clone(), Event::Found(Some(offer("0.2.0"))));
    assert_eq!(again, Phase::Failed(Failure::NotInstalled { version, offer: Some(offer("0.2.0")) }));
    assert_eq!(again.action(), Some(Action::Download));
    assert_eq!(step(checking.clone(), Event::CheckFailed(Unanswered::NoReply)), Phase::Failed(Failure::NotInstalled { version, offer: None }));
    // A newer release has taken its place.
    assert_eq!(step(checking, Event::Found(Some(offer("0.3.0")))), Phase::Available(offer("0.3.0")));
}

#[test]
fn busy_phases_have_no_action_and_ignore_a_second_press() {
    for phase in every().into_iter().filter(Phase::busy) {
        assert_eq!(phase.action(), None);
        assert_eq!(step(phase.clone(), Event::Download), phase);
        assert_eq!(step(phase.clone(), Event::Install), phase);
    }
}
