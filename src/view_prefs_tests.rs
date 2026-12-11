use super::{SavedWindow, ViewPrefs};
use crate::app::{App, Route};
use crate::model::demo;

#[test]
fn a_view_survives_a_round_trip_through_json() {
    let mut app = App::scene(demo::data(), Route::Settings);
    app.sidebar.set_open(false);
    app.placement = Some(rune::WindowPlacement { position: (40, 60), content_size: (2400, 1600), scale: 2.0, ..Default::default() });
    #[cfg(feature = "projections")] // feature-gate: remove when screens merge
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
    #[cfg(feature = "projections")] // feature-gate: remove when screens merge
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
    let json = r#"{"route":"reports","sidebar_width":1e9,"horizon":400,"scenario":999999,
                   "window":{"content_size":[0,0],"scale":-1},"future":true}"#;
    let prefs: ViewPrefs = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
    let mut app = App::scene(demo::data(), Route::Settings);
    prefs.apply(&mut app);
    assert_eq!(app.route, Route::Settings);
    #[cfg(feature = "projections")] // feature-gate: remove when screens merge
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
