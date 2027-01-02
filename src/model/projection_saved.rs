//! Saved forecasts: a scenario's projection kept as it was on the day, to set beside the balances
//! recorded since (`model::projection_compare`). Projections' Saved forecasts view is all that
//! uses them.
//!
//! - **The inputs are kept, and the path is worked out again** with the one engine
//!   ([`simulate_with`]): the snapshot's date, the horizon and, for each account, its name, kind,
//!   starting balance, rate and monthly amount. About a hundred bytes an account, against some
//!   five thousand for ten years of monthly balances, and they say what was assumed. The engine's
//!   arithmetic is pinned to the cent in `projection_saved_tests.rs`: a change to it that would
//!   move an old forecast fails there.
//! - **Nothing live is read.** The names and kinds are copies and the ids only say which balances
//!   to set beside which, so no edit to a scenario, an account, a snapshot or the inflation rate
//!   can change a forecast. Only its own name can be changed.
//! - **Life events aren't in it**: it is [`Data::projection_accounts`], what Scenarios draws.
//! - **Between two months a balance is on the straight line joining them**, by days
//!   ([`months_between`]). The chart draws those lines, so the chart, the headline and the table
//!   read one figure for a day.

use serde::{Deserialize, Serialize};

use super::inflation::restated;
use super::projection::{AccountStart, MAX_HORIZON_YEARS, simulate_with};
use super::{AccountCategory, AccountId, AccountKind, Assumption, Data, Date, Money, SavedForecastId, ScenarioId};

/// The longest name a saved forecast can have.
pub const MAX_FORECAST_NAME: usize = 40;

/// One account as it was forecast.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastAccount {
    pub account: AccountId,
    pub name: String,
    pub category: AccountCategory,
    /// Its balance in the snapshot the forecast starts from; `None` if that had none, which the
    /// forecast takes as zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Money>,
    pub annual_rate_bp: i32,
    pub monthly: Money,
}

impl ForecastAccount {
    pub fn is_liability(&self) -> bool {
        self.category.kind() == AccountKind::Liability
    }
}

/// A scenario's projection, kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedForecast {
    pub id: SavedForecastId,
    /// Empty: it goes by the day it was saved ([`Data::forecast_title`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub saved: Date,
    /// The snapshot's date it starts from.
    pub from: Date,
    /// The scenario's name that day.
    pub scenario: String,
    pub years: u32,
    /// Projections' inflation rate that day, for Today's money.
    pub inflation_bp: u32,
    pub accounts: Vec<ForecastAccount>,
}

/// Every account's balance at every month of a saved forecast.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// By account, then by month from the start, in currency units.
    balances: Vec<Vec<f64>>,
}

impl Path {
    /// Each account's balance `months` in, rounded to the cent.
    pub fn at(&self, months: f64) -> Vec<Money> {
        self.balances.iter().map(|b| {
            let last = b.len().saturating_sub(1);
            let i = (months.max(0.0) as usize).min(last);
            let (before, after) = (b[i], b[(i + 1).min(last)]);
            Money::from_units_f64(before + (after - before) * (months.max(0.0) - i as f64).clamp(0.0, 1.0))
        }).collect()
    }
}

/// Months from `from` to `date`, with the days over as a part of the month they fall in. Month 2
/// from Nov 17 is Jan 17, and from Dec 31 it is the last of February.
pub fn months_between(from: Date, date: Date) -> f64 {
    let calendar = from.months_until(date);
    let whole = if from.add_months(calendar) > date { calendar - 1 } else { calendar };
    let (start, end) = (from.add_months(whole), from.add_months(whole.saturating_add(1)));
    f64::from(whole) + start.days_until(date) as f64 / start.days_until(end).max(1) as f64
}

impl SavedForecast {
    /// The horizon, as the engine takes it.
    pub fn horizon(&self) -> u32 {
        self.years.clamp(1, MAX_HORIZON_YEARS)
    }

    /// The last day it says anything about.
    pub fn ends(&self) -> Date {
        self.from.add_months(self.horizon() as i32 * 12)
    }

    pub fn path(&self) -> Path {
        let starts: Vec<AccountStart> = self.accounts.iter().map(|a| {
            let assumption = Assumption { account: a.account, annual_rate_bp: a.annual_rate_bp, monthly: a.monthly };
            AccountStart::new(a.is_liability(), a.start.unwrap_or_default(), &assumption)
        }).collect();
        let mut balances: Vec<Vec<f64>> = starts.iter().map(|a| vec![a.balance]).collect();
        simulate_with(ScenarioId::default(), &starts, &[], self.horizon(), |i, _, _, after| balances[i].push(after));
        Path { balances }
    }

    /// `amount` of the day `months` in, in the money of `money`'s date: this forecast's own
    /// inflation rate, whatever the book's is now. As it is with no date.
    pub fn in_money_of(&self, money: Option<Date>, months: f64, amount: Money) -> Money {
        money.map_or(amount, |to| restated(amount, (months_between(self.from, to) - months) / 12.0, self.inflation_bp))
    }

    /// Net worth as it was forecast for the day `months` in: every account's balance to the cent,
    /// added up, which is what a comparison's rows add up to.
    pub fn net_worth(&self, path: &Path, months: f64, money: Option<Date>) -> Money {
        self.accounts.iter().zip(path.at(months)).map(|(a, m)| {
            let m = self.in_money_of(money, months, m);
            if a.is_liability() { -m } else { m }
        }).sum()
    }
}

impl Data {
    pub fn forecast(&self, id: SavedForecastId) -> Option<&SavedForecast> {
        self.forecasts.iter().find(|f| f.id == id)
    }

    /// As they are listed: the last saved first.
    pub fn forecasts_in_order(&self) -> Vec<&SavedForecast> {
        let mut all: Vec<&SavedForecast> = self.forecasts.iter().rev().collect();
        all.sort_by_key(|f| std::cmp::Reverse(f.saved));
        all
    }

    /// Its name, or `Saved Nov 1, 2025`, with a number when more than one without a name was
    /// saved that day.
    pub fn forecast_title(&self, f: &SavedForecast) -> String {
        if !f.name.is_empty() {
            return f.name.clone();
        }
        let day = format!("Saved {}", f.saved.short());
        let mut same = self.forecasts.iter().filter(|o| o.name.is_empty() && o.saved == f.saved);
        match same.position(|o| o.id == f.id) {
            Some(n) if n > 0 => format!("{day} ({})", n + 1),
            _ => day,
        }
    }

    /// Why `name` can't be a saved forecast's: another goes by it. An empty one can.
    pub fn check_forecast_name(&self, name: &str, except: Option<SavedForecastId>) -> Option<String> {
        let name = name.trim();
        if name.chars().count() > MAX_FORECAST_NAME {
            return Some(format!("Use at most {MAX_FORECAST_NAME} characters."));
        }
        let taken = !name.is_empty() && self.forecasts.iter().any(|f| Some(f.id) != except && self.forecast_title(f).to_lowercase() == name.to_lowercase());
        taken.then(|| "There\u{2019}s already a saved forecast with this name.".to_owned())
    }

    /// Keeps `scenario`'s projection as it stands (after [`Data::check_forecast_name`]). `None`
    /// with nothing to project.
    pub fn save_forecast(&mut self, scenario: ScenarioId, years: u32, name: &str, today: Date) -> Option<SavedForecastId> {
        let sc = self.scenario(scenario)?;
        let snapshot = self.latest_snapshot()?;
        // A projection leaves an archived account at zero out. Here that, or its place among the
        // others, would tell while amounts are hidden that it was at zero.
        let active = self.projection_accounts(sc)?.into_iter().filter(|(a, ..)| !a.archived);
        let archived = self.accounts.iter().filter(|a| a.archived)
            .filter_map(|a| Some((a, Some(snapshot.balance(a.id)?), Assumption { account: a.id, ..Assumption::default() })));
        let accounts = active.chain(archived).map(|(a, start, assumption)| ForecastAccount {
            account: a.id,
            name: a.name.clone(),
            category: a.category,
            start,
            annual_rate_bp: assumption.annual_rate_bp,
            monthly: assumption.monthly,
        }).collect();
        let mut kept = SavedForecast {
            id: SavedForecastId::default(),
            name: name.trim().to_owned(),
            saved: today,
            from: snapshot.date,
            scenario: sc.name.clone(),
            years: years.clamp(1, MAX_HORIZON_YEARS),
            inflation_bp: self.inflation_bp(),
            accounts,
        };
        kept.id = SavedForecastId(self.new_id());
        let id = kept.id;
        self.forecasts.push(kept);
        Some(id)
    }

    /// The one thing about a saved forecast that can change.
    pub fn rename_forecast(&mut self, id: SavedForecastId, name: &str) {
        if let Some(f) = self.forecasts.iter_mut().find(|f| f.id == id) {
            f.name = name.trim().to_owned();
        }
    }

    pub fn remove_forecast(&mut self, id: SavedForecastId) {
        self.forecasts.retain(|f| f.id != id);
    }
}

#[cfg(test)]
#[path = "projection_saved_tests.rs"]
mod tests;
