use super::switcher::{Entry, Protection, entries, together};
use crate::app::Route;
use crate::model::{BookColor, Money};

/// A book in the currency `code`, written with `symbol`.
fn entry(name: &str, cents: Option<i64>, code: &str, symbol: &str) -> Entry {
    Entry { name: name.into(), color: BookColor::Blue, icon: Default::default(), net_worth: cents.map(Money::from_cents), symbol: symbol.into(), code: code.into(), open: false, protection: None }
}

#[test]
fn the_switcher_adds_up_books_in_one_currency() {
    assert!(together(&[entry("Home", Some(100), "USD", "$")]).is_none(), "one book: nothing to add up");
    let (words, total, symbol) = together(&[entry("Home", Some(100), "USD", "$"), entry("Nora", Some(250), "USD", "$")]).unwrap_or_else(|| panic!("a total"));
    assert_eq!((words.as_str(), total, symbol.as_str()), ("Both together", Money::from_cents(350), "$"));
    let three = [entry("a", Some(1), "USD", "$"), entry("b", Some(2), "USD", "$"), entry("c", Some(3), "USD", "$")];
    assert_eq!(together(&three).map(|t| t.0).as_deref(), Some("All three together"));
    assert!(together(&[entry("Home", Some(1), "USD", "$"), entry("Lars", Some(2), "SEK", "kr")]).is_none(), "different currencies aren't added");
    assert!(together(&[entry("Home", Some(1), "USD", "$"), entry("Bad", None, "", "")]).is_none(), "nor a book that can't be read");
}

#[test]
fn a_shared_symbol_is_not_a_shared_currency() {
    // US and Canadian dollars are both written $; the yen and the yuan both ¥; three crowns kr.
    for (a, b, symbol) in [("USD", "CAD", "$"), ("JPY", "CNY", "¥"), ("SEK", "NOK", "kr")] {
        let pair = [entry("Home", Some(100), a, symbol), entry("Away", Some(250), b, symbol)];
        assert!(together(&pair).is_none(), "{a} and {b} aren't added up");
        let same = [entry("Home", Some(100), a, symbol), entry("Away", Some(250), a, symbol)];
        assert_eq!(together(&same).map(|t| t.1), Some(Money::from_cents(350)), "{a} twice is");
    }
    // One book of three in another currency: no line at all, not a line for the other two.
    let three = [entry("a", Some(1), "USD", "$"), entry("b", Some(2), "USD", "$"), entry("c", Some(3), "AUD", "$")];
    assert!(together(&three).is_none());
    // A file that names no currency is in none, even beside another like it.
    assert!(together(&[entry("Old", Some(1), "", "$"), entry("Older", Some(2), "", "$")]).is_none());
    assert!(together(&[entry("Home", Some(1), "USD", "$"), entry("Old", Some(2), "", "$")]).is_none());
    // With a locked book the open ones are added up under the same rule.
    let locked = Entry { protection: Some(Protection::Locked), ..entry("Private", None, "", "") };
    let open_same = [entry("Home", Some(1), "USD", "$"), entry("Nora", Some(2), "USD", "$"), Entry { ..entry("Private", None, "", "") }];
    let (words, total, _) = together(&open_same).unwrap();
    assert!(words.contains("1 unavailable, not counted"));
    assert_eq!(total, Money::from_cents(3));
    let with_locked = [entry("Home", Some(1), "USD", "$"), entry("Nora", Some(2), "USD", "$"), locked];
    assert_eq!(together(&with_locked).map(|t| t.1), Some(Money::from_cents(3)));
    let mixed = [entry("Home", Some(1), "USD", "$"), entry("Nora", Some(2), "CAD", "$"), Entry { protection: Some(Protection::Protected), ..entry("Private", None, "", "") }];
    assert!(together(&mixed).is_none());
}

#[test]
fn the_open_book_shows_its_figures_from_memory() {
    let mut app = super::scenes::family(Route::Overview);
    app.set_currency("EUR");
    let list = entries(&app);
    let home = list.iter().find(|e| e.open).unwrap_or_else(|| panic!("open book listed"));
    assert_eq!((home.name.as_str(), home.symbol.as_str(), home.code.as_str()), ("Home", "€", "EUR"));
    assert!(together(&list).is_none(), "Home is in euros now, Nora and Theo in dollars");
    assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Home", "Nora", "Theo"]);
}

#[test]
fn an_unreadable_open_book_never_contributes_a_placeholder_balance() {
    let mut app = super::scenes::family(Route::Overview);
    app.show_newer("Home".into(), BookColor::Blue, Default::default());
    for listed in [true, false] {
        if !listed { app.books.list.retain(|b| b.name != "Home"); }
        let list = entries(&app);
        let home = list.iter().find(|e| e.open).unwrap();
        assert!(home.net_worth.is_none() && home.protection.is_none());
        let (line, sum, _) = together(&list).unwrap();
        assert!(line.contains("1 unavailable"));
        assert_eq!(sum, list.iter().filter(|e| !e.open).fold(Money::ZERO, |m, e| m + e.net_worth.unwrap()));
    }
}
