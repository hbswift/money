use super::switcher::{Entry, entries, together};
use crate::app::Route;
use crate::model::{BookColor, Money};

fn entry(name: &str, cents: Option<i64>, symbol: &str) -> Entry {
    Entry { name: name.into(), color: BookColor::Blue, net_worth: cents.map(Money::from_cents), symbol: symbol.into(), open: false, locked: false }
}

#[test]
fn the_switcher_adds_up_books_in_one_currency() {
    assert!(together(&[entry("Home", Some(100), "$")]).is_none(), "one book: nothing to add up");
    let (words, total, _) = together(&[entry("Home", Some(100), "$"), entry("Nora", Some(250), "$")]).unwrap_or_else(|| panic!("a total"));
    assert_eq!((words.as_str(), total), ("Both together", Money::from_cents(350)));
    let three = [entry("a", Some(1), "$"), entry("b", Some(2), "$"), entry("c", Some(3), "$")];
    assert_eq!(together(&three).map(|t| t.0).as_deref(), Some("All three together"));
    assert!(together(&[entry("Home", Some(1), "$"), entry("Lars", Some(2), "kr")]).is_none(), "different currencies aren't added");
    assert!(together(&[entry("Home", Some(1), "$"), entry("Bad", None, "")]).is_none(), "nor a book that can't be read");
}

#[test]
fn the_open_book_shows_its_figures_from_memory() {
    let mut app = super::scenes::family(Route::Overview);
    app.edit(|d| d.settings.currency_symbol = "€".into());
    let list = entries(&app);
    let home = list.iter().find(|e| e.open).unwrap_or_else(|| panic!("open book listed"));
    assert_eq!((home.name.as_str(), home.symbol.as_str()), ("Home", "€"));
    assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Home", "Nora", "Theo"]);
}
