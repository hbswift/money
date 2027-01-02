// `unsafe` is denied everywhere but two small macOS-only modules, whose bindings mark every call
// unsafe: `books::touch_id`, which calls LocalAuthentication, and `receipts::heic`, which has
// ImageIO decode a photo. Nowhere else relaxes it.
#![deny(unsafe_code)]

mod exit;
mod activity;
mod back;
mod goto;
mod app;
mod backups;
mod books;
mod instant;
mod log;
mod menu;
mod model;
mod privacy;
mod settings;
mod shell;
mod store;
#[cfg(test)]
mod testutil;
#[cfg(test)]
mod first_run_tests;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod robustness_tests;
#[cfg(test)]
mod keyboard_tests;
#[cfg(test)]
mod wide_columns_tests;
#[cfg(test)]
mod bar_hover_tests;
#[cfg(test)]
mod bar_readout_tests;
mod ui;
mod view_prefs;

mod cashflow;
mod csv;
mod expenses;
mod import;
mod networth;
mod overview;
mod pay;
mod prices;
mod projections;
mod receipts;
mod retirement;
mod updates;

use rune::AppSpec;

use app::{App, Scene};
use model::Data;

/// Every headless scene: each screen's `SCENES`, then the shell's. `--list-scenes` prints them.
fn scenes() -> Vec<Scene> {
    let mut all: Vec<Scene> = Vec::new();
    all.extend_from_slice(overview::SCENES);
    all.extend_from_slice(overview::scenes_review::SCENES);
    all.extend_from_slice(networth::SCENES);
    all.extend_from_slice(networth::scenes_overview::SCENES);
    all.extend_from_slice(networth::scenes_freshness::SCENES);
    all.extend_from_slice(networth::scenes_change::SCENES);
    all.extend_from_slice(expenses::scenes::SCENES);
    all.extend_from_slice(expenses::scenes_change::SCENES);
    all.extend_from_slice(expenses::scenes_trends::SCENES);
    all.extend_from_slice(expenses::scenes_flow::SCENES);
    all.extend_from_slice(expenses::scenes_more::SCENES);
    all.extend_from_slice(expenses::scenes_split::SCENES);
    all.extend_from_slice(expenses::scenes_subscriptions::SCENES);
    all.extend_from_slice(receipts::scenes::SCENES);
    all.extend_from_slice(cashflow::SCENES);
    all.extend_from_slice(cashflow::scenes_schedules::SCENES);
    all.extend_from_slice(cashflow::scenes_calendar::SCENES);
    all.extend_from_slice(networth::scenes_saved::SCENES);
    all.extend_from_slice(networth::scenes_holdings::SCENES);
    all.extend_from_slice(networth::scenes_credit::SCENES);
    all.extend_from_slice(networth::scenes_milestones::SCENES);
    all.extend_from_slice(csv::SCENES);
    all.extend_from_slice(import::scenes::SCENES);
    all.extend_from_slice(projections::SCENES);
    all.extend_from_slice(projections::scenes_inflation::SCENES);
    all.extend_from_slice(projections::scenes_goals::SCENES);
    all.extend_from_slice(projections::scenes_life::SCENES);
    all.extend_from_slice(projections::scenes_saved::SCENES);
    all.extend_from_slice(pay::SCENES);
    all.extend_from_slice(retirement::SCENES);
    all.extend_from_slice(settings::SCENES);
    all.extend_from_slice(backups::SCENES);
    all.extend_from_slice(books::scenes::SCENES);
    all.extend_from_slice(goto::SCENES);
    all.extend_from_slice(updates::scenes::SCENES);
    all.extend_from_slice(privacy::SCENES);
    all.extend_from_slice(ui::gallery::SCENES);
    all
}

/// The app's spec. In a headless run (`--snap`, `--tree`, `--list-scenes`, tests) the initial
/// state is an empty document that is never saved; scenes replace it.
pub fn spec() -> AppSpec<App> {
    AppSpec {
        // Optical sizes and intermediate weights for display figures and table labels.
        fonts: &[include_bytes!("../assets/InterVariable.ttf")],
        min_size: Some(shell::MIN_WINDOW_SIZE),
        scenes: scenes().leak(),
        setup: Some(|s, waker| {
            s.set_waker(waker);
            // Once per launch, now that its answer can wake the window. Scenes have no source.
            if s.update_source.is_some() {
                s.updates_at_launch();
            }
        }),
        // A switch of screen, page or view lands in the frame it was made in (`instant`). A
        // switch seen before `App::poll` runs was left by a handler that didn't land it itself
        // (counted: tests keep the count at 0); one after it came from a store reply.
        poll: Some(|s, _, tx| {
            if s.page_switched() {
                s.unlanded += 1;
                tx.instant();
            }
            let changed = s.poll() | s.poll_recovery(tx) | s.poll_updates(tx) | s.poll_trends(tx) | s.poll_receipt_focus(tx) | s.poll_review(tx);
            s.schedule_lock_wake(tx);
            if s.page_switched() {
                tx.instant();
            }
            changed
        }),
        on_key: Some(shell::on_key),
        ..AppSpec::new("Money", shell::WINDOW_SIZE, || App::scene(Data::new_file(), shell::first_route()), shell::view)
    }
}

/// The app with its window chrome, menus and quit hook, at the default text size and the
/// system's appearance: what tests drive headlessly. Quitting (⌘Q, the Dock, logging out) and
/// closing the window both request consent before the final quit hook runs.
pub fn rune_app() -> rune::App<App> {
    rune_app_with(Default::default(), Default::default(), false)
}

/// [`rune_app`] for this Mac's text size and appearance.
pub fn rune_app_for(size: ui::theme::TextSize, appearance: ui::theme::Appearance) -> rune::App<App> {
    rune_app_with(size, appearance, false)
}

/// [`rune_app`] for this Mac's text size, appearance and privacy mode (what `main` runs): the
/// smallest window and the traffic lights' place follow the size, the window's own chrome the
/// appearance, and the View menu item starts in the right state.
pub fn rune_app_with(size: ui::theme::TextSize, appearance: ui::theme::Appearance, hide_amounts: bool) -> rune::App<App> {
    let spec = AppSpec { min_size: Some(size.min_window(shell::MIN_WINDOW_SIZE)), ..spec() };
    let app = rune::App::new(spec)
        .chrome(shell::chrome(size))
        .color_scheme(appearance.scheme())
        .standard_menus()
        .on_window_event(activity::window_event)
        .on_key_capture(|s, _, tx| activity::key_event(s, tx.key_fallback()))
        .on_power(|s, event, tx| {
            s.power_changed(event);
            if s.cover_book() {
                tx.cancel_pointer();
            }
        })
        .on_close_request(|s, _| if s.may_quit() { rune::CloseResponse::Close } else { rune::CloseResponse::Defer })
        .on_quit_request(|s, _| if s.may_quit() { rune::QuitResponse::Quit } else { rune::QuitResponse::Defer })
        .on_quit(|s, _| s.finish_quit())
        .on_placement(|s, placement, _| {
            s.placement = Some(placement);
            false
        });
    menu::items_for(hide_amounts).into_iter().fold(app, rune::App::menu_item)
}

/// The real app's log: the file in the system's place for logs, with this session's first
/// lines. A panic is written to it before the process goes.
fn start_log(view: &view_prefs::ViewPrefs, root: Option<&std::path::Path>, owns_folder: bool) -> log::Log {
    // A redirected log lives under the data folder and needs its lock too.
    // The standard Mac log can still explain why a folder opened read-only.
    let log = log::dir().filter(|d| owns_folder || !root.is_some_and(|r| d.starts_with(r)))
        .map(|dir| log::Log::file(&dir)).unwrap_or_else(log::Log::memory);
    log.line(
        "app",
        format!(
            "Money {} started; {} {}; appearance {}, text size {}; data folder {}",
            menu::VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
            view.appearance().id(),
            view.text_size().id(),
            root.map(|r| r.display().to_string()).unwrap_or_else(|| "not found".into()),
        ),
    );
    // The system's version is asked of a command: not on this thread.
    let later = log.clone();
    std::thread::Builder::new().name("money-system".into()).spawn(move || later.line("app", format!("system: {}", log::system_words()))).ok();
    let on_panic = log.clone();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        on_panic.line("app", format!("panic: {info}"));
        on_panic.flush(std::time::Duration::from_secs(2));
        default(info);
    }));
    log
}

/// The data folder, held while the app runs (`books::single`).
static HELD: std::sync::OnceLock<books::single::DataLock> = std::sync::OnceLock::new();

fn main() {
    // Before anything else: this may be the helper that installs an update.
    #[cfg(target_os = "macos")]
    updates::mac::at_launch();
    #[cfg(target_os = "macos")]
    rune::prewarm_gpu();
    if rune::is_headless() {
        // Scenes, snapshots and scripted runs: no preferences, no data folder, no Keychain,
        // no log file.
        rune_app().run();
        return;
    }
    // The view as it was left: window, screen, sidebar, the open book, projection settings,
    // and this Mac's appearance and text size.
    let mut view = view_prefs::ViewPrefs::load();
    let mut app = rune_app_with(view.text_size(), view.appearance(), view.hide_amounts());
    // Migrate the old money.json and select the first book before the event loop.
    // For an encrypted book, the store thread checks the Keychain at startup.
    let root = store::data_dir();
    // One copy of the app at a time: a second one says so and quits before it reads or
    // writes anything (`books::single`). Held until the process ends.
    let mut owns_folder = false;
    let mut lock_error = None;
    if let Some(r) = &root {
        match books::single::acquire(r) {
            Ok(held) => {
                owns_folder = HELD.set(held).is_ok();
            }
            Err(books::single::Held::Elsewhere) => {
                let (title, words) = books::single::ALREADY_OPEN;
                rune::MessageDialog::new(title).detail(words).kind(rune::MessageKind::Info).button(rune::MessageButton::default_action("OK")).show();
                return;
            }
            // The lock couldn't be taken (an unwritable folder, or a lock file Money can't
            // open): the app goes on, but runs nothing that assumes it is alone and says so
            // above every screen (`migrate::NOT_ALONE`).
            Err(books::single::Held::Io(e)) => lock_error = Some(e),
        }
    }
    let log = start_log(&view, root.as_deref(), owns_folder);
    if let Some(e) = lock_error {
        log.line("app", format!("Money couldn’t lock its data folder ({e}). Opening read-only."));
    }
    // The Keychain: a book unlocked within the set time opens without asking.
    let vault = books::vault::Vault::system(view.lock_after(), view.window_guard, log.clone())
        .with_blocked_windows(&view.blocked_windows);
    let keys = books::vault::Keys::default();
    let startup = match &root {
        Some(r) => books::migrate::startup_owning(r, view.book.as_deref(), &keys, owns_folder),
        None => books::migrate::Startup { owns_folder: false, revisions: Default::default(), books: Vec::new(), open: None, locked: None, newer: None, notices: Vec::new(), migrated: None },
    };
    log.line(
        "app",
        format!(
            "{} book(s) in the folder; last open: {}; opened: {}{}",
            startup.books.len(),
            view.book.as_deref().unwrap_or("none"),
            match (&startup.open, &startup.locked, &startup.newer) {
                (Some((name, d)), _, _) if d.is_newer() => format!("\u{201c}{name}\u{201d}, from a newer Money (read-only, level {})", d.level),
                (Some((name, _)), _, _) => format!("\u{201c}{name}\u{201d}"),
                (None, Some((name, ..)), _) => format!("\u{201c}{name}\u{201d}, protected, checking for a remembered unlock"),
                (None, None, Some((name, ..))) => format!("\u{201c}{name}\u{201d}, from a newer Money this build can\u{2019}t read"),
                (None, None, None) => "none (the first-launch screen)".to_owned(),
            },
            if startup.notices.is_empty() { String::new() } else { format!("; said: {}", startup.notices.join(" ")) },
        ),
    );
    if let Some(name) = &startup.migrated {
        // Remember the one-time note now, so it survives even if the app doesn't quit cleanly.
        view.note = Some(name.clone());
        view.save();
        log.line("app", format!("the old money.json became the book \u{201c}{name}\u{201d}"));
    }
    if let Some(placement) = view.window.and_then(|w| w.placement()) {
        app = app.window_placement(placement);
    }
    let menu_handle = app.handle();
    app = app.init(move || {
        let mut a = App::start_with(startup, root, books::trash::Trash::System, model::Date::today(), (keys, vault));
        a.log = log;
        a.menu_handle = Some(menu_handle);
        view.apply(&mut a);
        a.remember_view = true;
        // The two ways out to the network, and only the real app has them.
        a.price_source = Some(std::sync::Arc::new(prices::source::Online));
        #[cfg(target_os = "macos")]
        {
            a.update_source = updates::mac::online(a.updates.installed, a.log.clone());
        }
        a.arm_lock_timer();
        a
    });
    app.run();
}
