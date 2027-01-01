//! Spending by payee (B9): the selected bills grouped by who was paid, read-only (no payee
//! record is saved).
//!
//! - **Grouping key:** the payee trimmed, inner white space collapsed to one space, compared
//!   ignoring case (` Costco `, `COSTCO` and `Costco` are one payee; `Costco Gas` is
//!   another). A blank payee is its own "No payee" group. The label is the most recent bill's
//!   tidy spelling, and its category gives the badge.
//! - **Spent** is the signed sum (refunds subtract); **Bills** counts every bill once;
//!   **Last bill** is the latest date; **Share** = 100 × spent ÷ the selection's total (one
//!   decimal), only when that total is positive.
//! - **Change** is the payee's matched current sum less its matched prior sum (the period's
//!   comparison windows, never the payee's own first bill); none when the payee has no
//!   earlier bill at all.
//!
//! Worked example (the household, 2026): Costco $2,155.75 of $59,603.37 is 3.6%; its prior
//! $1,741.09 gives +$414.66.

use std::collections::HashMap;

use super::expenses::{Bill, Period};
use super::{CategoryId, Date, Money};

/// The grouping key of a payee: trimmed, inner space collapsed, case folded ("" for none).
pub fn key(payee: &str) -> String {
    let mut out = String::with_capacity(payee.len());
    for word in payee.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        if word.is_ascii() {
            for b in word.bytes() {
                out.push(b.to_ascii_lowercase() as char);
            }
        } else {
            for c in word.chars().flat_map(char::to_lowercase) {
                match c {
                    '\u{df}' | '\u{1e9e}' => out.push_str("ss"),
                    '\u{3c2}' => out.push('\u{3c3}'),
                    '\u{17f}' => out.push('s'),
                    '\u{fb00}' => out.push_str("ff"),
                    '\u{fb01}' => out.push_str("fi"),
                    '\u{fb02}' => out.push_str("fl"),
                    '\u{fb03}' => out.push_str("ffi"),
                    '\u{fb04}' => out.push_str("ffl"),
                    '\u{fb05}' | '\u{fb06}' => out.push_str("st"),
                    c => out.push(c),
                }
            }
        }
    }
    out
}

/// A payee's label: "No payee" for none; a typed "No payee" is "No payee (named)" when
/// unnamed bills are also listed, so the two are told apart (B9 grouping 1).
pub fn label(tidy_name: &str, key: &str, unnamed_too: bool) -> String {
    if key.is_empty() {
        "No payee".to_owned()
    } else if unnamed_too && key == "no payee" {
        "No payee (named)".to_owned()
    } else {
        tidy_name.to_owned()
    }
}

/// The tidy spelling of a payee (trimmed, inner space collapsed).
pub fn tidy(payee: &str) -> String {
    let mut out = String::with_capacity(payee.len());
    for word in payee.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// One payee's line.
#[derive(Clone, Debug, PartialEq)]
pub struct PayeeRow {
    /// The grouping key ("" for bills with no payee).
    pub key: String,
    /// What the row says: the latest bill's spelling, or "No payee".
    pub label: String,
    /// The latest bill's category (its badge).
    pub category: CategoryId,
    pub bills: usize,
    pub spent: Money,
    pub last: Date,
    /// Matched current less matched prior; `None` with no earlier bill for this payee.
    pub change: Option<Money>,
}

/// The ranking over a selection.
#[derive(Clone, Debug, PartialEq)]
pub struct Payees {
    pub rows: Vec<PayeeRow>,
    pub total: Money,
    pub bills: usize,
    /// The whole populations' matched change (prior-only payees included).
    pub change: Option<Money>,
}

impl Payees {
    /// The share of spending, in tenths of a percent, when the total is positive.
    pub fn share_tenths(&self, spent: Money) -> Option<i64> {
        (self.total > Money::ZERO).then(|| super::income::rate_tenths(spent, self.total))
    }

    /// The largest positive payee total (the magnitude bars' scale).
    pub fn max_spent(&self) -> Money {
        self.rows.iter().map(|r| r.spent).filter(|m| *m > Money::ZERO).max().unwrap_or(Money::ZERO)
    }
}

/// Groups `bills` (the selection, already filtered) by payee, high to low spending (ties by
/// label, then key). `matched` is the selection's comparison: the current matched window and
/// the prior bills over the prior window (`None`: nothing to compare).
#[cfg(test)]
pub fn rank<'a>(bills: impl IntoIterator<Item = &'a Bill>, matched: Option<(Period, &[&'a Bill])>) -> Payees {
    rank_with(bills, matched, |b| b.amount)
}

/// Like [`rank`], using `amount_of(b)` for each bill (the full bill amount under All spending,
/// or only the matching category/utility part when filtered to a category or Utilities only).
pub fn rank_with<'a>(
    bills: impl IntoIterator<Item = &'a Bill>,
    matched: Option<(Period, &[&'a Bill])>,
    amount_of: impl Fn(&Bill) -> Money,
) -> Payees {
    let mut groups: HashMap<String, (PayeeRow, BillTie)> = HashMap::new();
    let mut total = Money::ZERO;
    let mut count = 0;
    let mut current_matched: HashMap<String, Money> = HashMap::new();
    let mut current_total = Money::ZERO;
    let bills: Vec<&Bill> = bills.into_iter().collect();
    let unnamed = bills.iter().any(|b| key(&b.payee).is_empty());
    for b in bills {
        let amt = amount_of(b);
        let k = key(&b.payee);
        total += amt;
        count += 1;
        if let Some((window, _)) = matched
            && window.contains(b.date)
        {
            *current_matched.entry(k.clone()).or_default() += amt;
            current_total += amt;
        }
        let tie = BillTie { date: b.date, id: b.id.0 };
        let label = label(&tidy(&b.payee), &k, unnamed);
        let e = groups.entry(k.clone()).or_insert_with(|| (PayeeRow { key: k.clone(), label: label.clone(), category: b.category, bills: 0, spent: Money::ZERO, last: b.date, change: None }, tie));
        e.0.bills += 1;
        e.0.spent += amt;
        if tie > e.1 {
            e.1 = tie;
            e.0.label = label;
            e.0.category = b.category;
        }
        if b.date > e.0.last {
            e.0.last = b.date;
        }
    }
    let mut change = None;
    if let Some((_, prior)) = matched {
        let mut prior_by: HashMap<String, Money> = HashMap::new();
        let mut prior_total = Money::ZERO;
        for b in prior {
            let amt = amount_of(b);
            *prior_by.entry(key(&b.payee)).or_default() += amt;
            prior_total += amt;
        }
        for (k, (row, _)) in groups.iter_mut() {
            if let Some(p) = prior_by.get(k) {
                row.change = Some(current_matched.get(k).copied().unwrap_or(Money::ZERO) - *p);
            }
        }
        if !prior.is_empty() {
            change = Some(current_total - prior_total);
        }
    }
    let mut rows: Vec<PayeeRow> = groups.into_values().map(|(r, _)| r).collect();
    rows.sort_by(|a, b| b.spent.cmp(&a.spent).then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase())).then_with(|| a.key.cmp(&b.key)));
    Payees { rows, total, bills: count, change }
}

/// Which of two bills is the more recent (date, then later entry).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct BillTie {
    date: Date,
    id: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_group_and_a_blank_is_its_own() {
        assert_eq!(key(" Costco "), key("COSTCO"));
        assert_eq!(key("Costco"), "costco");
        assert_ne!(key("Costco Gas"), key("Costco"));
        assert_eq!(key("  Maple   Ridge  HOA "), "maple ridge hoa");
        assert_eq!(key("   "), "");
        assert_eq!(tidy("  Maple   Ridge "), "Maple Ridge");
    }

    /// Astra minor: Unicode case folding groups `Straße` with `STRASSE`; a typed "No payee" is
    /// told apart from unnamed bills.
    #[test]
    fn folding_and_a_payee_typed_as_no_payee() {
        assert_eq!(key("  Straße  Markt "), key("STRASSE MARKT"));
        assert_eq!(key("ΟΔΟΣ"), key("οδος"));
        assert_eq!(label("No payee", "no payee", true), "No payee (named)");
        assert_eq!(label("No payee", "no payee", false), "No payee");
        assert_eq!(label("", "", true), "No payee");
    }
}
