//! Retirement's view of the book (`model::retire` has the test itself): which accounts count,
//! how each is taxed, the known cost of money taxed on gains, and the pots the test starts
//! from.

use super::retire::{Answer, Pot, TaxTreatment, answer};
use super::{Account, AccountCategory, AccountId, AccountKind, Data, Date, Money, ScenarioPreset};

impl Account {
    /// How withdrawals are taxed: as set on the Retirement page, else the guess for its kind.
    pub fn tax_treatment(&self) -> TaxTreatment {
        self.tax.unwrap_or_else(|| TaxTreatment::guess(self))
    }
}

impl Data {
    /// Whether an account counts toward retirement: as ticked, else by its kind (not the
    /// house or the car; never a debt).
    pub fn counts_toward_retirement(&self, a: &Account) -> bool {
        if a.kind() == AccountKind::Liability {
            return false;
        }
        let default = !matches!(a.category, AccountCategory::Property | AccountCategory::Vehicle);
        self.retire.counted.iter().find(|(id, _)| *id == a.id).map_or(default, |(_, on)| *on)
    }

    /// The scenario that grows the accounts until retirement.
    pub fn retirement_scenario(&self) -> Option<&super::Scenario> {
        self.retire
            .scenario
            .and_then(|id| self.scenario(id))
            .or_else(|| self.scenarios.iter().find(|s| s.preset == Some(ScenarioPreset::Expected)))
            .or(self.scenarios.first())
    }

    /// The assets the tick-list shows: every active one, then archived ones that still have
    /// a balance in the latest snapshot (Projections holds those flat, and the plan starts
    /// from them too, so they must be there to untick).
    pub fn retirement_accounts(&self) -> Vec<&Account> {
        self.active_accounts().chain(self.held_accounts().map(|(a, _)| a)).filter(|a| !a.is_liability()).collect()
    }

    /// What the plan starts from, as the tick-list totals it: the ticked accounts' latest
    /// balances, an overdrawn one counting as nothing (the test can't spend a negative
    /// balance, and doesn't take it off the others).
    pub fn retirement_counted(&self) -> Money {
        let latest = self.latest_snapshot();
        self.retirement_accounts()
            .into_iter()
            .filter(|a| self.counts_toward_retirement(a))
            .filter_map(|a| latest.and_then(|s| s.balance(a.id)))
            .fold(Money::ZERO, |sum, m| sum + m.max(Money::ZERO))
    }

    /// The counted accounts as the test starts from them: the latest balances, the scenario's
    /// rates and monthly amounts, each with its tax treatment.
    pub fn retirement_pots(&self) -> Vec<Pot> {
        let Some(starts) = self.retirement_scenario().and_then(|s| self.projection_starts(s)) else { return Vec::new() };
        starts
            .into_iter()
            .filter_map(|start| {
                let a = self.account(start.account)?;
                let kind = a.tax_treatment();
                let basis = if kind == TaxTreatment::Taxable { self.known_cost(a.id).to_units_f64() } else { 0.0 };
                self.counts_toward_retirement(a).then_some(Pot { start, kind, basis })
            })
            .collect()
    }

    /// What is known of an account's cost: its holdings' cost bases where they have one, each
    /// counted no higher than the holding's value, the whole no higher than the account's
    /// balance in the latest snapshot, which is what the plan starts from (an account that
    /// snapshot doesn't record starts at nothing, so nothing of its cost is known; the part of
    /// a balance not in holdings has no known cost either). Nothing for a debt. The pots'
    /// basis and the page's disclosure both read this, so they can't disagree.
    pub fn known_cost(&self, account: AccountId) -> Money {
        let cost: Money = self.holdings_of(account).filter_map(|h| h.cost.map(|c| c.min(h.value).max(Money::ZERO))).sum();
        let start = self.latest_snapshot().and_then(|s| s.balance(account)).unwrap_or_default();
        cost.min(start.max(Money::ZERO))
    }

    /// The counted accounts taxed on gains: their balances added up, and how much of that has
    /// a known cost (what the page says; the rest is treated as gain).
    pub fn retirement_gains_cost(&self) -> (Money, Money) {
        let latest = self.latest_snapshot();
        self.retirement_accounts()
            .into_iter()
            .filter(|a| self.counts_toward_retirement(a) && a.tax_treatment() == TaxTreatment::Taxable)
            .fold((Money::ZERO, Money::ZERO), |(balance, cost), a| {
                let b = latest.and_then(|s| s.balance(a.id)).unwrap_or_default().max(Money::ZERO);
                (balance + b, cost + self.known_cost(a.id))
            })
    }

    /// The page's answer for `today`; `None` until there is someone and something to spend.
    pub fn retirement_answer(&self, today: Date) -> Option<Answer> {
        self.retire.is_ready().then(|| answer(&self.retire, &self.retirement_pots(), today.year()))
    }
}
