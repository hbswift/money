//! The whole flow in the real app, clicked and typed. `Hub` answers when the test says so; the
//! real feed and signatures are in `github_tests.rs`, and what a restart waits for in
//! `restart_tests.rs`.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Mods, QuitReason, QuitResponse, Runtime};

use super::scenes::offer;
use super::*;
use crate::books::folder;
use crate::model::release::Offer;
use crate::model::updates::{Last, Unanswered};
use crate::model::{AccountCategory, Data, demo};
use crate::testutil::{TempDir, focused_key, frames, node, press, runtime, saved, shows_text, store};

/// What the test lets the outside answer, in the order it is asked.
pub enum Say {
    Check(Result<Option<Offer>, Trouble>),
    Report(Event),
    Download(Event),
    Install(Result<(), Trouble>),
}

struct Hub {
    says: Mutex<Receiver<Say>>,
    asked: Mutex<Vec<String>>,
}

impl Hub {
    fn next(&self, asked: String) -> Say {
        self.asked.lock().unwrap().push(asked);
        self.says.lock().unwrap().recv().expect("the test has an answer")
    }
}

impl Source for Hub {
    fn check(&self) -> Result<Option<Offer>, Trouble> {
        let Say::Check(answer) = self.next("check".into()) else { panic!("asked to check") };
        answer
    }

    fn download(&self, offer: &Offer, report: &dyn Fn(Event)) -> Event {
        let mut say = self.next(format!("download {}", offer.version));
        loop {
            match say {
                Say::Report(event) => report(event),
                Say::Download(event) => return event,
                _ => panic!("asked to download"),
            }
            say = self.says.lock().unwrap().recv().expect("the test has an answer");
        }
    }

    fn install(&self) -> Result<(), Trouble> {
        let Say::Install(answer) = self.next("install".into()) else { panic!("asked to install") };
        answer
    }
}

pub struct Bench {
    pub rt: Box<Runtime<App>>,
    says: Sender<Say>,
    hub: Arc<Hub>,
}

impl Bench {
    /// The app over `app` at 0.1.0, its launch check just asked for.
    pub fn new(app: App) -> Bench {
        Bench::installing(app, None)
    }

    pub fn installing(mut app: App, version: Option<&str>) -> Bench {
        let (says, answers) = channel();
        let hub = Arc::new(Hub { says: Mutex::new(answers), asked: Mutex::default() });
        app.updates.installed = Version::parse("0.1.0").unwrap();
        app.updates.installing = version.map(str::to_owned);
        app.update_source = Some(hub.clone());
        let mut rt = Box::new(runtime(app));
        rt.frame(0.0);
        // A headless runtime has no `setup`, which starts the check in a window.
        rt.update(|s, _| s.updates_at_launch());
        frames(&mut rt, 2);
        Bench { rt, says, hub }
    }

    /// The demo's Overview, with 0.2.0 found at launch.
    pub fn offered() -> Bench {
        let mut bench = Bench::new(App::scene(demo::data(), Route::Overview));
        bench.say(Say::Check(Ok(Some(offer()))));
        bench
    }

    /// Answers, and runs frames until the app has taken it.
    pub fn say(&mut self, say: Say) {
        let before = self.rt.state.updates.phase.clone();
        self.says.send(say).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while self.rt.state.updates.phase == before && !self.handed_over() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
            frames(&mut self.rt, 1);
        }
        frames(&mut self.rt, 30);
    }

    pub fn click(&mut self, key: &str) {
        self.rt.click(key);
        frames(&mut self.rt, 30);
    }

    pub fn menu(&mut self) {
        self.rt.update(|s, tx| {
            let command = crate::menu::COMMANDS.iter().find(|c| c.id == "check-updates").unwrap();
            crate::menu::run(s, command, tx);
        });
        frames(&mut self.rt, 30);
    }

    pub fn shows(&self, text: &str) -> bool {
        shows_text(&self.rt.accessibility_json(), text)
    }

    pub fn asked(&self) -> Vec<String> {
        self.hub.asked.lock().unwrap().clone()
    }

    /// The process is ending so that the helper can swap the app. (A headless runtime runs
    /// no `Tx::quit`; the two are set in one place.)
    pub fn handed_over(&self) -> bool {
        self.rt.state.updates.installing.is_some()
    }

    pub fn phase(&self) -> &Phase {
        &self.rt.state.updates.phase
    }

    /// Downloaded and verified, from the footer.
    pub fn ready(mut self) -> Bench {
        self.click("updates/button");
        self.say(Say::Download(Event::Staged));
        assert_eq!(*self.phase(), Phase::Ready(offer()));
        self
    }
}

pub fn help(bench: &Bench) -> String {
    let tree = bench.rt.accessibility_json();
    node(&tree, "updates/button").and_then(|n| n.get("name")?.as_str().map(str::to_owned)).expect("the button is there")
}

#[test]
fn from_the_launch_check_to_the_restart() {
    let dir = TempDir::new("update-flow");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap();
    let mut bench = Bench::new(App::new(Data::new_file(), Some(store(&dir.0)), demo::today()));
    assert_eq!(help(&bench), "Checking for updates…");
    bench.say(Say::Check(Ok(Some(offer()))));
    assert_eq!(bench.asked(), ["check"], "one check, and no download");
    assert_eq!(help(&bench), "Update 0.2.0 ready to download (60 MB).");

    bench.click("updates/button");
    bench.say(Say::Report(Event::Progress(25_200_000)));
    assert_eq!(help(&bench), "Downloading update (42%)");
    // Pressing it now does nothing.
    bench.click("updates/button");
    bench.say(Say::Report(Event::Downloaded));
    assert_eq!(help(&bench), "Verifying Money 0.2.0…");
    bench.say(Say::Download(Event::Staged));
    assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
    assert_eq!(bench.rt.state.updates.dialog, None, "a finished download never opens a dialog");
    assert!(bench.shows("Money 0.2.0 downloaded."));

    bench.click("updates/strip/act");
    assert!(bench.shows("Install update 0.2.0 and restart Money?"));
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/dialog/confirm"));
    bench.rt.update(|s, _| { s.edit(|d| d.add_account("Just before restarting", AccountCategory::Cash)); });
    press(&mut bench.rt, Key::Enter);
    frames(&mut bench.rt, 5);
    assert!(bench.shows("Installing Money 0.2.0…"));
    assert!(!bench.shows("Net worth"), "the balances are covered");
    // Saved before the installer was asked for anything, and nothing quits in between.
    assert!(saved(&dir.0, "Home").accounts.iter().any(|a| a.name == "Just before restarting"));
    assert_eq!(bench.rt.request_quit(QuitReason::User), QuitResponse::Defer);
    bench.say(Say::Install(Ok(())));
    assert!(bench.handed_over());
    assert_eq!(crate::view_prefs::ViewPrefs::capture(&bench.rt.state).installing.as_deref(), Some("0.2.0"));
}

#[test]
fn a_quiet_launch_and_the_persons_own_check() {
    let mut bench = Bench::new(App::scene(demo::data(), Route::Overview));
    bench.say(Say::Check(Err(Trouble::Network)));
    assert_eq!(*bench.phase(), Phase::Idle(Last::Failed(Unanswered::NoReply)));
    assert_eq!((bench.rt.state.updates.strip, bench.rt.state.updates.dialog), (None, None));
    assert!(bench.rt.take_announcements().is_empty(), "nor aloud");
    assert_eq!(help(&bench), "Check for updates. Money couldn’t reach GitHub.");
    frames(&mut bench.rt, 600);
    assert_eq!(bench.asked(), ["check"], "nothing is tried again by itself");

    bench.click("updates/button");
    bench.say(Say::Check(Err(Trouble::Network)));
    assert!(bench.shows("Couldn’t check for updates."));
    bench.click("updates/strip/act");
    assert!(bench.shows("Money couldn’t reach GitHub. Check your internet connection and try again."));
    bench.click("updates/dialog/confirm");
    assert!(bench.shows("You’re using Money 0.1.0."));
    bench.say(Say::Check(Ok(None)));
    assert!(bench.shows("Money 0.1.0 is the latest version."));
    bench.click("updates/dialog/cancel");
    assert_eq!(help(&bench), "Money 0.1.0 is the latest version. Click to check again.");
}

/// GitHub answered, but not with a release: said everywhere a failed check is, and never as
/// being offline.
#[test]
fn a_check_github_couldnt_answer_doesnt_blame_the_connection() {
    let offline = |bench: &Bench| bench.shows("reach GitHub") || bench.shows("internet connection");
    let mut bench = Bench::new(App::scene(demo::data(), Route::Overview));
    bench.say(Say::Check(Err(Trouble::NoRelease)));
    assert_eq!(*bench.phase(), Phase::Idle(Last::Failed(Unanswered::NoRelease)));
    assert_eq!((bench.rt.state.updates.strip, bench.rt.state.updates.dialog), (None, None));
    assert!(bench.rt.take_announcements().is_empty(), "a launch check fails quietly");
    assert_eq!(help(&bench), "Check for updates. GitHub didn’t have the update information.");

    bench.click("updates/button");
    bench.say(Say::Check(Err(Trouble::NoRelease)));
    assert_eq!(help(&bench), "GitHub didn’t have the update information. Click to retry.");
    assert!(bench.shows("Couldn’t check for updates."));
    bench.click("updates/strip/act");
    assert!(bench.shows("GitHub didn’t have the update information. Try again later."));
    assert!(bench.shows("Try again") && !offline(&bench));
    assert_eq!(bench.asked(), ["check", "check"], "and nothing was downloaded");

    let mut bench = Bench::new(App::scene(demo::data(), Route::Settings));
    bench.say(Say::Check(Err(Trouble::NoRelease)));
    assert!(bench.shows("Last check found no update information.") && !offline(&bench));
    bench.rt.update(|s, tx| s.press_update(From::Settings, tx));
    bench.say(Say::Check(Err(Trouble::NoRelease)));
    assert!(bench.shows("GitHub didn’t have the update information.") && !offline(&bench));
}

#[test]
fn settings_says_and_does_it_all_in_its_line() {
    let mut bench = Bench::new(App::scene(demo::data(), Route::Settings));
    bench.say(Say::Check(Ok(Some(offer()))));
    let button = |bench: &mut Bench| {
        bench.rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/version/button"));
        frames(&mut bench.rt, 5);
        bench.click("settings/version/button");
    };
    assert!(bench.shows("0.2.0 available · 60 MB"));
    button(&mut bench);
    bench.say(Say::Report(Event::Progress(25_200_000)));
    assert!(bench.shows("0.2.0 · 42% of 60 MB"));
    bench.say(Say::Download(Event::Failed(Trouble::Network)));
    assert!(bench.shows("Download interrupted. Try again."));
    button(&mut bench);
    bench.say(Say::Download(Event::Staged));
    assert!(bench.shows("0.2.0 is ready to install."));
    assert_eq!((bench.rt.state.updates.strip, bench.rt.state.updates.dialog), (None, None));
    button(&mut bench);
    assert!(bench.shows("Install update 0.2.0 and restart Money?"));
    press(&mut bench.rt, Key::Escape);
    frames(&mut bench.rt, 30);
    assert_eq!(*bench.phase(), Phase::Ready(offer()), "Later keeps the download");
}

#[test]
fn the_menu_answers_in_a_dialog_and_shows_a_transfer_under_way() {
    let mut bench = Bench::new(App::scene(demo::data(), Route::Overview));
    bench.menu();
    assert!(bench.shows("Checking for updates…"));
    assert_eq!(bench.asked(), ["check"], "the launch check answers it");
    bench.say(Say::Check(Ok(Some(offer()))));
    assert!(bench.shows("Money 0.2.0 is available"));
    assert!(bench.shows("The download is 60 MB."));
    assert!(bench.shows("Compare two balance dates side by side."));
    bench.click("updates/dialog/confirm");
    bench.click("updates/dialog/cancel");
    bench.menu();
    assert!(bench.shows("Downloading Money 0.2.0"));
    bench.say(Say::Download(Event::Staged));
    // Left open, it becomes the question.
    assert!(bench.shows("Install update 0.2.0 and restart Money?"));
    assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
}

#[test]
fn a_release_that_was_replaced_is_shown_and_not_fetched() {
    let mut bench = Bench::offered();
    let newer = Offer { version: Version::parse("0.3.0").unwrap(), ..offer() };
    bench.click("updates/button");
    bench.say(Say::Download(Event::Moved(Some(newer))));
    assert_eq!(help(&bench), "Update 0.3.0 ready to download (60 MB).");
    assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
}

#[test]
fn every_failure_of_a_download_says_what_to_do_next() {
    for (why, title, words, next) in [
        (Trouble::Network, "Download interrupted", "Try downloading Money 0.2.0 again.", "Retry download"),
        (Trouble::Signature, "Money couldn’t verify the update", "The signature for Money 0.2.0 was invalid. Nothing was installed.", "Check again"),
        (Trouble::WrongPlace, "Move Money to Applications", "move it to the Applications folder", "Quit Money"),
        (Trouble::NotWritable, "Money couldn’t install the update", "You don’t have permission to replace Money in Applications.", "Retry download"),
    ] {
        let mut bench = Bench::offered();
        bench.click("updates/button");
        bench.say(Say::Download(Event::Failed(why)));
        assert!(bench.shows(&format!("{title}.")), "{title}");
        bench.click("updates/strip/act");
        assert!(bench.shows(words), "{words}");
        assert!(bench.shows(next), "{next}");
        assert!(!bench.shows("Restart and install"));
        press(&mut bench.rt, Key::Escape);
        frames(&mut bench.rt, 30);
        assert_eq!(bench.rt.state.updates.dialog, None);
    }
}

#[test]
fn the_card_opens_by_pointer_and_by_keyboard_and_escape_closes_only_it() {
    let mut bench = Bench::offered();
    let open = |bench: &Bench| bench.shows("Compare two balance dates side by side.");
    let (x, y) = bench.rt.find("updates/button").unwrap();
    bench.rt.pointer_move(x, y);
    frames(&mut bench.rt, 20);
    assert!(open(&bench));
    // Across the gap and into the card it stays; away from both it goes.
    let (cx, cy) = bench.rt.find("updates/notes").unwrap();
    bench.rt.pointer_move(cx, cy);
    std::thread::sleep(CROSSING + Duration::from_millis(20));
    frames(&mut bench.rt, 30);
    assert!(open(&bench));
    bench.rt.pointer_move(900.0, 100.0);
    frames(&mut bench.rt, 2);
    std::thread::sleep(CROSSING + Duration::from_millis(20));
    frames(&mut bench.rt, 30);
    assert!(!open(&bench));

    bench.rt.update(|_, tx| tx.focus("nav/settings", true));
    press(&mut bench.rt, Key::Tab);
    frames(&mut bench.rt, 30);
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/button"));
    assert!(open(&bench));
    press(&mut bench.rt, Key::Tab);
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/notes"));
    bench.rt.key(KeyEvent { key: Key::Tab, mods: Mods::SHIFT });
    frames(&mut bench.rt, 30);
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/button"));
    assert!(open(&bench));
    // Tab past the link, the last thing in the card, closes it.
    for next in ["updates/notes", "updates/release", "updates/button"] {
        assert!(open(&bench));
        press(&mut bench.rt, Key::Tab);
        assert_eq!(focused_key(&bench.rt).as_deref(), Some(next));
    }
    frames(&mut bench.rt, 30);
    assert!(!open(&bench));
    bench.rt.update(|_, tx| tx.focus("nav/settings", true));
    press(&mut bench.rt, Key::Tab);
    frames(&mut bench.rt, 30);
    assert!(open(&bench));
    press(&mut bench.rt, Key::Escape);
    frames(&mut bench.rt, 30);
    assert!(!open(&bench));
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/button"));
    // Leaving and coming back opens it again.
    bench.rt.key(KeyEvent { key: Key::Tab, mods: Mods::SHIFT });
    frames(&mut bench.rt, 5);
    press(&mut bench.rt, Key::Tab);
    frames(&mut bench.rt, 30);
    assert!(open(&bench));
    assert_eq!(bench.asked(), ["check"], "none of it asked for anything");
}

#[test]
fn the_card_goes_when_a_form_opens() {
    let mut bench = Bench::offered();
    let (x, y) = bench.rt.find("updates/button").unwrap();
    bench.rt.pointer_move(x, y);
    frames(&mut bench.rt, 20);
    assert!(bench.rt.find("updates/card").is_some());
    bench.rt.update(crate::menu::add_bill);
    frames(&mut bench.rt, 1);
    assert!(!bench.rt.elements().iter().any(|e| e.key.as_deref() == Some("updates/card") && !e.exiting));
}

#[test]
fn a_dialog_leaves_the_card_shut_and_ready_for_the_next_focus() {
    let card = |bench: &Bench| bench.rt.find("updates/card").is_some();
    // From the button: the focus comes back to it, and that alone opens nothing.
    let mut bench = Bench::offered().ready();
    bench.rt.pointer_move(900.0, 100.0);
    bench.rt.update(|_, tx| tx.focus("updates/button", true));
    frames(&mut bench.rt, 20);
    press(&mut bench.rt, Key::Enter);
    frames(&mut bench.rt, 30);
    press(&mut bench.rt, Key::Escape);
    frames(&mut bench.rt, 40);
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/button"));
    assert!(!card(&bench));
    // From the strip, whose button goes with it: the next Tab to the button opens the card.
    let mut bench = Bench::offered().ready();
    bench.click("updates/strip/act");
    press(&mut bench.rt, Key::Escape);
    frames(&mut bench.rt, 40);
    bench.rt.update(|_, tx| tx.focus("nav/settings", true));
    press(&mut bench.rt, Key::Tab);
    frames(&mut bench.rt, 30);
    assert!(card(&bench));
}

#[test]
fn a_download_from_settings_is_told_where_its_line_isnt() {
    let mut bench = Bench::new(App::scene(demo::data(), Route::Settings));
    bench.say(Say::Check(Ok(Some(offer()))));
    bench.rt.update(|s, tx| s.press_update(From::Settings, tx));
    bench.rt.update(|s, _| s.backups.page = true);
    bench.say(Say::Download(Event::Staged));
    assert!(bench.shows("Money 0.2.0 downloaded."));
}

#[test]
fn tab_goes_round_inside_the_dialog() {
    let mut bench = Bench::offered().ready();
    bench.click("updates/button");
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/dialog/confirm"));
    press(&mut bench.rt, Key::Tab);
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/notes"));
    bench.rt.key(KeyEvent { key: Key::Tab, mods: Mods::SHIFT });
    frames(&mut bench.rt, 2);
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("updates/dialog/confirm"));
}

#[test]
fn the_notes_link_to_the_releases_own_page() {
    let mut bench = Bench::offered();
    bench.menu();
    bench.say(Say::Check(Ok(Some(offer()))));
    bench.click("updates/release");
    assert_eq!(bench.rt.take_url_requests(), ["https://github.com/hbswift/money/releases/tag/v0.2.0"]);
}

#[test]
fn an_idle_window_draws_nothing_and_a_hidden_sidebar_has_no_button() {
    let mut bench = Bench::new(App::scene(demo::data(), Route::Overview));
    bench.say(Say::Check(Ok(None)));
    frames(&mut bench.rt, 60);
    bench.rt.update(|s, tx| assert!(!s.poll_updates(tx)));
    bench.rt.update(|s, _| s.sidebar.toggle());
    frames(&mut bench.rt, 60);
    assert!(node(&bench.rt.accessibility_json(), "updates/button").is_none());
    bench.menu();
    bench.say(Say::Check(Ok(Some(offer()))));
    assert!(bench.shows("Money 0.2.0 is available"));
}
