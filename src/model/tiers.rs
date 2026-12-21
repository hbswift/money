//! Net worth tiers (liquid, investable, total) and asset classes.
//!
//! Pure domain arithmetic over the open book's latest snapshot:
//! - Accounts nest: Liquid ⊆ Investable ⊆ Total.
//! - Each account starts from its category's default group (`Tier`) and asset class (`AssetClass`)
//!   and may carry optional overrides in [`Account::breakdown`] (format level 8).
//! - Signed asset balances and signed liability balances yield `net = assets - debts` per tier.
//!   Total reconciles to [`Snapshot::totals`] to the cent.
//! - Asset-class rings and table use strictly positive recorded asset balances only. A fixed split
//!   allocates `floor((balance_cents * share_bps + 5_000) / 10_000)` in `i128` to the second class
//!   and the remainder `balance_cents - second` to the primary class.

use serde::{Deserialize, Deserializer, Serialize};

use super::accounts::{Account, AccountCategory, AccountKind};
use super::income::rate_tenths;
use super::Money;

#[path = "tiers_copy.rs"]
mod copy;
#[path = "tiers_report.rs"]
mod report;
pub use report::{ClassContributor, ClassRow, OverviewReport, ReviewAccount, TierEntry};

/// The first net worth figure that includes an asset or deducts a debt.
/// Groups nest: `Liquid < Investable < Total`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Liquid,
    Investable,
    Total,
}

impl Tier {
    pub const ALL: [Tier; 3] = [Tier::Liquid, Tier::Investable, Tier::Total];

    /// Category default starting tier.
    pub fn default_for(cat: AccountCategory) -> Tier {
        match cat {
            AccountCategory::Cash
            | AccountCategory::Investment
            | AccountCategory::Crypto
            | AccountCategory::CreditCard => Tier::Liquid,
            AccountCategory::Retirement => Tier::Investable,
            AccountCategory::Property
            | AccountCategory::Vehicle
            | AccountCategory::OtherAsset
            | AccountCategory::Mortgage
            | AccountCategory::Loan
            | AccountCategory::OtherLiability => Tier::Total,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Tier::Liquid => 0,
            Tier::Investable => 1,
            Tier::Total => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Liquid => "Liquid",
            Tier::Investable => "Investable",
            Tier::Total => "Total",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tier::Liquid => "Liquid net worth",
            Tier::Investable => "Investable net worth",
            Tier::Total => "Total net worth",
        }
    }

    /// Full radio-option wording ("Liquid, investable and total").
    pub fn scope_label(self) -> &'static str {
        match self {
            Tier::Liquid => "Liquid, investable and total",
            Tier::Investable => "Investable and total",
            Tier::Total => "Total only",
        }
    }

    /// Compact table wording ("All three", "Investable and total", "Total only").
    pub fn short_scope(self) -> &'static str {
        match self {
            Tier::Liquid => "All three",
            Tier::Investable => "Investable and total",
            Tier::Total => "Total only",
        }
    }

    /// Whether an account starting at `starts_at` participates in `self`.
    pub fn includes(self, starts_at: Tier) -> bool {
        starts_at <= self
    }
}

/// Asset class for the composition charts and shared table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    Cash,
    Commodities,
    Crypto,
    Other,
    RealEstate,
    Retirement,
    Taxable,
    Vehicles,
}

impl AssetClass {
    /// Picker order: alphabetical by display label.
    pub const ALL: [AssetClass; 8] = [
        AssetClass::Cash,
        AssetClass::Commodities,
        AssetClass::Crypto,
        AssetClass::Other,
        AssetClass::RealEstate,
        AssetClass::Retirement,
        AssetClass::Taxable,
        AssetClass::Vehicles,
    ];

    /// Category default asset class (`None` for liabilities).
    pub fn default_for(cat: AccountCategory) -> Option<AssetClass> {
        match cat {
            AccountCategory::Cash => Some(AssetClass::Cash),
            AccountCategory::Investment => Some(AssetClass::Taxable),
            AccountCategory::Crypto => Some(AssetClass::Crypto),
            AccountCategory::Retirement => Some(AssetClass::Retirement),
            AccountCategory::Property => Some(AssetClass::RealEstate),
            AccountCategory::Vehicle => Some(AssetClass::Vehicles),
            AccountCategory::OtherAsset => Some(AssetClass::Other),
            AccountCategory::Mortgage
            | AccountCategory::Loan
            | AccountCategory::CreditCard
            | AccountCategory::OtherLiability => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AssetClass::Cash => "Cash",
            AssetClass::Commodities => "Commodities",
            AssetClass::Crypto => "Crypto",
            AssetClass::Other => "Other",
            AssetClass::RealEstate => "Real estate",
            AssetClass::Retirement => "Retirement",
            AssetClass::Taxable => "Taxable",
            AssetClass::Vehicles => "Vehicles",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            AssetClass::Cash => "cash",
            AssetClass::Commodities => "commodities",
            AssetClass::Crypto => "crypto",
            AssetClass::Other => "other",
            AssetClass::RealEstate => "real_estate",
            AssetClass::Retirement => "retirement",
            AssetClass::Taxable => "taxable",
            AssetClass::Vehicles => "vehicles",
        }
    }

    pub fn from_label(label: &str) -> Option<AssetClass> {
        AssetClass::ALL.into_iter().find(|c| c.label() == label)
    }
}

/// A fixed percentage split of an asset account into a second asset class.
/// `share_bps` is hundredths of a percent in `1..=9999` (0.01%–99.99%).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ClassSplit {
    pub second_class: AssetClass,
    pub share_bps: u16,
}

impl<'de> Deserialize<'de> for ClassSplit {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ClassSplit, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            second_class: AssetClass,
            share_bps: u16,
        }
        let raw = Raw::deserialize(d)?;
        if !(1..=9999).contains(&raw.share_bps) {
            return Err(serde::de::Error::custom("split share_bps must be in 1..=9999"));
        }
        Ok(ClassSplit { second_class: raw.second_class, share_bps: raw.share_bps })
    }
}

impl ClassSplit {
    /// Splits a strictly positive balance into `(primary, second)`.
    /// Exact formula: `second = floor((balance_cents * share_bps + 5_000) / 10_000)` in `i128`;
    /// `primary = balance_cents - second`. Returns `(0, 0)` when `balance <= 0`.
    pub fn split_balance(self, balance: Money) -> (Money, Money) {
        if !balance.is_positive() {
            return (Money::ZERO, Money::ZERO);
        }
        let b = i128::from(balance.cents());
        let second = ((b * i128::from(self.share_bps) + 5_000) / 10_000) as i64;
        let primary = balance.cents() - second;
        (Money::from_cents(primary), Money::from_cents(second))
    }

    pub fn primary_bps(self) -> u16 {
        10_000u16.saturating_sub(self.share_bps)
    }
}

/// Optional per-account overrides for Net worth › Overview (saved at format level 8).
/// Absent fields follow the account's current category defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Breakdown {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<Tier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_class: Option<AssetClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<ClassSplit>,
}

impl Breakdown {
    pub fn is_empty(&self) -> bool {
        self.starts_at.is_none() && self.asset_class.is_none() && self.split.is_none()
    }

    /// Strips fields that only repeat `category`'s defaults, and strips asset-only fields on
    /// liabilities. Returns `None` when nothing overrides the category default.
    pub fn canonical(self, category: AccountCategory) -> Option<Breakdown> {
        let starts_at = self.starts_at.filter(|&t| t != Tier::default_for(category));
        if category.kind() == AccountKind::Liability {
            let b = Breakdown { starts_at, asset_class: None, split: None };
            return (!b.is_empty()).then_some(b);
        }
        let def_class = AssetClass::default_for(category).unwrap_or(AssetClass::Other);
        let asset_class = self.asset_class.filter(|&c| c != def_class);
        let primary = asset_class.unwrap_or(def_class);
        let split = self.split.filter(|s| s.second_class != primary && (1..=9999).contains(&s.share_bps));
        let b = Breakdown { starts_at, asset_class, split };
        (!b.is_empty()).then_some(b)
    }

    /// Validates wire invariants against `category` before normalization.
    pub(crate) fn validate_for(&self, category: AccountCategory) -> Result<(), &'static str> {
        if category.kind() == AccountKind::Liability {
            if self.asset_class.is_some() || self.split.is_some() {
                return Err("liability account cannot have asset_class or split");
            }
            return Ok(());
        }
        if let Some(s) = self.split {
            if !(1..=9999).contains(&s.share_bps) {
                return Err("split share_bps out of range");
            }
            let primary = self.asset_class.or_else(|| AssetClass::default_for(category)).unwrap_or(AssetClass::Other);
            if s.second_class == primary {
                return Err("split second_class cannot equal primary class");
            }
        }
        Ok(())
    }
}

/// Formats basis points (1..=10000) as a percentage string (`50%`, `12.5%`, `33.33%`).
pub fn format_bps(bps: u16) -> String {
    format!("{}%", format_bps_plain(bps))
}

/// Formats basis points without a trailing `%` (`50`, `12.5`, `33.33`).
pub fn format_bps_plain(bps: u16) -> String {
    let whole = bps / 100;
    let frac = bps % 100;
    if frac == 0 {
        format!("{whole}")
    } else if frac.is_multiple_of(10) {
        format!("{whole}.{}", frac / 10)
    } else {
        format!("{whole}.{frac:02}")
    }
}

/// Validation failure for a typed second-class share percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareError {
    Empty,
    TooManyDecimals,
    OutOfRange,
}

impl std::fmt::Display for ShareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ShareError::Empty => "Enter the second class\u{2019}s share.",
            ShareError::TooManyDecimals => "Use up to two decimal places.",
            ShareError::OutOfRange => "Enter a share above 0% and below 100%.",
        })
    }
}

/// Parses a typed share percentage in `0.01..=99.99` (at most two decimals) into basis points.
pub fn parse_share_bps(input: &str) -> Result<u16, ShareError> {
    let s = input.trim();
    let s = s.strip_suffix('%').map_or(s, str::trim);
    if s.is_empty() {
        return Err(ShareError::Empty);
    }
    if s.starts_with(['-', super::MINUS]) {
        return Err(ShareError::OutOfRange);
    }
    let s = s.strip_prefix('+').unwrap_or(s);
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    if (whole.is_empty() && frac.is_none_or(str::is_empty))
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || frac.is_some_and(|f| !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(ShareError::OutOfRange);
    }
    if let Some(f) = frac
        && f.len() > 2
    {
        return Err(ShareError::TooManyDecimals);
    }
    let whole_val: u32 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| ShareError::OutOfRange)? };
    let frac_val: u32 = match frac {
        None | Some("") => 0,
        Some(f) if f.len() == 1 => f.parse::<u32>().map_err(|_| ShareError::OutOfRange)? * 10,
        Some(f) => f.parse::<u32>().map_err(|_| ShareError::OutOfRange)?,
    };
    let bps = whole_val.saturating_mul(100).saturating_add(frac_val);
    if bps == 0 || bps >= 10_000 {
        return Err(ShareError::OutOfRange);
    }
    Ok(bps as u16)
}

/// Formats a class share ratio for a strictly positive `cents` out of `total` (ties to even,
/// `"<0.1%"` when nonzero rounds to 0.0%).
pub fn share_words(cents: Money, total: Money) -> String {
    if !cents.is_positive() || !total.is_positive() {
        return "\u{2014}".to_owned();
    }
    let t = rate_tenths(cents, total);
    if t == 0 {
        "<0.1%".to_owned()
    } else {
        format!("{}.{}%", t / 10, t % 10)
    }
}

impl Account {
    /// Resolved starting tier (override or category default).
    pub fn resolved_tier(&self) -> Tier {
        self.breakdown.and_then(|b| b.starts_at).unwrap_or_else(|| Tier::default_for(self.category))
    }

    /// Resolved primary asset class (`None` for liabilities).
    pub fn resolved_class(&self) -> Option<AssetClass> {
        if self.is_liability() {
            return None;
        }
        self.breakdown.and_then(|b| b.asset_class).or_else(|| AssetClass::default_for(self.category))
    }

    /// Resolved fixed split (`None` for liabilities or unsplit assets).
    pub fn resolved_split(&self) -> Option<ClassSplit> {
        if self.is_liability() {
            return None;
        }
        let primary = self.resolved_class()?;
        self.breakdown.and_then(|b| b.split).filter(|s| s.second_class != primary && (1..=9999).contains(&s.share_bps))
    }

    /// Whether any breakdown choice differs from this account's category default.
    pub fn is_breakdown_custom(&self) -> bool {
        self.breakdown.and_then(|b| b.canonical(self.category)).is_some()
    }

    /// Canonicalizes `self.breakdown` against `self.category`.
    pub(crate) fn normalize_breakdown(&mut self) {
        self.breakdown = self.breakdown.and_then(|b| b.canonical(self.category));
    }
}

#[cfg(test)]
#[path = "tiers_tests.rs"]
mod tests;
