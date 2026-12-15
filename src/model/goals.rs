//! Goals (B6): named fixed targets against the sum of chosen asset accounts.
//!
//! - A goal has a positive target in the book's units (never inflated), an optional target
//!   month, and one or more asset accounts. Nothing is set aside: a balance may count in
//!   several goals, and goals are never added together.
//! - B(t) is the sum of the chosen accounts' projected balances at month t of a scenario, each
//!   rounded to the cent first; B(0) is the latest snapshot's recorded total. An account with
//!   no balance in the latest snapshot (or gone) leaves the goal undetermined: nothing is
//!   worked out, and the screen asks for the accounts to be updated.
//! - Percent = B(0) ÷ T to a tenth; the gap is T − B(0).
//! - The months looked at run to the horizon, extended to the target month if later, at most
//!   480. "First reaches" is the first t with B(t) ≥ T, even if it later falls back.
//! - With a target month D months after the snapshot, B(D) and T − B(D) are worked out on their
//!   own. A target month before the snapshot's is judged from what was recorded that month.
//! - A target month more than 480 months after the snapshot's (a month chosen within 40 years
//!   of a snapshot later deleted or moved back) is beyond what Money projects: B(D) is not
//!   worked out (`Status::beyond`), the screens say so and show B at month 480 under that
//!   month's own label, never under the target month's and never today's balance in its place.
//!
//! Worked example (the designed household, Expected): Emergency fund, High-Yield Savings,
//! $40,000 by Mar 2027 (D = 4): B(0) = $35,053.49, 87.6%; B(4) = $37,332.23, $2,667.77 short;
//! first reaches it at t = 9 (Aug 2027).

use serde::{Deserialize, Serialize};

use super::projection::{MAX_HORIZON_YEARS, Scenario};
use super::{AccountId, Data, Date, GoalId, Money};

/// The longest name a goal can have.
pub const MAX_GOAL_NAME: usize = 40;

/// One goal: a fixed target in the book's units, an optional month, the assets that count.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub id: GoalId,
    pub name: String,
    pub target: Money,
    /// The target month (year, month).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<(i32, u32)>,
    pub accounts: Vec<AccountId>,
}

impl Goal {
    /// The target month's first day.
    pub fn due(&self) -> Option<Date> {
        self.by.and_then(|(y, m)| Date::new(y, m, 1))
    }
}

/// What the goal form hands over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalInput {
    pub name: String,
    pub target: Option<Money>,
    pub by: Option<(i32, u32)>,
    pub accounts: Vec<AccountId>,
}

/// Why a goal can't be saved, field by field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalErrors {
    pub name: Option<String>,
    pub target: Option<String>,
    pub month: Option<String>,
    pub accounts: Option<String>,
}

impl GoalErrors {
    pub fn is_empty(&self) -> bool {
        *self == GoalErrors::default()
    }
}

/// When a scenario first reaches the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    /// Already at or over it.
    Now,
    /// After this many months.
    At(u32),
    /// Not within the months looked at (this many).
    Never(u32),
}

/// One scenario's path for a goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    pub first: First,
    /// B(D) at a target month not before the snapshot's.
    pub at_due: Option<Money>,
    /// B at the last month looked at.
    pub end: Money,
}

/// What a goal comes to now and under each scenario (in the book's scenario order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// B(0): the chosen accounts' balances in the latest snapshot.
    pub balance: Money,
    /// The snapshot the balance is from.
    pub as_of: Date,
    /// Months from the snapshot's month to the target month (negative: passed).
    pub due_months: Option<i32>,
    /// The months looked at.
    pub months: u32,
    pub tracks: Vec<Track>,
    /// A passed target month: what was recorded that month (`None`: no snapshot then).
    pub observed: Option<Option<Money>>,
}

impl Status {
    /// Percent of the target, in tenths (874 = 87.4%).
    pub fn percent_tenths(&self, target: Money) -> i64 {
        if !target.is_positive() {
            return 0;
        }
        let (b, t) = (i128::from(self.balance.cents()), i128::from(target.cents()));
        let tenths = (b * 2000 + t * b.signum()) / (2 * t);
        tenths.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    pub fn reached(&self, target: Money) -> bool {
        self.balance >= target
    }

    /// The target month is more than the 480 months Money projects after the snapshot's: no
    /// track has a balance at it.
    pub fn beyond(&self) -> bool {
        self.due_months.is_some_and(|d| d > (MAX_HORIZON_YEARS * 12) as i32)
    }
}

impl Data {
    pub fn goal(&self, id: GoalId) -> Option<&Goal> {
        self.goals.iter().find(|g| g.id == id)
    }

    /// Accounts a new goal can count: active assets, in the book's order.
    pub fn goal_accounts(&self) -> impl Iterator<Item = &super::Account> {
        self.active_accounts().filter(|a| !a.is_liability())
    }

    /// How many goals count `account`.
    pub fn goals_using(&self, account: AccountId) -> usize {
        self.goals.iter().filter(|g| g.accounts.contains(&account)).count()
    }

    /// Checks a goal's fields. `editing` is the goal being changed (its own name and an
    /// unchanged past month are allowed). `today` is the app's date.
    pub fn check_goal(&self, input: &GoalInput, editing: Option<GoalId>) -> GoalErrors {
        let mut e = GoalErrors::default();
        let name = input.name.trim();
        if name.is_empty() {
            e.name = Some("Enter a name for the goal.".into());
        } else if name.chars().count() > MAX_GOAL_NAME {
            e.name = Some("Use at most 40 characters.".into());
        } else if self.goals.iter().any(|g| Some(g.id) != editing && tidy(&g.name) == tidy(name)) {
            e.name = Some("There\u{2019}s already a goal with this name.".into());
        }
        match input.target {
            Some(t) if t.is_positive() => {}
            Some(_) => e.target = Some("Enter a positive amount.".into()),
            None => e.target = Some("Enter an amount.".into()),
        }
        if let Some((y, m)) = input.by {
            let kept = editing.and_then(|id| self.goal(id)).is_some_and(|g| g.by == input.by);
            if let (false, Some((first, last))) = (kept, self.goal_months()) {
                let ym = (y, m);
                if ym < (first.year(), first.month()) || ym > (last.year(), last.month()) {
                    e.month = Some(format!("Choose a month from {} through {}.", first.month_year(), last.month_year()));
                }
            }
        }
        let valid = input.accounts.iter().filter(|id| self.account(**id).is_some_and(|a| !a.is_liability())).count();
        if valid == 0 {
            e.accounts = Some("Choose at least one account.".into());
        } else if valid < input.accounts.len() {
            // A removed account, or one that is now a debt, can't count (Astra 10).
            e.accounts = Some("Untick the accounts that can no longer count toward a goal.".into());
        }
        e
    }

    /// The months a new target can be: the latest snapshot's through 40 years on.
    pub fn goal_months(&self) -> Option<(Date, Date)> {
        let first = self.latest_snapshot()?.date.first_of_month();
        Some((first, first.add_months(MAX_HORIZON_YEARS as i32 * 12)))
    }

    /// Adds a goal (after `check_goal`).
    pub fn add_goal(&mut self, input: &GoalInput) -> GoalId {
        let id = GoalId(self.new_id());
        let goal = Goal { id, name: input.name.trim().to_owned(), target: input.target.unwrap_or(Money::ZERO), by: input.by, accounts: dedup(&input.accounts) };
        self.goals.push(goal);
        id
    }

    pub fn update_goal(&mut self, id: GoalId, input: &GoalInput) {
        let accounts = dedup(&input.accounts);
        if let Some(g) = self.goals.iter_mut().find(|g| g.id == id) {
            g.name = input.name.trim().to_owned();
            g.target = input.target.unwrap_or(g.target);
            g.by = input.by;
            g.accounts = accounts;
        }
    }

    pub fn delete_goal(&mut self, id: GoalId) {
        self.goals.retain(|g| g.id != id);
    }

    /// The chosen accounts' total in the latest snapshot, if every one has a balance there.
    pub fn goal_balance(&self, accounts: &[AccountId]) -> Option<Money> {
        let snapshot = self.latest_snapshot()?;
        if accounts.is_empty() {
            return None;
        }
        // Every account must still be there and still an asset (a debt never counts).
        accounts.iter().try_fold(Money::ZERO, |sum, id| {
            self.account(*id).filter(|a| !a.is_liability())?;
            Some(sum + snapshot.balance(*id)?)
        })
    }

    /// B(t) for t = 0..=months under `scenario`: each account's balance rounded to the cent,
    /// then summed. `None` when an account has no starting balance.
    pub fn goal_path(&self, scenario: &Scenario, accounts: &[AccountId], months: u32) -> Option<Vec<Money>> {
        self.goal_balance(accounts)?;
        let starts = self.projection_starts(scenario)?;
        let snapshot = self.latest_snapshot()?;
        // An archived account recorded at zero isn't in a projection (it adds nothing to net
        // worth) but is a recorded balance: it stays flat at zero here. One with no balance
        // recorded stays unknown.
        let flat = |id: AccountId| {
            let a = self.account(id).filter(|a| a.archived)?;
            let b = snapshot.balance(id)?;
            Some(super::projection::AccountStart { account: id, liability: a.is_liability(), balance: b.to_units_f64(), annual_rate: 0.0, monthly: 0.0 })
        };
        let chosen: Vec<_> = accounts.iter().map(|id| starts.iter().find(|a| a.account == *id).copied().or_else(|| flat(*id))).collect::<Option<_>>()?;
        let mut balances: Vec<f64> = chosen.iter().map(|a| a.balance).collect();
        let sum = |b: &[f64]| b.iter().map(|x| Money::from_units_f64(*x)).sum::<Money>();
        let mut path = Vec::with_capacity(months as usize + 1);
        path.push(sum(&balances));
        for _ in 0..months {
            for (a, b) in chosen.iter().zip(balances.iter_mut()) {
                *b = a.step(*b);
            }
            path.push(sum(&balances));
        }
        Some(path)
    }

    /// What `goal` comes to with a horizon of `years`. `None`: undetermined (an account has
    /// no balance in the latest snapshot, is gone, or there is no snapshot).
    pub fn goal_status(&self, goal: &Goal, years: u32) -> Option<Status> {
        let snapshot = self.latest_snapshot()?;
        let balance = self.goal_balance(&goal.accounts)?;
        let start = snapshot.date.first_of_month();
        let due_months = goal.due().map(|d| start.months_until(d));
        let horizon = years.clamp(1, MAX_HORIZON_YEARS) * 12;
        let months = due_months.map_or(horizon, |d| horizon.max(d.max(0) as u32)).min(MAX_HORIZON_YEARS * 12);
        let mut tracks = Vec::new();
        for sc in &self.scenarios {
            let path = self.goal_path(sc, &goal.accounts, months)?;
            let first = match path.iter().position(|b| *b >= goal.target) {
                Some(0) => First::Now,
                Some(t) => First::At(t as u32),
                None => First::Never(months),
            };
            let at_due = due_months.filter(|d| *d >= 0).and_then(|d| path.get(d as usize).copied());
            tracks.push(Track { first, at_due, end: path.last().copied().unwrap_or(balance) });
        }
        let observed = match (due_months, goal.due()) {
            (Some(d), Some(due)) if d < 0 => Some(self.observed_in(due, &goal.accounts)),
            _ => None,
        };
        Some(Status { balance, as_of: snapshot.date, due_months, months, tracks, observed })
    }

    /// The chosen accounts' total in the latest snapshot of `month`, if one recorded them all.
    fn observed_in(&self, month: Date, accounts: &[AccountId]) -> Option<Money> {
        let s = self.snapshots.iter().rev().find(|s| s.date.year() == month.year() && s.date.month() == month.month())?;
        accounts.iter().try_fold(Money::ZERO, |sum, id| Some(sum + s.balance(*id)?))
    }

    /// The goals in the list's order: unfinished goals with a month (nearest first), then
    /// unfinished ones without, then reached ones, then undetermined ones; ties by name, then
    /// by id.
    pub fn goal_order(&self, years: u32) -> Vec<(&Goal, Option<Status>)> {
        let mut all: Vec<(&Goal, Option<Status>)> = self.goals.iter().map(|g| (g, self.goal_status(g, years))).collect();
        let rank = |g: &Goal, s: &Option<Status>| match s {
            None => (3, None),
            Some(s) if s.reached(g.target) => (2, None),
            Some(_) if g.by.is_some() => (0, g.by),
            Some(_) => (1, None),
        };
        all.sort_by(|(a, sa), (b, sb)| rank(a, sa).cmp(&rank(b, sb)).then_with(|| tidy(&a.name).cmp(&tidy(&b.name))).then(a.id.0.cmp(&b.id.0)));
        all
    }

    /// Overview's goal: the nearest unfinished goal with a month and a usable balance.
    pub fn nearest_goal(&self, years: u32) -> Option<(&Goal, Status)> {
        self.goal_order(years).into_iter().find_map(|(g, s)| s.filter(|s| g.by.is_some() && !s.reached(g.target)).map(|s| (g, s)))
    }
}

fn tidy(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn dedup(ids: &[AccountId]) -> Vec<AccountId> {
    let mut out: Vec<AccountId> = Vec::new();
    for id in ids {
        if !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

#[cfg(test)]
#[path = "goals_tests.rs"]
pub(crate) mod tests;
