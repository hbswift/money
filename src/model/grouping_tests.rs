use super::*;

/// Types `typed` one character at a time at the end of an empty field, regrouping after each,
/// as the fields do.
fn typed(typed: &str) -> String {
    let mut text = String::new();
    for c in typed.chars() {
        let before = text.clone();
        text.push(c);
        if let Some(r) = regroup(Some(&before), &text, text.len()) {
            assert_eq!(r.caret, r.text.len(), "the caret stays at the end of {typed:?}");
            text = r.text;
        }
    }
    text
}

/// One edit: `before` with `at..to` replaced by `with`, the caret after it.
fn edit(before: &str, at: usize, to: usize, with: &str) -> (String, usize) {
    let after = format!("{}{with}{}", &before[..at], &before[to..]);
    let caret = at + with.len();
    match regroup(Some(before), &after, caret) {
        Some(r) => (r.text, r.caret),
        None => (after, caret),
    }
}

#[test]
fn typing_groups_the_whole_part_as_it_goes() {
    assert_eq!(typed("1234567.5"), "1,234,567.5");
    assert_eq!(typed("1234"), "1,234");
    assert_eq!(typed("123"), "123");
    assert_eq!(typed("1000000"), "1,000,000");
    assert_eq!(typed("12345.678"), "12,345.678", "decimals are kept as typed, never grouped or rounded");
    assert_eq!(typed("0.00012345"), "0.00012345", "a quantity's eight decimals");
    assert_eq!(typed("1234."), "1,234.", "a trailing point stays");
    assert_eq!(typed("1234.50"), "1,234.50", "decimals are never padded or trimmed");
}

#[test]
fn what_surrounds_the_number_is_kept() {
    assert_eq!(typed("$1234"), "$1,234");
    assert_eq!(typed("-1234"), "-1,234");
    assert_eq!(typed("\u{2212}$1234.5"), "\u{2212}$1,234.5");
    assert_eq!(typed("$-1234"), "$-1,234");
    assert_eq!(typed("(1234)"), "(1,234)");
    assert_eq!(typed("1234kr"), "1,234kr");
    assert_eq!(typed("CHF1234"), "CHF1,234");
}

#[test]
fn a_comma_typed_by_the_person_is_never_taken_for_grouping() {
    assert_eq!(typed("0,05"), "0,05");
    assert_eq!(typed("0,005"), "0,005");
    assert_eq!(typed("12,34"), "12,34");
    assert_eq!(typed("1,5"), "1,5");
    assert_eq!(typed("1,234"), "1,234", "commas typed in their places stay");
    // Grouping goes on once the person's commas are where grouping puts them.
    assert_eq!(typed("1,2345"), "12,345");
    // A comma typed after grouping began is the person's: left as typed from there.
    assert_eq!(typed("1234,5"), "1,234,5");
    assert_eq!(typed("1234,56"), "1,234,56");
}

#[test]
fn the_parsers_read_grouped_text_as_they_always_did() {
    use crate::model::Money;
    use crate::model::holdings::Quantity;
    for t in ["1234567.5", "$1234.56", "-1234", "(1234)"] {
        let g = typed(t);
        assert_eq!(Money::parse(&g, "$"), Money::parse(t, "$"), "{t} reads the same grouped as {g}");
    }
    assert_eq!(Quantity::parse(&typed("1234567.12345678")), Quantity::parse("1234567.12345678"));
    // The refusals stand: nothing grouping does turns a decimal comma into a number.
    for t in ["0,05", "0,005", "12,34", "1,5", "1234,5"] {
        let g = typed(t);
        assert!(Money::parse(&g, "$").is_err(), "{g} is still refused");
        assert!(Quantity::parse(&g).is_err(), "{g} is still refused as a quantity");
    }
}

#[test]
fn a_leading_zero_is_never_grouped() {
    assert_eq!(typed("01234"), "01234");
    assert_eq!(edit("1,034", 0, 1, ""), ("034".to_owned(), 0));
}

#[test]
fn the_caret_stays_after_the_same_digit() {
    // A digit typed before a comma: the caret follows it, before the next comma.
    assert_eq!(edit("123,456", 3, 3, "7"), ("1,237,456".to_owned(), 5));
    // A digit typed at the start.
    assert_eq!(edit("123,456", 0, 0, "9"), ("9,123,456".to_owned(), 1));
    // Inside a later group.
    assert_eq!(edit("1,234", 3, 3, "9"), ("12,934".to_owned(), 4));
    // Deleting a digit before a comma.
    assert_eq!(edit("1,234,567", 4, 5, ""), ("123,567".to_owned(), 3));
    // Deleting the last digit of the first group.
    assert_eq!(edit("1,234", 0, 1, ""), ("234".to_owned(), 0));
    // Deleting at the end.
    assert_eq!(edit("12,345", 5, 6, ""), ("1,234".to_owned(), 5));
    // Past the decimal point nothing moves but the commas before it.
    assert_eq!(edit("1,234.5", 7, 7, "6"), ("1,234.56".to_owned(), 8));
    assert_eq!(edit("123.45", 0, 0, "9"), ("9,123.45".to_owned(), 1));
}

#[test]
fn paste_is_grouped_unless_it_brings_commas_of_its_own() {
    assert_eq!(edit("", 0, 0, "1234567.89"), ("1,234,567.89".to_owned(), 12));
    assert_eq!(edit("1,234", 5, 5, "567"), ("1,234,567".to_owned(), 9));
    assert_eq!(edit("", 0, 0, "1,234,567"), ("1,234,567".to_owned(), 9));
    assert_eq!(edit("", 0, 0, "12,34"), ("12,34".to_owned(), 5));
    // Select all and type replaces.
    assert_eq!(edit("1,234.50", 0, 8, "5"), ("5".to_owned(), 1));
    assert_eq!(edit("1,234.50", 0, 8, "98765"), ("98,765".to_owned(), 6));
}

#[test]
fn a_text_before_that_is_out_of_date_groups_only_a_text_without_commas() {
    // The caret can't be at the end of what one edit put in: the text before is unknown.
    assert_eq!(regroup(Some("999"), "12345", 2), Some(Regrouped { text: "12,345".into(), caret: 2 }));
    assert_eq!(regroup(Some("999"), "1,2345", 6), None);
    assert_eq!(regroup(None, "1234", 4), Some(Regrouped { text: "1,234".into(), caret: 5 }));
    assert_eq!(regroup(None, "0,05", 4), None);
}

#[test]
fn what_is_not_a_number_is_left_alone() {
    assert_eq!(group("12 345"), None);
    assert_eq!(group("abc"), None);
    assert_eq!(group(".5"), None);
    assert_eq!(group("1,23.4,5"), None);
    assert_eq!(group(""), None);
    assert_eq!(group("12-345"), None);
    assert_eq!(regroup(Some(""), "", 0), None);
}

#[test]
fn group_shows_a_stored_value_as_typing_would() {
    assert_eq!(group("1234.50").as_deref(), Some("1,234.50"));
    assert_eq!(group("-1234567.5").as_deref(), Some("-1,234,567.5"));
    assert_eq!(group("62").as_deref(), Some("62"));
    assert_eq!(group("0.05").as_deref(), Some("0.05"));
}

#[test]
fn is_grouped_knows_the_places() {
    for t in ["", "1", "1,234", "$1,234.50", "1234", "-12,345,678", "1,234kr", "(1,234)"] {
        assert!(is_grouped(t), "{t}");
    }
    for t in ["0,05", "12,34", "1,234,5", "1,", ",234", "1234,567", "1.2,3", ",", "0,123"] {
        assert!(!is_grouped(t), "{t}");
    }
}

#[test]
fn backspace_and_delete_beside_a_grouping_comma_take_the_digit_beyond_it() {
    assert_eq!(comma_neighbour("1,234", 2, true), Some((0, 2)));
    assert_eq!(comma_neighbour("1,234", 1, false), Some((1, 3)));
    assert_eq!(comma_neighbour("1,234,567", 6, true), Some((4, 6)));
    // Not beside a comma.
    assert_eq!(comma_neighbour("1,234", 3, true), None);
    assert_eq!(comma_neighbour("1,234", 2, false), None);
    assert_eq!(comma_neighbour("1,234", 0, true), None);
    assert_eq!(comma_neighbour("1,234", 5, false), None);
    // The person's own comma is deleted like any character.
    assert_eq!(comma_neighbour("0,05", 2, true), None);
    assert_eq!(comma_neighbour("12,34", 2, false), None);
    // Backspace then regrouping: the digit goes, not the comma.
    let (a, b) = comma_neighbour("12,345", 3, true).unwrap_or((3, 3));
    assert_eq!(edit("12,345", a, b, ""), ("1,345".to_owned(), 1));
    let (a, b) = comma_neighbour("1,234,567", 1, false).unwrap_or((1, 1));
    assert_eq!(edit("1,234,567", a, b, ""), ("134,567".to_owned(), 1));
}
