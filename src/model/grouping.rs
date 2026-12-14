//! Thousands grouping as a number is typed (the owner's call, December 2026): every field where
//! an amount or a quantity is typed shows `1,234,567.5` while `1234567.5` is typed, without
//! waiting for Return or leaving the field.
//!
//! **The grouping is drawn, never typed into the text.** A field's text holds exactly what the
//! person typed or pasted, or what the app prefilled (always without commas); the commas are
//! drawn over it (`ui::grouping` hands Rune a replacement for each digit that begins a group:
//! the `2` of `1234567.5` is drawn `,2`, the `5` is drawn `,5`). Parsing reads the text, so a
//! value never depends on what is drawn.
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

/// The byte offsets of the digits drawn with a comma before them (each begins a group of
/// three in the whole part), in order; empty when the text isn't grouped (see the header).
pub fn group_starts(text: &str) -> Vec<usize> {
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
    // Digits are ASCII, one byte each: a group begins wherever the digits left to its end
    // (it included) are a multiple of three, the first digit excepted.
    (start + 1..start + len).filter(|i| (start + len - i) % 3 == 0).collect()
}

/// `text` as the field draws it: `1234567.5` → `1,234,567.5`, any other text as it is.
pub fn drawn(text: &str) -> String {
    let starts = group_starts(text);
    let mut out = String::with_capacity(text.len() + starts.len());
    let mut from = 0;
    for i in starts {
        out.push_str(&text[from..i]);
        out.push(',');
        from = i;
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;
