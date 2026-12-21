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
use super::prices::By;
use super::{AccountId, Data, Date, Money, SnapshotId};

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
    } else if frac % 10 == 0 {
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

/// One account participating in a tier's detail list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierEntry {
    pub account: AccountId,
    pub name: String,
    pub category: AccountCategory,
    pub place: String,
    pub archived: bool,
    pub amount: Money,
    pub carried: bool,
    pub starts_at: Tier,
    pub primary_class: Option<AssetClass>,
    pub split: Option<ClassSplit>,
    pub custom: bool,
}

impl TierEntry {
    pub fn class_label(&self) -> String {
        match (self.primary_class, self.split) {
            (Some(p), Some(s)) => format!("{} + {}", p.label(), s.second_class.label()),
            (Some(p), None) => p.label().to_owned(),
            (None, _) => self.category.label().to_owned(),
        }
    }
}

/// Totals and entries for one tier (`Liquid`, `Investable` or `Total`) on the latest snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierReport {
    pub tier: Tier,
    pub assets: Money,
    pub debts: Money,
    pub net: Money,
    pub positive_assets: Money,
    pub overdrafts: Money,
    pub asset_entries: Vec<TierEntry>,
    pub debt_entries: Vec<TierEntry>,
}

/// One row of the shared asset-class breakdown table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassRow {
    pub class: AssetClass,
    pub all: Money,
    pub all_share: String,
    pub liquid: Option<Money>,
    pub liquid_share: Option<String>,
}

/// One account contributing to a single asset class (for class drill-down pages).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassContributor {
    pub account: AccountId,
    pub name: String,
    pub place: String,
    pub archived: bool,
    pub carried: bool,
    pub starts_at: Tier,
    pub balance: Money,
    pub primary_class: AssetClass,
    pub split: Option<ClassSplit>,
    /// Basis points of `balance` belonging to this class (`10_000` when unsplit).
    pub share_bps: u16,
    pub all_part: Money,
    pub liquid_part: Option<Money>,
    pub primary_part: Money,
    pub second_part: Money,
}

/// One row in Review accounts (assets then debts, in book order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewAccount {
    pub account: AccountId,
    pub name: String,
    pub category: AccountCategory,
    pub place: String,
    pub archived: bool,
    pub is_liability: bool,
    pub balance: Option<Money>,
    pub carried: bool,
    pub starts_at: Tier,
    pub primary_class: Option<AssetClass>,
    pub split: Option<ClassSplit>,
    pub custom: bool,
}

impl ReviewAccount {
    pub fn class_label(&self) -> String {
        match (self.primary_class, self.split) {
            (Some(p), Some(s)) => format!("{} + {}", p.label(), s.second_class.label()),
            (Some(p), None) => p.label().to_owned(),
            (None, _) => self.category.label().to_owned(),
        }
    }
}

/// Complete Net worth › Overview snapshot report for the latest snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverviewReport {
    pub snapshot_id: SnapshotId,
    pub date: Date,
    /// Number of known-account balances present in the latest snapshot.
    pub recorded_count: usize,
    pub tiers: [TierReport; 3],
    pub classes: Vec<ClassRow>,
    pub review: Vec<ReviewAccount>,
    pub customized_count: usize,
    /// Active accounts omitted from the latest snapshot.
    pub missing_active: Vec<AccountId>,
    /// Archived accounts that still have a recorded balance in the latest snapshot.
    pub archived_recorded: Vec<AccountId>,
    /// Assets with a strictly negative balance in the latest snapshot.
    pub overdrawn_assets: Vec<(AccountId, String, Money, Tier)>,
    /// Positive-balance accounts currently using a fixed split in the charts.
    pub active_splits: Vec<(AccountId, String, AssetClass, ClassSplit)>,
}

impl OverviewReport {
    pub fn tier(&self, t: Tier) -> &TierReport {
        &self.tiers[t.index()]
    }

    pub fn customized_label(&self) -> String {
        match self.customized_count {
            0 => "Using category defaults".to_owned(),
            1 => "1 account customized".to_owned(),
            n => format!("{n} accounts customized"),
        }
    }

    /// Generates the one-line debt rule from actual recorded liabilities (and overdrafts)
    /// and their resolved tiers.
    pub fn debt_summary(&self, sym: &str) -> String {
        let debts = &self.tier(Tier::Total).debt_entries;
        let overdrafts = &self.overdrawn_assets;
        if debts.is_empty() && overdrafts.is_empty() {
            let assets = &self.tier(Tier::Total).asset_entries;
            if assets.len() >= 2
                && assets.iter().all(|a| a.amount.is_positive() && a.primary_class == Some(AssetClass::Cash) && a.split.is_none() && a.starts_at == Tier::Liquid)
            {
                return "No debts recorded. All of your cash counts in each figure.".to_owned();
            }
            return "No debts recorded.".to_owned();
        }
        if !overdrafts.is_empty() {
            if overdrafts.len() == 1 && debts.len() == 1 && overdrafts[0].3 == Tier::Liquid && debts[0].starts_at == Tier::Liquid && !debts[0].amount.is_negative() {
                return format!("Your overdraft and {} reduce all three figures.", debts[0].name);
            }
            if debts.is_empty() {
                if overdrafts.len() == 1 {
                    let scope = match overdrafts[0].3 {
                        Tier::Liquid => "all three figures",
                        Tier::Investable => "investable and total",
                        Tier::Total => "total net worth only",
                    };
                    return format!("Your {} overdraft reduces {scope}.", overdrafts[0].1);
                }
                return format!("{} overdrawn accounts reduce net worth.", overdrafts.len());
            }
            return self.fallback_debt_summary(sym);
        }
        if debts.len() == 1 {
            let d = &debts[0];
            let scope = match d.starts_at {
                Tier::Liquid => "all three figures",
                Tier::Investable => "investable and total",
                Tier::Total => "total net worth only",
            };
            if d.amount.is_negative() {
                return format!("Your {} credit adds to {scope}.", d.name);
            }
            if d.category == AccountCategory::Mortgage && d.starts_at == Tier::Total && d.name.eq_ignore_ascii_case("mortgage") {
                return "The mortgage reduces total net worth only.".to_owned();
            }
            return format!("{} reduces {scope}.", d.name);
        }
        // Multiple debts: if any individual debt is in credit, use exact per-tier figures.
        if debts.iter().any(|d| d.amount.is_negative()) {
            return self.fallback_debt_summary(sym);
        }
        let all_default = debts.iter().all(|d| d.starts_at == Tier::default_for(d.category));
        if all_default {
            return default_debts_sentence(debts);
        }
        // Exceptions present: try a concise naming sentence, else exact per-tier fallback.
        if let Some(named) = exception_debts_sentence(debts) {
            return named;
        }
        self.fallback_debt_summary(sym)
    }

    fn fallback_debt_summary(&self, sym: &str) -> String {
        let fmt = |t: Tier| {
            let d = self.tier(t).debts;
            if d.is_negative() {
                format!("{} credit", d.abs().format(sym))
            } else {
                d.format(sym)
            }
        };
        format!(
            "Debts deducted \u{b7} Liquid {} \u{b7} Investable {} \u{b7} Total {}",
            fmt(Tier::Liquid),
            fmt(Tier::Investable),
            fmt(Tier::Total)
        )
    }
}

fn default_debts_sentence(debts: &[TierEntry]) -> String {
    let cards: Vec<_> = debts.iter().filter(|d| d.category == AccountCategory::CreditCard).collect();
    let loans = debts.iter().filter(|d| d.category == AccountCategory::Loan).count();
    let mortgages = debts.iter().filter(|d| d.category == AccountCategory::Mortgage).count();
    let others = debts.iter().filter(|d| d.category == AccountCategory::OtherLiability).count();
    let mut parts = Vec::new();
    if !cards.is_empty() {
        if loans + mortgages + others == 0 {
            parts.push("Credit cards reduce all three figures.".to_owned());
        } else {
            parts.push("Credit cards reduce all three figures.".to_owned());
        }
    }
    let mut total_kinds = Vec::new();
    if loans > 0 {
        total_kinds.push(if loans == 1 && mortgages == 0 && others == 0 { "The loan" } else { "loans" });
    }
    if mortgages > 0 {
        total_kinds.push(if mortgages == 1 && loans == 0 && others == 0 { "The mortgage" } else { "mortgages" });
    }
    if others > 0 {
        total_kinds.push("other debts");
    }
    if !total_kinds.is_empty() {
        let joined = join_words(&total_kinds);
        let cap = capitalize(&joined);
        let verb = if total_kinds.len() == 1 && joined.starts_with("The ") { "reduces" } else { "reduce" };
        let only = if cards.is_empty() { "total net worth only" } else { "total only" };
        parts.push(format!("{cap} {verb} {only}."));
    }
    parts.join(" ")
}

fn exception_debts_sentence(debts: &[TierEntry]) -> Option<String> {
    let liq: Vec<_> = debts.iter().filter(|d| d.starts_at == Tier::Liquid).collect();
    let inv: Vec<_> = debts.iter().filter(|d| d.starts_at == Tier::Investable).collect();
    let tot: Vec<_> = debts.iter().filter(|d| d.starts_at == Tier::Total).collect();
    let mut parts = Vec::new();
    let describe = |list: &[&TierEntry], default_group: Option<&str>, scope: &str| -> Option<String> {
        if list.is_empty() {
            return None;
        }
        let all_def = list.iter().all(|d| d.starts_at == Tier::default_for(d.category));
        if let Some(group) = default_group
            && all_def
            && list.len() >= 2
        {
            return Some(format!("{group} reduce {scope}."));
        }
        if list.len() > 2 {
            return None;
        }
        let names: Vec<&str> = list.iter().map(|d| d.name.as_str()).collect();
        let verb = if list.len() == 1 { "reduces" } else { "reduce" };
        Some(format!("{} {verb} {scope}.", join_words(&names)))
    };
    if !liq.is_empty() {
        let group = liq.iter().all(|d| d.category == AccountCategory::CreditCard).then_some("Credit cards");
        parts.push(describe(&liq, group, "all three")?);
    }
    if !inv.is_empty() {
        parts.push(describe(&inv, None, "investable and total")?);
    }
    if !tot.is_empty() {
        let group = (!inv.is_empty() || !liq.is_empty()).then_some("Other debts");
        parts.push(describe(&tot, group, "total only")?);
    }
    let out = parts.join(" ");
    (out.len() <= 135).then_some(out)
}

fn join_words(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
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

impl Data {
    /// Sets or clears an account's breakdown overrides, canonicalizing against its category.
    pub fn set_breakdown(&mut self, id: AccountId, breakdown: Option<Breakdown>) -> bool {
        let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        a.breakdown = breakdown.and_then(|b| b.canonical(a.category));
        true
    }

    /// Computes Net worth › Overview for the latest snapshot (`None` when there are no snapshots).
    pub fn net_worth_overview(&self) -> Option<OverviewReport> {
        let snap = self.latest_snapshot()?;
        let mut tiers = [
            TierReport { tier: Tier::Liquid, assets: Money::ZERO, debts: Money::ZERO, net: Money::ZERO, positive_assets: Money::ZERO, overdrafts: Money::ZERO, asset_entries: Vec::new(), debt_entries: Vec::new() },
            TierReport { tier: Tier::Investable, assets: Money::ZERO, debts: Money::ZERO, net: Money::ZERO, positive_assets: Money::ZERO, overdrafts: Money::ZERO, asset_entries: Vec::new(), debt_entries: Vec::new() },
            TierReport { tier: Tier::Total, assets: Money::ZERO, debts: Money::ZERO, net: Money::ZERO, positive_assets: Money::ZERO, overdrafts: Money::ZERO, asset_entries: Vec::new(), debt_entries: Vec::new() },
        ];
        let mut all_class = [Money::ZERO; 8];
        let mut liq_class = [Money::ZERO; 8];
        let mut recorded_count = 0usize;
        let mut missing_active = Vec::new();
        let mut archived_recorded = Vec::new();
        let mut overdrawn_assets = Vec::new();
        let mut active_splits = Vec::new();
        let mut review_assets = Vec::new();
        let mut review_debts = Vec::new();

        for a in &self.accounts {
            let bal = snap.balances.iter().find(|b| b.account == a.id);
            let starts_at = a.resolved_tier();
            let primary_class = a.resolved_class();
            let split = a.resolved_split();
            let custom = a.is_breakdown_custom();

            if !a.archived || bal.is_some() {
                let row = ReviewAccount {
                    account: a.id,
                    name: a.name.clone(),
                    category: a.category,
                    place: a.place.clone(),
                    archived: a.archived,
                    is_liability: a.is_liability(),
                    balance: bal.map(|b| b.amount),
                    carried: bal.is_some_and(|b| b.by == By::Carried),
                    starts_at,
                    primary_class,
                    split,
                    custom,
                };
                if a.is_liability() {
                    review_debts.push(row);
                } else {
                    review_assets.push(row);
                }
            }

            let Some(b) = bal else {
                if !a.archived {
                    missing_active.push(a.id);
                }
                continue;
            };
            recorded_count += 1;
            if a.archived {
                archived_recorded.push(a.id);
            }
            let entry = TierEntry {
                account: a.id,
                name: a.name.clone(),
                category: a.category,
                place: a.place.clone(),
                archived: a.archived,
                amount: b.amount,
                carried: b.by == By::Carried,
                starts_at,
                primary_class,
                split,
                custom,
            };

            for tr in &mut tiers {
                if tr.tier.includes(starts_at) {
                    if a.is_liability() {
                        tr.debts += b.amount;
                        tr.debt_entries.push(entry.clone());
                    } else {
                        tr.assets += b.amount;
                        if b.amount.is_positive() {
                            tr.positive_assets += b.amount;
                        } else if b.amount.is_negative() {
                            tr.overdrafts += b.amount;
                        }
                        tr.asset_entries.push(entry.clone());
                    }
                }
            }

            if !a.is_liability() {
                if b.amount.is_negative() {
                    overdrawn_assets.push((a.id, a.name.clone(), b.amount, starts_at));
                } else if b.amount.is_positive()
                    && let Some(primary) = primary_class
                {
                    let (p_amt, s_amt) = match split {
                        Some(sp) => {
                            active_splits.push((a.id, a.name.clone(), primary, sp));
                            sp.split_balance(b.amount)
                        }
                        None => (b.amount, Money::ZERO),
                    };
                    all_class[class_index(primary)] += p_amt;
                    if starts_at == Tier::Liquid {
                        liq_class[class_index(primary)] += p_amt;
                    }
                    if let Some(sp) = split
                        && s_amt.is_positive()
                    {
                        all_class[class_index(sp.second_class)] += s_amt;
                        if starts_at == Tier::Liquid {
                            liq_class[class_index(sp.second_class)] += s_amt;
                        }
                    }
                }
            }
        }

        for tr in &mut tiers {
            tr.net = tr.assets - tr.debts;
        }

        let all_pos = tiers[Tier::Total.index()].positive_assets;
        let liq_pos = tiers[Tier::Liquid.index()].positive_assets;
        let mut classes: Vec<ClassRow> = AssetClass::ALL
            .into_iter()
            .filter_map(|c| {
                let all = all_class[class_index(c)];
                if !all.is_positive() {
                    return None;
                }
                let liq = liq_class[class_index(c)];
                Some(ClassRow {
                    class: c,
                    all,
                    all_share: share_words(all, all_pos),
                    liquid: liq.is_positive().then_some(liq),
                    liquid_share: liq.is_positive().then(|| share_words(liq, liq_pos)),
                })
            })
            .collect();
        classes.sort_by(|a, b| b.all.cmp(&a.all).then_with(|| a.class.label().cmp(b.class.label())));

        review_assets.extend(review_debts);
        let customized_count = review_assets.iter().filter(|r| r.custom).count();

        Some(OverviewReport {
            snapshot_id: snap.id,
            date: snap.date,
            recorded_count,
            tiers,
            classes,
            review: review_assets,
            customized_count,
            missing_active,
            archived_recorded,
            overdrawn_assets,
            active_splits,
        })
    }

    /// Accounts contributing positive cents to `class` in the latest snapshot, in book order.
    pub fn class_contributors(&self, class: AssetClass) -> Vec<ClassContributor> {
        let Some(snap) = self.latest_snapshot() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for a in &self.accounts {
            if a.is_liability() {
                continue;
            }
            let Some(b) = snap.balances.iter().find(|b| b.account == a.id) else {
                continue;
            };
            if !b.amount.is_positive() {
                continue;
            }
            let Some(primary) = a.resolved_class() else {
                continue;
            };
            let split = a.resolved_split();
            let (primary_part, second_part) = match split {
                Some(sp) => sp.split_balance(b.amount),
                None => (b.amount, Money::ZERO),
            };
            let (share_bps, part) = if primary == class {
                (split.map_or(10_000, ClassSplit::primary_bps), primary_part)
            } else if let Some(sp) = split.filter(|s| s.second_class == class) {
                (sp.share_bps, second_part)
            } else {
                continue;
            };
            if !part.is_positive() {
                continue;
            }
            let starts_at = a.resolved_tier();
            out.push(ClassContributor {
                account: a.id,
                name: a.name.clone(),
                place: a.place.clone(),
                archived: a.archived,
                carried: b.by == By::Carried,
                starts_at,
                balance: b.amount,
                primary_class: primary,
                split,
                share_bps,
                all_part: part,
                liquid_part: (starts_at == Tier::Liquid).then_some(part),
                primary_part,
                second_part,
            });
        }
        out
    }
}

fn class_index(c: AssetClass) -> usize {
    AssetClass::ALL.iter().position(|&x| x == c).unwrap_or(0)
}

#[cfg(test)]
#[path = "tiers_tests.rs"]
mod tests;
