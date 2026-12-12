//! Pay's income tax from the bundled tables (`model::tax_tables`), opt-in per person (the
//! owner's call, December 2026). A person with a **filing status** gets a worked-out "Federal
//! income tax"; with a **state** as well, that state's income tax. With neither, nothing here
//! applies and every tax is a typed line, as before. Social Security, Medicare and anything
//! else stay typed lines: the tables hold none of that. An estimate, not tax advice.
//!
//! The rule, in whole cents (the tables round once, at the end, half away from zero):
//!
//! ```text
//! taxable pay     = gross pay − before-tax lines                       (`model::pay`; never below zero)
//! federal taxable = taxable pay − the standard deduction for the status and year  (never below zero)
//! federal tax     = that year's brackets over federal taxable
//! state taxable   = taxable pay − the state's standard deduction and personal exemption,
//!                   each only where the state gives it as a deduction             (never below zero)
//! state tax       = the state's brackets over state taxable
//!                   − its standard deduction and personal exemption where they are credits
//!                                                                                 (never below zero)
//! ```
//!
//! - **Each person is worked out on their own pay**, the way an employer withholds. For
//!   someone filing jointly that understates the tax when a spouse also earns.
//! - **The standard deduction only**: no itemizing, no credits beyond a state's own exemption
//!   or deduction given as one, no dependents (so no dependent exemptions), no local taxes.
//! - **A state needs a filing status.** The state tables have two schedules: married filing
//!   jointly uses the joint one, the other three statuses the single one. A state with no tax
//!   on wages gives no line ([`StateLine::NoWageTax`]). A code that is no state's is "not set".
//! - **The worked-out lines are taxes** ([`Breakdown::taxes`](super::pay::Breakdown) includes
//!   them). They don't change what a typed percentage is a percentage of, and they are not
//!   lines a person can edit: they go when the filing status or the state is cleared. A
//!   payday's share is the year's divided by the paydays in a year. Bonuses keep their own
//!   withholding and never go through the brackets.
//! - **Which year's table**: the year asked for when it is bundled (federal) or published
//!   (state); otherwise the latest there is, or the earliest for a year before the bundle
//!   begins. Brackets are never invented or inflated, and [`Worked::table_year`] and
//!   [`stand_ins`] say which table stood in.
//!
//! Worked example (`pay_tax_tests.rs`): $104,000 a year, before-tax lines of $8,450, so
//! taxable pay of $95,550; married filing jointly, Oregon, tax year 2026.
//!
//! ```text
//! federal taxable  95,550 − 32,200 (standard deduction)             = 63,350
//!   10% × 24,800                                                    =  2,480.00
//!   12% × (63,350 − 24,800)                                         =  4,626.00
//! federal tax                                                          7,106.00
//!
//! Oregon taxable   95,550 − 5,820 (standard deduction)              = 89,730
//!   4.75% × 9,100                                                   =    432.25
//!   6.75% × (22,800 − 9,100)                                        =    924.75
//!   8.75% × (89,730 − 22,800)                                       =  5,856.375
//!                                                                      7,213.375 → 7,213.38
//!   less the personal exemption, a credit of 512                    −    512.00
//! Oregon tax                                                           6,701.38
//! ```

use serde::{Deserialize, Deserializer, Serializer};

use super::Money;
use super::pay::Person;
use super::tax_tables::{self, Allowance, Filing, StateFiling, StateTable, StateTax, Unavailable};

/// Which of the two taxes a worked-out line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Federal,
    State,
}

/// One income tax worked out from the tables, for a year.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worked {
    pub level: Level,
    /// `Federal income tax`, `Oregon income tax`.
    pub name: String,
    /// The year's tax.
    pub tax: Money,
    /// The tax year of the table used: the year asked for, or the one standing in for it.
    pub table_year: i32,
    /// What the table takes off taxable pay before the brackets: the standard deduction, and
    /// a state's personal exemption where it is a deduction.
    pub deduction: Money,
    /// What the brackets were applied to: taxable pay less the deduction, never below zero.
    pub taxable: Money,
    /// What the table takes off the tax itself: a state's deduction or exemption given as a
    /// credit. The tax is never below zero for it.
    pub credit: Money,
}

impl Worked {
    /// What came off on the way, in words: `$5,820 deducted, $512 credit`.
    pub fn allowances(&self, sym: &str) -> String {
        match (self.deduction.is_zero(), self.credit.is_zero()) {
            (true, true) => "nothing deducted".to_owned(),
            (false, true) => format!("{} deducted", self.deduction.format_whole(sym)),
            (true, false) => format!("{} credit", self.credit.format_whole(sym)),
            (false, false) => format!("{} deducted, {} credit", self.deduction.format_whole(sym), self.credit.format_whole(sym)),
        }
    }
}

/// What a person's state comes to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StateLine {
    /// No state set (or a code that is no state's).
    #[default]
    NotSet,
    /// A state is set but no filing status, so nothing can be worked out.
    NeedsFiling { name: String },
    /// The state has no income tax on wages: there is no line.
    NoWageTax { name: String, table_year: i32 },
    Tax(Worked),
}

/// The income tax the tables work out for one person in one year.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IncomeTax {
    /// The tax year asked for.
    pub year: i32,
    pub filing: Option<Filing>,
    pub federal: Option<Worked>,
    pub state: StateLine,
}

impl IncomeTax {
    /// The worked-out lines, federal first.
    pub fn lines(&self) -> impl Iterator<Item = &Worked> {
        let state = match &self.state {
            StateLine::Tax(w) => Some(w),
            _ => None,
        };
        self.federal.iter().chain(state)
    }

    pub fn total(&self) -> Money {
        self.lines().map(|w| w.tax).sum()
    }

    /// Whether anything is worked out from the tables.
    pub fn is_worked(&self) -> bool {
        self.federal.is_some()
    }

    /// The year of the state table that was read, whether it gave a tax or said there is none.
    fn state_table_year(&self) -> Option<i32> {
        match &self.state {
            StateLine::Tax(w) => Some(w.table_year),
            StateLine::NoWageTax { table_year, .. } => Some(*table_year),
            _ => None,
        }
    }
}

/// The state schedule a federal filing status reads: the tables have two.
pub fn state_filing(filing: Filing) -> StateFiling {
    match filing {
        Filing::MarriedJoint => StateFiling::Joint,
        Filing::Single | Filing::MarriedSeparate | Filing::HeadOfHousehold => StateFiling::Single,
    }
}

/// The bundled federal year to use for `year`: itself, else the latest before it, else the
/// earliest there is.
fn federal_year(year: i32) -> Option<u16> {
    let years = tax_tables::federal_years();
    years.iter().rev().find(|y| i32::from(**y) <= year).or(years.first()).copied()
}

fn federal(filing: Filing, taxable_pay: Money, year: i32) -> Option<Worked> {
    let table_year = federal_year(year)?;
    let table = tax_tables::federal(table_year, filing)?;
    let taxable = (taxable_pay - table.standard_deduction).max(Money::ZERO);
    Some(Worked {
        level: Level::Federal,
        name: "Federal income tax".to_owned(),
        tax: table.schedule.tax(taxable),
        table_year: i32::from(table_year),
        deduction: table.standard_deduction,
        taxable,
        credit: Money::ZERO,
    })
}

/// The state table to use for `year`: that year's when it is published, else the latest
/// published, else (a year before the bundle begins) the earliest.
fn state_table(code: &str, year: i32) -> Option<(StateTax<'static>, u16)> {
    let wanted = u16::try_from(year.clamp(0, i32::from(u16::MAX))).unwrap_or(0);
    let stand_in = match tax_tables::state(wanted, code) {
        Ok(found) => return Some((found, wanted)),
        Err(Unavailable::NotPublished { latest }) => latest?,
        Err(Unavailable::NotBundled) => tax_tables::state_years().first().copied()?,
        Err(Unavailable::UnknownState) => return None,
    };
    tax_tables::state(stand_in, code).ok().map(|found| (found, stand_in))
}

fn state(table: &StateTable, filing: Filing, taxable_pay: Money, table_year: u16) -> Worked {
    let filing = state_filing(filing);
    let (mut deduction, mut credit) = (Money::ZERO, Money::ZERO);
    for allowance in [table.standard_deduction(filing), table.personal_exemption(filing)] {
        match allowance {
            Allowance::Deduction(m) => deduction += m,
            Allowance::Credit(m) => credit += m,
            Allowance::None => {}
        }
    }
    let taxable = (taxable_pay - deduction).max(Money::ZERO);
    Worked {
        level: Level::State,
        name: format!("{} income tax", table.name),
        tax: (table.schedule(filing).tax(taxable) - credit).max(Money::ZERO),
        table_year: i32::from(table_year),
        deduction,
        taxable,
        credit,
    }
}

impl Person {
    /// The state set for this person, as the tables know it: its postal code and name. A
    /// code that is no state's (a hand-edited file) is "not set".
    pub fn tax_state(&self) -> Option<(&'static str, &'static str)> {
        let code = self.state.trim();
        tax_tables::state_names().into_iter().find(|(c, _)| c.eq_ignore_ascii_case(code))
    }

    /// Sets the filing status and the state (a postal code; anything else clears it).
    pub fn set_tax_setup(&mut self, filing: Option<Filing>, state: &str) {
        self.filing = filing;
        self.state = tax_tables::state_names().into_iter().find(|(c, _)| c.eq_ignore_ascii_case(state.trim())).map(|(c, _)| c.to_owned()).unwrap_or_default();
    }

    /// The income tax the tables work out on `taxable_pay` (a year's gross less the
    /// before-tax lines) for tax year `year`; nothing for a person with no filing status.
    pub fn income_tax(&self, taxable_pay: Money, year: i32) -> IncomeTax {
        let mut out = IncomeTax { year, filing: self.filing, ..IncomeTax::default() };
        let Some((code, name)) = self.tax_state() else {
            out.federal = self.filing.and_then(|f| federal(f, taxable_pay, year));
            return out;
        };
        let Some(filing) = self.filing else {
            out.state = StateLine::NeedsFiling { name: name.to_owned() };
            return out;
        };
        out.federal = federal(filing, taxable_pay, year);
        out.state = match state_table(code, year) {
            Some((StateTax::Wages(table), table_year)) => StateLine::Tax(state(table, filing, taxable_pay, table_year)),
            Some((StateTax::NoWageTax { .. }, table_year)) => StateLine::NoWageTax { name: name.to_owned(), table_year: i32::from(table_year) },
            None => StateLine::NotSet,
        };
        out
    }
}

/// A table from another year standing in for a run of years: `2028 to 2031 use the 2027
/// federal tables`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandIn {
    pub level: Level,
    /// The first and last tax year of the run.
    pub from: i32,
    pub to: i32,
    /// The year of the table used for them.
    pub table_year: i32,
}

impl StandIn {
    /// `2027 uses the 2026 state table`, `2028 to 2031 use the 2027 federal tables`.
    pub fn words(&self) -> String {
        let table = match self.level {
            Level::Federal => "federal tables",
            Level::State => "state table",
        };
        if self.from == self.to {
            format!("{} uses the {} {table}", self.from, self.table_year)
        } else {
            format!("{} to {} use the {} {table}", self.from, self.to, self.table_year)
        }
    }

    /// Why: `the latest bundled`, `the latest published`, or the earliest for a year from
    /// before the tables begin.
    pub fn why(&self) -> &'static str {
        match (self.table_year < self.from, self.level) {
            (true, Level::Federal) => "the latest bundled",
            (true, Level::State) => "the latest published",
            (false, _) => "the earliest bundled",
        }
    }
}

/// Where a table from another year was used, as runs of years: federal first, then state.
/// `years` are consecutive tax years (the coming years), or one.
pub fn stand_ins(years: &[IncomeTax]) -> Vec<StandIn> {
    let mut out: Vec<StandIn> = Vec::new();
    for level in [Level::Federal, Level::State] {
        let mut open: Option<StandIn> = None;
        for t in years {
            let table_year = match level {
                Level::Federal => t.federal.as_ref().map(|w| w.table_year),
                Level::State => t.state_table_year(),
            };
            let stood_in = table_year.filter(|used| *used != t.year);
            match (&mut open, stood_in) {
                (Some(run), Some(used)) if run.table_year == used => run.to = t.year,
                (_, used) => {
                    out.extend(open.take());
                    open = used.map(|table_year| StandIn { level, from: t.year, to: t.year, table_year });
                }
            }
        }
        out.extend(open);
    }
    out
}

/// A filing status as it is saved: `single`, `married_joint`, `married_separate`,
/// `head_of_household`.
pub fn filing_key(filing: Filing) -> &'static str {
    match filing {
        Filing::Single => "single",
        Filing::MarriedJoint => "married_joint",
        Filing::MarriedSeparate => "married_separate",
        Filing::HeadOfHousehold => "head_of_household",
    }
}

/// The filing status saved as `key`; `None` for anything else.
pub fn filing_named(key: &str) -> Option<Filing> {
    Filing::ALL.into_iter().find(|f| filing_key(*f) == key.trim())
}

/// A filing status inside a sentence: "worked out for …".
pub fn filing_words(filing: Filing) -> &'static str {
    match filing {
        Filing::Single => "a single filer",
        Filing::MarriedJoint => "a couple filing jointly",
        Filing::MarriedSeparate => "married filing separately",
        Filing::HeadOfHousehold => "a head of household",
    }
}

/// How `Person::filing` is saved (`#[serde(with = …)]`): its name, read leniently. Anything
/// that isn't one of the four (a later version's status, a typo) is "not set" rather than a
/// file that won't load.
pub mod saved_filing {
    use super::*;

    pub fn serialize<S: Serializer>(filing: &Option<Filing>, s: S) -> Result<S::Ok, S::Error> {
        match filing {
            Some(f) => s.serialize_str(filing_key(*f)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Filing>, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(v.as_str().and_then(filing_named))
    }
}

/// Reads `Person::state` leniently: anything that isn't text is "not set". (Text that is no
/// state's code is kept as it is and treated as not set: [`Person::tax_state`].)
pub fn lenient_text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str().unwrap_or_default().to_owned())
}

#[cfg(test)]
#[path = "pay_tax_tests.rs"]
mod tests;
