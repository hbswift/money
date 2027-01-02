//! Which of a payee's bills are one recurring charge (issue #36): by amount and timing, one
//! payee at a time.
//!
//! - **Timing.** The next charge is expected `every` months after the last, a few days either
//!   side ([`slack`]): weekends, 28- to 31-day months and a 30-day cycle all fit. It is measured
//!   from the charge before, so a date that drifts stays on schedule, and a missing month is a
//!   longer gap rather than an end.
//! - **Amount.** The price before it is taken first. Another amount is a new price only when
//!   nothing at the old price was charged that period, it is on schedule and within two and a
//!   half times the old one ([`near`]). An amount beside the usual charge is an extra payment.
//!   The old price off schedule counts only where nothing on schedule does ([`Reach`]).
//!   A payee with other purchases has to charge a new price twice before it counts ([`grow`]).
//! - **Suggestions** ([`find`]) start from bills of exactly one amount and prefer missing a
//!   doubtful charge to suggesting groceries.

use super::expenses::Bill;
use super::reminders::EVERY;
use super::subscriptions::Pause;
use super::{Date, Money};

/// How many days a charge may fall before or after its date.
pub fn slack(every: u8) -> i64 {
    match every {
        1 => 5,
        2 => 6,
        3 => 7,
        6 => 10,
        _ => 15,
    }
}

/// How far `later` is from the nearest date a whole number of periods after `earlier` (at
/// least one), in days, and how many periods that is.
pub(super) fn off_schedule(earlier: Date, later: Date, every: u8) -> (i64, i32) {
    let every = i32::from(every.max(1));
    let about = earlier.months_until(later) / every;
    (about - 1..=about + 1)
        .map(|n| n.max(1))
        .map(|n| (earlier.add_months(n * every).days_until(later).abs(), n))
        .min()
        .unwrap_or((i64::MAX, 1))
}

/// Whether `later` is the very next charge after `earlier`.
pub(super) fn follows(earlier: Date, later: Date, every: u8) -> bool {
    let (days, periods) = off_schedule(earlier, later, every);
    days <= slack(every) && periods == 1
}

/// Whether a whole period, give or take, lies between two charges: closer ones are in the
/// same period.
pub(super) fn apart(earlier: Date, later: Date, every: u8) -> bool {
    later >= earlier.add_months(i32::from(every.max(1))).add_days(-slack(every))
}

/// Whether one amount could be the other after a change of price.
fn near(a: Money, b: Money) -> bool {
    let (low, high) = (i128::from(a.min(b).cents()), i128::from(a.max(b).cents()));
    high * 2 <= low * 5
}

/// One payee's bills in date order, and which of them are the charge.
pub(super) struct Run<'a> {
    pub bills: Vec<&'a Bill>,
    pub taken: Vec<bool>,
    pub every: u8,
}

/// Which bills [`Run::grow`] may add: on schedule at the price before, then also at a new one,
/// then also at the price before on any date (the day it is charged has moved).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reach {
    SamePrice,
    NewPrice,
    AnyDate,
}

/// How well a bill continues a charge; less is better: the [`Reach`] it takes, a new price that
/// is charged again before one that isn't, then the nearer date (two plans can rise to prices
/// nearer each other's), then the nearer amount.
type Fit = (Reach, bool, i64, i64);

/// What [`Run::fit`] is asked about: the charges as they stand while a run grows.
#[derive(Clone, Copy)]
struct Growing<'p> {
    pauses: &'p [Pause],
    reach: Reach,
    busy: bool,
    /// The first bill that was the charge before it grew.
    first: usize,
    /// The last two prices.
    prices: [Money; 2],
}

impl<'a> Run<'a> {
    pub fn charges(&self) -> Vec<&'a Bill> {
        self.bills.iter().zip(&self.taken).filter(|(_, t)| **t).map(|(b, _)| *b).collect()
    }

    /// How far its charges are from even: days off schedule (30 for a period missed), and cents.
    pub fn strain(&self) -> (i64, i64) {
        self.charges().windows(2).fold((0, 0), |(days, cents), w| {
            let (off, periods) = off_schedule(w[0].date, w[1].date, self.every);
            (days + off + 30 * i64::from(periods - 1), cents + (w[1].amount - w[0].amount).cents().abs())
        })
    }

    /// How bill `b` continues the charge at `a`, after it or before it, or `None`. `starting`: the
    /// earlier of them may be at a starting price, however low.
    fn fit(&self, a: usize, b: usize, g: Growing<'_>, starting: bool) -> Option<Fit> {
        let (x, y) = (self.bills[a], self.bills[b]);
        let same = g.prices.contains(&y.amount);
        if !same && (g.reach == Reach::SamePrice || !starting && !near(x.amount, y.amount)) {
            return None;
        }
        let (earlier, later) = if a < b { (x, y) } else { (y, x) };
        let (days, periods) = off_schedule(earlier.date, later.date, self.every);
        // A pause may move the day it is charged.
        let on_schedule = days <= slack(self.every) || g.pauses.iter().any(|p| earlier.date < p.until && p.until <= later.date);
        let takes = match (same, on_schedule) {
            (true, true) => Reach::SamePrice,
            (true, false) => Reach::AnyDate,
            (false, true) => Reach::NewPrice,
            (false, false) => return None,
        };
        if takes > g.reach {
            return None;
        }
        let again = takes == Reach::SamePrice || self.repeats(b, a < b);
        if g.busy && !again {
            return None;
        }
        if takes == Reach::NewPrice {
            let start = starting && periods == 1 && earlier.amount < later.amount && (again || b < a);
            // Charged a period apart beside the charge already: another plan's price.
            let beside: Vec<Date> = (g.first..if a < b { b } else { self.bills.len() })
                .filter(|j| !self.taken[*j] && self.bills[*j].amount == y.amount).map(|j| self.bills[j].date).collect();
            if !start && !near(x.amount, y.amount) || beside.iter().enumerate().any(|(n, a)| beside[n + 1..].iter().any(|b| follows(*a, *b, self.every))) {
                return None;
            }
        }
        // The old price after a gap in which another near it was charged: a rise, and a purchase
        // since. Left to the next pass, which sees the rise.
        let passed = g.reach == Reach::SamePrice && periods > 1
            && (a + 1..b).any(|j| near(x.amount, self.bills[j].amount) && follows(x.date, self.bills[j].date, self.every));
        (!passed).then(|| (takes, !again, days, (x.amount - y.amount).cents().abs()))
    }

    /// Whether bill `i`'s amount is charged again a period later (or earlier), as a price is and a
    /// purchase isn't.
    fn repeats(&self, i: usize, later: bool) -> bool {
        let bill = self.bills[i];
        let span = 31 * i64::from(self.every) + slack(self.every);
        let (from, to) = if later { (bill.date, bill.date.add_days(span)) } else { (bill.date.add_days(-span), bill.date) };
        self.bills[self.bills.partition_point(|b| b.date < from)..].iter().take_while(|b| b.date <= to)
            .any(|b| b.amount == bill.amount && follows(b.date.min(bill.date), b.date.max(bill.date), self.every))
    }

    /// Whether another bill in the same period continues the charge at `a` better than `b` does.
    /// `next`: the charge after them, which it must leave room for.
    fn better(&self, a: usize, b: usize, next: Option<usize>, fit: Fit, g: Growing<'_>, starting: bool) -> bool {
        let date = |i: usize| self.bills[i].date;
        let period = |i: usize| off_schedule(date(a).min(date(i)), date(a).max(date(i)), self.every).1;
        let room = |j: usize| next.is_none_or(|next| apart(date(j), date(next), self.every));
        let rival = |j: &usize| period(*j) == period(b) && room(*j) && self.fit(a, *j, g, starting).is_some_and(|f| f < fit);
        if a < b {
            (b + 1..self.bills.len()).take_while(|j| !apart(date(b), date(*j), self.every)).any(|j| rival(&j))
        } else {
            (0..b).rev().take_while(|j| !apart(date(*j), date(b), self.every)).any(|j| rival(&j))
        }
    }

    /// For each bill, the first after it that is the charge.
    fn following(&self) -> Vec<Option<usize>> {
        let mut following = vec![None; self.bills.len()];
        for i in (0..self.bills.len().saturating_sub(1)).rev() {
            following[i] = if self.taken[i + 1] { Some(i + 1) } else { following[i + 1] };
        }
        following
    }

    /// Bills beside the charge: in a period already paid, or off schedule.
    fn beside(&self) -> usize {
        let Some(first) = self.taken.iter().position(|t| *t) else { return 0 };
        let mut last = first;
        let mut count = 0;
        for (i, next) in self.following().into_iter().enumerate().skip(first + 1) {
            if self.taken[i] {
                last = i;
            } else if !apart(self.bills[last].date, self.bills[i].date, self.every)
                || next.is_some_and(|next| !apart(self.bills[i].date, self.bills[next].date, self.every))
                || off_schedule(self.bills[last].date, self.bills[i].date, self.every).0 > slack(self.every)
            {
                count += 1;
            }
        }
        count
    }

    /// Whether the payee sells other things too: a lone new amount then says nothing.
    pub fn busy(&self) -> bool {
        self.beside() > 2
    }

    /// Adds the payee's other bills that continue the charge, after it, between its bills and
    /// before it.
    pub fn grow(&mut self, pauses: &[Pause], reach: Reach) {
        let Some(first) = self.taken.iter().position(|t| *t) else { return };
        let date = |run: &Self, i: usize| run.bills[i].date;
        let start = Growing { pauses, reach, busy: self.busy(), first, prices: [self.bills[first].amount; 2] };
        let (mut last, mut g, mut so_far) = (first, start, 1);
        for (i, next) in self.following().into_iter().enumerate().skip(first + 1) {
            if !self.taken[i] {
                // The first three charges may have been a starting price.
                let starting = so_far <= 3 && self.every <= 3;
                let Some(fit) = self.fit(last, i, g, starting) else { continue };
                let room = apart(date(self, last), date(self, i), self.every) && next.is_none_or(|next| apart(date(self, i), date(self, next), self.every));
                if !room || self.better(last, i, next, fit, g, starting) {
                    continue;
                }
                self.taken[i] = true;
            }
            g.prices = [self.bills[i].amount, g.prices[0]];
            last = i;
            so_far += 1;
        }
        let (mut next, mut g) = (first, Growing { pauses: &[], ..start });
        for i in (0..first).rev() {
            if !apart(date(self, i), date(self, next), self.every) {
                continue;
            }
            // So may the payee's very first bills, up to three.
            let starting = i < 3 && self.every <= 3 && self.bills[..i].iter().all(|b| b.amount == self.bills[i].amount);
            let Some(fit) = self.fit(next, i, g, starting) else { continue };
            if self.better(next, i, None, fit, g, starting) {
                continue;
            }
            self.taken[i] = true;
            g.prices = [self.bills[i].amount, g.prices[0]];
            next = i;
        }
    }
}

/// The recurring charges among one payee's bills (in date order, none of them another's),
/// longest first. `as_of`: a charge that stopped before then isn't one any more.
pub(super) fn find<'a>(bills: &[&'a Bill], as_of: Option<Date>) -> Vec<Run<'a>> {
    let mut amounts: Vec<(Money, usize)> = bills.iter().enumerate().map(|(i, b)| (b.amount, i)).collect();
    amounts.sort_unstable();
    let mut seeds: Vec<(Vec<usize>, u8)> = Vec::new();
    for same in amounts.chunk_by(|a, b| a.0 == b.0).filter(|c| c.len() > 1) {
        seeds.extend(EVERY.iter().filter_map(|every| Some((seed(bills, same, *every)?, *every))));
    }
    // The longest, then the one that goes on latest, then the more frequent.
    seeds.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(b.0.last().cmp(&a.0.last())).then(a.1.cmp(&b.1)));
    let mut free: Vec<usize> = (0..bills.len()).collect();
    let mut found = Vec::new();
    for (seed, every) in seeds {
        if seed.iter().any(|i| free.binary_search(i).is_err()) {
            continue;
        }
        // A repeat longer than a month can't have this many bills beside it ([`Run::recurs`]), so
        // it isn't grown: at a shop with thousands of bills that is most of the work.
        let most = 2 + (bills[0].date.months_until(bills[bills.len() - 1].date) + 1) as usize / usize::from(every);
        let since = free.len() - free.partition_point(|i| *i < seed[0]);
        if every > 1 && since * 3 > most * 4 {
            continue;
        }
        let mut run = Run { bills: free.iter().map(|i| bills[*i]).collect(), taken: free.iter().map(|i| seed.binary_search(i).is_ok()).collect(), every };
        run.grow(&[], Reach::NewPrice);
        if !run.recurs(as_of) {
            continue;
        }
        free = free.iter().zip(&run.taken).filter(|(_, t)| !**t).map(|(i, _)| *i).collect();
        found.push(run);
    }
    found
}

/// The longest stretch of `same` (bills of one amount) that comes every `every` months.
/// `None` when that amount is paid too often for it: coffee, not a subscription.
fn seed(bills: &[&Bill], same: &[(Money, usize)], every: u8) -> Option<Vec<usize>> {
    let (mut best, mut now, mut extra): (Vec<usize>, Vec<usize>, usize) = (Vec::new(), Vec::new(), 0);
    for (_, i) in same {
        let Some(last) = now.last() else {
            now.push(*i);
            continue;
        };
        let (a, b) = (bills[*last].date, bills[*i].date);
        if !apart(a, b, every) {
            extra += 1;
            continue;
        }
        let (days, periods) = off_schedule(a, b, every);
        if days > slack(every) || periods > if every <= 3 { 3 } else { 1 } {
            if now.len() >= best.len() {
                best = std::mem::take(&mut now);
            }
            now.clear();
        }
        now.push(*i);
    }
    if now.len() >= best.len() {
        best = now;
    }
    (best.len() > 1 && extra * 4 <= same.len()).then_some(best)
}

impl Run<'_> {
    /// Whether most charges come within three days of their date, as one the merchant sends does.
    fn exact(&self, charges: &[&Bill]) -> bool {
        let close = charges.windows(2).filter(|w| off_schedule(w[0].date, w[1].date, self.every).0 <= 3).count();
        close * 3 >= (charges.len() - 1) * 2
    }

    /// Whether the run is steady enough to suggest.
    fn recurs(&self, as_of: Option<Date>) -> bool {
        let charges = self.charges();
        let n = charges.len();
        let Some(last) = charges.last() else { return false };
        if as_of.is_some_and(|d| last.date.add_months(i32::from(self.every)).add_days(slack(self.every) + 31) < d) {
            return false;
        }
        let missed: i32 = charges.windows(2).map(|w| off_schedule(w[0].date, w[1].date, self.every).1 - 1).sum();
        let changes = charges.windows(2).filter(|w| w[0].amount != w[1].amount).count();
        // Other bills while it ran. Two charges a year apart are only enough with hardly any.
        let others = self.bills.iter().zip(&self.taken).filter(|(b, t)| !**t && b.date >= charges[0].date).count();
        if n == 2 {
            return self.every == 12 && missed == 0 && changes == 0 && others <= 1 && self.exact(&charges);
        }
        // The longer the repeat, the more a haircut or a round price falls in with it by chance.
        let often = match self.every {
            1 if others > n => n >= 4 && missed <= 1,
            1 => n >= 3,
            _ => n >= 3 && others * 3 <= n && missed == 0 && self.exact(&charges),
        };
        often && missed * 3 <= n as i32 && changes * 3 <= n
    }
}
