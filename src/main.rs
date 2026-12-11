#![forbid(unsafe_code)]
// feature-gate: with some screens compiled out, code only they use is unused. Remove when the
// screens merge (see "Per-feature builds" in AGENTS.md).
#![cfg_attr(
    not(all(feature = "overview", feature = "networth", feature = "expenses", feature = "projections")),
    allow(dead_code, unused_imports)
)]

mod app;
mod menu;
mod model;
mod settings;
mod shell;
mod store;
#[cfg(test)]
mod testutil;
#[cfg(all(test, feature = "networth", feature = "expenses", feature = "projections"))] // feature-gate: remove when screens merge
mod first_run_tests;
#[cfg(all(test, feature = "networth", feature = "expenses", feature = "projections"))] // feature-gate: remove when screens merge
mod perf_tests;
#[cfg(all(test, feature = "networth", feature = "expenses", feature = "projections"))] // feature-gate: remove when screens merge
mod robustness_tests;
#[cfg(all(test, feature = "networth", feature = "expenses", feature = "projections"))] // feature-gate: remove when screens merge
mod keyboard_tests;
mod ui;
mod view_prefs;

#[cfg(feature = "expenses")] // feature-gate: remove when screens merge
mod expenses;
#[cfg(feature = "networth")] // feature-gate: remove when screens merge
mod networth;
#[cfg(feature = "overview")] // feature-gate: remove when screens merge
mod overview;
#[cfg(feature = "projections")] // feature-gate: remove when screens merge
mod projections;

use rune::AppSpec;

use app::{App, Scene};
use model::Data;

/// Every headless scene: each screen's `SCENES`, then the shell's. `--list-scenes` prints them.
fn scenes() -> Vec<Scene> {
    let mut all: Vec<Scene> = Vec::new();
    #[cfg(feature = "overview")] // feature-gate: remove when screens merge
    all.extend_from_slice(overview::SCENES);
    #[cfg(feature = "networth")] // feature-gate: remove when screens merge
    all.extend_from_slice(networth::SCENES);
    #[cfg(feature = "expenses")] // feature-gate: remove when screens merge
    all.extend_from_slice(expenses::SCENES);
    #[cfg(feature = "projections")] // feature-gate: remove when screens merge
    all.extend_from_slice(projections::SCENES);
    all.extend_from_slice(settings::SCENES);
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
        // Read the document before the event loop starts, so the first frame shows it and no
        // file I/O happens during frames.
        let dir = store::data_dir();
        let loaded = match &dir {
            Some(d) => store::load(d),
            None => store::Loaded { data: Data::new_file(), notice: None, writable: false },
        };
        // The view as it was left: window, screen, sidebar, projection settings.
        let view = view_prefs::ViewPrefs::load();
        if let Some(placement) = view.window.and_then(|w| w.placement()) {
            app = app.window_placement(placement);
        }
        app = app.init(move || {
            let mut a = App::from_loaded(loaded, dir);
            view.apply(&mut a);
            a.remember_view = true;
            a
        });
    }
    app.run();
}
