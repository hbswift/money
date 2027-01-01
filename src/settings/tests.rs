use super::*;
use crate::testutil::{frames, node, press, runtime, shows_text, type_text};
use rune::Key;

#[test]
fn the_currency_is_chosen_from_the_list_and_sets_code_and_symbol_together() {
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    assert_eq!((rt.state.data.currency_code().as_str(), rt.state.currency_symbol()), ("USD", "$"));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "USD $") && shows_text(&tree, "Amounts look like $1,234.56"));
    assert!(node(&tree, "settings/symbol").is_none(), "there is no symbol to type any more");
    // Open: thirty rows, each `CODE symbol`, by code.
    rt.click("settings/currency-pick-trigger");
    frames(&mut rt, 30);
    assert!(rt.state.settings.currency_menu.is_open());
    let tree = rt.accessibility_json();
    for x in &CURRENCIES {
        assert!(shows_text(&tree, &x.label()), "{}", x.label());
    }
    // A row chosen with the mouse (the list opened on USD, near its end): one edit, both
    // fields.
    rt.click("settings/currency-pick-option-TWD");
    frames(&mut rt, 30);
    assert!(!rt.state.settings.currency_menu.is_open());
    let s = &rt.state.data.settings;
    assert_eq!((s.currency_code.as_str(), s.currency_symbol.as_str()), ("TWD", "NT$"));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "TWD NT$") && shows_text(&tree, "Amounts look like NT$1,234.56 and −NT$1,234.56"));
    // And from the keyboard (a row further down than the open list shows at once): the
    // list's type-ahead finds a code. (The pointer is moved off where the list opens: a row
    // that scrolls under a resting pointer takes the highlight, in any kit list.)
    rt.pointer_move(8.0, 700.0);
    for (typed, code, symbol) in [("EU", "EUR", "€"), ("PL", "PLN", "zł")] {
        rt.update(|_, tx| tx.focus("settings/currency-pick-trigger", true));
        press(&mut rt, Key::Text(" ".into()));
        frames(&mut rt, 30);
        assert!(rt.state.settings.currency_menu.is_open());
        type_text(&mut rt, typed);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 90);
        let s = &rt.state.data.settings;
        assert_eq!((s.currency_code.as_str(), s.currency_symbol.as_str()), (code, symbol));
        assert!(shows_text(&rt.accessibility_json(), &format!("Amounts look like {symbol}1,234.56")));
    }
}

#[test]
fn only_a_currency_of_the_list_can_be_set_and_the_same_one_is_no_edit() {
    let mut app = App::scene(demo::data(), Route::Settings);
    app.set_currency("USD");
    assert!(!app.is_dirty(), "already US dollars");
    app.set_currency("RUB");
    app.set_currency("");
    assert_eq!((app.data.currency_code().as_str(), app.currency_symbol()), ("USD", "$"));
    assert!(!app.is_dirty());
    // Two currencies with one symbol are still two: the code changes.
    app.set_currency("CAD");
    assert_eq!((app.data.currency_code().as_str(), app.currency_symbol()), ("CAD", "$"));
    assert!(app.is_dirty());
}

#[test]
fn a_book_that_names_no_currency_shows_none_chosen() {
    let mut data = demo::data();
    data.settings.currency_code.clear();
    let mut rt = runtime(App::scene(data, Route::Settings));
    rt.frame(0.0);
    // The closed list has no value (it draws "Choose a currency"), and the page still works.
    let tree = rt.accessibility_json();
    let trigger = node(&tree, "settings/currency-pick-trigger").unwrap_or_else(|| panic!("the currency list"));
    assert!(trigger.get("value").is_none(), "{trigger}");
    assert!(!shows_text(&tree, "USD $") && shows_text(&tree, "Amounts look like $1,234.56"));
    rt.update(|s, _| s.set_currency("USD"));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "USD $"));
}

#[test]
fn the_list_opens_on_the_books_currency() {
    // Thirty rows, about seven on show, and US dollars is the twenty-ninth: opening the list
    // brings the chosen row into view rather than showing AUD to COP.
    fn list_scroll(n: &rune::rune_json::Value) -> Option<f64> {
        if n.get("key").and_then(|k| k.as_str()) == Some("scroll") {
            return n.get("scroll").and_then(|s| s.index(1)).and_then(|y| y.as_f64());
        }
        n.get("children")?.as_array()?.iter().find_map(list_scroll)
    }
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    rt.click("settings/currency-pick-trigger");
    frames(&mut rt, 30);
    assert_eq!(crate::testutil::focused_key(&rt).as_deref(), Some("settings/currency-pick-option-USD"));
    let scrolled = list_scroll(&rt.accessibility_json()).unwrap_or_else(|| panic!("the list scrolls"));
    assert!(scrolled > 400.0, "scrolled to its end, where USD is: {scrolled}");
}

// ---- This Mac: appearance, text size, the log ----

/// Whether the window is drawn dark: its ground colour (the root's fill), light or dark.
fn is_dark(rt: &rune::Runtime<App>) -> bool {
    let [r, g, b, _] = rt.clear_color();
    r + g + b < 1.5
}

#[test]
fn the_appearance_follows_the_system_until_it_is_chosen() {
    use crate::ui::theme::Appearance;
    // Auto (the default): as the system, light or dark.
    for system_dark in [false, true] {
        let mut rt = crate::testutil::runtime_with(App::scene(demo::data(), Route::Settings), system_dark);
        rt.frame(0.0);
        assert_eq!(rt.state.appearance, Appearance::Auto);
        assert_eq!(is_dark(&rt), system_dark);
        // Dark, then Light, chosen in Settings: at once, whatever the system says.
        rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/appearance"));
        frames(&mut rt, 2);
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "Appearance") && shows_text(&tree, "Auto") && shows_text(&tree, "Light") && shows_text(&tree, "Dark"));
        rt.update(|s, tx| s.set_appearance(Appearance::Dark, tx));
        frames(&mut rt, 2);
        assert!(is_dark(&rt), "dark over a {} system", if system_dark { "dark" } else { "light" });
        rt.update(|s, tx| s.set_appearance(Appearance::Light, tx));
        frames(&mut rt, 2);
        assert!(!is_dark(&rt));
        // It is this Mac's choice: remembered with the view, and put back at the next launch.
        let prefs = crate::view_prefs::ViewPrefs::capture(&rt.state);
        assert_eq!(prefs.appearance.as_deref(), Some("light"));
        let mut next = App::scene(demo::data(), Route::Overview);
        prefs.apply(&mut next);
        assert_eq!(next.appearance, Appearance::Light);
        // And every screen follows, the first-launch and lock screens too.
        rt.update(|s, tx| {
            s.set_appearance(Appearance::Dark, tx);
            s.book = None;
        });
        frames(&mut rt, 2);
        assert!(is_dark(&rt) && shows_text(&rt.accessibility_json(), "Welcome to Money"));
        rt.update(|s, _| s.show_locked("Nora".into(), Default::default(), Default::default(), false));
        frames(&mut rt, 2);
        assert!(is_dark(&rt) && shows_text(&rt.accessibility_json(), "This book is encrypted"));
    }
    assert_eq!(Appearance::from_id("sepia"), None);
    assert!(Appearance::ALL.iter().all(|a| Appearance::from_id(a.id()) == Some(*a)));
}

#[test]
fn the_segments_choose_the_appearance_from_the_keyboard() {
    use crate::ui::theme::Appearance;
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/appearance"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let control = node(&tree, "settings/appearance").unwrap_or_else(|| panic!("the appearance control"));
    assert_eq!(control.get("name").and_then(|n| n.as_str()), Some("Appearance"));
    // The keyboard: focus the control, arrow right to Light, again to Dark.
    rt.update(|_, tx| tx.focus("settings/appearance", true));
    press(&mut rt, Key::Right);
    frames(&mut rt, 20);
    assert_eq!(rt.state.appearance, Appearance::Light);
    press(&mut rt, Key::Right);
    frames(&mut rt, 20);
    assert_eq!(rt.state.appearance, Appearance::Dark);
    assert!(is_dark(&rt));
}

#[test]
fn the_text_size_is_five_steps_of_zoom_applied_at_once_and_remembered() {
    use crate::ui::theme::TextSize;
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    assert_eq!((rt.state.text_size, rt.zoom()), (TextSize::Default, 1.0));
    rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/text-size"));
    frames(&mut rt, 2);
    // A slider of five stops, named and valued for a screen reader.
    let tree = rt.accessibility_json();
    let slider = node(&tree, "settings/text-size").unwrap_or_else(|| panic!("the slider"));
    assert_eq!(slider.get("role").and_then(|r| r.as_str()), Some("slider"), "{slider}");
    assert_eq!(slider.get("name").and_then(|n| n.as_str()), Some("Text size"));
    assert!(slider.to_string().contains("Default"), "{slider}");
    // The keyboard: each arrow is one step, and the whole view is zoomed at once.
    rt.update(|_, tx| tx.focus("settings/text-size", true));
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);
    assert_eq!((rt.state.text_size, rt.zoom()), (TextSize::Large, 1.125));
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);
    assert_eq!((rt.state.text_size, rt.zoom()), (TextSize::Largest, 1.25));
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);
    assert_eq!(rt.state.text_size, TextSize::Largest, "the last stop");
    assert!(shows_text(&rt.accessibility_json(), "Largest"));
    for _ in 0..4 {
        press(&mut rt, Key::Left);
        frames(&mut rt, 3);
    }
    assert_eq!((rt.state.text_size, rt.zoom()), (TextSize::Smallest, 0.85));
    // Remembered with the view, put back at the next launch; nonsense is the default.
    let prefs = crate::view_prefs::ViewPrefs::capture(&rt.state);
    assert_eq!(prefs.text_size.as_deref(), Some("smallest"));
    let mut next = App::scene(demo::data(), Route::Overview);
    prefs.apply(&mut next);
    assert_eq!(next.text_size, TextSize::Smallest);
    let odd = crate::view_prefs::ViewPrefs { text_size: Some("huge".into()), appearance: Some("".into()), ..Default::default() };
    assert_eq!((odd.text_size(), odd.appearance()), (TextSize::Default, Default::default()));
    // Every screen is zoomed, first launch and the lock screen too.
    rt.update(|s, _| s.book = None);
    frames(&mut rt, 2);
    assert_eq!(rt.zoom(), 0.85);
    // The smallest window grows with the size (never shrinks below the designed one), so a
    // screen never has fewer of its own points than it was laid out for.
    let base = crate::shell::MIN_WINDOW_SIZE;
    assert_eq!(TextSize::Default.min_window(base), base);
    assert_eq!(TextSize::Smallest.min_window(base), base);
    assert_eq!(TextSize::Largest.min_window(base), (1075.0, 700.0));
    for size in TextSize::ALL {
        let (w, h) = size.min_window(base);
        assert!(w / size.zoom() >= base.0 - 0.5 && h / size.zoom() >= base.1 - 0.5, "{size:?}");
        assert_eq!(TextSize::from_id(size.id()), Some(size));
        assert_eq!(TextSize::at_step(size.step() as f32), size);
    }
    assert_eq!((TextSize::at_step(f32::NAN), TextSize::at_step(9.0), TextSize::at_step(-3.0)), (TextSize::Default, TextSize::Largest, TextSize::Smallest));
    // The traffic lights stay centred in the toolbar's band at every size.
    assert_eq!(crate::shell::chrome(TextSize::Default), crate::shell::CHROME);
    assert_eq!(crate::shell::chrome(TextSize::Largest).traffic_lights, Some((21.0, 33.0)));
    // Scenes can be rendered at any size (a snapshot aid).
    let env = |v: &'static str| move |k: &str| (k == crate::app::TEXT_SIZE_ENV).then(|| std::ffi::OsString::from(v));
    assert_eq!(crate::app::scene_text_size(env("largest")), TextSize::Largest);
    assert_eq!(crate::app::scene_text_size(env("nonsense")), TextSize::Default);
    assert_eq!(crate::app::scene_text_size(|_| None), TextSize::Default);
}

#[test]
fn the_log_file_is_named_in_settings_and_copy_log_copies_its_newest_lines() {
    let dir = crate::testutil::TempDir::new("settings-log");
    let log = crate::log::Log::file(&dir.0);
    let mut app = App::scene(demo::data(), Route::Settings);
    app.log = log.clone();
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/log"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Log file") && shows_text(&tree, "Money.log"), "the path is shown");
    assert!(node(&tree, "settings/log/reveal").is_some() && node(&tree, "settings/log/copy").is_some());
    // Things the app does are written down…
    rt.update(|s, tx| {
        s.set_prices_on(true);
        s.set_appearance(crate::ui::theme::Appearance::Dark, tx);
        s.set_text_size(crate::ui::theme::TextSize::Large, tx);
    });
    frames(&mut rt, 2);
    // …and "Copy log" puts the newest lines on the clipboard, and says how many.
    rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/log/copy"));
    frames(&mut rt, 2);
    rt.click("settings/log/copy");
    frames(&mut rt, 2);
    let copied = rt.take_copy_request().as_deref().unwrap_or_default().to_owned();
    assert_eq!(copied.lines().count(), 3, "{copied}");
    for said in ["[prices] Refresh prices switched on for \u{201c}Home\u{201d}", "[app] appearance set to dark", "[app] text size set to large"] {
        assert!(copied.contains(said), "{said}: {copied}");
    }
    assert!(shows_text(&rt.accessibility_json(), "Copied the newest 3 lines."));
    // The same lines are in the file.
    log.flush(std::time::Duration::from_secs(5));
    assert_eq!(std::fs::read_to_string(dir.0.join(crate::log::FILE)).unwrap_or_default(), copied);
    // A scene keeps no log and says so, unless it is given a path to show.
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "No log is being kept in this session."));
    assert!(rt.state.log.path().is_none() && rt.state.log.recent().is_empty());
}

#[test]
fn settings_keeps_its_explanations_behind_an_i() {
    let mut rt = runtime(crate::books::scenes::family(Route::Settings));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    // What used to stand on the page is each "i" button's description now.
    for (key, part) in [
        ("settings/password-info", "A forgotten password cannot be recovered"),
        ("settings/prices-info", "Nothing else is sent"),
        ("settings/folder-info", "this folder is the whole list"),
        ("settings/lock-info", "last activity in each book"),
        ("settings/lock-info", "when this Mac locks or sleeps"),
    ] {
        let info = node(&tree, key).unwrap_or_else(|| panic!("{key}"));
        let said = info.get("description").and_then(|d| d.as_str()).unwrap_or_default();
        assert!(said.contains(part), "{key}: {said}");
        assert_eq!(info.get("role").and_then(|r| r.as_str()), Some("button"), "{key}");
        assert!(node(&tree, &format!("{key}/note-content")).is_none(), "{key} is closed");
    }
    // One opens at a time; pressing it again closes it.
    rt.click("settings/password-info");
    frames(&mut rt, 30);
    assert_eq!(rt.state.settings.info, Some("settings/password-info"));
    assert!(node(&rt.accessibility_json(), "settings/password-info/note-content").is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.settings.info, None);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn copy_log_with_nothing_logged_leaves_the_clipboard_alone() {
    let mut app = App::scene(demo::data(), Route::Settings);
    app.log = crate::log::Log::memory();
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, tx| s.copy_log(tx));
    frames(&mut rt, 2);
    assert_eq!(rt.state.settings.log_copied, Some(0));
    assert!(rt.take_copy_request().is_none(), "what was on the clipboard stays");
}

#[test]
fn the_hidden_sidebars_toggle_clears_the_window_controls_at_every_text_size() {
    use crate::ui::theme::TextSize;
    for size in TextSize::ALL {
        let mut s = App::scene(demo::data(), Route::NetWorth);
        s.sidebar.set_open(false);
        s.text_size = size;
        let min = size.min_window(crate::shell::MIN_WINDOW_SIZE);
        let mut rt = crate::rune_app_for(size, Default::default())
            .init(move || s).headless_runtime(min, rune::Env::new(false, 2.0));
        rt.frame(0.0);
        let toggle = rt.elements().into_iter()
            .find(|e| e.key.as_deref() == Some("sidebar-toggle-button"))
            .unwrap_or_else(|| panic!("missing sidebar toggle at {size:?}"));
        // Elements are in layout points. AppKit keeps the traffic lights
        // and their four-point clearance in unzoomed window coordinates.
        let left = toggle.visible[0] * rt.zoom();
        assert!(left >= crate::shell::chrome(size).titlebar_inset() + 4.0, "toggle at {left} for {size:?}");
    }
}

#[test]
fn tab_to_settings_help_follows_keyboard_navigation() {
    for enabled in [false, true] {
        let mut rt = runtime(crate::books::scenes::family(Route::Settings));
        rt.set_full_keyboard_access(enabled);
        frames(&mut rt, 2);
        let reached = (0..70).any(|_| {
            press(&mut rt, Key::Tab);
            crate::testutil::focused_key(&rt).as_deref() == Some("settings/password-info")
        });
        assert_eq!(reached, enabled);
        if enabled {
            press(&mut rt, Key::Text(" ".into()));
            frames(&mut rt, 18);
            assert_eq!(rt.state.settings.info, Some("settings/password-info"));
            press(&mut rt, Key::Escape);
            frames(&mut rt, 18);
            assert!(rt.state.settings.info.is_none());
        }
    }
}

#[test]
fn book_colours_and_icons_share_six_columns_here_and_on_first_launch() {
    use crate::model::{BookColor, BookIcon};
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE, (2316.0, 1417.0)] {
        for prefix in ["first", "settings"] {
            let mut app = crate::books::scenes::family(Route::Settings);
            if prefix == "first" {
                app.book = None;
            }
            let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 2.0));
            rt.frame(0.0);
            for (color, icon) in BookColor::ALL.into_iter().zip(BookIcon::ALL) {
                let (color_x, _) = rt.find(&format!("{prefix}/color/{}", color.id())).unwrap();
                let (icon_x, _) = rt.find(&format!("{prefix}/icon/{}", icon.id())).unwrap();
                assert!((color_x - icon_x).abs() < 0.5, "{prefix} at {size:?}: {color:?} at {color_x}, {icon:?} at {icon_x}");
            }
        }
    }
}

#[test]
fn settings_and_backups_inset_their_row_dividers_evenly() {
    for backups in [false, true] {
        let mut app = crate::books::scenes::family(Route::Settings);
        app.backups.page = backups;
        let mut rt = runtime(app);
        rt.frame(0.0);
        let all = rt.elements();
        let bounds = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect;
        let groups: &[(&str, &str)] = if backups {
            &[("backups/where", "backups/here")]
        } else {
            &[("settings/book", "settings/name"), ("settings/books", "settings/books/Nora"), ("settings/mac", "settings/version")]
        };
        for &(group, line) in groups {
            let [x, _, w, _] = bounds(group);
            let [left, _, width, _] = bounds(line);
            assert!((left - x - theme::GROUP_PAD).abs() < 0.5, "{line} leading edge");
            assert!((x + w - left - width - theme::GROUP_PAD).abs() < 0.5, "{line} trailing edge");
        }
    }
}

#[test]
fn all_three_file_actions_fit_the_narrow_card_at_each_zoom() {
    use crate::ui::theme::TextSize;
    for size in TextSize::ALL {
        let mut s = crate::books::scenes::family(Route::Settings);
        s.text_size = size;
        let window = size.min_window(crate::shell::MIN_WINDOW_SIZE);
        let mut rt = crate::rune_app_for(size, Default::default())
            .init(move || s).headless_runtime(window, rune::Env::new(false, 1.0));
        frames(&mut rt, 2);
        let bounds = |key: &str| rt.elements().into_iter()
            .find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).visible;
        let [x, y, w, h] = bounds("settings/file");
        for key in ["settings/reveal", "settings/export", "settings/export-csv"] {
            let [left, top, width, height] = bounds(key);
            assert!(width > 60.0 && height > 15.0, "{key} hidden at {size:?}");
            assert!(left >= x && top >= y && left + width <= x + w + 1.0 && top + height <= y + h + 1.0,
                "{key} outside file row at {size:?}");
        }
    }
}

/// All books: a name has the room its row leaves, from the first width with every column on,
/// and one too long for it ends in an ellipsis with the whole name as its help.
#[test]
fn a_books_name_is_cut_only_when_its_row_is_full() {
    let (_, setup) = crate::scenes().into_iter().find(|(name, _)| *name == "settings-books").unwrap_or_else(|| panic!("scene"));
    for (width, open) in [(1107.0, true), (1110.0, true), (1180.0, true), (1800.0, true), (1800.0, false), (2090.0, true), (860.0, true)] {
        let mut app = App::scene(demo::data(), Route::Settings);
        setup(&mut app);
        app.sidebar.set_open(open);
        // The longest "Last changed": today, at a two-digit hour.
        let morning = app.today.naive().and_hms_opt(10, 44, 0).and_then(|t| t.and_local_timezone(chrono::Local).single()).unwrap_or_else(|| panic!("the morning"));
        app.books.list[0].modified = Some(morning.into());
        let mut rt = crate::rune_app().init(move || app).headless_runtime((width, 1800.0), rune::Env::new(false, 1.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        let all = rt.elements();
        let card = all.iter().find(|e| e.key.as_deref() == Some("settings/books")).map(|e| e.rect).unwrap_or_else(|| panic!("card"));
        let of = |words: &str| all.iter().find(|e| e.text.as_deref() == Some(words) && e.rect[1] > card[1] && e.rect[0] >= card[0] && e.rect[1] < card[1] + card[3]);
        for name in ["Demo household", "Nora and Theo", "Old accounts", "Protected", "Unavailable"] {
            assert!(of(name).is_some_and(|e| !e.text_cut), "{name} at {width}");
        }
        let changed = of("Last changed");
        assert_eq!(changed.is_some(), width != 1107.0 && width != 860.0, "every column at {width}");
        if let Some(heading) = changed {
            let value = of("Today, 10:44 AM").unwrap_or_else(|| panic!("the time at {width}"));
            assert!(!value.text_cut && (heading.rect[0] - value.rect[0]).abs() < 0.5, "Last changed at {width}");
            assert!(of("File").is_some_and(|e| (e.rect[0] - all.iter().find(|f| f.text.as_deref() == Some("Old accounts.json")).map_or(0.0, |f| f.rect[0])).abs() < 0.5), "File at {width}");
        }
        // The buttons keep inside the room the header leaves them.
        for name in ["Demo household", "Nora and Theo", "Old accounts"] {
            let row = all.iter().find(|e| e.key.as_deref() == Some(&format!("settings/books/{name}"))).map(|e| e.rect).unwrap_or_else(|| panic!("{name}"));
            let first = ["open", "rename"].iter().find_map(|b| all.iter().find(|e| e.key.as_deref() == Some(&format!("settings/books/{name}/{b}")))).map(|e| e.rect[0]).unwrap_or_else(|| panic!("{name}"));
            assert!(first >= row[0] + row[2] - 184.0 - 0.5, "{name}: {first} in {row:?} at {width}");
        }
        let long = all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("A second home") && !t.ends_with(".json"))).unwrap_or_else(|| panic!("the long name"));
        if width == 1110.0 {
            assert!(long.text_cut, "a very long one is still cut");
        }
    }
}

/// With no other book to open no row has an Open button, and the names have its room too.
#[test]
fn a_book_on_its_own_has_the_room_of_the_open_button() {
    let mut app = crate::books::scenes::family(Route::Settings);
    app.books.list.truncate(1);
    app.books.list[0].name = "Demo household and a little more".into();
    app.book = Some(app.books.list[0].name.clone());
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1110.0, 1800.0), rune::Env::new(false, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    let all = rt.elements();
    let of = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(&format!("settings/books{key}"))).map(|e| e.rect).unwrap_or_else(|| panic!("{key}"));
    let card = of("");
    let in_card = |words: &str| all.iter().find(|e| e.text.as_deref() == Some(words) && e.rect[0] >= card[0] && e.rect[1] > card[1]).unwrap_or_else(|| panic!("{words}"));
    assert!(!in_card("Demo household and a little more").text_cut);
    let (heading, rename) = (in_card("Last changed").rect, of("/Demo household and a little more/rename"));
    assert!(heading[0] + heading[2] + 12.0 <= rename[0] + 0.5, "{rename:?} clear of {heading:?}");
}
