//! Review unusual purchases (issue #38): the bills of a period that are much larger than the
//! ones before them, and the ones that may be entered twice. Worked out when the page asks;
//! only what was settled is saved ([`super::unusual_settled`]).
//!
//! - **Earlier bills only.** A bill is compared with bills dated before it, so what an old period
//!   lists doesn't change as later bills arrive. The one exception is a refund of the whole
//!   amount, which takes the bill it gives back off the list.
//! - **The payee first:** its last [`RECENT`] bills within two years, when there are [`LEAST`].
//!   Else the category: its last [`RECENT`] within a year, when there are that many. A first
//!   visit is only ever listed for its size.
//! - **Much larger:** past the median by [`TIMES`] (or [`CATEGORY_TIMES`]), and by more than
//!   those bills usually differ from it: [`SPREADS`] times their median distance. Both are
//!   measured as ratios, since a shop's amounts vary by a share of themselves. The extra has to
//!   be [`FLOOR`] of a typical bill in the book too, so a dear coffee isn't listed.
//! - **Not unusual after all:** the payee charged about as much around the same time a year or two
//!   before (winter heating, a yearly fee), or twice in two years.
//! - **A recurring charge** that went up is told apart by the subscriptions' own code
//!   ([`Data::charged_before`]) and compared with the price before.
//! - **Possible duplicates:** the same payee and amount on one day, or on two days up to
//!   [`NEAR_DAYS`] apart for an amount that payee doesn't charge often ([`Ledger::twice`]).
//! - **Left out:** refunds, zero bills and bills that pay a debt (an extra payment is made on
//!   purpose; the same one twice is still listed). A split bill is compared whole with its payee's
//!   and, having no one category, never with a category's. Its parts count in their categories.
//!
//! Worked example: $390.00 after $84, $110, $102, $99, $126 and $106 (median $104.00) is $286.00
//! more.

use std::collections::{HashMap, HashSet};

use super::csv_import::MATCH_WINDOW_DAYS;
use super::expenses::{Bill, Period};
use super::subscription_report::Charged;
use super::{BillId, CategoryId, Data, Date, Money, payees};

/// The bills compared with. A category, a looser guide, needs all of them.
pub const RECENT: usize = 8;
/// The fewest of a payee's that say anything.
pub const LEAST: usize = 4;
const TIMES: f64 = 1.5;
const CATEGORY_TIMES: f64 = 3.0;
const SPREADS: f64 = 2.5;
const FLOOR: f64 = 0.5;
/// How far apart two bills for one purchase may be dated: as far as CSV import looks.
pub const NEAR_DAYS: i64 = MATCH_WINDOW_DAYS;
/// The same amount sooner than this is a habit, or two plans, not one monthly charge.
const MONTHLY_DAYS: i64 = 20;
/// The most listed at a time.
pub const SHOWN: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Larger than the payee's own earlier bills.
    Payee,
    /// Larger than the category's: the payee has too few.
    Category(CategoryId),
    /// A charge every so many months, above its price before.
    Recurring { every: u8 },
    Twice,
}

/// A bill a suggestion was compared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Past {
    pub bill: BillId,
    pub date: Date,
    /// Its part in the category, for a comparison with one.
    pub amount: Money,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// The bill it is about, or every one of a possible duplicate, oldest first.
    pub bills: Vec<BillId>,
    /// The last one's.
    pub date: Date,
    pub amount: Money,
    pub reason: Reason,
    /// The median of `past`, or a recurring charge's price before.
    pub usual: Money,
    /// Oldest first.
    pub past: Vec<Past>,
}

impl Finding {
    /// The bill it is known by: the last one.
    pub fn bill(&self) -> BillId {
        self.bills.last().copied().unwrap_or_default()
    }

    /// What it has beyond the usual: all of a bill that may be entered twice.
    pub fn extra(&self) -> Money {
        if self.reason == Reason::Twice { self.amount } else { self.amount - self.usual }
    }
}

/// What the page shows for a period.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    /// Newest first; the ones with the most extra when there are more than [`SHOWN`].
    pub to_review: Vec<Finding>,
    /// How many more there are.
    pub more: usize,
    /// Marked Looks right, newest first.
    pub reviewed: Vec<Finding>,
    /// Bills in the period.
    pub bills: usize,
    /// How many had enough earlier bills to compare with, and how many didn't.
    pub compared: usize,
    pub uncompared: usize,
    /// Payees with a bill in the period that are hidden.
    pub hidden: usize,
}

/// One payee's or category's bill.
#[derive(Clone, Copy)]
struct Entry {
    date: Date,
    bill: BillId,
    amount: Money,
    /// In `Data::bills`.
    at: usize,
}

impl From<Entry> for Past {
    fn from(e: Entry) -> Past {
        Past { bill: e.bill, date: e.date, amount: e.amount }
    }
}

/// The part of `bills` (oldest first) dated from `from` up to, not including, `until`.
fn between(bills: &[Entry], from: Date, until: Date) -> &[Entry] {
    &bills[bills.partition_point(|b| b.date < from)..bills.partition_point(|b| b.date < until)]
}

fn last(bills: &[Entry], n: usize) -> &[Entry] {
    &bills[bills.len().saturating_sub(n)..]
}

/// The median of `cents`; 0 for none.
fn median(mut cents: Vec<i64>) -> i64 {
    cents.sort_unstable();
    let n = cents.len();
    if n == 0 {
        return 0;
    }
    (cents[(n - 1) / 2] + cents[n / 2] + 1) / 2
}

/// The median of `past` when `amount` is much larger: `times` it, and past what they vary by.
fn beyond(past: &[Entry], amount: Money, times: f64) -> Option<Money> {
    let usual = median(past.iter().map(|p| p.amount.cents()).collect());
    let log = |cents: i64| (cents.max(1) as f64).ln();
    let mut off: Vec<f64> = past.iter().map(|p| (log(p.amount.cents()) - log(usual)).abs()).collect();
    off.sort_by(f64::total_cmp);
    let n = off.len();
    let spread = if n == 0 { 0.0 } else { (off[(n - 1) / 2] + off[n / 2]) / 2.0 };
    let much = amount.cents() as f64 >= usual as f64 * times && log(amount.cents()) - log(usual) >= spread * SPREADS * 1.4826;
    much.then_some(Money::from_cents(usual))
}

/// The book's bills as the review reads them, each list oldest first.
struct Ledger<'a> {
    data: &'a Data,
    /// By payee: purchases that pay no debt and weren't given back.
    payees: HashMap<String, Vec<Entry>>,
    categories: HashMap<CategoryId, Vec<Entry>>,
    all: Vec<Entry>,
    /// Given back in full.
    returned: HashSet<BillId>,
}

impl<'a> Ledger<'a> {
    fn new(data: &'a Data, keys: &[String]) -> Ledger<'a> {
        let mut out = Ledger { data, payees: HashMap::new(), categories: HashMap::new(), all: Vec::new(), returned: HashSet::new() };
        let mut order: Vec<usize> = (0..data.bills.len()).collect();
        // A refund after the purchases of its day, in whatever order they were entered.
        order.sort_by_key(|i| (data.bills[*i].date, !data.bills[*i].amount.is_positive(), data.bills[*i].id));
        let mut bought: HashMap<(&str, Money), Vec<(Date, BillId)>> = HashMap::new();
        for at in &order {
            let b = &data.bills[*at];
            let key = keys[*at].as_str();
            if !b.amount.is_positive() {
                let back = bought.get_mut(&(key, b.amount.abs())).and_then(Vec::pop);
                out.returned.extend(back.filter(|(date, _)| !key.is_empty() && date.days_until(b.date) <= 90).map(|(_, id)| id));
                continue;
            }
            bought.entry((key, b.amount)).or_default().push((b.date, b.id));
        }
        for at in order {
            let b = &data.bills[at];
            if !b.amount.is_positive() || b.debt.is_some() || out.returned.contains(&b.id) {
                continue;
            }
            let entry = Entry { date: b.date, bill: b.id, amount: b.amount, at };
            out.all.push(entry);
            out.payees.entry(keys[at].clone()).or_default().push(entry);
            for (category, amount) in b.parts() {
                out.categories.entry(category).or_default().push(Entry { amount, ..entry });
            }
        }
        out
    }

    /// The least that matters in the book on `date`: [`FLOOR`] of the median bill of the year before.
    fn floor(&self, date: Date) -> Money {
        let year = between(&self.all, date.add_months(-12), date);
        Money::from_cents((median(year.iter().map(|b| b.amount.cents()).collect()) as f64 * FLOOR).round() as i64)
    }

    /// Bill `b` as a finding, when it is enough above the usual to matter in the book.
    fn found(&self, b: Entry, reason: Reason, usual: Money, past: Vec<Past>) -> Option<Finding> {
        let f = Finding { bills: vec![b.bill], date: b.date, amount: b.amount, reason, usual, past };
        (f.extra() >= self.floor(b.date)).then_some(f)
    }

    /// The recurring charge that `b`, one of a payee's `bills`, continues.
    fn charge(&self, bills: &[Entry], b: Entry) -> Option<Charged<'a>> {
        let run: Vec<&Bill> = bills[..bills.partition_point(|p| p.date <= b.date)].iter().map(|p| &self.data.bills[p.at]).collect();
        self.data.charged_before(&run, b.bill)
    }

    fn rise(&self, b: Entry, c: &Charged) -> Option<Finding> {
        if (b.amount.cents() as f64) < c.price.cents() as f64 * TIMES {
            return None;
        }
        let past = c.before[c.before.len().saturating_sub(RECENT)..].iter().map(|b| Past { bill: b.id, date: b.date, amount: b.amount }).collect();
        self.found(b, Reason::Recurring { every: c.every }, c.price, past)
    }

    /// Whether bill `i` of a payee's `bills` is much larger than the ones before it. `Err` when
    /// there are too few to tell.
    fn larger(&self, key: &str, bills: &[Entry], i: usize) -> Result<Option<Finding>, ()> {
        let b = bills[i];
        let past = if key.is_empty() { &[] } else { between(bills, b.date.add_months(-24).add_days(-45), b.date) };
        let as_much = |p: &Entry| p.amount.cents() as f64 * TIMES > b.amount.cents() as f64;
        let in_season = || past.iter().filter(|p| as_much(p)).any(|p| [12, 24].iter().any(|m| p.date.add_months(*m).days_until(b.date).abs() <= 45));
        let found = |reason, usual, past| self.found(b, reason, usual, past);
        let recent = last(between(past, b.date.add_months(-24), b.date), RECENT);
        // A charge of a plan that comes once or twice a year has few before it, and needs no more.
        if recent.len() < LEAST && !past.is_empty() && !past.iter().any(as_much) && let Some(c) = self.charge(bills, b).filter(|c| c.every >= 6) {
            return Ok(self.rise(b, &c));
        }
        if recent.len() < LEAST {
            let bill = &self.data.bills[b.at];
            let near = between(self.categories.get(&bill.category).map_or(&[], Vec::as_slice), b.date.add_months(-12), b.date);
            if bill.is_split() || near.len() < RECENT {
                return if in_season() { Ok(None) } else { Err(()) };
            }
            let recent = last(near, RECENT);
            // What the whole year had is only read for the few bills that get this far.
            let Some(usual) = beyond(recent, b.amount, CATEGORY_TIMES).filter(|_| !past.iter().chain(near).any(as_much)) else { return Ok(None) };
            return Ok(found(Reason::Category(bill.category), usual, recent.iter().map(|p| Past::from(*p)).collect()));
        }
        let Some(usual) = beyond(recent, b.amount, TIMES) else { return Ok(None) };
        if past.iter().filter(|p| as_much(p)).nth(1).is_some() || in_season() {
            return Ok(None);
        }
        if let Some(c) = self.charge(bills, b) {
            return Ok(self.rise(b, &c));
        }
        Ok(found(Reason::Payee, usual, recent.iter().map(|p| Past::from(*p)).collect()))
    }

    /// The possible duplicates of `period` among one payee's bills of one amount (oldest first). What makes one
    /// is that the amount doesn't usually come twice there:
    ///
    /// - on one day: unless two days of the year before had it twice as well (two children's
    ///   classes, two plans at one price). An amount below the floor has to have come before,
    ///   and never sooner than a month: a monthly plan, not two coffees;
    /// - on two days: only where it hasn't come sooner than a month in the year before, and is
    ///   above the floor or has come before.
    fn twice(&self, same: &[Entry], period: Period) -> Vec<Finding> {
        let days: Vec<&[Entry]> = same.chunk_by(|a, b| a.date == b.date).collect();
        let mut out = Vec::new();
        for (i, day) in days.iter().enumerate().filter(|(_, day)| period.contains(day[0].date)) {
            let (date, amount) = (day[0].date, day[0].amount);
            let near = i.checked_sub(1).map(|i| days[i]).filter(|d| day.len() == 1 && d.len() == 1 && d[0].date.days_until(date) <= NEAR_DAYS);
            if day.len() == 1 && near.is_none() {
                continue;
            }
            let bills: Vec<Entry> = near.into_iter().flatten().chain(*day).copied().collect();
            let first = bills[0].date;
            let before = between(same, first.add_months(-12), first);
            let mut dates: Vec<Date> = before.iter().map(|b| b.date).chain([first]).collect();
            dates.dedup();
            let apart = dates.windows(2).all(|d| d[0].days_until(d[1]) >= MONTHLY_DAYS);
            let doubles = before.chunk_by(|a, b| a.date == b.date).filter(|d| d.len() > 1).count();
            let usual = if near.is_some() { !apart } else { doubles > 1 };
            if usual {
                continue;
            }
            let monthly = dates.len() > 2 && apart;
            // On the book's first day nothing says yet what a typical bill is.
            let matters = || (Money::from_cents(1)..=amount).contains(&self.floor(first));
            if monthly || matters() {
                out.push(Finding { bills: bills.iter().map(|b| b.bill).collect(), date, amount, reason: Reason::Twice, usual: amount, past: Vec::new() });
            }
        }
        out
    }
}

impl Data {
    /// The review of the bills dated in `period`.
    pub fn unusual_review(&self, period: Period) -> Review {
        let keys: Vec<String> = self.bills.iter().map(|b| payees::key(&b.payee)).collect();
        let ledger = Ledger::new(self, &keys);
        let mut out = Review { bills: self.bills.iter().filter(|b| period.contains(b.date)).count(), ..Review::default() };
        let hidden: HashSet<String> = self.unusual.hidden.iter().map(|h| payees::key(&h.payee)).collect();
        out.hidden = self.bills.iter().zip(&keys).filter(|(b, k)| period.contains(b.date) && b.amount.is_positive() && hidden.contains(*k)).map(|(_, k)| k).collect::<HashSet<_>>().len();
        let mut found: Vec<Finding> = Vec::new();

        // Bills with no payee are one purchase only when they also say the same of it.
        let mut same: HashMap<(&str, Money, CategoryId, String), Vec<Entry>> = HashMap::new();
        for (at, b) in self.bills.iter().enumerate().filter(|(at, b)| b.amount.is_positive() && !ledger.returned.contains(&b.id) && !hidden.contains(&keys[*at])) {
            let (category, note) = if keys[at].is_empty() { (b.category, payees::key(&b.note)) } else { Default::default() };
            same.entry((&keys[at], b.amount, category, note)).or_default().push(Entry { date: b.date, bill: b.id, amount: b.amount, at });
        }
        for bills in same.values_mut().filter(|v| v.len() > 1) {
            bills.sort_by_key(|b| (b.date, b.bill));
            for mut f in ledger.twice(bills, period) {
                let first = f.bills.first().and_then(|b| self.bill(*b)).map_or(f.date, |b| b.date);
                let all = ledger.payees.get(&keys[bills[0].at]).filter(|_| !keys[bills[0].at].is_empty());
                f.past = last(between(all.map_or(&[], Vec::as_slice), first.add_months(-24), first), RECENT).iter().map(|p| Past::from(*p)).collect();
                found.push(f);
            }
        }
        let twice: HashSet<BillId> = found.iter().flat_map(|f| f.bills.iter().copied()).collect();

        for (key, bills) in ledger.payees.iter().filter(|(k, _)| !hidden.contains(*k)) {
            for i in (0..bills.len()).filter(|i| period.contains(bills[*i].date)) {
                match ledger.larger(key, bills, i) {
                    Ok(f) => {
                        out.compared += 1;
                        found.extend(f.filter(|f| !twice.contains(&f.bill())));
                    }
                    Err(()) => out.uncompared += 1,
                }
            }
        }

        let newest = |f: &Finding| std::cmp::Reverse((f.date, f.bill()));
        (out.reviewed, out.to_review) = found.into_iter().partition(|f| self.unusual.looks_right(&f.bills));
        out.to_review.sort_by_key(|f| (std::cmp::Reverse(f.extra()), newest(f)));
        out.more = out.to_review.len().saturating_sub(SHOWN);
        out.to_review.truncate(SHOWN);
        out.to_review.sort_by_key(newest);
        out.reviewed.sort_by_key(newest);
        out
    }
}

#[cfg(test)]
#[path = "unusual_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "unusual_recurring_tests.rs"]
mod recurring_tests;
#[cfg(test)]
#[path = "unusual_simulation_tests.rs"]
mod simulation;
