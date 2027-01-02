//! A saved forecast (`model::projection_saved`) beside what was recorded since.
//!
//! - **The recorded side is a snapshot as it is now**, with the figure Net worth shows for it: a
//!   balance it lacks isn't counted, and an account is an asset or a debt as it is today.
//! - **One row for each account on each side of the book.** An account is under the group it was
//!   forecast in, whatever its category is now, so editing an account can't move a forecast. One
//!   that has gone from asset to debt, or back, is a row on each side.
//! - **The difference is the sum of the rows, to the cent.** The forecast's total is its accounts'
//!   balances added up after rounding, which can be a cent or two from the scenario's own.
//! - **An account on one side only counts in full, and is named** ([`Side`]): leaving it out would
//!   make a total nobody can find on Net worth. [`Comparison::matched`] is the rest, and
//!   [`Comparison::story`] is about that.
//! - **A balance can't say why it differs**: growth, deposits and prices look the same, so nothing
//!   here names a cause.
//! - **In today's money** both sides of a date take one rate, the one saved with the forecast, and
//!   are in the money of one later date ([`inflation::restated`]).

use super::projection_saved::{Path, SavedForecast, months_between};
use super::{AccountCategory, AccountId, Data, Date, Money, Snapshot, inflation};

/// Accounts read together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Cash,
    Investments,
    Property,
    Other,
    Liabilities,
}

impl Group {
    pub const ALL: [Group; 5] = [Group::Cash, Group::Investments, Group::Property, Group::Other, Group::Liabilities];

    pub fn of(category: AccountCategory) -> Group {
        match category {
            AccountCategory::Cash => Group::Cash,
            AccountCategory::Investment | AccountCategory::Retirement | AccountCategory::Crypto => Group::Investments,
            AccountCategory::Property | AccountCategory::Vehicle => Group::Property,
            AccountCategory::OtherAsset => Group::Other,
            AccountCategory::Mortgage | AccountCategory::Loan | AccountCategory::CreditCard | AccountCategory::OtherLiability => Group::Liabilities,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Group::Cash => "Cash",
            Group::Investments => "Investments and retirement",
            Group::Property => "Property and vehicles",
            Group::Other => "Other assets",
            Group::Liabilities => "Liabilities",
        }
    }
}

/// Which sides an account is on, and why when it is only one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Both,
    /// Forecast, with no balance in the snapshot.
    Unrecorded,
    /// The same, and archived since.
    Archived,
    /// Forecast, and no longer in the book.
    Deleted,
    /// An asset when it was forecast and a debt now, or the other way round.
    Moved,
    /// Recorded, and not in the forecast.
    New,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub account: AccountId,
    /// Its name now, or the one it was forecast under when it is gone.
    pub name: String,
    /// The name it was forecast under, when that is another.
    pub was: Option<String>,
    pub group: Group,
    pub side: Side,
    pub forecast: Option<Money>,
    pub recorded: Option<Money>,
}

/// What a difference in a balance does to net worth: owing more lowers it.
fn effect(group: Group, forecast: Money, recorded: Money) -> Money {
    if group == Group::Liabilities { forecast - recorded } else { recorded - forecast }
}

impl Row {
    pub fn effect(&self) -> Money {
        effect(self.group, self.forecast.unwrap_or_default(), self.recorded.unwrap_or_default())
    }
}

/// A group's rows added up. Liabilities are amounts owed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub group: Group,
    pub forecast: Money,
    pub recorded: Money,
}

impl Part {
    pub fn effect(&self) -> Money {
        effect(self.group, self.forecast, self.recorded)
    }

    /// How far its balances came out above the forecast: for debts, how much more is owed.
    pub fn over(&self) -> Money {
        self.recorded - self.forecast
    }
}

/// What the groups say about the difference. Each `Part` named differs from its forecast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Story {
    /// Every group is on its forecast.
    Level,
    /// One group is all of it.
    One(Part),
    /// The groups that differ all go one way; the one that goes furthest.
    Most(Part),
    /// The furthest the way net worth went, and the furthest the other way.
    Against { lead: Part, other: Part },
    /// The groups come to nothing together; the furthest each way.
    Even { up: Part, down: Part },
}

/// A forecast and a snapshot, account by account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub date: Date,
    /// By group.
    pub rows: Vec<Row>,
}

impl Comparison {
    /// The groups with a row, in order.
    pub fn parts(&self) -> Vec<Part> {
        Group::ALL.into_iter().filter(|g| self.rows.iter().any(|r| r.group == *g)).map(|group| {
            let rows = || self.rows.iter().filter(move |r| r.group == group);
            Part { group, forecast: rows().filter_map(|r| r.forecast).sum(), recorded: rows().filter_map(|r| r.recorded).sum() }
        }).collect()
    }

    fn net_worth(&self, side: fn(&Part) -> Money) -> Money {
        self.parts().iter().map(|p| if p.group == Group::Liabilities { -side(p) } else { side(p) }).sum()
    }

    /// Net worth as it was forecast for the day.
    pub fn forecast(&self) -> Money {
        self.net_worth(|p| p.forecast)
    }

    /// Net worth as it was recorded.
    pub fn recorded(&self) -> Money {
        self.net_worth(|p| p.recorded)
    }

    /// How far ahead of the forecast net worth is, the sum of every row's effect.
    pub fn difference(&self) -> Money {
        self.recorded() - self.forecast()
    }

    /// The difference as a share of the forecast, where that says something: neither side is below
    /// zero and it is under ten times the forecast.
    pub fn ratio(&self) -> Option<f64> {
        let (forecast, recorded) = (self.forecast(), self.recorded());
        if forecast.is_negative() || recorded.is_negative() {
            return None;
        }
        forecast.change_ratio(recorded).filter(|r| r.abs() < 10.0)
    }

    /// The accounts on one side only.
    pub fn one_sided(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.side != Side::Both)
    }

    /// The same for the accounts on both sides alone.
    pub fn matched(&self) -> Comparison {
        Comparison { date: self.date, rows: self.rows.iter().filter(|r| r.side == Side::Both).cloned().collect() }
    }

    pub fn story(&self) -> Story {
        let parts = self.parts();
        // The first of those as far, so a tie always tells the same story.
        let furthest = |up: bool| parts.iter().copied().filter(|p| !p.effect().is_zero() && p.effect().is_positive() == up)
            .reduce(|a, b| if b.effect().abs() > a.effect().abs() { b } else { a });
        let differing = parts.iter().filter(|p| !p.effect().is_zero()).count();
        match (furthest(true), furthest(false)) {
            (None, None) => Story::Level,
            (Some(p), None) | (None, Some(p)) if differing == 1 => Story::One(p),
            (Some(p), None) | (None, Some(p)) => Story::Most(p),
            (Some(up), Some(down)) if self.difference().is_zero() => Story::Even { up, down },
            (Some(up), Some(down)) if self.difference().is_positive() => Story::Against { lead: up, other: down },
            (Some(up), Some(down)) => Story::Against { lead: down, other: up },
        }
    }
}

/// How the snapshot a forecast started from stands now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    AsSaved,
    Changed,
    Gone,
}

impl Data {
    /// The snapshots a saved forecast can be set beside: from its first day through its last.
    pub fn forecast_snapshots(&self, f: &SavedForecast) -> Vec<&Snapshot> {
        let ends = f.ends();
        self.snapshots.iter().filter(|s| s.date >= f.from && s.date <= ends).collect()
    }

    pub fn forecast_start(&self, f: &SavedForecast) -> Start {
        let Some(s) = self.snapshot_on(f.from) else { return Start::Gone };
        let moved = f.accounts.iter().any(|a| s.balance(a.account) != a.start);
        let added = s.balances.iter().any(|b| self.account(b.account).is_some() && f.accounts.iter().all(|a| a.account != b.account));
        if moved || added { Start::Changed } else { Start::AsSaved }
    }

    /// `f`, whose path is `path`, beside `snapshot`: in each date's own money, or in that of
    /// `money`'s date.
    pub fn compare_forecast(&self, f: &SavedForecast, path: &Path, snapshot: &Snapshot, money: Option<Date>) -> Comparison {
        let months = months_between(f.from, snapshot.date);
        let years = money.map(|to| (months_between(f.from, to) - months) / 12.0);
        let shown = |m: Money| years.map_or(m, |y| inflation::restated(m, y, f.inflation_bp));
        let mut rows = Vec::new();
        for (i, (a, expected)) in f.accounts.iter().zip(path.at(months)).enumerate() {
            let now = self.account(a.account);
            let stayed = now.is_some_and(|n| n.is_liability() == a.is_liability());
            // A hand-edited forecast can name an account twice. Its balance counts once.
            let named = f.accounts[..i].iter().any(|b| b.account == a.account && b.is_liability() == a.is_liability());
            let recorded = snapshot.balance(a.account).filter(|_| stayed && !named);
            let forecast = a.expects().then_some(expected);
            if forecast.is_none() && recorded.is_none() {
                continue;
            }
            let side = match now {
                _ if forecast.is_none() => Side::New,
                _ if recorded.is_some() => Side::Both,
                None => Side::Deleted,
                Some(_) if !stayed => Side::Moved,
                Some(n) if n.archived => Side::Archived,
                Some(_) => Side::Unrecorded,
            };
            let name = now.map_or(&a.name, |n| &n.name).clone();
            let was = (name != a.name).then(|| a.name.clone());
            rows.push(Row { account: a.account, name, was, group: Group::of(a.category), side, forecast: forecast.map(shown), recorded: recorded.map(shown) });
        }
        for b in &snapshot.balances {
            let Some(now) = self.account(b.account) else { continue };
            let mut before = f.accounts.iter().filter(|a| a.account == b.account);
            if before.clone().any(|a| a.is_liability() == now.is_liability()) {
                continue;
            }
            let side = if before.any(|a| a.expects()) { Side::Moved } else { Side::New };
            rows.push(Row { account: b.account, name: now.name.clone(), was: None, group: Group::of(now.category), side, forecast: None, recorded: Some(shown(b.amount)) });
        }
        rows.sort_by_key(|r| r.group);
        Comparison { date: snapshot.date, rows }
    }
}

#[cfg(test)]
#[path = "projection_compare_tests.rs"]
mod tests;
