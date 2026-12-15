//! Projection data: scenarios, each a named set of per-account assumptions.

use serde::{Deserialize, Serialize};

use std::fmt;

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

// ---- Rates as people type them ----

/// The largest rate either way, in basis points: ±50% a year. Anything beyond is a typo.
pub const MAX_RATE_BP: i32 = 5_000;

/// Why a typed rate was refused. `Display` is the inline message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateError {
    Empty,
    Invalid,
    TooManyDecimals,
    OutOfRange,
}

impl fmt::Display for RateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RateError::Empty => "Enter a rate, like 6.5.",
            RateError::Invalid => "Enter a number, like 6.5 or −12.",
            RateError::TooManyDecimals => "Use at most two decimal places.",
            RateError::OutOfRange => "Enter a rate between −50% and 50%.",
        })
    }
}

/// Parses a yearly percent as typed (`6.5`, `6.5%`, `-12`, `−1.25`, `+3`) into basis points.
pub fn parse_rate(input: &str) -> Result<i32, RateError> {
    let mut s = input.trim();
    if s.is_empty() {
        return Err(RateError::Empty);
    }
    s = s.strip_suffix('%').map_or(s, str::trim_end);
    let mut negative = false;
    if let Some(r) = s.strip_prefix(['-', super::MINUS]) {
        negative = true;
        s = r.trim_start();
    } else if let Some(r) = s.strip_prefix('+') {
        s = r.trim_start();
    }
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    let digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && frac.is_empty()) || !digits(whole) || !digits(frac) {
        return Err(RateError::Invalid);
    }
    if frac.len() > 2 {
        return Err(RateError::TooManyDecimals);
    }
    if whole.len() > 4 {
        return Err(RateError::OutOfRange);
    }
    let whole: i32 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| RateError::Invalid)? };
    let frac: i32 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i32>().map_err(|_| RateError::Invalid)? * 10,
        _ => frac.parse().map_err(|_| RateError::Invalid)?,
    };
    let bp = whole * 100 + frac;
    if bp > MAX_RATE_BP {
        return Err(RateError::OutOfRange);
    }
    Ok(if negative { -bp } else { bp })
}

/// A rate for an input field: `6.5`, `-12`, `0`, `6.25` (no `%`, ASCII minus, so it parses back).
pub fn format_rate(bp: i32) -> String {
    let sign = if bp < 0 { "-" } else { "" };
    let abs = bp.unsigned_abs();
    let (whole, frac) = (abs / 100, abs % 100);
    match frac {
        0 => format!("{sign}{whole}"),
        f if f % 10 == 0 => format!("{sign}{whole}.{}", f / 10),
        f => format!("{sign}{whole}.{f:02}"),
    }
}

/// A rate for reading: `6.5%`, `−12%`.
pub fn format_rate_percent(bp: i32) -> String {
    let body = format!("{}%", format_rate(bp.saturating_abs()));
    if bp < 0 { format!("{}{body}", super::MINUS) } else { body }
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
    /// The balance a month after `balance`.
    ///
    /// - An asset grows (or shrinks, at a negative rate) by a twelfth of its annual rate, then
    ///   receives the contribution. Shrinking never takes it below zero; a balance at or below
    ///   zero doesn't compound.
    /// - A liability accrues a twelfth of its rate in interest, then the payment comes off; it
    ///   stops at zero, and once at zero (or with nothing owed) stays there: the payment stops.
    pub fn step(&self, balance: f64) -> f64 {
        let r = self.annual_rate / 12.0;
        if self.liability {
            if balance <= 0.0 {
                return balance;
            }
            // Only the final balance has a half-cent cutoff. Even a fraction of
            // a cent paid off the principal changes next month's interest.
            let owed = balance + (balance * r - self.monthly);
            if owed < DUST { 0.0 } else { owed }
        } else {
            let grown = if balance > 0.0 { (balance * (1.0 + r)).max(0.0) } else { balance };
            grown + self.monthly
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
    /// Liabilities only.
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
    let months = years.clamp(1, MAX_HORIZON_YEARS) * 12;
    let mut balances: Vec<f64> = starts.iter().map(|a| a.balance).collect();
    let totals = |balances: &[f64]| {
        let (mut assets, mut liabilities) = (0.0, 0.0);
        for (a, b) in starts.iter().zip(balances) {
            if a.liability { liabilities += b } else { assets += b }
        }
        let (assets, liabilities) = (Money::from_units_f64(assets), Money::from_units_f64(liabilities));
        Totals { assets, liabilities, net_worth: assets - liabilities }
    };
    let mut points = Vec::with_capacity(months as usize + 1);
    points.push(totals(&balances));
    for _ in 0..months {
        for (a, b) in starts.iter().zip(balances.iter_mut()) {
            *b = a.step(*b);
        }
        points.push(totals(&balances));
    }
    let accounts = starts
        .iter()
        .zip(&balances)
        .map(|(a, end)| AccountProjection {
            account: a.account,
            liability: a.liability,
            start: Money::from_units_f64(a.balance),
            end: Money::from_units_f64(*end),
            payoff: a.payoff(),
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
    /// What a projection of `scenario` starts from: every active account's balance in the latest
    /// snapshot (zero if that snapshot lacks it) with the scenario's assumption, then every
    /// archived account that still has a balance there, held at it (0%, nothing monthly). So
    /// the projection's "now" is the net worth Net worth shows. `None` before the first snapshot.
    pub fn projection_starts(&self, scenario: &Scenario) -> Option<Vec<AccountStart>> {
        let snapshot = self.latest_snapshot()?;
        let active = self.active_accounts().map(|account| {
            let a = scenario.assumption(account);
            AccountStart {
                account: account.id,
                liability: account.is_liability(),
                balance: snapshot.balance(account.id).unwrap_or(Money::ZERO).to_units_f64(),
                annual_rate: a.annual_rate(),
                monthly: a.monthly.to_units_f64(),
            }
        });
        let held = self.held_accounts().map(|(account, balance)| AccountStart {
            account: account.id,
            liability: account.is_liability(),
            balance: balance.to_units_f64(),
            annual_rate: 0.0,
            monthly: 0.0,
        });
        Some(active.chain(held).collect())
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

// ---- Editing scenarios ----

/// The longest scenario name.
pub const MAX_SCENARIO_NAME: usize = 40;

impl Data {
    pub fn scenario(&self, id: ScenarioId) -> Option<&Scenario> {
        self.scenarios.iter().find(|s| s.id == id)
    }

    fn scenario_mut(&mut self, id: ScenarioId) -> Option<&mut Scenario> {
        self.scenarios.iter_mut().find(|s| s.id == id)
    }

    /// Whether another scenario than `except` is called `name` (ignoring case and spaces at the ends).
    pub fn scenario_name_taken(&self, name: &str, except: Option<ScenarioId>) -> bool {
        let name = name.trim().to_lowercase();
        self.scenarios.iter().any(|s| Some(s.id) != except && s.name.trim().to_lowercase() == name)
    }

    /// Adds a scenario at the end with no assumptions of its own; `preset` supplies its defaults.
    pub fn add_scenario(&mut self, name: &str, preset: Option<ScenarioPreset>) -> ScenarioId {
        let id = ScenarioId(self.new_id());
        self.scenarios.push(Scenario { id, name: name.trim().to_owned(), preset, assumptions: Vec::new() });
        id
    }

    /// A copy of scenario `id` (same defaults and assumptions) right after it, named
    /// "<name> copy" (or "copy 2", …).
    pub fn duplicate_scenario(&mut self, id: ScenarioId) -> Option<ScenarioId> {
        let at = self.scenarios.iter().position(|s| s.id == id)?;
        let mut copy = self.scenarios[at].clone();
        // "Name copy", "Name copy 2"…, shortening the original so the copy's name stays within
        // MAX_SCENARIO_NAME (a name the rename dialog would accept).
        let named = |n: u32| {
            let suffix = if n == 1 { " copy".to_owned() } else { format!(" copy {n}") };
            let keep = MAX_SCENARIO_NAME.saturating_sub(suffix.chars().count());
            let stem: String = copy.name.chars().take(keep).collect();
            format!("{}{suffix}", stem.trim_end())
        };
        let mut n = 1;
        let mut name = named(n);
        while self.scenario_name_taken(&name, None) {
            n += 1;
            name = named(n);
        }
        copy.id = ScenarioId(self.new_id());
        copy.name = name;
        let new = copy.id;
        self.scenarios.insert(at + 1, copy);
        Some(new)
    }

    pub fn rename_scenario(&mut self, id: ScenarioId, name: &str) -> bool {
        match self.scenario_mut(id) {
            Some(s) => {
                s.name = name.trim().to_owned();
                true
            }
            None => false,
        }
    }

    /// Deletes scenario `id`, unless it's the last one. Returns whether it was deleted.
    pub fn delete_scenario(&mut self, id: ScenarioId) -> bool {
        if self.scenarios.len() <= 1 {
            return false;
        }
        let before = self.scenarios.len();
        self.scenarios.retain(|s| s.id != id);
        self.scenarios.len() < before
    }

    /// Sets `a.account`'s assumption in scenario `id`, replacing any earlier one.
    pub fn set_assumption(&mut self, id: ScenarioId, a: Assumption) {
        if let Some(s) = self.scenario_mut(id) {
            s.set_assumption(a);
        }
    }

    /// Forgets `account`'s assumption in scenario `id`, so it uses the default again. Returns
    /// whether there was one.
    pub fn reset_assumption(&mut self, id: ScenarioId, account: AccountId) -> bool {
        let Some(s) = self.scenario_mut(id) else { return false };
        let before = s.assumptions.len();
        s.assumptions.retain(|x| x.account != account);
        s.assumptions.len() < before
    }

    /// Adds the three built-in scenarios (for a file that somehow has none).
    pub fn add_default_scenarios(&mut self) {
        for preset in ScenarioPreset::ALL {
            self.add_scenario(preset.name(), Some(preset));
        }
    }
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;
