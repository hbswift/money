//! Explaining a net worth change between two balance dates (issue #28): how net deposits and
//! withdrawals, debt payments, growth and costs, and any missing inputs lead from the earlier
//! snapshot's net worth to the later snapshot's net worth.
//!
//! Pure domain derivation over the existing [`Data::split`], [`Data::paid_pair`], and
//! [`Data::linked_between`] rules—no new saved fields, no duplicate arithmetic.
//!
//! Exact reconciliation invariant for any pair of snapshots `(a, b)` with `a.date <= b.date`:
//!
//! - Every account recorded in either snapshot contributes
//!   `effect = later_nw - earlier_nw` to `end - start` (where an asset's net worth contribution
//!   is `+balance` and a liability's is `-balance`, and an unrecorded side contributes `0`).
//! - Explained accounts (recorded in both snapshots and every intervening snapshot, with a
//!   known `paid` from [`Data::split`]) split `effect` into `paid + growth == effect`:
//!   - Asset `paid` sums into **Net deposits & withdrawals**.
//!   - Liability `paid` sums into **Debt payments** (reading linked bills once plus any
//!     adjustment, or an entered amount when no bill is linked).
//!   - All `growth` (asset growth/costs plus debt interest/costs) sums into **Growth & costs**.
//! - Unexplained accounts (missing an entry or missing a balance on a snapshot in the span)
//!   contribute their full `effect` to **Missing inputs**, kept apart from explained changes
//!   and never treated as a recorded zero.
//! - Therefore `deposits + debt_payments + growth + unexplained == end - start` to the exact
//!   cent in every case.

use std::cmp::Ordering;

use super::{AccountCategory, AccountId, BillId, Data, Date, Money, SnapshotId};

/// One section of a net worth change breakdown, in waterfall order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangePartKind {
    /// Net deposits, purchases, withdrawals, and sales across explained asset accounts.
    Deposits,
    /// Debt payments (linked bills plus adjustments, or entered amounts) across explained debts.
    DebtPayments,
    /// Market changes, interest, fees, depreciation, and other growth/costs across explained
    /// accounts.
    Growth,
    /// Net worth changes from accounts missing a Money in and out entry or missing a balance on
    /// one of the snapshot dates.
    Unexplained,
}

impl ChangePartKind {
    /// Every part kind in waterfall order.
    pub const ALL: [ChangePartKind; 4] = [
        ChangePartKind::Deposits,
        ChangePartKind::DebtPayments,
        ChangePartKind::Growth,
        ChangePartKind::Unexplained,
    ];
}

/// Why an account's change between the two snapshots could not be split into paid-in vs growth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapReason {
    /// Balances exist at every snapshot in the span, but one or more adjacent intervals have no
    /// Money in and out entry (and no linked debt bill). Distinct from a recorded `$0.00`.
    NoPaidIn { missing_pairs: usize },
    /// The account had no balance recorded on the earlier snapshot date.
    MissingEarlierBalance,
    /// The account had no balance recorded on the later snapshot date.
    MissingLaterBalance,
    /// Over a multi-snapshot span, at least one intervening snapshot omitted this account.
    MissingBetweenBalance,
}

/// A linked debt bill counted toward a debt's payments in the span (counted once).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedPayment {
    pub bill: BillId,
    pub date: Date,
    pub payee: String,
    pub amount: Money,
}

/// One account's contribution inside a [`ChangePart`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contributor {
    pub account: AccountId,
    pub name: String,
    pub category: AccountCategory,
    pub liability: bool,
    pub archived: bool,
    /// This account's exact cent contribution to its parent [`ChangePart`].
    pub amount: Money,
    /// Balance in the earlier snapshot (positive amount owed for liabilities).
    pub earlier: Option<Money>,
    /// Balance in the later snapshot (positive amount owed for liabilities).
    pub later: Option<Money>,
    /// This account's exact effect on net worth across the pair (`later_nw - earlier_nw`).
    pub change: Money,
    /// Known net paid in across the span (`Some` for explained accounts).
    pub paid: Option<Money>,
    /// True when the account has an explicitly recorded `$0.00` contribution (no linked bills,
    /// no adjustment), keeping a recorded zero distinct from an unknown/missing entry.
    pub recorded_zero: bool,
    /// Linked debt bills counted in this span (populated on [`ChangePartKind::DebtPayments`]).
    pub linked_bills: Vec<LinkedPayment>,
    /// Sum of adjustments across pairs with linked bills, when any adjustment was set.
    pub adjustments: Option<Money>,
    /// Sum of manually entered amounts across pairs without linked bills, when any was used.
    pub entered: Option<Money>,
    /// Why this account is unexplained (populated on [`ChangePartKind::Unexplained`]).
    pub gap: Option<GapReason>,
}

/// One step in the breakdown, with its total and sorted contributing accounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangePart {
    pub kind: ChangePartKind,
    pub total: Money,
    pub items: Vec<Contributor>,
}

/// Complete explanation of a net worth change between two snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeBreakdown {
    pub from: SnapshotId,
    pub to: SnapshotId,
    pub from_date: Date,
    pub to_date: Date,
    pub same_snapshot: bool,
    pub adjacent: bool,
    pub pair_count: usize,
    pub start: Money,
    pub end: Money,
    /// Exact total change (`end - start`).
    pub change: Money,
    /// Net deposits & withdrawals across explained assets.
    pub deposits: Option<ChangePart>,
    /// Debt payments across explained liabilities.
    pub debt_payments: Option<ChangePart>,
    /// Growth and costs across all explained accounts.
    pub growth: Option<ChangePart>,
    /// Unexplained changes from accounts with missing inputs or missing balances.
    pub unexplained: Option<ChangePart>,
    /// Total net payments and contributions (`deposits + debt_payments`, matching `Split::paid`).
    pub net_paid: Money,
    /// Total growth and costs (`growth`, matching `Split::growth`).
    pub growth_total: Money,
    /// Total explained net worth change (`net_paid + growth_total`, matching `Split::change`).
    pub explained_total: Money,
    /// Total unexplained net worth change (`change - explained_total`).
    pub unexplained_total: Money,
    pub explained_count: usize,
    pub unexplained_count: usize,
    pub total_accounts: usize,
    /// Unexplained accounts missing a Money in and out entry (actionable via Money in and out).
    pub missing_entry_count: usize,
    /// Unexplained accounts missing a balance on the earlier, later, or an intervening snapshot.
    pub missing_balance_count: usize,
    /// Subset of `missing_balance_count` whose gap is only in an intervening snapshot.
    pub missing_between_balance_count: usize,
    /// Total linked debt bills counted across explained debts.
    pub linked_bill_count: usize,
    /// Sum of linked debt bills across explained debts (before adjustments).
    pub linked_bill_total: Money,
    /// Total net worth effect of explained debts' balance changes (positive when debt fell).
    pub debt_balance_change: Money,
    /// Growth & costs sub-totals (sum to `growth_total` exactly).
    pub investment_growth: Money,
    pub other_asset_growth: Money,
    pub debt_growth: Money,
}

impl ChangeBreakdown {
    /// Non-empty parts in waterfall order.
    pub fn parts(&self) -> Vec<&ChangePart> {
        [
            self.deposits.as_ref(),
            self.debt_payments.as_ref(),
            self.growth.as_ref(),
            self.unexplained.as_ref(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Look up one part by kind.
    pub fn part(&self, kind: ChangePartKind) -> Option<&ChangePart> {
        match kind {
            ChangePartKind::Deposits => self.deposits.as_ref(),
            ChangePartKind::DebtPayments => self.debt_payments.as_ref(),
            ChangePartKind::Growth => self.growth.as_ref(),
            ChangePartKind::Unexplained => self.unexplained.as_ref(),
        }
    }

    /// Whether `kind` is present in this breakdown.
    pub fn has_part(&self, kind: ChangePartKind) -> bool {
        self.part(kind).is_some()
    }

    /// Net deposits & withdrawals total (`$0` when there are no explained assets).
    pub fn deposits_total(&self) -> Money {
        self.deposits.as_ref().map_or(Money::ZERO, |p| p.total)
    }

    /// Debt payments total (`$0` when there are no explained debts).
    pub fn debt_payments_total(&self) -> Money {
        self.debt_payments.as_ref().map_or(Money::ZERO, |p| p.total)
    }

    fn empty_same(id: SnapshotId, date: Date, balance: Money) -> Self {
        Self {
            from: id, to: id, from_date: date, to_date: date,
            same_snapshot: true, adjacent: false, pair_count: 0,
            start: balance, end: balance, change: Money::ZERO,
            deposits: None, debt_payments: None, growth: None, unexplained: None,
            net_paid: Money::ZERO, growth_total: Money::ZERO,
            explained_total: Money::ZERO, unexplained_total: Money::ZERO,
            explained_count: 0, unexplained_count: 0, total_accounts: 0,
            missing_entry_count: 0, missing_balance_count: 0, missing_between_balance_count: 0,
            linked_bill_count: 0, linked_bill_total: Money::ZERO,
            debt_balance_change: Money::ZERO, investment_growth: Money::ZERO,
            other_asset_growth: Money::ZERO, debt_growth: Money::ZERO,
        }
    }
}

fn sort_contributors(items: &mut [Contributor]) {
    items.sort_by(|a, b| {
        b.amount
            .abs()
            .cmp(&a.amount.abs())
            .then_with(|| cmp_name(&a.name, &b.name))
            .then_with(|| a.account.cmp(&b.account))
    });
}

fn cmp_name(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

fn is_market_asset(cat: AccountCategory) -> bool {
    matches!(cat, AccountCategory::Investment | AccountCategory::Retirement | AccountCategory::Crypto)
}

fn make_part(kind: ChangePartKind, mut items: Vec<Contributor>) -> Option<ChangePart> {
    if items.is_empty() {
        return None;
    }
    sort_contributors(&mut items);
    let total = items.iter().map(|c| c.amount).sum();
    Some(ChangePart { kind, total, items })
}

impl Data {
    /// Explains the net worth change between snapshots `e` and `l` (in either order), reusing
    /// [`Data::split`] and [`Data::paid_pair`]. Returns `None` if either snapshot does not exist.
    pub fn change_breakdown(&self, e: SnapshotId, l: SnapshotId) -> Option<ChangeBreakdown> {
        let (mut a, mut b) = (self.snapshot(e)?, self.snapshot(l)?);
        if a.date > b.date {
            std::mem::swap(&mut a, &mut b);
        }
        let start = a.totals(&self.accounts).net_worth;
        let end = b.totals(&self.accounts).net_worth;
        let change = end - start;
        if a.id == b.id {
            return Some(ChangeBreakdown::empty_same(a.id, a.date, start));
        }
        let i = self.snapshots.iter().position(|s| s.id == a.id)?;
        let j = self.snapshots.iter().position(|s| s.id == b.id)?;
        let span = &self.snapshots[i..=j];
        let pair_count = j - i;
        let adjacent = pair_count == 1;
        let index = super::saved::SpanIndex::new(self, span);
        let split = self.split_with_index(a, b, span, Some(&index));

        let mut deposit_items = Vec::new();
        let mut debt_items = Vec::new();
        let mut growth_items = Vec::new();
        let mut unexplained_items = Vec::new();

        let mut explained_count = 0usize;
        let mut missing_entry_count = 0usize;
        let mut missing_balance_count = 0usize;
        let mut missing_between_balance_count = 0usize;
        let mut linked_bill_count = 0usize;
        let mut linked_bill_total = Money::ZERO;
        let mut debt_balance_change = Money::ZERO;
        let mut investment_growth = Money::ZERO;
        let mut other_asset_growth = Money::ZERO;
        let mut debt_growth = Money::ZERO;

        for row in &split.rows {
            let Some(acc) = self.account(row.account) else { continue };
            let effect = match (row.earlier, row.later) {
                (Some(x), Some(y)) => if row.liability { x - y } else { y - x },
                (Some(x), None) => if row.liability { x } else { -x },
                (None, Some(y)) => if row.liability { -y } else { y },
                (None, None) => Money::ZERO,
            };

            if let (Some(paid), Some(growth)) = (row.paid, row.growth) {
                explained_count += 1;
                if row.liability {
                    let mut linked_bills = Vec::new();
                    let mut bills_sum = Money::ZERO;
                    let mut adjustments_sum = Money::ZERO;
                    let mut has_adjustment = false;
                    let mut entered_sum = Money::ZERO;
                    let mut has_entered = false;
                    let mut all_zero_entries = true;
                    for k in 0..pair_count {
                        let p = index.paid_pair(row.account, k);
                        if p.bills > 0 {
                            all_zero_entries = false;
                            for bill in index.linked(row.account, k) {
                                bills_sum += bill.amount;
                                linked_bills.push(LinkedPayment {
                                    bill: bill.id,
                                    date: bill.date,
                                    payee: bill.payee.clone(),
                                    amount: bill.amount,
                                });
                            }
                            if let Some(adj) = p.adjustment {
                                adjustments_sum += adj;
                                has_adjustment = true;
                            }
                        } else if let Some(amt) = p.amount {
                            if !amt.is_zero() {
                                all_zero_entries = false;
                            }
                            entered_sum += amt;
                            has_entered = true;
                        } else {
                            all_zero_entries = false;
                        }
                    }
                    linked_bill_count += linked_bills.len();
                    linked_bill_total += bills_sum;
                    debt_balance_change += effect;
                    debt_growth += growth;
                    debt_items.push(Contributor {
                        account: acc.id,
                        name: acc.name.clone(),
                        category: acc.category,
                        liability: true,
                        archived: acc.archived,
                        amount: paid,
                        earlier: row.earlier,
                        later: row.later,
                        change: effect,
                        paid: Some(paid),
                        recorded_zero: all_zero_entries,
                        linked_bills,
                        adjustments: has_adjustment.then_some(adjustments_sum),
                        entered: has_entered.then_some(entered_sum),
                        gap: None,
                    });
                } else {
                    if is_market_asset(acc.category) {
                        investment_growth += growth;
                    } else {
                        other_asset_growth += growth;
                    }
                    let recorded_zero = paid.is_zero()
                        && (0..pair_count).all(|k| {
                            let p = index.paid_pair(row.account, k);
                            p.bills == 0 && p.adjustment.is_none() && p.amount == Some(Money::ZERO)
                        });
                    deposit_items.push(Contributor {
                        account: acc.id,
                        name: acc.name.clone(),
                        category: acc.category,
                        liability: false,
                        archived: acc.archived,
                        amount: paid,
                        earlier: row.earlier,
                        later: row.later,
                        change: effect,
                        paid: Some(paid),
                        recorded_zero,
                        linked_bills: Vec::new(),
                        adjustments: None,
                        entered: Some(paid),
                        gap: None,
                    });
                }

                growth_items.push(Contributor {
                    account: acc.id,
                    name: acc.name.clone(),
                    category: acc.category,
                    liability: row.liability,
                    archived: acc.archived,
                    amount: growth,
                    earlier: row.earlier,
                    later: row.later,
                    change: effect,
                    paid: Some(paid),
                    recorded_zero: false,
                    linked_bills: Vec::new(),
                    adjustments: None,
                    entered: None,
                    gap: None,
                });
            } else {
                let reason = if row.earlier.is_none() {
                    missing_balance_count += 1;
                    GapReason::MissingEarlierBalance
                } else if row.later.is_none() {
                    missing_balance_count += 1;
                    GapReason::MissingLaterBalance
                } else if span[1..span.len() - 1].iter().any(|s| s.balance(row.account).is_none()) {
                    missing_balance_count += 1;
                    missing_between_balance_count += 1;
                    GapReason::MissingBetweenBalance
                } else {
                    missing_entry_count += 1;
                    let missing_pairs = (0..pair_count)
                        .filter(|&k| index.paid_pair(row.account, k).amount.is_none())
                        .count()
                        .max(1);
                    GapReason::NoPaidIn { missing_pairs }
                };
                unexplained_items.push(Contributor {
                    account: acc.id,
                    name: acc.name.clone(),
                    category: acc.category,
                    liability: row.liability,
                    archived: acc.archived,
                    amount: effect,
                    earlier: row.earlier,
                    later: row.later,
                    change: effect,
                    paid: None,
                    recorded_zero: false,
                    linked_bills: Vec::new(),
                    adjustments: None,
                    entered: None,
                    gap: Some(reason),
                });
            }
        }

        let unexplained_count = unexplained_items.len();
        let total_accounts = explained_count + unexplained_count;
        let deposits = make_part(ChangePartKind::Deposits, deposit_items);
        let debt_payments = make_part(ChangePartKind::DebtPayments, debt_items);
        let growth = make_part(ChangePartKind::Growth, growth_items);
        let unexplained = make_part(ChangePartKind::Unexplained, unexplained_items);

        let net_paid = deposits.as_ref().map_or(Money::ZERO, |p| p.total)
            + debt_payments.as_ref().map_or(Money::ZERO, |p| p.total);
        let growth_total = growth.as_ref().map_or(Money::ZERO, |p| p.total);
        let explained_total = net_paid + growth_total;
        let unexplained_total = unexplained.as_ref().map_or(Money::ZERO, |p| p.total);

        Some(ChangeBreakdown {
            from: a.id,
            to: b.id,
            from_date: a.date,
            to_date: b.date,
            same_snapshot: false,
            adjacent,
            pair_count,
            start,
            end,
            change,
            deposits,
            debt_payments,
            growth,
            unexplained,
            net_paid,
            growth_total,
            explained_total,
            unexplained_total,
            explained_count,
            unexplained_count,
            total_accounts,
            missing_entry_count,
            missing_balance_count,
            missing_between_balance_count,
            linked_bill_count,
            linked_bill_total,
            debt_balance_change,
            investment_growth,
            other_asset_growth,
            debt_growth,
        })
    }
}

#[cfg(test)]
#[path = "saved_change_tests.rs"]
mod tests;
