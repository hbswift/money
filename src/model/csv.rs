//! CSV export (B7): the file contract, as text. One UTF-8 file, no byte-order mark, one
//! header row, CRLF line ends. A text cell is quoted when it holds a comma, a quote, a line
//! break or outer white space (a quote doubled inside). Text a spreadsheet could take for a
//! formula (first non-blank character `=`, `+`, `-`, `@`, or a leading tab, CR or LF) gets a
//! leading apostrophe. Amounts are plain numbers: two decimals, no grouping, no symbol, an
//! ASCII minus, the book's code in the column's title.
//!
//! Bills: `Date, Payee, Category, Amount ({code})`, then `Tags` and `Note` when asked for;
//! one row per bill, newest first (same day: latest entered first). The debt link is not
//! exported.

use super::{BillId, Data, Money};

/// The file and whether an apostrophe was added anywhere.
pub struct Csv {
    pub text: String,
    pub guarded: bool,
    pub rows: usize,
}

/// A plain amount: `-120.00`, `2.99`.
pub fn amount(m: Money) -> String {
    let c = m.cents();
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

/// A text cell, guarded and quoted as the contract says. Returns whether it was guarded.
pub fn text_cell(s: &str) -> (String, bool) {
    let first = s.trim_start_matches(' ').chars().next();
    let guard = matches!(first, Some('=' | '+' | '-' | '@')) || s.starts_with(['\t', '\r', '\n']);
    let mut v = if guard { format!("'{s}") } else { s.to_owned() };
    let quote = v.contains([',', '"', '\n', '\r']) || v.starts_with(char::is_whitespace) || v.ends_with(char::is_whitespace);
    if quote {
        v = format!("\"{}\"", v.replace('"', "\"\""));
    }
    (v, guard)
}

/// The bills `ids` (in that order) as a file.
pub fn bills(d: &Data, ids: &[BillId], tags: bool, notes: bool) -> Csv {
    let code = d.currency().map_or("", |c| c.code);
    let mut head = vec!["Date".to_owned(), "Payee".to_owned(), "Category".to_owned(), format!("Amount ({code})")];
    if tags { head.push("Tags".into()); }
    if notes { head.push("Note".into()); }
    let mut text = head.iter().map(|h| text_cell(h).0).collect::<Vec<_>>().join(",");
    text.push_str("\r\n");
    let mut guarded = false;
    let mut rows = 0;
    for b in ids.iter().filter_map(|id| d.bill(*id)) {
        let category = d.category(b.category).map_or_else(|| "Unknown category".to_owned(), |c| c.name.clone());
        let mut cells = vec![b.date.iso()];
        for t in [b.payee.clone(), category] {
            let (c, g) = text_cell(&t);
            guarded |= g;
            cells.push(c);
        }
        cells.push(amount(b.amount));
        if tags {
            let (c, g) = text_cell(&b.tags.join(", "));
            guarded |= g;
            cells.push(c);
        }
        if notes {
            let (c, g) = text_cell(&b.note);
            guarded |= g;
            cells.push(c);
        }
        text.push_str(&cells.join(","));
        text.push_str("\r\n");
        rows += 1;
    }
    Csv { text, guarded, rows }
}

#[cfg(test)]
#[path = "csv_tests.rs"]
mod tests;
