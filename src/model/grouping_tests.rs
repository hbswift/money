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
