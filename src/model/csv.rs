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

use std::collections::HashSet;

use super::expenses::Period;
use super::Bill;
use super::CategoryId;
use super::Data;
use super::Date;
use super::Money;

/// The file and how many rows it has (whether an apostrophe was added anywhere is
/// [`bills_preview_summary`] / [`balances_guarded`], asked without building the file).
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

/// One sample row for the Export CSV preview (either a whole bill or one split part).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BillsPreviewRow {
    pub bill: usize,
    pub category: CategoryId,
    pub amount: Money,
}

/// Summary of matching bills for the Export CSV preview, computed in one pass without sorting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillsPreviewSummary {
    /// Distinct bills matched.
    pub count: usize,
    /// CSV rows that will be written (a split bill writes one row per matching category part).
    pub row_count: usize,
    /// Whether any matched bill is split across categories.
    pub has_splits: bool,
    pub total: Money,
    /// First three newest CSV rows (same order as export).
    pub sample: Vec<BillsPreviewRow>,
    pub guarded_base: bool,
    pub guarded_tags: bool,
    pub guarded_notes: bool,
}

/// Whether `tags.join(", ")` would need a formula guard, without allocating a joined string.
pub fn tags_need_guard(tags: &[String]) -> bool {
    tags.first().is_some_and(|first| needs_guard(first))
}

/// Computes preview count, total, top-3 newest rows and guard flags in one linear pass.
pub fn bills_preview_summary(
    d: &Data,
    p: Period,
    scope: super::expenses::Scope,
    category: Option<CategoryId>,
    search: &str,
    keep: impl Fn(&Bill) -> bool,
) -> BillsPreviewSummary {
    let query = search.trim().to_lowercase();
    let symbol = if query.is_empty() { String::new() } else { d.symbol().to_lowercase() };
    let utilities: Option<HashSet<CategoryId>> = (scope == super::expenses::Scope::Utilities)
        .then(|| d.categories.iter().filter(|c| c.utility).map(|c| c.id).collect());
    if let Some(u) = &utilities
        && category.is_some_and(|c| !u.contains(&c))
    {
        return BillsPreviewSummary {
            count: 0, row_count: 0, has_splits: false, total: Money::ZERO,
            sample: Vec::new(), guarded_base: false, guarded_tags: false, guarded_notes: false,
        };
    }
    let guarded_cats: HashSet<CategoryId> =
        d.categories.iter().filter(|c| needs_guard(&c.name)).map(|c| c.id).collect();

    let mut count = 0usize;
    let mut row_count = 0usize;
    let mut has_splits = false;
    let mut total = Money::ZERO;
    let mut top: Vec<(Date, super::BillId, usize)> = Vec::with_capacity(4);
    let (mut guarded_base, mut guarded_tags, mut guarded_notes) = (false, false, false);

    for (i, b) in d.bills.iter().enumerate() {
        if !p.contains(b.date)
            || utilities.as_ref().is_some_and(|u| !b.has_utility(u))
            || category.is_some_and(|c| !b.has_category(c))
            || !keep(b)
        {
            continue;
        }
        if !query.is_empty()
            && !(b.payee.to_lowercase().contains(&query)
                || b.note.to_lowercase().contains(&query)
                || b.tags.iter().any(|t| t.to_lowercase().contains(&query))
                || b.parts().any(|(c, a)| {
                    d.category(c).is_some_and(|cat| cat.name.to_lowercase().contains(&query))
                        || a.format_plain().contains(&query)
                        || a.format_unmasked(&symbol).contains(&query)
                })
                || utilities.as_ref().and_then(|u| b.utility_amount_opt(u)).is_some_and(|m| {
                    m.format_plain().contains(&query) || m.format_unmasked(&symbol).contains(&query)
                })
                || b.amount.format_plain().contains(&query)
                || b.amount.format_unmasked(&symbol).contains(&query)
                || b.date.short().to_lowercase().contains(&query))
        {
            continue;
        }
        count += 1;
        if b.is_split() {
            has_splits = true;
        }
        for (cat, amt) in b.parts() {
            if utilities.as_ref().is_some_and(|u| !u.contains(&cat))
                || category.is_some_and(|c| cat != c)
            {
                continue;
            }
            row_count += 1;
            total += amt;
            if !guarded_base && (needs_guard(&b.payee) || guarded_cats.contains(&cat)) {
                guarded_base = true;
            }
        }
        if !guarded_tags && tags_need_guard(&b.tags) {
            guarded_tags = true;
        }
        if !guarded_notes && needs_guard(&b.note) {
            guarded_notes = true;
        }
        let key = (b.date, b.id, i);
        if top.len() < 3 || (key.0, key.1) > (top[top.len() - 1].0, top[top.len() - 1].1) {
            top.push(key);
            top.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
            top.truncate(3);
        }
    }

    let mut sample = Vec::with_capacity(3);
    for (_, _, idx) in top {
        let b = &d.bills[idx];
        for (cat, amt) in b.parts() {
            if utilities.as_ref().is_some_and(|u| !u.contains(&cat))
                || category.is_some_and(|c| cat != c)
            {
                continue;
            }
            sample.push(BillsPreviewRow { bill: idx, category: cat, amount: amt });
            if sample.len() == 3 {
                break;
            }
        }
        if sample.len() == 3 {
            break;
        }
    }

    BillsPreviewSummary {
        count,
        row_count,
        has_splits,
        total,
        sample,
        guarded_base,
        guarded_tags,
        guarded_notes,
    }
}

/// Whether any text cell of the selected balances would be guarded (without building the file).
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

/// The selected bills in preview order as a file, emitting one row per category part matching
/// `scope` and `category` (an ordinary bill writes one row).
pub fn bills(
    d: &Data,
    bills: &[&Bill],
    scope: super::expenses::Scope,
    category: Option<CategoryId>,
    tags: bool,
    notes: bool,
) -> Csv {
    let utilities: Option<HashSet<CategoryId>> = (scope == super::expenses::Scope::Utilities)
        .then(|| d.categories.iter().filter(|c| c.utility).map(|c| c.id).collect());
    let code = d.currency().map_or("", |c| c.code);
    let mut head = vec!["Date".to_owned(), "Payee".to_owned(), "Category".to_owned(), format!("Amount ({code})")];
    if tags { head.push("Tags".into()); }
    if notes { head.push("Note".into()); }
    let mut text = head.iter().map(|h| text_cell(h).0).collect::<Vec<_>>().join(",");
    text.push_str("\r\n");
    let mut rows = 0usize;
    for b in bills {
        for (cat, amt) in b.parts() {
            if utilities.as_ref().is_some_and(|u| !u.contains(&cat))
                || category.is_some_and(|c| cat != c)
            {
                continue;
            }
            let cat_name = d.category(cat).map_or_else(|| "Unknown category".to_owned(), |c| c.name.clone());
            let mut cells = vec![b.date.iso()];
            for t in [b.payee.clone(), cat_name] {
                cells.push(text_cell(&t).0);
            }
            cells.push(amount(amt));
            if tags {
                cells.push(text_cell(&b.tags.join(", ")).0);
            }
            if notes {
                cells.push(text_cell(&b.note).0);
            }
            text.push_str(&cells.join(","));
            text.push_str("\r\n");
            rows += 1;
        }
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
