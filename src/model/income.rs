//! Income and cash flow (B2): money that arrived, recorded one receipt at a time, against the
//! bills logged, month by month.
//!
//! - **I** is the sum of saved receipts by receipt date (positive net amounts: what arrived
//!   after deductions). Nothing else is income: not Pay, not a balance that rose.
//! - **S** is every signed bill by its date, exactly once (a refund subtracts), including a
//!   mortgage or loan paid in full. **D** is the subset of S whose bills say which debt they
//!   pay; it is already inside S and never added again.
//! - **Kept = I − S** and the **savings rate = 100 × Kept ÷ I**, both from cents, the rate
//!   rounded once to a tenth of a point, ties to even. With no income there is no rate. A
//!   month with a known loan gap (a due loan payment with no bill linked to it) withholds
//!   both, and so does any period containing it.
//!
//! Worked example (the design's household, 2026 through Nov 20): 34 receipts $112,130.98; 232
//! bills $59,603.37, of which 33 linked to loans $38,170.00; kept $52,527.61; rate
//! 52,527.61 ÷ 112,130.98 = 46.845…%, so 46.8%. November 1–20: one receipt $2,842.81 less 17
//! bills $4,733.20 is −$1,890.39, −66.497…%, so −66.5%.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::expenses::Period;
use super::{Data, Date, Money, ReceiptId};

/// One amount that arrived (a paycheck after deductions, a deposit).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    pub id: ReceiptId,
    pub date: Date,
    /// Positive.
    pub amount: Money,
    /// Who or what it came from ("Alex", "Rental"); blank reads "Income".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Set when this entry was recorded automatically from an income schedule.
    /// Survives editing, stopping, renaming or deleting the schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_origin: Option<super::schedules::ScheduledOrigin>,
}

/// How an entered receipt collides with an existing entry on the same date and source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuplicateMatch {
    /// Existing manual entry with the same date, normalized source and exact amount.
    ManualExact(ReceiptId),
    /// Existing scheduled entry with the same date, normalized source and exact amount (95).
    ScheduledExact(ReceiptId),
    /// Same date and normalized nonempty source, different amount, at least one scheduled (121).
    ScheduledDifferent {
        id: ReceiptId,
        existing_amount: Money,
        existing_is_scheduled: bool,
    },
}

impl Receipt {
    /// The source as shown: "Income" when none was given.
    pub fn source_label(&self) -> &str {
        if self.source.trim().is_empty() { "Income" } else { self.source.trim() }
    }
}

/// What a receipt form produces.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceiptInput {
    pub date: Date,
    pub amount: Money,
    pub source: String,
    pub note: String,
}

/// One month's (or a period's) cash flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    /// Receipts' sum.
    pub income: Money,
    pub receipts: usize,
    /// Every bill once, signed.
    pub spent: Money,
    pub bills: usize,
    /// The linked (debt-paying) bills inside `spent`.
    pub linked: Money,
    pub linked_bills: usize,
}

impl Flow {
    /// Income less spending, when there is income to keep it from.
    pub fn kept(&self) -> Option<Money> {
        (self.receipts > 0 && self.income > Money::ZERO).then(|| self.income - self.spent)
    }

    /// The savings rate in tenths of a percent (`468` = 46.8%), rounded once, ties to even.
    pub fn rate_tenths(&self) -> Option<i64> {
        let kept = self.kept()?;
        Some(rate_tenths(kept, self.income))
    }

    /// Spent as a month's row shows it: nothing (a dash) in a month with neither a receipt
    /// nor a bill, the four dashes of B2; a recorded zero otherwise.
    pub fn spent_shown(&self) -> Option<Money> {
        (self.receipts > 0 || self.bills > 0).then_some(self.spent)
    }

    pub fn add(&mut self, other: &Flow) {
        self.income += other.income;
        self.receipts += other.receipts;
        self.spent += other.spent;
        self.bills += other.bills;
        self.linked += other.linked;
        self.linked_bills += other.linked_bills;
    }
}

/// 1000 × `kept` ÷ `income` (tenths of a percent), rounded to the nearest, ties to even.
pub fn rate_tenths(kept: Money, income: Money) -> i64 {
    let (n, d) = (i128::from(kept.cents()) * 1000, i128::from(income.cents()));
    if d == 0 {
        return 0;
    }
    let q = n.div_euclid(d);
    let r = n.rem_euclid(d);
    // r / d compared with one half, ties to the even quotient.
    let twice = 2 * r;
    let up = twice > d || (twice == d && q % 2 != 0);
    (q + i128::from(up)) as i64
}

/// `46.8%` / `−66.5%` (a rounded zero has no minus).
pub fn rate_words(tenths: i64) -> String {
    let sign = if tenths < 0 { "\u{2212}" } else { "" };
    let t = tenths.abs();
    format!("{sign}{}.{}%", t / 10, t % 10)
}

impl Data {
    /// The receipt `id`.
    pub fn receipt(&self, id: ReceiptId) -> Option<&Receipt> {
        self.receipts.iter().find(|r| r.id == id)
    }

    /// Records a manual receipt. Returns its id.
    pub fn add_receipt(&mut self, input: ReceiptInput) -> ReceiptId {
        let id = ReceiptId(self.new_id());
        self.receipts.push(Receipt {
            id,
            date: input.date,
            amount: input.amount,
            source: input.source.trim().to_owned(),
            note: input.note.trim().to_owned(),
            scheduled_origin: None,
        });
        id
    }

    /// Records a receipt created from an income schedule, preserving its immutable origin.
    pub fn add_scheduled_receipt(&mut self, input: ReceiptInput, origin: super::schedules::ScheduledOrigin) -> ReceiptId {
        let id = ReceiptId(self.new_id());
        self.receipts.push(Receipt {
            id,
            date: input.date,
            amount: input.amount,
            source: input.source.trim().to_owned(),
            note: input.note.trim().to_owned(),
            scheduled_origin: Some(origin),
        });
        id
    }

    pub fn update_receipt(&mut self, id: ReceiptId, input: ReceiptInput) -> bool {
        let Some(r) = self.receipts.iter_mut().find(|r| r.id == id) else { return false };
        let origin = r.scheduled_origin;
        *r = Receipt {
            id,
            date: input.date,
            amount: input.amount,
            source: input.source.trim().to_owned(),
            note: input.note.trim().to_owned(),
            scheduled_origin: origin,
        };
        true
    }

    pub fn delete_receipt(&mut self, id: ReceiptId) -> bool {
        let before = self.receipts.len();
        self.receipts.retain(|r| r.id != id);
        self.receipts.len() != before
    }

    /// The cash flow over `period` (inclusive dates).
    pub fn flow(&self, period: Period) -> Flow {
        let mut f = Flow::default();
        for r in self.receipts.iter().filter(|r| period.contains(r.date)) {
            f.income += r.amount;
            f.receipts += 1;
        }
        for b in self.bills.iter().filter(|b| period.contains(b.date)) {
            f.spent += b.amount;
            f.bills += 1;
            if b.debt.is_some() {
                f.linked += b.amount;
                f.linked_bills += 1;
            }
        }
        f
    }

    /// The cash flow for every month bucket of `period` (oldest first) and the period's total,
    /// computed in a single pass over receipts and bills.
    pub fn monthly_flows(&self, period: Period) -> (Vec<(Period, Flow)>, Flow) {
        let mut total = Flow::default();
        if period.to < period.from {
            return (Vec::new(), total);
        }
        let mut rows: Vec<(Period, Flow)> =
            super::periods::buckets(period).into_iter().map(|b| (b.period(), Flow::default())).collect();
        let Some((first_p, _)) = rows.first() else { return (rows, total) };
        let (y0, m0, n) = (first_p.from.year(), first_p.from.month() as i32, rows.len());
        let idx = |d: Date| -> Option<usize> {
            let i = (d.year() - y0) * 12 + (d.month() as i32 - m0);
            usize::try_from(i).ok().filter(|&k| k < n)
        };
        for r in &self.receipts {
            if !period.contains(r.date) {
                continue;
            }
            total.income += r.amount;
            total.receipts += 1;
            if let Some(i) = idx(r.date) {
                rows[i].1.income += r.amount;
                rows[i].1.receipts += 1;
            }
        }
        for b in &self.bills {
            if !period.contains(b.date) {
                continue;
            }
            total.spent += b.amount;
            total.bills += 1;
            if b.debt.is_some() {
                total.linked += b.amount;
                total.linked_bills += 1;
            }
            if let Some(i) = idx(b.date) {
                let f = &mut rows[i].1;
                f.spent += b.amount;
                f.bills += 1;
                if b.debt.is_some() {
                    f.linked += b.amount;
                    f.linked_bills += 1;
                }
            }
        }
        (rows, total)
    }

    /// Receipts in `period`, newest first (same day: latest entered first).
    pub fn receipts_in(&self, period: Period) -> Vec<&Receipt> {
        let mut v: Vec<&Receipt> = self.receipts.iter().filter(|r| period.contains(r.date)).collect();
        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
        v
    }

    /// The two most recent distinct source / amount / note combinations, newest first (Use a
    /// recent entry).
    pub fn recent_receipts(&self) -> Vec<&Receipt> {
        let newer = |a: &&Receipt, b: &&Receipt| a.date.cmp(&b.date).then(a.id.cmp(&b.id));
        let Some(first) = self.receipts.iter().max_by(newer) else {
            return Vec::new();
        };
        let second = self
            .receipts
            .iter()
            .filter(|r| r.source_label() != first.source_label() || r.amount != first.amount || r.note != first.note)
            .max_by(newer);
        match second {
            Some(s) => vec![first, s],
            None => vec![first],
        }
    }

    /// Another receipt (not `except`) with the same source, amount and date.
    pub fn duplicate_receipt(&self, input: &ReceiptInput, except: Option<ReceiptId>) -> Option<&Receipt> {
        let key = super::payees::key(&input.source);
        self.receipts.iter().find(|r| Some(r.id) != except && r.date == input.date && r.amount == input.amount && super::payees::key(&r.source) == key)
    }

    /// Checks for a same-day, same-source collision when saving a receipt: exact match
    /// (distinguishing scheduled vs manual, window 95), or different amount when at least one
    /// entry is from a schedule (window 121). Manual-to-manual keeps exact-only matching.
    pub fn check_receipt_duplicate(&self, input: &ReceiptInput, except: Option<ReceiptId>) -> Option<DuplicateMatch> {
        let key = super::payees::key(&input.source);
        let editing_scheduled = except.and_then(|id| self.receipt(id)).is_some_and(|r| r.scheduled_origin.is_some());
        let mut manual_exact: Option<ReceiptId> = None;
        let mut different: Option<DuplicateMatch> = None;
        for r in &self.receipts {
            if Some(r.id) == except || r.date != input.date || super::payees::key(&r.source) != key {
                continue;
            }
            if r.amount == input.amount {
                if r.scheduled_origin.is_some() {
                    return Some(DuplicateMatch::ScheduledExact(r.id));
                }
                manual_exact.get_or_insert(r.id);
            } else if !key.is_empty() && (r.scheduled_origin.is_some() || editing_scheduled) && different.is_none() {
                different = Some(DuplicateMatch::ScheduledDifferent {
                    id: r.id,
                    existing_amount: r.amount,
                    existing_is_scheduled: r.scheduled_origin.is_some(),
                });
            }
        }
        manual_exact.map(DuplicateMatch::ManualExact).or(different)
    }

    /// All receipts on `date` with the same normalized nonempty `source`.
    pub fn matching_receipts_on(&self, date: Date, source: &str) -> Vec<&Receipt> {
        let key = super::payees::key(source);
        if key.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<&Receipt> = self.receipts.iter()
            .filter(|r| r.date == date && super::payees::key(&r.source) == key)
            .collect();
        out.sort_by_key(|a| a.id);
        out
    }

    /// Source suggestions for schedules (receipt sources plus schedule sources, most recent
    /// first, six at most; none for blank or an exact match).
    pub fn schedule_source_suggestions(&self, typed: &str) -> Vec<String> {
        let key = super::payees::key(typed);
        if key.is_empty() {
            return Vec::new();
        }
        let mut all = self.receipt_sources();
        for sc in &self.income_schedules {
            let s = sc.source.trim();
            if !s.is_empty() && !all.iter().any(|x| super::payees::key(x) == super::payees::key(s)) {
                all.push(s.to_owned());
            }
        }
        if all.iter().any(|s| super::payees::key(s) == key) {
            return Vec::new();
        }
        all.into_iter().filter(|s| super::payees::key(s).starts_with(&key)).take(6).collect()
    }

    /// Add income's suggestions for `typed` (B2, Entry and editing 5): the sources whose key
    /// starts with what is typed, the most recent first, six at most; none for nothing typed,
    /// nor once what is typed is a source exactly.
    pub fn source_suggestions(&self, typed: &str) -> Vec<String> {
        let sources = self.receipt_sources_keyed();
        source_suggestions_from(&sources, typed)
    }

    /// One spelling per source, most recent first. Later entries win ties on a date.
    pub fn receipt_sources(&self) -> Vec<String> {
        self.receipt_sources_keyed().into_iter().map(|(_, s)| s).collect()
    }

    /// `(normalized_key, display_spelling)` per source, most recent first.
    pub fn receipt_sources_keyed(&self) -> Vec<(String, String)> {
        let mut newest: HashMap<String, (Date, ReceiptId, &str)> = HashMap::new();
        for r in &self.receipts {
            let trimmed = r.source.trim();
            if trimmed.is_empty() {
                continue;
            }
            let k = super::payees::key(trimmed);
            match newest.get_mut(&k) {
                Some(entry) => {
                    if (r.date, r.id) > (entry.0, entry.1) {
                        *entry = (r.date, r.id, trimmed);
                    }
                }
                None => {
                    newest.insert(k, (r.date, r.id, trimmed));
                }
            }
        }
        let mut list: Vec<(Date, ReceiptId, String, String)> = newest
            .into_iter()
            .map(|(k, (d, id, s))| (d, id, k, s.to_owned()))
            .collect();
        list.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        list.into_iter().map(|(_, _, k, s)| (k, s)).collect()
    }
}

/// Filters pre-keyed `(normalized_key, display)` receipt sources for `typed`.
pub fn source_suggestions_from(sources: &[(String, String)], typed: &str) -> Vec<String> {
    let key = super::payees::key(typed);
    if key.is_empty() || sources.iter().any(|(k, _)| k == &key) {
        return Vec::new();
    }
    sources
        .iter()
        .filter(|(k, _)| k.starts_with(&key))
        .take(6)
        .map(|(_, s)| s.clone())
        .collect()
}

#[cfg(test)]
#[path = "income_tests.rs"]
mod tests;
