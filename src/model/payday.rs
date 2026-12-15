//! The payslip's "Each payday" column: every row a share of its year, rounded so that the
//! column adds up to the take-home it shows.
//!
//! - Gross pay per payday is `round(gross ÷ n)` and take-home per payday `round(take-home ÷
//!   n)`, each to the cent, half away from zero ([`Person::per_period`]): the take-home is the
//!   figure every screen states per payday (the payslip, the summary, what-if, Add income's
//!   Pay button), so it is never adjusted.
//! - The rows that come off (before-tax lines, the worked-out income taxes, typed taxes,
//!   after-tax lines, each kind in the order entered: the payslip's order) share `gross per
//!   payday − take-home per payday` by the largest remainder: each row's year ÷ `n` rounded
//!   down, then a cent more for the rows with the largest remainders (ties to the row higher
//!   on the payslip) until they add up. Only a row with an amount for the year takes (or
//!   gives up) such a cent: a row that is nothing for the year is nothing each payday. Each
//!   row is within a cent of its own year ÷ `n`.
//! - Taxable pay per payday is gross per payday less the before-tax rows.
//!
//! Example: $77,777.77 every two weeks, 7.01% before tax, taxes of 6.2%, 1.45% and 4.33%:
//! gross per payday $2,991.45 and take-home $63,660.95 ÷ 26 = $2,448.50. The rows' years are
//! $5,452.22, $4,484.18, $1,048.72 and $3,131.70; ÷ 26 they are 209.7007…, 172.4684…,
//! 40.3353… and 120.45. Rounded one by one ($209.70, $172.47, $40.34, $120.45) they came to
//! $542.96, a cent more than the $542.95 between gross and take-home, so the rows added up
//! to $2,448.49. Rounded down they are $542.94; the largest remainder (Social Security's
//! .4684) takes the missing cent: $209.70, $172.47, $40.33, $120.45.

use super::pay::{Breakdown, LineKind, Person};
use super::{Money, PayLineId};

/// One payday's share of a year's payslip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Payday {
    pub gross: Money,
    pub taxable: Money,
    pub take_home: Money,
    /// Each typed line's share, in the person's order.
    pub lines: Vec<(PayLineId, Money)>,
    /// Each worked-out income tax's share, in `IncomeTax::lines` order (federal, then state).
    pub worked: Vec<Money>,
}

impl Payday {
    pub fn line(&self, id: PayLineId) -> Money {
        self.lines.iter().find(|(l, _)| *l == id).map(|(_, m)| *m).unwrap_or_default()
    }
}

/// `amounts` (each a year) shared over `n` paydays so they add up to `total` exactly, by the
/// largest remainder. `total` must be within the rows' count of cents of their exact sum.
pub fn shares(amounts: &[Money], n: i64, total: Money) -> Vec<Money> {
    let n = n.max(1);
    let mut out: Vec<i64> = amounts.iter().map(|m| m.cents().div_euclid(n)).collect();
    let rest = amounts.iter().map(|m| m.cents().rem_euclid(n));
    // A row that is nothing for the year stays nothing each payday: only rows with an amount
    // take or give a cent (all of them only if none has one, so the column still adds up).
    let mut order: Vec<(usize, i64)> = rest.enumerate().filter(|(i, _)| !amounts[*i].is_zero()).collect();
    if order.is_empty() {
        order = amounts.iter().map(|m| m.cents().rem_euclid(n)).enumerate().collect();
    }
    // Largest remainder first; ties to the earlier row.
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut extra = total.cents() - out.iter().sum::<i64>();
    for (i, _) in order.iter().cycle().take(amounts.len() * 2) {
        match extra {
            0 => break,
            e if e > 0 => {
                out[*i] += 1;
                extra -= 1;
            }
            _ => {
                out[*i] -= 1;
                extra += 1;
            }
        }
    }
    out.into_iter().map(Money::from_cents).collect()
}

impl Person {
    /// `b`'s year as one payday (the module docs): the column adds up to the take-home shown.
    pub fn payday(&self, b: &Breakdown) -> Payday {
        let n = self.frequency.per_year();
        let gross = self.per_period(b.gross);
        let take_home = self.per_period(b.take_home);
        // The payslip's order (`pay::person`): before-tax lines, the worked-out taxes, typed
        // taxes, then after-tax lines, each kind in the order entered.
        let of_kind = |kind: LineKind| self.lines.iter().filter(move |l| l.kind == kind).map(|l| l.id);
        let before: Vec<PayLineId> = of_kind(LineKind::BeforeTax).collect();
        let after: Vec<PayLineId> = of_kind(LineKind::Tax).chain(of_kind(LineKind::AfterTax)).collect();
        let worked: Vec<Money> = b.income_tax.lines().map(|w| w.tax).collect();
        let amounts: Vec<Money> = before.iter().map(|id| b.line(*id)).chain(worked.iter().copied()).chain(after.iter().map(|id| b.line(*id))).collect();
        let each = shares(&amounts, n, gross - take_home);
        let (front, back) = each.split_at(before.len());
        let (worked_each, after_each) = back.split_at(worked.len());
        let taxable = (gross - front.iter().copied().sum::<Money>()).max(Money::ZERO);
        let mut lines: Vec<(PayLineId, Money)> = before.iter().copied().zip(front.iter().copied()).chain(after.iter().copied().zip(after_each.iter().copied())).collect();
        lines.sort_by_key(|(id, _)| self.lines.iter().position(|l| l.id == *id));
        Payday { gross, taxable, take_home, lines, worked: worked_each.to_vec() }
    }
}

#[cfg(test)]
#[path = "payday_tests.rs"]
mod tests;
