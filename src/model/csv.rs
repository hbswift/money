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
//!
//! Snapshots: `Date, Account, Kind, Balance ({code})`, then `Snapshot note` when asked for;
//! one row per recorded balance, newest snapshot first, accounts in the book's order within
//! a date (archived ones included). Kind is `Asset` or `Debt`; a debt's cell is what was
//! owed, so a credit is negative. Nothing is invented for a balance that wasn't recorded.

use super::expenses::Period;
use super::{BillId, Data, Date, Money};

/// The file and how many rows it has (whether an apostrophe was added anywhere is
/// [`bills_guarded`] / [`balances_guarded`], asked without building the file).
pub struct Csv {
    pub text: String,
    pub rows: usize,
}

/// A plain amount: `-120.00`, `2.99`.
pub fn amount(m: Money) -> String {
    let c = m.cents();
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

/// Whether a spreadsheet could take `s` for a formula: its first character that isn't
/// whitespace of any kind (a space, a tab, a no-break space…) is `=`, `+`, `-` or `@`, or it
/// begins with a tab, CR or LF.
pub fn needs_guard(s: &str) -> bool {
    matches!(s.trim_start().chars().next(), Some('=' | '+' | '-' | '@')) || s.starts_with(['\t', '\r', '\n'])
}

/// The cell's text as the file holds it, before quoting: with its leading apostrophe when
/// guarded (what the preview shows).
pub fn guarded(s: &str) -> String {
    if needs_guard(s) { format!("'{s}") } else { s.to_owned() }
}

/// Whether any text cell of the bills `ids` would be guarded (without building the file).
pub fn bills_guarded(d: &Data, ids: &[BillId], tags: bool, notes: bool) -> bool {
    ids.iter().filter_map(|id| d.bill(*id)).any(|b| {
        needs_guard(&b.payee)
            || d.category(b.category).is_some_and(|c| needs_guard(&c.name))
            || (tags && needs_guard(&b.tags.join(", ")))
            || (notes && needs_guard(&b.note))
    })
}

/// [`bills_guarded`] for balances.
pub fn balances_guarded(rows: &[BalanceRow], notes: bool) -> bool {
    rows.iter().any(|r| needs_guard(&r.account) || (notes && needs_guard(&r.note)))
}

/// A text cell, guarded and quoted as the contract says. Returns whether it was guarded.
pub fn text_cell(s: &str) -> (String, bool) {
    let guard = needs_guard(s);
    let mut v = guarded(s);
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
    let mut rows = 0;
    for b in ids.iter().filter_map(|id| d.bill(*id)) {
        let category = d.category(b.category).map_or_else(|| "Unknown category".to_owned(), |c| c.name.clone());
        let mut cells = vec![b.date.iso()];
        for t in [b.payee.clone(), category] {
            let c = text_cell(&t).0;
            cells.push(c);
        }
        cells.push(amount(b.amount));
        if tags {
            let c = text_cell(&b.tags.join(", ")).0;
            cells.push(c);
        }
        if notes {
            let c = text_cell(&b.note).0;
            cells.push(c);
        }
        text.push_str(&cells.join(","));
        text.push_str("\r\n");
        rows += 1;
    }
    Csv { text, rows }
}

/// One recorded balance as the CSV has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalanceRow {
    pub date: Date,
    pub account: String,
    pub debt: bool,
    pub amount: Money,
    pub note: String,
}

impl BalanceRow {
    pub fn kind(&self) -> &'static str {
        if self.debt { "Debt" } else { "Asset" }
    }
}

/// Every balance recorded on a date in `span`, in the file's order.
pub fn balance_rows(d: &Data, span: Period) -> Vec<BalanceRow> {
    let mut out = Vec::new();
    for s in d.snapshots.iter().rev().filter(|s| s.date >= span.from && s.date <= span.to) {
        for a in &d.accounts {
            if let Some(b) = s.balances.iter().find(|b| b.account == a.id) {
                out.push(BalanceRow { date: s.date, account: a.name.clone(), debt: a.is_liability(), amount: b.amount, note: s.note.clone() });
            }
        }
    }
    out
}

/// How many snapshot dates the rows come from.
pub fn snapshot_count(rows: &[BalanceRow]) -> usize {
    let mut n = 0;
    let mut last = None;
    for r in rows {
        if last != Some(r.date) {
            n += 1;
            last = Some(r.date);
        }
    }
    n
}

/// The preview's three rows: the first two assets and the first debt on the latest date,
/// spare places filled with the next rows, all in the file's order.
pub fn balance_sample(rows: &[BalanceRow]) -> Vec<usize> {
    let Some(first) = rows.first() else { return Vec::new() };
    let latest: Vec<usize> = (0..rows.len()).take_while(|i| rows[*i].date == first.date).collect();
    let mut picked: Vec<usize> = latest.iter().copied().filter(|i| !rows[*i].debt).take(2).collect();
    picked.extend(latest.iter().copied().filter(|i| rows[*i].debt).take(1));
    for i in 0..rows.len() {
        if picked.len() >= 3 {
            break;
        }
        if !picked.contains(&i) {
            picked.push(i);
        }
    }
    picked.sort_unstable();
    picked
}

/// The balances as a file.
pub fn balances(d: &Data, rows: &[BalanceRow], notes: bool) -> Csv {
    let code = d.currency().map_or("", |c| c.code);
    let mut head = vec!["Date".to_owned(), "Account".to_owned(), "Kind".to_owned(), format!("Balance ({code})")];
    if notes { head.push("Snapshot note".into()); }
    let mut text = head.iter().map(|h| text_cell(h).0).collect::<Vec<_>>().join(",");
    text.push_str("\r\n");
    for r in rows {
        let account = text_cell(&r.account).0;
        let mut cells = vec![r.date.iso(), account, r.kind().to_owned(), amount(r.amount)];
        if notes {
            let c = text_cell(&r.note).0;
            cells.push(c);
        }
        text.push_str(&cells.join(","));
        text.push_str("\r\n");
    }
    Csv { text, rows: rows.len() }
}

#[cfg(test)]
#[path = "csv_tests.rs"]
mod tests;
