//! Bundled income tax tables: US federal brackets and standard deductions for tax years 2025
//! to 2027, and the states' (all fifty and DC) for 2025 and 2026. **Pay uses them** for a
//! person with a filing status (the owner's call, December 2026; `model::pay_tax` has the
//! rule); Retirement does not. The app fetches nothing for them: `federal.json` and
//! `states.json` beside this file are compiled in, written by `scripts/tax-tables.py` on the
//! build host (rerun yearly).
//!
//! Where the figures come from (each file records its sources, the day fetched and a hash):
//!
//! - **Federal**: PolicyEngine-US's parameter files, checked figure by figure against the
//!   IRS's own documents (`spot_tests.rs`): Form 1040-ES for 2025 and 2026, Rev. Proc. 2025-32
//!   for 2025's standard deduction as amended, Rev. Proc. 2026-35 for 2027.
//! - **States**: the Tax Foundation's yearly table, *as of 1 January* of the year, for single
//!   and married-joint filers. That is not always the tax year's final schedule: a state that
//!   indexes its brackets later in the year is shown with the year before's (California,
//!   Idaho), and a law passed mid-year isn't in it. What a reading of the states' own
//!   schedules found is recorded with the data ([`Caveat`]). **A state's 2027 table is not
//!   published yet**: asking for it answers [`Unavailable::NotPublished`], which is not the
//!   same as a state with no income tax ([`StateTax::NoWageTax`]).
//!
//! What the tables do not hold: local income taxes; credits other than an exemption or
//! standard deduction the state gives as a credit; phase-outs and "recapture" (New York and
//! Connecticut tax high incomes at the top rate on all of it); head-of-household and
//! married-separate schedules for states; payroll taxes; anything else in the sheet's
//! footnotes, which are kept verbatim ([`StateTable::notes`]) but not computed. A figure from
//! these tables is an estimate, not tax advice.
//!
//! The arithmetic, in whole cents. A schedule is brackets `(over, rate)`, each rate applying
//! to the part of the taxable amount above its `over` and up to the next bracket's:
//!
//! ```text
//! tax = Σ rateᵢ × (min(taxable, overᵢ₊₁) − overᵢ)      for every bracket with overᵢ < taxable
//! ```
//!
//! The sum is exact (rates are kept as parts per million, so 5.525% is 55,250) and is rounded
//! to the cent once, at the end, half away from zero. Nothing is owed on a taxable amount of
//! zero or less, or below a first bracket that starts above zero (Ohio's starts at $26,050).
//!
//! Worked example, federal 2026, single, taxable $60,000.00 (brackets 10% from $0, 12% from
//! $12,400, 22% from $50,400, …):
//!
//! ```text
//! 10% × (12,400 − 0)       = 1,240.00
//! 12% × (50,400 − 12,400)  = 4,560.00
//! 22% × (60,000 − 50,400)  = 2,112.00
//!                            7,912.00     (Form 1040-ES: $5,800 + 22% of the excess over $50,400)
//! ```
//!
//! Taxable means after deductions: taking a standard deduction or an exemption off income
//! first is the caller's step ([`Federal::standard_deduction`], [`Allowance`]).

mod data;
#[cfg(test)]
mod spot_tests;
#[cfg(test)]
mod tests;

use std::sync::OnceLock;

use super::Money;

/// A rate in parts per million: 22% is 220,000, 5.525% is 55,250.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rate(pub u32);

impl Rate {
    /// The rate as a percentage: 22.0, 5.525.
    #[allow(dead_code)] // tested API; Pay shows amounts, not rates
    pub fn percent(self) -> f64 {
        f64::from(self.0) / 10_000.0
    }

    /// `22%`, `5.525%`: as many decimals as the rate has, up to four.
    #[allow(dead_code)] // tested API; Pay shows amounts, not rates
    pub fn words(self) -> String {
        let (whole, fraction) = (self.0 / 10_000, self.0 % 10_000);
        if fraction == 0 {
            return format!("{whole}%");
        }
        let decimals = format!("{fraction:04}");
        format!("{whole}.{}%", decimals.trim_end_matches('0'))
    }
}

/// One bracket: `rate` on the part of the taxable amount above `over`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bracket {
    pub over: Money,
    pub rate: Rate,
}

/// A rate schedule: brackets in rising order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schedule {
    brackets: Vec<Bracket>,
}

impl Schedule {
    pub fn new(brackets: Vec<Bracket>) -> Schedule {
        Schedule { brackets }
    }

    #[allow(dead_code)] // tested API; Pay only asks a schedule for the tax
    pub fn brackets(&self) -> &[Bracket] {
        &self.brackets
    }

    /// The tax on a taxable amount (the module header has the arithmetic).
    pub fn tax(&self, taxable: Money) -> Money {
        let taxable = i128::from(taxable.cents());
        let mut millionths: i128 = 0;
        for (i, bracket) in self.brackets.iter().enumerate() {
            let over = i128::from(bracket.over.cents());
            if taxable <= over {
                break;
            }
            let upto = self.brackets.get(i + 1).map_or(taxable, |next| taxable.min(i128::from(next.over.cents())));
            millionths += (upto - over).max(0) * i128::from(bracket.rate.0);
        }
        // Half away from zero; the sum is never negative.
        let cents = (millionths + 500_000) / 1_000_000;
        Money::from_cents(i64::try_from(cents).unwrap_or(i64::MAX))
    }
}

/// A federal filing status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filing {
    Single,
    /// Married filing jointly (and a qualifying surviving spouse: the same schedule).
    MarriedJoint,
    MarriedSeparate,
    HeadOfHousehold,
}

impl Filing {
    pub const ALL: [Filing; 4] = [Filing::Single, Filing::MarriedJoint, Filing::MarriedSeparate, Filing::HeadOfHousehold];

    pub fn label(self) -> &'static str {
        match self {
            Filing::Single => "Single",
            Filing::MarriedJoint => "Married filing jointly",
            Filing::MarriedSeparate => "Married filing separately",
            Filing::HeadOfHousehold => "Head of household",
        }
    }

    /// The name in `federal.json`.
    fn key(self) -> &'static str {
        match self {
            Filing::Single => "single",
            Filing::MarriedJoint => "married_joint",
            Filing::MarriedSeparate => "married_separate",
            Filing::HeadOfHousehold => "head_of_household",
        }
    }
}

/// The federal income tax for one tax year and filing status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Federal {
    pub year: u16,
    pub filing: Filing,
    pub standard_deduction: Money,
    pub schedule: Schedule,
}

/// The two filers the state tables cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateFiling {
    Single,
    /// Married filing jointly ("Couple" in the source).
    Joint,
}

/// A standard deduction or a personal exemption as a state gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Allowance {
    /// The state has none ("n.a." in the source).
    #[default]
    None,
    /// An amount taken off income before the brackets apply.
    Deduction(Money),
    /// An amount taken off the tax itself.
    Credit(Money),
}

/// One state's table for one year.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateTable {
    /// The postal code: `CA`, `DC`.
    pub code: String,
    pub name: String,
    single: Schedule,
    joint: Schedule,
    standard_deduction: [Allowance; 2],
    personal_exemption: [Allowance; 2],
    dependent_exemption: Allowance,
    /// The source's footnotes for this state, in its words.
    notes: Vec<String>,
}

impl StateTable {
    pub fn schedule(&self, filing: StateFiling) -> &Schedule {
        match filing {
            StateFiling::Single => &self.single,
            StateFiling::Joint => &self.joint,
        }
    }

    pub fn standard_deduction(&self, filing: StateFiling) -> Allowance {
        self.standard_deduction[filing as usize]
    }

    pub fn personal_exemption(&self, filing: StateFiling) -> Allowance {
        self.personal_exemption[filing as usize]
    }

    /// The exemption for each dependent.
    #[allow(dead_code)] // tested API; Pay doesn't collect dependents
    pub fn dependent_exemption(&self) -> Allowance {
        self.dependent_exemption
    }

    /// What the source says about this state beyond the figures (local taxes, phase-outs,
    /// recapture, which year an indexed amount is from…): kept, not computed.
    #[allow(dead_code)] // tested API; Pay shows the caveats found, not the sheet's footnotes
    pub fn notes(&self) -> &[String] {
        &self.notes
    }
}

/// What a state taxes, for one year.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StateTax<'a> {
    /// The state taxes wages: its table.
    Wages(&'a StateTable),
    /// No tax on wage income. `capital_gains`: the state's tax on capital gains alone, when it
    /// has one (Washington), which is not a tax on pay.
    NoWageTax { capital_gains: Option<&'a StateTable> },
}

/// Why there is no state table to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The year's state tables are not published yet (2027, until the source's table for it
    /// is out and the bundle is regenerated). `latest`: the newest year that is bundled.
    NotPublished { latest: Option<u16> },
    /// A year from before the bundle begins.
    NotBundled,
    /// Not a state's postal code (or DC).
    UnknownState,
}

/// Something a reading of a state's own schedule found about the bundled table: the limits of
/// an "as of 1 January" table, or a figure the source and the state disagree on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caveat {
    /// The state it is about; empty for the whole year's table.
    pub state: String,
    pub text: String,
    /// The document it was read against.
    pub checked: String,
}

/// One year of state tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StateYear {
    pub(super) year: u16,
    /// `2026-01-01`: the day the source's table describes.
    pub(super) as_of: String,
    /// By postal code, in order. `(table, taxes wages, taxes capital gains only)`.
    pub(super) states: Vec<(StateTable, bool, bool)>,
    pub(super) caveats: Vec<Caveat>,
}

/// Everything bundled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Tables {
    pub(super) federal: Vec<Federal>,
    pub(super) states: Vec<StateYear>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| data::parse(include_str!("federal.json"), include_str!("states.json")).unwrap_or_default())
}

/// The tax years with federal tables, oldest first.
pub fn federal_years() -> Vec<u16> {
    let mut years: Vec<u16> = tables().federal.iter().map(|f| f.year).collect();
    years.dedup();
    years
}

/// The federal schedule and standard deduction for a tax year and filing status.
pub fn federal(year: u16, filing: Filing) -> Option<&'static Federal> {
    tables().federal.iter().find(|f| f.year == year && f.filing == filing)
}

/// The years with state tables, oldest first.
pub fn state_years() -> Vec<u16> {
    tables().states.iter().map(|y| y.year).collect()
}

/// The newest year whose state tables are published and bundled.
pub fn latest_state_year() -> Option<u16> {
    state_years().last().copied()
}

fn state_year(year: u16) -> Result<&'static StateYear, Unavailable> {
    let all = &tables().states;
    match all.iter().find(|y| y.year == year) {
        Some(found) => Ok(found),
        None if all.first().is_some_and(|first| year < first.year) => Err(Unavailable::NotBundled),
        None => Err(Unavailable::NotPublished { latest: latest_state_year() }),
    }
}

/// A state's income tax for a year, by postal code (`"CA"`, `"dc"`): its table, or that it
/// has no tax on wages, or why there is nothing to give (not published yet is not "no tax").
pub fn state(year: u16, code: &str) -> Result<StateTax<'static>, Unavailable> {
    let code = code.trim();
    // An unknown code is unknown in any year, published or not.
    let known = tables().states.iter().any(|y| y.states.iter().any(|(t, ..)| t.code.eq_ignore_ascii_case(code)));
    if !known {
        return Err(Unavailable::UnknownState);
    }
    let found = state_year(year)?;
    let (table, wages, gains) = found.states.iter().find(|(t, ..)| t.code.eq_ignore_ascii_case(code)).ok_or(Unavailable::UnknownState)?;
    Ok(match (wages, gains) {
        (true, _) => StateTax::Wages(table),
        (false, true) => StateTax::NoWageTax { capital_gains: Some(table) },
        (false, false) => StateTax::NoWageTax { capital_gains: None },
    })
}

/// Every state's postal code and name, in order (fifty and DC).
pub fn state_names() -> Vec<(&'static str, &'static str)> {
    tables().states.last().map(|y| y.states.iter().map(|(t, ..)| (t.code.as_str(), t.name.as_str())).collect()).unwrap_or_default()
}

/// The day a year's state tables describe (`2026-01-01`).
pub fn state_as_of(year: u16) -> Option<&'static str> {
    state_year(year).ok().map(|y| y.as_of.as_str())
}

/// What is known to be off about a year's table for `code`: the caveats for the whole year,
/// then the state's own.
pub fn caveats(year: u16, code: &str) -> Vec<&'static Caveat> {
    let Ok(found) = state_year(year) else { return Vec::new() };
    found.caveats.iter().filter(|c| c.state.is_empty() || c.state.eq_ignore_ascii_case(code.trim())).collect()
}
