//! Thousands grouping as a number is typed (the owner's call, December 2026): every field where
//! an amount or a quantity is typed shows `1,234,567.5` while `1234567.5` is typed, without
//! waiting for Return or leaving the field.
//!
//! **The grouping is drawn, never typed into the text.** A field's text holds exactly what the
//! person typed or pasted, or what the app prefilled (always without commas); the commas are
//! drawn over it (`ui::grouping` hands Rune a replacement for each digit that ends a group
//! with a comma after it: the `1` of `1234567.5` is drawn `1,`, the `4` is drawn `4,`).
//! Parsing reads the text, so a value never depends on what is drawn.
//!
//! **Why the digit before the comma.** Rune treats each replacement as one unit and maps an
//! offset inside it to its end. With the comma joined to the digit before it, every displayed
//! digit's two edges are real offsets in the text (a digit selected on screen is that digit
//! in the text), and the comma alone maps to the caret after its digit, which is what
//! replacing a comma in plain text amounts to once commas are dropped. The caret rests after
//! a comma (`1,|234`), never between a digit and the comma that follows it; Backspace there
//! takes the digit before the comma, forward delete the digit after it.
//!
//! **The rule.** Commas are drawn only over a text shaped like a number:
//! - an optional prefix with no digit and no point (a currency symbol, a sign, `(`, `kr `);
//! - a whole part of four or more ASCII digits, not starting with `0` (`034` is no grouped
//!   number, and `Money::parse` refuses a first group starting with 0);
//! - then nothing, or a `.` and whatever follows (the decimals as typed), or a suffix with no
//!   digit (a closing `)`, a symbol written after).
//!
//! **A comma anywhere in the text is the person's own**, typed or pasted: nothing is drawn,
//! and the field shows exactly the text, which parses or is refused as it always was (`0,05`,
//! `12,34`, `2,5000` refused; `1,234` accepted as 1234). When the last comma goes, grouping is
//! drawn again. So nothing has to remember who put a comma where.
//!
//! **A grouped number that arrives in one edit loses its commas** ([`without_commas`]): pasted,
//! dropped or set by accessibility, `1,234,567.50` becomes the text `1234567.50`, which looks
//! the same (its commas are drawn now) and keeps regrouping as it is edited. Only when all of:
//! 1. the text before the change held no comma;
//! 2. the text after it is a correctly grouped number: the shape above with commas in the
//!    whole part, each in its place (`drawn` of the text without them is the text itself, so
//!    `12,34`, `1,23,456`, `0,123` and `1,234.5,6` don't qualify), at least one;
//! 3. the change brought in at least two characters at once, a comma among them (what lies
//!    between the two texts' common prefix and common suffix, in the new text): a character
//!    typed by hand never qualifies, so `2`, `2,`, `2,5`, `2,50`, `2,500` typed stays as typed;
//! 4. it was no undo or redo: no redo step before or after, and no fewer undo steps.
//!
//! Otherwise the text is left as it is. Removing the commas never changes the value: `Money`
//! and `Quantity` read a correctly grouped number as the same number without its commas.
//! A grouped number pasted over its own digits is judged by what the paste brought in (the
//! difference between the two texts, condition 3): `1,234` over a selected `1234` brings in
//! only its comma, one character, which typing could have done too, so it stays the person's
//! text (and reads the same); `1,234,567` over `1234567` brings in `,234,` and has its commas
//! taken out.

/// The byte offsets of the digits drawn with a comma after them (each ends a group, the next
/// one being three digits of the whole part), in order; empty when the text isn't grouped
/// (see the header).
pub fn comma_after(text: &str) -> Vec<usize> {
    if text.contains(',') {
        return Vec::new();
    }
    let Some(start) = text.find(|c: char| c.is_ascii_digit()) else { return Vec::new() };
    if text[..start].contains('.') {
        return Vec::new();
    }
    let len = text[start..].find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len() - start);
    let rest = &text[start + len..];
    let rest_fits = rest.is_empty() || rest.starts_with('.') || !rest.contains(|c: char| c.is_ascii_digit());
    if len < 4 || text[start..].starts_with('0') || !rest_fits {
        return Vec::new();
    }
    // Digits are ASCII, one byte each: a comma follows a digit wherever the digits after it
    // to the whole part's end are a non-zero multiple of three.
    (start..start + len - 1).filter(|i| (start + len - 1 - i) % 3 == 0).collect()
}

/// `text` as the field draws it: `1234567.5` → `1,234,567.5`, any other text as it is.
pub fn drawn(text: &str) -> String {
    let after = comma_after(text);
    let mut out = String::with_capacity(text.len() + after.len());
    let mut from = 0;
    for i in after {
        out.push_str(&text[from..=i]);
        out.push(',');
        from = i + 1;
    }
    out.push_str(&text[from..]);
    out
}

/// A numeric field's text and its undo and redo steps (`TextEdit::history_len`), before or
/// after a change.
#[derive(Clone, Copy, Debug)]
pub struct State<'a> {
    pub text: &'a str,
    pub undo: usize,
    pub redo: usize,
}

/// The text to amend `after` to (its commas taken out), when the change from `before` brought
/// in a correctly grouped number in one edit; `None` leaves the text as it is (the header has
/// the four conditions).
pub fn without_commas(before: State, after: State) -> Option<String> {
    let no_undo_or_redo = before.redo == 0 && after.redo == 0 && after.undo >= before.undo;
    if before.text.contains(',') || !after.text.contains(',') || !no_undo_or_redo {
        return None;
    }
    let inserted = inserted(before.text, after.text);
    if inserted.chars().count() < 2 || !inserted.contains(',') {
        return None;
    }
    let plain = after.text.replace(',', "");
    (drawn(&plain) == after.text).then_some(plain)
}

/// What `after` holds between the common prefix and the common suffix it shares with `before`
/// (the suffix never overlapping the prefix in either text).
fn inserted<'a>(before: &str, after: &'a str) -> &'a str {
    let prefix: usize = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let (b, a) = (&before[prefix..], &after[prefix..]);
    let suffix: usize = b.chars().rev().zip(a.chars().rev()).take_while(|(x, y)| x == y).map(|(x, _)| x.len_utf8()).sum();
    &a[..a.len() - suffix]
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;
