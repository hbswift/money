//! Credit card limits and utilization. The balances are the latest snapshot's only, even when
//! a card's own newest balance is older; archived cards count nowhere.

use super::{Account, AccountCategory, AccountId, Data, Money};

/// What is owed against a limit: one card's, or the sums of several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Utilization {
    /// Never below zero: a card in credit has used nothing.
    pub used: Money,
    /// Always above zero.
    pub limit: Money,
}

impl Utilization {
    /// `used` as a fraction of `limit`; past 1 over the limit.
    pub fn ratio(self) -> f64 {
        self.used.to_units_f64() / self.limit.to_units_f64()
    }

    /// More is owed than the limit allows, to the cent. Exactly at the limit isn't over.
    pub fn is_over(self) -> bool {
        self.used > self.limit
    }
}

/// Every active credit card with a limit, together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreditSummary {
    pub total_limit: Money,
    /// Over the cards that have a balance too, so its limit can be less than `total_limit`.
    /// `None` when none has.
    pub utilization: Option<Utilization>,
}

impl Account {
    /// A limit belongs to a credit card and is above zero; any other is dropped.
    pub(super) fn normalize_credit_limit(&mut self) {
        self.credit_limit = self.credit_limit.filter(|l| self.category == AccountCategory::CreditCard && l.is_positive());
    }
}

impl Data {
    /// Sets or clears a credit card's limit. Ignored for any other account.
    pub fn set_credit_limit(&mut self, id: AccountId, limit: Option<Money>) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
            a.credit_limit = limit;
            a.normalize_credit_limit();
        }
    }

    /// One card's utilization, when it is active and has a limit and a balance in the latest
    /// snapshot.
    pub fn utilization(&self, card: &Account) -> Option<Utilization> {
        let limit = card.credit_limit.filter(|_| !card.archived)?;
        let owed = self.latest_snapshot()?.balance(card.id)?;
        Some(Utilization { used: owed.max(Money::ZERO), limit })
    }

    /// The total limit and utilization, or `None` when no active card has a limit.
    pub fn credit_summary(&self) -> Option<CreditSummary> {
        let total_limit: Money = self.active_accounts().filter_map(|a| a.credit_limit).sum();
        let utilization = self
            .active_accounts()
            .filter_map(|a| self.utilization(a))
            .reduce(|a, b| Utilization { used: a.used + b.used, limit: a.limit + b.limit });
        total_limit.is_positive().then_some(CreditSummary { total_limit, utilization })
    }
}

#[cfg(test)]
#[path = "credit_tests.rs"]
mod tests;
