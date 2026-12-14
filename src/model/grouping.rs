//! Thousands grouping while a number is typed (the owner's call, December 2026): every field
//! where an amount or a quantity is typed shows `1,234,567.5` as `1234567.5` is typed, without
//! waiting for Return or leaving the field. Pure text in, text, caret and state out; the
//! fields call [`regroup`] after each edit (`ui::grouping`).
//!
//! **What is grouped.** A text reads as `prefix · whole part · rest`: the prefix is whatever
//! comes before the first digit, comma or point (a currency symbol, a minus, `(`), the whole
//! part is the run of digits and commas after it, and the rest is everything after that (the
//! decimals as typed, a closing `)`, a symbol written after). Only the whole part's commas
//! ever change; nothing else is added, removed or rounded, and decimals are never padded. A
//! whole part with a leading zero (`034`) is left without commas: no grouped number starts
//! with 0, and `Money::parse` refuses a first group that does.
//!
//! **Two states (the rule).** A field's text is in one of two states. **Grouped**: every comma
//! in it is grouping's (or it has none). **The person's own**: the person put a comma in; the
//! text then holds no comma of grouping's and is never regrouped until no comma is left. After
//! an edit:
//! - a text with no comma is Grouped, and is grouped;
//! - one that was the person's own stays exactly as it is;
//! - one that was Grouped, where the edit put no comma in, is regrouped (only the whole part's
//!   commas move; a text whose commas fall outside it, `12 345`, is left alone);
//! - one that was Grouped, where the edit put a comma in, becomes the person's own, and
//!   grouping's commas are taken out of what was there: `1,234` with `,` typed at its end
//!   reads `1234,`, and `12,34` pasted over a selected `12,000.00` reads `12,34`, so a comma
//!   meant as a decimal point is never read as grouping (`Money::parse` and `Quantity::parse`
//!   refuse both, as they always did). The one exception: a whole, correctly grouped
//!   number put in place of everything (`1,234.56` pasted into an empty or fully selected
//!   field) stays Grouped: it reads the same either way, and typing on from there groups.
//!
//! So `2,5000` typed in Shares stays `2,5000` (refused), `1234,567` stays `1234,567`
//! (refused), and `1,234` typed by hand stays `1,234` (accepted as 1234, as before). What the
//! edit put in is worked out from the text and selection just before it ([`Before`]), not
//! guessed from the texts alone (a pasted comma can hide in what the two share). When the
//! edit can't be known (no text before, or one that a single replacement or deletion
//! beside the caret doesn't lead from), a text with a comma
//! is left alone, and counts as Grouped only if it was and every comma is where grouping puts
//! them.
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

/// `at` brought inside `text` and back onto a character boundary.
fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// A field's text just before an edit: the text, its selection (byte offsets, either order)
/// and whether its commas are the person's own (see the module header).
#[derive(Clone, Copy, Debug)]
pub struct Before<'a> {
    pub text: &'a str,
    pub selection: (usize, usize),
    pub own: bool,
}

/// What follows an edit: the text to show instead, if it changes, and whether the field's
/// commas are now the person's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Next {
    pub regrouped: Option<Regrouped>,
    pub own: bool,
}

/// What one edit did to `before`: kept `before.text[..head]` and the last `tail` bytes, and put
/// `after[head..after.len() - tail]` between them. `None` when `after` and the caret aren't
/// what one edit of that selection leaves (typing, paste, a selection replaced, Backspace,
/// Delete or a word deleted beside a caret).
fn the_edit(before: &Before<'_>, after: &str, caret: usize) -> Option<(usize, usize)> {
    let t = before.text;
    let (a, b) = (before.selection.0.min(before.selection.1), before.selection.0.max(before.selection.1));
    if b > t.len() || !t.is_char_boundary(a) || !t.is_char_boundary(b) {
        return None;
    }
    let (head, tail) = (&t[..a], &t[b..]);
    // The selection (or the caret) replaced by what was put in, the caret after it.
    if after.len() >= head.len() + tail.len() && after.starts_with(head) && after.ends_with(tail) && caret == after.len() - tail.len() {
        return Some((a, tail.len()));
    }
    // Deleted beside a caret: a run ending or starting at it went, nothing was put in.
    if a == b && after.len() < t.len() && caret <= a && after.is_char_boundary(caret) {
        let gone = t.len() - after.len();
        if caret + gone >= a && t.starts_with(&after[..caret]) && t.ends_with(&after[caret..]) {
            return Some((caret, after.len() - caret));
        }
    }
    None
}

/// The text after an edit, given the text before it (`None`: not known) and the caret after
/// it: what to show (regrouped, or with grouping's commas taken out when the person has just
/// put in a comma of their own), and the state it leaves (see the module header for the
/// rule). Never panics, whatever the offsets.
pub fn regroup(before: Option<Before<'_>>, after: &str, caret: usize) -> Next {
    let caret = boundary(after, caret);
    let grouped = |text: &str, caret: usize| Next { regrouped: regrouped(text, caret), own: false };
    if !after.contains(',') {
        return grouped(after, caret);
    }
    let Some((b, (head, tail))) = before.and_then(|b| Some((b, the_edit(&b, after, caret)?))) else {
        // Not known: left as it is, the person's own unless every comma is where grouping
        // puts them.
        return Next { regrouped: None, own: before.is_some_and(|b| b.own) || !is_grouped(after) };
    };
    if b.own {
        return Next { regrouped: None, own: true };
    }
    let put = &after[head..after.len() - tail];
    if !put.contains(',') {
        return grouped(after, caret);
    }
    // A whole grouped number put in place of everything: as if it had been typed.
    if head == 0 && tail == 0 && is_grouped(put) {
        return Next { regrouped: None, own: false };
    }
    // The person's comma: grouping's commas go, the rest is exactly what they typed.
    let kept_head: String = b.text[..head].chars().filter(|c| *c != ',').collect();
    let kept_tail: String = b.text[b.text.len() - tail..].chars().filter(|c| *c != ',').collect();
    let text = format!("{kept_head}{put}{kept_tail}");
    let caret = kept_head.len() + put.len();
    let regrouped = (text != after).then_some(Regrouped { text, caret });
    Next { regrouped, own: true }
}

/// `text` regrouped with the caret after the same character, or `None` when nothing changes.
fn regrouped(text: &str, caret: usize) -> Option<Regrouped> {
    let grouped = group(text)?;
    if grouped == text {
        return None;
    }
    let kept = text[..boundary(text, caret)].chars().filter(|c| *c != ',').count();
    Some(Regrouped { caret: offset_after(&grouped, kept), text: grouped })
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
