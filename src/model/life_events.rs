//! Life events: dated deposits and withdrawals tried on top of a scenario, to see where the
//! plan leaves it. One list for the book; Projections' Life events view is all that uses them.
//!
//! - Months, not days. An event of a calendar month counts in the projection's month of that
//!   name: month `t` is `t` months after the latest snapshot's. It lands with the scenario's own
//!   monthly amount, after that month's growth or interest ([`AccountStart::step_with`]).
//! - The projection starts from the latest snapshot, so the snapshot's month and everything
//!   before it is already in the balances and never counts ([`Standing::Before`]).
//! - Everything on one account in one month is added up in cents first, so the order of the
//!   events changes nothing, and with none counting the projection is the scenario's own.
//! - A withdrawal always counts in full. An account it empties goes below zero, where it grows
//!   no interest, and that is reported ([`Strain::Short`]).
//! - A deposit to a debt is an extra payment and a withdrawal is more borrowed. What is paid
//!   once nothing is owed does nothing, and that is reported too ([`Strain::Cleared`]).
//!
//! Worked example, at 0% and nothing monthly, from Nov 2026 with $60,000 in savings and $10,000
//! invested: $20,000 out of savings in May 2028 (month 18) leaves $40,000; $500 a month invested
//! from January 2029 (month 26) makes 95 deposits by Nov 2036, $57,500 in all; $4,000 a month out
//! of savings from July through December 2031 (months 56 to 61) is six withdrawals, leaving
//! $16,000. Net worth ends at $73,500, $3,500 over the scenario's own $70,000.

use serde::{Deserialize, Serialize};

use super::inflation::real;
use super::projection::{AccountStart, MAX_HORIZON_YEARS, Projection, Scenario, simulate_with};
use super::{AccountId, Data, Date, LifeEventId, Money};

/// The longest name an event can have.
pub const MAX_EVENT_NAME: usize = 40;

/// A calendar month: year, then 1 to 12.
pub type YearMonth = (i32, u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flow {
    /// Into an asset, or off a debt.
    Deposit,
    /// Out of an asset, or more borrowed on a debt.
    #[default]
    Withdrawal,
}

/// When an event happens. Every month named is included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Once(YearMonth),
    From(YearMonth),
    Between { first: YearMonth, last: YearMonth },
}

impl When {
    pub fn first(self) -> YearMonth {
        match self {
            When::Once(m) | When::From(m) | When::Between { first: m, .. } => m,
        }
    }

    /// The last month, unless it goes on without end.
    pub fn last(self) -> Option<YearMonth> {
        match self {
            When::Once(m) | When::Between { last: m, .. } => Some(m),
            When::From(_) => None,
        }
    }
}

/// One event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeEvent {
    pub id: LifeEventId,
    pub name: String,
    pub account: AccountId,
    pub flow: Flow,
    /// Above zero: `flow` says which way it goes.
    pub amount: Money,
    pub when: When,
    #[serde(default = "switched_on")]
    pub on: bool,
}

fn switched_on() -> bool {
    true
}

/// What the event form hands over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventInput {
    pub name: String,
    pub account: Option<AccountId>,
    pub flow: Flow,
    pub amount: Option<Money>,
    pub when: When,
}

/// Why an event can't be saved, field by field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventErrors {
    pub name: Option<String>,
    pub account: Option<String>,
    pub amount: Option<String>,
    pub first: Option<String>,
    pub last: Option<String>,
}

/// Where an event stands against a projection, whether it is switched on or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It counts in months `from` to `to`, both included.
    Counts {
        from: u32,
        to: u32,
        /// Its first months are before the projection starts.
        started: bool,
        /// Its last months are after the projection ends.
        cut: bool,
    },
    /// Over by the snapshot's month.
    Before,
    /// It begins after the horizon.
    After,
    Archived,
    Deleted,
    /// A hand-edited file: a month that isn't one, an end before the start, or an amount that
    /// isn't above zero.
    Unusable,
}

impl Standing {
    pub fn counts(self) -> bool {
        matches!(self, Standing::Counts { .. })
    }
}

/// How far below zero an account is in month `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Depth {
    pub at: u32,
    pub below: Money,
}

impl Depth {
    /// The deeper of the two, and the earlier where they are as deep.
    fn or_deeper(self, other: Depth) -> Depth {
        if other.below > self.below { other } else { self }
    }
}

/// Something the events ask of an account that it can't do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strain {
    /// An asset that withdrawals take below zero, first in month `from`, and where that is
    /// furthest: in future amounts, and in today's money, which can be an earlier month.
    Short { account: AccountId, from: u32, furthest: Depth, furthest_today: Depth },
    /// A debt with extra payments on which nothing is owed from month `from`, until more is
    /// borrowed in month `until` and that is paid off in month `again`. `unused` is what the
    /// events paid, in all, that wasn't needed.
    Cleared { account: AccountId, from: u32, until: Option<u32>, again: Option<u32>, unused: Money },
}

/// A debt's first stretch with nothing owed, as [`Strain::Cleared`] has it.
#[derive(Clone, Copy)]
struct Stretch {
    from: u32,
    until: Option<u32>,
    again: Option<u32>,
}

/// A scenario with the events that are on.
#[derive(Clone, Debug, PartialEq)]
pub struct Outlook {
    pub projection: Projection,
    /// In the accounts' order.
    pub strains: Vec<Strain>,
}

impl Data {
    pub fn life_event(&self, id: LifeEventId) -> Option<&LifeEvent> {
        self.life_events.iter().find(|e| e.id == id)
    }

    /// The events as the page lists and numbers them: by first month, then as entered.
    pub fn life_events_in_order(&self) -> Vec<&LifeEvent> {
        let mut all: Vec<&LifeEvent> = self.life_events.iter().collect();
        all.sort_by_key(|e| e.when.first());
        all
    }

    /// How many events are on `account`.
    pub fn life_events_using(&self, account: AccountId) -> usize {
        self.life_events.iter().filter(|e| e.account == account).count()
    }

    /// The months a new event can name: from the one after the latest snapshot's through 40
    /// years from it.
    pub fn life_event_months(&self) -> Option<(Date, Date)> {
        let start = self.latest_snapshot()?.date.first_of_month();
        Some((start.add_months(1), start.add_months(MAX_HORIZON_YEARS as i32 * 12)))
    }

    /// Where `event` stands against a projection of `years`. `None` before the first snapshot.
    pub fn life_event_standing(&self, event: &LifeEvent, years: u32) -> Option<Standing> {
        let start = self.latest_snapshot()?.date.first_of_month();
        let end = (years.clamp(1, MAX_HORIZON_YEARS) * 12) as i32;
        let month = |(y, m)| Date::new(y, m, 1).map(|d| start.months_until(d));
        let (Some(first), Some(last)) = (month(event.when.first()), event.when.last().map_or(Some(i32::MAX), month)) else {
            return Some(Standing::Unusable);
        };
        let account = self.account(event.account);
        Some(if last < first || !event.amount.is_positive() {
            Standing::Unusable
        } else if last < 1 {
            Standing::Before
        } else if account.is_none() {
            Standing::Deleted
        } else if account.is_some_and(|a| a.archived) {
            Standing::Archived
        } else if first > end {
            Standing::After
        } else {
            Standing::Counts { from: first.max(1) as u32, to: last.min(end) as u32, started: first < 1, cut: last > end && event.when.last().is_some() }
        })
    }

    /// `scenario` projected `years` ahead with every event that is on. `None` before the first
    /// snapshot.
    pub fn life_events_outlook(&self, scenario: &Scenario, years: u32) -> Option<Outlook> {
        let starts = self.projection_starts(scenario)?;
        let extras = self.life_event_extras(&starts, years);
        let mut short: Vec<Option<(u32, Depth, Depth)>> = vec![None; starts.len()];
        let mut cleared: Vec<Option<Stretch>> = vec![None; starts.len()];
        // Since when nothing has been owed, and what was paid that wasn't needed.
        let mut clear: Vec<(Option<u32>, f64)> = vec![(None, 0.0); starts.len()];
        let projection = simulate_with(scenario.id, &starts, &extras, years, |i, m, before, after| {
            let (a, months) = (&starts[i], &extras[i]);
            let Some(extra) = months.get(m as usize).copied() else { return };
            if a.liability {
                let owed = if before > 0.0 { before * (1.0 + a.annual_rate / 12.0) - a.monthly } else { 0.0 };
                let unused = (extra - owed.max(0.0)).max(0.0).min(extra.max(0.0));
                let paid = months[..=m as usize].iter().any(|x| *x > 0.0);
                clear[i].1 += unused;
                if after > 0.0 {
                    clear[i].0 = None;
                    if let Some(c) = &mut cleared[i] { c.until = c.until.or(Some(m)); }
                    return;
                }
                let since = *clear[i].0.get_or_insert(if before > 0.0 { m } else { m - 1 });
                match &mut cleared[i] {
                    Some(c) if c.until.is_some() => c.again = c.again.or(Some(since)),
                    None if paid => cleared[i] = Some(Stretch { from: since, until: None, again: None }),
                    _ => {}
                }
                return;
            }
            let below = -Money::from_units_f64(after);
            if below.is_positive() && months[..=m as usize].iter().any(|x| *x < 0.0) {
                let (now, today) = (Depth { at: m, below }, Depth { at: m, below: real(below, m, self.inflation_bp()) });
                let (from, most, most_today) = short[i].unwrap_or((m, now, today));
                short[i] = Some((from, most.or_deeper(now), most_today.or_deeper(today)));
            }
        });
        let strains = starts.iter().zip(short).zip(cleared.into_iter().zip(clear)).filter_map(|((a, short), (cleared, (_, unused)))| {
            let account = a.account;
            short.map(|(from, furthest, furthest_today)| Strain::Short { account, from, furthest, furthest_today })
                .or(cleared.map(|Stretch { from, until, again }| Strain::Cleared { account, from, until, again, unused: Money::from_units_f64(unused) }))
        }).collect();
        Some(Outlook { projection, strains })
    }

    /// What the events that are on add to each of `starts` in each month: empty for an account
    /// none of them is on.
    fn life_event_extras(&self, starts: &[AccountStart], years: u32) -> Vec<Vec<f64>> {
        let months = (years.clamp(1, MAX_HORIZON_YEARS) * 12) as usize + 1;
        let mut cents: Vec<Vec<i128>> = vec![Vec::new(); starts.len()];
        for e in self.life_events.iter().filter(|e| e.on) {
            let Some(Standing::Counts { from, to, .. }) = self.life_event_standing(e, years) else { continue };
            let Some(i) = starts.iter().position(|a| a.account == e.account) else { continue };
            cents[i].resize(months, 0);
            let amount = i128::from(e.amount.cents());
            for c in &mut cents[i][from as usize..=to as usize] {
                *c += if e.flow == Flow::Deposit { amount } else { -amount };
            }
        }
        cents.into_iter().map(|a| a.into_iter().map(|c| c as f64 / 100.0).collect()).collect()
    }

    // ---- Editing ----

    /// Checks an event's fields. `editing` is the event being changed: months and an archived
    /// account it already had are allowed.
    pub fn check_life_event(&self, input: &EventInput, editing: Option<LifeEventId>) -> EventErrors {
        let mut e = EventErrors::default();
        let was = editing.and_then(|id| self.life_event(id));
        let name = input.name.trim();
        if name.is_empty() {
            e.name = Some("Enter a name for the event.".into());
        } else if name.chars().count() > MAX_EVENT_NAME {
            e.name = Some(format!("Use at most {MAX_EVENT_NAME} characters."));
        }
        match input.account.and_then(|id| self.account(id)) {
            None => e.account = Some("Choose an account.".into()),
            Some(a) if a.archived && was.is_none_or(|w| w.account != a.id) => e.account = Some("Choose an account that isn\u{2019}t archived.".into()),
            Some(_) => {}
        }
        match input.amount {
            Some(a) if a.is_positive() => {}
            Some(_) => e.amount = Some("Enter a positive amount.".into()),
            None => e.amount = Some("Enter an amount.".into()),
        }
        let Some((earliest, latest)) = self.life_event_months() else { return e };
        let outside = |(y, m): YearMonth| Date::new(y, m, 1).is_none_or(|d| d < earliest || d > latest);
        let exists = |(y, m): YearMonth| Date::new(y, m, 1).is_some();
        let range = format!("Choose a month from {} through {}.", earliest.month_year(), latest.month_year());
        let first = input.when.first();
        if outside(first) && was.is_none_or(|w| w.when.first() != first || !exists(first)) {
            e.first = Some(range.clone());
        }
        if let When::Between { last, .. } = input.when {
            if last < first {
                e.last = Some("Choose the first month or a later one.".into());
            } else if outside(last) && was.is_none_or(|w| w.when.last() != Some(last) || !exists(last)) {
                e.last = Some(range);
            }
        }
        e
    }

    /// Adds an event, switched on (after `check_life_event`, which it does nothing without).
    pub fn add_life_event(&mut self, input: &EventInput) -> Option<LifeEventId> {
        let (account, amount) = (input.account?, input.amount?);
        let id = LifeEventId(self.new_id());
        self.life_events.push(LifeEvent { id, name: input.name.trim().to_owned(), account, flow: input.flow, amount, when: input.when, on: true });
        Some(id)
    }

    /// Changes an event and leaves its switch as it is.
    pub fn update_life_event(&mut self, id: LifeEventId, input: &EventInput) {
        let Some(e) = self.life_events.iter_mut().find(|e| e.id == id) else { return };
        e.name = input.name.trim().to_owned();
        e.account = input.account.unwrap_or(e.account);
        e.flow = input.flow;
        e.amount = input.amount.unwrap_or(e.amount);
        e.when = input.when;
    }

    pub fn delete_life_event(&mut self, id: LifeEventId) {
        self.life_events.retain(|e| e.id != id);
    }

    pub fn switch_life_event(&mut self, id: LifeEventId, on: bool) {
        if let Some(e) = self.life_events.iter_mut().find(|e| e.id == id) {
            e.on = on;
        }
    }
}

#[cfg(test)]
#[path = "life_events_tests.rs"]
mod tests;
