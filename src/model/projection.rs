//! Projection data: scenarios, each a named set of per-account assumptions.

use serde::{Deserialize, Serialize};

use super::{Account, AccountCategory, AccountId, Money, ScenarioId};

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
            AccountCategory::OtherAsset => [0, 0, 0],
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
    /// The built-in it started as (kept through renames; `None` for user-made scenarios).
    #[serde(default)]
    pub preset: Option<ScenarioPreset>,
    /// Per-account assumptions the user has set. Accounts without one use
    /// [`Scenario::assumption`]'s fallback.
    #[serde(default)]
    pub assumptions: Vec<Assumption>,
}

impl Scenario {
    /// The assumption for `account`: the one the user set, else the preset's default rate (0%
    /// with no preset) and no monthly amount.
    pub fn assumption(&self, account: &Account) -> Assumption {
        self.assumptions.iter().find(|a| a.account == account.id).copied().unwrap_or_else(|| Assumption {
            account: account.id,
            annual_rate_bp: self.preset.map_or(0, |p| p.default_rate_bp(account.category)),
            monthly: Money::ZERO,
        })
    }
}

// The projection engine goes here (pure functions + tests): monthly compounding from the latest
// snapshot, liabilities stopping at zero, a scenario's net worth per month over the horizon, and
// milestone-year assets/liabilities/net worth. Compute in f64, round with Money::from_units_f64.
