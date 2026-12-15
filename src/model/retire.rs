//! Retirement: can I retire at the age I'd like, and how early could I? A year-by-year test
//! from this book's accounts, with a rate of tax per kind of money typed by the user (no tax
//! tables). An estimate, not financial or tax advice.
//!
//! **The arithmetic** (nominal money in `f64`, shown in today's money, rounded at the edge):
//!
//! - *Years.* Year `t = 0` is this year; everyone is `t` years older in year `t`. The household
//!   is retired once everyone has reached their retirement age (someone already past theirs
//!   retires now). The money has to pay for every year up to, not including, the year the
//!   youngest person reaches the end age.
//! - *The earliest age* moves the typed ages by the same number of years, earlier or later,
//!   and takes the first move whose plan lasts. Nobody retires before their age now: each
//!   person moves earlier until they reach now and stays there ([`retire_ages`]; the owner's
//!   calls, 14 and 15 December 2026). While anyone's typed age is still ahead of them, only
//!   they move; someone at or past their typed age retires now whatever the move, in the ages
//!   reported too. The moves run from the one that brings the *last* of those ahead to now
//!   (everyone retiring now) to the one that takes the first of them to the oldest age
//!   allowed. When nobody is ahead, everyone retires now, or everyone moves the same
//!   number of years later from their age now (never from a typed age that has passed);
//!   someone already at the oldest age allowed stays at now and bounds nothing. Retirement
//!   ages set to the answer give exactly the plan it was found with, and the same answer
//!   again: someone the answer brought to now is no longer ahead, and for those still ahead
//!   the new moves are the old search's, which all came short.
//! - *Before retirement* each counted account moves as in Projections under the chosen
//!   scenario, month by month (`AccountStart::step`: a twelfth of its annual rate, then its
//!   monthly amount), so the two pages agree. Debts and accounts not counted are left out, and
//!   an account below zero (only a file can make one) counts as nothing, here and at
//!   retirement.
//! - *At retirement* the accounts pool into three kinds of money by their tax treatment:
//!   taxed on gains (a brokerage account), taxed as income (a 401(k), an IRA), not taxed (a
//!   Roth, an HSA, cash).
//! - *Cost basis* (the owner's call, 14 December 2026, replacing "the gains rate on the whole
//!   withdrawal"). Money taxed on gains carries a basis `B`. It starts as what the counted
//!   gains-taxed accounts' holdings cost, where a holding has a cost (each counted no higher
//!   than its value, an account's no higher than its balance); a holding with no cost, and the
//!   part of a balance not in holdings, have no known basis and count as all gain (the
//!   cautious reading). Every contribution before retirement adds to `B`; growth doesn't. A
//!   negative monthly amount (only a file can hold one) comes off after the month's growth,
//!   so it takes the share `|m| ÷ grown balance` of `B` with it.
//! - *Each retired year*, at its start: spending is `12 × monthly spending × (1 + inflation)^t`
//!   (typed in today's money, rising with inflation). Other income then running is inflated the
//!   same way, and a taxed income loses the income rate. What income doesn't cover is taken
//!   from savings in a fixed order: gains-taxed money, then income-taxed, then untaxed. Money
//!   taxed as income loses its rate `τ` on all of a withdrawal; money taxed on gains, worth `V`
//!   with basis `B`, loses the gains rate on the gain only, the part `g = max(0, 1 − B/V)` of
//!   what comes out, so its rate is `τ·g`. To leave `x` after a rate `ρ` the withdrawal is
//!   **grossed up**: `W = x / (1 − ρ)` comes out and `W·ρ` of it is tax. A withdrawal `W` from
//!   gains-taxed money takes its share of the basis with it: `B` falls by `W·B/V`. A pot that
//!   can't cover the year is emptied and the rest comes from the next. Income beyond the
//!   year's spending is not saved. What is left then grows for the year at the
//!   after-retirement rate (the basis doesn't).
//! - *Today's money.* A nominal amount in year `t` is divided by `(1 + inflation)^t`: a real
//!   return, not a nominal one, is what the chart and table show.
//! - *The 4% rule*, as a cross-check only: savings at retirement (today's money) against 25
//!   times a year's spending. It knows nothing of taxes, other income or the end age.
//!
//! Worked example, no known cost (`retire_tests.rs`): $10,000 gains-taxed at 10%, $20,000
//! income-taxed at 20%, $11,000 untaxed, $1,000 a month, no growth or inflation, retiring now
//! at 60 until 63. With no basis all of a gains withdrawal is gain (`g = 1`). Year 1: 10,000
//! out of the first pot leaves 9,000 after tax; the other 3,000 takes 3,750 from the second.
//! Year 2: 15,000 from the second for 12,000. Year 3: its last 1,250 gives 1,000 and the
//! untaxed pot gives 11,000. Nothing is left, and nothing was missed.
//!
//! Worked example with a cost: $20,000 gains-taxed whose holdings cost $15,000, at 10%, and
//! $20,000 untaxed; $1,000 a month, no growth or inflation, 60 until 63.
//!
//! ```text
//! year 1  g = 1 − 15,000/20,000 = 0.25, rate 10% × 0.25 = 2.5%
//!         W = 12,000 / 0.975 = 12,307.69, tax 307.69
//!         B = 15,000 − 12,307.69 × 0.75 = 5,769.23;  V = 7,692.31   (g stays 0.25)
//! year 2  7,692.31 left gives 7,500 (tax 192.31); 4,500 from the untaxed pot
//! year 3  12,000 from the untaxed pot, 3,500 left
//! ```
//!
//! Taxing the whole withdrawal (the rule before) left $2,000: $1,500 less.

use serde::{Deserialize, Serialize};

use super::projection::AccountStart;
use super::{Account, AccountCategory, AccountId, Money, ScenarioId};

/// How withdrawals from an account are taxed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxTreatment {
    /// Taxed on gains: a brokerage account.
    Taxable,
    /// Taxed as income: a 401(k), a traditional IRA.
    Deferred,
    /// Not taxed: a Roth, an HSA, cash.
    Free,
}

impl TaxTreatment {
    /// The order money is spent in.
    pub const ALL: [TaxTreatment; 3] = [TaxTreatment::Taxable, TaxTreatment::Deferred, TaxTreatment::Free];

    pub fn label(self) -> &'static str {
        match self {
            TaxTreatment::Taxable => "Taxed on gains",
            TaxTreatment::Deferred => "Taxed as income",
            TaxTreatment::Free => "Not taxed",
        }
    }

    /// The sensible guess for an account that hasn't been asked about.
    pub fn guess(a: &Account) -> TaxTreatment {
        let name = a.name.to_lowercase();
        if name.contains("roth") || name.contains("hsa") || name.contains("health savings") || name.contains("529") {
            return TaxTreatment::Free;
        }
        match a.category {
            AccountCategory::Retirement => TaxTreatment::Deferred,
            AccountCategory::Cash => TaxTreatment::Free,
            _ => TaxTreatment::Taxable,
        }
    }

    fn index(self) -> usize {
        match self {
            TaxTreatment::Taxable => 0,
            TaxTreatment::Deferred => 1,
            TaxTreatment::Free => 2,
        }
    }
}

/// Upper limit for entered and suggested retirement ages.
pub const MAX_RETIRE_AGE: u32 = 110;

/// One person: the year they were born (their age follows the calendar) and the age they
/// would like to retire at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retiree {
    #[serde(default)]
    pub name: String,
    pub born: i32,
    pub retire_age: u32,
}

/// Other income in retirement: an amount a month in today's money, from an age of one of the
/// people, to an age or for life.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Income {
    pub id: u64,
    pub name: String,
    pub monthly: Money,
    /// Whose age `from_age` and `to_age` are: 0 or 1.
    #[serde(default)]
    pub person: usize,
    pub from_age: u32,
    /// The age it stops at (not paid in that year); `None`: for life.
    #[serde(default)]
    pub to_age: Option<u32>,
    /// Taxed at the income rate.
    #[serde(default)]
    pub taxed: bool,
}

/// The page's inputs, saved with the book.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Retirement {
    /// One or two people; empty until the page is first filled in.
    pub people: Vec<Retiree>,
    /// What the household expects to spend each month, in today's money.
    pub monthly_spend: Money,
    pub inflation_bp: i32,
    pub end_age: u32,
    /// The scenario that grows the accounts until retirement (`None`: Expected, else the first).
    pub scenario: Option<ScenarioId>,
    /// Growth a year after retirement.
    pub growth_after_bp: i32,
    /// Federal and state combined, on money taxed as income.
    pub income_tax_bp: i32,
    /// Federal and state combined, on money taxed on its gains.
    pub gains_tax_bp: i32,
    /// Accounts whose "counts toward retirement" tick differs from the default for their kind.
    pub counted: Vec<(AccountId, bool)>,
    pub incomes: Vec<Income>,
}

impl Default for Retirement {
    fn default() -> Retirement {
        Retirement {
            people: Vec::new(),
            monthly_spend: Money::ZERO,
            inflation_bp: 300,
            end_age: 95,
            scenario: None,
            growth_after_bp: 400,
            income_tax_bp: 2_200,
            gains_tax_bp: 1_500,
            counted: Vec::new(),
            incomes: Vec::new(),
        }
    }
}

impl Retirement {
    pub fn is_default(&self) -> bool {
        *self == Retirement::default()
    }

    /// Whether the test can run: someone, and something to spend.
    pub fn is_ready(&self) -> bool {
        !self.people.is_empty() && self.monthly_spend.is_positive()
    }

    /// The rate withdrawals of `kind` lose, as a fraction.
    pub fn rate(&self, kind: TaxTreatment) -> f64 {
        match kind {
            TaxTreatment::Taxable => f64::from(self.gains_tax_bp) / 10_000.0,
            TaxTreatment::Deferred => f64::from(self.income_tax_bp) / 10_000.0,
            TaxTreatment::Free => 0.0,
        }
    }
}

/// An account as the test sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pot {
    pub start: AccountStart,
    pub kind: TaxTreatment,
    /// The known cost basis of money taxed on gains: what its holdings with a cost cost (each
    /// no more than its value, the whole no more than the balance). Zero is "all gain".
    /// Contributions before retirement add to it. Unused for the other kinds.
    pub basis: f64,
}

/// One year of the test, in today's money.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YearRow {
    pub year: i32,
    /// Each person's age that year.
    pub ages: Vec<u32>,
    pub retired: bool,
    /// Savings at the start of the year.
    pub start: Money,
    pub spending: Money,
    /// Other income after its tax.
    pub income: Money,
    /// Taken out of savings, tax included.
    pub withdrawn: Money,
    /// The tax in `withdrawn`.
    pub tax: Money,
    /// Spending that nothing was left to pay.
    pub unmet: Money,
    /// Savings at the end of the year.
    pub end: Money,
}

/// The test for one retirement timing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Years from now until the household is retired.
    pub years_to_retire: u32,
    pub rows: Vec<YearRow>,
    /// Savings on the day of retirement, in today's money.
    pub at_retirement: Money,
    /// The first person's age in the year the money runs out; `None`: it lasts.
    pub runs_out_at: Option<u32>,
}

impl Plan {
    /// Whether any retired year was tested. A retirement at or past the end age (or pushed
    /// there for one of two people) has none: nothing was asked of the money.
    pub fn tested(&self) -> bool {
        self.rows.iter().any(|r| r.retired)
    }

    /// The money paid for every retired year, and there was at least one: a plan that tests
    /// no retired year doesn't "last".
    pub fn lasts(&self) -> bool {
        self.tested() && self.runs_out_at.is_none()
    }

    /// What is left at the end, in today's money.
    pub fn left(&self) -> Money {
        self.rows.last().map(|r| r.end).unwrap_or_default()
    }
}

/// The 4% rule's figures, in today's money.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FourPercent {
    /// 25 times a year's spending.
    pub needs: Money,
    /// Savings at the retirement asked for.
    pub has: Money,
}

impl FourPercent {
    pub fn enough(&self) -> bool {
        self.has >= self.needs
    }
}

/// The page's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The plan at the ages asked for.
    pub asked: Plan,
    /// The ages the plan as asked retires each person at: the age typed, or the age now for
    /// someone already past it ([`retire_ages`]).
    pub asked_ages: Vec<u32>,
    /// Each person's age at the earliest retirement that lasts (none earlier than their age
    /// now); `None`: none found before the end age. Retirement ages set to these give the plan
    /// this was found with.
    pub earliest: Option<Vec<u32>>,
    pub four_percent: FourPercent,
}

/// The age each person retires at when the typed ages move by `shift` years: never before
/// their age now. While anyone's typed age is still ahead of them, those people retire at
/// their typed age moved (at the earliest now) and everyone else, at or past their typed age,
/// retires now whatever the shift. With nobody ahead the household retires
/// `shift − least_past` years from now ([`plan`]'s years to retire for that shift), and
/// everyone moves that many years on from their age now; someone already at the oldest age
/// allowed stays at now.
pub fn retire_ages(r: &Retirement, this_year: i32, shift: i32) -> Vec<u32> {
    if r.people.iter().any(|p| ahead(p, this_year)) {
        return r
            .people
            .iter()
            .map(|p| {
                let now = age_in(p, this_year);
                if ahead(p, this_year) { (p.retire_age as i32 + shift).max(now) as u32 } else { now as u32 }
            })
            .collect();
    }
    let later = (shift - least_past(r, this_year)).max(0);
    r.people
        .iter()
        .map(|p| {
            let now = age_in(p, this_year);
            if now < MAX_RETIRE_AGE as i32 { (now + later) as u32 } else { now as u32 }
        })
        .collect()
}

/// With nobody ahead: how far past their typed age the person nearest to it is (zero or
/// more). At that shift [`plan`] retires the household now, and each year more a year later.
fn least_past(r: &Retirement, this_year: i32) -> i32 {
    r.people.iter().map(|p| age_in(p, this_year) - p.retire_age as i32).min().unwrap_or(0).max(0)
}

/// A person's age in `this_year` (never below zero).
fn age_in(p: &Retiree, this_year: i32) -> i32 {
    (this_year - p.born).max(0)
}

/// Whether a person's typed age is still ahead of them (someone exactly at it isn't).
fn ahead(p: &Retiree, this_year: i32) -> bool {
    (p.retire_age as i32) > age_in(p, this_year)
}

/// Runs the test: `shift` moves everyone's retirement by that many years (negative: earlier).
pub fn plan(r: &Retirement, pots: &[Pot], this_year: i32, shift: i32) -> Plan {
    let age_now = |p: &Retiree| (this_year - p.born).max(0) as u32;
    let to_retire = r.people.iter().map(|p| (p.retire_age as i32 + shift - age_now(p) as i32).max(0) as u32).max().unwrap_or(0);
    let youngest = r.people.iter().map(age_now).min().unwrap_or(0);
    let horizon = r.end_age.saturating_sub(youngest).max(to_retire);
    let inflation = f64::from(r.inflation_bp) / 10_000.0;
    let growth = f64::from(r.growth_after_bp) / 10_000.0;
    let real = |nominal: f64, t: u32| Money::from_units_f64(nominal / (1.0 + inflation).powi(t as i32));
    let mut accounts: Vec<f64> = pots.iter().map(|p| p.start.balance.max(0.0)).collect();
    let mut bases: Vec<f64> = pots.iter().map(|p| if p.kind == TaxTreatment::Taxable { p.basis.clamp(0.0, p.start.balance.max(0.0)) } else { 0.0 }).collect();
    let mut pools = [0.0f64; 3];
    // The gains-taxed pool's cost basis.
    let mut basis = 0.0f64;
    let mut out = Plan { years_to_retire: to_retire, rows: Vec::new(), at_retirement: Money::ZERO, runs_out_at: None };
    // An account below zero (only a file can make one) counts as nothing, before and after.
    let total = |accounts: &[f64], pools: &[f64; 3], retired: bool| if retired { pools.iter().sum::<f64>() } else { accounts.iter().map(|b| b.max(0.0)).sum::<f64>() };
    for t in 0..horizon {
        let retired = t >= to_retire;
        if t == to_retire {
            for ((p, b), cost) in pots.iter().zip(&accounts).zip(&bases) {
                if *b > 0.0 {
                    pools[p.kind.index()] += b;
                    if p.kind == TaxTreatment::Taxable {
                        basis += cost;
                    }
                }
            }
            out.at_retirement = real(pools.iter().sum(), t);
        }
        let mut row = YearRow {
            year: this_year + t as i32,
            ages: r.people.iter().map(|p| age_now(p) + t).collect(),
            retired,
            start: real(total(&accounts, &pools, retired), t),
            spending: Money::ZERO,
            income: Money::ZERO,
            withdrawn: Money::ZERO,
            tax: Money::ZERO,
            unmet: Money::ZERO,
            end: Money::ZERO,
        };
        if retired {
            let up = (1.0 + inflation).powi(t as i32);
            let spending = 12.0 * r.monthly_spend.to_units_f64() * up;
            let income: f64 = r
                .incomes
                .iter()
                .filter(|i| {
                    let age = r.people.get(i.person).or(r.people.first()).map(age_now).unwrap_or(0) + t;
                    age >= i.from_age && i.to_age.is_none_or(|to| age < to)
                })
                .map(|i| 12.0 * i.monthly.to_units_f64() * up * if i.taxed { 1.0 - r.rate(TaxTreatment::Deferred) } else { 1.0 })
                .sum();
            let mut need = (spending - income).max(0.0);
            let (mut withdrawn, mut tax) = (0.0, 0.0);
            for kind in TaxTreatment::ALL {
                let pool = &mut pools[kind.index()];
                if need <= 0.0 || *pool <= 0.0 {
                    continue;
                }
                // Money taxed on gains is taxed only on its gain: the part 1 − B/V of what
                // comes out (never below zero), at the gains rate.
                let gain = if kind == TaxTreatment::Taxable { (1.0 - basis / *pool).clamp(0.0, 1.0) } else { 1.0 };
                let keep = 1.0 - r.rate(kind) * gain;
                if keep <= 0.0 {
                    continue;
                }
                // Grossed up: to leave `need` after tax, `need / keep` has to come out.
                let gross = (need / keep).min(*pool);
                if kind == TaxTreatment::Taxable {
                    // The basis goes out with the withdrawal, in proportion: W × B/V.
                    basis -= gross * basis / *pool;
                }
                *pool -= gross;
                withdrawn += gross;
                tax += gross * (1.0 - keep);
                need -= gross * keep;
            }
            if need > 0.005 && out.runs_out_at.is_none() {
                out.runs_out_at = Some(row.ages.first().copied().unwrap_or(0));
            }
            for pool in &mut pools {
                *pool *= 1.0 + growth;
            }
            row.spending = real(spending, t);
            row.income = real(income, t);
            row.withdrawn = real(withdrawn, t);
            row.tax = real(tax, t);
            row.unmet = real(need.max(0.0), t);
        } else {
            for ((p, b), cost) in pots.iter().zip(accounts.iter_mut()).zip(bases.iter_mut()) {
                for _ in 0..12 {
                    *b = p.start.step(*b);
                    // A contribution adds to the basis, growth doesn't; money taken out
                    // (only a file can say so) takes its share of the basis with it: the step
                    // grows the balance first and then takes the amount, so the share is
                    // |m| over the grown balance.
                    let m = p.start.monthly;
                    let grown = *b - m;
                    if m >= 0.0 {
                        *cost += m;
                    } else if grown > 0.0 {
                        *cost = (*cost * (1.0 + m / grown)).max(0.0);
                    }
                }
            }
        }
        row.end = real(total(&accounts, &pools, retired), t + 1);
        out.rows.push(row);
    }
    if to_retire >= horizon {
        // Never retired within the horizon: nothing was tested.
        out.at_retirement = real(accounts.iter().map(|b| b.max(0.0)).sum(), horizon);
    }
    out
}

/// The plan as asked, the earliest retirement that lasts, and the 4% rule beside them.
pub fn answer(r: &Retirement, pots: &[Pot], this_year: i32) -> Answer {
    let asked = plan(r, pots, this_year, 0);
    // While anyone's typed age is ahead of them, move those people's ages together, from the
    // shift that brings the last of them to now (everyone retiring now) to the one that takes
    // the first of them to the oldest age allowed; everyone else retires now at every shift
    // ([`retire_ages`]). With nobody ahead, everyone retires now at the first shift (the same
    // plan as asked) and all who still can move later from their age now, a year a shift, up
    // to the first of them reaching the oldest age allowed. Either way the search includes
    // the plan as asked.
    let ahead: Vec<&Retiree> = r.people.iter().filter(|p| ahead(p, this_year)).collect();
    let oldest = MAX_RETIRE_AGE as i32;
    let (soonest, latest) = if ahead.is_empty() {
        let now = least_past(r, this_year);
        let room = r.people.iter().map(|p| age_in(p, this_year)).filter(|age| *age < oldest).map(|age| oldest - age).min().unwrap_or(0);
        (now, now + room)
    } else {
        let soonest = ahead.iter().map(|p| age_in(p, this_year) - p.retire_age as i32).min().unwrap_or(0).min(0);
        (soonest, ahead.iter().map(|p| oldest - p.retire_age as i32).min().unwrap_or(0).max(0))
    };
    let earliest = (!r.people.is_empty()).then(|| (soonest..=latest).find(|&shift| plan(r, pots, this_year, shift).lasts())).flatten()
        .map(|shift| retire_ages(r, this_year, shift));
    let needs = Money::from_cents(r.monthly_spend.cents().saturating_mul(12 * 25));
    Answer { four_percent: FourPercent { needs, has: asked.at_retirement }, asked_ages: retire_ages(r, this_year, 0), asked, earliest }
}

#[cfg(test)]
#[path = "retire_tests.rs"]
mod tests;
