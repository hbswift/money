//! The Overview's own arithmetic: the headline net worth with its age, and where the Expected
//! scenario puts net worth, with the range across every scenario. Everything else the dashboard
//! shows comes straight from the feature models (`accounts.rs`, `expenses.rs`, `projection.rs`).

use super::accounts::{AccountCategory, AccountKind, CompareRow};
use super::{Bill, Data, Date, Money, Scenario, ScenarioId, ScenarioPreset, Totals};

/// A snapshot older than this many days is worth refreshing.
pub const STALE_AFTER_DAYS: i64 = 31;
/// How far ahead the Overview looks.
pub const OUTLOOK_YEARS: u32 = 10;

/// Net worth from the latest snapshot, and how it moved since the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetWorthNow {
    pub date: Date,
    pub totals: Totals,
    /// The snapshot before the latest: its date and totals.
    pub previous: Option<(Date, Totals)>,
    /// Days from the latest snapshot to today (zero for a future-dated one).
    pub age_days: i64,
}

impl NetWorthNow {
    /// Each total's change since the previous snapshot.
    pub fn change(&self) -> Option<Totals> {
        self.previous.map(|(_, p)| self.totals.since(p))
    }

    /// Net worth's change as a fraction of the previous net worth (`None` from zero or with one
    /// snapshot).
    pub fn ratio(&self) -> Option<f64> {
        self.previous.and_then(|(_, p)| p.net_worth.change_ratio(self.totals.net_worth))
    }

    /// The latest balances are more than about a month old.
    pub fn is_stale(&self) -> bool {
        self.age_days > STALE_AFTER_DAYS
    }
}

/// How long ago, in words: `today`, `yesterday`, `12 days ago`, `5 weeks ago`, `3 months ago`,
/// `over a year ago`.
pub fn age_words(days: i64) -> String {
    match days {
        i64::MIN..=0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        2..=20 => format!("{days} days ago"),
        21..=59 => format!("{} weeks ago", (days + 3) / 7),
        60..=364 => format!("{} months ago", days / 30),
        _ => "over a year ago".to_owned(),
    }
}

/// Where net worth is heading: one scenario's figure, and the spread across all of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Outlook {
    pub years: u32,
    /// The scenario the headline figure comes from: Expected, else the first.
    pub scenario: ScenarioId,
    pub name: String,
    /// Whether `scenario` really is the Expected one (by name or preset) rather than the
    /// first scenario standing in for it.
    pub is_expected: bool,
    /// Net worth now, as the projection starts.
    pub start: Money,
    /// `scenario`'s net worth after `years`.
    pub net_worth: Money,
    /// The lowest and highest net worth after `years` across every scenario.
    pub low: Money,
    pub high: Money,
    /// How many scenarios the range spans.
    pub scenarios: usize,
    /// The annual path of each scenario in book order, for the small chart.
    /// Reuse the calculations that produced the headline and range.
    pub annual: Vec<Vec<Money>>,
}

impl Outlook {
    /// Whether the scenarios disagree, so there's a range worth showing.
    pub fn has_range(&self) -> bool {
        self.scenarios > 1 && self.low != self.high
    }
}

impl Data {
    /// The latest snapshot's net worth and its change since the one before. `None` before the
    /// first snapshot.
    pub fn net_worth_now(&self, today: Date) -> Option<NetWorthNow> {
        let latest = self.latest_snapshot()?;
        Some(NetWorthNow {
            date: latest.date,
            totals: latest.totals(&self.accounts),
            previous: self.previous_snapshot().map(|p| (p.date, p.totals(&self.accounts))),
            age_days: latest.date.days_until(today).max(0),
        })
    }

    /// The scenario the Overview quotes: the one named "Expected" (ignoring case and spaces at
    /// the ends), else the first made from the Expected preset (it may have been renamed), else
    /// the first scenario.
    pub fn expected_scenario(&self) -> Option<&Scenario> {
        let named = |s: &&Scenario| s.name.trim().eq_ignore_ascii_case(ScenarioPreset::Expected.name());
        self.scenarios
            .iter()
            .find(named)
            .or_else(|| self.scenarios.iter().find(|s| s.preset == Some(ScenarioPreset::Expected)))
            .or_else(|| self.scenarios.first())
    }

    /// Net worth `years` ahead under [`Data::expected_scenario`], with the range across every
    /// scenario. `None` before the first snapshot or without scenarios.
    pub fn outlook(&self, years: u32) -> Option<Outlook> {
        let chosen = self.expected_scenario()?;
        let mut picked = None;
        let mut annual = Vec::with_capacity(self.scenarios.len());
        let (mut low, mut high) = (None::<Money>, None::<Money>);
        for s in &self.scenarios {
            let p = self.project(s, years)?;
            let end = p.at_year(years).net_worth;
            annual.push(p.points.iter().step_by(12).map(|t| t.net_worth).collect());
            low = Some(low.map_or(end, |l| l.min(end)));
            high = Some(high.map_or(end, |h| h.max(end)));
            if s.id == chosen.id {
                picked = Some((p.start().net_worth, end));
            }
        }
        let (start, net_worth) = picked?;
        let is_expected = chosen.name.trim().eq_ignore_ascii_case(ScenarioPreset::Expected.name())
            || chosen.preset == Some(ScenarioPreset::Expected);
        Some(Outlook {
            years,
            scenario: chosen.id,
            name: chosen.name.clone(),
            is_expected,
            start,
            net_worth,
            low: low.unwrap_or(net_worth),
            high: high.unwrap_or(net_worth),
            scenarios: self.scenarios.len(),
            annual,
        })
    }
}

/// One category's part of assets (or liabilities) in the latest snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub category: AccountCategory,
    pub amount: Money,
    /// Its fraction of the side's total of positive balances (0–1).
    pub ratio: f64,
}

/// A category's name in a composition legend: "Investments", "Loans", "Card".
pub fn share_label(c: AccountCategory) -> &'static str {
    match c {
        AccountCategory::Cash => "Cash",
        AccountCategory::Investment => "Investments",
        AccountCategory::Retirement => "Retirement",
        AccountCategory::Crypto => "Crypto",
        AccountCategory::Property => "Property",
        AccountCategory::Vehicle => "Vehicle",
        AccountCategory::OtherAsset => "Other",
        AccountCategory::Mortgage => "Mortgage",
        AccountCategory::Loan => "Loans",
        AccountCategory::CreditCard => "Card",
        AccountCategory::OtherLiability => "Other",
    }
}

impl Data {
    /// What assets (or liabilities) are made of in the latest snapshot: each category's sum,
    /// largest first. Negative balances (an overdrawn account) don't take a share. Empty
    /// before the first snapshot or when the side is nothing.
    pub fn composition(&self, kind: AccountKind) -> Vec<Share> {
        let Some(snap) = self.latest_snapshot() else { return Vec::new() };
        let mut sums: Vec<(AccountCategory, Money)> = Vec::new();
        for b in &snap.balances {
            let Some(acc) = self.account(b.account) else { continue };
            if acc.kind() != kind || !b.amount.is_positive() {
                continue;
            }
            match sums.iter_mut().find(|(c, _)| *c == acc.category) {
                Some((_, m)) => *m += b.amount,
                None => sums.push((acc.category, b.amount)),
            }
        }
        let total: f64 = sums.iter().map(|(_, m)| m.to_units_f64()).sum();
        if total <= 0.0 {
            return Vec::new();
        }
        sums.sort_by_key(|x| std::cmp::Reverse(x.1));
        sums.into_iter().map(|(category, amount)| Share { category, amount, ratio: amount.to_units_f64() / total }).collect()
    }

    /// The accounts that moved most between the previous snapshot and the latest, by the size
    /// of the change, at most `n`, unchanged ones left out. An account left blank in the
    /// latest snapshot isn't recorded at zero, so it has no change to show.
    pub fn biggest_changes(&self, n: usize) -> Vec<CompareRow> {
        let Some(c) = self.latest_comparison() else { return Vec::new() };
        let mut rows: Vec<CompareRow> = c.assets.into_iter().chain(c.liabilities).filter(|r| r.to.is_some() && !r.change().is_zero()).collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.change().abs()));
        rows.truncate(n);
        rows
    }

    /// The `n` latest bills, newest first (the latest added first on the same day).
    pub fn latest_bills(&self, n: usize) -> Vec<&Bill> {
        let mut bills: Vec<&Bill> = self.bills.iter().collect();
        bills.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.0.cmp(&a.id.0)));
        bills.truncate(n);
        bills
    }
}

#[cfg(test)]
#[path = "overview_tests.rs"]
mod tests;
