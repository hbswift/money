//! Export receipts (issue #59): what the exported files are called, and the CSV list beside
//! them. Pure; `receipts::export` and the store write them.
//!
//! - A file is `<date> <payee> <amount>.<ending>`: `2026-03-14 Riverside Clinic $216.04.pdf`.
//!   The amount is what the Receipts tab counted for the bill. Two files that would share a
//!   name, or a file already in the folder, are numbered (`… 2.pdf`).
//! - The list has one row per bill, newest first, those without a receipt included, under
//!   `model::csv`'s contract (quoting, the formula guard, plain amounts).

use super::Attachment;
use super::Data;
use super::Date;
use super::Money;
use super::attachments::ReceiptRow;
use super::csv;

/// The longest a payee is in a file's name, in characters, and in bytes with the amount beside
/// it: a name can have 255 of those.
const PAYEE_MAX: usize = 80;
const PAYEE_BYTES: usize = 150;
const AMOUNT_BYTES: usize = 60;

/// One bill to export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub date: Date,
    pub payee: String,
    pub category: String,
    /// What was counted, and the whole bill's amount.
    pub counted: Money,
    pub whole: Money,
    pub tags: Vec<String>,
    pub files: Vec<Attachment>,
    /// What each of its files is called, without the ending.
    pub stem: String,
}

/// What came of one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It is in the folder under this name.
    Saved(String),
    Missing,
    /// It is there and can't be used (damaged, or not readable).
    Unusable,
}

/// `payee` as part of a file's name on a Mac, at most `bytes` long.
fn clean(payee: &str, bytes: usize) -> String {
    let text: String = payee.chars().map(|c| if c.is_control() || matches!(c, '/' | ':' | '\\') { ' ' } else { c }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").char_indices().take(PAYEE_MAX).take_while(|(at, c)| at + c.len_utf8() <= bytes).map(|(_, c)| c).collect::<String>().trim_end().to_owned()
}

/// `name`, or with a number before its ending from the second try on.
pub fn numbered(stem: &str, ending: &str, n: u32) -> String {
    if n < 2 { format!("{stem}.{ending}") } else { format!("{stem} {n}.{ending}") }
}

/// The bills of `rows` as they are exported.
pub fn rows(d: &Data, rows: &[ReceiptRow]) -> Vec<Row> {
    rows.iter()
        .filter_map(|r| d.bills.get(r.at).map(|b| (r, b)))
        .map(|(r, b)| {
            let payee = clean(&b.payee, PAYEE_BYTES);
            let who = if payee.is_empty() { "No payee" } else { &payee };
            let sign = if r.counted.is_negative() { "-" } else { "" };
            // (The symbol is the person's own, and can hold a slash.)
            let amount = clean(&Money::from_cents(r.counted.cents().saturating_abs()).format_unmasked(d.symbol()), AMOUNT_BYTES);
            let category = b.parts().map(|(c, _)| d.category(c).map_or("Unknown category", |c| &c.name)).collect::<Vec<_>>().join(", ");
            Row {
                date: b.date,
                payee: b.payee.clone(),
                category,
                counted: r.counted,
                whole: b.amount,
                tags: b.tags.clone(),
                files: b.files.clone(),
                stem: format!("{} {who} {sign}{amount}", b.date.iso()),
            }
        })
        .collect()
}

/// The list: `outcomes` are each row's files', in order.
pub fn list(rows: &[Row], outcomes: &[Vec<Outcome>], code: &str) -> String {
    // A split bill under a category filter counts its part; the whole amount is told apart
    // only when some bill needs it.
    let split = rows.iter().any(|r| r.counted != r.whole);
    let mut text = format!("Date,Payee,Category,Amount ({code}),");
    if split {
        text.push_str(&format!("Whole bill ({code}),"));
    }
    text.push_str("Tags,Receipt,Files\r\n");
    for (r, files) in rows.iter().zip(outcomes) {
        let saved: Vec<&str> = files.iter().filter_map(|o| if let Outcome::Saved(n) = o { Some(n.as_str()) } else { None }).collect();
        let lost = files.iter().filter(|o| **o == Outcome::Missing).count();
        let status = match (files.len(), saved.len()) {
            (0, _) => "No receipt".to_owned(),
            (n, s) if n == s => "Saved".to_owned(),
            (n, 0) if lost == n => "Missing file".to_owned(),
            (_, 0) => "File can\u{2019}t be read".to_owned(),
            (n, s) => format!("{s} of {n} files saved"),
        };
        let cell = |s: &str| csv::text_cell(s).0;
        let mut cells = vec![r.date.iso(), cell(&r.payee), cell(&r.category), csv::amount(r.counted)];
        if split {
            cells.push(csv::amount(r.whole));
        }
        cells.extend([cell(&r.tags.join(", ")), status, cell(&saved.join("; "))]);
        text.push_str(&cells.join(","));
        text.push_str("\r\n");
    }
    text
}

#[cfg(test)]
#[path = "receipt_export_tests.rs"]
mod tests;
