use super::*;

#[test]
fn draws_commas_over_a_whole_part_of_four_digits_or_more() {
    assert_eq!(drawn("1234"), "1,234");
    assert_eq!(drawn("1234567.5"), "1,234,567.5");
    assert_eq!(drawn("12345678901"), "12,345,678,901");
    assert_eq!(drawn("123456"), "123,456");
    assert_eq!(group_starts("1234567.5"), vec![1, 4]);
    // Nothing for three digits or fewer.
    for t in ["", "1", "12", "123", "123.4567", ".5", "-", "$"] {
        assert_eq!(drawn(t), t);
        assert!(group_starts(t).is_empty(), "{t}");
    }
}

#[test]
fn decimals_are_drawn_as_typed() {
    assert_eq!(drawn("1234."), "1,234.");
    assert_eq!(drawn("1234.5"), "1,234.5");
    assert_eq!(drawn("1234.56789"), "1,234.56789");
    // A second point is the parser's to refuse; the whole part is still drawn grouped.
    assert_eq!(drawn("1234.5.6"), "1,234.5.6");
}

#[test]
fn a_prefix_and_a_suffix_are_kept() {
    assert_eq!(drawn("-1234.50"), "-1,234.50");
    assert_eq!(drawn("\u{2212}1234.50"), "\u{2212}1,234.50");
    assert_eq!(drawn("$1234"), "$1,234");
    assert_eq!(drawn("\u{2212}$1234.50"), "\u{2212}$1,234.50");
    assert_eq!(drawn("(1234.50)"), "(1,234.50)");
    assert_eq!(drawn("($1234)"), "($1,234)");
    assert_eq!(drawn("\u{20ac}1234567"), "\u{20ac}1,234,567");
    assert_eq!(drawn("kr1234"), "kr1,234");
    assert_eq!(drawn("1234 kr"), "1,234 kr");
    assert_eq!(drawn("1234$"), "1,234$");
    // Offsets are bytes: after a multi-byte prefix too.
    assert_eq!(group_starts("\u{2212}1234"), vec![4]);
    assert_eq!(group_starts("\u{20ac}1234"), vec![4]);
}

#[test]
fn a_comma_anywhere_is_the_persons_own_and_nothing_is_drawn() {
    for t in ["1,234", "1234,", "1234,567", "0,05", "12,34", "2,5000", "1,234,567.5", "12,34.567", "1234.5,", ",1234", "$1,234"] {
        assert_eq!(drawn(t), t, "{t}");
        assert!(group_starts(t).is_empty(), "{t}");
    }
}

#[test]
fn only_a_text_shaped_like_a_number_is_drawn() {
    // A leading zero is no grouped number.
    assert_eq!(drawn("01234"), "01234");
    assert_eq!(drawn("0001"), "0001");
    // Digits before the number's start: decimals, or more digits after a gap.
    assert_eq!(drawn(".12345"), ".12345");
    assert_eq!(drawn("$.12345"), "$.12345");
    assert_eq!(drawn("1234 5678"), "1234 5678");
    assert_eq!(drawn("1234x5"), "1234x5");
    assert_eq!(drawn("12 345"), "12 345");
    // A point typed after the first digit: three digits are decimals.
    assert_eq!(drawn("1.234"), "1.234");
    // Not ASCII digits.
    assert_eq!(drawn("\u{0661}\u{0662}\u{0663}\u{0664}"), "\u{0661}\u{0662}\u{0663}\u{0664}");
    assert_eq!(drawn("lots"), "lots");
}

#[test]
fn what_is_drawn_parses_as_the_text_does() {
    use crate::model::Money;
    // Drawing never changes a value: wherever commas are drawn, the drawn text and the text
    // parse to the same amount.
    for t in ["1234", "1234567.5", "-1234.50", "\u{2212}$1234.50", "(1234.50)", "$1234", "1234.", "99999999.99"] {
        assert_eq!(Money::parse(&drawn(t), "$"), Money::parse(t, "$"), "{t}");
    }
}

fn at(text: &str, undo: usize, redo: usize) -> State<'_> {
    State { text, undo, redo }
}

/// A paste: one more undo step, no redo.
fn pasted(before: &str, after: &str) -> Option<String> {
    without_commas(at(before, 3, 0), at(after, 4, 0))
}

#[test]
fn a_grouped_number_brought_in_at_once_loses_its_commas() {
    for (before, after, plain) in [
        ("", "1,234,567.50", "1234567.50"),
        ("", "1,234", "1234"),
        ("", "12,000.00", "12000.00"),
        ("", "$1,234.50", "$1234.50"),
        ("", "-1,234", "-1234"),
        ("", "\u{2212}1,234", "\u{2212}1234"),
        ("", "(1,234.50)", "(1234.50)"),
        ("", "\u{20ac}1,234", "\u{20ac}1234"),
        ("", "1,234 kr", "1234 kr"),
        ("", "1,000,000", "1000000"),
        ("", "1,234.", "1234."),
        // Over a selection, or beside text already there.
        ("98.5", "12,000.00", "12000.00"),
        ("1", "1,234", "1234"),
        ("$", "$1,234,567", "$1234567"),
        ("5.25", "1,235.25", "1235.25"),
    ] {
        assert_eq!(pasted(before, after).as_deref(), Some(plain), "{before:?} → {after:?}");
    }
    // An undo count that stays at the history's cap still qualifies.
    assert_eq!(without_commas(at("", 100, 0), at("1,234", 100, 0)).as_deref(), Some("1234"));
}

#[test]
fn condition_1_a_text_that_held_a_comma_is_the_persons() {
    assert_eq!(pasted("1,", "1,234"), None);
    assert_eq!(pasted("2,500", "2,500,000"), None);
    assert_eq!(pasted("12,34", "1,234"), None);
}

#[test]
fn condition_2_only_a_correctly_grouped_number() {
    for after in [
        "12,34", "1,5", "0,05", "1,23,456", "1,234,5", "0,123", "1,2345", "1234,", ",", ",5", "1,234.5,6",
        "1,234abc5", ",1,234", "1,234,", "$,1234", "1,,234", "12,345,67", "1234,567", "1 ,234", "abc,def",
    ] {
        assert_eq!(pasted("", after), None, "{after:?}");
    }
    assert_eq!(pasted("", "1234.50"), None, "no comma, nothing to take out");
}

#[test]
fn condition_3_a_character_typed_never_qualifies() {
    // Typed by hand, one character a step, through texts that are grouped numbers.
    for (before, after) in [("2", "2,"), ("2,", "2,5"), ("1234", "1,234"), ("234", "2,34"), ("12345", "12,345")] {
        assert_eq!(pasted(before, after), None, "{before:?} → {after:?}");
    }
    // One character typed over a selection: `,` over the `2` of `1234`.
    assert_eq!(pasted("1234", "1,34"), None);
    // The same digits with their comma pasted over them: only the comma comes in.
    assert_eq!(pasted("1234", "1,234"), None);
    assert_eq!(pasted("1234567", "1,234,567"), Some("1234567".to_owned()), "two commas are two characters");
    // Two characters, but no comma among them.
    assert_eq!(pasted("1,2", "1,234"), None);
}

#[test]
fn condition_4_never_an_undo_or_a_redo() {
    // Undo (fewer undo steps, a redo step after).
    assert_eq!(without_commas(at("", 2, 0), at("1,234", 1, 1)), None);
    // Redo, or a paste made while a redo step exists: left as pasted (accepted).
    assert_eq!(without_commas(at("", 1, 1), at("1,234", 2, 0)), None);
    // A redo step after the change.
    assert_eq!(without_commas(at("", 1, 0), at("1,234", 1, 1)), None);
    // Fewer undo steps.
    assert_eq!(without_commas(at("", 2, 0), at("1,234", 1, 0)), None);
}

#[test]
fn inserted_is_what_lies_between_the_common_ends() {
    assert_eq!(inserted("", "1,234"), "1,234");
    assert_eq!(inserted("1234", "1,234"), ",");
    assert_eq!(inserted("98.5", "12,000.00"), "12,000.00");
    assert_eq!(inserted("98.0", "12,000.00"), "12,000.0");
    assert_eq!(inserted("aaa", "aaaa"), "a");
    assert_eq!(inserted("\u{20ac}5", "\u{20ac}1,235"), "1,23");
    assert_eq!(inserted("abc", "abc"), "");
}

/// Taking the commas out never changes the value: both parsers read a correctly grouped
/// number as the number without its commas (or refuse both).
#[test]
fn removing_the_commas_never_changes_the_value() {
    use crate::model::Money;
    use crate::model::holdings::Quantity;
    let examples = [
        "1,234", "1,234,567.50", "12,000.00", "$1,234.50", "-1,234", "\u{2212}1,234", "(1,234.50)", "\u{20ac}1,234",
        "kr1,234", "1,234 kr", "1,000,000", "1,234.", "999,999,999.99", "1,234.56789", "10,000,000,000", "$1,234,567",
        "\u{2212}$1,234.50", "($1,234)", "1,234$", "-$1,234",
    ];
    for text in examples {
        let plain = pasted("", text).unwrap_or_else(|| panic!("{text:?} qualifies"));
        assert_eq!(plain, text.replace(',', ""));
        for symbol in ["$", "\u{20ac}", "kr", "CHF"] {
            assert_eq!(Money::parse(text, symbol).ok(), Money::parse(&plain, symbol).ok(), "{text:?} in {symbol}");
            assert_eq!(Money::parse_non_negative(text, symbol).ok(), Money::parse_non_negative(&plain, symbol).ok(), "{text:?} in {symbol}");
        }
        assert_eq!(Quantity::parse(text).ok(), Quantity::parse(&plain).ok(), "{text:?} as a quantity");
    }
    // And some are read at all: the table is not refused everywhere.
    assert_eq!(Money::parse("1,234,567.50", "$").ok(), Some(Money::from_cents(123_456_750)));
    assert!(Quantity::parse("1,234.56789").is_ok());
}
