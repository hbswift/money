//! Thousands grouping while a number is typed (the owner's call, December 2026): every field
//! where an amount or a quantity is typed shows `1,234,567.5` as `1234567.5` is typed, without
//! waiting for Return or leaving the field. Pure text in, text and caret out; the fields call
//! [`regroup`] after each edit (`ui::grouping`).
//!
//! **What is grouped.** A text reads as `prefix · whole part · rest`: the prefix is whatever
//! comes before the first digit, comma or point (a currency symbol, a minus, `(`), the whole
//! part is the run of digits and commas after it, and the rest is everything after that (the
//! decimals as typed, a closing `)`, a symbol written after). Only the whole part's commas
//! ever change; nothing else is added, removed or rounded, and decimals are never padded. A
//! whole part with a leading zero (`034`) is left without commas: no grouped number starts
//! with 0, and `Money::parse` refuses a first group that does.
//!
//! **When it is grouped (the rule).** After an edit the text is regrouped only when
//! - the edit itself put no comma in (typing or pasting a comma leaves the text as typed), and
//! - the text before the edit had its commas only where grouping puts them, or none at all, and
//! - every comma in the text is in the whole part, and the rest holds no digit before a point
//!   (`12 345` is left alone).
//!
//! So a comma typed as a decimal separator is never taken for grouping: `0,05` stays `0,05`
//! (and is refused as before, "use a point for decimals"), and so does `12,34`, typed by hand,
//! even though it would regroup to `1,234`. Once a person has typed a comma of their own, the
//! field stays as typed until its commas are where grouping puts them again. When the text
//! before the edit isn't known, the edit is taken as having put a comma in whenever the text
//! holds one (so only a text with no comma at all is grouped).
//!
//! **The caret** stays after the same character it followed, counting everything but commas:
//! typing `7` in `123|,456` gives `1,237|,456`, deleting the `4` of `1,234|,567` gives
//! `123|,567`. When the count lands at a comma the caret goes before it, beside what was
//! typed. Backspace just after a grouping comma (and Delete just before one) takes the digit
//! beyond it: [`comma_neighbour`] says which.

/// A regrouped text and where its caret goes (byte offsets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Regrouped {
    pub text: String,
    pub caret: usize,
}

/// The three parts of a typed number (see the module header).
struct Parts<'a> {
    prefix: &'a str,
    whole: &'a str,
    rest: &'a str,
}

fn parts(t: &str) -> Parts<'_> {
    let start = t.find(|c: char| c.is_ascii_digit() || c == ',' || c == '.').unwrap_or(t.len());
    let len = t[start..].find(|c: char| !(c.is_ascii_digit() || c == ',')).unwrap_or(t.len() - start);
    Parts { prefix: &t[..start], whole: &t[start..start + len], rest: &t[start + len..] }
}

/// Commas only where grouping puts them (`1,234,567`), or none.
fn whole_is_grouped(whole: &str) -> bool {
    if !whole.contains(',') {
        return true;
    }
    let mut groups = whole.split(',');
    let first = groups.next().unwrap_or_default();
    !first.is_empty() && first.len() <= 3 && !first.starts_with('0') && groups.all(|g| g.len() == 3)
}

/// Whether `text`'s commas are all where grouping puts them (or it has none): `1,234.50`,
/// `$1,234`, `1234`, `` yes; `0,05`, `12,34`, `1,234,5` no.
pub fn is_grouped(text: &str) -> bool {
    let p = parts(text);
    !p.prefix.contains(',') && !p.rest.contains(',') && whole_is_grouped(p.whole)
}

/// `digits` in threes from the right; left as it is when it starts with 0.
fn group_digits(digits: &str) -> String {
    if digits.len() > 1 && digits.starts_with('0') {
        return digits.to_owned();
    }
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `text` with its whole part grouped (`1234567.5` → `1,234,567.5`, `-1234` → `-1,234`), or
/// `None` when it isn't a number grouping applies to (commas outside the whole part, digits
/// after it before any point, no digit at all). For showing a stored value the way typing
/// would leave it.
pub fn group(text: &str) -> Option<String> {
    let p = parts(text);
    if p.prefix.contains(',') || p.rest.contains(',') || p.whole.is_empty() {
        return None;
    }
    let before_point = p.rest.split('.').next().unwrap_or_default();
    if !p.rest.starts_with('.') && before_point.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits: String = p.whole.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    Some(format!("{}{}{}", p.prefix, group_digits(&digits), p.rest))
}

/// What one edit put in, given the text before it, the text after it and the caret after it
/// (which an edit leaves at the end of what it put in, or where it deleted). `None` when the
/// two texts can't be one edit apart with the caret there (the text before is out of date).
fn inserted<'a>(before: &str, after: &'a str, caret: usize) -> Option<&'a str> {
    if caret > after.len() || !after.is_char_boundary(caret) {
        return None;
    }
    let tail = &after[caret..];
    let head_before = before.strip_suffix(tail)?;
    let head_after = &after[..caret];
    let same = head_before.char_indices().zip(head_after.chars()).take_while(|((_, a), b)| a == b).last().map_or(0, |((i, a), _)| i + a.len_utf8());
    Some(&head_after[same..])
}

/// The byte offset in `text` after `n` characters that aren't commas: the first such place,
/// so before a comma rather than after it.
fn offset_after(text: &str, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let mut seen = 0;
    for (i, c) in text.char_indices() {
        if c != ',' {
            seen += 1;
            if seen == n {
                return i + c.len_utf8();
            }
        }
    }
    text.len()
}

/// The text after an edit, regrouped, with its caret; `None` when it stays as it is (see the
/// module header for the rule). `before` is the text before the edit, if known; `caret` the
/// byte offset of the caret after it.
pub fn regroup(before: Option<&str>, after: &str, caret: usize) -> Option<Regrouped> {
    let comma_put_in = match before.and_then(|b| Some((b, inserted(b, after, caret)?))) {
        Some((b, put)) => put.contains(',') || !is_grouped(b),
        None => after.contains(','),
    };
    if comma_put_in {
        return None;
    }
    let text = group(after)?;
    if text == after {
        return None;
    }
    let kept = after[..caret.min(after.len())].chars().filter(|c| *c != ',').count();
    Some(Regrouped { caret: offset_after(&text, kept), text })
}

/// Backspace (`back`) or Delete with the caret at `caret` beside a grouping comma: the
/// selection that takes the comma and the digit beyond it (`1,|234` Backspace takes `1,`;
/// `1|,234` Delete takes `,2`), so the key removes a digit instead of a comma grouping would
/// put back. `None` when the caret isn't beside such a comma, or `text` holds a comma of the
/// person's own (`0,|05` Backspace takes the comma, as anywhere else).
pub fn comma_neighbour(text: &str, caret: usize, back: bool) -> Option<(usize, usize)> {
    if !is_grouped(text) || caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let bytes = text.as_bytes();
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    if back {
        (caret >= 2 && bytes[caret - 1] == b',' && digit(caret - 2)).then(|| (caret - 2, caret))
    } else {
        (bytes.get(caret) == Some(&b',') && digit(caret + 1)).then(|| (caret, caret + 2))
    }
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;
