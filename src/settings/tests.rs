use super::*;
use crate::testutil::{frames, runtime, shows_text, type_text};

#[test]
fn symbol_validation() {
    assert_eq!(symbol_error("€"), None);
    assert_eq!(symbol_error(" kr "), None);
    assert_eq!(symbol_error("CHF"), None);
    assert!(symbol_error("").is_some());
    assert!(symbol_error("EURO$").is_some());
    assert!(symbol_error("1").is_some());
    assert!(symbol_error("$.").is_some());
}

#[test]
fn typing_a_symbol_applies_it_everywhere() {
    let mut app = App::scene(demo::data(), Route::Settings);
    app.settings.symbol = TextDraft::default();
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("settings/symbol");
    frames(&mut rt, 1);
    type_text(&mut rt, "€");
    assert_eq!(rt.state.data.symbol(), "€");
    assert!(shows_text(&rt.accessibility_json(), "Amounts look like €1,234.56"));

    // Invalid input shows why and keeps the last good symbol.
    type_text(&mut rt, "1");
    assert_eq!(rt.state.data.symbol(), "€");
    assert!(rt.state.settings.symbol.error.is_some());
}
