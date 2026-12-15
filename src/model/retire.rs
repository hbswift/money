//! Retirement: can I retire at the age I'd like, and how early could I? A year-by-year test
//! from this book's accounts, with a rate of tax per kind of money typed by the user (no tax
//! tables). An estimate, not financial or tax advice.
//!
//! **The arithmetic** (nominal money in `f64`, shown in today's money, rounded at the edge):
//!
//! - *Years.* Year `t = 0` is this year; everyone is `t` years older in year `t`. The household
//!   is retired once everyone has reached their retirement age; the test shifts everyone's
//!   retirement by the same number of years to find the earliest that works. The money has to
//!   pay for every year up to, not including, the year the youngest person reaches the end age.
//! - *Before retirement* each counted account moves as in Projections under the chosen
//!   scenario, month by month (`AccountStart::step`: a twelfth of its annual rate, then its
//!   monthly amount), so the two pages agree. Debts and accounts not counted are left out.
//! - *At retirement* the accounts pool into three kinds of money by their tax treatment:
//!   taxed on gains (a brokerage account), taxed as income (a 401(k), an IRA), not taxed (a
//!   Roth, an HSA, cash).
//! - *Each retired year*, at its start: spending is `12 × monthly spending × (1 + inflation)^t`
//!   (typed in today's money, rising with inflation). Other income then running is inflated the
//!   same way, and a taxed income loses the income rate. What income doesn't cover is taken
//!   from savings in a fixed order: gains-taxed money, then income-taxed, then untaxed. To
//!   leave `x` after tax at rate `τ` the withdrawal is **grossed up**: `x / (1 − τ)` comes
//!   out and `x·τ / (1 − τ)` of it is tax. A pot that can't cover it is emptied and the rest
//!   comes from the next. Income beyond the year's spending is not saved. What is left then
//!   grows for the year at the after-retirement rate.
//! - *Today's money.* A nominal amount in year `t` is divided by `(1 + inflation)^t`: a real
//!   return, not a nominal one, is what the chart and table show.
//! - *The 4% rule*, as a cross-check only: savings at retirement (today's money) against 25
//!   times a year's spending. It knows nothing of taxes, other income or the end age.
//!
//! Worked example (`retire_tests.rs`): $10,000 gains-taxed at 10%, $20,000 income-taxed at
//! 20%, $11,000 untaxed, $1,000 a month, no growth or inflation, retiring now at 60 until 63.
//! Year 1: 10,000 out of the first pot leaves 9,000 after tax; the other 3,000 takes 3,750
//! from the second. Year 2: 15,000 from the second for 12,000. Year 3: its last 1,250 gives
//! 1,000 and the untaxed pot gives 11,000. Nothing is left, and nothing was missed.

use serde::{Deserialize, Serialize};

use super::projection::AccountStart;
use super::{Account, AccountCategory, AccountId, AccountKind, Data, Date, Money, ScenarioId, ScenarioPreset};

/// How withdrawals from an account are taxed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxTreatment {
    /// Taxed on gains: a brokerage account.
    Taxable,
    /// Taxed as income: a 401(k), a traditional IRA.
    Deferred,
    /// Not taxed: a Roth, an HSA, cash.
    Free,
}

impl TaxTreatment {
    /// The order money is spent in.
    pub const ALL: [TaxTreatment; 3] = [TaxTreatment::Taxable, TaxTreatment::Deferred, TaxTreatment::Free];

    pub fn label(self) -> &'static str {
        match self {
            TaxTreatment::Taxable => "Taxed on gains",
            TaxTreatment::Deferred => "Taxed as income",
            TaxTreatment::Free => "Not taxed",
        }
    }

    /// The sensible guess for an account that hasn't been asked about.
    pub fn guess(a: &Account) -> TaxTreatment {
        let name = a.name.to_lowercase();
        if name.contains("roth") || name.contains("hsa") || name.contains("health savings") || name.contains("529") {
            return TaxTreatment::Free;
        }
        match a.category {
            AccountCategory::Retirement => TaxTreatment::Deferred,
            AccountCategory::Cash => TaxTreatment::Free,
            _ => TaxTreatment::Taxable,
        }
    }

    fn index(self) -> usize {
        match self {
            TaxTreatment::Taxable => 0,
            TaxTreatment::Deferred => 1,
            TaxTreatment::Free => 2,
        }
    }
}

/// Upper limit for entered and suggested retirement ages.
pub const MAX_RETIRE_AGE: u32 = 110;

/// One person: the year they were born (their age follows the calendar) and the age they
/// would like to retire at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retiree {
    #[serde(default)]
    pub name: String,
    pub born: i32,
    pub retire_age: u32,
}

/// Other income in retirement: an amount a month in today's money, from an age of one of the
/// people, to an age or for life.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Income {
    pub id: u64,
    pub name: String,
    pub monthly: Money,
    /// Whose age `from_age` and `to_age` are: 0 or 1.
    #[serde(default)]
    pub person: usize,
    pub from_age: u32,
    /// The age it stops at (not paid in that year); `None`: for life.
    #[serde(default)]
    pub to_age: Option<u32>,
    /// Taxed at the income rate.
    #[serde(default)]
    pub taxed: bool,
}

/// The page's inputs, saved with the book.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Retirement {
    /// One or two people; empty until the page is first filled in.
    pub people: Vec<Retiree>,
    /// What the household expects to spend each month, in today's money.
    pub monthly_spend: Money,
    pub inflation_bp: i32,
    pub end_age: u32,
    /// The scenario that grows the accounts until retirement (`None`: Expected, else the first).
    pub scenario: Option<ScenarioId>,
    /// Growth a year after retirement.
    pub growth_after_bp: i32,
    /// Federal and state combined, on money taxed as income.
    pub income_tax_bp: i32,
    /// Federal and state combined, on money taxed on its gains.
    pub gains_tax_bp: i32,
    /// Accounts whose "counts toward retirement" tick differs from the default for their kind.
    pub counted: Vec<(AccountId, bool)>,
    pub incomes: Vec<Income>,
}

impl Default for Retirement {
    fn default() -> Retirement {
        Retirement {
            people: Vec::new(),
            monthly_spend: Money::ZERO,
            inflation_bp: 300,
            end_age: 95,
            scenario: None,
            growth_after_bp: 400,
            income_tax_bp: 2_200,
            gains_tax_bp: 1_500,
            counted: Vec::new(),
            incomes: Vec::new(),
        }
    }
}

impl Retirement {
    pub fn is_default(&self) -> bool {
        *self == Retirement::default()
    }

    /// Whether the test can run: someone, and something to spend.
    pub fn is_ready(&self) -> bool {
        !self.people.is_empty() && self.monthly_spend.is_positive()
    }

    /// The rate withdrawals of `kind` lose, as a fraction.
    pub fn rate(&self, kind: TaxTreatment) -> f64 {
        match kind {
            TaxTreatment::Taxable => f64::from(self.gains_tax_bp) / 10_000.0,
            TaxTreatment::Deferred => f64::from(self.income_tax_bp) / 10_000.0,
            TaxTreatment::Free => 0.0,
        }
    }
}

/// An account as the test sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pot {
    pub start: AccountStart,
    pub kind: TaxTreatment,
}

/// One year of the test, in today's money.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YearRow {
    pub year: i32,
    /// Each person's age that year.
    pub ages: Vec<u32>,
    pub retired: bool,
    /// Savings at the start of the year.
    pub start: Money,
    pub spending: Money,
    /// Other income after its tax.
    pub income: Money,
    /// Taken out of savings, tax included.
    pub withdrawn: Money,
    /// The tax in `withdrawn`.
    pub tax: Money,
    /// Spending that nothing was left to pay.
    pub unmet: Money,
    /// Savings at the end of the year.
    pub end: Money,
}

/// The test for one retirement timing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Years from now until the household is retired.
    pub years_to_retire: u32,
    pub rows: Vec<YearRow>,
    /// Savings on the day of retirement, in today's money.
    pub at_retirement: Money,
    /// The first person's age in the year the money runs out; `None`: it lasts.
    pub runs_out_at: Option<u32>,
}

impl Plan {
    /// Whether any retired year was tested. A retirement at or past the end age (or pushed
    /// there for one of two people) has none: nothing was asked of the money.
    pub fn tested(&self) -> bool {
        self.rows.iter().any(|r| r.retired)
    }

    /// The money paid for every retired year, and there was at least one: a plan that tests
    /// no retired year doesn't "last".
    pub fn lasts(&self) -> bool {
        self.tested() && self.runs_out_at.is_none()
    }

    /// What is left at the end, in today's money.
    pub fn left(&self) -> Money {
        self.rows.last().map(|r| r.end).unwrap_or_default()
    }
}

/// The 4% rule's figures, in today's money.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FourPercent {
    /// 25 times a year's spending.
    pub needs: Money,
    /// Savings at the retirement asked for.
    pub has: Money,
}

impl FourPercent {
    pub fn enough(&self) -> bool {
        self.has >= self.needs
    }
}

/// The page's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The plan at the ages asked for.
    pub asked: Plan,
    /// The first person's age at the earliest retirement that lasts; `None`: none found
    /// before the end age.
    pub earliest: Option<u32>,
    pub four_percent: FourPercent,
}

/// Runs the test: `shift` moves everyone's retirement by that many years (negative: earlier).
pub fn plan(r: &Retirement, pots: &[Pot], this_year: i32, shift: i32) -> Plan {
    let age_now = |p: &Retiree| (this_year - p.born).max(0) as u32;
    let to_retire = r.people.iter().map(|p| (p.retire_age as i32 + shift - age_now(p) as i32).max(0) as u32).max().unwrap_or(0);
    let youngest = r.people.iter().map(age_now).min().unwrap_or(0);
    let horizon = r.end_age.saturating_sub(youngest).max(to_retire);
    let inflation = f64::from(r.inflation_bp) / 10_000.0;
    let growth = f64::from(r.growth_after_bp) / 10_000.0;
    let real = |nominal: f64, t: u32| Money::from_units_f64(nominal / (1.0 + inflation).powi(t as i32));
    let mut accounts: Vec<f64> = pots.iter().map(|p| p.start.balance.max(0.0)).collect();
    let mut pools = [0.0f64; 3];
    let mut out = Plan { years_to_retire: to_retire, rows: Vec::new(), at_retirement: Money::ZERO, runs_out_at: None };
    let total = |accounts: &[f64], pools: &[f64; 3], retired: bool| if retired { pools.iter().sum::<f64>() } else { accounts.iter().sum::<f64>() };
    for t in 0..horizon {
        let retired = t >= to_retire;
        if t == to_retire {
            for (p, b) in pots.iter().zip(&accounts) {
                pools[p.kind.index()] += b;
            }
            out.at_retirement = real(pools.iter().sum(), t);
        }
        let mut row = YearRow {
            year: this_year + t as i32,
            ages: r.people.iter().map(|p| age_now(p) + t).collect(),
            retired,
            start: real(total(&accounts, &pools, retired), t),
            spending: Money::ZERO,
            income: Money::ZERO,
            withdrawn: Money::ZERO,
            tax: Money::ZERO,
            unmet: Money::ZERO,
            end: Money::ZERO,
        };
        if retired {
            let up = (1.0 + inflation).powi(t as i32);
            let spending = 12.0 * r.monthly_spend.to_units_f64() * up;
            let income: f64 = r
                .incomes
                .iter()
                .filter(|i| {
                    let age = r.people.get(i.person).or(r.people.first()).map(age_now).unwrap_or(0) + t;
                    age >= i.from_age && i.to_age.is_none_or(|to| age < to)
                })
                .map(|i| 12.0 * i.monthly.to_units_f64() * up * if i.taxed { 1.0 - r.rate(TaxTreatment::Deferred) } else { 1.0 })
                .sum();
            let mut need = (spending - income).max(0.0);
            let (mut withdrawn, mut tax) = (0.0, 0.0);
            for kind in TaxTreatment::ALL {
                let keep = 1.0 - r.rate(kind);
                let pool = &mut pools[kind.index()];
                if need <= 0.0 || *pool <= 0.0 || keep <= 0.0 {
                    continue;
                }
                // Grossed up: to leave `need` after tax, `need / keep` has to come out.
                let gross = (need / keep).min(*pool);
                *pool -= gross;
                withdrawn += gross;
                tax += gross * (1.0 - keep);
                need -= gross * keep;
            }
            if need > 0.005 && out.runs_out_at.is_none() {
                out.runs_out_at = Some(row.ages.first().copied().unwrap_or(0));
            }
            for pool in &mut pools {
                *pool *= 1.0 + growth;
            }
            row.spending = real(spending, t);
            row.income = real(income, t);
            row.withdrawn = real(withdrawn, t);
            row.tax = real(tax, t);
            row.unmet = real(need.max(0.0), t);
        } else {
            for (p, b) in pots.iter().zip(accounts.iter_mut()) {
                for _ in 0..12 {
                    *b = p.start.step(*b);
                }
            }
        }
        row.end = real(total(&accounts, &pools, retired), t + 1);
        out.rows.push(row);
    }
    if to_retire >= horizon {
        // Never retired within the horizon: nothing was tested.
        out.at_retirement = real(accounts.iter().sum(), horizon);
    }
    out
}

/// The plan as asked, the earliest retirement that lasts, and the 4% rule beside them.
pub fn answer(r: &Retirement, pots: &[Pot], this_year: i32) -> Answer {
    let asked = plan(r, pots, this_year, 0);
    // Move the requested ages together. Intersect the shifts each person's
    // age field permits so the result can be applied in either partner order.
    let earliest = r.people.first().and_then(|first| {
        let mut soonest = i32::MIN;
        let mut latest = i32::MAX;
        for p in &r.people {
            let age = (this_year - p.born).max(1);
            let requested = p.retire_age as i32;
            soonest = soonest.max(age - requested);
            latest = latest.min(MAX_RETIRE_AGE as i32 - requested);
        }
        (soonest..=latest)
            .find(|&shift| plan(r, pots, this_year, shift).lasts())
            .map(|shift| (first.retire_age as i32 + shift) as u32)
    });
    let needs = Money::from_cents(r.monthly_spend.cents().saturating_mul(12 * 25));
    Answer { four_percent: FourPercent { needs, has: asked.at_retirement }, asked, earliest }
}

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
                self.counts_toward_retirement(a).then(|| Pot { start, kind: a.tax_treatment() })
            })
            .collect()
    }

    /// The page's answer for `today`; `None` until there is someone and something to spend.
    pub fn retirement_answer(&self, today: Date) -> Option<Answer> {
        self.retire.is_ready().then(|| answer(&self.retire, &self.retirement_pots(), today.year()))
    }
}

#[cfg(test)]
#[path = "retire_tests.rs"]
mod tests;
