use super::{SavedWindow, ViewPrefs};
use crate::app::{App, Route};
use crate::model::demo;

#[test]
fn a_view_survives_a_round_trip_through_json() {
    let mut app = App::scene(demo::data(), Route::Settings);
    app.sidebar.set_open(false);
    app.placement = Some(rune::WindowPlacement { position: (40, 60), content_size: (2400, 1600), scale: 2.0, ..Default::default() });
    {
        app.route = Route::Projections;
        app.set_projection_horizon(25);
        let second = app.data.scenarios[1].id;
        app.select_scenario(second);
    }
    let saved = ViewPrefs::capture(&app);
    let json = serde_json::to_string(&saved).unwrap_or_default();
    let back: ViewPrefs = serde_json::from_str(&json).unwrap_or_default();
    assert_eq!(back, saved);

    let mut fresh = App::scene(demo::data(), Route::Settings);
    back.apply(&mut fresh);
    assert_eq!(fresh.route, app.route);
    assert!(!fresh.sidebar.is_open());
    {
        assert_eq!(fresh.projections.horizon, 25);
        assert_eq!(fresh.projections.selected, app.projections.selected);
    }
    let w = back.window.and_then(|w| w.placement()).unwrap_or_else(|| panic!("a placement"));
    assert_eq!((w.position, w.content_size, w.scale), ((40, 60), (2400, 1600), 2.0));
}

#[test]
fn nonsense_is_ignored() {
    // Unknown fields, a screen that doesn't exist, a horizon out of range, a deleted scenario,
    // a window with no size: each falls back to the default without failing.
    let dir = crate::testutil::TempDir::new("prefs-nonsense");
    let path = dir.0.join("prefs.json");
    std::fs::write(&path, r#"{"view":{"route":"reports","sidebar_width":1e9,"horizon":400,"scenario":999999,
                   "window":{"content_size":[0,0],"scale":-1},"future":true}}"#).unwrap();
    let prefs: ViewPrefs = rune::prefs::Prefs::at(&path).get(super::KEY).unwrap();
    let mut app = App::scene(demo::data(), Route::Settings);
    prefs.apply(&mut app);
    assert_eq!(app.route, Route::Settings);
    {
        assert_eq!(app.projections.horizon, crate::model::projection::MAX_HORIZON_YEARS);
        assert_eq!(app.projections.selected, None);
    }
    assert!(SavedWindow { content_size: (0, 0), scale: 1.0, ..Default::default() }.placement().is_none());
    // A file that isn't JSON at all is no view, not an error.
    assert_eq!(serde_json::from_str::<ViewPrefs>("{").unwrap_or_default(), ViewPrefs::default());
}

#[test]
fn scenes_and_tests_never_remember_the_view() {
    assert!(!App::scene(demo::data(), Route::Settings).remember_view);
}

#[test]
fn the_open_book_and_an_unseen_note_are_remembered() {
    let mut app = crate::books::scenes::family_on("Nora", Route::Overview);
    app.books.note = Some("Nora".into());
    let saved = ViewPrefs::capture(&app);
    assert_eq!((saved.book.as_deref(), saved.note.as_deref()), (Some("Nora"), Some("Nora")));
    app.dismiss_book_note();
    assert_eq!(ViewPrefs::capture(&app).note, None, "dismissed for good");
    // A note about a book that's no longer there is dropped.
    let prefs = ViewPrefs { note: Some("Gone".into()), ..ViewPrefs::default() };
    let mut fresh = crate::books::scenes::family(Route::Overview);
    prefs.apply(&mut fresh);
    assert_eq!(fresh.books.note, None);
    let prefs = ViewPrefs { note: Some("Home".into()), ..ViewPrefs::default() };
    prefs.apply(&mut fresh);
    assert_eq!(fresh.books.note.as_deref(), Some("Home"));
}

#[test]
fn a_write_overtaken_by_a_later_one_writes_nothing() {
    // Two settings changed quickly are two threads; whichever runs last, the newer picture
    // of the settings is what ends up written.
    let turns = super::Turns::new();
    let (first, second) = (turns.take(), turns.take());
    let mut written = Vec::new();
    assert!(!turns.write_if_latest(first, || written.push("older")), "overtaken before it ran");
    assert!(turns.write_if_latest(second, || written.push("newer")));
    assert!(!turns.write_if_latest(first, || written.push("older")), "and after");
    assert_eq!(written, ["newer"]);
    // The write at quit takes the latest number, so one still waiting is passed over.
    let waiting = turns.take();
    let quit = turns.take();
    assert!(turns.write_if_latest(quit, || written.push("quit")) && !turns.write_if_latest(waiting, || written.push("late")));
    assert_eq!(written, ["newer", "quit"]);
}

/// Gemini round 2, 5 and Opus round 2, 4: the next launch's word about a book saved without a
/// backup is added to what the start already said, never in its place.
#[test]
fn the_unkept_notice_adds_to_the_startup_notices() {
    let mut app = App::scene(demo::data(), Route::Overview);
    app.notice = Some(crate::books::migrate::NOT_ALONE.to_owned());
    let prefs = ViewPrefs { unkept: vec!["Home".into()], ..ViewPrefs::default() };
    prefs.apply(&mut app);
    let notice = app.notice.clone().unwrap_or_default();
    assert!(notice.starts_with(crate::books::migrate::NOT_ALONE), "{notice}");
    assert!(notice.contains("it saved Home without a backup"), "{notice}");
    // Alone, it is the notice.
    let mut app = App::scene(demo::data(), Route::Overview);
    prefs.apply(&mut app);
    assert!(app.notice.is_some_and(|n| n.starts_with("When Money last quit")));
}

/// `prefs.json` as Money wrote it on Rune 8aed060e62bc, whose store took serde values itself.
const OLDER: &str = r#"{"view":{"appearance":"dark","blocked_windows":[],"book":"Nora","horizon":25,"lock_after":"12h","note":null,
    "pending_readable":{"Nora “Q”":"c2FsdA=="},"route":"projections","scenario":18446744073709551615,
    "sidebar_open":false,"sidebar_width":248.5,"text_size":null,"todays_money":[],"touch_id_asked":["c2FsdA=="],
    "touch_id_asked_plain":[],"unkept":[],
    "window":{"content_size":[2400,1600],"full_screen":false,"maximized":false,"position":[-40,60],"scale":2.0},
    "window_guard":{"expired_through":0,"generation":0}}}"#;

#[test]
fn a_prefs_file_from_an_older_money_is_read_and_written_in_the_same_shape() {
    let dir = crate::testutil::TempDir::new("prefs");
    let path = dir.0.join("prefs.json");
    std::fs::write(&path, OLDER).unwrap();
    let mut store = rune::prefs::Prefs::at(&path);
    let prefs: ViewPrefs = store.get(super::KEY).unwrap();
    assert_eq!((prefs.route.as_deref(), prefs.sidebar_width, prefs.scenario), (Some("projections"), Some(248.5), Some(u64::MAX)));
    assert_eq!(prefs.window, Some(SavedWindow { position: (-40, 60), content_size: (2400, 1600), scale: 2.0, ..Default::default() }));
    assert_eq!(prefs.pending_readable.get("Nora \u{201c}Q\u{201d}").map(String::as_str), Some("c2FsdA=="));
    store.set(super::KEY, &prefs).unwrap();
    let json = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).unwrap();
    assert_eq!(json(&std::fs::read(&path).unwrap()), json(OLDER.as_bytes()));
}
