//! Holdings across accounts (B8): the current holdings of active asset accounts, grouped by
//! what they are (a ticker with itself, a coin, a metal; an Other entry alone) or by kind, with
//! each group's value, accounts, quantity and weight. Nothing is stored: it is read from the
//! holdings as they stand.
//!
//! - Weight = 100 × value ÷ the total of the holdings shown, in tenths of a percent (ties to
//!   even, like every share on the screens); none when the total is zero.
//! - Quantity is the exact sum of fixed-point units; a metal's weights are summed in troy
//!   ounces (31.1034768 g each), for display only.
//! - The account review compares each account's holdings H with its latest balance B:
//!   unallocated max(0, B − H), over max(0, H − B).
//!
//! Worked example (the placed household): VTI is 135 in Brokerage and 100 in the Roth IRA,
//! $68,479.00 of $116,539.28, 58.8%.

use super::holdings::{Holding, Kind, UnitPrice, WeightUnit};
use super::{AccountId, Data, HoldingId, Money};

/// How the holdings are grouped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Holding,
    Kind,
}

/// A kind of holding, as By kind lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KindKey {
    Ticker,
    Coin,
    Metal,
    Other,
}

impl KindKey {
    pub fn of(h: &Holding) -> KindKey {
        match h.kind() {
            Kind::Ticker => KindKey::Ticker,
            Kind::Coin => KindKey::Coin,
            Kind::Metal(_) => KindKey::Metal,
            Kind::Other => KindKey::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            KindKey::Ticker => "Ticker",
            KindKey::Coin => "Coin",
            KindKey::Metal => "Metal",
            KindKey::Other => "Other",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            KindKey::Ticker => "ticker",
            KindKey::Coin => "coin",
            KindKey::Metal => "metal",
            KindKey::Other => "other",
        }
    }

    pub fn from_id(id: &str) -> Option<KindKey> {
        [KindKey::Ticker, KindKey::Coin, KindKey::Metal, KindKey::Other].into_iter().find(|k| k.id() == id)
    }
}

/// One group's line.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Stable within a grouping: `ticker:VTI`, `coin:bitcoin`, `metal:gold`, `other:{id}`, or
    /// the kind's id.
    pub key: String,
    pub label: String,
    /// The book's name for a ticker (or "Names vary by account"), a kind's count words.
    pub subtitle: String,
    pub kind: Option<KindKey>,
    pub value: Money,
    pub accounts: usize,
    /// Quantity in units (shares, coins, troy ounces), for groups that have one.
    pub quantity: Option<f64>,
    pub members: Vec<HoldingId>,
}

/// The grouping over the shown holdings.
#[derive(Clone, Debug, PartialEq)]
pub struct Portfolio {
    pub groups: Vec<Group>,
    pub total: Money,
    pub holdings: usize,
    pub accounts: usize,
    /// Holdings left out because their account is archived.
    pub archived: usize,
}

impl Portfolio {
    /// A group's weight in tenths of a percent (`None` when the total is zero).
    pub fn weight_tenths(&self, value: Money) -> Option<i64> {
        self.total.is_positive().then(|| super::income::rate_tenths(value, self.total))
    }
}

/// An account's line in Review balances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Review {
    pub account: AccountId,
    pub holdings: Money,
    pub balance: Option<Money>,
    /// The date of the snapshot `balance` was recorded in.
    pub on: Option<super::Date>,
}

impl Review {
    pub fn unallocated(&self) -> Option<Money> {
        self.balance.map(|b| (b - self.holdings).max(Money::ZERO))
    }

    pub fn over(&self) -> Option<Money> {
        self.balance.map(|b| (self.holdings - b).max(Money::ZERO))
    }
}

/// The figure in the middle of Holdings' ring: one decimal in thousands (`$116.5K`), rounded
/// half away from zero from the cents; below a thousand, or once it rounds to a million (never
/// `$1000.0K`), the ordinary compact figure.
pub fn ring_centre(total: Money, fmt: super::MoneyFmt<'_>) -> String {
    if fmt.is_hidden() {
        return super::MASK.to_owned();
    }
    let symbol = fmt.currency_symbol();
    let cents = total.cents();
    let tenths = cents / 10_000 + i64::from(cents % 10_000 >= 5_000);
    if (100_000..100_000_000).contains(&cents) && tenths < 10_000 {
        format!("{symbol}{}.{}K", super::money::group_thousands((tenths / 10) as u64), tenths % 10)
    } else {
        total.format_compact(fmt)
    }
}

/// How much `h` holds in comparable units: shares, coins, or troy ounces for metal by weight.
pub fn units(h: &Holding) -> f64 {
    match (h.kind(), h.unit) {
        (Kind::Metal(_), WeightUnit::Gram) => h.quantity.to_f64() / 31.103_476_8,
        _ => h.quantity.to_f64(),
    }
}

/// One holding's price per comparable unit (a share, a coin, a troy ounce) in the book's
/// money (`currency`): its fetched price while it still yields the stored value, else value ÷
/// units ([`Holding::price`]). `None` with no quantity or value, or when its quote is in
/// another currency (never taken for a price in the book's money: B8, aggregation 5).
pub fn unit_price<'a>(h: &'a Holding, currency: &str) -> Option<UnitPrice<'a>> {
    if h.quote.as_ref().is_some_and(|q| q.currency != currency) {
        return None;
    }
    // Grams are priced per troy ounce: the same as `units` counts them.
    h.price(currency).filter(|p| p.positive())
}

/// What several holdings' prices come to (B8, aggregation 6): the one price they all have, to
/// eight decimals; never an average.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prices<'a> {
    Same(UnitPrice<'a>),
    /// Known, and not all the same.
    Vary,
    /// One or more has no price to compare.
    Unknown,
}

/// [`Prices`] for `holdings`.
pub fn prices_of<'a>(holdings: impl IntoIterator<Item = &'a Holding>, currency: &str) -> Prices<'a> {
    let mut first = None;
    let mut vary = false;
    for h in holdings {
        let Some(p) = unit_price(h, currency) else { return Prices::Unknown };
        match first {
            None => first = Some(p),
            Some(f) if f.to_eight_places() != p.to_eight_places() => vary = true,
            Some(_) => {}
        }
    }
    match first {
        None => Prices::Unknown,
        Some(_) if vary => Prices::Vary,
        Some(f) => Prices::Same(f),
    }
}

impl Data {
    /// The holdings Holdings shows: active asset accounts' (optionally one kind).
    fn shown_holdings(&self, kind: Option<KindKey>) -> (Vec<&Holding>, usize) {
        let mut archived = 0;
        let v = self.holdings.iter().filter(|h| {
            let Some(a) = self.account(h.account) else { return false };
            if a.is_liability() {
                return false;
            }
            if a.archived {
                archived += 1;
                return false;
            }
            kind.is_none_or(|k| KindKey::of(h) == k)
        }).collect();
        (v, archived)
    }

    /// Whether Holdings across accounts has anything to show: a holding of an active asset
    /// account (a debt's and an archived account's aren't shown). The tab's controls and its
    /// empty state both ask this.
    pub fn has_portfolio(&self) -> bool {
        !self.shown_holdings(None).0.is_empty()
    }

    /// The holdings grouped `by`, largest value first, optionally one kind only.
    pub fn portfolio(&self, by: By, kind: Option<KindKey>) -> Portfolio {
        let (shown, archived) = self.shown_holdings(kind);
        let mut groups: Vec<Group> = Vec::new();
        for h in &shown {
            let k = KindKey::of(h);
            let (key, label, subtitle) = match by {
                By::Kind => (k.id().to_owned(), k.label().to_owned(), String::new()),
                By::Holding => match h.kind() {
                    Kind::Ticker => (format!("ticker:{}", h.ticker.to_uppercase()), h.ticker.to_uppercase(), h.name.clone()),
                    Kind::Coin => (format!("coin:{}", h.coin), h.label().to_owned(), "Coin".to_owned()),
                    Kind::Metal(m) => (format!("metal:{m:?}").to_lowercase(), h.label().to_owned(), "Metal".to_owned()),
                    Kind::Other => (format!("other:{}", h.id), h.label().to_owned(), "Other".to_owned()),
                },
            };
            match groups.iter_mut().find(|g| g.key == key) {
                Some(g) => {
                    g.value += h.value;
                    g.members.push(h.id);
                    if by == By::Holding && k == KindKey::Ticker && g.subtitle != h.name && !h.name.is_empty() {
                        g.subtitle = if g.subtitle.is_empty() { h.name.clone() } else { "Names vary by account".into() };
                    }
                }
                None => groups.push(Group { key, label, subtitle, kind: Some(k), value: h.value, accounts: 0, quantity: None, members: vec![h.id] }),
            }
        }
        for g in &mut groups {
            let members: Vec<&&Holding> = shown.iter().filter(|h| g.members.contains(&h.id)).collect();
            let mut accts: Vec<AccountId> = members.iter().map(|h| h.account).collect();
            accts.sort_unstable();
            accts.dedup();
            g.accounts = accts.len();
            if by == By::Holding && members.iter().all(|h| !h.quantity.is_zero()) {
                g.quantity = Some(members.iter().map(|h| units(h)).sum());
            }
            if by == By::Kind {
                let mut keys: Vec<String> = members.iter().map(|h| match h.kind() {
                    Kind::Ticker => h.ticker.to_uppercase(),
                    Kind::Coin => h.coin.clone(),
                    Kind::Metal(m) => format!("{m:?}"),
                    Kind::Other => h.id.to_string(),
                }).collect();
                keys.sort();
                keys.dedup();
                let n = keys.len();
                let (one, many) = match g.kind {
                    Some(KindKey::Ticker) => ("symbol", "symbols"),
                    Some(KindKey::Coin) => ("coin", "coins"),
                    Some(KindKey::Metal) => ("metal", "metals"),
                    _ => ("named holding", "named holdings"),
                };
                g.subtitle = format!("{n} {}", if n == 1 { one } else { many });
            }
        }
        groups.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase())).then_with(|| a.key.cmp(&b.key)));
        let mut accts: Vec<AccountId> = shown.iter().map(|h| h.account).collect();
        accts.sort_unstable();
        accts.dedup();
        Portfolio { total: shown.iter().map(|h| h.value).sum(), holdings: shown.len(), accounts: accts.len(), groups, archived }
    }

    /// Each account with holdings shown: its holdings' value and latest balance.
    pub fn holdings_review(&self) -> Vec<Review> {
        let (shown, _) = self.shown_holdings(None);
        let mut v: Vec<Review> = Vec::new();
        for a in self.accounts.iter().filter(|a| shown.iter().any(|h| h.account == a.id)) {
            let holdings = shown.iter().filter(|h| h.account == a.id).map(|h| h.value).sum();
            let latest = self.snapshots.iter().rev().find_map(|s| s.balance(a.id).map(|b| (s.date, b)));
            v.push(Review { account: a.id, holdings, balance: latest.map(|x| x.1), on: latest.map(|x| x.0) });
        }
        v
    }

    /// The members of a group, by account (account order, then as added).
    pub fn group_members(&self, members: &[HoldingId]) -> Vec<&Holding> {
        let mut v: Vec<&Holding> = self.holdings.iter().filter(|h| members.contains(&h.id)).collect();
        let order = |a: AccountId| self.accounts.iter().position(|x| x.id == a).unwrap_or(usize::MAX);
        v.sort_by_key(|h| order(h.account));
        v
    }
}

#[cfg(test)]
#[path = "portfolio_tests.rs"]
mod tests;
