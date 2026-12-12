use super::*;
use crate::testutil::{frames, node, press, runtime, shows_text, type_text};
use rune::Key;

#[test]
fn the_currency_is_chosen_from_the_list_and_sets_code_and_symbol_together() {
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    assert_eq!((rt.state.data.currency_code().as_str(), rt.state.symbol()), ("USD", "$"));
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
    assert_eq!((app.data.currency_code().as_str(), app.symbol()), ("USD", "$"));
    assert!(!app.is_dirty());
    // Two currencies with one symbol are still two: the code changes.
    app.set_currency("CAD");
    assert_eq!((app.data.currency_code().as_str(), app.symbol()), ("CAD", "$"));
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
    fn list_scroll(n: &serde_json::Value) -> Option<f64> {
        if n.get("key").and_then(|k| k.as_str()) == Some("scroll") {
            return n.get("scroll").and_then(|s| s.get(1)).and_then(|y| y.as_f64());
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
