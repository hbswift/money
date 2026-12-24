//! Headless: an amount typed with a symbol of its own is drawn with that one only, in every
//! field that has the book's in grey before it, and its digits stay where they were.

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::App;
use crate::model::{Money, currency::Currency};
use crate::testutil::{focused_key, frames, press, type_text};

/// A field of each kind: its scene and the start of its key.
const FIELDS: &[(&str, &str)] = &[
    ("networth-add", "networth/add/balance"),
    ("networth-update", "networth/update/amount-"),
    ("expenses-add", "expenses/bill/amount"),
    ("cashflow-income-reuse", "cashflow/receipt/amount"),
    ("cashflow-ahead", "cashflow/ahead/spending"),
    ("pay", "pay/what-if"),
    ("projections-invest", "projections/invest/start"),
    ("projections", "projections/monthly-"),
    ("retirement", "retirement/in/spend"),
];

/// The field focused and empty, in a book of `code`'s currency.
fn field(scene: &str, key: &str, code: &str) -> Runtime<App> {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("{scene}"));
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Overview);
    setup(&mut app);
    app.data.set_currency(Currency::by_code(code).unwrap_or_else(|| panic!("{code}")));
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 1600.0), rune::Env::new(false, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    let key = rt.elements().into_iter().filter_map(|e| e.key).find(|k| k.starts_with(key)).unwrap_or_else(|| panic!("{key}"));
    rt.update(move |_, tx| tx.focus(key, true));
    frames(&mut rt, 2);
    rt.key(KeyEvent { key: Key::Command('a'), mods: Mods::CMD });
    press(&mut rt, Key::Backspace);
    rt
}

/// Whether the grey symbol shows.
fn grey(rt: &Runtime<App>, symbol: &str) -> bool {
    let all = rt.elements();
    let row = all.iter().find(|e| e.role == "textbox" && e.focused).unwrap_or_else(|| panic!("the focus stays")).parent;
    let leading = all.iter().position(|e| e.parent == row && e.key.as_deref() == Some("leading")).unwrap_or_else(|| panic!("a place for the symbol"));
    all.iter().any(|e| e.parent == Some(leading) && e.text.as_deref() == Some(symbol) && e.text_color.is_some_and(|c| c.a > 0.0))
}

/// Where the caret is drawn.
fn caret(rt: &Runtime<App>) -> f32 {
    rt.elements().into_iter().find_map(|e| e.caret).unwrap_or_else(|| panic!("a caret"))[0]
}

#[test]
fn a_typed_symbol_takes_the_grey_ones_place_in_every_amount_field() {
    std::thread::scope(|scope| {
        for (scene, key) in FIELDS {
            for (code, symbol) in [("USD", "$"), ("CHF", "CHF")] {
                scope.spawn(move || types_a_symbol(scene, key, code, symbol));
            }
        }
    });
}

fn types_a_symbol(scene: &str, key: &str, code: &str, symbol: &str) {
    let what = format!("{key} in {code}");
    let mut rt = field(scene, key, code);
    let focus = focused_key(&rt);
    assert!(grey(&rt, symbol), "{what}: empty");
    type_text(&mut rt, "1234.5");
    assert!(grey(&rt, symbol), "{what}: no symbol typed");
    let end = caret(&rt);
    // Typed before the digits it stands where the grey one did, and they stay put (but for
    // the big centred amounts, where the grey one is a little smaller).
    press(&mut rt, Key::Home);
    type_text(&mut rt, symbol);
    assert!(!grey(&rt, symbol), "{what}: {symbol}1234.5");
    press(&mut rt, Key::End);
    let near = if matches!(scene, "expenses-add" | "cashflow-income-reuse") { 12.0 } else { 1.5 };
    assert!((caret(&rt) - end).abs() < near, "{what}: the digits end at {} after {end}", caret(&rt));
    // Taken away it is back, and undo follows.
    press(&mut rt, Key::Home);
    (0..symbol.len()).for_each(|_| press(&mut rt, Key::Delete));
    assert!(grey(&rt, symbol), "{what}: taken away");
    rt.key(KeyEvent { key: Key::Command('z'), mods: Mods::CMD });
    frames(&mut rt, 1);
    assert!(!grey(&rt, symbol), "{what}: undone");
    // After the digits.
    rt.key(KeyEvent { key: Key::Command('a'), mods: Mods::CMD });
    type_text(&mut rt, &format!("1234.5{symbol}"));
    assert!(!grey(&rt, symbol), "{what}: 1234.5{symbol}");
    let all = rt.elements();
    let input = all.iter().find(|e| e.role == "textbox" && e.focused).unwrap_or_else(|| panic!("the focus stays"));
    assert!(input.text_size.is_some_and(|size| size[0] <= input.rect[2] + 0.5), "{what}: whole in its field, {:?} in {:?}", input.text_size, input.rect);
    assert_eq!(focused_key(&rt), focus, "{what}: focus");
}

#[test]
fn the_text_and_the_amount_are_what_was_typed() {
    let mut rt = field("networth-add", "networth/add/balance", "USD");
    type_text(&mut rt, "$1,234.5");
    let draft = |rt: &Runtime<App>| rt.state.networth.add.as_ref().map(|f| f.balance.clone()).unwrap_or_else(|| panic!("open"));
    assert_eq!(draft(&rt).edit.text, "$1,234.5");
    assert_eq!(draft(&rt).edit.focus, 8, "the caret at the end");
    assert_eq!(draft(&rt).parse("$", true), Ok(Money::from_cents(123_450)));
}

#[test]
fn a_symbol_counts_as_typed_where_parsing_takes_it() {
    use super::{has_symbol, leading_symbol};
    for typed in ["$5", "-$5", "($5", "5 $", "CHF 5", "5CHF"] {
        assert!(has_symbol(typed, "CHF"), "{typed}");
    }
    for typed in ["", "5", "-5", "CH", "(5)"] {
        assert!(!has_symbol(typed, "CHF"), "{typed}");
    }
    assert!(!has_symbol("5", " "), "a blank symbol is never typed");
    assert_eq!(["$5", "\u{2212}CHF5", "5$", "5"].map(|t| leading_symbol("CHF", t)), ["", "", "CHF", "CHF"]);
}
