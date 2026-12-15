//! Pay for a household (the owner's call, 14 December 2026, reversing "each person on their
//! own pay" for this case): **two people who both file married jointly are one return.**
//!
//! - When exactly two people in the book have the filing status married filing jointly,
//!   federal income tax is worked out once, on their combined taxable pay (one joint standard
//!   deduction, the joint brackets), and shared between them in proportion to each one's
//!   taxable pay. The first of the two in the book takes `round(J × mine ÷ both)` (half away
//!   from zero), the second `J − ` the first's share, so the two shares add up to the joint
//!   tax `J` exactly. With no taxable pay between them there is no tax to share.
//! - Their state income tax is combined the same way when both name the same state (its joint
//!   schedule, its joint deduction or credit once). When their states differ, each one's state
//!   tax is on their own pay, as before.
//! - With only one person filing jointly, or more than two, everyone is worked out on their
//!   own pay, as before (`model::pay_tax`), and the screen says that understates the tax.
//! - Each year's figures use each person's own salary for that year (today's, raised by their
//!   own raises: [`Person::salary_in`]): the what-if salary is one person's with the partner's
//!   as it is; the coming years raise each by their own; the household total adds the shares,
//!   so it carries the joint tax once. Bonuses keep their own withholding.
//!
//! Worked example (`pay_joint_tests.rs`, the demo couple of `demo_more::paid`, 2026): Alex's
//! taxable pay $95,550 (`model::pay_tax`'s example), Sam's $68,400 − 5% − $216 = $64,764;
//! both file jointly in Oregon.
//!
//! ```text
//! combined taxable pay    95,550 + 64,764                            = 160,314
//! federal taxable         160,314 − 32,200                           = 128,114
//!   10% × 24,800                                                     =   2,480.00
//!   12% × (100,800 − 24,800)                                         =   9,120.00
//!   22% × (128,114 − 100,800)                                        =   6,009.08
//! the couple's federal tax                                              17,609.08
//!   Alex's share  17,609.08 × 95,550 ÷ 160,314 = 10,495.33…           →  10,495.33
//!   Sam's share   17,609.08 − 10,495.33                              =   7,113.75
//! Oregon taxable          160,314 − 5,820                            = 154,494
//!   4.75% × 9,100 + 6.75% × (22,800 − 9,100) + 8.75% × (154,494 − 22,800)
//!                         432.25 + 924.75 + 11,523.225               =  12,880.225 → 12,880.23
//!   less the personal exemption, a credit of 512                     −     512.00
//! the couple's Oregon tax                                               12,368.23
//!   Alex's share  12,368.23 × 95,550 ÷ 160,314 = 7,371.69…            →   7,371.69
//!   Sam's share   12,368.23 − 7,371.69                               =   4,996.54
//! ```

use super::pay::{Breakdown, Household, Person, YearPay, percent_of};
use super::pay_tax::JointWith;
use super::tax_tables::Filing;
use super::{Data, Date, Money, PersonId};

impl Person {
    /// The salary in `year`: today's, raised at the start of each later year (`None` with no
    /// salary, or for a year before today's).
    pub fn salary_in(&self, today: Date, year: i32) -> Option<Money> {
        let mut salary = self.salary_on(today)?.annual;
        if year < today.year() {
            return None;
        }
        for y in today.year() + 1..=year {
            salary += percent_of(salary, self.raise_for(y));
        }
        Some(salary)
    }

    /// [`Person::outlook`], each year's pay broken down by `breakdown(salary, year)`.
    pub fn outlook_with(&self, today: Date, years: u32, breakdown: impl Fn(Money, i32) -> Breakdown) -> Vec<YearPay> {
        let Some(mut salary) = self.salary_on(today).map(|s| s.annual) else { return Vec::new() };
        let mut out = Vec::new();
        for i in 0..=years {
            let year = today.year() + i as i32;
            let raise = (i > 0).then(|| self.raise_for(year));
            if let Some(bp) = raise {
                salary += percent_of(salary, bp);
            }
            let paid = self.bonuses_in(year, salary);
            let b = breakdown(salary, year);
            out.push(YearPay {
                year,
                raise_bp: raise,
                salary,
                take_home: b.take_home,
                bonus_gross: paid.iter().map(|b| b.gross).sum(),
                bonus_net: paid.iter().map(|b| b.net).sum(),
                income_tax: b.income_tax,
            });
        }
        out
    }
}

impl Data {
    /// The person `id` files one joint return with: the other of exactly two people filing
    /// married jointly, and whether `id` is the first of the two in the book.
    pub fn joint_partner(&self, id: PersonId) -> Option<(&Person, bool)> {
        let mut joint = self.pay.people.iter().filter(|p| p.filing == Some(Filing::MarriedJoint));
        let (Some(a), Some(b), None) = (joint.next(), joint.next(), joint.next()) else { return None };
        match id {
            _ if a.id == id => Some((b, true)),
            _ if b.id == id => Some((a, false)),
            _ => None,
        }
    }

    /// What a joint return with `p`'s partner needs to work out `p`'s share in `year`: the
    /// partner's taxable pay that year (today's salary raised by their own raises).
    fn joint_with(&self, p: &Person, year: i32, today: Date) -> Option<JointWith> {
        let (partner, first) = self.joint_partner(p.id)?;
        let partner_taxable = partner.salary_in(today, year).map_or(Money::ZERO, |s| partner.taxable_pay(s));
        let same_state = matches!((p.tax_state(), partner.tax_state()), (Some((a, _)), Some((b, _))) if a == b);
        Some(JointWith { partner: partner.name.clone(), partner_taxable, first, same_state })
    }

    /// `p`'s pay of `salary` in `year` after their lines and income tax, a married couple's
    /// one return shared between them (the module docs). What every screen shows.
    pub fn pay_breakdown(&self, p: &Person, salary: Money, year: i32, today: Date) -> Breakdown {
        p.breakdown_with(salary, year, self.joint_with(p, year, today).as_ref())
    }

    /// `p`'s coming years (this year, then `years` more), as [`Data::pay_breakdown`] works
    /// each out.
    pub fn pay_outlook(&self, p: &Person, today: Date, years: u32) -> Vec<YearPay> {
        p.outlook_with(today, years, |salary, year| self.pay_breakdown(p, salary, year, today))
    }

    /// Take-home per payday on `today`'s salary, the regular payslip Pay shows (no bonuses,
    /// no what-if): what Add income can fill in (B2). The same figure as the payslip's.
    pub fn payday_take_home(&self, p: &Person, today: Date) -> Option<Money> {
        let salary = p.salary_on(today)?;
        Some(p.per_period(self.pay_breakdown(p, salary.annual, today.year(), today).take_home))
    }

    /// Everyone's pay this year: salaries, take-home and bonuses after withholding.
    pub fn household(&self, today: Date) -> Household {
        let mut h = Household::default();
        for p in &self.pay.people {
            if let Some(y) = self.pay_outlook(p, today, 0).first() {
                h.salary += y.salary;
                h.take_home += y.take_home;
                h.bonus_net += y.bonus_net;
            }
        }
        h
    }
}

#[cfg(test)]
#[path = "pay_joint_tests.rs"]
mod tests;
