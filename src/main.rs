#![forbid(unsafe_code)]

mod app;
mod books;
mod menu;
mod model;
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
mod ui;
mod view_prefs;

mod expenses;
mod networth;
mod overview;
mod pay;
mod prices;
mod projections;
mod retirement;

use rune::AppSpec;

use app::{App, Scene};
use model::Data;

/// Every headless scene: each screen's `SCENES`, then the shell's. `--list-scenes` prints them.
fn scenes() -> Vec<Scene> {
    let mut all: Vec<Scene> = Vec::new();
    all.extend_from_slice(overview::SCENES);
    all.extend_from_slice(networth::SCENES);
    all.extend_from_slice(expenses::SCENES);
    all.extend_from_slice(projections::SCENES);
    all.extend_from_slice(pay::SCENES);
    all.extend_from_slice(retirement::SCENES);
    all.extend_from_slice(settings::SCENES);
    all.extend_from_slice(books::scenes::SCENES);
    all.extend_from_slice(ui::gallery::SCENES);
    all
}

/// The app's spec. In a headless run (`--snap`, `--tree`, `--list-scenes`, tests) the initial
/// state is an empty document that is never saved; scenes replace it.
pub fn spec() -> AppSpec<App> {
    AppSpec {
        min_size: Some(shell::MIN_WINDOW_SIZE),
        scenes: scenes().leak(),
        setup: Some(|s, waker| s.set_waker(waker)),
        poll: Some(|s, _, _| s.poll()),
        on_key: Some(shell::on_key),
        ..AppSpec::new("Money", shell::WINDOW_SIZE, || App::scene(Data::new_file(), shell::first_route()), shell::view)
    }
}

/// The app with its window chrome, menus and quit hook: what `main` runs and tests drive
/// headlessly. Quitting (⌘Q, the Dock, logging out) and closing the window both run `on_quit`,
/// which writes any unsaved change before the process ends.
pub fn rune_app() -> rune::App<App> {
    let app = rune::App::new(spec())
        .chrome(shell::CHROME)
        .standard_menus()
        .on_quit(|s, _| s.flush())
        .on_placement(|s, placement, _| {
            s.placement = Some(placement);
            false
        });
    menu::items().into_iter().fold(app, rune::App::menu_item)
}

fn main() {
    #[cfg(target_os = "macos")]
    rune::prewarm_gpu();
    let mut app = rune_app();
    if !rune::is_headless() {
        // The view as it was left: window, screen, sidebar, the open book, projection settings.
        let mut view = view_prefs::ViewPrefs::load();
        // Move the old money.json into Books and open a book before the event loop starts, so
        // the first frame shows it and no file I/O happens during frames.
        let root = store::data_dir();
        // The Keychain: a book unlocked within the set time opens without asking.
        let vault = books::vault::Vault::system(view.lock_after());
        let keys = books::vault::Keys::default();
        let startup = match &root {
            Some(r) => {
                let security = view.book.as_deref().and_then(|last| books::vault::prime(&vault, &keys, &books::folder::book_path(r, last)));
                let mut startup = books::migrate::startup_with(r, view.book.as_deref(), &keys);
                // Only the book that was primed has this lock (another may have opened instead).
                startup.security = security.filter(|_| startup.open.as_ref().map(|(n, _)| n.as_str()) == view.book.as_deref());
                startup
            }
            None => books::migrate::Startup { books: Vec::new(), open: None, locked: None, security: None, notices: Vec::new(), migrated: None },
        };
        if let Some(name) = &startup.migrated {
            // Remember the one-time note now, so it survives even if the app doesn't quit cleanly.
            view.note = Some(name.clone());
            view.save();
        }
        if let Some(placement) = view.window.and_then(|w| w.placement()) {
            app = app.window_placement(placement);
        }
        app = app.init(move || {
            let mut a = App::start_with(startup, root, books::trash::Trash::System, model::Date::today(), (keys, vault));
            view.apply(&mut a);
            a.remember_view = true;
            // The one way out to the network, and only the real app has it.
            a.price_source = Some(std::sync::Arc::new(prices::source::Online));
            a.arm_lock_timer();
            a
        });
    }
    app.run();
}
