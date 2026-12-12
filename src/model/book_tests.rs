use super::*;
use crate::model::demo;

fn taken(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn names_are_trimmed_and_checked() {
    let books = taken(&["Home", "Nora"]);
    assert_eq!(check_name("  Lena ", &books, None), Ok("Lena".into()));
    assert_eq!(check_name("   ", &books, None), Err(NameError::Empty));
    assert_eq!(check_name(&"x".repeat(41), &books, None), Err(NameError::TooLong));
    assert!(check_name(&"x".repeat(40), &books, None).is_ok());
    assert!(matches!(check_name("a/b", &books, None), Err(NameError::BadCharacter(c)) if c == "a slash"));
    assert!(matches!(check_name("a:b", &books, None), Err(NameError::BadCharacter(c)) if c == "a colon"));
    assert!(matches!(check_name("a\\b", &books, None), Err(NameError::BadCharacter(_))));
    assert!(matches!(check_name("a\tb", &books, None), Err(NameError::BadCharacter(_))));
    assert!(matches!(check_name(".hidden", &books, None), Err(NameError::BadCharacter(_))));
    assert!(check_name("Nora's savings", &books, None).is_ok(), "apostrophes and spaces are fine");
    assert!(check_name("Émile & Zoë", &books, None).is_ok());
}

#[test]
fn taken_names_compare_without_case() {
    let books = taken(&["Home", "Nora"]);
    assert_eq!(check_name("home", &books, None), Err(NameError::Taken("Home".into())));
    assert_eq!(check_name("NORA", &books, None), Err(NameError::Taken("Nora".into())));
    // Renaming a book to itself, or only changing its case, is allowed.
    assert_eq!(check_name("nora", &books, Some("Nora")), Ok("nora".into()));
    assert_eq!(check_name("Home", &books, Some("Nora")), Err(NameError::Taken("Home".into())));
    let messages = [NameError::Empty, NameError::TooLong, NameError::Taken("Home".into())].map(|e| e.to_string());
    assert!(messages.iter().all(|m| m.ends_with('.')), "{messages:?}");
}

#[test]
fn free_names_count_up() {
    assert_eq!(free_name("Home", &taken(&[])), "Home");
    assert_eq!(free_name("Home", &taken(&["Home"])), "Home 2");
    assert_eq!(free_name("Home", &taken(&["home", "Home 2"])), "Home 3");
    assert_eq!(free_name("  ", &taken(&[])), "Book");
    // A name already at the length limit still gets a number that fits (this used to search
    // for ever: every candidate was too long).
    let long = "x".repeat(MAX_NAME);
    let next = free_name(&long, &taken(&[&long]));
    assert_eq!(next, format!("{} 2", "x".repeat(MAX_NAME - 2)));
    assert!(check_name(&next, &taken(&[&long]), None).is_ok());
}

#[test]
fn an_imported_book_is_named_for_its_file() {
    // The file's own name, as it is, when that can be a book's name.
    for same in ["Home", "Parents-backup", "budget_2025", "Nora copy", "money", "Ünïcode 💰", "Home 2"] {
        assert_eq!(name_from_file(same), same);
    }
    assert_eq!(name_from_file("  Home  "), "Home");
    // One that can't be is brought as near as it can.
    assert_eq!(name_from_file("a:b/c\\d"), "a b c d");
    assert_eq!(name_from_file(".hidden"), "hidden");
    assert_eq!(name_from_file("..  .x"), "x");
    assert_eq!(name_from_file("tab\there"), "tabhere");
    let long = name_from_file(&"y".repeat(60));
    assert_eq!(long.chars().count(), MAX_NAME);
    assert!(check_name(&long, &[], None).is_ok());
    for nothing in ["", "   ", ".", "/", ":::"] {
        assert_eq!(name_from_file(nothing), "Imported book", "{nothing:?}");
    }
}

#[test]
fn a_taken_name_is_numbered_on() {
    assert_eq!(numbered_name("Home", &taken(&[])), "Home");
    assert_eq!(numbered_name("Home", &taken(&["home"])), "Home 2");
    assert_eq!(numbered_name("Home", &taken(&["Home", "Home 2"])), "Home 3");
    // A name that already ends in a number counts on from it.
    assert_eq!(numbered_name("Home 2", &taken(&["Home", "home 2"])), "Home 3");
    assert_eq!(numbered_name("Home 2", &taken(&["Home 2", "Home 3"])), "Home 4");
    assert_eq!(numbered_name("Home 2", &taken(&["Home"])), "Home 2", "free as it is");
    // A year isn't a count.
    assert_eq!(numbered_name("Budget 2025", &taken(&["Budget 2025"])), "Budget 2025 2");
    let long = "z".repeat(MAX_NAME);
    let next = numbered_name(&long, &taken(&[&long]));
    assert!(next.ends_with(" 2") && next.chars().count() == MAX_NAME);
}

#[test]
fn colours_read_leniently_and_suggest_unused_ones() {
    let d: Data = serde_json::from_str(r#"{"version":1,"settings":{"currency_symbol":"€","color":"violet"}}"#)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.settings.color, BookColor::Violet);
    let d: Data = serde_json::from_str(r#"{"version":1,"settings":{"color":"chartreuse"}}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.settings.color, BookColor::Blue, "an unknown colour is the default, not an error");
    let d: Data = serde_json::from_str(r#"{"version":1,"settings":{"color":7}}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.settings.color, BookColor::Blue);
    let d: Data = serde_json::from_str(r#"{"version":1,"settings":{"currency_symbol":"£"}}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((d.settings.color, d.symbol()), (BookColor::Blue, "£"), "files from before books");
    let json = serde_json::to_string(&Data::new_file()).unwrap_or_default();
    assert!(json.contains(r#""color":"blue""#), "{json}");

    assert_eq!(BookColor::suggest(&[]), BookColor::Blue);
    assert_eq!(BookColor::suggest(&[BookColor::Blue, BookColor::Violet]), BookColor::Amber);
    assert_eq!(BookColor::suggest(&BookColor::ALL), BookColor::Blue);
}

#[test]
fn icons_read_leniently_default_to_the_book_and_come_back() {
    assert_eq!((BookIcon::default(), Data::new_file().settings.icon), (BookIcon::Book, BookIcon::Book), "a new book has the book");
    assert_eq!((BookIcon::ALL.len(), BookIcon::ALL[0]), (BookColor::ALL.len(), BookIcon::Book), "six, as many as the colours");
    // A file from before icons, an icon a later version added, and something that isn't a name
    // all load, with the book.
    for settings in [r#"{"color":"violet"}"#, r#"{"color":"violet","icon":"rocket"}"#, r#"{"color":"violet","icon":7}"#, r#"{"color":"violet","icon":null}"#] {
        let d: Data = serde_json::from_str(&format!(r#"{{"version":1,"settings":{settings}}}"#)).unwrap_or_else(|e| panic!("{settings}: {e}"));
        assert_eq!((d.settings.icon, d.settings.color), (BookIcon::Book, BookColor::Violet), "{settings}");
    }
    // Every icon is saved under its id and read back, with any colour.
    for (icon, color) in BookIcon::ALL.into_iter().zip(BookColor::ALL.into_iter().rev()) {
        let mut d = Data::new_file();
        (d.settings.icon, d.settings.color) = (icon, color);
        let json = serde_json::to_string(&d).unwrap_or_default();
        assert!(json.contains(&format!(r#""icon":"{}""#, icon.id())), "{json}");
        let back: Data = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((back.settings.icon, back.settings.color), (icon, color));
        assert_eq!(BookIcon::from_id(icon.id()), icon);
        assert_eq!(BookSummary::of(&d).icon, icon, "the listing carries it, as it carries the colour");
    }
    assert_eq!(BookIcon::from_id("rocket"), BookIcon::Book);
    let names = BookIcon::ALL.map(BookIcon::name);
    assert_eq!(names, ["Book", "House", "Briefcase", "Piggy bank", "Sprout", "Star"]);
    assert_eq!(BookIcon::PiggyBank.id(), "piggy-bank");
}

#[test]
fn summaries_count_what_a_book_holds() {
    let s = BookSummary::of(&demo::data());
    assert!(s.accounts > 0 && s.snapshots > 0 && s.bills > 0 && s.scenarios == 3);
    assert_eq!(s.net_worth, demo::data().current_totals().net_worth);
    assert!(!s.is_empty());
    assert!(BookSummary::of(&Data::new_file()).is_empty());
    let one = BookSummary { accounts: 1, snapshots: 2, bills: 1, scenarios: 0, ..Default::default() };
    assert_eq!(one.counts(), "1 account, 2 snapshots, 1 bill, 0 scenarios");
}
