//! Latest-snapshot Net worth › Overview report and asset-class rollups.

use std::collections::{HashMap, HashSet};

use super::{AssetClass, Breakdown, ClassSplit, Tier, share_words};
use crate::model::accounts::AccountCategory;
use crate::model::prices::By;
use crate::model::{AccountId, Balance, Data, Date, Money, SnapshotId};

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
    pub category: AccountCategory,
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
}

/// Aggregates snapshot balances by `AccountId` in O(N), summing any hand-edited duplicate
/// entries for the same account so Total matches `Snapshot::totals` to the cent.
fn index_balances(balances: &[Balance]) -> HashMap<AccountId, (Money, bool)> {
    let mut map: HashMap<AccountId, (Money, bool)> = HashMap::with_capacity(balances.len());
    for b in balances {
        map.entry(b.account)
            .and_modify(|(amt, carried)| {
                *amt += b.amount;
                *carried &= b.by == By::Carried;
            })
            .or_insert((b.amount, b.by == By::Carried));
    }
    map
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
        let bal_map = index_balances(&snap.balances);
        let mut seen: HashSet<AccountId> = HashSet::with_capacity(self.accounts.len());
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
            // Keep the first matching account per AccountId (matches Data::account / Snapshot::totals).
            if !seen.insert(a.id) {
                continue;
            }
            let bal = bal_map.get(&a.id).copied();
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
                    balance: bal.map(|(m, _)| m),
                    carried: bal.is_some_and(|(_, c)| c),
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

            let Some((amount, carried)) = bal else {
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
                amount,
                carried,
                starts_at,
                primary_class,
                split,
                custom,
            };

            for tr in &mut tiers {
                if tr.tier.includes(starts_at) {
                    if a.is_liability() {
                        tr.debts += amount;
                        tr.debt_entries.push(entry.clone());
                    } else {
                        tr.assets += amount;
                        if amount.is_positive() {
                            tr.positive_assets += amount;
                        } else if amount.is_negative() {
                            tr.overdrafts += amount;
                        }
                        tr.asset_entries.push(entry.clone());
                    }
                }
            }

            if !a.is_liability() {
                if amount.is_negative() {
                    overdrawn_assets.push((a.id, a.name.clone(), amount, starts_at));
                } else if amount.is_positive()
                    && let Some(primary) = primary_class
                {
                    let (p_amt, s_amt) = match split {
                        Some(sp) => {
                            active_splits.push((a.id, a.name.clone(), primary, sp));
                            sp.split_balance(amount)
                        }
                        None => (amount, Money::ZERO),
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
        let bal_map = index_balances(&snap.balances);
        let mut seen: HashSet<AccountId> = HashSet::with_capacity(self.accounts.len());
        let mut out = Vec::new();
        for a in &self.accounts {
            if !seen.insert(a.id) || a.is_liability() {
                continue;
            }
            let Some((amount, carried)) = bal_map.get(&a.id).copied() else {
                continue;
            };
            if !amount.is_positive() {
                continue;
            }
            let Some(primary) = a.resolved_class() else {
                continue;
            };
            let split = a.resolved_split();
            let (primary_part, second_part) = match split {
                Some(sp) => sp.split_balance(amount),
                None => (amount, Money::ZERO),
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
                category: a.category,
                place: a.place.clone(),
                archived: a.archived,
                carried,
                starts_at,
                balance: amount,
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
