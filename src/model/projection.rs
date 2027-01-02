//! Projection data: scenarios, each a named set of per-account assumptions.

use serde::{Deserialize, Serialize};

#[cfg(test)]
pub use super::projection_rates::RateError;
pub use super::projection_edit::MAX_SCENARIO_NAME;
pub use super::projection_rates::{MAX_RATE_BP, format_rate, format_rate_percent, parse_rate};
use super::{Account, AccountCategory, AccountId, Data, Money, ScenarioId, Totals};

/// One account's assumptions in a scenario.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assumption {
    pub account: AccountId,
    /// Annual rate in basis points (725 = 7.25%): growth for assets, interest for liabilities.
    /// May be negative (a car loses value).
    pub annual_rate_bp: i32,
    /// Added each month: a contribution to an asset, a payment off a liability.
    pub monthly: Money,
}

impl Assumption {
    /// The annual rate as a fraction (0.0725).
    pub fn annual_rate(&self) -> f64 {
        f64::from(self.annual_rate_bp) / 10_000.0
    }
}

/// Which built-in scenario a scenario started as. It supplies assumptions for accounts the
/// user has not set in that scenario ([`Scenario::assumption`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioPreset {
    Conservative,
    Expected,
    Optimistic,
}

impl ScenarioPreset {
    pub const ALL: [ScenarioPreset; 3] = [ScenarioPreset::Conservative, ScenarioPreset::Expected, ScenarioPreset::Optimistic];

    pub fn name(self) -> &'static str {
        match self {
            ScenarioPreset::Conservative => "Conservative",
            ScenarioPreset::Expected => "Expected",
            ScenarioPreset::Optimistic => "Optimistic",
        }
    }

    /// The annual rate in basis points this preset assumes for an account of `category` the
    /// user has not configured. Liabilities use a typical interest rate in every preset.
    pub fn default_rate_bp(self, category: AccountCategory) -> i32 {
        let [low, mid, high] = match category {
            AccountCategory::Cash => [100, 200, 300],
            AccountCategory::Investment | AccountCategory::Retirement => [400, 600, 800],
            AccountCategory::Property => [200, 300, 400],
            AccountCategory::Vehicle => [-1500, -1200, -1000],
            // No growth is assumed for coins: the owner sets a rate if they want one.
            AccountCategory::OtherAsset | AccountCategory::Crypto => [0, 0, 0],
            AccountCategory::Mortgage => [600, 600, 600],
            AccountCategory::Loan => [700, 700, 700],
            AccountCategory::CreditCard => [2200, 2200, 2200],
            AccountCategory::OtherLiability => [500, 500, 500],
        };
        match self {
            ScenarioPreset::Conservative => low,
            ScenarioPreset::Expected => mid,
            ScenarioPreset::Optimistic => high,
        }
    }
}

/// A named set of assumptions, drawn as one line on the projection chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub id: ScenarioId,
    pub name: String,
    /// The built-in whose default rates it uses for accounts the user hasn't set
    /// ([`Scenario::assumption`]). Kept through renames. The three defaults have their own; a
    /// scenario made with "New scenario" gets `Expected` (so it starts from sensible rates rather
    /// than 0% everywhere) and a duplicate keeps its original's. `None` means every unset
    /// account grows at 0% with nothing monthly; the app never makes one, but a file may hold it.
    #[serde(default)]
    pub preset: Option<ScenarioPreset>,
    /// Per-account assumptions the user has set. Accounts without one use
    /// [`Scenario::assumption`]'s fallback.
    #[serde(default)]
    pub assumptions: Vec<Assumption>,
}

impl Scenario {
    /// Replace just this account's assumptions in the scenario.
    pub fn set_assumption(&mut self, a: Assumption) {
        match self.assumptions.iter_mut().find(|x| x.account == a.account) {
            Some(x) => *x = a,
            None => self.assumptions.push(a),
        }
    }

    /// The assumption for `account`: the one the user set, else the preset's default rate (0%
    /// with no preset) and no monthly amount.
    pub fn assumption(&self, account: &Account) -> Assumption {
        self.assumptions.iter().find(|a| a.account == account.id).copied().unwrap_or_else(|| self.default_assumption(account))
    }

    /// What `account` assumes when the user hasn't set anything: the preset's rate for its
    /// category (0% with no preset) and no monthly amount.
    pub fn default_assumption(&self, account: &Account) -> Assumption {
        Assumption {
            account: account.id,
            annual_rate_bp: self.preset.map_or(0, |p| p.default_rate_bp(account.category)),
            monthly: Money::ZERO,
        }
    }

    /// Whether the user has set `account`'s assumption in this scenario (rather than the default).
    pub fn is_custom(&self, account: AccountId) -> bool {
        self.assumptions.iter().any(|a| a.account == account)
    }
}

// ---- The engine ----

/// The longest projection, in years.
pub const MAX_HORIZON_YEARS: u32 = 40;
/// How far ahead a liability's payoff is looked for: a century.
const PAYOFF_SEARCH_MONTHS: u32 = 1_200;
/// Below half a cent, a balance is zero (float dust after the last payment).
const DUST: f64 = 0.005;

/// One account going into a projection: where it starts and what each month does to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccountStart {
    pub account: AccountId,
    pub liability: bool,
    /// In currency units (dollars), not cents.
    pub balance: f64,
    /// A fraction a year (0.065), compounded monthly.
    pub annual_rate: f64,
    /// Contribution (asset) or payment (liability) each month, in units.
    pub monthly: f64,
}

impl AccountStart {
    /// `assumption`'s account from `balance`, in the engine's units.
    pub fn new(liability: bool, balance: Money, assumption: &Assumption) -> AccountStart {
        AccountStart {
            account: assumption.account,
            liability,
            balance: balance.to_units_f64(),
            annual_rate: assumption.annual_rate(),
            monthly: assumption.monthly.to_units_f64(),
        }
    }

    /// The balance a month after `balance`.
    ///
    /// - An asset grows (or shrinks, at a negative rate) by a twelfth of its annual rate, then
    ///   receives the contribution. Shrinking never takes it below zero; a balance at or below
    ///   zero doesn't compound.
    /// - A liability accrues a twelfth of its rate in interest, then the payment comes off; it
    ///   stops at zero, and once at zero (or with nothing owed) stays there: the payment stops.
    pub fn step(&self, balance: f64) -> f64 {
        self.step_with(balance, 0.0)
    }

    /// [`AccountStart::step`] in a month with `extra` besides the monthly amount (life events,
    /// `model::life_events`): above zero it is a deposit, or a payment off a debt; below zero a
    /// withdrawal, or more borrowed. It lands with the monthly amount, after the month's growth
    /// or interest.
    ///
    /// - A withdrawal counts in full, so an asset can go below zero; it doesn't compound there.
    /// - With nothing owed a payment does nothing, and borrowing adds to the debt: the monthly
    ///   payment starts again the month after.
    pub fn step_with(&self, balance: f64, extra: f64) -> f64 {
        let r = self.annual_rate / 12.0;
        if self.liability {
            if balance <= 0.0 {
                return balance - extra.min(0.0);
            }
            // Only the final balance has a half-cent cutoff. Even a fraction of
            // a cent paid off the principal changes next month's interest.
            let owed = balance + (balance * r - self.monthly) - extra;
            if owed < DUST { 0.0 } else { owed }
        } else {
            let grown = if balance > 0.0 { (balance * (1.0 + r)).max(0.0) } else { balance };
            grown + self.monthly + extra
        }
    }

    /// When a liability is paid off at these terms (`None` for an asset).
    pub fn payoff(&self) -> Option<Payoff> {
        if !self.liability {
            return None;
        }
        if self.balance <= 0.0 {
            return Some(Payoff::Clear);
        }
        // Use the very same unrounded interest and payment as the projection.
        // An unchanged balance repeats forever. A growing one can never fall.
        let mut b = self.balance;
        for month in 1..=PAYOFF_SEARCH_MONTHS {
            let next = self.step(b);
            if next <= 0.0 {
                return Some(Payoff::InMonths(month));
            }
            if next >= b {
                return Some(if next > b { Payoff::Grows } else { Payoff::Never });
            }
            b = next;
        }
        Some(Payoff::Beyond)
    }
}

/// When a liability reaches zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payoff {
    /// Nothing owed at the start.
    Clear,
    /// Paid off after this many months.
    InMonths(u32),
    /// The payment outpaces the interest, but it would take more than a century.
    Beyond,
    /// The payment only matches the interest (or both are zero): the balance never falls.
    Never,
    /// The payment is less than the interest: the balance grows every month, without end.
    Grows,
}

/// One account's path through a projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccountProjection {
    pub account: AccountId,
    pub liability: bool,
    pub start: Money,
    /// The balance at the end of the horizon.
    pub end: Money,
    /// Liabilities only, and not worked out for one that life events change.
    pub payoff: Option<Payoff>,
}

/// A scenario's projection: totals for every month of the horizon.
#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    pub scenario: ScenarioId,
    /// Assets, liabilities and net worth now (index 0) and after each month: `12 × years + 1`.
    pub points: Vec<Totals>,
    pub accounts: Vec<AccountProjection>,
}

impl Projection {
    /// The totals after `month` months (clamped to the horizon).
    pub fn at_month(&self, month: u32) -> Totals {
        let i = (month as usize).min(self.points.len().saturating_sub(1));
        self.points.get(i).copied().unwrap_or_default()
    }

    /// The totals after `years` years.
    pub fn at_year(&self, years: u32) -> Totals {
        self.at_month(years * 12)
    }

    pub fn start(&self) -> Totals {
        self.at_month(0)
    }

    pub fn end(&self) -> Totals {
        self.points.last().copied().unwrap_or_default()
    }

    /// The horizon in whole years.
    pub fn years(&self) -> u32 {
        (self.points.len().saturating_sub(1) / 12) as u32
    }

    pub fn account(&self, id: AccountId) -> Option<&AccountProjection> {
        self.accounts.iter().find(|a| a.account == id)
    }

    /// Liabilities whose payment doesn't cover their interest.
    pub fn growing_debts(&self) -> impl Iterator<Item = AccountId> + '_ {
        self.accounts.iter().filter(|a| a.payoff == Some(Payoff::Grows)).map(|a| a.account)
    }
}

/// Steps every account `years × 12` months. Totals are summed in `f64` and rounded to cents
/// once per point; net worth is assets minus liabilities in cents.
pub fn simulate(scenario: ScenarioId, starts: &[AccountStart], years: u32) -> Projection {
    simulate_with(scenario, starts, &[], years, |_, _, _, _| {})
}

/// [`simulate`] with something extra in some months: `extras[i][m]` is account `i`'s in month
/// `m` ([`AccountStart::step_with`]), and an account with none has an empty list or none.
/// `each(i, m, before, after)` hears every account's balance around every month.
pub fn simulate_with(scenario: ScenarioId, starts: &[AccountStart], extras: &[Vec<f64>], years: u32, mut each: impl FnMut(usize, u32, f64, f64)) -> Projection {
    let months = years.clamp(1, MAX_HORIZON_YEARS) * 12;
    let mut balances: Vec<f64> = starts.iter().map(|a| a.balance).collect();
    let mut payoffs: Vec<Option<Payoff>> = starts.iter()
        .map(|a| (a.liability && a.balance <= 0.0).then_some(Payoff::Clear))
        .collect();
    let mut points = Vec::with_capacity(months as usize + 1);
    let sum = |assets: f64, liabilities: f64| {
        let (assets, liabilities) = (Money::from_units_f64(assets), Money::from_units_f64(liabilities));
        Totals { assets, liabilities, net_worth: assets - liabilities }
    };
    let (mut assets, mut liabilities) = (0.0, 0.0);
    for a in starts {
        if a.liability { liabilities += a.balance } else { assets += a.balance }
    }
    points.push(sum(assets, liabilities));
    for m in 1..=months {
        let (mut assets, mut liabilities) = (0.0, 0.0);
        for (i, ((a, b), payoff)) in starts.iter().zip(balances.iter_mut()).zip(payoffs.iter_mut()).enumerate() {
            let prev = *b;
            let extra = extras.get(i).and_then(|e| e.get(m as usize)).copied().unwrap_or(0.0);
            let next = a.step_with(prev, extra);
            *b = next;
            each(i, m, prev, next);
            if a.liability {
                liabilities += next;
                if payoff.is_none() {
                    if next <= 0.0 {
                        *payoff = Some(Payoff::InMonths(m));
                    } else if next >= prev {
                        *payoff = Some(if next > prev { Payoff::Grows } else { Payoff::Never });
                    }
                }
            } else {
                assets += next;
            }
        }
        points.push(sum(assets, liabilities));
    }
    let accounts = starts
        .iter()
        .zip(&balances)
        .zip(payoffs)
        .enumerate()
        .map(|(i, ((a, end), mut payoff))| {
            if extras.get(i).is_some_and(|e| !e.is_empty()) {
                payoff = None;
            } else if a.liability && payoff.is_none() {
                let mut b = *end;
                for m in (months + 1)..=PAYOFF_SEARCH_MONTHS {
                    let next = a.step(b);
                    if next <= 0.0 {
                        payoff = Some(Payoff::InMonths(m));
                        break;
                    }
                    if next >= b {
                        payoff = Some(if next > b { Payoff::Grows } else { Payoff::Never });
                        break;
                    }
                    b = next;
                }
                if payoff.is_none() {
                    payoff = Some(Payoff::Beyond);
                }
            }
            AccountProjection {
                account: a.account,
                liability: a.liability,
                start: Money::from_units_f64(a.balance),
                end: Money::from_units_f64(*end),
                payoff,
            }
        })
        .collect();
    Projection { scenario, points, accounts }
}

/// Milestone years within a horizon: 1, 5, 10, 20, 30, 40 up to it, and always the horizon.
pub fn milestone_years(horizon: u32) -> Vec<u32> {
    let horizon = horizon.clamp(1, MAX_HORIZON_YEARS);
    let mut years: Vec<u32> = [1, 5, 10, 20, 30, 40].into_iter().filter(|y| *y < horizon).collect();
    years.push(horizon);
    years
}

impl Data {
    /// What a projection of `scenario` is made of: every active account with its balance in the
    /// latest snapshot (`None` if that snapshot lacks it) and the scenario's assumption, then
    /// every archived account that still has a balance there, held at it (0%, nothing monthly).
    /// So the projection's "now" is the net worth Net worth shows. `None` before the first
    /// snapshot.
    pub fn projection_accounts(&self, scenario: &Scenario) -> Option<Vec<(&Account, Option<Money>, Assumption)>> {
        let snapshot = self.latest_snapshot()?;
        let active = self.active_accounts().map(|a| (a, snapshot.balance(a.id), scenario.assumption(a)));
        let held = self.held_accounts().map(|(a, balance)| (a, Some(balance), Assumption { account: a.id, ..Assumption::default() }));
        Some(active.chain(held).collect())
    }

    /// [`Data::projection_accounts`] as the engine takes them: an account with no balance starts
    /// at zero.
    pub fn projection_starts(&self, scenario: &Scenario) -> Option<Vec<AccountStart>> {
        let accounts = self.projection_accounts(scenario)?;
        Some(accounts.into_iter().map(|(a, balance, assumption)| AccountStart::new(a.is_liability(), balance.unwrap_or_default(), &assumption)).collect())
    }

    /// Archived accounts with a non-zero balance in the latest snapshot, and that balance:
    /// projections hold them flat so they still count in net worth.
    pub fn held_accounts(&self) -> impl Iterator<Item = (&Account, Money)> {
        let snapshot = self.latest_snapshot();
        self.accounts
            .iter()
            .filter(|a| a.archived)
            .filter_map(move |a| snapshot.and_then(|s| s.balance(a.id)).filter(|m| !m.is_zero()).map(|m| (a, m)))
    }

    /// `scenario` projected `years` ahead from the latest snapshot.
    pub fn project(&self, scenario: &Scenario, years: u32) -> Option<Projection> {
        Some(simulate(scenario.id, &self.projection_starts(scenario)?, years))
    }

    /// Every scenario projected, in order. Empty before the first snapshot.
    pub fn project_all(&self, years: u32) -> Vec<Projection> {
        self.scenarios.iter().filter_map(|s| self.project(s, years)).collect()
    }
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;
