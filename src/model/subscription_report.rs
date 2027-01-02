//! What the Subscriptions page shows (issue #36), worked out from the bills: each saved
//! subscription's charges, price and next date, what may be one, and the headline figures.
//!
//! - **Whose bills.** A subscription's bills are the ones it was confirmed with, then every
//!   later or earlier bill of that payee that continues them (`subscription_charges`). Only
//!   positive bills that pay no debt; a split bill counts once, at its full amount.
//! - **Renaming.** It goes by the name most of its known bills have now. Renaming one bill
//!   takes that bill out; renaming most of them renames the subscription. Before a bill is
//!   renamed or deleted the ones found so far are noted ([`Data::keep_subscription_bills`]).
//! - **Price:** the last charge's, leaving out a single charge that goes straight back to the
//!   price before it ([`Kind::OneOff`]) and a lower one at the start ([`Kind::Intro`]).
//! - **Headline.** A month: each active, unpaused price ÷ its months. A year: the charges of
//!   the next 12 months (12 ÷ months dates from the next one on) at today's price, without
//!   those inside a pause.
//!
//! Worked example: $9.99 a month rising to $12.99 is +$3.00, $36.00 more over a year.

use std::collections::{HashMap, HashSet};

use super::expenses::Bill;
use super::subscription_charges::{Reach, Run, find, off_schedule, slack};
use super::subscriptions::{Pause, Phase, Stage, Subscription};
use super::{AccountKind, BillId, CategoryId, Data, Date, Money, ReminderId, SubscriptionId, payees};

/// What a charge says about the price.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Regular,
    /// A lower price at the start: not a price it rose from.
    Intro,
    /// Another amount for one period only.
    OneOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charge {
    pub bill: BillId,
    pub date: Date,
    pub amount: Money,
    pub kind: Kind,
}

/// A recurring charge as it stood before one of its bills ([`Data::charged_before`]).
pub(super) struct Charged<'a> {
    pub every: u8,
    pub price: Money,
    pub before: Vec<&'a Bill>,
}

/// The last time the price changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PriceChange {
    pub from: Money,
    pub to: Money,
    pub date: Date,
}

/// One recurring charge as its bills tell it.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub payee: String,
    /// The latest charge's category (its badge).
    pub category: CategoryId,
    pub every: u8,
    /// Oldest first, up to today.
    pub charges: Vec<Charge>,
    /// What it costs now; `None` once every bill of it is gone.
    pub price: Option<Money>,
    pub changed: Option<PriceChange>,
    /// The price a year ago, and whether it was charged then (else its first regular price).
    pub year_ago: Option<(Money, bool)>,
    /// The payee's other bills since the first charge, which aren't part of it.
    pub others: usize,
}

/// A saved subscription.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: SubscriptionId,
    pub track: Track,
    pub phase: Phase,
    /// The next charge expected, after any pause. None when archived or without bills.
    pub next: Option<Date>,
    /// The next 12 months' charges at today's price, without those in a pause.
    pub yearly: Money,
    /// Expected charges before today that no bill was logged for, since the last one.
    pub missed: usize,
    /// Bills of the payee dated inside its latest pause or after it ended: it may still be
    /// charging. (Of a pause already over, only until a charge after it shows it is back.)
    pub unexpected: Vec<BillId>,
    pub reminder: Option<ReminderId>,
    /// A reminder of the same charge it could be linked to.
    pub reminder_like: Option<ReminderId>,
}

/// Everything on the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Active and paused, next charge first, the paused last.
    pub current: Vec<Entry>,
    pub archived: Vec<Entry>,
    pub dismissed: Vec<Entry>,
    /// What may be a subscription, last charged first.
    pub possible: Vec<Track>,
    pub monthly: Money,
    pub yearly: Money,
    pub paused: usize,
}

/// `price` a period as a year's worth, and a year's worth as a month's.
pub fn per_year(price: Money, every: u8) -> Money {
    Money::from_cents(price.cents().saturating_mul(12 / i64::from(every.clamp(1, 12))))
}

pub fn per_month(year: Money) -> Money {
    Money::from_cents((year.cents() + year.cents().signum() * 6) / 12)
}

impl Entry {
    /// Whether it may have stopped: more than one charge in a row without a bill (one, when it
    /// comes twice a year or less). It counts in the totals until it is archived.
    pub fn quiet(&self) -> bool {
        self.missed > usize::from(self.track.every < 6)
    }
}

impl Track {
    /// What the price is now less what it was a year ago (or when it started since).
    pub fn year_change(&self) -> Option<Money> {
        Some(self.price? - self.year_ago?.0)
    }

    pub fn last(&self) -> Option<&Charge> {
        self.charges.last()
    }

    fn new(payee: String, every: u8, charges: Vec<&Bill>, others: usize, today: Date) -> Track {
        let amounts: Vec<Money> = charges.iter().map(|b| b.amount).collect();
        let kinds = kinds(&amounts, every);
        let charges: Vec<Charge> = charges.iter().zip(kinds).map(|(b, kind)| Charge { bill: b.id, date: b.date, amount: b.amount, kind }).collect();
        let regular: Vec<&Charge> = charges.iter().filter(|c| c.kind == Kind::Regular).collect();
        let changed = regular.windows(2).rev().find(|w| w[0].amount != w[1].amount).map(|w| PriceChange { from: w[0].amount, to: w[1].amount, date: w[1].date });
        let then = today.add_months(-12).last_of_month();
        let year_ago = regular.iter().rev().find(|c| c.date <= then).map(|c| (c.amount, true)).or(regular.first().map(|c| (c.amount, false)));
        Track { payee, category: CategoryId::default(), every, price: regular.last().map(|c| c.amount), changed, year_ago, others, charges }
    }
}

/// What each amount, oldest first, says about the price.
fn kinds(amounts: &[Money], every: u8) -> Vec<Kind> {
    let mut kinds = vec![Kind::Regular; amounts.len()];
    // One lower charge at the start, or up to three at half price or less. A whole half year
    // at a price is a price, and so is one it goes straight back to.
    let first = amounts.first().copied().unwrap_or_default();
    let run = amounts.iter().take_while(|a| **a == first).count();
    if every <= 3 && let Some(then) = amounts.get(run)
        && first < *then && amounts.get(run + 1) != Some(&first) && (run == 1 || run <= 3 && first.cents().saturating_mul(2) <= then.cents())
    {
        kinds[..run].fill(Kind::Intro);
    }
    let mut price = None;
    for i in 0..amounts.len() {
        if kinds[i] == Kind::Intro {
            continue;
        }
        if price.is_some_and(|p| p != amounts[i]) && amounts.get(i + 1).copied() == price {
            kinds[i] = Kind::OneOff;
        } else {
            price = Some(amounts[i]);
        }
    }
    kinds
}

/// The dates charges are expected on after the last of `dates`, which set the day: of the
/// latest few, the one the others fall closest to (so a Feb 28 doesn't move a 31st, nor a
/// weekend a 14th).
fn expected(dates: &[Date], every: u8) -> impl Iterator<Item = Date> {
    let step = i32::from(every.max(1));
    let gap = |a: Date, b: Date| off_schedule(a.min(b), a.max(b), every).0;
    let steady = 1 + dates.windows(2).rev().take_while(|w| gap(w[0], w[1]) <= slack(every)).count();
    let recent = &dates[dates.len().saturating_sub(steady.min(6))..];
    let last = dates.last().copied();
    let miss = |from: Date| recent.iter().map(|d| {
        let n = (from.months_until(*d) as f32 / step as f32).round() as i32;
        (n - 1..=n + 1).map(|n| from.add_months(n * step).days_until(*d).abs()).min().unwrap_or(0)
    }).sum::<i64>();
    // Never a day the last charge has drifted away from.
    let near = |d: &Date| last.is_some_and(|last| *d == last || gap(*d, last) <= slack(every));
    let from = recent.iter().rev().copied().filter(near).min_by_key(|d| miss(*d));
    // The date the last charge stands for, early or late: the next is a period after that.
    let at = from.zip(last).map_or(0, |(from, last)| {
        let about = from.months_until(last) / step;
        (about - 1..=about + 1).map(|n| n.max(0)).min_by_key(|n| from.add_months(n * step).days_until(last).abs()).unwrap_or(0)
    });
    (at + 1..100_000).map_while(move |n| Some(from?.add_months(n * step)))
}

impl Data {
    /// The page for `today`.
    pub fn subscription_report(&self, today: Date) -> Report {
        // A bill still to come is no charge yet, and says nothing of one.
        let book = Book::new(self, Some(today));
        let (runs, owner, names) = book.runs(&self.subscriptions);
        let mut out = Report::default();
        for (i, (s, run)) in self.subscriptions.iter().zip(&runs).enumerate() {
            let shared = self.subscriptions.iter().zip(&names).any(|(o, name)| o.id != s.id && o.stage != Stage::Dismissed && *name == names[i]);
            let entry = self.subscription_entry(s, run, &names[i], shared, today);
            match s.stage {
                Stage::Active => out.current.push(entry),
                Stage::Archived { .. } => out.archived.push(entry),
                Stage::Dismissed => out.dismissed.push(entry),
            }
        }
        let paused = |e: &Entry| matches!(e.phase, Phase::Paused(_));
        out.current.sort_by_key(|e| (paused(e), e.next.is_none(), e.next, payees::key(&e.track.payee), e.id));
        let ended = |e: &Entry| match e.phase { Phase::Archived { ended } => Some(ended), _ => e.track.last().map(|c| c.date) };
        for list in [&mut out.archived, &mut out.dismissed] {
            list.sort_by_key(|e| (std::cmp::Reverse(ended(e)), payees::key(&e.track.payee), e.id));
        }
        out.paused = out.current.iter().filter(|e| paused(e)).count();
        out.yearly = out.current.iter().map(|e| e.yearly).sum();
        out.monthly = per_month(out.current.iter().filter(|e| !paused(e)).filter_map(|e| Some(per_year(e.track.price?, e.track.every))).sum());
        out.possible = book.possible(self, &owner, today);
        out
    }

    /// `name`: its payee's key; `shared`: another subscription goes by it too.
    fn subscription_entry(&self, s: &Subscription, run: &Run<'_>, name: &str, shared: bool, today: Date) -> Entry {
        let phase = s.phase(today);
        let charges: Vec<&Bill> = run.charges();
        let since = charges.first().map(|b| b.date);
        let others = run.bills.iter().zip(&run.taken).filter(|(b, t)| !**t && since.is_some_and(|d| b.date >= d)).count();
        let dates: Vec<Date> = charges.iter().map(|b| b.date).collect();
        let latest = charges.last().copied();
        let label = charges.iter().rev().find(|b| payees::key(&b.payee) == name).copied().or(latest).map_or_else(|| s.payee.clone(), |b| payees::tidy(&b.payee));
        let track = Track { category: latest.map_or_else(CategoryId::default, |b| b.category), ..Track::new(label, s.every, charges, others, today) };
        let running = s.stage == Stage::Active && latest.is_some();
        let skipped = |d: &Date| s.pauses.iter().any(|p| p.covers(*d));
        let ahead = || expected(&dates, s.every).skip_while(|d| *d < today).take_while(|_| running);
        let count = ahead().take(12 / usize::from(s.every.clamp(1, 12))).filter(|d| !skipped(d)).count();
        // A bill of the payee counts as its own unless the payee sells other things too.
        let sole = !run.busy() && !shared;
        let in_window = |from: Date, until: Option<Date>| -> Vec<BillId> {
            run.bills.iter().zip(&run.taken)
                .filter(|(b, t)| b.date > from && until.is_none_or(|u| b.date < u) && (**t || sole))
                .map(|(b, _)| b.id).collect()
        };
        let back = |p: &Pause| dates.iter().any(|d| *d >= p.until);
        let unexpected = match (phase, s.pauses.last()) {
            (Phase::Archived { ended }, _) => in_window(ended, None),
            (Phase::Paused(p), _) => in_window(p.from, Some(p.until)),
            (Phase::Active, Some(p)) if !back(p) => in_window(p.from, Some(p.until)),
            _ => Vec::new(),
        };
        let bills: Vec<BillId> = track.charges.iter().map(|c| c.bill).collect();
        Entry {
            id: s.id,
            phase,
            next: ahead().find(|d| !skipped(d)),
            yearly: track.price.map_or(Money::ZERO, |p| Money::from_cents(p.cents().saturating_mul(count as i64))),
            missed: if running { expected(&dates, s.every).take_while(|d| d.add_days(slack(s.every)) < today).filter(|d| !skipped(d)).count() } else { 0 },
            unexpected,
            reminder: s.reminder,
            reminder_like: (running && s.reminder.is_none()).then(|| self.reminder_like(&track.payee, s.every, &bills, Some(s.id))).flatten(),
            track,
        }
    }

    /// What the last of `bills` (one payee's, oldest first) is a charge of, going by these bills
    /// alone: the recurring charge it continues, saved or not. `None` when it isn't one.
    pub(super) fn charged_before<'a>(&self, bills: &[&'a Bill]) -> Option<Charged<'a>> {
        let bill = bills.last()?.id;
        let book = Book::of(bills.iter().copied());
        let (runs, owner, _) = book.runs(&self.subscriptions);
        let run = match owner.get(&bill) {
            Some(i) => runs.into_iter().nth(*i)?,
            None => {
                let free: Vec<&Bill> = bills.iter().filter(|b| !owner.contains_key(&b.id)).copied().collect();
                find(&free, None).into_iter().find(|r| r.charges().iter().any(|b| b.id == bill))?
            }
        };
        let mut before = run.charges();
        before.retain(|b| b.id != bill);
        let amounts: Vec<Money> = before.iter().map(|b| b.amount).collect();
        let price = amounts.iter().zip(kinds(&amounts, run.every)).rev().find(|(_, kind)| *kind == Kind::Regular).map(|(a, _)| *a)?;
        Some(Charged { every: run.every, price, before })
    }

    /// Before bill `bill` is renamed (`renamed`), deleted or made no charge (a refund, a debt's
    /// payment): the subscription it belongs to notes every bill found for it so far, and the
    /// name once they all have one, so what is left of them, or that name once none is, still
    /// says what it is.
    pub(super) fn keep_subscription_bills(&mut self, bill: BillId, renamed: Option<&str>) {
        if self.subscriptions.is_empty() {
            return;
        }
        let book = Book::new(self, None);
        let (runs, owner, names) = book.runs(&self.subscriptions);
        let Some(i) = owner.get(&bill).copied() else { return };
        let mut bills = self.subscriptions[i].bills.clone();
        // Part way through renaming them all nothing more is noted: under the old name a purchase
        // may stand where a renamed charge was.
        let part_way = renamed.is_some() && bills.iter().filter_map(|b| book.by_id.get(b)).any(|b| payees::key(&b.payee) != names[i]);
        if !part_way {
            bills.extend(runs[i].charges().iter().map(|b| b.id).filter(|b| !self.subscriptions[i].bills.contains(b)));
        }
        let mut named = bills.iter().filter(|b| owner.get(b) == Some(&i) && (renamed.is_some() || **b != bill)).filter_map(|b| book.by_id.get(b))
            .map(|b| payees::tidy(renamed.filter(|_| b.id == bill).unwrap_or(&b.payee)));
        let name = named.next().filter(|name| named.all(|n| payees::key(&n) == payees::key(name)));
        let s = &mut self.subscriptions[i];
        s.bills = bills;
        s.payee = name.unwrap_or(std::mem::take(&mut s.payee));
    }
}

/// The book's bills that could be charges, by payee, oldest first.
struct Book<'a> {
    by_payee: HashMap<String, Vec<&'a Bill>>,
    by_id: HashMap<BillId, &'a Bill>,
}

impl<'a> Book<'a> {
    fn new(d: &'a Data, until: Option<Date>) -> Book<'a> {
        Book::of(d.bills.iter().filter(|b| until.is_none_or(|d| b.date <= d)))
    }

    fn of(bills: impl Iterator<Item = &'a Bill>) -> Book<'a> {
        let mut by_payee: HashMap<String, Vec<&Bill>> = HashMap::new();
        let mut by_id = HashMap::new();
        for b in bills.filter(|b| b.amount.is_positive() && b.debt.is_none()) {
            by_id.insert(b.id, b);
            by_payee.entry(payees::key(&b.payee)).or_default().push(b);
        }
        by_payee.values_mut().for_each(|v| v.sort_by_key(|b| (b.date, b.id)));
        Book { by_payee, by_id }
    }

    /// Each subscription's run, in their order, which has each bill, and the name each goes by
    /// (its key). What they were confirmed with comes first, then the rest a [`Reach`] at a
    /// time, so one plan never takes another's bill.
    fn runs(&self, subscriptions: &[Subscription]) -> (Vec<Run<'a>>, HashMap<BillId, usize>, Vec<String>) {
        let mut owner: HashMap<BillId, usize> = HashMap::new();
        let mut names = Vec::with_capacity(subscriptions.len());
        for (i, s) in subscriptions.iter().enumerate() {
            let known: Vec<(&Bill, String)> = s.bills.iter().filter_map(|id| self.by_id.get(id)).map(|b| (*b, payees::key(&b.payee))).collect();
            let mut votes: HashMap<&str, usize> = HashMap::new();
            known.iter().for_each(|(_, k)| *votes.entry(k).or_default() += 1);
            let saved = payees::key(&s.payee);
            let name = votes.iter().find(|(_, n)| **n * 2 > known.len()).map_or_else(|| saved.clone(), |(k, _)| (*k).to_owned());
            for (b, k) in &known {
                if *k == name || *k == saved {
                    owner.entry(b.id).or_insert(i);
                }
            }
            names.push(name);
        }
        let passes = [(None, Reach::SamePrice)].into_iter()
            // One that goes on has the first choice of everything else. New prices once more at
            // the end: bills taken on another date no longer look like purchases.
            .chain([true, false].into_iter().flat_map(|active| [Reach::NewPrice, Reach::AnyDate, Reach::NewPrice].map(|reach| (Some(active), reach))));
        for (active, reach) in passes {
            let mut order: Vec<usize> = (0..subscriptions.len()).filter(|i| active.is_none_or(|a| a == (subscriptions[*i].stage == Stage::Active))).collect();
            // Of two plans at one payee, the one that would have to stretch less.
            if reach != Reach::SamePrice {
                order.sort_by_cached_key(|i| {
                    if names.iter().filter(|n| **n == names[*i]).count() < 2 {
                        return (0, 0);
                    }
                    let (own, grown) = (self.own(&subscriptions[*i], &names[*i], *i, &owner).strain(), self.run(&subscriptions[*i], &names[*i], *i, &owner, reach).strain());
                    (grown.0 - own.0, grown.1 - own.1)
                });
            }
            for i in order {
                let run = self.run(&subscriptions[i], &names[i], i, &owner, reach);
                run.charges().iter().for_each(|b| { owner.entry(b.id).or_insert(i); });
            }
        }
        let runs = subscriptions.iter().enumerate().map(|(i, s)| self.own(s, &names[i], i, &owner)).collect();
        (runs, owner, names)
    }

    /// Subscription `i`'s bills as they stand: the payee's that are its own or nobody's.
    fn own(&self, s: &Subscription, name: &str, i: usize, owner: &HashMap<BillId, usize>) -> Run<'a> {
        let named = self.by_payee.get(name).into_iter().flatten().copied();
        let mut bills: Vec<&Bill> = named.filter(|b| owner.get(&b.id).is_none_or(|o| *o == i)).collect();
        let seen: HashSet<BillId> = bills.iter().map(|b| b.id).collect();
        bills.extend(s.bills.iter().filter(|id| owner.get(id) == Some(&i) && !seen.contains(id)).filter_map(|id| self.by_id.get(id)).copied());
        bills.sort_by_key(|b| (b.date, b.id));
        let taken = bills.iter().map(|b| owner.get(&b.id) == Some(&i)).collect();
        Run { bills, taken, every: s.every }
    }

    fn run(&self, s: &Subscription, name: &str, i: usize, owner: &HashMap<BillId, usize>, reach: Reach) -> Run<'a> {
        let mut run = self.own(s, name, i, owner);
        if run.taken.iter().all(|t| !t) {
            // Every bill it knew is gone: deleted and imported again, perhaps.
            return find(&run.bills, None).into_iter().find(|r| r.every == s.every).unwrap_or(run);
        }
        run.grow(&s.pauses, reach);
        run
    }

    /// What may be a subscription: nobody's bills yet, no payment of a debt, still running as
    /// of the book's newest bill.
    fn possible(&self, d: &Data, owner: &HashMap<BillId, usize>, today: Date) -> Vec<Track> {
        let debts: HashSet<String> = d.bills.iter().filter(|b| b.debt.is_some()).map(|b| payees::key(&b.payee))
            .chain(d.reminders.iter().filter(|r| r.debt.is_some()).map(|r| payees::key(&r.payee)))
            .chain(d.accounts.iter().filter(|a| a.kind() == AccountKind::Liability).map(|a| payees::key(&a.name)))
            .collect();
        let as_of = d.bills.iter().map(|b| b.date).filter(|d| *d <= today).max();
        let mut out = Vec::new();
        for (key, all) in self.by_payee.iter().filter(|(k, _)| !k.is_empty() && !debts.contains(*k)) {
            let free: Vec<&Bill> = all.iter().filter(|b| !owner.contains_key(&b.id)).copied().collect();
            for run in find(&free, as_of) {
                let charges = run.charges();
                let Some(last) = charges.last().copied() else { continue };
                let others = run.bills.iter().zip(&run.taken).filter(|(b, t)| !**t && b.date >= charges[0].date).count();
                debug_assert_eq!(*key, payees::key(&last.payee));
                out.push(Track { category: last.category, ..Track::new(payees::tidy(&last.payee), run.every, charges, others, today) });
            }
        }
        out.sort_by_key(|t| (std::cmp::Reverse(t.last().map(|c| (c.date, c.bill))), payees::key(&t.payee)));
        out
    }
}

#[cfg(test)]
#[path = "subscription_report_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "subscription_price_tests.rs"]
mod price_tests;
