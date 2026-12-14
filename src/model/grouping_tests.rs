use super::*;

/// A field's text and state, edited as the fields edit it.
#[derive(Clone, Debug)]
struct Field {
    text: String,
    caret: usize,
    own: bool,
}

impl Field {
    fn new(text: &str) -> Field {
        Field { text: text.to_owned(), caret: text.len(), own: !is_grouped(text) }
    }

    /// `at..to` replaced by `with` (typing, paste, a selection replaced), then regrouped.
    fn edit(self, at: usize, to: usize, with: &str) -> Field {
        let after = format!("{}{with}{}", &self.text[..at], &self.text[to..]);
        let caret = at + with.len();
        self.apply(Some((at, to)), after, caret)
    }

    /// Backspace with the caret at `at`: the character before it goes.
    fn backspace(self, at: usize) -> Field {
        let from = self.text[..at].char_indices().last().map_or(0, |(i, _)| i);
        let after = format!("{}{}", &self.text[..from], &self.text[at..]);
        self.apply(Some((at, at)), after, from)
    }

    fn apply(mut self, selection: Option<(usize, usize)>, after: String, caret: usize) -> Field {
        let before = selection.map(|selection| Before { text: &self.text, selection, own: self.own });
        let next = regroup(before, &after, caret);
        let (text, caret) = match next.regrouped {
            Some(r) => (r.text, r.caret),
            None => (after, caret),
        };
        self.text = text;
        self.caret = caret;
        self.own = next.own;
        self
    }

    /// `s` typed one character at a time at the caret.
    fn typed(mut self, s: &str) -> Field {
        for c in s.chars() {
            let at = self.caret;
            self = self.edit(at, at, &c.to_string());
        }
        self
    }

    /// Everything selected and replaced by `with` (⌘A, then paste).
    fn replace_all(self, with: &str) -> Field {
        let end = self.text.len();
        self.edit(0, end, with)
    }
}

/// Types `s` into an empty field, checking the caret stays at the end.
fn typed(s: &str) -> String {
    let f = Field::new("").typed(s);
    assert_eq!(f.caret, f.text.len(), "the caret stays at the end of {s:?}");
    f.text
}

/// One edit to a Grouped field: `before` with `at..to` replaced by `with`.
fn edit(before: &str, at: usize, to: usize, with: &str) -> (String, usize) {
    let f = Field::new(before).edit(at, to, with);
    (f.text, f.caret)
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
    // The person's commas stay theirs, even where typing on would make them look like grouping.
    assert_eq!(typed("1,2345"), "1,2345");
    assert_eq!(typed("2,5000"), "2,5000");
    // A comma typed after grouping began: grouping's commas go, the rest is as typed.
    assert_eq!(typed("1234,"), "1234,");
    assert_eq!(typed("1234,5"), "1234,5");
    assert_eq!(typed("1234,567"), "1234,567");
    assert_eq!(typed("1234567,8"), "1234567,8");
}

#[test]
fn a_comma_pasted_over_a_selection_is_the_persons() {
    // The pasted text shares its start with the text it replaces: still the person's comma.
    for (field, paste) in [("12,000.00", "12,34"), ("1,000.00", "1,50"), ("10,000.00", "10,5")] {
        let f = Field::new(field).replace_all(paste);
        assert_eq!(f.text, paste, "{paste} over {field}");
        assert!(f.own);
    }
    // Over part of the text: grouping's commas around it go.
    let f = Field::new("12,345").edit(6, 6, ",5");
    assert_eq!((f.text.as_str(), f.caret, f.own), ("12345,5", 7, true));
}

#[test]
fn the_persons_own_field_groups_again_once_no_comma_is_left() {
    let f = Field::new("").typed("0,05");
    assert!(f.own);
    let f = f.replace_all("9876543.21");
    assert_eq!((f.text.as_str(), f.own), ("9,876,543.21", false));
    // The stray comma deleted.
    let f = Field::new("").typed("12,34").backspace(3);
    assert_eq!((f.text.as_str(), f.caret, f.own), ("1,234", 3, false));
    let f = f.edit(5, 5, "5");
    assert_eq!(f.text, "12,345", "and goes on grouping");
}

#[test]
fn a_whole_grouped_number_put_in_stays_grouped() {
    let f = Field::new("").replace_all("1,234.56");
    assert_eq!((f.text.as_str(), f.own), ("1,234.56", false));
    let f = f.edit(1, 1, "9");
    assert_eq!((f.text.as_str(), f.caret), ("19,234.56", 2));
    let f = Field::new("").replace_all("1,234").edit(5, 5, "567");
    assert_eq!(f.text, "1,234,567");
    let f = Field::new("12,000.00").replace_all("$1,234,567");
    assert_eq!((f.text.as_str(), f.own), ("$1,234,567", false));
    // Not grouped correctly: the person's.
    let f = Field::new("").replace_all("1,23");
    assert!(f.own);
}

#[test]
fn a_selection_inside_the_digits_replaced_regroups() {
    // 1,2[34],567 → 9
    let f = Field::new("1,234,567").edit(3, 5, "9");
    assert_eq!((f.text.as_str(), f.caret, f.own), ("129,567", 3, false));
    // A whole group replaced.
    let f = Field::new("1,234,567").edit(2, 5, "9");
    assert_eq!((f.text.as_str(), f.caret), ("19,567", 2));
    // Across a comma.
    let f = Field::new("1,234,567").edit(4, 7, "");
    assert_eq!((f.text.as_str(), f.caret), ("12,367", 4));
}

#[test]
fn an_edit_that_cant_be_known_leaves_a_comma_alone() {
    let grouped = Before { text: "999", selection: (3, 3), own: false };
    // The text before doesn't lead to this one.
    assert_eq!(regroup(Some(grouped), "1,2345", 6), Next { regrouped: None, own: true });
    assert_eq!(regroup(Some(grouped), "12,345", 6), Next { regrouped: None, own: false });
    assert_eq!(regroup(None, "0,05", 4), Next { regrouped: None, own: true });
    // A text with no comma is grouped, known or not.
    assert_eq!(regroup(None, "1234", 4), Next { regrouped: Some(Regrouped { text: "1,234".into(), caret: 5 }), own: false });
    assert_eq!(regroup(Some(grouped), "12345", 2).regrouped, Some(Regrouped { text: "12,345".into(), caret: 2 }));
    // The person's own stays theirs when what happened isn't known.
    let own = Before { text: "1,234", selection: (5, 5), own: true };
    assert_eq!(regroup(Some(own), "9,999", 1), Next { regrouped: None, own: true });
}

#[test]
fn deleting_beside_the_caret_puts_nothing_in() {
    // Backspace and Delete in a Grouped field regroup.
    assert_eq!(Field::new("1,234,567").backspace(5).text, "123,567");
    // A word deleted back to the start of the number.
    let before = Before { text: "$1,234", selection: (6, 6), own: false };
    assert_eq!(regroup(Some(before), "$", 1), Next { regrouped: None, own: false });
    let before = Before { text: "12,345,678", selection: (6, 6), own: false };
    let next = regroup(Some(before), "12,,678", 3);
    assert_eq!((next.regrouped.map(|r| (r.text, r.caret)), next.own), (Some(("12,678".to_owned(), 2)), false));
}

#[test]
fn offsets_out_of_place_never_panic() {
    for caret in [0, 1, 2, 3, 4, 5, 6, 40] {
        let _ = regroup(Some(Before { text: "", selection: (0, 0), own: false }), "€12345", caret);
        let _ = regroup(None, "€12,345", caret);
        let _ = regroup(Some(Before { text: "€1,234", selection: (caret, 1), own: false }), "€12,345", caret);
        let _ = regroup(Some(Before { text: "€1,234", selection: (2, caret), own: true }), "€1,2,345", caret);
    }
    assert_eq!(regroup(Some(Before { text: "", selection: (0, 0), own: false }), "€12345", 1).regrouped.map(|r| r.text), Some("€12,345".to_owned()));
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
    for t in ["0,05", "0,005", "12,34", "1,5", "1234,5", "1,2345", "2,5000", "1234,567"] {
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
fn what_is_not_a_number_is_left_alone() {
    assert_eq!(group("12 345"), None);
    assert_eq!(group("abc"), None);
    assert_eq!(group(".5"), None);
    assert_eq!(group("1,23.4,5"), None);
    assert_eq!(group(""), None);
    assert_eq!(group("12-345"), None);
    assert_eq!(regroup(Some(Before { text: "", selection: (0, 0), own: false }), "", 0), Next { regrouped: None, own: false });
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
