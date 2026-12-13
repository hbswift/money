//! Pay: each person's salary, the taxes and deductions that come off it, bonuses and raises,
//! and the take-home pay that leaves. Taxes and deductions are the user's own lines, an amount
//! or a percentage copied from a payslip; for a person with a filing status (and a state),
//! federal (and that state's) income tax is worked out from the bundled tables instead of
//! typed (`model::pay_tax` has that rule and its worked example). Social Security, Medicare
//! and everything else are always typed lines. An estimate, not tax advice.
//!
//! The arithmetic, in whole cents (a percentage is rounded half away from zero):
//!
//! - A year holds `n` pay periods: 52 weekly, 26 every two weeks, 24 twice a month, 12 monthly.
//! - A line is an **amount per pay period** (× `n` for the year) or a **percentage**. What a
//!   percentage is of depends on when the line comes off:
//!   - **before tax** (a 401(k) contribution, a health premium): of gross pay; it lowers
//!     taxable pay;
//!   - **a tax** (federal, state, Social Security, Medicare): of taxable pay, which is gross
//!     pay less the before-tax lines;
//!   - **after tax** (a parking fee, a Roth contribution): of gross pay; it doesn't change
//!     taxable pay.
//! - `take-home = gross − before-tax lines − taxes − after-tax lines`, and a pay period's
//!   share is the year's divided by `n`. The taxes are the typed tax lines and, for a person
//!   with a filing status, the income tax worked out from the tables on taxable pay
//!   (`model::pay_tax`); the worked-out tax doesn't change what a typed percentage is of.
//! - "What if my salary were X" runs the same lines over X: percentages scale, fixed amounts
//!   stay, and worked-out income tax follows the brackets.
//! - A bonus is a fixed amount or a percentage of the year's salary, every year or in one
//!   year, with its own withholding percentage: `net = gross − gross × withholding`. It is
//!   added on top of take-home.
//! - A raise is one percentage applied at the start of each coming year, unless that year has
//!   its own: `salary(y) = salary(y − 1) × (1 + raise(y))`. A percentage bonus grows with it.
//!   Each coming year's worked-out income tax is from that year's tables where there are
//!   any, and says which year's stood in where there aren't.

use serde::{Deserialize, Serialize};

use super::pay_tax::IncomeTax;
use super::tax_tables::Filing;
use super::{BonusId, Data, Date, Money, PayLineId, PersonId};

/// How often someone is paid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Weekly,
    #[default]
    EveryTwoWeeks,
    TwiceAMonth,
    Monthly,
}

impl Frequency {
    pub const ALL: [Frequency; 4] = [Frequency::Weekly, Frequency::EveryTwoWeeks, Frequency::TwiceAMonth, Frequency::Monthly];

    /// Pay periods in a year.
    pub fn per_year(self) -> i64 {
        match self {
            Frequency::Weekly => 52,
            Frequency::EveryTwoWeeks => 26,
            Frequency::TwiceAMonth => 24,
            Frequency::Monthly => 12,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Frequency::Weekly => "Weekly",
            Frequency::EveryTwoWeeks => "Every two weeks",
            Frequency::TwiceAMonth => "Twice a month",
            Frequency::Monthly => "Monthly",
        }
    }

    /// "paid …": `weekly`, `every two weeks`, `twice a month`, `monthly`.
    pub fn words(self) -> &'static str {
        match self {
            Frequency::Weekly => "weekly",
            Frequency::EveryTwoWeeks => "every two weeks",
            Frequency::TwiceAMonth => "twice a month",
            Frequency::Monthly => "monthly",
        }
    }
}

/// When a line comes off pay (and so what a percentage is of).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    /// Before tax: lowers taxable pay (a 401(k) contribution, a health premium).
    BeforeTax,
    /// A tax, on taxable pay.
    #[default]
    Tax,
    /// After tax: doesn't change taxable pay (a parking fee, a Roth contribution).
    AfterTax,
}

impl LineKind {
    pub const ALL: [LineKind; 3] = [LineKind::BeforeTax, LineKind::Tax, LineKind::AfterTax];

    pub fn label(self) -> &'static str {
        match self {
            LineKind::BeforeTax => "Before tax",
            LineKind::Tax => "Tax",
            LineKind::AfterTax => "After tax",
        }
    }

    /// What a percentage line of this kind is a percentage of.
    pub fn base(self) -> &'static str {
        match self {
            LineKind::Tax => "of taxable pay",
            _ => "of gross pay",
        }
    }
}

/// An amount or a percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    /// For a line: per pay period. For a bonus: the bonus.
    Amount(Money),
    /// In basis points (`620` = 6.2%).
    Percent(i32),
}

/// One tax or deduction, as on a payslip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PayLine {
    pub id: PayLineId,
    pub name: String,
    #[serde(default)]
    pub kind: LineKind,
    pub value: Value,
}

/// A bonus on top of salary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bonus {
    pub id: BonusId,
    pub name: String,
    /// An amount, or a percentage of the year's salary.
    pub value: Value,
    /// The one year it is paid in; `None`: every year.
    #[serde(default)]
    pub year: Option<i32>,
    /// What is withheld from it, in basis points.
    #[serde(default)]
    pub withholding_bp: i32,
}

/// A salary and the date it took effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Salary {
    pub from: Date,
    pub annual: Money,
}

/// A raise for one particular year, instead of the usual one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearRaise {
    pub year: i32,
    pub bp: i32,
}

/// One person's pay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
    #[serde(default)]
    pub frequency: Frequency,
    /// Every salary so far, oldest first, each with the date it took effect.
    #[serde(default)]
    pub salaries: Vec<Salary>,
    #[serde(default)]
    pub lines: Vec<PayLine>,
    #[serde(default)]
    pub bonuses: Vec<Bonus>,
    /// The raise applied at the start of each coming year, in basis points.
    #[serde(default)]
    pub raise_bp: i32,
    /// Years with a raise of their own.
    #[serde(default)]
    pub raises: Vec<YearRaise>,
    /// The filing status; set, federal income tax is worked out from the tables
    /// (`model::pay_tax`). Read leniently: an unknown one is "not set".
    #[serde(default, with = "super::pay_tax::saved_filing", skip_serializing_if = "Option::is_none")]
    pub filing: Option<Filing>,
    /// The state whose income tax is worked out as well, as its postal code (`OR`, `DC`);
    /// empty: none. A code that is no state's is treated as not set (`Person::tax_state`).
    #[serde(default, deserialize_with = "super::pay_tax::lenient_text", skip_serializing_if = "String::is_empty")]
    pub state: String,
}

/// Everything Pay saves in a book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pay {
    pub people: Vec<Person>,
}

impl Pay {
    pub fn is_empty(&self) -> bool {
        self.people.is_empty()
    }
}

/// `bp` basis points of `m`, rounded half away from zero.
pub fn percent_of(m: Money, bp: i32) -> Money {
    let x = i128::from(m.cents()) * i128::from(bp);
    let rounded = (x + x.signum() * 5_000) / 10_000;
    Money::from_cents(i64::try_from(rounded).unwrap_or(if rounded > 0 { i64::MAX } else { i64::MIN }))
}

/// What a year's pay comes to after the lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Breakdown {
    pub gross: Money,
    pub before_tax: Money,
    /// Gross less the before-tax lines.
    pub taxable: Money,
    /// The typed tax lines and the income tax worked out from the tables.
    pub taxes: Money,
    pub after_tax: Money,
    pub take_home: Money,
    /// Each typed line's amount for the year, in the person's order.
    pub lines: Vec<(PayLineId, Money)>,
    /// What the tables work out (nothing for a person with no filing status).
    pub income_tax: IncomeTax,
}

impl Breakdown {
    /// Everything that comes off.
    pub fn deducted(&self) -> Money {
        self.gross - self.take_home
    }

    pub fn line(&self, id: PayLineId) -> Money {
        self.lines.iter().find(|(l, _)| *l == id).map(|(_, m)| *m).unwrap_or_default()
    }
}

/// One bonus in one year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BonusPaid {
    pub id: BonusId,
    pub gross: Money,
    pub net: Money,
}

/// One coming year of someone's pay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YearPay {
    pub year: i32,
    /// The raise that led to this year's salary; `None` for the year the outlook starts in.
    pub raise_bp: Option<i32>,
    pub salary: Money,
    /// Salary after the lines.
    pub take_home: Money,
    pub bonus_gross: Money,
    pub bonus_net: Money,
    /// The year's worked-out income tax, with the table year each figure came from.
    pub income_tax: IncomeTax,
}

impl YearPay {
    /// Take-home with the bonuses on top.
    pub fn total(&self) -> Money {
        self.take_home + self.bonus_net
    }
}

impl Person {
    /// The salary in effect on `on`: the latest that took effect by then (the earliest one
    /// before any did).
    pub fn salary_on(&self, on: Date) -> Option<Salary> {
        self.salaries.iter().rev().find(|s| s.from <= on).or(self.salaries.first()).copied()
    }

    /// Records a salary from `from`, replacing one already on that date, keeping them in order.
    pub fn set_salary(&mut self, from: Date, annual: Money) {
        self.salaries.retain(|s| s.from != from);
        let at = self.salaries.partition_point(|s| s.from < from);
        self.salaries.insert(at, Salary { from, annual });
    }

    /// A year of `salary` after this person's lines, and after the income tax the tables work
    /// out for tax year `year` when a filing status is set (see the module docs).
    pub fn breakdown(&self, salary: Money, year: i32) -> Breakdown {
        let n = self.frequency.per_year();
        let year_of = |v: Value, base: Money| match v {
            Value::Amount(m) => Money::from_cents(m.cents().saturating_mul(n)),
            Value::Percent(bp) => percent_of(base, bp),
        };
        let mut b = Breakdown { gross: salary, ..Breakdown::default() };
        let mut amounts: Vec<(PayLineId, Money)> = Vec::with_capacity(self.lines.len());
        for l in self.lines.iter().filter(|l| l.kind == LineKind::BeforeTax) {
            let m = year_of(l.value, salary);
            b.before_tax += m;
            amounts.push((l.id, m));
        }
        // Never below zero: before-tax lines larger than the salary (a what-if far below the
        // fixed amounts) leave nothing to tax, not a negative tax.
        b.taxable = (salary - b.before_tax).max(Money::ZERO);
        b.income_tax = self.income_tax(b.taxable, year);
        b.taxes = b.income_tax.total();
        for l in self.lines.iter().filter(|l| l.kind != LineKind::BeforeTax) {
            let m = year_of(l.value, if l.kind == LineKind::Tax { b.taxable } else { salary });
            if l.kind == LineKind::Tax { b.taxes += m } else { b.after_tax += m }
            amounts.push((l.id, m));
        }
        b.take_home = salary - b.before_tax - b.taxes - b.after_tax;
        b.lines = self.lines.iter().map(|l| (l.id, amounts.iter().find(|(id, _)| *id == l.id).map(|(_, m)| *m).unwrap_or_default())).collect();
        b
    }

    /// Take-home per payday on `today`'s salary, the regular payslip Pay shows (no bonuses,
    /// no what-if): what Add income can fill in (B2).
    pub fn payday_take_home(&self, today: Date) -> Option<Money> {
        let salary = self.salary_on(today)?;
        Some(self.per_period(self.breakdown(salary.annual, today.year()).take_home))
    }

    /// A year's amount as one pay period's share (rounded to the cent).
    pub fn per_period(&self, year: Money) -> Money {
        let n = self.frequency.per_year();
        let c = year.cents();
        Money::from_cents((c + c.signum() * (n / 2)) / n)
    }

    /// The bonuses paid in `year` on a salary of `salary`.
    pub fn bonuses_in(&self, year: i32, salary: Money) -> Vec<BonusPaid> {
        self.bonuses
            .iter()
            .filter(|b| b.year.is_none_or(|y| y == year))
            .map(|b| {
                let gross = match b.value {
                    Value::Amount(m) => m,
                    Value::Percent(bp) => percent_of(salary, bp),
                };
                BonusPaid { id: b.id, gross, net: gross - percent_of(gross, b.withholding_bp) }
            })
            .collect()
    }

    /// The raise that leads into `year`: its own if it has one, else the usual one.
    pub fn raise_for(&self, year: i32) -> i32 {
        self.raises.iter().find(|r| r.year == year).map_or(self.raise_bp, |r| r.bp)
    }

    /// Sets the usual raise and the years that differ from it (a year equal to the usual one
    /// is not kept as an exception).
    pub fn set_raises(&mut self, usual_bp: i32, years: impl IntoIterator<Item = (i32, i32)>) {
        self.raise_bp = usual_bp;
        let mut raises: Vec<YearRaise> = years.into_iter().filter(|(_, bp)| *bp != usual_bp).map(|(year, bp)| YearRaise { year, bp }).collect();
        raises.sort_by_key(|r| r.year);
        raises.dedup_by_key(|r| r.year);
        self.raises = raises;
    }

    /// This year at today's salary, then `years` more, each raised from the one before.
    pub fn outlook(&self, today: Date, years: u32) -> Vec<YearPay> {
        let Some(mut salary) = self.salary_on(today).map(|s| s.annual) else { return Vec::new() };
        let mut out = Vec::new();
        for i in 0..=years {
            let year = today.year() + i as i32;
            let raise = (i > 0).then(|| self.raise_for(year));
            if let Some(bp) = raise {
                salary += percent_of(salary, bp);
            }
            let paid = self.bonuses_in(year, salary);
            let b = self.breakdown(salary, year);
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

/// The household: everyone's pay this year added up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Household {
    pub salary: Money,
    pub take_home: Money,
    pub bonus_net: Money,
}

impl Household {
    pub fn total(&self) -> Money {
        self.take_home + self.bonus_net
    }
}

impl Data {
    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.pay.people.iter().find(|p| p.id == id)
    }

    pub fn person_mut(&mut self, id: PersonId) -> Option<&mut Person> {
        self.pay.people.iter_mut().find(|p| p.id == id)
    }

    /// Adds a person paid `annual` a year from `from`. Returns their id.
    pub fn add_person(&mut self, name: &str, frequency: Frequency, annual: Money, from: Date) -> PersonId {
        let id = PersonId(self.new_id());
        self.pay.people.push(Person {
            id,
            name: name.trim().to_owned(),
            frequency,
            salaries: vec![Salary { from, annual }],
            lines: Vec::new(),
            bonuses: Vec::new(),
            raise_bp: 0,
            raises: Vec::new(),
            filing: None,
            state: String::new(),
        });
        id
    }

    /// Adds a line to a person's pay, or replaces the one `editing`. Returns its id.
    pub fn save_pay_line(&mut self, person: PersonId, editing: Option<PayLineId>, name: &str, kind: LineKind, value: Value) -> Option<PayLineId> {
        let id = editing.unwrap_or_else(|| PayLineId(self.new_id()));
        let p = self.person_mut(person)?;
        let line = PayLine { id, name: name.trim().to_owned(), kind, value };
        match p.lines.iter_mut().find(|l| l.id == id) {
            Some(l) => *l = line,
            None => p.lines.push(line),
        }
        Some(id)
    }

    /// Adds a bonus, or replaces the one `editing`. Returns its id.
    pub fn save_bonus(&mut self, person: PersonId, editing: Option<BonusId>, bonus: Bonus) -> Option<BonusId> {
        let id = editing.unwrap_or_else(|| BonusId(self.new_id()));
        let p = self.person_mut(person)?;
        let bonus = Bonus { id, name: bonus.name.trim().to_owned(), ..bonus };
        match p.bonuses.iter_mut().find(|b| b.id == id) {
            Some(b) => *b = bonus,
            None => p.bonuses.push(bonus),
        }
        Some(id)
    }

    /// Everyone's pay this year: salaries, take-home and bonuses after withholding.
    pub fn household(&self, today: Date) -> Household {
        let mut h = Household::default();
        for p in &self.pay.people {
            if let Some(y) = p.outlook(today, 0).first() {
                h.salary += y.salary;
                h.take_home += y.take_home;
                h.bonus_net += y.bonus_net;
            }
        }
        h
    }
}

/// Parses a percentage as typed (`6.2`, `6.2%`, `22`) into basis points: not negative, at
/// most 100, at most two decimal places.
pub fn parse_percent(text: &str) -> Result<i32, String> {
    let t = text.trim();
    let t = t.strip_suffix('%').map_or(t, str::trim_end);
    if t.is_empty() {
        return Err("Enter a percentage, like 6.2.".to_owned());
    }
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    let digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && frac.is_empty()) || !digits(whole) || !digits(frac) {
        return Err("Enter a percentage, like 6.2.".to_owned());
    }
    if frac.len() > 2 {
        return Err("Use at most two decimal places.".to_owned());
    }
    let whole: i32 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| "Enter a percentage from 0 to 100.".to_owned())? };
    let frac: i32 = if frac.is_empty() { 0 } else { format!("{frac:0<2}").parse().map_err(|_| "Enter a percentage, like 6.2.".to_owned())? };
    let bp = whole.saturating_mul(100).saturating_add(frac);
    if bp > 10_000 {
        return Err("Enter a percentage from 0 to 100.".to_owned());
    }
    Ok(bp)
}

#[cfg(test)]
#[path = "pay_tests.rs"]
mod tests;
